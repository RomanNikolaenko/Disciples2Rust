//! The world map screen: the terrain seen from above, a camera the player moves and
//! zooms, the tile under the pointer, and a way back to the main menu.
//!
//! Controls: WASD / arrow keys or the pointer at a screen edge pan; dragging with the
//! right button pans; Q / E, or dragging sideways with the middle button, turn the camera
//! all the way round the screen's center; the wheel zooms about the pointer; Esc asks
//! whether to return to the main menu. A left click on a figure selects it (a turning
//! ring on the ground marks it); with the player's figure selected, a left click on the
//! ground or on an enemy shows the way there, marked with where each turn ends, and a
//! second click on the same tile sets off: the figure walks as far as this turn's
//! movement points reach and attacks the enemy if it gets to it (see
//! [`super::turns`], [`super::battle_view`]). "End turn" refills the points and starts
//! the next day; a click on the goal again walks on. With every enemy beaten, or the
//! player's last figure fallen, a dialog says how the game ended. The map starts under
//! the fog of war (see [`super::fog`]): the player's figures reveal the land around them,
//! the rest stays dark, enemies there unseen, and ways do not lead through it.
//! Keys 1-9 give the tiles around the hovered one to
//! that land (see [`super::lands`]): a way to see lands change until game rules convert
//! them.
//!
//! Art: `assets/maps/village/terrain.webp` covers the whole map (a placeholder painted by
//! `examples/generate_placeholder_assets.rs` from `map.toml`). It is drawn as one sprite
//! on the background layer, calibrated like the rest of the game image; the hover
//! outline goes on the background layer too, the HUD text on the group layer and the
//! dialog and fades on the overlay.
//!
//! The map is a 3D scene seen by an isometric camera (see
//! `engine::scene::iso_camera`): the painted terrain as ground, the scenery standing on
//! it (see [`super::scenery`]) and the figures (see [`super::figure`]), all drawn into
//! the 3D layer, which the background layer shows calibrated like the rest of the game
//! image. The camera starts on the plains tile nearest the map's center. Figures stand
//! where the map's `scenery.toml` places them (`[[figures]]`), if any; no game rules
//! use them yet.

use std::f32::consts::TAU;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use glam::{Vec2, Vec3};

use super::battle_view::{BattleEvent, BattleView, Foe, draw_frame};
use super::buildings::{Building, Buildings};
use super::buildings_view::{BuildingsEvent, BuildingsView};
use super::economy::{
    CAPITAL_HEAL, City, MANA_KINDS, Mana, Site, SiteKind, Treasury, income_of_cities,
    income_of_sites,
};
use super::experience::Rank;
use super::figure::{self, Figure, FigureKind, FigureModel};
use super::fog::{self, Fog};
use super::gear_view::{self, GearEvent, GearView};
use super::hire::{self, FIGHTERS, HEROES, Offer, Ranks, Standing};
use super::hire_view::{self, HireEvent, HireFor, HireView};
use super::items::{self, Item};
use super::map::{MapError, Terrain, TerrainMap};
use super::path;
use super::scenery::{
    CapitalPlacement, CityPlacement, FigurePlacement, HoardPlacement, Scenery, SceneryConfig,
    TreasurePlacement, UnitPlacement,
};
use super::skill_view::SkillView;
use super::skills::{self, Skill};
use super::spells::{Spell, Spellbook};
use super::spells_view::{self, SpellsEvent, SpellsView};
use super::squad::{Cell, Garrison, Grid, Squad, Unit};
use super::squad_view::{self, Keep, SquadEvent, SquadView};
use super::treasures::{Hoard, Treasure};
use super::turns::{self, Controller, Outcome, TurnOrder};
use crate::engine::animation::{Easing, Tween};
use crate::engine::assets::RgbaImage;
use crate::engine::render::GpuContext;
use crate::engine::render::scene_renderer::{GroundRing, SceneFrame, SceneRenderer};
use crate::engine::render::ui_renderer::{
    LabelId, SpriteMaterial, TextAlign, TextStyle, TextureSetId, UiFrame, UiRenderer,
};
use crate::engine::scene::iso_camera::IsoCamera;
use crate::engine::ui::geometry::Rect;
use crate::engine::ui::hit::{Hit, topmost_hit};
use crate::engine::ui::pointer::{PointerPosition, PointerRouter};
use crate::game::locale::Language;
use crate::game::menus::widgets::{
    self, DIALOG_CANCEL, DIALOG_CONFIRM, Dialog, FULL_UV, STONE_BUTTON_GAP, STONE_BUTTON_SIZE,
    StoneButton, UiKit, game_image_material, palette, ui_scale,
};
use crate::game::save::{
    self, SaveGame, SavedCapital, SavedCity, SavedFigure, SavedSite, SavedUnit,
};
use crate::game::settings::DisplaySettings;

/// The map started by "New game": an empty plain (48x48), its scenery described in the
/// folder's `scenery.toml`.
const START_MAP: &str = "maps/plain";

/// Screen pixels per world unit across the view at the 1920x1080 reference (scaled with
/// the UI; a tile's diamond is √2 times as wide): the zoom a new game starts at, and the
/// closest and farthest allowed. The closest shows a tile's diamond some 1080 pixels
/// wide, a single bush filling much of the screen to watch its leaves in the wind (the
/// picture sprites get about half a texel per pixel there, see `DEFAULT_PICTURE_CELL`
/// in src/tools.rs); the farthest still shows a good part of the map without drawing
/// all of its scenery at once.
const START_ZOOM: f32 = 42.0;
const MAX_ZOOM: f32 = 768.0;
const MIN_ZOOM: f32 = 22.0;
/// Each wheel notch zooms by this factor; touchpads scroll in pixels, one notch per
/// `PIXELS_PER_NOTCH`.
const ZOOM_STEP: f32 = 1.18;
const PIXELS_PER_NOTCH: f32 = 100.0;
/// How quickly the zoom catches up with the wheel (1/s, exponential; frame-rate
/// independent).
const ZOOM_SHARPNESS: f32 = 14.0;
/// Keyboard and edge panning speed, reference pixels per second.
const PAN_SPEED: f32 = 1100.0;
/// Turning the camera: radians per second while a turn key is held, radians per
/// reference pixel of a middle-button drag (a full turn over about a thousand), and how
/// quickly the camera catches up with either (1/s, exponential; frame-rate independent).
const TURN_SPEED: f32 = 1.75;
const TURN_PER_PIXEL: f32 = 0.006;
const TURN_SHARPNESS: f32 = 12.0;
/// The pointer within this many reference pixels of a screen edge pans the view.
const EDGE_ZONE: f32 = 8.0;

const FADE_IN: f32 = 0.5;
const FADE_OUT: f32 = 0.3;
/// Terrain name of the hovered tile, bottom left (reference px: x, bottom margin, h).
const TILE_INFO: [f32; 3] = [40.0, 32.0, 36.0];
const TILE_INFO_TEXT_SIZE: f32 = 22.0;
const EXIT_DIALOG_ID: usize = 0;
/// Tiles within this many of the hovered one change land at a key press.
const CONVERT_RADIUS: f32 = 2.5;
const EXIT_MESSAGE: &str = "Unsaved progress will be lost.";
const SAVED_NOTE: &str = "Game saved";
const SAVE_FAILED_NOTE: &str = "The game could not be saved";
/// Seconds the note after saving stays.
const SAVE_NOTE_TIME: f32 = 2.5;
/// The note: reference px between it and the Save button, its height and text size.
const SAVE_NOTE: [f32; 3] = [6.0, 32.0, 22.0];
/// Seconds the note of what a treasure or a bag of goods gave stays.
const FIND_NOTE_TIME: f32 = 4.0;
/// The find note's plate: reference px from the top, its height and text size.
const FIND_NOTE: [f32; 3] = [96.0, 46.0, 24.0];
const VICTORY_MESSAGE: &str = "Every enemy on the map is defeated.";
const DEFEAT_MESSAGE: &str = "Your last figure has fallen.";

/// The black between the map and a battle: seconds to fade to it, and back out.
const BATTLE_FADE: f32 = 0.35;
/// The selection ring: outer radius (tiles), turn (radians per second), and its gold
/// (linear) under the player's figures and under enemies.
const RING_RADIUS: f32 = 0.46;
const RING_SPEED: f32 = 0.6;
const RING_GOLD: [f32; 3] = [1.0, 0.62, 0.16];
const RING_ENEMY: [f32; 3] = [1.0, 0.16, 0.06];

/// Pointer ids below the battle's ([`super::battle_view::BUTTON_BASE`]): "End turn",
/// "Save game", "Squad", "Capital", the two buttons of the dialog that says how the
/// game ended, and the squad screen's.
const END_TURN_ID: usize = 10;
const SAVE_ID: usize = 11;
const SQUAD_ID: usize = 12;
const CAPITAL_ID: usize = 13;
const SPELLS_ID: usize = 14;
/// The squad screen's ids start here (below the buildings'; see
/// [`SquadView::hit_test`]).
const SQUAD_VIEW_BASE: usize = 40;
const _: () = assert!(SQUAD_VIEW_BASE + squad_view::IDS <= BUILDINGS_VIEW_BASE);
/// The skill window's cards (see [`SkillView::hit_test`]).
const SKILL_VIEW_BASE: usize = 30;
/// The capital's buildings ("Back" and a "Build" per building, see
/// [`BuildingsView::hit_test`]).
const BUILDINGS_VIEW_BASE: usize = 70;
/// The spell book ("Back" and a "Learn" per spell, see [`SpellsView::hit_test`]),
/// between the buildings' ids and the hiring window's.
const SPELLS_VIEW_BASE: usize = 76;
const _: () = assert!(BUILDINGS_VIEW_BASE + 1 + super::buildings::TREE.len() <= SPELLS_VIEW_BASE);
const _: () = assert!(SPELLS_VIEW_BASE + spells_view::IDS <= HIRE_VIEW_BASE);
/// The capital's hiring window ("Back" and a "Hire" per kind, see
/// [`HireView::hit_test`]), below the battle's ids.
const HIRE_VIEW_BASE: usize = 85;
/// The hero's equipment ("Back", the bag's pages, the worn items and the bag's rows, see
/// [`GearView::hit_test`]), between the hiring window's ids and the battle's.
const GEAR_VIEW_BASE: usize = 87;
const _: () = assert!(HIRE_VIEW_BASE + hire_view::IDS <= GEAR_VIEW_BASE);
const _: () = assert!(GEAR_VIEW_BASE + gear_view::IDS <= super::battle_view::BUTTON_BASE);
const END_DIALOG_ID: usize = 20;
/// The sides in turn order: the player's figures, then the enemies'.
const PLAYER_SIDE: usize = 0;
const ENEMY_SIDE: usize = 1;
/// The player's faction is the Order of Dawn (docs/design.md "Factions"): its capital
/// brings Dawn mana.
const PLAYER_MANA: Mana = Mana::Dawn;
/// "End turn": reference px from the bottom right corner; "Save game", "Squad",
/// "Capital" (with a capital) and "Spells" stand above it.
const END_TURN_MARGIN: f32 = 32.0;
/// The day, top right (reference px: right margin, top, width, height) and its text size.
const DAY_INFO: [f32; 4] = [40.0, 28.0, 360.0, 40.0];
const DAY_TEXT_SIZE: f32 = 28.0;
/// The player's gold, under the day (reference px: top, height of a line) and its text
/// size; the kinds of mana the player has or gains follow it, a line each.
const GOLD_INFO: [f32; 2] = [70.0, 32.0];
const GOLD_TEXT_SIZE: f32 = 22.0;
/// The selected figure's movement points, above the tile's name (reference px: x,
/// bottom margin, h).
const MOVES_INFO: [f32; 3] = [40.0, 72.0, 36.0];
/// The planned way: a dot on each tile, a numbered disc where a turn's walk ends (its
/// diameter in world units on screen, kept between the reference px bounds), sRGB
/// colors for steps taken this turn and later, and the disc's dark rim.
const PATH_DOT: (f32, [f32; 2]) = (0.16, [6.0, 22.0]);
const PATH_STOP: (f32, [f32; 2]) = (0.38, [20.0, 52.0]);
const PATH_NOW: [u8; 4] = [246, 206, 120, 235];
const PATH_LATER: [u8; 4] = [214, 98, 74, 235];
const PATH_RIM: [u8; 4] = [24, 16, 8, 210];
const PATH_NUMBER: [u8; 4] = [30, 20, 10, 255];
/// The round marker's texture side (px): a white disc with a soft edge.
const DISC_SIZE: u32 = 64;

/// The signs of the capital, the mines and the mana sources on the map: their text size,
/// as a share of a tile's on-screen width within a range (reference pixels), how far
/// below the tile's middle they hang, in text heights, and their colors: the edge for
/// the player's, someone else's and nobody's, and the plate.
const SIGN_TEXT: (f32, [f32; 2]) = (0.24, [14.0, 24.0]);
const SIGN_DROP: f32 = 0.5;
const SIGN_PLAYER: [u8; 4] = [190, 140, 86, 255];
const SIGN_ENEMY: [u8; 4] = [196, 72, 52, 255];
const SIGN_NOBODY: [u8; 4] = [96, 88, 80, 255];
const SIGN_FILL: [u8; 4] = [16, 13, 11, 215];
/// How near a tile's middle (tiles) the player's figure takes a site there, walking
/// through or stopping.
const SITE_REACH: f32 = 0.35;

/// The player's capital: its tile, the fighters it keeps there (see
/// [`super::squad_view`] for trading them with a hero standing on it) and its buildings
/// (see [`super::buildings`]).
struct Capital {
    tile: (usize, usize),
    garrison: Garrison,
    buildings: Buildings,
}

impl Capital {
    /// The capital the map places, with its garrison at the start.
    fn placed(placement: &CapitalPlacement) -> Self {
        let mut garrison = Garrison::default();
        fill_placed(&mut garrison, &placement.garrison);
        Self {
            tile: placement.tile,
            garrison,
            buildings: Buildings::default(),
        }
    }

    /// The capital a save holds.
    fn saved(saved: &SavedCapital) -> Self {
        let mut garrison = Garrison::default();
        fill_saved(&mut garrison, &saved.garrison);
        Self {
            tile: (saved.tile[0], saved.tile[1]),
            garrison,
            buildings: Buildings::saved(&saved.buildings, saved.built_this_turn),
        }
    }
}

/// A city the map places, nobody's, with its garrison at the start.
fn placed_city(placement: &CityPlacement) -> City {
    let mut city = City::new(placement.tile, placement.level, None);
    fill_placed(&mut city.garrison, &placement.garrison);
    city
}

/// A city as a save keeps it, on its tile.
fn saved_city(tile: (usize, usize), saved: &SavedCity) -> City {
    let mut city = City::new(tile, saved.level, saved.holder);
    fill_saved(&mut city.garrison, &saved.garrison);
    city
}

/// Fills `garrison` with the units a map places (whole, at the first level).
fn fill_placed(garrison: &mut Garrison, units: &[UnitPlacement]) {
    for unit in units {
        if let Err(error) = garrison.add_named(&unit.kind, &unit.cell, None) {
            tracing::error!(unit = %unit.kind, "a unit is left out of the garrison: {error}");
        }
    }
}

/// Fills `garrison` with the units a save keeps.
fn fill_saved(garrison: &mut Garrison, units: &[SavedUnit]) {
    for unit in units {
        let state = (unit.health, Rank::new(unit.level, unit.experience));
        if let Err(error) = garrison.add_named(&unit.kind, &unit.cell, Some(state)) {
            tracing::error!(unit = %unit.kind, "a unit is left out of the garrison: {error}");
        }
    }
}

/// A place of the player's where a hero stands by a garrison.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Hold {
    Capital,
    /// The city at this index (into `cities`).
    City(usize),
}

/// What the player's figure attacks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    /// The enemy figure at this index (into `figures`).
    Figure(usize),
    /// The garrison of the city at this index (into `cities`).
    City(usize),
}

/// A way the player's figure may take: shown on the map until a second click on its
/// goal sets off.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Plan {
    /// The figure (index into `figures`).
    hero: usize,
    /// The tile clicked: the end of the way, or the enemy to attack there.
    goal: (usize, usize),
    /// The tiles to walk, the figure's own first (and the enemy's last, for an attack).
    tiles: Vec<(usize, usize)>,
}

/// What the screen is showing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// The map: the camera moves, the player's figure takes orders.
    Map,
    /// Fading to black before the battle of figure `hero` (the player's) against
    /// `target`.
    ToBattle { hero: usize, target: Target },
    /// A battle (see [`BattleView`]).
    Battle,
    /// Fading to black on the way back to the map.
    ToMap,
}

/// What the application has to act on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorldEvent {
    /// The player left for the main menu (the fade-out has finished).
    ExitToMenu,
}

/// A pan direction from the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanKey {
    Left,
    Right,
    Up,
    Down,
}

/// A way to turn the camera from the keyboard: the eye circles the screen's center to
/// the left or right.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnKey {
    Left,
    Right,
}

#[derive(Debug, Default, Clone, Copy)]
struct HeldKeys {
    left: bool,
    right: bool,
    up: bool,
    down: bool,
    turn_left: bool,
    turn_right: bool,
}

fn axis(negative: bool, positive: bool) -> f32 {
    f32::from(positive) - f32::from(negative)
}

impl HeldKeys {
    fn direction(self) -> Vec2 {
        Vec2::new(axis(self.left, self.right), axis(self.up, self.down))
    }

    /// -1, 0 or 1: how the held keys turn the camera (positive: the eye to the right).
    fn turn(self) -> f32 {
        axis(self.turn_left, self.turn_right)
    }
}

pub struct WorldScreen {
    kit: Rc<UiKit>,
    map: TerrainMap,
    /// The ground, trees, rocks and buildings.
    scenery: Scenery,
    /// The figures the map places (those whose models loaded).
    figures: Vec<Figure>,
    /// Every loaded figure model, to free on leaving.
    models: Vec<Rc<FigureModel>>,
    /// The 3D layer's image, as the UI sees it.
    scene_texture: TextureSetId,
    camera: IsoCamera,
    /// Where the smooth zoom is heading, and the screen point it zooms about.
    zoom_target: f32,
    zoom_anchor: Vec2,
    viewport: [f32; 2],
    scale: f32,
    display: DisplaySettings,
    language: Language,
    pointer: PointerPosition,
    /// Dialog buttons: hover, press and click.
    router: PointerRouter,
    /// Last pointer position while a right-button drag pans the view.
    drag: Option<Vec2>,
    /// Where the camera's turn is heading (see [`IsoCamera::set_yaw`]), and the last
    /// pointer x while a middle-button drag turns it.
    yaw_target: f32,
    turn_drag: Option<f32>,
    keys: HeldKeys,
    focused: bool,
    exit_dialog: Dialog,
    exit_dialog_open: bool,
    tile_label: LabelId,
    shown_tile: Option<(usize, usize)>,
    /// Tiles of the props placed by hand: figures walk round them.
    prop_tiles: Vec<(usize, usize)>,
    /// Battle-screen pictures of the figure kinds that have one.
    portraits: Vec<(&'static FigureKind, TextureSetId)>,
    mode: Mode,
    /// The player's figure (an index into `figures`) walking up to an enemy or a
    /// guarded city to attack it.
    attack_target: Option<(usize, Target)>,
    /// The selected figure (index into `figures`), marked by a turning ring under it.
    selected: Option<usize>,
    /// The ring's turn, radians.
    ring_angle: f32,
    /// The battle screen (its interface is kept between battles).
    battle: BattleView,
    /// The primary button went down on the map: its release is an order.
    map_click: bool,
    /// Whose turn it is, and the day.
    turns: TurnOrder,
    end_turn_button: StoneButton,
    /// Opens the selected figure's squad.
    squad_button: StoneButton,
    /// Opens the capital's screen, whoever stands there.
    capital_button: StoneButton,
    /// Opens the faction's spell book.
    spells_button: StoneButton,
    squad_view: SquadView,
    /// The capital's buildings, over its screen.
    buildings_view: BuildingsView,
    /// The capital's hiring window, over its screen.
    hire_view: HireView,
    gear_view: GearView,
    /// A hero of the player's choosing a skill for a level it gained.
    skill_view: SkillView,
    /// The faction's spell book, over the map.
    spells_view: SpellsView,
    /// The spells the player's faction knows.
    spellbook: Spellbook,
    /// The player's capital, if the map has one.
    capital: Option<Capital>,
    /// The player's figure walking to the capital or a city: its screen opens as the
    /// figure arrives, if the place is the player's.
    keep_visit: Option<usize>,
    capital_label: LabelId,
    /// The map's gold mines and mana sources, and each one's name label.
    sites: Vec<Site>,
    site_labels: Vec<LabelId>,
    /// The map's cities; each one's sign label, the level it shows and its letters.
    cities: Vec<City>,
    city_signs: Vec<(LabelId, u32, usize)>,
    /// The map's treasures and bags of goods (those taken stay, marked), and each one's
    /// name label.
    treasures: Vec<Treasure>,
    treasure_labels: Vec<LabelId>,
    /// What the last treasure or bag of goods gave, for a while: its text, whether the
    /// label shows it yet, and the seconds it has left.
    find_note: Option<(String, bool)>,
    find_note_left: f32,
    find_note_label: LabelId,
    /// The city whose garrison the battle is against, if it is.
    battle_city: Option<usize>,
    day_label: LabelId,
    shown_day: u32,
    /// The player's treasury (battles bring gold, the capital gold and mana each
    /// turn), and what its labels show: the treasury and the income each turn.
    treasury: Treasury,
    gold_label: LabelId,
    /// A line for each kind of mana, in [`Mana::ALL`] order.
    mana_labels: [LabelId; MANA_KINDS],
    shown_treasury: Option<(Treasury, Treasury)>,
    moves_label: LabelId,
    /// The movement points the label shows (left, per turn), if any.
    shown_moves: Option<[u32; 2]>,
    /// The way the selected figure may take, shown until it sets off.
    plan: Option<Plan>,
    /// A white disc: the plan's markers.
    disc: TextureSetId,
    /// Turn numbers on the plan's markers: label `n` reads `n + 1`.
    turn_labels: Vec<LabelId>,
    /// What the player has seen of the map.
    fog: Fog,
    /// The map's directory under the assets (saves name it).
    map_name: String,
    /// Where saves go; `None` (no config directory) disables saving.
    saves_dir: Option<PathBuf>,
    save_button: StoneButton,
    /// The note after saving ("Game saved" or the failure), seconds it has left, and
    /// the text its label shows.
    save_note: Option<&'static str>,
    save_note_left: f32,
    shown_save_note: Option<&'static str>,
    save_note_label: LabelId,
    /// The pointer is over a button on the map, one that is disabled too (a click there
    /// orders nothing).
    over_hud: bool,
    /// The player's turn began: the autosave is written once nobody walks or fights.
    autosave_due: bool,
    /// How the game ended, once it has, and the dialogs that say so.
    ended: Option<Outcome>,
    victory_dialog: Dialog,
    defeat_dialog: Dialog,
    end_dialog_open: bool,
    /// Black over everything: fades out on entry, back in when leaving.
    fade: Tween,
    leaving: bool,
}

impl WorldScreen {
    /// `scene_texture` shows the 3D layer that `scene` draws into. A new game opens
    /// [`START_MAP`] as its `scenery.toml` sets it; `save` goes on with a saved game
    /// instead. Saves go to `saves_dir`.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        gpu: &GpuContext,
        renderer: &mut UiRenderer,
        scene: &mut SceneRenderer,
        scene_texture: TextureSetId,
        kit: Rc<UiKit>,
        assets_dir: &Path,
        viewport: [u32; 2],
        display: DisplaySettings,
        saves_dir: Option<PathBuf>,
        save: Option<&SaveGame>,
    ) -> Result<Self, MapError> {
        let map_name = save.map_or(START_MAP, |save| save.map.as_str()).to_owned();
        let map_dir = assets_dir.join(&map_name);
        let map = TerrainMap::load(&map_dir.join("map.toml"))?;
        let mut image =
            widgets::load_color(&map_dir.join("terrain.webp"), [1, 1], [70, 90, 60, 255]);
        let max_side = gpu.device().limits().max_texture_dimension_2d;
        if image.width > max_side || image.height > max_side {
            tracing::error!(
                width = image.width,
                height = image.height,
                max_side,
                "terrain image exceeds the GPU's texture size; using a flat color"
            );
            image = crate::engine::assets::RgbaImage::solid(1, 1, [70, 90, 60, 255]);
        }
        // The art should cover the grid at a whole number of texels per tile.
        let expected = image.width as f32 / map.width() as f32 * map.height() as f32;
        if (expected - image.height as f32).abs() > 1.0 && image.width > 1 {
            tracing::warn!(
                width = image.width,
                height = image.height,
                tiles = ?[map.width(), map.height()],
                "terrain image does not match the map's shape; it is stretched"
            );
        }

        let center = (map.width() / 2, map.height() / 2);
        let start = map.nearest(center, Terrain::Plains).unwrap_or(center);
        let config = SceneryConfig::load(&map_dir.join("scenery.toml"));
        // The figures the map places, or those of the save. Each kind's model loads
        // once; a figure whose kind is unknown, whose tile is off the map or whose model
        // fails to load is reported and left out, and one whose model this build lacks
        // (not every model is published) is left out quietly.
        let saved: Vec<FigurePlacement> = save
            .map(|save| {
                save.figures
                    .iter()
                    .map(|figure| FigurePlacement {
                        kind: figure.kind.clone(),
                        tile: (figure.tile[0], figure.tile[1]),
                        player: figure.player,
                        cell: figure.leader_cell.clone(),
                        squad: figure
                            .units
                            .iter()
                            .map(|unit| UnitPlacement {
                                kind: unit.kind.clone(),
                                cell: unit.cell.clone(),
                            })
                            .collect(),
                        // A save's items are its own (see below).
                        items: Vec::new(),
                    })
                    .collect()
            })
            .unwrap_or_default();
        let placements = if save.is_some() {
            &saved[..]
        } else {
            config.figures()
        };
        // The player's capital: the save's, or the map's (a save from before capitals
        // has none of its own).
        let capital = save
            .and_then(|save| save.capital.as_ref())
            .map(Capital::saved)
            .or_else(|| config.capital().map(Capital::placed))
            .filter(|capital| {
                let on_map = map.get(capital.tile.0, capital.tile.1).is_some();
                if !on_map {
                    tracing::error!(tile = ?capital.tile, "the capital stands off the map");
                }
                on_map
            });
        // The gold mines and mana sources, held as the save says (nobody's in a new
        // game).
        let held: &[SavedSite] = save.map_or(&[], |save| &save.sites);
        let sites: Vec<Site> = config
            .sites()
            .iter()
            .filter_map(|placement| {
                let Some(kind) = SiteKind::named(&placement.kind) else {
                    tracing::error!(kind = %placement.kind, "unknown site kind");
                    return None;
                };
                let (x, y) = placement.tile;
                if map.get(x, y).is_none() {
                    tracing::error!(tile = ?placement.tile, "a site stands off the map");
                    return None;
                }
                let holder = held
                    .iter()
                    .find(|saved| saved.tile == [x, y])
                    .map(|saved| saved.holder);
                Some(Site {
                    kind,
                    tile: placement.tile,
                    holder,
                })
            })
            .collect();
        // The cities: as the save keeps them, or as the map places them (in a new game,
        // or a save from before cities).
        let saved_cities: &[SavedCity] = save.map_or(&[], |save| &save.cities);
        let cities: Vec<City> = config
            .cities()
            .iter()
            .filter_map(|placement| {
                let (x, y) = placement.tile;
                if map.get(x, y).is_none() {
                    tracing::error!(tile = ?placement.tile, "a city stands off the map");
                    return None;
                }
                Some(
                    match saved_cities.iter().find(|saved| saved.tile == [x, y]) {
                        Some(saved) => saved_city(placement.tile, saved),
                        None => placed_city(placement),
                    },
                )
            })
            .collect();
        // The treasures and bags of goods, those a save says were taken marked so.
        let taken: &[[usize; 2]] = save.map_or(&[], |save| &save.treasures_taken);
        let treasures: Vec<Treasure> = config
            .treasures()
            .iter()
            .filter_map(|placement| {
                let (x, y) = placement.tile;
                if map.get(x, y).is_none() {
                    tracing::error!(tile = ?placement.tile, "a treasure lies off the map");
                    return None;
                }
                let hoard = placed_hoard(placement);
                if hoard.is_empty() {
                    tracing::error!(tile = ?placement.tile, "a treasure holds nothing");
                    return None;
                }
                Some(Treasure {
                    tile: placement.tile,
                    hoard,
                    taken: taken.contains(&[x, y]),
                })
            })
            .collect();
        // Every kind whose body the game shows, read side by side: reading the models
        // takes most of the time a map needs to open.
        let mut wanted: Vec<&'static FigureKind> = Vec::new();
        let leaders = placements.iter().flat_map(|placement| {
            std::iter::once(placement.kind.as_str())
                .chain(placement.squad.iter().map(|unit| unit.kind.as_str()))
        });
        let kept = capital
            .iter()
            .flat_map(|capital| capital.garrison.units())
            .chain(cities.iter().flat_map(|city| city.garrison.units()))
            .map(|unit| unit.kind);
        // The kinds the capital hires come at any time: their bodies and portraits are
        // ready from the start.
        let hired = FIGHTERS
            .iter()
            .chain(&HEROES)
            .map(|offer| offer.kind)
            .filter(|_| capital.is_some());
        for kind in leaders
            .filter_map(figure::kind_named)
            .chain(kept)
            .chain(hired.clone())
        {
            if !wanted.iter().any(|&known| std::ptr::eq(known, kind))
                && assets_dir.join(kind.model).is_file()
            {
                wanted.push(kind);
            }
        }
        let started = std::time::Instant::now();
        let mut read = FigureModel::read_all(&wanted, assets_dir);
        tracing::info!(
            models = read.len(),
            ms = started.elapsed().as_millis(),
            "figure models read"
        );
        // `kind`'s model on the GPU: as read above, or read now.
        let mut upload = |kind: &'static FigureKind, scene: &mut SceneRenderer| {
            let model = match read
                .iter()
                .position(|(known, _)| std::ptr::eq(*known, kind))
            {
                Some(index) => read.swap_remove(index).1,
                None => FigureModel::read(kind, assets_dir),
            };
            FigureModel::upload(kind, assets_dir, model, gpu.device(), gpu.queue(), scene)
        };
        let mut models: Vec<(&'static FigureKind, Rc<FigureModel>)> = Vec::new();
        let mut figures = Vec::new();
        // For each figure, its index in `placements`.
        let mut placed = Vec::new();
        for (index, placement) in placements.iter().enumerate() {
            let Some(kind) = figure::kind_named(&placement.kind) else {
                tracing::error!(kind = %placement.kind, "unknown figure kind");
                continue;
            };
            if map.get(placement.tile.0, placement.tile.1).is_none() {
                tracing::error!(tile = ?placement.tile, "a figure stands off the map");
                continue;
            }
            if !assets_dir.join(kind.model).is_file() {
                tracing::info!(kind = %placement.kind, "this build has no model for the figure");
                continue;
            }
            let known = models
                .iter()
                .find(|(loaded, _)| std::ptr::eq(*loaded, kind));
            let model = match known {
                Some((_, model)) => Rc::clone(model),
                None => match upload(kind, scene) {
                    Ok(model) => {
                        models.push((kind, Rc::clone(&model)));
                        model
                    }
                    Err(error) => {
                        tracing::error!("a figure cannot be shown: {error}");
                        continue;
                    }
                },
            };
            let mut figure = Figure::new(model, placement.tile, placement.player);
            let state = save.and_then(|save| save.figures.get(index));
            if let Some(state) = state {
                figure.rank = Rank::new(state.level, state.experience);
                figure.skills = saved_skills(&state.skills);
                figure.skill_picks =
                    state.owed_picks(save.map_or(save::SAVE_VERSION, |save| save.version));
            }
            // Its items before its squad, whose leadership they may raise: a save's worn
            // and carried, or those the map gives.
            match state {
                Some(state) => {
                    for item in saved_items(&state.worn) {
                        figure.gear.give(item);
                    }
                    for item in saved_items(&state.bag) {
                        figure.gear.carry(item);
                    }
                }
                None => {
                    for item in saved_items(&placement.items) {
                        figure.gear.give(item);
                    }
                }
            }
            let units: Vec<(u32, Rank)> = state
                .map(|state| {
                    let rank = |unit: &SavedUnit| Rank::new(unit.level, unit.experience);
                    state
                        .units
                        .iter()
                        .map(|unit| (unit.health, rank(unit)))
                        .collect()
                })
                .unwrap_or_default();
            let extra = figure.gear.leadership();
            figure.squad = squad_for(kind, placement, figure.rank.level, extra, &units);
            if let Some(state) = state {
                figure.health = state.health.min(figure.max_health());
                figure.moves = state.moves.min(figure.move_points());
                if state.facing.is_finite() {
                    figure.place(figure.position(), state.facing);
                }
            }
            figures.push(figure);
            placed.push(index);
        }
        // In a new game, enemies start out watching the player's figure.
        if let Some(hero) = figures
            .iter()
            .find(|figure| figure.player && save.is_none())
            .map(Figure::position)
        {
            for enemy in figures.iter_mut().filter(|figure| !figure.player) {
                if let Some(facing) = figure::facing_towards(enemy.position(), hero) {
                    enemy.place(enemy.position(), facing);
                }
            }
        }
        // Portraits for the battle and squad screens, one texture per kind that has
        // one: the figures' and the units' they lead or the capital and cities keep.
        let mut portrait_kinds: Vec<&'static FigureKind> =
            models.iter().map(|(kind, _)| *kind).collect();
        let garrison = capital
            .iter()
            .flat_map(|capital| capital.garrison.units())
            .chain(cities.iter().flat_map(|city| city.garrison.units()));
        let unit_kinds = figures
            .iter()
            .flat_map(|figure| figure.squad.units())
            .chain(garrison)
            .map(|unit| unit.kind);
        for kind in unit_kinds.chain(hired) {
            if !portrait_kinds
                .iter()
                .any(|&known| std::ptr::eq(known, kind))
            {
                portrait_kinds.push(kind);
            }
        }
        // The units' models too, for their bodies in battles (a kind this build has no
        // model for fights as a card only).
        for &kind in &portrait_kinds {
            if models.iter().any(|(loaded, _)| std::ptr::eq(*loaded, kind))
                || !assets_dir.join(kind.model).is_file()
            {
                continue;
            }
            match upload(kind, scene) {
                Ok(model) => models.push((kind, model)),
                Err(error) => tracing::error!("a unit has no body in battles: {error}"),
            }
        }
        let mut portraits = Vec::new();
        for kind in portrait_kinds {
            let Some(file) = kind.portrait else {
                continue;
            };
            let path = assets_dir.join(file);
            if !path.is_file() {
                continue;
            }
            match crate::engine::assets::load_rgba(&path) {
                Ok(image) => portraits.push((
                    kind,
                    renderer.create_texture_set(gpu.device(), gpu.queue(), file, &image, None),
                )),
                Err(error) => tracing::error!("no portrait: {error}"),
            }
        }
        let models: Vec<Rc<FigureModel>> = models.into_iter().map(|(_, model)| model).collect();
        // Props keep clear of where the map places its figures, the same in a new game
        // and a saved one (where the figures may have walked off).
        let reserved: Vec<(usize, usize)> = config
            .figures()
            .iter()
            .map(|placement| placement.tile)
            .chain(config.capital().map(|capital| capital.tile))
            .chain(config.sites().iter().map(|site| site.tile))
            .chain(config.cities().iter().map(|city| city.tile))
            .chain(config.treasures().iter().map(|treasure| treasure.tile))
            .collect();
        // Figures walk round the props placed by hand.
        let prop_tiles = config
            .placed_props()
            .filter_map(|point| map.tile_at(point.x, point.y))
            .collect();
        let scenery = Scenery::new(
            &map,
            &config,
            &reserved,
            image,
            assets_dir,
            gpu.device(),
            gpu.queue(),
            scene,
        );

        let viewport = viewport.map(|side| side as f32);
        let scale = ui_scale(viewport);
        let world = Vec2::new(map.width() as f32, map.height() as f32);
        let mut camera = IsoCamera::new(
            world,
            Vec2::from(viewport),
            START_ZOOM * scale,
            MIN_ZOOM * scale,
            MAX_ZOOM * scale,
        );
        camera.look_at(Vec2::new(start.0 as f32 + 0.5, start.1 as f32 + 0.5));
        if let Some(save) = save {
            camera.look_at(Vec2::from(save.camera));
            if save.camera_yaw.is_finite() {
                camera.set_yaw(save.camera_yaw);
            }
        }
        let language = display.language;
        let mut exit_dialog = Dialog::new(
            renderer,
            "Return to the main menu?",
            ["Main menu", "Cancel"],
        );
        exit_dialog.relabel(renderer, language);
        // Nothing is saved yet: say so before the player leaves.
        exit_dialog.set_message(renderer, language.tr(EXIT_MESSAGE));
        let tile_label = renderer.create_label(
            "",
            TextStyle {
                bold: false,
                align: TextAlign::Left,
            },
        );
        let battle = BattleView::new(renderer, language);
        let end_turn_button = StoneButton::new(renderer, "End turn", true);
        let squad_button = StoneButton::new(renderer, "Squad", false);
        squad_button.relabel(renderer, language);
        let capital_button = StoneButton::new(renderer, "Capital", false);
        capital_button.relabel(renderer, language);
        let squad_view = SquadView::new(renderer, language, SQUAD_VIEW_BASE);
        let buildings_view = BuildingsView::new(renderer, language, BUILDINGS_VIEW_BASE);
        let hire_view = HireView::new(renderer, language, HIRE_VIEW_BASE);
        let gear_view = GearView::new(renderer, language, GEAR_VIEW_BASE);
        let skill_view = SkillView::new(renderer, language, SKILL_VIEW_BASE);
        let spells_button = StoneButton::new(renderer, "Spells", false);
        spells_button.relabel(renderer, language);
        let spells_view = SpellsView::new(renderer, language, PLAYER_MANA, SPELLS_VIEW_BASE);
        let sign_style = TextStyle {
            bold: true,
            align: TextAlign::Center,
        };
        let capital_label = renderer.create_label(language.tr("Capital"), sign_style);
        let site_labels = sites
            .iter()
            .map(|site| renderer.create_label(language.tr(site.kind.name()), sign_style))
            .collect();
        let city_signs = cities
            .iter()
            .map(|city| {
                let text = language.city(city.level());
                let label = renderer.create_label(&text, sign_style);
                (label, city.level(), text.chars().count())
            })
            .collect();
        let treasure_labels = treasures
            .iter()
            .map(|treasure| renderer.create_label(language.tr(treasure.name()), sign_style))
            .collect();
        let find_note_label = renderer.create_label("", sign_style);
        end_turn_button.relabel(renderer, language);
        let save_button = StoneButton::new(renderer, "Save game", saves_dir.is_some());
        save_button.relabel(renderer, language);
        let save_note_label = renderer.create_label(
            "",
            TextStyle {
                bold: true,
                align: TextAlign::Right,
            },
        );
        let right = TextStyle {
            bold: true,
            align: TextAlign::Right,
        };
        let day_label = renderer.create_label(&language.day(1), right);
        let gold_label = renderer.create_label("", right);
        let mana_labels = [(); MANA_KINDS].map(|_| renderer.create_label("", right));
        let moves_label = renderer.create_label(
            "",
            TextStyle {
                bold: false,
                align: TextAlign::Left,
            },
        );
        let end_dialog = |renderer: &mut UiRenderer, title, message| {
            let mut dialog = Dialog::new(renderer, title, ["Main menu", "View the map"]);
            dialog.relabel(renderer, language);
            dialog.set_message(renderer, language.tr(message));
            dialog
        };
        let victory_dialog = end_dialog(renderer, "Victory!", VICTORY_MESSAGE);
        let defeat_dialog = end_dialog(renderer, "Defeat", DEFEAT_MESSAGE);
        let disc = renderer.create_texture_set(
            gpu.device(),
            gpu.queue(),
            "path marker",
            &disc_image(DISC_SIZE),
            None,
        );
        let mut fade = Tween::new(1.0);
        fade.animate_to(0.0, FADE_IN, Easing::EaseOutCubic);
        let (map_width, map_height) = (map.width(), map.height());
        let mut screen = Self {
            kit,
            map,
            scenery,
            figures,
            models,
            scene_texture,
            zoom_target: camera.zoom(),
            zoom_anchor: Vec2::from(viewport) / 2.0,
            yaw_target: camera.yaw(),
            turn_drag: None,
            camera,
            viewport,
            scale,
            display,
            language,
            pointer: PointerPosition::default(),
            router: PointerRouter::default(),
            drag: None,
            keys: HeldKeys::default(),
            focused: true,
            exit_dialog,
            exit_dialog_open: false,
            tile_label,
            shown_tile: None,
            prop_tiles,
            portraits,
            mode: Mode::Map,
            attack_target: None,
            selected: None,
            ring_angle: 0.0,
            battle,
            map_click: false,
            turns: TurnOrder::on_day(
                vec![Controller::Human, Controller::Passive],
                save.map_or(1, |save| save.day),
            ),
            end_turn_button,
            squad_button,
            capital_button,
            spells_button,
            squad_view,
            buildings_view,
            hire_view,
            gear_view,
            skill_view,
            spells_view,
            spellbook: save.map_or_else(Spellbook::default, |save| {
                Spellbook::saved(&save.spells, save.spell_learned_this_turn)
            }),
            capital,
            keep_visit: None,
            capital_label,
            sites,
            site_labels,
            cities,
            city_signs,
            treasures,
            treasure_labels,
            find_note: None,
            find_note_left: 0.0,
            find_note_label,
            battle_city: None,
            day_label,
            shown_day: 0,
            treasury: save.map_or_else(Treasury::default, |save| {
                Treasury::saved(save.gold, &save.mana)
            }),
            gold_label,
            mana_labels,
            shown_treasury: None,
            moves_label,
            shown_moves: None,
            plan: None,
            disc,
            turn_labels: Vec::new(),
            fog: match save {
                Some(save) => Fog::from_rows(map_width, map_height, &save.seen),
                None => Fog::new(map_width, map_height),
            },
            map_name,
            saves_dir,
            save_button,
            save_note: None,
            save_note_left: 0.0,
            shown_save_note: None,
            save_note_label,
            over_hud: false,
            autosave_due: false,
            ended: None,
            victory_dialog,
            defeat_dialog,
            end_dialog_open: false,
            fade,
            leaving: false,
        };
        screen.layout_dialog();
        screen.reveal();
        if let Some(seen) = screen.fog.take_changes() {
            let size = [map_width, map_height].map(|side| side as u32);
            if let Err(problem) = scene.set_sight(gpu.device(), gpu.queue(), size, &seen) {
                tracing::error!("the fog of war cannot be shown: {problem}");
            }
        }
        // The player's figure starts selected, ready for orders (in a saved game, the
        // figure selected when it was saved).
        screen.selected = match save {
            Some(save) => save
                .selected
                .and_then(|selected| placed.iter().position(|&index| index == selected)),
            None => screen.figures.iter().position(|figure| figure.player),
        };
        tracing::info!(
            tiles = ?[screen.map.width(), screen.map.height()],
            zoom = screen.camera.zoom(),
            start = ?start,
            figures = screen.figures.len(),
            day = screen.turns.day(),
            saved = save.is_some(),
            "world map opened"
        );
        Ok(screen)
    }

    /// Frees the GPU resources this screen created; call when leaving it for good.
    pub fn release(self, scene: &mut SceneRenderer) {
        self.scenery.release(scene);
        for model in &self.models {
            model.release(scene);
        }
    }

    pub fn resize(&mut self, viewport: [u32; 2]) {
        self.viewport = viewport.map(|side| side as f32);
        let previous_scale = self.scale;
        self.scale = ui_scale(self.viewport);
        self.camera.set_viewport(Vec2::from(self.viewport));
        // Keep the same view of the world when the UI scale changes with the window.
        if previous_scale > 0.0 && self.scale > 0.0 {
            let ratio = self.scale / previous_scale;
            let center = Vec2::from(self.viewport) / 2.0;
            self.camera.zoom_at(center, self.camera.zoom() * ratio);
        }
        self.zoom_target = self.camera.zoom();
        self.layout_dialog();
        if self.battle.is_fighting() {
            self.battle
                .frame_camera(&mut self.camera, self.scenery.relief());
            self.zoom_target = self.camera.zoom();
        }
        self.refresh_hover();
    }

    /// Display calibration changed (brightness, gamma).
    pub fn set_display(&mut self, display: DisplaySettings) {
        self.display = display;
    }

    pub fn pointer_moved(&mut self, x: f32, y: f32) {
        self.pointer.moved([x, y]);
        let position = Vec2::new(x, y);
        if let Some(last) = self.drag {
            self.camera.pan_screen(position - last);
            self.drag = Some(position);
        }
        if let Some(last) = self.turn_drag {
            // The ground before the eye follows the pointer sideways: dragging right
            // circles the eye to the left.
            self.yaw_target -= (x - last) / self.scale.max(1e-3) * TURN_PER_PIXEL;
            self.turn_drag = Some(x);
        }
        self.refresh_hover();
    }

    pub fn pointer_left(&mut self) {
        self.pointer.left();
        self.refresh_hover();
    }

    pub fn pointer_entered(&mut self) {
        self.pointer.entered();
        self.refresh_hover();
    }

    /// Focus went elsewhere: forget held keys, drags and presses.
    pub fn focus_lost(&mut self) {
        self.focused = false;
        self.keys = HeldKeys::default();
        self.drag = None;
        self.turn_drag = None;
        self.router.reset();
        self.refresh_hover();
    }

    pub fn focus_gained(&mut self) {
        self.focused = true;
    }

    /// Primary button down: presses a dialog or battle button, or starts a click on the
    /// map.
    pub fn pointer_pressed(&mut self) {
        if self.pointer.pressed() {
            self.refresh_hover();
        }
        if self.leaving {
            return;
        }
        let on_button = self.on_map() && (self.router.hovered().is_some() || self.over_hud);
        let squad_open = self.squad_view.is_open();
        let skill_open = self.skill_view.figure().is_some();
        if self.exit_dialog_open
            || self.end_dialog_open
            || self.mode == Mode::Battle
            || squad_open
            || skill_open
            || self.spells_view.is_open()
            || on_button
        {
            self.router.press();
        }
        self.map_click = self.on_map() && !on_button;
    }

    /// Primary button up: clicks the pressed button, or orders the player's figure to
    /// the tile under the pointer (walking there, or up to an enemy to attack it).
    pub fn pointer_released(&mut self) {
        let map_click = std::mem::take(&mut self.map_click);
        let released = self.router.release();
        if self.leaving {
            return;
        }
        if self.exit_dialog_open {
            match released {
                Some(id) if id == EXIT_DIALOG_ID + DIALOG_CONFIRM => self.leave(),
                Some(id) if id == EXIT_DIALOG_ID + DIALOG_CANCEL => self.exit_dialog_open = false,
                _ => {}
            }
        } else if self.end_dialog_open {
            match released {
                Some(id) if id == END_DIALOG_ID + DIALOG_CONFIRM => self.leave(),
                Some(id) if id == END_DIALOG_ID + DIALOG_CANCEL => self.end_dialog_open = false,
                _ => {}
            }
        } else if self.skill_view.figure().is_some() {
            if let Some(skill) = self.skill_view.click(released) {
                self.learn_skill(skill);
            }
        } else if self.spells_view.is_open() {
            match self.spells_view.click(released) {
                Some(SpellsEvent::Back) => self.close_spells(),
                Some(SpellsEvent::Learn(spell)) => self.learn_spell(spell),
                None => {}
            }
        } else if self.gear_view.is_open() {
            match self.gear_view.click(released) {
                Some(GearEvent::Back) => self.close_gear(),
                Some(GearEvent::Wear(index)) => self.regear(|figure| figure.wear(index)),
                Some(GearEvent::TakeOff(place)) => self.regear(|figure| figure.take_off(place)),
                Some(GearEvent::Drink { index, member }) => {
                    self.regear(|figure| figure.drink(index, member).map(|_| ()));
                }
                None => {}
            }
        } else if self.hire_view.is_open() {
            match self.hire_view.click(released) {
                Some(HireEvent::Back) => self.close_hire(),
                Some(HireEvent::Hire(offer)) => self.hire(offer),
                None => {}
            }
        } else if self.buildings_view.is_open() {
            match self.buildings_view.click(released) {
                Some(BuildingsEvent::Back) => self.close_buildings(),
                Some(BuildingsEvent::Build(building)) => self.build(building),
                None => {}
            }
        } else if self.squad_view.is_open() {
            let figure = self.squad_view.figure();
            // With no figure, the capital's screen shows its garrison alone.
            let hold = match figure {
                Some(index) => self.hold_of(index),
                None => Some(Hold::Capital),
            };
            if figure.is_some_and(|index| index >= self.figures.len()) {
                self.close_squad();
            } else {
                let squad = figure
                    .and_then(|index| self.figures.get_mut(index))
                    .map(|figure| &mut figure.squad);
                let garrison = match hold {
                    Some(Hold::Capital) => {
                        self.capital.as_mut().map(|capital| &mut capital.garrison)
                    }
                    Some(Hold::City(city)) => {
                        self.cities.get_mut(city).map(|city| &mut city.garrison)
                    }
                    None => None,
                };
                match self.squad_view.click(released, squad, garrison) {
                    Some(SquadEvent::Close) => self.close_squad(),
                    Some(SquadEvent::Upgrade) => self.upgrade_city(hold),
                    Some(SquadEvent::Buildings) => self.open_buildings(),
                    Some(SquadEvent::Hire(grid, cell)) => {
                        self.open_hire(HireFor::Place(grid, cell));
                    }
                    Some(SquadEvent::HireHero) => self.open_hire(HireFor::Hero),
                    Some(SquadEvent::Gear) => self.open_gear(),
                    None => {}
                }
            }
        } else if self.mode == Mode::Battle {
            if let Some(id) = released
                && self.battle.click(id, &mut self.figures) == Some(BattleEvent::Leave)
            {
                self.leave_battle();
            }
        } else if released == Some(END_TURN_ID) && self.on_map() {
            self.end_turn();
        } else if released == Some(SAVE_ID) && self.can_save() {
            self.save_game(false);
        } else if released == Some(SQUAD_ID) && self.on_map() {
            self.open_squad();
        } else if released == Some(CAPITAL_ID) && self.capital_button.enabled {
            self.open_capital();
        } else if released == Some(SPELLS_ID) && self.on_map() {
            self.open_spells();
        } else if map_click && self.on_map() && self.router.hovered().is_none() {
            self.click_map();
        }
        self.refresh_hover();
    }

    /// Whether the map takes the pointer and keys (no dialog, no battle).
    fn on_map(&self) -> bool {
        self.mode == Mode::Map
            && !self.exit_dialog_open
            && !self.end_dialog_open
            && !self.leaving
            && !self.squad_view.is_open()
            && !self.spells_view.is_open()
            && self.skill_view.figure().is_none()
    }

    /// Right button down: start dragging the map.
    pub fn drag_pressed(&mut self) {
        if self.pointer.pressed() {
            self.refresh_hover();
        }
        if !self.on_map() {
            return;
        }
        self.drag = self.pointer.get().map(Vec2::from);
    }

    pub fn drag_released(&mut self) {
        self.drag = None;
    }

    /// Middle button down: start turning the camera with the pointer.
    pub fn turn_drag_pressed(&mut self) {
        if self.pointer.pressed() {
            self.refresh_hover();
        }
        if !self.on_map() {
            return;
        }
        self.turn_drag = self.pointer.get().map(|[x, _]| x);
    }

    pub fn turn_drag_released(&mut self) {
        self.turn_drag = None;
    }

    pub fn scroll_lines(&mut self, lines: f32) {
        self.zoom_by(lines);
    }

    pub fn scroll_pixels(&mut self, pixels: f32) {
        self.zoom_by(pixels / PIXELS_PER_NOTCH);
    }

    pub fn pan_key(&mut self, key: PanKey, pressed: bool) {
        let held = pressed && self.focused;
        match key {
            PanKey::Left => self.keys.left = held,
            PanKey::Right => self.keys.right = held,
            PanKey::Up => self.keys.up = held,
            PanKey::Down => self.keys.down = held,
        }
    }

    pub fn turn_key(&mut self, key: TurnKey, pressed: bool) {
        let held = pressed && self.focused;
        match key {
            TurnKey::Left => self.keys.turn_left = held,
            TurnKey::Right => self.keys.turn_right = held,
        }
    }

    /// Esc: open the return-to-menu dialog, or close it.
    pub fn back(&mut self) {
        if self.leaving {
            return;
        }
        if self.mode == Mode::Battle && self.battle.close_supplies() {
            self.refresh_hover();
            return;
        }
        if self.gear_view.is_open() {
            self.close_gear();
            return;
        }
        if self.spells_view.is_open() {
            self.close_spells();
            return;
        }
        if self.hire_view.is_open() {
            self.close_hire();
            return;
        }
        if self.buildings_view.is_open() {
            self.close_buildings();
            return;
        }
        if self.squad_view.is_open() {
            self.close_squad();
            return;
        }
        // The dialog that says how the game ended closes first: the map stays.
        if self.end_dialog_open {
            self.end_dialog_open = false;
            self.router.reset();
            self.refresh_hover();
            return;
        }
        self.exit_dialog_open = !self.exit_dialog_open;
        if self.exit_dialog_open {
            self.exit_dialog.show();
            self.keys = HeldKeys::default();
            self.drag = None;
            self.turn_drag = None;
        }
        self.router.reset();
        self.refresh_hover();
    }

    /// Enter / Space: confirm the open dialog, or leave a battle that is over.
    pub fn activate(&mut self) {
        if self.leaving {
            return;
        }
        if self.exit_dialog_open || self.end_dialog_open {
            self.leave();
        } else if self.mode == Mode::Battle && self.battle.activate() == Some(BattleEvent::Leave) {
            self.leave_battle();
        }
    }

    /// A land key (0: the first land): gives the tiles around the hovered one to that
    /// land, unless a dialog is open.
    pub fn land_key(&mut self, land: usize) {
        if !self.on_map() {
            return;
        }
        let Some(tile) = self.hovered_tile() else {
            return;
        };
        if self.scenery.convert_land(tile, CONVERT_RADIUS, land) {
            tracing::info!(tile = ?tile, land = land + 1, "tiles converted");
            // The tile's label names its land: write it again.
            self.shown_tile = None;
        }
    }

    /// Uploads what changed on the GPU side since the last frame (the ground as lands
    /// change, the land the figures have seen); call before [`Self::build_frame`].
    pub fn upload(&mut self, queue: &wgpu::Queue, scene: &mut SceneRenderer) {
        self.scenery.upload(queue, scene);
        if let Some(seen) = self.fog.take_changes()
            && let Err(problem) = scene.update_sight(queue, &seen)
        {
            tracing::error!("the fog of war cannot follow the figures: {problem}");
        }
    }

    /// Reveals the land around the player's figures (as they walk, too).
    fn reveal(&mut self) {
        for figure in self
            .figures
            .iter()
            .filter(|figure| figure.player && !figure.is_gone())
        {
            self.fog.reveal(figure.tile(), fog::SIGHT_RADIUS);
        }
    }

    /// Whether figure `index` is an enemy under the fog of war: not drawn, not picked.
    fn unseen(&self, index: usize) -> bool {
        let figure = &self.figures[index];
        !figure.player && !self.fog.is_seen(figure.tile())
    }

    pub fn update(&mut self, dt: f32) -> Option<WorldEvent> {
        self.fade.update(dt);
        self.scenery.update(dt);
        for figure in self.figures.iter_mut() {
            figure.update(dt);
        }
        self.reveal();
        // Only on the map: in a battle the leaders stand in the formation, which can be
        // over the foe's own tile (a guarded bag) or a site beside it.
        if self.mode == Mode::Map {
            self.take_sites();
            self.take_treasures();
        }
        if self.find_note.is_some() && dt.is_finite() {
            self.find_note_left -= dt.max(0.0);
            if self.find_note_left <= 0.0 {
                self.find_note = None;
            }
        }
        if self.autosave_due && self.can_save() {
            self.autosave_due = false;
            self.save_game(true);
        }
        if dt.is_finite() && dt > 0.0 {
            self.ring_angle = (self.ring_angle + RING_SPEED * dt) % TAU;
        }
        if self.leaving {
            return (self.fade.is_settled() && self.fade.value() >= 1.0)
                .then_some(WorldEvent::ExitToMenu);
        }
        self.advance_mode();
        self.offer_skills();
        self.visit_keep();

        if self.mode == Mode::Map {
            // Smooth zoom: approach the target in log space, about the wheel's anchor.
            let zoom = self.camera.zoom();
            if (zoom - self.zoom_target).abs() > 1e-3 {
                let t = 1.0 - (-ZOOM_SHARPNESS * dt).exp();
                let next = (zoom.ln() + (self.zoom_target.ln() - zoom.ln()) * t).exp();
                let next = if (next - self.zoom_target).abs() < 1e-3 {
                    self.zoom_target
                } else {
                    next
                };
                self.camera.zoom_at(self.zoom_anchor, next);
            }
            // The view holds still under a dialog, the squad screen or a skill choice.
            if !self.exit_dialog_open
                && !self.squad_view.is_open()
                && !self.spells_view.is_open()
                && self.skill_view.figure().is_none()
            {
                let direction = self.keys.direction() + self.edge_direction();
                if direction != Vec2::ZERO {
                    let speed = PAN_SPEED * self.scale * dt;
                    // `pan_screen` follows a drag; moving the view right drags the world
                    // left.
                    self.camera
                        .pan_screen(-direction.normalize_or_zero() * speed);
                }
                self.yaw_target += self.keys.turn() * TURN_SPEED * dt;
            }
            self.turn_towards_target(dt);
        }
        self.refresh_hover();
        let hovered = self.router.hovered();
        let pressed = self.router.pressed_visual();
        self.exit_dialog
            .animate(hovered, pressed, EXIT_DIALOG_ID, dt);
        self.end_turn_button.animate(
            hovered == Some(END_TURN_ID),
            pressed == Some(END_TURN_ID),
            dt,
        );
        self.save_button.enabled = self.can_save();
        self.save_button
            .animate(hovered == Some(SAVE_ID), pressed == Some(SAVE_ID), dt);
        self.squad_button.enabled = self.on_map() && self.squad_figure().is_some();
        self.squad_button
            .animate(hovered == Some(SQUAD_ID), pressed == Some(SQUAD_ID), dt);
        // The capital's screen opens once nobody walks (a hero may be on its way in).
        self.capital_button.enabled = self.on_map()
            && self.capital.is_some()
            && self.attack_target.is_none()
            && !self.figures.iter().any(Figure::is_walking);
        self.capital_button
            .animate(hovered == Some(CAPITAL_ID), pressed == Some(CAPITAL_ID), dt);
        self.spells_button.enabled = self.on_map();
        self.spells_button
            .animate(hovered == Some(SPELLS_ID), pressed == Some(SPELLS_ID), dt);
        if self.spells_view.is_open() {
            self.refresh_spells();
        }
        self.spells_view.animate(hovered, pressed, dt);
        if let Some(index) = self.squad_view.figure() {
            let keep = self.hold_of(index).map(|hold| self.keep_of(hold));
            self.squad_view.set_keep(keep);
        }
        self.squad_view.animate(hovered, pressed, dt);
        if let Some(capital) = &self.capital {
            self.buildings_view
                .refresh(&capital.buildings, self.treasury.gold);
        }
        self.buildings_view.animate(hovered, pressed, dt);
        if self.hire_view.is_open() {
            let standings = self.hire_standings();
            self.hire_view.refresh(standings);
        }
        self.hire_view.animate(hovered, pressed, dt);
        if let Some(figure) = self.gear_figure() {
            self.gear_view.refresh(&self.figures[figure]);
        }
        self.gear_view.animate(hovered, pressed, dt);
        if self.save_note.is_some() && dt.is_finite() {
            self.save_note_left -= dt.max(0.0);
            if self.save_note_left <= 0.0 {
                self.save_note = None;
            }
        }
        let (end_hovered, end_pressed) = if self.exit_dialog_open {
            (None, None)
        } else {
            (hovered, pressed)
        };
        self.victory_dialog
            .animate(end_hovered, end_pressed, END_DIALOG_ID, dt);
        self.defeat_dialog
            .animate(end_hovered, end_pressed, END_DIALOG_ID, dt);
        // The battle runs on behind the exit dialog, its buttons unlit.
        let (battle_hovered, battle_pressed) = if self.exit_dialog_open {
            (None, None)
        } else {
            (hovered, pressed)
        };
        self.battle
            .update(dt, &mut self.figures, battle_hovered, battle_pressed);
        None
    }

    /// Moves between the map and a battle: the player's figure reaching the enemy it
    /// walked up to starts the fade to the battle, and each fade to black, once
    /// complete, swaps the view and fades back out.
    fn advance_mode(&mut self) {
        let faded_in = self.fade.is_settled() && self.fade.value() >= 1.0;
        match self.mode {
            Mode::Map => {
                let Some((hero, target)) = self.attack_target else {
                    return;
                };
                let target_tile = match target {
                    Target::Figure(enemy) => self.figures.get(enemy).map(Figure::tile),
                    Target::City(city) => self.cities.get(city).map(|city| city.tile),
                };
                let Some(target_tile) = target_tile.filter(|_| hero < self.figures.len()) else {
                    self.attack_target = None;
                    return;
                };
                if self.figures[hero].is_walking() {
                    return;
                }
                self.attack_target = None;
                if path::adjacent(self.figures[hero].tile(), target_tile) {
                    self.mode = Mode::ToBattle { hero, target };
                    self.keys = HeldKeys::default();
                    self.drag = None;
                    self.turn_drag = None;
                    self.fade
                        .animate_to(1.0, BATTLE_FADE, Easing::EaseInOutCubic);
                }
            }
            Mode::ToBattle { hero, target } if faded_in => {
                let kit = Rc::clone(&self.kit);
                self.battle.layout(self.scale, self.viewport, &kit);
                self.battle_city = match target {
                    Target::City(city) => Some(city),
                    Target::Figure(_) => None,
                };
                let foe = match target {
                    Target::Figure(enemy) => Foe::Figure(enemy),
                    Target::City(city) => {
                        let city = &self.cities[city];
                        Foe::Garrison {
                            garrison: &city.garrison,
                            tile: city.tile,
                            guard: city.guard(),
                        }
                    }
                };
                self.battle.start(
                    &mut self.figures,
                    hero,
                    foe,
                    self.capital.as_ref().map(|capital| &capital.buildings),
                    &self.models,
                    &self.portraits,
                    &mut self.camera,
                    self.scenery.relief(),
                    &kit,
                );
                self.zoom_target = self.camera.zoom();
                self.yaw_target = self.camera.yaw();
                self.mode = Mode::Battle;
                self.router.reset();
                self.fade.animate_to(0.0, BATTLE_FADE, Easing::EaseOutCubic);
            }
            Mode::ToMap if faded_in => {
                let garrison = self
                    .battle_city
                    .and_then(|city| self.cities.get_mut(city))
                    .map(|city| &mut city.garrison);
                let end = self
                    .battle
                    .finish(&mut self.figures, &mut self.camera, garrison)
                    .unwrap_or_default();
                self.treasury.gold = self.treasury.gold.saturating_add(end.gold);
                // Its garrison beaten, the city is the player's.
                if let Some(city) = self.battle_city.take()
                    && end.garrison_fell
                    && let Some(city) = self.cities.get_mut(city)
                    && city.take(PLAYER_SIDE)
                {
                    tracing::info!(tile = ?city.tile, level = city.level(), "city taken");
                }
                if let Some(fallen) = end.fallen {
                    self.figures.remove(fallen);
                    // The selection follows the figures that stay; a planned way may lead
                    // to the fallen one.
                    self.selected = match self.selected {
                        Some(index) if index == fallen => None,
                        Some(index) if index > fallen => Some(index - 1),
                        other => other,
                    };
                    self.plan = None;
                    tracing::info!(figures = self.figures.len(), "a fallen figure left the map");
                    self.check_outcome();
                }
                self.zoom_target = self.camera.zoom();
                self.yaw_target = self.camera.yaw();
                self.mode = Mode::Map;
                self.router.reset();
                self.shown_tile = None;
                self.fade.animate_to(0.0, BATTLE_FADE, Easing::EaseOutCubic);
            }
            Mode::ToBattle { .. } | Mode::Battle | Mode::ToMap => {}
        }
    }

    /// The battle is over (or the player retreats): fade back to the map.
    fn leave_battle(&mut self) {
        if self.mode != Mode::Battle {
            return;
        }
        self.mode = Mode::ToMap;
        self.router.reset();
        self.fade
            .animate_to(1.0, BATTLE_FADE, Easing::EaseInOutCubic);
    }

    /// A left click on the map: a figure clicked on (its body, or the tile it stands on)
    /// is selected, unless the player's figure is selected and it is an enemy, which it
    /// then plans to attack; the ground clicked plans the player's selected figure's way
    /// there (see [`Self::order`]), and with none selected clears the selection.
    fn click_map(&mut self) {
        let clicked = self.figure_under_pointer().or_else(|| {
            let tile = self.hovered_tile()?;
            (0..self.figures.len())
                .find(|&index| self.figures[index].tile() == tile && !self.unseen(index))
        });
        let commander = self.selected.filter(|&index| self.figures[index].player);
        match (clicked, commander) {
            (Some(index), Some(hero)) if !self.figures[index].player => {
                let tile = self.figures[index].tile();
                self.order(hero, tile);
            }
            (Some(index), _) => {
                if self.selected != Some(index) {
                    self.plan = None;
                }
                self.selected = Some(index);
                self.attack_target = None;
            }
            (None, Some(hero)) => {
                if let Some(tile) = self.hovered_tile() {
                    self.order(hero, tile);
                }
            }
            (None, None) => {
                self.selected = None;
                self.plan = None;
            }
        }
    }

    /// The figure whose body is under the pointer, the one nearest the viewer where
    /// several overlap: a box over each figure from its feet to above its head, half as
    /// wide as tall.
    fn figure_under_pointer(&self) -> Option<usize> {
        let [x, y] = self.pointer.get()?;
        let relief = self.scenery.relief();
        self.figures
            .iter()
            .enumerate()
            .filter(|&(index, figure)| !figure.is_gone() && !self.unseen(index))
            .filter_map(|(index, figure)| {
                let feet = self.camera.point_to_screen(figure.feet(relief));
                let head = self.camera.point_to_screen(figure.above_head(relief));
                let tall = feet.y - head.y;
                let inside = tall > 0.0
                    && (x - feet.x).abs() <= tall * 0.25
                    && y >= head.y
                    && y <= feet.y + tall * 0.08;
                // Lower on screen: nearer the viewer, drawn in front.
                inside.then_some((index, feet.y))
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(index, _)| index)
    }

    /// Orders figure `hero` to `tile` (an enemy's, or a city's someone else holds and
    /// guards: to attack it). The first order to a tile shows the way there; the same
    /// order again sets off: the figure walks the steps this turn's movement points pay
    /// for, and attacks if the points reach the enemy too (see [`turns`]); the rest of
    /// the way stays shown for the turns after. Orders wait while the figure walks; a
    /// tile it cannot reach clears the plan, and so does one under the fog of war,
    /// which no way crosses.
    fn order(&mut self, hero: usize, tile: (usize, usize)) {
        if self.figures[hero].is_walking() {
            return;
        }
        let enemy = self
            .figures
            .iter()
            .position(|figure| !figure.player && figure.tile() == tile)
            .map(Target::Figure);
        // A city someone else holds, guarded, is walked up to and fought, never crossed.
        let guarded = |city: &City| city.holder != Some(PLAYER_SIDE) && !city.unguarded();
        let city = self
            .cities
            .iter()
            .position(|city| city.tile == tile && guarded(city))
            .map(Target::City);
        let target = enemy.or(city);
        let start = self.figures[hero].tile();
        let taken = |at: (usize, usize)| {
            !self.fog.is_seen(at)
                || self.prop_tiles.contains(&at)
                || self
                    .figures
                    .iter()
                    .enumerate()
                    .any(|(index, other)| index != hero && other.tile() == at)
                || self
                    .cities
                    .iter()
                    .any(|city| city.tile == at && guarded(city))
        };
        let found = if target.is_none() && taken(tile) {
            None
        } else {
            path::find_path(&self.map, start, tile, &taken)
        };
        let Some(tiles) = found.filter(|tiles| tiles.len() > 1) else {
            tracing::debug!(?tile, "no way there");
            self.plan = None;
            return;
        };
        let confirmed = self
            .plan
            .as_ref()
            .is_some_and(|plan| plan.hero == hero && plan.goal == tile);
        if !confirmed {
            self.plan = Some(Plan {
                hero,
                goal: tile,
                tiles,
            });
            return;
        }
        let walker = &self.figures[hero];
        let steps = turns::turns_of_steps(&tiles, walker.moves, walker.move_points());
        let now = steps.iter().take_while(|&&turn| turn == 0).count();
        if now == 0 {
            // Nothing left to walk with this turn: the way stays shown.
            self.plan = Some(Plan {
                hero,
                goal: tile,
                tiles,
            });
            return;
        }
        let reached = now == steps.len();
        // The enemy's own tile is not walked onto: reaching it is the attack.
        let attack = target.filter(|_| reached);
        let walked = if attack.is_some() { now - 1 } else { now };
        let figure = &mut self.figures[hero];
        figure.moves = figure
            .moves
            .saturating_sub(turns::cost_of_steps(&tiles, now));
        figure.walk(tiles[1..=walked].iter().copied().map(figure::tile_center));
        tracing::info!(
            steps = walked,
            moves_left = figure.moves,
            attack = attack.is_some(),
            "walking"
        );
        self.attack_target = attack.map(|target| (hero, target));
        let to_keep = self
            .capital
            .as_ref()
            .is_some_and(|capital| capital.tile == tile)
            || self.cities.iter().any(|city| city.tile == tile);
        self.keep_visit = (reached && attack.is_none() && to_keep).then_some(hero);
        self.plan = (!reached).then(|| Plan {
            hero,
            goal: tile,
            tiles: tiles[now..].to_vec(),
        });
    }

    /// "End turn": the sides that begin their turns refill their figures' movement
    /// points (and a hero with respite heals its squad a little); the enemies pass until
    /// the map has an AI.
    fn end_turn(&mut self) {
        let income = self.income();
        for side in self.turns.end_turn() {
            // The side's capital pays as its turn begins.
            if side == PLAYER_SIDE {
                self.treasury.add(income);
                if let Some(capital) = &mut self.capital {
                    capital.buildings.new_turn();
                }
                self.spellbook.new_turn();
                tracing::info!(
                    gold = self.treasury.gold,
                    income = income.gold,
                    mana = self.treasury.mana(PLAYER_MANA),
                    "income paid"
                );
                self.heal_in_keeps();
            }
            for figure in &mut self.figures {
                let figure_side = if figure.player {
                    PLAYER_SIDE
                } else {
                    ENEMY_SIDE
                };
                if figure_side == side {
                    figure.moves = figure.move_points();
                    // Respite: the hero and its squad heal a little as its turn begins.
                    if let Some(percent) = skills::respite(&figure.skills) {
                        let whole = figure.max_health();
                        let regained = skills::share_of(whole, percent);
                        figure.health = figure.health.saturating_add(regained).min(whole);
                        figure.squad.rest(percent);
                    }
                }
            }
        }
        tracing::info!(day = self.turns.day(), "turn ended");
        // The player's turn begins: keep it, in case the game is lost or left (once
        // a walk ordered last turn has ended, see `update`).
        self.autosave_due = true;
    }

    /// As the player's turn begins, the fighters in the capital and the cities heal:
    /// each garrison (a city's nobody holds too) and each of the player's heroes
    /// standing in one of the player's, with its squad, by the share the place gives.
    fn heal_in_keeps(&mut self) {
        if let Some(capital) = &mut self.capital {
            capital.garrison.rest(CAPITAL_HEAL);
        }
        for city in &mut self.cities {
            let heal = city.heal();
            city.garrison.rest(heal);
        }
        for index in 0..self.figures.len() {
            let heal = match self.hold_of(index) {
                Some(Hold::Capital) => CAPITAL_HEAL,
                Some(Hold::City(city)) => self.cities[city].heal(),
                None => continue,
            };
            let figure = &mut self.figures[index];
            let whole = figure.max_health();
            let regained = skills::share_of(whole, heal);
            figure.health = figure.health.saturating_add(regained).min(whole);
            figure.squad.rest(heal);
        }
    }

    /// What comes into the player's treasury as each of its turns begins: its
    /// capital's gold and mana, and its mines', sources' and cities'.
    fn income(&self) -> Treasury {
        let mut income = self
            .capital
            .as_ref()
            .map(|_| Treasury::capital_income(PLAYER_MANA))
            .unwrap_or_default();
        income.add(income_of_sites(&self.sites, PLAYER_SIDE));
        income.add(income_of_cities(&self.cities, PLAYER_SIDE));
        income
    }

    /// The player's figures take the gold mines and mana sources they step on, walking
    /// through or stopping, and the cities nobody guards that they walk into. (The
    /// rival's take none until they walk the map.)
    fn take_sites(&mut self) {
        let figures = &self.figures;
        let stands_on = |tile: (usize, usize)| {
            let middle = figure::tile_center(tile);
            figures.iter().any(|figure| {
                figure.player
                    && !figure.is_gone()
                    && figure.position().distance(middle) < SITE_REACH
            })
        };
        for site in &mut self.sites {
            if stands_on(site.tile) && site.take(PLAYER_SIDE) {
                tracing::info!(kind = %site.kind.key(), tile = ?site.tile, "site taken");
            }
        }
        for city in &mut self.cities {
            if city.holder != Some(PLAYER_SIDE)
                && city.unguarded()
                && stands_on(city.tile)
                && city.take(PLAYER_SIDE)
            {
                tracing::info!(tile = ?city.tile, level = city.level(), "city taken");
            }
        }
    }

    /// The player's figures take the treasures and bags of goods they step on, walking
    /// through or stopping: riches into the treasury, goods into the bag of the figure
    /// that stepped there. (The rival's take none until they walk the map.)
    fn take_treasures(&mut self) {
        for treasure in self.treasures.iter_mut().filter(|treasure| !treasure.taken) {
            let middle = figure::tile_center(treasure.tile);
            let Some(hero) = self.figures.iter_mut().find(|figure| {
                figure.player
                    && !figure.is_gone()
                    && figure.position().distance(middle) < SITE_REACH
            }) else {
                continue;
            };
            if !treasure.take(&mut self.treasury, &mut hero.gear) {
                continue;
            }
            let language = self.language;
            let note = match &treasure.hoard {
                Hoard::Riches(riches) => language.riches_found(*riches),
                Hoard::Goods(items) => {
                    let names: Vec<&str> =
                        items.iter().map(|item| language.tr(item.name)).collect();
                    language.goods_found(&names)
                }
            };
            tracing::info!(tile = ?treasure.tile, kind = treasure.name(), "treasure taken");
            self.find_note = Some((note, false));
            self.find_note_left = FIND_NOTE_TIME;
        }
    }

    /// Whether the game can be saved now: on the map, nobody walking, the game not over.
    fn can_save(&self) -> bool {
        self.saves_dir.is_some()
            && self.on_map()
            && self.ended.is_none()
            && self.attack_target.is_none()
            && !self.figures.iter().any(Figure::is_walking)
    }

    /// The figure whose squad "Squad" opens: the selected one, if it is the player's.
    fn squad_figure(&self) -> Option<usize> {
        self.selected
            .filter(|&index| self.figures.get(index).is_some_and(|figure| figure.player))
    }

    fn open_squad(&mut self) {
        let Some(index) = self.squad_figure() else {
            return;
        };
        let keep = self.hold_of(index).map(|hold| self.keep_of(hold));
        self.show_squad_view(Some(index), keep);
    }

    /// "Capital": the capital's screen, with the squad of the player's hero standing
    /// there (selected), or with its garrison alone.
    fn open_capital(&mut self) {
        if self.capital.is_none() {
            return;
        }
        let hero =
            (0..self.figures.len()).find(|&index| self.hold_of(index) == Some(Hold::Capital));
        if hero.is_some() {
            self.selected = hero;
        }
        self.show_squad_view(hero, Some(self.keep_of(Hold::Capital)));
    }

    /// Opens the squad screen (see [`SquadView::open`]) over the map, which holds still
    /// under it.
    fn show_squad_view(&mut self, figure: Option<usize>, keep: Option<Keep>) {
        self.squad_view.open(figure, keep);
        let kit = Rc::clone(&self.kit);
        self.squad_view.layout(self.scale, self.viewport, &kit);
        self.keys = HeldKeys::default();
        self.drag = None;
        self.turn_drag = None;
        self.router.reset();
        self.refresh_hover();
    }

    fn close_squad(&mut self) {
        self.squad_view.close();
        self.buildings_view.close();
        self.hire_view.close();
        self.gear_view.close();
        self.router.reset();
        self.refresh_hover();
    }

    /// The figure whose equipment is open, if it is open and the figure still stands.
    fn gear_figure(&self) -> Option<usize> {
        self.squad_view
            .figure()
            .filter(|&index| self.gear_view.is_open() && index < self.figures.len())
    }

    /// "Equipment" on the squad screen: the hero's equipment over it.
    fn open_gear(&mut self) {
        let Some(index) = self.squad_view.figure() else {
            return;
        };
        let Some(figure) = self.figures.get(index).filter(|figure| figure.player) else {
            return;
        };
        self.gear_view.open();
        self.gear_view.refresh(figure);
        let kit = Rc::clone(&self.kit);
        self.gear_view.layout(self.scale, self.viewport, &kit);
        self.router.reset();
        self.refresh_hover();
    }

    /// "Back": the squad screen again.
    fn close_gear(&mut self) {
        self.gear_view.close();
        self.router.reset();
        self.refresh_hover();
    }

    /// Changes the gear of the hero whose equipment is open with `change`; a refusal
    /// shows its reason.
    fn regear(&mut self, change: impl FnOnce(&mut Figure) -> Result<(), &'static str>) {
        let Some(index) = self.gear_figure() else {
            self.close_gear();
            return;
        };
        let figure = &mut self.figures[index];
        match change(figure) {
            Ok(()) => {
                tracing::info!(
                    worn = ?figure.gear.worn().map(|item| item.map(|item| item.key)),
                    carried = figure.gear.bag().len(),
                    "gear changed"
                );
                self.gear_view.refresh(figure);
            }
            Err(reason) => self.gear_view.refuse(reason),
        }
    }

    /// An empty place or the empty hero's card on the capital's screen: the hiring
    /// window for it.
    fn open_hire(&mut self, target: HireFor) {
        if self.capital.is_none() {
            return;
        }
        self.hire_view.open(target);
        let standings = self.hire_standings();
        self.hire_view.refresh(standings);
        let kit = Rc::clone(&self.kit);
        self.hire_view.layout(self.scale, self.viewport, &kit);
        self.gear_view.layout(self.scale, self.viewport, &kit);
        self.router.reset();
        self.refresh_hover();
    }

    /// "Back" (or a hire): the capital's screen again.
    fn close_hire(&mut self) {
        self.hire_view.close();
        self.router.reset();
        self.refresh_hover();
    }

    /// Whether each kind of the hiring window can come now, in its cards' order.
    fn hire_standings(&self) -> Vec<Standing> {
        let gold = self.treasury.gold;
        match self.hire_view.target() {
            None => Vec::new(),
            Some(HireFor::Hero) => {
                let occupied = self.capital_occupied();
                HEROES
                    .iter()
                    .map(|offer| hire::hero_standing(offer, gold, occupied))
                    .collect()
            }
            Some(HireFor::Place(grid, cell)) => {
                let squad = self
                    .squad_view
                    .figure()
                    .and_then(|index| self.figures.get(index))
                    .map(|figure| &figure.squad);
                let garrison = self.capital.as_ref().map(|capital| &capital.garrison);
                FIGHTERS
                    .iter()
                    .map(|offer| {
                        let room = match (grid, squad, garrison) {
                            (Grid::Squad, Some(squad), _) => squad.room_for(offer.kind, cell),
                            (Grid::Garrison, _, Some(garrison)) => {
                                garrison.room_for(offer.kind, cell)
                            }
                            _ => return Standing::NoRoom(hire::TAKEN),
                        };
                        hire::standing(offer, room, gold)
                    })
                    .collect()
            }
        }
    }

    /// Whether a figure stands on the capital's tile: a new hero cannot come out there.
    fn capital_occupied(&self) -> bool {
        self.capital.as_ref().is_some_and(|capital| {
            self.figures
                .iter()
                .any(|figure| !figure.is_gone() && figure.tile() == capital.tile)
        })
    }

    /// "Hire" in the hiring window: `offer` comes for its gold, a fighter into the place
    /// the window is for, a hero onto the capital's tile.
    fn hire(&mut self, offer: &'static Offer) {
        let target = self.hire_view.target();
        let ranks = match target {
            Some(HireFor::Hero) => {
                self.hire_hero(offer);
                return;
            }
            Some(HireFor::Place(Grid::Garrison, _)) => self
                .capital
                .as_mut()
                .map(|capital| Ranks::Garrison(&mut capital.garrison)),
            Some(HireFor::Place(Grid::Squad, _)) => self
                .squad_view
                .figure()
                .and_then(|index| self.figures.get_mut(index))
                .map(|figure| Ranks::Squad(&mut figure.squad)),
            None => None,
        };
        let (Some(mut ranks), Some(HireFor::Place(grid, cell))) = (ranks, target) else {
            return;
        };
        match ranks.hire(offer, cell, &mut self.treasury) {
            Ok(()) => {
                tracing::info!(
                    kind = offer.kind.name,
                    into = ?grid,
                    cell = %cell.name(),
                    gold = self.treasury.gold,
                    "fighter hired"
                );
                self.close_hire();
            }
            Err(standing) => tracing::warn!(kind = offer.kind.name, ?standing, "not hired"),
        }
    }

    /// A hero of `offer`'s kind comes out onto the capital's tile, at the first level and
    /// leading nobody, if nobody stands there and the treasury pays; the capital's screen
    /// then shows its squad, and it is selected.
    fn hire_hero(&mut self, offer: &'static Offer) {
        let Some(tile) = self.capital.as_ref().map(|capital| capital.tile) else {
            return;
        };
        let standing = hire::hero_standing(offer, self.treasury.gold, self.capital_occupied());
        if standing != Standing::Ready {
            tracing::warn!(kind = offer.kind.name, ?standing, "no hero hired");
            return;
        }
        let Some(model) = self
            .models
            .iter()
            .find(|model| std::ptr::eq(model.kind(), offer.kind))
        else {
            tracing::error!(kind = offer.kind.name, "the hero has no model to come with");
            return;
        };
        self.figures.push(Figure::new(Rc::clone(model), tile, true));
        let hero = self.figures.len() - 1;
        self.treasury.gold -= offer.price;
        self.selected = Some(hero);
        self.plan = None;
        tracing::info!(
            kind = offer.kind.name,
            tile = ?tile,
            gold = self.treasury.gold,
            "hero hired"
        );
        self.hire_view.close();
        self.show_squad_view(Some(hero), Some(self.keep_of(Hold::Capital)));
    }

    /// "Buildings" on the capital's screen: its buildings over it.
    fn open_buildings(&mut self) {
        let Some(capital) = &self.capital else {
            return;
        };
        self.buildings_view
            .refresh(&capital.buildings, self.treasury.gold);
        self.buildings_view.open();
        self.router.reset();
        self.refresh_hover();
    }

    /// "Back": the capital's screen again.
    fn close_buildings(&mut self) {
        self.buildings_view.close();
        self.router.reset();
        self.refresh_hover();
    }

    /// "Spells" on the map: the faction's spell book over it.
    fn open_spells(&mut self) {
        self.refresh_spells();
        self.spells_view.open();
        self.router.reset();
        self.refresh_hover();
    }

    /// "Back" or Esc: the map again.
    fn close_spells(&mut self) {
        self.spells_view.close();
        self.router.reset();
        self.refresh_hover();
    }

    /// Where each spell stands: with no capital, only the spells no building opens can
    /// be learned.
    fn refresh_spells(&mut self) {
        let none = Buildings::default();
        let buildings = self
            .capital
            .as_ref()
            .map_or(&none, |capital| &capital.buildings);
        self.spells_view
            .refresh(&self.spellbook, buildings, &self.treasury);
    }

    /// "Learn": the faction learns `spell`, if it may and the treasury holds the mana.
    fn learn_spell(&mut self, spell: &'static Spell) {
        let none = Buildings::default();
        let buildings = self
            .capital
            .as_ref()
            .map_or(&none, |capital| &capital.buildings);
        match self.spellbook.learn(spell, buildings, &mut self.treasury) {
            Ok(()) => tracing::info!(
                spell = spell.key,
                mana = self.treasury.mana(spell.mana),
                "spell learned"
            ),
            Err(standing) => tracing::warn!(spell = spell.key, ?standing, "not learned"),
        }
        self.refresh_spells();
        self.refresh_hover();
    }

    /// "Build": `building` goes up in the capital, if it may and the treasury pays.
    fn build(&mut self, building: &'static Building) {
        let Some(capital) = &mut self.capital else {
            return;
        };
        match capital.buildings.build(building, &mut self.treasury) {
            Ok(()) => tracing::info!(
                building = building.key,
                gold = self.treasury.gold,
                "building built"
            ),
            Err(standing) => tracing::warn!(building = building.key, ?standing, "not built"),
        }
        self.buildings_view
            .refresh(&capital.buildings, self.treasury.gold);
        self.refresh_hover();
    }

    /// Where figure `index` stands by a garrison: in the capital, or a city of the
    /// player's, if it is the player's.
    fn hold_of(&self, index: usize) -> Option<Hold> {
        let figure = self.figures.get(index)?;
        if !figure.player || figure.is_gone() {
            return None;
        }
        let tile = figure.tile();
        if self
            .capital
            .as_ref()
            .is_some_and(|capital| capital.tile == tile)
        {
            return Some(Hold::Capital);
        }
        self.cities
            .iter()
            .position(|city| city.tile == tile && city.holder == Some(PLAYER_SIDE))
            .map(Hold::City)
    }

    /// What the squad screen tells of `hold`.
    fn keep_of(&self, hold: Hold) -> Keep {
        match hold {
            Hold::Capital => Keep::Capital { heal: CAPITAL_HEAL },
            Hold::City(index) => {
                let city = &self.cities[index];
                let price = city.price();
                Keep::City {
                    level: city.level(),
                    gold: city.income().gold,
                    heal: city.heal(),
                    guard: city.guard(),
                    price,
                    affordable: price.is_some_and(|price| self.treasury.gold >= price),
                }
            }
        }
    }

    /// "Upgrade" on a city's screen: the city grows a level, if the treasury pays.
    fn upgrade_city(&mut self, hold: Option<Hold>) {
        let Some(Hold::City(index)) = hold else {
            return;
        };
        let Some(city) = self.cities.get_mut(index) else {
            return;
        };
        if city.grow(&mut self.treasury) {
            tracing::info!(
                tile = ?city.tile,
                level = city.level(),
                gold = self.treasury.gold,
                "city upgraded"
            );
        }
    }

    /// Once the player's figure ordered to the capital or a city has arrived (and the
    /// map is free of other windows), its screen opens if the place is the player's:
    /// its garrison beside the squad.
    fn visit_keep(&mut self) {
        let Some(hero) = self.keep_visit else {
            return;
        };
        if self.figures.get(hero).is_some_and(Figure::is_walking) || !self.on_map() {
            return;
        }
        self.keep_visit = None;
        if let Some(hold) = self.hold_of(hero) {
            tracing::info!(?hold, "the hero is in its keep");
            self.selected = Some(hero);
            self.open_squad();
        }
    }

    /// Heroes that gained levels choose their skills once the map is free of other
    /// windows: an AI hero at once, the player's in the skill window (one hero and one
    /// level at a time).
    fn offer_skills(&mut self) {
        if !self.on_map() {
            return;
        }
        for figure in self.figures.iter_mut().filter(|figure| !figure.player) {
            while figure.skill_picks > 0 {
                let offered = skills::offer(&figure.skills, clock_seed());
                let Some(skill) = skills::ai_pick(&offered) else {
                    figure.skill_picks = 0;
                    break;
                };
                figure.learn(skill);
                tracing::info!(
                    skill = skill.key(),
                    kind = figure.kind().name,
                    "an enemy hero learned a skill"
                );
            }
        }
        let Some(index) = self
            .figures
            .iter()
            .position(|figure| figure.player && figure.skill_picks > 0)
        else {
            return;
        };
        let offered = skills::offer(&self.figures[index].skills, clock_seed());
        if offered.is_empty() {
            // Every skill is learned: nothing is left to choose.
            self.figures[index].skill_picks = 0;
            return;
        }
        self.skill_view.open(index, offered);
        self.keys = HeldKeys::default();
        self.drag = None;
        self.turn_drag = None;
        self.router.reset();
        self.refresh_hover();
    }

    /// The player chose `skill` in the skill window: the hero learns it, and the next
    /// choice opens if it has more levels to choose for.
    fn learn_skill(&mut self, skill: Skill) {
        let Some(index) = self.skill_view.figure() else {
            return;
        };
        self.skill_view.close();
        if let Some(figure) = self.figures.get_mut(index) {
            figure.learn(skill);
            tracing::info!(
                skill = skill.key(),
                level = figure.rank.level,
                picks_left = figure.skill_picks,
                "skill learned"
            );
        }
        self.router.reset();
        self.offer_skills();
        self.refresh_hover();
    }

    /// Writes the game as a new save, or over the autosave; a note says how a save the
    /// player asked for went.
    fn save_game(&mut self, autosave: bool) {
        let Some(dir) = self.saves_dir.clone() else {
            return;
        };
        let state = self.snapshot();
        let written = if autosave {
            save::write_autosave(&dir, &state)
        } else {
            save::write_new(&dir, &state)
        };
        let note = match written {
            Ok(path) => {
                tracing::info!(path = %path.display(), day = state.day, autosave, "game saved");
                SAVED_NOTE
            }
            Err(error) => {
                tracing::error!("{error}");
                SAVE_FAILED_NOTE
            }
        };
        if !autosave || note == SAVE_FAILED_NOTE {
            self.save_note = Some(note);
            self.save_note_left = SAVE_NOTE_TIME;
        }
    }

    /// The game as a save: the figures still standing, what was seen, the view.
    fn snapshot(&self) -> SaveGame {
        let mut figures = Vec::new();
        let mut selected = None;
        for (index, figure) in self.figures.iter().enumerate() {
            let Some(kind) = figure::kind_name(figure.kind()).filter(|_| !figure.is_gone()) else {
                continue;
            };
            if self.selected == Some(index) {
                selected = Some(figures.len());
            }
            let (x, y) = figure.tile();
            let units = saved_units(figure.squad.units());
            figures.push(SavedFigure {
                kind: kind.to_owned(),
                tile: [x, y],
                player: figure.player,
                facing: figure.facing(),
                health: figure.health,
                level: figure.rank.level,
                experience: figure.rank.experience,
                moves: figure.moves,
                leader_cell: Some(figure.squad.leader_cell().name()),
                skills: figure
                    .skills
                    .iter()
                    .map(|skill| skill.key().to_owned())
                    .collect(),
                skill_picks: figure.skill_picks,
                worn: figure
                    .gear
                    .worn()
                    .iter()
                    .flatten()
                    .map(|item| item.key.to_owned())
                    .collect(),
                bag: figure
                    .gear
                    .bag()
                    .iter()
                    .map(|item| item.key.to_owned())
                    .collect(),
                units,
            });
        }
        let capital = self.capital.as_ref().map(|capital| SavedCapital {
            tile: [capital.tile.0, capital.tile.1],
            garrison: saved_units(capital.garrison.units()),
            buildings: capital.buildings.keys(),
            built_this_turn: capital.buildings.built_this_turn(),
        });
        SaveGame {
            version: save::SAVE_VERSION,
            map: self.map_name.clone(),
            saved_at: save::now(),
            day: self.turns.day(),
            gold: self.treasury.gold,
            camera: self.camera.center().to_array(),
            camera_yaw: self.yaw_target,
            selected,
            seen: self.fog.to_rows(),
            figures,
            mana: self.treasury.saved_mana(),
            capital,
            sites: self
                .sites
                .iter()
                .filter_map(|site| {
                    Some(SavedSite {
                        tile: [site.tile.0, site.tile.1],
                        holder: site.holder?,
                    })
                })
                .collect(),
            cities: self
                .cities
                .iter()
                .map(|city| SavedCity {
                    tile: [city.tile.0, city.tile.1],
                    holder: city.holder,
                    level: city.level(),
                    garrison: saved_units(city.garrison.units()),
                })
                .collect(),
            treasures_taken: self
                .treasures
                .iter()
                .filter(|treasure| treasure.taken)
                .map(|treasure| [treasure.tile.0, treasure.tile.1])
                .collect(),
            spells: self.spellbook.keys(),
            spell_learned_this_turn: self.spellbook.learned_this_turn(),
        }
    }

    /// After a figure falls: once a side has none left, the dialog says how the game
    /// ended (once; the player may stay on the map after it).
    fn check_outcome(&mut self) {
        if self.ended.is_some() {
            return;
        }
        let players = self.figures.iter().map(|figure| figure.player);
        let Some(outcome) = turns::outcome(players, self.capital.is_some()) else {
            return;
        };
        self.ended = Some(outcome);
        self.end_dialog_open = true;
        self.end_dialog_mut().show();
        self.keys = HeldKeys::default();
        self.drag = None;
        self.turn_drag = None;
        tracing::info!(?outcome, day = self.turns.day(), "the game is over");
    }

    fn end_dialog(&self) -> &Dialog {
        match self.ended {
            Some(Outcome::Defeat) => &self.defeat_dialog,
            _ => &self.victory_dialog,
        }
    }

    fn end_dialog_mut(&mut self) -> &mut Dialog {
        match self.ended {
            Some(Outcome::Defeat) => &mut self.defeat_dialog,
            _ => &mut self.victory_dialog,
        }
    }

    /// Smooth turn: the camera's yaw approaches its target, the closer the faster (the
    /// same `dt` makes the same progress at any frame rate).
    fn turn_towards_target(&mut self, dt: f32) {
        // Both are kept within a few turns of zero, so many turns lose no precision.
        let whole = (self.yaw_target / TAU).trunc() * TAU;
        if whole != 0.0 {
            self.yaw_target -= whole;
            self.camera.set_yaw(self.camera.yaw() - whole);
        }
        let yaw = self.camera.yaw();
        if (yaw - self.yaw_target).abs() <= 1e-4 {
            return;
        }
        let t = 1.0 - (-TURN_SHARPNESS * dt.max(0.0)).exp();
        let next = yaw + (self.yaw_target - yaw) * t;
        self.camera
            .set_yaw(if (next - self.yaw_target).abs() <= 1e-4 {
                self.yaw_target
            } else {
                next
            });
    }

    /// The UI frame, and the 3D layer's models in `scene`.
    pub fn build_frame(
        &mut self,
        renderer: &mut UiRenderer,
        frame: &mut UiFrame,
        scene: &mut SceneFrame,
    ) {
        let kit = Rc::clone(&self.kit);
        frame.group_opacity = 1.0;
        let hovered_tile = self.hovered_tile();
        self.scenery.face_camera(self.camera.yaw());
        // The ring: under the selected figure on the map, under whoever's move it is in
        // a battle; gold for the player's, red for an enemy.
        let marked = match self.mode {
            Mode::Map | Mode::ToBattle { .. } => self
                .selected
                .and_then(|index| self.figures.get(index))
                .map(|figure| (figure.position(), figure.player)),
            Mode::Battle | Mode::ToMap => self.battle.active_ring(&self.figures),
        };
        let ring = marked.map(|(center, player)| GroundRing {
            center,
            radius: RING_RADIUS,
            angle: self.ring_angle,
            color: if player { RING_GOLD } else { RING_ENEMY },
        });
        self.scenery.draw(&self.camera, hovered_tile, ring, scene);
        scene.view.fog = true;
        let fighting = self.battle.is_fighting();
        for (index, figure) in self.figures.iter_mut().enumerate() {
            if !figure.player && !self.fog.is_seen(figure.tile()) {
                continue;
            }
            // A battle shows the two squads only.
            if fighting && !self.battle.is_leader(index) {
                continue;
            }
            figure.draw(&self.camera, self.scenery.relief(), scene);
        }
        // The units fighting a battle beside their leaders.
        for troop in self.battle.troops_mut() {
            troop.draw(&self.camera, self.scenery.relief(), scene);
        }
        // The whole map is the 3D layer's image.
        let viewport = Vec2::from(self.viewport);
        widgets::push_image(
            &mut frame.background,
            self.scene_texture,
            Rect::new(0.0, 0.0, viewport.x, viewport.y),
            FULL_UV,
            game_image_material(&self.display),
        );
        if hovered_tile != self.shown_tile {
            self.shown_tile = hovered_tile;
            // The terrain, the land (on maps with more than one) and the tile.
            let lands = self.scenery.lands().filter(|lands| lands.count() > 1);
            // What lies under the fog of war is not told.
            let text = hovered_tile
                .filter(|&tile| self.fog.is_seen(tile))
                .and_then(|(x, y)| self.map.get(x, y).map(|terrain| (x, y, terrain)))
                .map(|(x, y, terrain)| {
                    let land = lands
                        .and_then(|lands| lands.get(x, y))
                        .map(|land| format!(" · {}", self.language.land(land + 1)))
                        .unwrap_or_default();
                    // The capital, mine, mana source, city, treasure or bag of goods there.
                    let place = self
                        .capital
                        .as_ref()
                        .filter(|capital| capital.tile == (x, y))
                        .map(|_| self.language.tr("Capital").to_owned())
                        .or_else(|| {
                            self.sites
                                .iter()
                                .find(|site| site.tile == (x, y))
                                .map(|site| self.language.tr(site.kind.name()).to_owned())
                        })
                        .or_else(|| {
                            self.cities
                                .iter()
                                .find(|city| city.tile == (x, y))
                                .map(|city| self.language.city(city.level()))
                        })
                        .or_else(|| {
                            self.treasures
                                .iter()
                                .find(|treasure| !treasure.taken && treasure.tile == (x, y))
                                .map(|treasure| self.language.tr(treasure.name()).to_owned())
                        })
                        .map(|name| format!(" · {name}"))
                        .unwrap_or_default();
                    format!(
                        "{}{land}{place} · {}, {}",
                        self.language.tr(terrain.name()),
                        x + 1,
                        y + 1
                    )
                })
                .unwrap_or_default();
            renderer.set_label_text(self.tile_label, &text);
        }
        // (The squad screen covers the map, and its label.)
        if self.shown_tile.is_some() && !self.squad_view.is_open() {
            let [x, bottom, h] = TILE_INFO;
            let rect = Rect::new(
                (x * self.scale).round(),
                (self.viewport[1] - (bottom + h) * self.scale).round(),
                (600.0 * self.scale).round(),
                (h * self.scale).round(),
            );
            widgets::push_label(
                frame,
                self.tile_label,
                rect,
                (TILE_INFO_TEXT_SIZE * self.scale).round(),
                palette::TEXT,
                true,
            );
        }

        if matches!(self.mode, Mode::Battle | Mode::ToMap) {
            self.battle.draw(
                renderer,
                frame,
                &kit,
                &self.camera,
                self.scenery.relief(),
                &self.figures,
            );
        } else if let Some(figure) = self
            .skill_view
            .figure()
            .and_then(|index| self.figures.get(index))
        {
            let hovered = self.router.hovered();
            self.skill_view.draw(renderer, frame, &kit, figure, hovered);
        } else if let Some(figure) = self.gear_figure() {
            let hovered = self.router.hovered();
            self.gear_view
                .draw(renderer, frame, &kit, &self.figures[figure], hovered);
        } else if self.hire_view.is_open() {
            self.hire_view
                .draw(renderer, frame, &kit, self.treasury.gold, &self.portraits);
        } else if self.spells_view.is_open() {
            self.spells_view.draw(renderer, frame, &kit, &self.treasury);
        } else if self.buildings_view.is_open() {
            self.buildings_view
                .draw(renderer, frame, &kit, self.treasury.gold);
        } else if self.squad_view.is_open() {
            let hovered = self.router.hovered();
            let figure = self
                .squad_view
                .figure()
                .and_then(|index| self.figures.get(index));
            // With no figure, the capital's garrison shows alone.
            let hold = match self.squad_view.figure() {
                Some(index) => self.hold_of(index),
                None => Some(Hold::Capital),
            };
            let garrison = match hold {
                Some(Hold::Capital) => self.capital.as_ref().map(|capital| &capital.garrison),
                Some(Hold::City(city)) => self.cities.get(city).map(|city| &city.garrison),
                None => None,
            };
            self.squad_view.draw(
                renderer,
                frame,
                &kit,
                figure,
                garrison,
                &self.portraits,
                hovered,
            );
        } else {
            self.draw_signs(renderer, frame, &kit);
            self.draw_plan(renderer, frame);
            self.draw_hud(renderer, frame, &kit);
        }

        if self.end_dialog_open {
            self.end_dialog().draw(frame, &kit);
        }
        if self.exit_dialog_open {
            self.exit_dialog.draw(frame, &kit);
        }
        let fade = self.fade.value();
        if fade > 0.0 {
            let alpha = (fade * 255.0).round() as u8;
            widgets::push_flat(
                &mut frame.overlay_sprites,
                &kit,
                Rect::new(0.0, 0.0, self.viewport[0], self.viewport[1]),
                [0, 0, 0, alpha],
            );
        }
    }

    /// The signs of the capital, of the gold mines and mana sources, of the cities and of
    /// the treasures and bags of goods still lying that the player has seen (until they
    /// have looks of their own): each name on a plate hung under its tile's middle, edged
    /// in gold when the player holds it.
    fn draw_signs(&mut self, renderer: &mut UiRenderer, frame: &mut UiFrame, kit: &UiKit) {
        // A city that grew says so.
        for (city, sign) in self.cities.iter().zip(&mut self.city_signs) {
            if sign.1 != city.level() {
                let text = self.language.city(city.level());
                renderer.set_label_text(sign.0, &text);
                *sign = (sign.0, city.level(), text.chars().count());
            }
        }
        let (across, [low, high]) = SIGN_TEXT;
        let text = (self.camera.zoom() * across)
            .clamp(low * self.scale, high * self.scale)
            .round();
        let letters_of = |name: &'static str| self.language.tr(name).chars().count();
        let capital = self.capital.as_ref().map(|capital| {
            (
                capital.tile,
                self.capital_label,
                letters_of("Capital"),
                Some(PLAYER_SIDE),
            )
        });
        let sites = self
            .sites
            .iter()
            .zip(&self.site_labels)
            .map(|(site, &label)| (site.tile, label, letters_of(site.kind.name()), site.holder));
        let cities = self
            .cities
            .iter()
            .zip(&self.city_signs)
            .map(|(city, &(label, _, letters))| (city.tile, label, letters, city.holder));
        let treasures = self
            .treasures
            .iter()
            .zip(&self.treasure_labels)
            .filter(|(treasure, _)| !treasure.taken)
            .map(|(treasure, &label)| (treasure.tile, label, letters_of(treasure.name()), None));
        for (tile, label, letters, holder) in capital
            .into_iter()
            .chain(sites)
            .chain(cities)
            .chain(treasures)
        {
            if !self.fog.is_seen(tile) {
                continue;
            }
            let point = figure::tile_center(tile);
            let relief = self.scenery.relief();
            let world = Vec3::new(point.x, relief.height(point.x, point.y), point.y);
            let center = self.camera.point_to_screen(world);
            // A letter takes about half the text size, with room at the sides.
            let letters = letters as f32;
            let (w, h) = (
                (text * (0.56 * letters + 1.4)).round(),
                (text * 1.5).round(),
            );
            let rect = Rect::new(
                (center.x - w / 2.0).round(),
                (center.y + text * SIGN_DROP).round(),
                w,
                h,
            );
            let view = Rect::new(
                -w,
                -h,
                self.viewport[0] + 2.0 * w,
                self.viewport[1] + 2.0 * h,
            );
            if !view.contains(rect.x, rect.y) {
                continue;
            }
            let (border, color) = match holder {
                Some(PLAYER_SIDE) => (SIGN_PLAYER, palette::HEADING),
                Some(_) => (SIGN_ENEMY, palette::TEXT),
                None => (SIGN_NOBODY, palette::TEXT),
            };
            draw_frame(frame, kit, rect, self.scale, border, SIGN_FILL);
            widgets::push_label(frame, label, rect, text, color, true);
        }
    }

    /// The selected figure's planned way: a dot on each tile it crosses, gold for this
    /// turn and red for later ones, and a numbered disc where each turn's walk ends.
    fn draw_plan(&mut self, renderer: &mut UiRenderer, frame: &mut UiFrame) {
        let Some(plan) = self
            .plan
            .as_ref()
            .filter(|plan| Some(plan.hero) == self.selected)
        else {
            return;
        };
        let Some(hero) = self.figures.get(plan.hero) else {
            return;
        };
        let steps = turns::turns_of_steps(&plan.tiles, hero.moves, hero.move_points());
        let relief = self.scenery.relief();
        let size = |(across, [low, high]): (f32, [f32; 2])| {
            (self.camera.zoom() * across).clamp(low * self.scale, high * self.scale)
        };
        let (dot, stop) = (size(PATH_DOT), size(PATH_STOP));
        let margin = stop;
        let view = Rect::new(
            -margin,
            -margin,
            self.viewport[0] + 2.0 * margin,
            self.viewport[1] + 2.0 * margin,
        );
        let disc = |sprites: &mut Vec<_>, center: Vec2, side: f32, color: [u8; 4]| {
            widgets::push_image(
                sprites,
                self.disc,
                Rect::new(center.x - side / 2.0, center.y - side / 2.0, side, side),
                FULL_UV,
                SpriteMaterial::tinted(color),
            );
        };
        for (index, (&tile, &turn)) in plan.tiles[1..].iter().zip(&steps).enumerate() {
            let point = figure::tile_center(tile);
            let world = Vec3::new(point.x, relief.height(point.x, point.y), point.y);
            let center = self.camera.point_to_screen(world);
            if !view.contains(center.x, center.y) {
                continue;
            }
            let color = if turn == 0 { PATH_NOW } else { PATH_LATER };
            let ends_turn = steps.get(index + 1) != Some(&turn);
            if !ends_turn {
                disc(&mut frame.group_sprites, center, dot, color);
                continue;
            }
            disc(&mut frame.group_sprites, center, stop, PATH_RIM);
            disc(&mut frame.group_sprites, center, stop * 0.8, color);
            let number = turn as usize;
            while self.turn_labels.len() <= number {
                let text = (self.turn_labels.len() + 1).to_string();
                self.turn_labels.push(renderer.create_label(
                    &text,
                    TextStyle {
                        bold: true,
                        align: TextAlign::Center,
                    },
                ));
            }
            let text_size = (stop * 0.5).round();
            widgets::push_label(
                frame,
                self.turn_labels[number],
                Rect::new(
                    (center.x - stop / 2.0).round(),
                    (center.y - text_size * 0.62).round(),
                    stop.round(),
                    (text_size * 1.3).round(),
                ),
                text_size,
                PATH_NUMBER,
                false,
            );
        }
    }

    /// The day (top right), the selected figure's movement points (bottom left, above
    /// the tile's name) and "End turn" (bottom right).
    fn draw_hud(&mut self, renderer: &mut UiRenderer, frame: &mut UiFrame, kit: &UiKit) {
        let day = self.turns.day();
        if day != self.shown_day {
            self.shown_day = day;
            renderer.set_label_text(self.day_label, &self.language.day(day));
        }
        let [right, top, w, h] = DAY_INFO;
        widgets::push_label(
            frame,
            self.day_label,
            Rect::new(
                (self.viewport[0] - (right + w) * self.scale).round(),
                (top * self.scale).round(),
                (w * self.scale).round(),
                (h * self.scale).round(),
            ),
            (DAY_TEXT_SIZE * self.scale).round(),
            palette::HEADING,
            true,
        );
        // The treasury: gold, then each kind of mana the player has or gains.
        let income = self.income();
        if self.shown_treasury != Some((self.treasury, income)) {
            self.shown_treasury = Some((self.treasury, income));
            let language = self.language;
            renderer.set_label_text(
                self.gold_label,
                &language.gold(self.treasury.gold, income.gold),
            );
            for (kind, label) in Mana::ALL.into_iter().zip(self.mana_labels) {
                let text = language.resource(
                    language.tr(kind.name()),
                    self.treasury.mana(kind),
                    income.mana(kind),
                );
                renderer.set_label_text(label, &text);
            }
        }
        let shown_mana = Mana::ALL
            .into_iter()
            .zip(self.mana_labels)
            .filter(|&(kind, _)| self.treasury.mana(kind) > 0 || income.mana(kind) > 0)
            .map(|(_, label)| label);
        let [gold_top, line_h] = GOLD_INFO;
        for (line, label) in std::iter::once(self.gold_label)
            .chain(shown_mana)
            .enumerate()
        {
            widgets::push_label(
                frame,
                label,
                Rect::new(
                    (self.viewport[0] - (right + w) * self.scale).round(),
                    ((gold_top + line as f32 * line_h) * self.scale).round(),
                    (w * self.scale).round(),
                    (line_h * self.scale).round(),
                ),
                (GOLD_TEXT_SIZE * self.scale).round(),
                palette::TEXT,
                true,
            );
        }

        let moves = self
            .selected
            .and_then(|index| self.figures.get(index))
            .filter(|figure| figure.player)
            .map(|figure| [figure.moves, figure.move_points()]);
        if moves != self.shown_moves {
            self.shown_moves = moves;
            let text = moves
                .map(|[left, per_turn]| self.language.moves(left, per_turn))
                .unwrap_or_default();
            renderer.set_label_text(self.moves_label, &text);
        }
        if moves.is_some() {
            let [x, bottom, h] = MOVES_INFO;
            widgets::push_label(
                frame,
                self.moves_label,
                Rect::new(
                    (x * self.scale).round(),
                    (self.viewport[1] - (bottom + h) * self.scale).round(),
                    (600.0 * self.scale).round(),
                    (h * self.scale).round(),
                ),
                (TILE_INFO_TEXT_SIZE * self.scale).round(),
                palette::TEXT,
                true,
            );
        }
        self.end_turn_button.draw(frame, &kit.button, self.scale);
        self.squad_button.draw(frame, &kit.button, self.scale);
        if self.capital.is_some() {
            self.capital_button.draw(frame, &kit.button, self.scale);
        }
        self.spells_button.draw(frame, &kit.button, self.scale);
        self.save_button.draw(frame, &kit.button, self.scale);
        if self.save_note != self.shown_save_note {
            self.shown_save_note = self.save_note;
            let text = self.save_note.map_or("", |note| self.language.tr(note));
            renderer.set_label_text(self.save_note_label, text);
        }
        if self.save_note.is_some() {
            // Right-aligned with the buttons, just above "Save game".
            let [gap, h, size] = SAVE_NOTE;
            let [_, button_h] = STONE_BUTTON_SIZE;
            let bottom = END_TURN_MARGIN + 2.0 * button_h + STONE_BUTTON_GAP + gap;
            let width = 600.0;
            widgets::push_label(
                frame,
                self.save_note_label,
                Rect::new(
                    (self.viewport[0] - (END_TURN_MARGIN + width) * self.scale).round(),
                    (self.viewport[1] - (bottom + h) * self.scale).round(),
                    (width * self.scale).round(),
                    (h * self.scale).round(),
                ),
                (size * self.scale).round(),
                palette::HEADING,
                true,
            );
        }
        self.draw_find_note(renderer, frame, kit);
    }

    /// What the last treasure or bag of goods gave, on a plate at the top's middle.
    fn draw_find_note(&mut self, renderer: &mut UiRenderer, frame: &mut UiFrame, kit: &UiKit) {
        let Some((text, shown)) = self.find_note.as_mut() else {
            return;
        };
        if !*shown {
            *shown = true;
            renderer.set_label_text(self.find_note_label, text);
        }
        let [top, h, size] = FIND_NOTE;
        // A letter takes about half the text size, with room at the sides (as a sign).
        let letters = text.chars().count() as f32;
        let w = (size * (0.56 * letters + 2.0)).min(self.viewport[0] / self.scale - 80.0);
        let rect = Rect::new(
            ((self.viewport[0] - w * self.scale) / 2.0).round(),
            (top * self.scale).round(),
            (w * self.scale).round(),
            (h * self.scale).round(),
        );
        draw_frame(frame, kit, rect, self.scale, SIGN_PLAYER, SIGN_FILL);
        widgets::push_label(
            frame,
            self.find_note_label,
            rect,
            (size * self.scale).round(),
            palette::HEADING,
            true,
        );
    }

    fn leave(&mut self) {
        self.leaving = true;
        self.exit_dialog_open = false;
        self.end_dialog_open = false;
        self.keys = HeldKeys::default();
        self.drag = None;
        self.turn_drag = None;
        self.fade.animate_to(1.0, FADE_OUT, Easing::EaseInOutCubic);
        tracing::info!("leaving the world map");
    }

    fn zoom_by(&mut self, notches: f32) {
        if !self.on_map() || !notches.is_finite() {
            return;
        }
        let target = self.zoom_target * ZOOM_STEP.powf(notches);
        self.zoom_target = self.camera.clamp_zoom_value(target);
        self.zoom_anchor = self
            .pointer
            .get()
            .map_or(Vec2::from(self.viewport) / 2.0, Vec2::from);
    }

    /// Pointer near a screen edge (only while the window has focus and nothing is
    /// dragged): which way to pan.
    fn edge_direction(&self) -> Vec2 {
        let Some([x, y]) = self.pointer.get() else {
            return Vec2::ZERO;
        };
        if !self.focused || self.drag.is_some() || self.turn_drag.is_some() {
            return Vec2::ZERO;
        }
        edge_pan(
            Vec2::new(x, y),
            Vec2::from(self.viewport),
            EDGE_ZONE * self.scale,
        )
    }

    fn hovered_tile(&self) -> Option<(usize, usize)> {
        if !self.on_map() {
            return None;
        }
        let [x, y] = self.pointer.get()?;
        // The tile whose frame lies under the pointer (frames keep their shape on
        // slopes, see Relief::frame_hit).
        let (origin, forward) = self.camera.screen_ray(Vec2::new(x, y));
        let point = self.scenery.relief().frame_hit(origin, forward)?;
        self.map.tile_at(point.x, point.y)
    }

    fn layout_dialog(&mut self) {
        let kit = Rc::clone(&self.kit);
        self.exit_dialog.layout(self.scale, self.viewport, &kit);
        self.victory_dialog.layout(self.scale, self.viewport, &kit);
        self.defeat_dialog.layout(self.scale, self.viewport, &kit);
        self.battle.layout(self.scale, self.viewport, &kit);
        let [w, h] = STONE_BUTTON_SIZE;
        let (width, height) = (
            self.viewport[0] / self.scale.max(1e-3),
            self.viewport[1] / self.scale.max(1e-3),
        );
        self.end_turn_button.place(
            widgets::scaled(
                self.scale,
                width - END_TURN_MARGIN - w,
                height - END_TURN_MARGIN - h,
                w,
                h,
            ),
            &kit.button,
        );
        self.save_button.place(
            widgets::scaled(
                self.scale,
                width - END_TURN_MARGIN - w,
                height - END_TURN_MARGIN - 2.0 * h - STONE_BUTTON_GAP,
                w,
                h,
            ),
            &kit.button,
        );
        self.squad_button.place(
            widgets::scaled(
                self.scale,
                width - END_TURN_MARGIN - w,
                height - END_TURN_MARGIN - 3.0 * h - 2.0 * STONE_BUTTON_GAP,
                w,
                h,
            ),
            &kit.button,
        );
        self.capital_button.place(
            widgets::scaled(
                self.scale,
                width - END_TURN_MARGIN - w,
                height - END_TURN_MARGIN - 4.0 * h - 3.0 * STONE_BUTTON_GAP,
                w,
                h,
            ),
            &kit.button,
        );
        // "Spells" tops the column: over "Capital", or over "Squad" with no capital.
        let spells_row = if self.capital.is_some() { 5.0 } else { 4.0 };
        self.spells_button.place(
            widgets::scaled(
                self.scale,
                width - END_TURN_MARGIN - w,
                height - END_TURN_MARGIN - spells_row * h - (spells_row - 1.0) * STONE_BUTTON_GAP,
                w,
                h,
            ),
            &kit.button,
        );
        self.squad_view.layout(self.scale, self.viewport, &kit);
        self.buildings_view.layout(self.scale, self.viewport, &kit);
        self.spells_view.layout(self.scale, self.viewport, &kit);
        self.hire_view.layout(self.scale, self.viewport, &kit);
        self.gear_view.layout(self.scale, self.viewport, &kit);
        self.skill_view.layout(self.scale, self.viewport);
    }

    fn refresh_hover(&mut self) {
        let mut over_hud = false;
        let hovered = match self.pointer.get() {
            Some([x, y]) if self.exit_dialog_open && !self.leaving => self
                .exit_dialog
                .hit_test(x, y, &self.kit, EXIT_DIALOG_ID)
                .interactive(),
            Some([x, y]) if self.end_dialog_open && !self.leaving => self
                .end_dialog()
                .hit_test(x, y, &self.kit, END_DIALOG_ID)
                .interactive(),
            Some([x, y]) if self.mode == Mode::Battle && !self.leaving => {
                self.battle.hit_test(x, y, &self.kit).interactive()
            }
            Some([x, y]) if self.skill_view.figure().is_some() && !self.leaving => {
                self.skill_view.hit_test(x, y).interactive()
            }
            Some([x, y]) if self.gear_view.is_open() && !self.leaving => {
                self.gear_view.hit_test(x, y, &self.kit).interactive()
            }
            Some([x, y]) if self.spells_view.is_open() && !self.leaving => {
                self.spells_view.hit_test(x, y, &self.kit).interactive()
            }
            Some([x, y]) if self.hire_view.is_open() && !self.leaving => {
                self.hire_view.hit_test(x, y, &self.kit).interactive()
            }
            Some([x, y]) if self.buildings_view.is_open() && !self.leaving => {
                self.buildings_view.hit_test(x, y, &self.kit).interactive()
            }
            Some([x, y]) if self.squad_view.is_open() && !self.leaving => {
                self.squad_view.hit_test(x, y, &self.kit).interactive()
            }
            Some([x, y]) if self.on_map() => {
                let capital = self
                    .capital
                    .is_some()
                    .then(|| self.capital_button.hit_target(CAPITAL_ID, &self.kit.button));
                let hit = topmost_hit(
                    [
                        self.end_turn_button
                            .hit_target(END_TURN_ID, &self.kit.button),
                        self.save_button.hit_target(SAVE_ID, &self.kit.button),
                        self.squad_button.hit_target(SQUAD_ID, &self.kit.button),
                        self.spells_button.hit_target(SPELLS_ID, &self.kit.button),
                    ]
                    .into_iter()
                    .chain(capital),
                    x,
                    y,
                );
                over_hud = hit != Hit::Nothing;
                hit.interactive()
            }
            _ => None,
        };
        self.over_hud = over_hud;
        self.router.set_hovered(hovered);
    }
}

/// The skills a save names, each once; a name the game does not know is skipped.
fn saved_skills(keys: &[String]) -> Vec<Skill> {
    let mut known = Vec::new();
    for key in keys {
        match Skill::named(key) {
            Some(skill) if !known.contains(&skill) => known.push(skill),
            Some(_) => {}
            None => tracing::warn!(skill = %key, "a save names an unknown skill"),
        }
    }
    known
}

/// The items a map or a save names; a name the game does not know is skipped.
/// What a treasure or a bag of goods the map places holds (an unknown mana or item is
/// reported and left out).
fn placed_hoard(placement: &TreasurePlacement) -> Hoard {
    match &placement.hoard {
        HoardPlacement::Riches { gold, mana } => {
            let mut riches = Treasury::of_gold(*gold);
            for (key, &amount) in mana {
                match Mana::named(key) {
                    Some(kind) => riches.add(Treasury::of_mana(kind, amount)),
                    None => tracing::warn!(kind = %key, "a map's treasure names an unknown mana"),
                }
            }
            Hoard::Riches(riches)
        }
        HoardPlacement::Goods(keys) => Hoard::Goods(saved_items(keys).collect()),
    }
}

fn saved_items(keys: &[String]) -> impl Iterator<Item = &'static Item> + '_ {
    keys.iter().filter_map(|key| {
        let item = items::named(key);
        if item.is_none() {
            tracing::warn!(item = %key, "a map or save names an unknown item");
        }
        item
    })
}

/// A seed for the skills a level offers: the clock, so each offer differs.
fn clock_seed() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(1, |time| time.as_nanos() as u64)
}

/// The squad `placement` gives a figure of `kind` at `level` (a map's or a save's) with
/// `extra` leadership from its items, the units' health and rank from `units` in order
/// (a save's; whole, at the first level, where missing). A unit of an unknown kind, in an
/// odd place or beyond the leadership is reported and left out.
fn squad_for(
    kind: &'static FigureKind,
    placement: &FigurePlacement,
    level: u32,
    extra: u32,
    units: &[(u32, Rank)],
) -> Squad {
    let cell = match placement.cell.as_deref() {
        Some(name) => Cell::parse(name).unwrap_or_else(|| {
            tracing::error!(
                leader = %placement.kind,
                cell = name,
                "not a place in a squad; the leader stands in the front middle"
            );
            Cell::FRONT_MIDDLE
        }),
        None => Cell::FRONT_MIDDLE,
    };
    let mut squad = Squad::new(kind, cell);
    squad.set_leader_level(level);
    squad.set_extra_leadership(extra);
    for (index, unit) in placement.squad.iter().enumerate() {
        if let Err(error) = squad.add_named(&unit.kind, &unit.cell, units.get(index).copied()) {
            tracing::error!(
                leader = %placement.kind,
                unit = %unit.kind,
                "a unit is left out of the squad: {error}"
            );
        }
    }
    squad
}

/// Units as a save keeps them (one of a kind without a save name is left out).
fn saved_units(units: &[Unit]) -> Vec<SavedUnit> {
    units
        .iter()
        .filter_map(|unit| {
            Some(SavedUnit {
                kind: figure::kind_name(unit.kind)?.to_owned(),
                cell: unit.cell().name(),
                health: unit.health,
                level: unit.rank.level,
                experience: unit.rank.experience,
            })
        })
        .collect()
}

/// A white disc filling a `side`-pixel square, its edge fading out over a few pixels so
/// that it stays round when drawn much smaller (straight alpha).
fn disc_image(side: u32) -> RgbaImage {
    let radius = side as f32 / 2.0;
    let soft = (side as f32 / 20.0).max(1.0);
    let mut pixels = Vec::with_capacity((side * side * 4) as usize);
    for y in 0..side {
        for x in 0..side {
            let from_center = Vec2::new(x as f32 + 0.5 - radius, y as f32 + 0.5 - radius).length();
            let alpha = ((radius - from_center) / soft).clamp(0.0, 1.0);
            pixels.extend_from_slice(&[255, 255, 255, (alpha * 255.0).round() as u8]);
        }
    }
    RgbaImage {
        width: side,
        height: side,
        pixels,
    }
}

/// Which way the pointer at `position` asks to pan: -1/0/1 per axis, for a band of
/// `zone` pixels along each edge of `viewport`.
fn edge_pan(position: Vec2, viewport: Vec2, zone: f32) -> Vec2 {
    let axis = |p: f32, size: f32| {
        if p < zone {
            -1.0
        } else if p >= size - zone {
            1.0
        } else {
            0.0
        }
    };
    if viewport.x <= 2.0 * zone || viewport.y <= 2.0 * zone {
        return Vec2::ZERO;
    }
    Vec2::new(axis(position.x, viewport.x), axis(position.y, viewport.y))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn held_keys_combine_into_a_direction() {
        let mut keys = HeldKeys::default();
        assert_eq!(keys.direction(), Vec2::ZERO);
        keys.left = true;
        keys.down = true;
        assert_eq!(keys.direction(), Vec2::new(-1.0, 1.0));
        keys.right = true;
        assert_eq!(
            keys.direction(),
            Vec2::new(0.0, 1.0),
            "opposite keys cancel"
        );
        assert_eq!(keys.turn(), 0.0);
        keys.turn_right = true;
        assert_eq!(keys.turn(), 1.0);
        keys.turn_left = true;
        assert_eq!(keys.turn(), 0.0, "opposite turns cancel");
    }

    #[test]
    fn edges_pan_towards_them() {
        let view = Vec2::new(1920.0, 1080.0);
        assert_eq!(edge_pan(Vec2::new(960.0, 540.0), view, 8.0), Vec2::ZERO);
        assert_eq!(
            edge_pan(Vec2::new(2.0, 540.0), view, 8.0),
            Vec2::new(-1.0, 0.0)
        );
        assert_eq!(
            edge_pan(Vec2::new(1919.0, 1079.0), view, 8.0),
            Vec2::new(1.0, 1.0)
        );
        assert_eq!(
            edge_pan(Vec2::new(960.0, 0.0), view, 8.0),
            Vec2::new(0.0, -1.0)
        );
        // A viewport too small for two bands never pans.
        assert_eq!(
            edge_pan(Vec2::new(1.0, 1.0), Vec2::new(10.0, 10.0), 8.0),
            Vec2::ZERO
        );
    }

    #[test]
    fn dialog_texts_are_translated() {
        for text in [
            "Return to the main menu?",
            EXIT_MESSAGE,
            "Main menu",
            "Cancel",
            "End turn",
            "Victory!",
            "Defeat",
            VICTORY_MESSAGE,
            DEFEAT_MESSAGE,
            "View the map",
            "Save game",
            "Squad",
            SAVED_NOTE,
            SAVE_FAILED_NOTE,
        ] {
            assert!(crate::game::locale::is_translated(text), "{text}");
        }
    }

    #[test]
    fn the_path_marker_is_a_soft_white_disc() {
        let image = disc_image(DISC_SIZE);
        assert_eq!(image.pixels.len(), (DISC_SIZE * DISC_SIZE * 4) as usize);
        let alpha = |x: u32, y: u32| image.pixels[((y * DISC_SIZE + x) * 4 + 3) as usize];
        let middle = DISC_SIZE / 2;
        assert_eq!(alpha(middle, middle), 255);
        assert_eq!(alpha(0, 0), 0, "corners are clear");
        // The edge fades out over a few pixels.
        assert!(alpha(0, middle) < 64, "{}", alpha(0, middle));
        assert!(alpha(0, middle) < alpha(2, middle) && alpha(2, middle) < 255);
        assert!(image.pixels.chunks(4).all(|px| px[..3] == [255, 255, 255]));
    }
}
