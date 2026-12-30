//! The world map screen: the terrain seen from above, a camera the player moves and
//! zooms, the tile under the pointer, and a way back to the main menu.
//!
//! Controls: WASD / arrow keys or the pointer at a screen edge pan; dragging with the
//! right button pans; pressing the minimap (see [`super::minimap`]) moves the view there;
//! Q / E, or dragging sideways with the middle button, turn the camera all the way round
//! the screen's center; R / F, or dragging down and up with it, tilt it from straight above
//! to beside what stands on the ground; Home turns it back to how it starts; the wheel
//! zooms about the pointer; Esc asks whether to return to the main menu; the keys of
//! [`MapKey`] give the heroes orders. A left click on a figure selects it (a turning
//! ring on the ground marks it), and a double click on the player's own opens its squad
//! (see [`super::squad_view`]); with the player's figure selected, a left click on the
//! ground or on an enemy shows the way there, marked with where each turn ends, and a
//! second click on the same tile sets off: the figure walks as far as this turn's
//! movement points reach and attacks the enemy if it gets to it (see
//! [`super::turns`], [`super::battle_view`]). A click while it walks stops it on the next
//! tile, the points of the rest of the way given back. The ground lights up where the
//! points still reach. "End turn" refills the points and starts the next day; every
//! figure keeps the goal it was sent to, and a click on it again walks on. With every enemy beaten, or the
//! player's last figure fallen, a dialog says how the game ended. The map starts under
//! the fog of war (see [`super::fog`]): the player's figures reveal the land around them,
//! the rest stays dark, enemies there unseen, and ways do not lead through it.
//! Keys 1-9 give the tiles around the hovered one to
//! that land (see [`super::lands`]): a way to see lands change until game rules convert
//! them.
//!
//! The map is a 3D scene seen by an isometric camera (see
//! `engine::scene::iso_camera`): the ground and the scenery standing on it (see
//! [`super::scenery`]) and the figures (see [`super::figure`]), all drawn into the 3D
//! layer, which the background layer shows calibrated like the rest of the game image; the
//! HUD text is on the group layer, the dialog and fades on the overlay. The camera starts
//! on the plains tile nearest the map's center. Figures and places stand where the map's
//! file puts them (see [`super::map_file`]).

use std::collections::VecDeque;
use std::f32::consts::TAU;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Instant;

use glam::{Vec2, Vec3};

use super::ai::{self, Errand, Goal};
use super::arena;
use super::battle_frame::BattleArt;
use super::battle_view::{BattleEvent, BattleView, Foe, GARRISON, draw_frame};
use super::buildings::{Building, Buildings};
use super::buildings_view::{BuildingsEvent, BuildingsView};
use super::camp_view::{CampEvent, CampView, Header as CampHeader};
use super::camps::{self, Camp, Mercenary};
use super::clash::{self, Defender, Party, Winner};
use super::data;
use super::death::Bones;
use super::diplomacy::{self, Diplomacy, Stance, Told};
use super::economy::{
    CAPITAL_GUARD, CAPITAL_HEAL, City, MANA_KINDS, Mana, Site, SiteKind, Treasury,
    income_of_cities, income_of_sites,
};
use super::experience::{Branches, Growth, Rank};
use super::figure::{self, Figure, FigureKind, FigureModel};
use super::fog::{self, Fog};
use super::hero_window;
use super::hire::{self, Offer, Ranks, Standing};
use super::hire_view::{HireEvent, HireFor, HireView};
use super::items::{self, Gear, Item};
use super::map::{Terrain, TerrainMap};
use super::map_file::{
    CapitalPlacement, CityPlacement, FigurePlacement, HoardPlacement, MapError, RuinPlacement,
    TreasurePlacement, UnitPlacement, WorldMap,
};
use super::market_view::{MarketEvent, MarketView};
use super::markets::{Deal, Market, Rate};
use super::marks::Marks;
use super::merchant_view::{MerchantEvent, MerchantView};
use super::merchants::Merchant;
use super::minimap::{self, MarkKind, Minimap};
use super::path::{self, Passage, PathMap};
use super::ruins::Ruin;
use super::rune_circle::{self, Tells};
use super::scenery::Scenery;
use super::skill_view::SkillView;
use super::skills::{self, Skill};
use super::spells::{self, Casting, Miss, Spell, SpellEffect, Spellbook};
use super::spells_view::{self, SpellsEvent, SpellsView};
use super::spy::{self, Deed, Mark};
use super::squad::{self, Cell, Garrison, Grid, Squad, Unit};
use super::squad_view::{self, Keep, SquadEvent, SquadView};
use super::tower_view::{TowerEvent, TowerView};
use super::towers::Tower;
use super::trail::{self, Step, TrailView};
use super::training::{self, Lesson, Trainee, TrainingCamp};
use super::training_view::{TrainingEvent, TrainingView, grows_into};
use super::treasures::{Hoard, Treasure};
use super::turns::{self, Controller, Outcome, Owner, TurnOrder};
use crate::engine::animation::{Easing, Tween};
use crate::engine::render::Gpu;
use crate::engine::render::scene_renderer::{SceneFrame, SceneRenderer};
use crate::engine::render::ui_renderer::{
    LabelId, SpriteMaterial, TextAlign, TextStyle, TextureSetId, UiFrame, UiRenderer,
};
use crate::engine::scene::glide::Glide;
use crate::engine::scene::iso_camera::{IsoCamera, PITCH, START_YAW};
use crate::engine::ui::drag::DoubleClick;
use crate::engine::ui::geometry::Rect;
use crate::engine::ui::hit::{Hit, topmost_hit};
use crate::engine::ui::pointer::{PointerPosition, PointerRouter};
use crate::engine::ui::text_field::TextKey;
use crate::game::locale::Language;
use crate::game::menus::gothic::{Portrait, cut_round};
use crate::game::menus::pointer::Pointer;
use crate::game::menus::widgets::{
    self, DIALOG_CANCEL, DIALOG_CONFIRM, Dialog, FULL_UV, Opening, STONE_BUTTON_GAP,
    STONE_BUTTON_SIZE, StoneButton, UiKit, WINDOW_FADE, WINDOW_GONE, game_image_material,
    load_color, palette, ui_scale,
};
use crate::game::save::{
    self, SaveGame, SavedCamp, SavedCapital, SavedCity, SavedDiplomacy, SavedFigure, SavedMarket,
    SavedMercenary, SavedMerchant, SavedRuin, SavedSite, SavedUnit,
};
use crate::game::settings::{AnimationSpeed, DisplaySettings, GraphicsSettings};

/// The map started by "New game": an empty plain (48x48).
const START_MAP: &str = "maps/plain";

/// Screen pixels per world unit across the view at the 1920x1080 reference (scaled with
/// the UI; a tile's diamond is √2 times as wide): the closest and the farthest allowed.
/// The closest shows a tile's diamond some 1080 pixels wide, a single bush filling much of
/// the screen to watch its leaves in the wind. The farthest is the view the project's owner
/// chose (2026-12-29), some twenty tiles across the screen; a new game starts at it.
const MAX_ZOOM: f32 = 768.0;
const MIN_ZOOM: f32 = 97.6;
/// Each wheel notch zooms by this factor; touchpads scroll in pixels, one notch per
/// `PIXELS_PER_NOTCH`.
const ZOOM_STEP: f32 = 1.18;
const PIXELS_PER_NOTCH: f32 = 100.0;
/// How quickly the zoom catches up with the wheel (1/s, exponential; frame-rate
/// independent).
const ZOOM_SHARPNESS: f32 = 14.0;
/// Keyboard and edge panning speed, reference pixels per second.
const PAN_SPEED: f32 = 1100.0;
/// Turning the camera: radians per second while a turn key or a tilt key is held, radians
/// per reference pixel of a middle-button drag (a full turn over about a thousand), and how
/// quickly the camera catches up with either (1/s, exponential; frame-rate independent).
const TURN_SPEED: f32 = 1.75;
const TILT_SPEED: f32 = 0.9;
const TURN_PER_PIXEL: f32 = 0.006;
const TURN_SHARPNESS: f32 = 12.0;
/// The pointer within this many reference pixels of a screen edge pans the view; over a
/// button or the minimap only at the very edge.
const EDGE_ZONE: f32 = 24.0;
const EDGE_RIM: f32 = 4.0;
/// How many times as fast figures walk on the map while Space is held.
const HURRY: f32 = 2.0;
/// The note of the animations' speed after + or - shows this long (s).
const SPEED_NOTE_TIME: f32 = 1.6;
/// "End turn" lights up when no hero has anything left to do: how brightly, how fast its
/// light breathes (radians per second) and how quickly it comes and goes (1/s).
const BECKON: f32 = 0.8;
const BECKON_SPEED: f32 = 2.6;
const BECKON_SHARPNESS: f32 = 6.0;
/// The minimap's marks (sRGB): the two sides' and nobody's, places anyone may visit,
/// and treasures.
const MARK_SIDES: [[u8; 4]; 2] = [[246, 196, 92, 255], [232, 72, 44, 255]];
const MARK_NOBODY: [u8; 4] = [186, 180, 170, 255];
const MARK_PLACE: [u8; 4] = [120, 186, 198, 255];
const MARK_FIND: [u8; 4] = [255, 236, 150, 255];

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
/// Seconds the note of what a treasure, a bag of goods or a cast gave stays.
const FIND_NOTE_TIME: f32 = 4.0;
/// The find note's plate: reference px from the top, its height and text size.
const FIND_NOTE: [f32; 3] = [96.0, 46.0, 24.0];
/// Between the aimed spell's plate and a note under it.
const NOTE_GAP: f32 = 8.0;
const VICTORY_MESSAGE: &str = "Every rival on the map is defeated.";
/// How a game of two players at one computer ends: the Order of Dawn wins (victory) or
/// the Ash Forge does (defeat), and why.
const DAWN_WINS: &str = "The Order of Dawn wins!";
const FORGE_WINS: &str = "The Ash Forge wins!";
const FORGE_BEATEN_MESSAGE: &str = "Every warrior of the Ash Forge is defeated.";
const DAWN_CAPITAL_LOST_MESSAGE: &str = "The capital of the Order of Dawn has fallen.";
const DAWN_BEATEN_MESSAGE: &str = "The last warrior of the Order of Dawn has fallen.";
const DEFEAT_MESSAGE: &str = "Your last figure has fallen.";
const CAPITAL_LOST_MESSAGE: &str = "Your capital has fallen.";

/// The black between the map and a battle: seconds to fade to it, and back out.
const BATTLE_FADE: f32 = 0.35;
/// Pointer ids below the battle's ([`super::battle_view::BUTTON_BASE`]): "End turn",
/// "Save game", "Squad", "Capital", the two buttons of the dialog that says how the
/// game ended, and the squad screen's.
const END_TURN_ID: usize = 10;
const SAVE_ID: usize = 11;
const SQUAD_ID: usize = 12;
const CAPITAL_ID: usize = 13;
const SPELLS_ID: usize = 14;
const DIPLOMACY_ID: usize = 15;
/// The squad screen's ids start here (see [`SquadView::hit_test`]).
const SQUAD_VIEW_BASE: usize = 40;
const _: () = assert!(SQUAD_VIEW_BASE + squad_view::IDS <= super::battle_view::BUTTON_BASE);
/// The skill window's cards (see [`SkillView::hit_test`]).
const SKILL_VIEW_BASE: usize = 30;
/// A merchant's stall ("Back", the pages and the rows of its wares and of the hero's
/// bag, see [`MerchantView::hit_test`]), above the battle's ids.
const MERCHANT_VIEW_BASE: usize = 170;
const _: () = assert!(super::battle_view::IDS_END <= MERCHANT_VIEW_BASE);
/// A wizard's tower ("Back" and its spells' rows, see [`TowerView::hit_test`]), above
/// the merchant's.
const TOWER_VIEW_BASE: usize = 190;
const _: () = assert!(MERCHANT_VIEW_BASE + super::merchant_view::IDS <= TOWER_VIEW_BASE);
/// A mercenary camp ("Back" and its mercenaries' rows, see [`CampView::hit_test`]),
/// above the tower's.
const CAMP_VIEW_BASE: usize = 200;
const _: () = assert!(TOWER_VIEW_BASE + super::tower_view::IDS <= CAMP_VIEW_BASE);
/// A training camp ("Back" and its fighters' rows, see [`TrainingView::hit_test`]),
/// above the mercenary camp's.
const TRAINING_VIEW_BASE: usize = 210;
const _: () = assert!(CAMP_VIEW_BASE + super::camp_view::IDS <= TRAINING_VIEW_BASE);
/// A resource market ("Back" and its deals' rows, see [`MarketView::hit_test`]), above
/// the training camp's.
const MARKET_VIEW_BASE: usize = 220;
const _: () = assert!(TRAINING_VIEW_BASE + super::training_view::IDS <= MARKET_VIEW_BASE);
/// The capital's buildings ("Back" and a "Build" per building, see
/// [`BuildingsView::hit_test`]), above the market's.
const BUILDINGS_VIEW_BASE: usize = 230;
const _: () = assert!(MARKET_VIEW_BASE + super::market_view::IDS <= BUILDINGS_VIEW_BASE);
/// The spell book ("Back" and a "Learn" per spell, see [`SpellsView::hit_test`]), above
/// the buildings'.
const SPELLS_VIEW_BASE: usize = 240;
const _: () = assert!(BUILDINGS_VIEW_BASE + super::buildings_view::IDS <= SPELLS_VIEW_BASE);
/// The capital's hiring window ("Back" and a "Hire" per kind, see
/// [`HireView::hit_test`]), above the book's; the highest ids.
const HIRE_VIEW_BASE: usize = 260;
const _: () = assert!(SPELLS_VIEW_BASE + spells_view::IDS <= HIRE_VIEW_BASE);
const END_DIALOG_ID: usize = 20;
/// The curtain between the turns of two players at one computer ("Begin turn", "Main
/// menu"), after the end dialog's ids.
const CURTAIN_ID: usize = 22;
const _: () = assert!(END_DIALOG_ID + 2 <= CURTAIN_ID && CURTAIN_ID + 2 <= TALK_ID);
/// The diplomacy dialogs' two buttons (one dialog is open at a time, see [`Talk`]).
const TALK_ID: usize = 24;
const _: () = assert!(TALK_ID + 2 <= SPY_ID && DIPLOMACY_ID < END_DIALOG_ID);
/// The spy's window: a button per deed (in [`Deed::ALL`] order), then "Back".
const SPY_ID: usize = 26;
const SPY_BUTTONS: [&str; 4] = ["Scout", "Steal gold", "Poison them", "Back"];
const SPY_BACK: usize = Deed::ALL.len();
const _: () = assert!(SPY_ID + SPY_BUTTONS.len() <= SKILL_VIEW_BASE);
/// The sides in turn order: the player's figures, then the rival's (neutrals belong to
/// no side).
const PLAYER_SIDE: usize = 0;
const RIVAL_SIDE: usize = 1;
/// The sides' factions, by side (docs/design.md "Factions").
const FACTIONS: [&str; 2] = ["The Order of Dawn", "The Ash Forge"];
/// The curtain's title and message for the side whose turn begins.
const CURTAIN_TITLES: [&str; 2] = ["The Order of Dawn's turn", "The Ash Forge's turn"];
const CURTAIN_MESSAGES: [&str; 2] = [
    "Pass the mouse to the player of the Order of Dawn.",
    "Pass the mouse to the player of the Ash Forge.",
];
/// How the side at the computer stands with the other, by stance ([`stance_row`]) and
/// the other side.
const STANCES_WITH: [[&str; 2]; 3] = [
    ["War with the Order of Dawn", "War with the Ash Forge"],
    ["Peace with the Order of Dawn", "Peace with the Ash Forge"],
    [
        "Alliance with the Order of Dawn",
        "Alliance with the Ash Forge",
    ],
];
/// A side's answer to an offer, by the side answering, the stance offered (peace, an
/// alliance) and whether it accepts.
const ANSWERS: [[[&str; 2]; 2]; 2] = [
    [
        [
            "The Order of Dawn refuses peace.",
            "The Order of Dawn accepts peace.",
        ],
        [
            "The Order of Dawn refuses the alliance.",
            "The Order of Dawn accepts the alliance.",
        ],
    ],
    [
        [
            "The Ash Forge refuses peace.",
            "The Ash Forge accepts peace.",
        ],
        [
            "The Ash Forge refuses the alliance.",
            "The Ash Forge accepts the alliance.",
        ],
    ],
];
/// An offer, by the side making it and the stance offered (peace, an alliance).
const OFFERS: [[&str; 2]; 2] = [
    [
        "The Order of Dawn offers peace.",
        "The Order of Dawn offers an alliance.",
    ],
    [
        "The Ash Forge offers peace.",
        "The Ash Forge offers an alliance.",
    ],
];
/// An offer sent to a person, and one still waiting, by the side it went to.
const OFFER_SENT: [&str; 2] = [
    "Your offer goes to the Order of Dawn: it answers on its turn.",
    "Your offer goes to the Ash Forge: it answers on its turn.",
];
const OFFER_WAITS: [&str; 2] = [
    "Your offer awaits the Order of Dawn's answer.",
    "Your offer awaits the Ash Forge's answer.",
];
/// War declared: for the side declaring it, by the other side; for the other side, by
/// the side declaring it.
const WAR_BEGINS: [&str; 2] = [
    "War on the Order of Dawn begins with your next turn.",
    "War on the Ash Forge begins with your next turn.",
];
const WAR_DECLARED: [&str; 2] = [
    "The Order of Dawn declares war: it begins with its next turn.",
    "The Ash Forge declares war: it begins with its next turn.",
];
/// The curtain hides the map from the player who just ended a turn.
const CURTAIN_COLOR: [u8; 4] = [10, 8, 7, 255];
/// The rival's turn: seconds before its first move, and between moves the player sees.
const RIVAL_START: f32 = 0.6;
const RIVAL_BEAT: f32 = 0.45;
/// The player's faction is the Order of Dawn (docs/design.md "Factions"): its capital
/// brings Dawn mana.
const PLAYER_MANA: Mana = Mana::Dawn;
/// "End turn": reference px from the bottom right corner; "Save game", "Squad",
/// "Capital" (with a capital) and "Spells" stand above it.
const END_TURN_MARGIN: f32 = 32.0;
/// The day, top right (reference px: right margin, top, width, height) and its text size.
const DAY_INFO: [f32; 4] = [40.0, 28.0, 480.0, 40.0];
const DAY_TEXT_SIZE: f32 = 28.0;
/// The player's gold, under the day (reference px: top, height of a line) and its text
/// size; the kinds of mana the player has or gains follow it, a line each.
const GOLD_INFO: [f32; 2] = [70.0, 32.0];
const GOLD_TEXT_SIZE: f32 = 22.0;
/// The selected figure's movement points, above the tile's name (reference px: x,
/// bottom margin, h).
const MOVES_INFO: [f32; 3] = [40.0, 72.0, 36.0];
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

/// Ruins the map places, holding what it gives them; with `saved`, looted or not and
/// guarded as a save keeps them (a guard's wounds stay).
fn placed_ruin(placement: &RuinPlacement, saved: Option<&SavedRuin>) -> Ruin {
    let mut guard = Garrison::default();
    match saved {
        Some(saved) => fill_saved(&mut guard, &saved.guard),
        None => fill_placed(&mut guard, &placement.guard),
    }
    let items = saved_items(&placement.items).collect();
    let mut ruin = Ruin::new(placement.tile, guard, placement.gold, items);
    ruin.looted = saved.is_some_and(|saved| saved.looted);
    ruin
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

/// What a hero of the rival's goes for (see [`ai`]), and what reaching it does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Prize {
    /// A gold mine or mana source (into `sites`): stepping on it takes it.
    Site(usize),
    /// A city (into `cities`): walked into if nobody guards it, else its garrison fought.
    City(usize),
    /// The player's capital, the same way: taking it wins the rival the game.
    Capital,
    /// A treasure or a bag of goods (into `treasures`): stepping on it takes it.
    Treasure(usize),
    /// Ruins (into `ruins`): looted by walking in, once their guard is beaten.
    Ruin(usize),
    /// A figure (into `figures`): the player's fought in a battle the player plays, a
    /// neutral out of sight.
    Figure(usize),
}

/// The rival's turn under way: its heroes act one after another, each going for goals
/// until its movement points reach none.
#[derive(Debug, Clone, PartialEq)]
struct RivalTurn {
    /// The rival's heroes still to act (into `figures`), the next first.
    heroes: VecDeque<usize>,
    /// The hero acting, walking; on arrival it takes or attacks the prize, if any (none:
    /// it walked towards a goal beyond this turn's reach).
    acting: Option<(usize, Option<Prize>)>,
    /// Seconds before the next move.
    pause: f32,
}

/// What the player's figure attacks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    /// The enemy figure at this index (into `figures`).
    Figure(usize),
    /// The garrison of the city at this index (into `cities`).
    City(usize),
    /// The guard of the ruins at this index (into `ruins`).
    Ruin(usize),
    /// The garrison of the capital (the Ash Forge's player attacks it).
    Capital,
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

/// The walk a figure of the player's was last sent on this turn: a click stops it and
/// gives the points of the rest of it back.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Walk {
    hero: usize,
    goal: (usize, usize),
    /// The points it had, and what each step it walks costs.
    before: u32,
    costs: Vec<u32>,
}

/// Where the selected figure can go, kept until something it depends on changes.
#[derive(Debug)]
struct Ways {
    /// A hash of all of that (see [`WorldScreen::ways_key`]).
    key: u64,
    hero: usize,
    map: PathMap,
    /// The tiles this turn's points reach, a row after another, and its own among them.
    reach: Vec<bool>,
}

/// Where a spell is aimed, whom it would reach there, and why not if it may not be cast
/// (see [`WorldScreen::aimed`]).
type Aimed = ((usize, usize), Option<usize>, Result<(), Miss>);

/// What a click where the pointer is would do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Act {
    /// Nothing worth telling.
    #[default]
    Nothing,
    /// The view is being dragged or turned.
    Drag,
    /// Another side's turn: nothing is up to the player.
    Wait,
    /// Selects a hero.
    Select,
    /// Opens the player's city, or the capital.
    View,
    /// Sends the hero there.
    Go,
    /// ... into its side's city.
    Enter,
    /// ... to a place that sells or teaches, or opens the window of the one it is at.
    Visit,
    /// ... to what lies there to be taken.
    Take,
    /// ... to attack.
    Attack,
    /// ... a spy to its mark.
    Deed,
    /// Casts the spell aimed.
    Cast,
    /// The spell aimed does nothing there.
    NoCast,
    /// No way leads there.
    Barred,
}

impl Act {
    /// The mouse pointer that tells of it, as Gallean's do.
    fn pointer(self) -> Pointer {
        match self {
            Self::Nothing | Self::Drag | Self::Go | Self::Barred => Pointer::Arrow,
            Self::Wait => Pointer::Wait,
            Self::Select => Pointer::Select,
            Self::View => Pointer::ViewCity,
            Self::Enter => Pointer::EnterCity,
            Self::Visit => Pointer::Visit,
            Self::Take => Pointer::Take,
            Self::Attack | Self::Cast => Pointer::Cast,
            Self::NoCast => Pointer::CastBarred,
            Self::Deed => Pointer::Negotiate,
        }
    }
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

/// What is open over the map, the topmost if several are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Over {
    Skills,
    Hire,
    Spells,
    Merchant,
    Tower,
    Camp,
    Training,
    Market,
    Buildings,
    /// The squad's screen, with a garrison beside it or without.
    Squad,
    /// ... and the hero's window, which it shows instead (see [`super::hero_window`]).
    Hero,
}

impl Over {
    /// How much of the map goes dark under it.
    fn backdrop(self) -> f32 {
        match self {
            Self::Hero => hero_window::BACKDROP,
            _ => f32::from(palette::OVERLAY[3]) / 255.0,
        }
    }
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

/// An order from the keyboard on the map. Which of them there are follows Gallean's
/// hotkeys (Apache-2.0, see licenses/GALLEAN.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MapKey {
    /// Selects the next, or the previous, hero with something left to do this turn and
    /// shows it.
    NextHero,
    PreviousHero,
    /// Selects the player's hero of this number (from 0) and shows it.
    Hero(usize),
    /// Sends the selected hero on along its planned way.
    Continue,
    /// The selected hero is done for this turn: on to the next one.
    Finish,
    EndTurn,
    Capital,
    Spells,
    Squad,
    /// Turns and tilts the view back to how it starts.
    UsualView,
}

/// A way to turn the camera from the keyboard: the eye circles the screen's center to
/// the left or right, or rises over it and comes down beside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnKey {
    Left,
    Right,
    Higher,
    Lower,
}

#[derive(Debug, Default, Clone, Copy)]
struct HeldKeys {
    left: bool,
    right: bool,
    up: bool,
    down: bool,
    turn_left: bool,
    turn_right: bool,
    higher: bool,
    lower: bool,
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

    /// -1, 0 or 1: how the held keys tilt the camera (positive: the eye higher).
    fn tilt(self) -> f32 {
        axis(self.lower, self.higher)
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
    /// The 3D layer's image, and that of what stands in front of it, as the UI sees them.
    scene_textures: [TextureSetId; 2],
    camera: IsoCamera,
    /// The camera the map was last drawn by.
    drawn_by: Option<IsoCamera>,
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
    /// Where the view is gliding: under the keys and the screen's edges, to a figure or
    /// to where the minimap was pressed.
    glide: Glide,
    /// The walking figure the view goes along with, until it stops or the player moves the
    /// view by hand.
    followed: Option<usize>,
    /// The pointer moved since the window got it: only then do the screen's edges pan (it
    /// may just lie there as the window opens).
    edge_armed: bool,
    minimap: Minimap,
    /// The minimap was pressed: the view follows the pointer on it.
    minimap_drag: bool,
    /// The pointer is on the minimap.
    over_minimap: bool,
    /// Where the camera's turn and tilt are heading (see [`IsoCamera::set_yaw`] and
    /// [`IsoCamera::set_pitch`]), and the last pointer position while a middle-button drag
    /// turns it.
    yaw_target: f32,
    pitch_target: f32,
    turn_drag: Option<Vec2>,
    keys: HeldKeys,
    focused: bool,
    exit_dialog: Dialog,
    exit_dialog_open: bool,
    tile_label: LabelId,
    shown_tile: Option<(usize, usize)>,
    /// Tiles of the props placed by hand: figures walk round them.
    prop_tiles: Vec<(usize, usize)>,
    /// Battle-screen pictures of the figure kinds that have one.
    portraits: Vec<(&'static FigureKind, Portrait)>,
    /// The same cut round, for the round frames.
    faces: Vec<(&'static FigureKind, TextureSetId)>,
    mode: Mode,
    /// The player's figure (an index into `figures`) walking up to an enemy or a
    /// guarded city to attack it.
    attack_target: Option<(usize, Target)>,
    /// The selected figure (index into `figures`), marked by a turning circle under it and
    /// light about it.
    selected: Option<usize>,
    /// The turn of the circles on the ground, radians.
    circle_angle: f32,
    /// The battle screen (its interface is kept between battles).
    battle: BattleView,
    /// The primary button went down on the map: its release is an order.
    map_click: bool,
    /// Whose turn it is, and the day.
    turns: TurnOrder,
    end_turn_button: StoneButton,
    /// Opens the selected figure's squad.
    squad_button: StoneButton,
    /// The last click on a hero of the player's on the map.
    hero_clicks: DoubleClick<usize>,
    /// Opens the capital's screen, whoever stands there.
    capital_button: StoneButton,
    /// Opens the faction's spell book.
    spells_button: StoneButton,
    /// Opens the diplomacy dialog.
    diplomacy_button: StoneButton,
    /// How the two sides stand (see [`super::diplomacy`]).
    diplomacy: Diplomacy,
    /// The diplomacy dialog open, if any, and the dialogs by [`Talk::index`].
    talk: Option<Talk>,
    talk_dialogs: [Dialog; 5],
    /// A spy of the player's beside its mark, choosing a deed (see [`super::spy`]), and
    /// its window.
    spy_at: Option<(usize, Target)>,
    spy_dialog: Dialog<4>,
    /// What a spy scouted, while the squad screen shows it (only to look at).
    scouted: Option<Target>,
    squad_view: SquadView,
    /// The capital's buildings, over its screen.
    buildings_view: BuildingsView,
    /// The capital's hiring window, over its screen.
    hire_view: HireView,
    /// A merchant's stall, over the map: the merchant and the player's hero trading
    /// there, by index, while it is open.
    merchant_view: MerchantView,
    trading: Option<(usize, usize)>,
    /// A wizard's tower, over the map: the tower visited, by index, while it is open.
    tower_view: TowerView,
    visiting: Option<usize>,
    /// A mercenary camp, over the map: the camp and the player's hero hiring there.
    camp_view: CampView,
    hiring_at: Option<(usize, usize)>,
    /// A training camp, over the map: the player's hero training there.
    training_view: TrainingView,
    training: Option<usize>,
    /// A resource market, over the map: the market the player's hero trades at.
    market_view: MarketView,
    market_at: Option<usize>,
    /// A hero of the player's choosing a skill for a level it gained.
    skill_view: SkillView,
    /// The faction's spell book, over the map.
    spells_view: SpellsView,
    /// The spells the player's faction knows.
    spellbook: Spellbook,
    /// The spell aimed at the map ("Cast" in the book): a click on a tile casts it, Esc
    /// sets it aside. What to choose shows on a plate at the top (its text, and whether
    /// the label shows it yet).
    casting: Option<&'static Spell>,
    cast_hint: (String, bool),
    cast_label: LabelId,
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
    /// The map's merchants, and each one's name label.
    merchants: Vec<Merchant>,
    merchant_labels: Vec<LabelId>,
    /// The map's wizard's towers, and each one's name label.
    towers: Vec<Tower>,
    tower_labels: Vec<LabelId>,
    /// The map's mercenary camps, and each one's name label.
    camps: Vec<Camp>,
    camp_labels: Vec<LabelId>,
    /// The map's training camps, and each one's name label.
    training_camps: Vec<TrainingCamp>,
    training_labels: Vec<LabelId>,
    /// The map's resource markets, and each one's name label.
    markets: Vec<Market>,
    market_labels: Vec<LabelId>,
    /// The map's ruins (those looted stay, empty); each one's sign label and whether it
    /// says they are looted.
    ruins: Vec<Ruin>,
    ruin_signs: Vec<(LabelId, bool)>,
    /// What the last treasure, bag of goods or cast gave (or why a cast did nothing),
    /// for a while: its text, whether the label shows it yet, and the seconds it has
    /// left.
    find_note: Option<(String, bool)>,
    find_note_left: f32,
    find_note_label: LabelId,
    /// The city whose garrison the battle is against, if it is.
    battle_city: Option<usize>,
    /// The ruins whose guard the battle is against, if it is, and the hero fighting it
    /// (indices into `ruins` and `figures`).
    battle_ruin: Option<(usize, usize)>,
    /// The battle is against the capital's garrison.
    battle_capital: bool,
    day_label: LabelId,
    /// The day the label shows, and whose turn (two players at one computer).
    shown_day: Option<(u32, usize)>,
    /// The sides' treasuries, by side: the player's (battles bring gold, the capital
    /// gold and mana each turn), and the rival's (its mines', sources' and cities'
    /// income, and the treasures it took).
    treasuries: [Treasury; 2],
    /// Two players at one computer: a person plays the rival's side too, and a curtain
    /// hides the map between their turns.
    hotseat: bool,
    /// The side whose person sits at the computer: whose figures take orders, whose
    /// treasury pays, and whose fog of war shows. The player's side against the
    /// computer.
    seat: usize,
    /// The curtain over the map before a side's turn (two players at one computer):
    /// the side, until its player begins the turn; and its dialog, by side.
    curtain: Option<usize>,
    curtain_dialogs: [Dialog; 2],
    /// The side of the figure fighting on the left in the battle: the side its gold and
    /// what it takes go to.
    battle_side: usize,
    /// The rival's turn, while it plays it (the player's orders wait).
    rival_turn: Option<RivalTurn>,
    /// "Rival's turn", shown at the top while it plays.
    rival_label: LabelId,
    /// The rival took the player's capital: the game is lost.
    capital_lost: bool,
    gold_label: LabelId,
    /// A line for each kind of mana, in [`Mana::ALL`] order.
    mana_labels: [LabelId; MANA_KINDS],
    shown_treasury: Option<(Treasury, Treasury)>,
    moves_label: LabelId,
    /// The movement points the label shows (left, per turn), if any.
    shown_moves: Option<[u32; 2]>,
    /// The way the selected figure may take, shown until it sets off.
    plan: Option<Plan>,
    /// The goals the player's figures were sent to and have not reached: each figure's
    /// way there shows again when it is selected.
    goals: Vec<(usize, (usize, usize))>,
    /// The figures the player is done with this turn (see [`MapKey::Finish`]).
    rested: Vec<usize>,
    walk: Option<Walk>,
    /// Where the selected figure can go (`None`: not the player's, or walking), and
    /// whether the ground does not show it yet.
    ways: Option<Ways>,
    ways_stale: bool,
    /// What a click would do now.
    act: Act,
    /// Space is held: figures walk faster.
    hurry: bool,
    /// How fast they walk and the battle goes (see [`Self::change_speed`]), the note of it
    /// and for how long that shows yet.
    speed: AnimationSpeed,
    speed_note: String,
    speed_note_left: f32,
    speed_label: LabelId,
    /// The light of "End turn" when nothing else is left to do: its breath's time.
    beckon: f32,
    marks: Marks,
    trail: TrailView,
    /// The ground changed since the minimap's picture was taken.
    picture_stale: bool,
    /// What each side has seen of the map, by side (the rival's only matters with two
    /// players at one computer).
    fogs: [Fog; 2],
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
    /// What is open over the map, how far it has opened, and how dark the map is under it.
    over: Option<Over>,
    opening: Opening,
    /// Something else came to show since the last frame: what it showed fades out.
    replaced: bool,
    backdrop: Tween,
    leaving: bool,
}

impl WorldScreen {
    /// `scene_textures` show the 3D layer that `scene` draws into, and what stands in
    /// front of it (see [`SceneFrame::begin_front`]). A new game opens
    /// [`START_MAP`] as its file sets it, against the computer or for two
    /// players at one computer (`hotseat`); `save` goes on with a saved game instead.
    /// Saves go to `saves_dir`.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        gpu: Gpu<'_>,
        renderer: &mut UiRenderer,
        scene: &mut SceneRenderer,
        scene_textures: [TextureSetId; 2],
        kit: Rc<UiKit>,
        assets_dir: &Path,
        viewport: [u32; 2],
        display: DisplaySettings,
        graphics: &GraphicsSettings,
        saves_dir: Option<PathBuf>,
        save: Option<&SaveGame>,
        hotseat: bool,
    ) -> Result<Self, MapError> {
        // A save says itself whether two play it.
        let hotseat = save.map_or(hotseat, |save| save.hotseat);
        let map_name = save.map_or(START_MAP, |save| save.map.as_str()).to_owned();
        let map_dir = assets_dir.join(&map_name);
        let landscape = &data::get().landscape;
        let config = WorldMap::load(&map_dir.join("map.toml"), landscape)?;
        let mut map = config.terrain.clone();

        let center = (map.width() / 2, map.height() / 2);
        let start = map.nearest(center, Terrain::Plains).unwrap_or(center);
        // The figures the map places, or those of the save. Each kind's model loads
        // once; a figure whose kind is unknown, whose tile is off the map or whose model
        // fails to load is reported and left out, and one whose model this build lacks
        // (not every model is published) is left out quietly.
        let saved: Vec<FigurePlacement> = save
            .map(|save| {
                // In a save from before neutrals no figure but the player's had moved: the
                // map's figure on its tile says whether it is one.
                let placed_neutral = |figure: &SavedFigure| {
                    save.version < 19
                        && config.figures().iter().any(|placed| {
                            placed.neutral
                                && placed.tile == (figure.tile[0], figure.tile[1])
                                && placed.kind == figure.kind
                        })
                };
                save.figures
                    .iter()
                    .map(|figure| FigurePlacement {
                        kind: figure.kind.clone(),
                        tile: (figure.tile[0], figure.tile[1]),
                        player: figure.player,
                        neutral: !figure.player && (figure.neutral || placed_neutral(figure)),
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
        // The merchants, with the wares a save says they have left.
        let merchants: Vec<Merchant> = config
            .merchants()
            .iter()
            .filter_map(|placement| {
                let (x, y) = placement.tile;
                if map.get(x, y).is_none() {
                    tracing::error!(tile = ?placement.tile, "a merchant stands off the map");
                    return None;
                }
                let saved = save.and_then(|save| {
                    save.merchants
                        .iter()
                        .find(|merchant| merchant.tile == [x, y])
                });
                let wares = saved.map_or(&placement.wares, |merchant| &merchant.wares);
                Some(Merchant::new(placement.tile, saved_items(wares).collect()))
            })
            .collect();
        // The mercenary camps, with the mercenaries a save says they have left this week.
        let camps: Vec<Camp> = config
            .camps()
            .iter()
            .filter_map(|placement| {
                let (x, y) = placement.tile;
                if map.get(x, y).is_none() {
                    tracing::error!(tile = ?placement.tile, "a camp stands off the map");
                    return None;
                }
                let stock = placement
                    .mercenaries
                    .iter()
                    .filter_map(|mercenary| mercenary_of(&mercenary.kind, mercenary.level))
                    .collect();
                let camp = Camp::new(placement.tile, stock);
                let saved =
                    save.and_then(|save| save.camps.iter().find(|camp| camp.tile == [x, y]));
                Some(match saved {
                    Some(saved) => camp.with_left(
                        saved
                            .mercenaries
                            .iter()
                            .filter_map(|mercenary| mercenary_of(&mercenary.kind, mercenary.level))
                            .collect(),
                    ),
                    None => camp,
                })
            })
            .collect();
        // The training camps.
        let training_camps: Vec<TrainingCamp> = config
            .training_camps()
            .iter()
            .filter_map(|&tile| {
                if map.get(tile.0, tile.1).is_none() {
                    tracing::error!(?tile, "a training camp stands off the map");
                    return None;
                }
                Some(TrainingCamp { tile })
            })
            .collect();
        // The resource markets, with the mana a save says they have left.
        let markets: Vec<Market> = config
            .markets()
            .iter()
            .filter_map(|placement| {
                let (x, y) = placement.tile;
                if map.get(x, y).is_none() {
                    tracing::error!(tile = ?placement.tile, "a market stands off the map");
                    return None;
                }
                let rates = placement.rates.iter().filter_map(|rate| {
                    let Some(kind) = Mana::named(&rate.kind) else {
                        tracing::error!(kind = %rate.kind, "a market trades an unknown mana");
                        return None;
                    };
                    Some(Rate {
                        kind,
                        buy: rate.buy,
                        sell: rate.sell,
                        stock: rate.stock,
                    })
                });
                let market = Market::new(placement.tile, rates);
                let saved =
                    save.and_then(|save| save.markets.iter().find(|market| market.tile == [x, y]));
                Some(match saved {
                    Some(saved) => market.with_left(|kind| saved.mana.get(kind.key()).copied()),
                    None => market,
                })
            })
            .collect();
        // The ruins: as the save keeps them (looted or not, the guard with its wounds),
        // or as the map places them (in a new game, or a save from before ruins).
        let ruins: Vec<Ruin> = config
            .ruins()
            .iter()
            .filter_map(|placement| {
                let (x, y) = placement.tile;
                if map.get(x, y).is_none() {
                    tracing::error!(tile = ?placement.tile, "ruins stand off the map");
                    return None;
                }
                if placement.gold == 0 && placement.items.is_empty() {
                    tracing::error!(tile = ?placement.tile, "ruins hold nothing");
                    return None;
                }
                let saved =
                    save.and_then(|save| save.ruins.iter().find(|ruin| ruin.tile == [x, y]));
                Some(placed_ruin(placement, saved))
            })
            .collect();
        // The wizard's towers, with the spells the map gives them.
        let towers: Vec<Tower> = config
            .towers()
            .iter()
            .filter_map(|placement| {
                let (x, y) = placement.tile;
                if map.get(x, y).is_none() {
                    tracing::error!(tile = ?placement.tile, "a tower stands off the map");
                    return None;
                }
                let spells = placement.spells.iter().filter_map(|key| {
                    let spell = spells::named(key);
                    if spell.is_none() {
                        tracing::error!(spell = %key, "a tower sells an unknown spell");
                    }
                    spell
                });
                Some(Tower::new(placement.tile, spells))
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
            .chain(ruins.iter().flat_map(|ruin| ruin.guard.units()))
            .map(|unit| unit.kind);
        // The kinds the capital hires come at any time: their bodies and portraits are
        // ready from the start.
        let hired = hire::fighters()
            .iter()
            .chain(hire::heroes())
            .map(|offer| offer.kind)
            .filter(|_| capital.is_some())
            // So do the mercenaries the camps hire out, every one of the map's.
            .chain(
                config
                    .camps()
                    .iter()
                    .flat_map(|camp| &camp.mercenaries)
                    .filter_map(|mercenary| figure::kind_named(&mercenary.kind)),
            );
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
            FigureModel::upload(kind, assets_dir, model, gpu.device, gpu.queue, scene)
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
            figure.neutral = placement.neutral;
            let state = save.and_then(|save| save.figures.get(index));
            if let Some(state) = state {
                figure.rank = Rank::new(state.level, state.experience);
                figure.skills = saved_skills(&state.skills);
                figure.skill_picks =
                    state.owed_picks(save.map_or(save::SAVE_VERSION, |save| save.version));
                figure.ward = state.ward;
                figure.rename(state.name.as_deref().unwrap_or_default(), display.language);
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
            .chain(cities.iter().flat_map(|city| city.garrison.units()))
            .chain(ruins.iter().flat_map(|ruin| ruin.guard.units()));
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
        let mut faces = Vec::new();
        for kind in portrait_kinds {
            let picture = |file: Option<&'static str>| {
                let file = file?;
                let path = assets_dir.join(file);
                if !path.is_file() {
                    return None;
                }
                (crate::engine::assets::load_rgba(&path))
                    .inspect_err(|error| tracing::error!("no portrait: {error}"))
                    .ok()
                    .map(|image| (file, image))
            };
            let mut upload = |(file, image): (&str, &crate::engine::assets::RgbaImage)| {
                renderer.create_texture_set(gpu.device, gpu.queue, file, image, None)
            };
            let Some((file, image)) = picture(kind.portrait) else {
                continue;
            };
            let wide = picture(kind.wide_portrait);
            let portrait = Portrait {
                picture: upload((file, &image)),
                wide: wide.map(|(file, image)| upload((file, &image))),
            };
            portraits.push((kind, portrait));
            faces.push((kind, upload((file, &cut_round(&image)))));
        }
        let models: Vec<Rc<FigureModel>> = models.into_iter().map(|(_, model)| model).collect();
        // Props keep clear of where the map places its figures, the same in a new game
        // and a saved one (where the figures may have walked off).
        let reserved = config.taken_tiles();
        // Figures walk round the props placed by hand.
        let prop_tiles: Vec<(usize, usize)> = config
            .placed_props()
            .filter_map(|point| map.tile_at(point.x, point.y))
            .collect();
        let detail = graphics.scenery_detail();
        let effects = graphics.effects_detail();
        let (device, queue) = (gpu.device, gpu.queue);
        let scenery = Scenery::new(
            &config, landscape, &detail, assets_dir, device, queue, scene,
        );
        // Where the relief rises, nobody walks (the ground is painted from the map as it
        // was, its surfaces know only the open ground). Nothing the map places belongs
        // there; a figure an older save left there steps down to the nearest free tile.
        map.raise_mountains(|x, y| scenery.relief().is_mountain(x, y));
        let climbs =
            |tile: (usize, usize)| map.get(tile.0, tile.1) == Some(super::map::Terrain::Mountains);
        for &tile in reserved.iter().filter(|&&tile| climbs(tile)) {
            tracing::error!(?tile, "the map places something on a mountain");
        }
        for index in 0..figures.len() {
            let tile = figures[index].tile();
            if !climbs(tile) {
                continue;
            }
            let stands = |free: (usize, usize)| {
                reserved.contains(&free)
                    || prop_tiles.contains(&free)
                    || figures.iter().any(|figure| figure.tile() == free)
            };
            if let Some(free) = path::nearest_free(&map, tile, stands) {
                tracing::info!(?tile, ?free, "a figure steps down from a mountain");
                let facing = figures[index].facing();
                figures[index].place(figure::tile_center(free), facing);
            }
        }

        let viewport = viewport.map(|side| side as f32);
        let scale = ui_scale(viewport);
        let world = Vec2::new(map.width() as f32, map.height() as f32);
        let mut camera = IsoCamera::new(
            world,
            Vec2::from(viewport),
            MIN_ZOOM * scale,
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
        let field_image = load_color(&assets_dir.join(arena::PICTURE), [1, 1], [20, 18, 18, 255]);
        let field =
            renderer.create_texture_set(gpu.device, gpu.queue, "battlefield", &field_image, None);
        let marks = Marks::new(gpu, renderer);
        scene.set_ground_mark(gpu.device, gpu.queue, &rune_circle::picture());
        let frame = BattleArt::load(
            |name, picture| renderer.create_texture_set(gpu.device, gpu.queue, name, picture, None),
            &assets_dir.join("ui"),
        );
        let bones = Bones::load(assets_dir, gpu, scene);
        let battle = BattleView::new(
            renderer,
            language,
            [field, marks.line],
            frame,
            bones,
            effects,
        );
        let end_turn_button = StoneButton::new(renderer, "End turn", true);
        let squad_button = StoneButton::new(renderer, "Squad", false);
        squad_button.relabel(renderer, language);
        let capital_button = StoneButton::new(renderer, "Capital", false);
        capital_button.relabel(renderer, language);
        let squad_view = SquadView::new(renderer, language, SQUAD_VIEW_BASE, effects);
        let buildings_view = BuildingsView::new(renderer, language, BUILDINGS_VIEW_BASE);
        let hire_view = HireView::new(renderer, language, HIRE_VIEW_BASE);
        let merchant_view = MerchantView::new(renderer, language, MERCHANT_VIEW_BASE);
        let tower_view = TowerView::new(renderer, language, PLAYER_MANA, TOWER_VIEW_BASE);
        let camp_view = CampView::new(renderer, language, CAMP_VIEW_BASE);
        let training_view = TrainingView::new(renderer, language, TRAINING_VIEW_BASE);
        let market_view = MarketView::new(renderer, language, MARKET_VIEW_BASE);
        let skill_view = SkillView::new(renderer, language, SKILL_VIEW_BASE);
        let spells_button = StoneButton::new(renderer, "Spells", false);
        spells_button.relabel(renderer, language);
        let diplomacy_button = StoneButton::new(renderer, "Diplomacy", false);
        diplomacy_button.relabel(renderer, language);
        let talk_dialogs = Talk::DIALOGS.map(|(title, buttons)| {
            let dialog = Dialog::new(renderer, title, buttons);
            dialog.relabel(renderer, language);
            dialog
        });
        let spy_dialog = Dialog::new(renderer, "Spy", SPY_BUTTONS);
        spy_dialog.relabel(renderer, language);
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
        let merchant_labels = merchants
            .iter()
            .map(|_| renderer.create_label(language.tr(Merchant::NAME), sign_style))
            .collect();
        let tower_labels = towers
            .iter()
            .map(|_| renderer.create_label(language.tr(Tower::NAME), sign_style))
            .collect();
        let camp_labels = camps
            .iter()
            .map(|_| renderer.create_label(language.tr(Camp::NAME), sign_style))
            .collect();
        let training_labels = training_camps
            .iter()
            .map(|_| renderer.create_label(language.tr(TrainingCamp::NAME), sign_style))
            .collect();
        let market_labels = markets
            .iter()
            .map(|_| renderer.create_label(language.tr(Market::NAME), sign_style))
            .collect();
        let ruin_signs = ruins
            .iter()
            .map(|ruin| {
                let label = renderer.create_label(language.tr(ruin.name()), sign_style);
                (label, ruin.looted)
            })
            .collect();
        let find_note_label = renderer.create_label("", sign_style);
        let speed_label = renderer.create_label("", sign_style);
        let cast_label = renderer.create_label("", sign_style);
        let rival_label = renderer.create_label(language.tr("Rival's turn"), sign_style);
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
        // Two players: the dialogs say which side won.
        let (victory_dialog, defeat_dialog) = if hotseat {
            (
                end_dialog(renderer, DAWN_WINS, FORGE_BEATEN_MESSAGE),
                end_dialog(renderer, FORGE_WINS, DAWN_BEATEN_MESSAGE),
            )
        } else {
            (
                end_dialog(renderer, "Victory!", VICTORY_MESSAGE),
                end_dialog(renderer, "Defeat", DEFEAT_MESSAGE),
            )
        };
        let curtain_dialogs = [0, 1].map(|side| {
            let mut dialog =
                Dialog::new(renderer, CURTAIN_TITLES[side], ["Begin turn", "Main menu"]);
            dialog.relabel(renderer, language);
            dialog.set_message(renderer, language.tr(CURTAIN_MESSAGES[side]));
            dialog
        });
        // Against the computer it plays the rival; two players play in turn, the game
        // going on in the turn it was saved in.
        let turns = if hotseat {
            TurnOrder::resumed(
                vec![Controller::Human, Controller::Human],
                save.map_or(1, |save| save.day),
                save.map_or(PLAYER_SIDE, |save| save.side),
            )
        } else {
            TurnOrder::on_day(
                vec![Controller::Human, Controller::Ai],
                save.map_or(1, |save| save.day),
            )
        };
        let seat = if hotseat {
            turns.current()
        } else {
            PLAYER_SIDE
        };
        let minimap = Minimap::new(
            gpu,
            renderer,
            [map.width(), map.height()],
            scenery.picture(),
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
            scene_textures,
            zoom_target: camera.zoom(),
            zoom_anchor: Vec2::from(viewport) / 2.0,
            yaw_target: camera.yaw(),
            pitch_target: camera.pitch(),
            turn_drag: None,
            camera,
            drawn_by: None,
            viewport,
            scale,
            display,
            language,
            pointer: PointerPosition::default(),
            router: PointerRouter::default(),
            drag: None,
            glide: Glide::default(),
            followed: None,
            edge_armed: false,
            minimap,
            minimap_drag: false,
            over_minimap: false,
            keys: HeldKeys::default(),
            focused: true,
            exit_dialog,
            exit_dialog_open: false,
            tile_label,
            shown_tile: None,
            prop_tiles,
            portraits,
            faces,
            mode: Mode::Map,
            attack_target: None,
            selected: None,
            circle_angle: 0.0,
            battle,
            map_click: false,
            turns,
            end_turn_button,
            squad_button,
            hero_clicks: DoubleClick::default(),
            capital_button,
            spells_button,
            diplomacy_button,
            diplomacy: save
                .and_then(|save| save.diplomacy.as_ref())
                .map(restored_diplomacy)
                .unwrap_or_default(),
            talk: None,
            talk_dialogs,
            spy_at: None,
            spy_dialog,
            scouted: None,
            squad_view,
            buildings_view,
            hire_view,
            merchant_view,
            trading: None,
            tower_view,
            visiting: None,
            camp_view,
            hiring_at: None,
            training_view,
            training: None,
            market_view,
            market_at: None,
            skill_view,
            spells_view,
            spellbook: save.map_or_else(
                || Spellbook::new(PLAYER_MANA),
                |save| {
                    Spellbook::saved(
                        PLAYER_MANA,
                        &save.spells,
                        save.spell_learned_this_turn,
                        &save.spells_cast,
                    )
                },
            ),
            casting: None,
            cast_hint: (String::new(), false),
            cast_label,
            capital,
            keep_visit: None,
            capital_label,
            sites,
            site_labels,
            cities,
            city_signs,
            treasures,
            treasure_labels,
            merchants,
            merchant_labels,
            towers,
            tower_labels,
            camps,
            camp_labels,
            training_camps,
            training_labels,
            markets,
            market_labels,
            ruins,
            ruin_signs,
            find_note: None,
            find_note_left: 0.0,
            find_note_label,
            battle_city: None,
            battle_ruin: None,
            battle_capital: false,
            day_label,
            shown_day: None,
            treasuries: save.map_or_else(Default::default, |save| {
                [
                    Treasury::saved(save.gold, &save.mana),
                    Treasury::saved(save.rival_gold, &save.rival_mana),
                ]
            }),
            hotseat,
            seat,
            // Two players: the first turn waits for its player.
            curtain: hotseat.then_some(seat),
            curtain_dialogs,
            battle_side: PLAYER_SIDE,
            rival_turn: None,
            rival_label,
            capital_lost: false,
            gold_label,
            mana_labels,
            shown_treasury: None,
            moves_label,
            shown_moves: None,
            plan: None,
            goals: Vec::new(),
            rested: Vec::new(),
            walk: None,
            ways: None,
            ways_stale: false,
            act: Act::default(),
            hurry: false,
            speed: AnimationSpeed::default(),
            speed_note: String::new(),
            speed_note_left: 0.0,
            speed_label,
            beckon: 0.0,
            marks,
            trail: TrailView::default(),
            picture_stale: false,
            fogs: [
                save.map(|save| &save.seen),
                save.map(|save| &save.rival_seen).filter(|_| hotseat),
            ]
            .map(|seen| match seen {
                Some(seen) if !seen.is_empty() => Fog::from_rows(map_width, map_height, seen),
                _ => Fog::new(map_width, map_height),
            }),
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
            over: None,
            opening: Opening::done(),
            replaced: false,
            backdrop: Tween::new(0.0),
            leaving: false,
        };
        screen.layout_dialog();
        if hotseat {
            screen.curtain_dialogs[seat].show();
        }
        screen.reveal();
        // A map nobody stands on yet hides nothing: there is no one to explore it.
        if screen.figures.is_empty() && screen.capital.is_none() {
            for fog in &mut screen.fogs {
                fog.reveal(start, (map_width + map_height) as f32);
            }
        }
        if screen.fogs[seat].take_changes() {
            let size = [map_width, map_height].map(|side| side as u32);
            let sight = screen.sight();
            if let Err(problem) = scene.set_sight(gpu.device, gpu.queue, size, &sight) {
                tracing::error!("the fog of war cannot be shown: {problem}");
            }
            screen.minimap.show(gpu.queue, &screen.fogs[seat]);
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
        self.battle.release(scene);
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
            rescale_zoom(&mut self.camera, previous_scale, self.scale);
        }
        self.zoom_target = self.camera.zoom();
        self.layout_dialog();
        self.refresh_hover();
    }

    /// The 3D layer's picture is drawn with `grid` pixels to a screen pixel (see
    /// `SceneRenderer::grid`).
    pub fn set_picture_grid(&mut self, grid: Vec2) {
        self.camera.set_grid(grid);
    }

    /// Display calibration changed (brightness, gamma).
    pub fn set_display(&mut self, display: DisplaySettings) {
        self.display = display;
    }

    pub fn pointer_moved(&mut self, x: f32, y: f32) {
        let moved = self.pointer.get().is_some_and(|before| before != [x, y]);
        self.pointer.moved([x, y]);
        // (Whoever sent a figure off by a click at the edge did not mean to pan there: the
        // edges wait until the pointer has left them.)
        if moved && (self.followed.is_none() || self.edge_push() == Vec2::ZERO) {
            self.edge_armed = true;
        }
        let position = Vec2::new(x, y);
        if let Some(last) = self.drag {
            self.followed = None;
            self.glide.stop();
            self.camera.pan_screen(position - last);
            self.drag = Some(position);
        }
        self.look_where_minimap_shows();
        self.drag_on_squad_view([x, y]);
        if let Some(last) = self.turn_drag {
            // The ground before the eye follows the pointer: dragging right circles the
            // eye to the left, dragging down raises it.
            let turn = (position - last) / self.scale.max(1e-3) * TURN_PER_PIXEL;
            self.yaw_target -= turn.x;
            self.pitch_target = IsoCamera::clamp_pitch(self.pitch_target + turn.y);
            self.turn_drag = Some(position);
        }
        self.refresh_hover();
    }

    /// Whether the squad screen takes the pointer: open, with nothing over it.
    fn squad_view_in_front(&self) -> bool {
        self.squad_view.is_open()
            && !self.leaving
            && !self.exit_dialog_open
            && !self.end_dialog_open
            && self.curtain.is_none()
            && self.talk.is_none()
            && self.spy_at.is_none()
            && self.skill_view.figure().is_none()
            && !self.hire_view.is_open()
            && !self.buildings_view.is_open()
    }

    /// The pointer moved to `at` over the squad screen: what it holds goes with it.
    fn drag_on_squad_view(&mut self, at: [f32; 2]) {
        if !self.squad_view_in_front() {
            return;
        }
        let hold = self.squad_view_hold();
        let figure = self.squad_view.figure();
        let figure = figure.and_then(|index| self.figures.get(index));
        let garrison = garrison_of(hold, &self.capital, &self.cities);
        if self.squad_view.pointer_moved(at, figure, garrison) {
            // What was pressed is dragged now, not clicked.
            self.router.reset();
        }
    }

    /// While the minimap is held, the view goes where the pointer is on it.
    fn look_where_minimap_shows(&mut self) {
        if self.minimap_drag
            && self.on_map()
            && let Some(at) = self.pointer.get()
        {
            self.followed = None;
            self.glide
                .pan_to(self.minimap.map_point(&self.camera, Vec2::from(at)));
        }
    }

    pub fn pointer_left(&mut self) {
        self.pointer.left();
        self.edge_armed = false;
        self.refresh_hover();
    }

    pub fn pointer_entered(&mut self) {
        self.pointer.entered();
        self.refresh_hover();
    }

    /// Focus went elsewhere: forget held keys, drags and presses.
    pub fn focus_lost(&mut self) {
        self.focused = false;
        self.edge_armed = false;
        self.minimap_drag = false;
        self.hurry = false;
        self.keys = HeldKeys::default();
        self.drag = None;
        self.turn_drag = None;
        self.battle.put_back();
        self.squad_view.put_back();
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
        if self.on_map() && self.over_minimap {
            self.map_click = false;
            self.minimap_drag = true;
            self.look_where_minimap_shows();
            return;
        }
        if self.battle.drag(self.router.hovered()) {
            self.refresh_hover();
            return;
        }
        if self.is_typing() && !self.squad_view.is_name(self.router.hovered()) {
            self.finish_typing();
        }
        if self.squad_view_in_front()
            && let Some(at) = self.pointer.get()
        {
            let hold = self.squad_view_hold();
            let figure = self.squad_view.figure();
            let figure = figure.and_then(|index| self.figures.get(index));
            let garrison = garrison_of(hold, &self.capital, &self.cities);
            self.squad_view.press(at, figure, garrison);
        }
        let on_button = self.on_map() && (self.router.hovered().is_some() || self.over_hud);
        let squad_open = self.squad_view.is_open();
        let skill_open = self.skill_view.figure().is_some();
        if self.exit_dialog_open
            || self.end_dialog_open
            || self.curtain.is_some()
            || self.talk.is_some()
            || self.spy_at.is_some()
            || self.mode == Mode::Battle
            || squad_open
            || skill_open
            || self.spells_view.is_open()
            || self.at_a_place()
            || on_button
        {
            self.router.press();
        }
        self.map_click = self.on_map() && !on_button;
    }

    /// Primary button up: clicks the pressed button, or orders the player's figure to
    /// the tile under the pointer (walking there, or up to an enemy to attack it).
    pub fn pointer_released(&mut self) {
        self.minimap_drag = false;
        let map_click = std::mem::take(&mut self.map_click);
        let released = self.router.release();
        if self.leaving {
            return;
        }
        if self.battle.is_dragging() {
            let over = (self.pointer.last())
                .and_then(|[x, y]| self.battle.hit_test(x, y, &self.kit).interactive());
            self.battle.drop_on(over, &mut self.figures);
            self.refresh_hover();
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
        } else if self.curtain.is_some() {
            match released {
                Some(id) if id == CURTAIN_ID + DIALOG_CONFIRM => self.lift_curtain(),
                Some(id) if id == CURTAIN_ID + DIALOG_CANCEL => self.open_exit_dialog(),
                _ => {}
            }
        } else if let Some(talk) = self.talk {
            match released {
                Some(id) if id == TALK_ID + DIALOG_CONFIRM => self.talk_confirmed(talk),
                Some(id) if id == TALK_ID + DIALOG_CANCEL => self.talk_cancelled(talk),
                _ => {}
            }
        } else if self.spy_at.is_some() {
            match released.and_then(|id| id.checked_sub(SPY_ID)) {
                Some(SPY_BACK) => self.close_spy(),
                Some(index) => {
                    if let Some(&deed) = Deed::ALL.get(index) {
                        self.spy_deed(deed);
                    }
                }
                None => {}
            }
        } else if self.skill_view.figure().is_some() {
            if let Some(skill) = self.skill_view.click(released) {
                self.learn_skill(skill);
            }
        } else if self.spells_view.is_open() {
            match self.spells_view.click(released) {
                Some(SpellsEvent::Back) => self.close_spells(),
                Some(SpellsEvent::Learn(spell)) => self.learn_spell(spell),
                Some(SpellsEvent::Cast(spell)) => self.aim_spell(spell),
                None => {}
            }
        } else if self.at_a_place() && self.hero_clicked_twice() {
            // The first of the two clicks opened the window of the place the hero is at.
            self.close_place();
            self.open_squad();
        } else if self.camp_view.is_open() {
            match self.camp_view.click(released) {
                Some(CampEvent::Back) => self.close_camp(),
                Some(CampEvent::Hire(index)) => self.hire_mercenary(index),
                None => {}
            }
        } else if self.training_view.is_open() {
            match self.training_view.click(released) {
                Some(TrainingEvent::Back) => self.close_training(),
                Some(TrainingEvent::Train(trainee)) => self.train(trainee),
                None => {}
            }
        } else if self.market_view.is_open() {
            match self.market_view.click(released) {
                Some(MarketEvent::Back) => self.close_market(),
                Some(MarketEvent::Trade(deal)) => self.trade_mana(deal),
                None => {}
            }
        } else if self.tower_view.is_open() {
            match self.tower_view.click(released) {
                Some(TowerEvent::Back) => self.close_tower(),
                Some(TowerEvent::Buy(spell)) => self.buy_spell(spell),
                None => {}
            }
        } else if self.merchant_view.is_open() {
            match self.merchant_view.click(released) {
                Some(MerchantEvent::Back) => self.close_trade(),
                Some(MerchantEvent::Buy(index)) => self.trade(true, index),
                Some(MerchantEvent::Sell(index)) => self.trade(false, index),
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
            let hold = self.squad_view_hold();
            if figure.is_some_and(|index| index >= self.figures.len()) {
                self.close_squad();
            } else {
                let mut figure = figure.and_then(|index| self.figures.get_mut(index));
                let mut garrison = match hold {
                    Some(Hold::Capital) => {
                        self.capital.as_mut().map(|capital| &mut capital.garrison)
                    }
                    Some(Hold::City(city)) => {
                        self.cities.get_mut(city).map(|city| &mut city.garrison)
                    }
                    None => None,
                };
                let at = self.pointer.last().unwrap_or_default();
                let dropped =
                    (self.squad_view).release(at, figure.as_deref_mut(), garrison.as_deref_mut());
                let event = if dropped {
                    None
                } else {
                    let now = Instant::now();
                    (self.squad_view).click(released, now, figure, garrison.as_deref())
                };
                match event {
                    Some(SquadEvent::Close) => self.close_squad(),
                    Some(SquadEvent::Upgrade) => self.upgrade_city(hold),
                    Some(SquadEvent::Buildings) => self.open_buildings(),
                    Some(SquadEvent::Hire(grid, cell)) => {
                        self.open_hire(HireFor::Place(grid, cell));
                    }
                    Some(SquadEvent::HireHero) => self.open_hire(HireFor::Hero),
                    Some(SquadEvent::Turned) => self.turn_squad_view(),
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
        } else if released == Some(SPELLS_ID) && self.spells_button.enabled {
            self.open_spells();
        } else if released == Some(DIPLOMACY_ID) && self.diplomacy_button.enabled {
            self.open_diplomacy();
        } else if map_click && self.on_map() && self.router.hovered().is_none() {
            if self.casting.is_some() {
                self.cast_at_pointer();
            } else if self.hero_clicked_twice() {
                self.open_squad();
            } else {
                self.click_map();
            }
        }
        self.refresh_hover();
    }

    /// Whether the map takes the pointer and keys (no dialog, no battle, no curtain).
    fn on_map(&self) -> bool {
        self.mode == Mode::Map
            && self.rival_turn.is_none()
            && self.curtain.is_none()
            && self.talk.is_none()
            && self.spy_at.is_none()
            && !self.exit_dialog_open
            && !self.end_dialog_open
            && !self.leaving
            && !self.squad_view.is_open()
            && !self.spells_view.is_open()
            && !self.at_a_place()
            && self.skill_view.figure().is_none()
    }

    /// Right button down: start dragging the map; in a battle, learn of the fighter there.
    pub fn drag_pressed(&mut self) {
        if self.pointer.pressed() {
            self.refresh_hover();
        }
        if self.mode == Mode::Battle && !self.exit_dialog_open && !self.leaving {
            let at = self.pointer.get().map(Vec2::from);
            if at.is_some_and(|at| self.battle.look_at(at)) {
                self.router.reset();
                self.refresh_hover();
            }
            return;
        }
        if self.squad_view_in_front() {
            self.finish_typing();
            let hold = self.squad_view_hold();
            let figure = self.squad_view.figure();
            let figure = figure.and_then(|index| self.figures.get(index));
            let garrison = garrison_of(hold, &self.capital, &self.cities);
            if let Some(at) = self.pointer.get()
                && self.squad_view.look_at(at, figure, garrison)
            {
                self.squad_view.put_back();
                self.router.reset();
                self.refresh_hover();
            }
            return;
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
        self.turn_drag = self.pointer.get().map(Vec2::from);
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
            TurnKey::Higher => self.keys.higher = held,
            TurnKey::Lower => self.keys.lower = held,
        }
    }

    /// Esc: set an aimed spell aside, close the open view, or open the return-to-menu
    /// dialog (or close it).
    pub fn back(&mut self) {
        if self.leaving {
            return;
        }
        if self.casting.take().is_some()
            || self.battle.put_back()
            || (!self.exit_dialog_open && self.battle.close_window())
        {
            self.refresh_hover();
            return;
        }
        if self.spells_view.is_open() {
            self.close_spells();
            return;
        }
        if self.merchant_view.is_open() {
            self.close_trade();
            return;
        }
        if self.tower_view.is_open() {
            self.close_tower();
            return;
        }
        if self.camp_view.is_open() {
            self.close_camp();
            return;
        }
        if self.training_view.is_open() {
            self.close_training();
            return;
        }
        if self.market_view.is_open() {
            self.close_market();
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
            if self.squad_view.step_back() {
                self.turn_squad_view();
            } else {
                self.close_squad();
            }
            return;
        }
        if self.spy_at.is_some() && !self.exit_dialog_open {
            self.close_spy();
            return;
        }
        // A diplomacy dialog closes, but an offer waits for its answer.
        if self.talk.is_some_and(|talk| talk != Talk::Offer) && !self.exit_dialog_open {
            self.close_talk();
            return;
        }
        // The dialog that says how the game ended closes first: the map stays.
        if self.end_dialog_open {
            self.end_dialog_open = false;
            self.router.reset();
            self.refresh_hover();
            return;
        }
        if self.exit_dialog_open {
            self.exit_dialog_open = false;
            self.router.reset();
            self.refresh_hover();
        } else {
            self.open_exit_dialog();
        }
    }

    /// "Return to the main menu?" over the map (or the curtain).
    fn open_exit_dialog(&mut self) {
        self.exit_dialog_open = true;
        self.exit_dialog.show();
        self.keys = HeldKeys::default();
        self.drag = None;
        self.turn_drag = None;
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
        } else if self.curtain.is_some() {
            self.lift_curtain();
        } else if let Some(talk) = self.talk {
            self.talk_confirmed(talk);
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
        self.picture_stale |= self.scenery.upload(queue, scene);
        let picture = self.picture_stale && !self.scenery.is_changing();
        if picture {
            self.picture_stale = false;
            self.minimap.set_ground(self.scenery.picture());
        }
        let fog = self.fogs[self.seat].take_changes();
        if fog || picture {
            self.minimap.show(queue, &self.fogs[self.seat]);
        }
        if (std::mem::take(&mut self.ways_stale) || fog)
            && let Err(problem) = scene.update_sight(queue, &self.sight())
        {
            tracing::error!("the fog of war cannot follow the figures: {problem}");
        }
    }

    /// What the ground shows of each tile (see [`SceneRenderer::set_sight`]): whether
    /// the side at the computer has seen it, and whether the selected figure reaches it.
    fn sight(&self) -> Vec<[u8; 2]> {
        let reach = self.ways.as_ref().map(|ways| ways.reach.as_slice());
        let byte = |shown: bool| if shown { u8::MAX } else { 0 };
        self.fogs[self.seat]
            .tiles()
            .enumerate()
            .map(|(index, seen)| {
                let reached = reach.is_some_and(|reach| reach.get(index) == Some(&true));
                [byte(seen), byte(reached)]
            })
            .collect()
    }

    /// Reveals the land around each side's figures (as they walk, too) in its fog: the
    /// player's, and the rival's with two players at one computer. Allies see what the
    /// other sees (from the alliance on).
    fn reveal(&mut self) {
        let allied = self.diplomacy.allied();
        for figure in self.figures.iter().filter(|figure| !figure.is_gone()) {
            let Some(side) = side_of(figure) else {
                continue;
            };
            let ally = allied.then(|| diplomacy::other(side));
            for seer in std::iter::once(side).chain(ally) {
                if seer == PLAYER_SIDE || self.hotseat {
                    self.fogs[seer].reveal(figure.tile(), fog::SIGHT_RADIUS);
                }
            }
        }
    }

    /// Whether figure `index` is someone else's under the fog of war of the side at the
    /// computer: not drawn, not picked.
    fn unseen(&self, index: usize) -> bool {
        let figure = &self.figures[index];
        !self.is_mine(figure) && !self.fogs[self.seat].is_seen(figure.tile())
    }

    /// Whether `figure` takes orders from the person at the computer (see `seat`).
    fn is_mine(&self, figure: &Figure) -> bool {
        side_of(figure) == Some(self.seat)
    }

    /// Whether a person plays `side` (its winners carry what they win in their bags).
    fn played(&self, side: Option<usize>) -> bool {
        side.is_some_and(|side| self.turns.controller_of(side) == Controller::Human)
    }

    pub fn update(&mut self, dt: f32) -> Option<WorldEvent> {
        self.fade.update(dt);
        self.scenery.update(dt);
        let hurry = if self.hurry && self.mode == Mode::Map {
            HURRY
        } else {
            1.0
        };
        let speed = self.speed.factor();
        let steps = walking_steps(dt * speed * hurry);
        for _ in 0..steps {
            for figure in self.figures.iter_mut() {
                figure.update(dt / steps as f32, speed * hurry);
            }
            // (In a battle the leaders stand on its field, not on the map.)
            if !self.battle.is_fighting() {
                self.reveal();
            }
            // Only on the map: in a battle the leaders stand in the formation, which can be
            // over the foe's own tile (a guarded bag) or a site beside it.
            if self.mode == Mode::Map {
                self.take_sites();
                self.take_treasures();
            }
        }
        self.trail.update(dt);
        if dt.is_finite() {
            self.speed_note_left -= dt.max(0.0);
        }
        // A spell is aimed at the map only: a battle, a dialog or a view sets it aside.
        if self.casting.is_some() && !self.on_map() {
            self.casting = None;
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
            self.circle_angle = rune_circle::turned(self.circle_angle, dt);
        }
        if self.leaving {
            return (self.fade.is_settled() && self.fade.value() >= 1.0)
                .then_some(WorldEvent::ExitToMenu);
        }
        self.advance_mode();
        self.play_rival(dt * speed * hurry);
        self.offer_skills();
        self.visit_keep();
        self.refresh_ways();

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
                let center = self.camera.center();
                self.camera.zoom_at(self.zoom_anchor, next);
                self.glide.shift(self.camera.center() - center);
            }
            // The view holds still under a dialog, the curtain, the squad screen or a
            // skill choice.
            if !self.exit_dialog_open
                && self.curtain.is_none()
                && !self.squad_view.is_open()
                && !self.spells_view.is_open()
                && !self.merchant_view.is_open()
                && !self.tower_view.is_open()
                && !self.camp_view.is_open()
                && !self.training_view.is_open()
                && !self.market_view.is_open()
                && self.skill_view.figure().is_none()
            {
                let direction = self.keys.direction() + self.edge_direction();
                if direction != Vec2::ZERO {
                    self.followed = None;
                    let step = direction.normalize_or_zero() * PAN_SPEED * self.scale * dt;
                    let from = self.glide.pan_origin(self.camera.center());
                    let target = from + self.camera.map_offset(step);
                    self.glide.pan_to(self.camera.clamp_to_map(target));
                }
                self.follow_walker(speed * hurry);
                let center = self.camera.center();
                let next = self.glide.step(center, dt);
                if next != center {
                    self.camera.look_at(next);
                }
                self.yaw_target += self.keys.turn() * TURN_SPEED * dt;
                self.pitch_target =
                    IsoCamera::clamp_pitch(self.pitch_target + self.keys.tilt() * TILT_SPEED * dt);
            }
            self.turn_towards_target(dt);
        }
        self.refresh_hover();
        self.act = self.act_under_pointer();
        self.beckon_end_turn(dt);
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
        self.end_turn_button.enabled = self.rival_turn.is_none();
        self.save_button
            .animate(hovered == Some(SAVE_ID), pressed == Some(SAVE_ID), dt);
        self.squad_button.enabled = self.on_map() && self.squad_figure().is_some();
        self.squad_button
            .animate(hovered == Some(SQUAD_ID), pressed == Some(SQUAD_ID), dt);
        // The capital's screen opens once nobody walks (a hero may be on its way in).
        self.capital_button.enabled = self.on_map()
            && self.seat == PLAYER_SIDE
            && self.capital.is_some()
            && self.attack_target.is_none()
            && !self.figures.iter().any(Figure::is_walking);
        self.capital_button
            .animate(hovered == Some(CAPITAL_ID), pressed == Some(CAPITAL_ID), dt);
        // The Ash Forge has no spell book yet.
        self.spells_button.enabled = self.on_map() && self.seat == PLAYER_SIDE;
        self.spells_button
            .animate(hovered == Some(SPELLS_ID), pressed == Some(SPELLS_ID), dt);
        self.diplomacy_button.enabled = self.on_map();
        self.diplomacy_button.animate(
            hovered == Some(DIPLOMACY_ID),
            pressed == Some(DIPLOMACY_ID),
            dt,
        );
        if self.spells_view.is_open() {
            self.refresh_spells();
        }
        self.spells_view.animate(hovered, pressed, dt);
        if let Some((merchant, hero)) = self.trading {
            self.merchant_view.refresh(
                &self.merchants[merchant],
                &self.figures[hero],
                self.treasuries[self.seat].gold,
            );
        }
        self.merchant_view.animate(hovered, pressed, dt);
        if let Some(tower) = self.visiting {
            self.tower_view.refresh(
                &self.towers[tower],
                &self.spellbook,
                self.treasuries[self.seat].gold,
            );
        }
        self.tower_view.animate(hovered, pressed, dt);
        self.refresh_camp();
        self.camp_view.animate(hovered, pressed, dt);
        self.refresh_training();
        self.training_view.animate(hovered, pressed, dt);
        self.refresh_market();
        self.market_view.animate(hovered, pressed, dt);
        if let Some(index) = self.squad_view.figure()
            && !self.squad_view.is_watching()
        {
            let keep = self.hold_of(index).map(|hold| self.keep_of(hold));
            self.squad_view.set_keep(keep);
        }
        self.squad_view.animate(hovered, pressed, dt);
        if let Some(capital) = &self.capital {
            self.buildings_view
                .refresh(&capital.buildings, self.treasuries[self.seat].gold);
        }
        self.buildings_view.animate(hovered, pressed, dt);
        if self.hire_view.is_open() {
            let standings = self.hire_standings();
            self.hire_view.refresh(standings);
        }
        self.hire_view.animate(hovered, pressed, dt);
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
        if let Some(side) = self.curtain {
            self.curtain_dialogs[side].animate(end_hovered, end_pressed, CURTAIN_ID, dt);
        }
        if let Some(talk) = self.talk {
            self.talk_dialogs[talk.index()].animate(end_hovered, end_pressed, TALK_ID, dt);
        }
        if self.spy_at.is_some() {
            self.spy_dialog
                .animate(end_hovered, end_pressed, SPY_ID, dt);
        }
        // The battle runs on behind the exit dialog, its buttons unlit.
        let (battle_hovered, battle_pressed) = if self.exit_dialog_open {
            (None, None)
        } else {
            (hovered, pressed)
        };
        self.battle
            .update(dt, speed, &mut self.figures, battle_hovered, battle_pressed);
        self.open_over_map(dt);
        None
    }

    /// What is open over the map now.
    fn over_map(&self) -> Option<Over> {
        let open = [
            (self.skill_view.figure().is_some(), Over::Skills),
            (self.hire_view.is_open(), Over::Hire),
            (self.spells_view.is_open(), Over::Spells),
            (self.merchant_view.is_open(), Over::Merchant),
            (self.tower_view.is_open(), Over::Tower),
            (self.camp_view.is_open(), Over::Camp),
            (self.training_view.is_open(), Over::Training),
            (self.market_view.is_open(), Over::Market),
            (self.buildings_view.is_open(), Over::Buildings),
            (
                self.squad_view.is_open() && self.squad_view.in_hero_window(),
                Over::Hero,
            ),
            (self.squad_view.is_open(), Over::Squad),
        ];
        (open.into_iter())
            .filter(|_| !matches!(self.mode, Mode::Battle | Mode::ToMap))
            .find_map(|(open, over)| open.then_some(over))
    }

    /// Each window that comes over the map opens, and the map goes dark under it; as it
    /// closes, what the map itself shows comes back so.
    fn open_over_map(&mut self, dt: f32) {
        let over = self.over_map();
        if over != self.over {
            self.over = over;
            let seconds = match over {
                Some(_) => WINDOW_FADE,
                None => WINDOW_GONE,
            };
            self.opening.begin_in(seconds);
            self.replaced = true;
            let dark = over.map_or(0.0, Over::backdrop);
            (self.backdrop).animate_to(dark, seconds, Easing::Linear);
        }
        self.opening.update(dt);
        self.backdrop.update(dt);
    }

    /// Whether what is typed goes into a line of text: the hero's name.
    pub fn is_typing(&self) -> bool {
        self.squad_view.is_naming() && self.squad_view_in_front()
    }

    /// The text `typed` goes into the line.
    pub fn type_text(&mut self, typed: &str) {
        if let Some(line) = self.squad_view.typed() {
            line.type_in(typed);
        }
    }

    /// A key that changes the line.
    pub fn type_key(&mut self, key: TextKey) {
        if let Some(line) = self.squad_view.typed() {
            line.press(key);
        }
    }

    /// Enter, or a click elsewhere: the line is as it should be.
    pub fn finish_typing(&mut self) {
        let figure = self.squad_view.figure();
        let figure = figure.and_then(|index| self.figures.get_mut(index));
        self.squad_view.finish_naming(figure);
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
                    Target::Ruin(ruin) => self.ruins.get(ruin).map(|ruin| ruin.tile),
                    Target::Capital => self.capital.as_ref().map(|capital| capital.tile),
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
                    if figure::is_spy(self.figures[hero].kind()) {
                        self.open_spy(hero, target);
                    } else {
                        self.go_to_battle(hero, target);
                    }
                }
            }
            Mode::ToBattle { hero, target } if faded_in => {
                let kit = Rc::clone(&self.kit);
                self.battle.layout(self.scale, self.viewport, &kit);
                self.battle_city = match target {
                    Target::City(city) => Some(city),
                    Target::Figure(_) | Target::Ruin(_) | Target::Capital => None,
                };
                self.battle_ruin = match target {
                    Target::Ruin(ruin) => Some((ruin, hero)),
                    Target::Figure(_) | Target::City(_) | Target::Capital => None,
                };
                self.battle_capital = target == Target::Capital;
                // The side on the left, and the foe's: the capital's buildings open the
                // branches of the player's fighters (see `Branches::of`); a person
                // playing a side carries what its leader wins.
                let side = side_of(&self.figures[hero]);
                self.battle_side = side.unwrap_or(PLAYER_SIDE);
                let foe_side = match target {
                    Target::Figure(enemy) => self.figures.get(enemy).and_then(side_of),
                    Target::City(city) => self.cities.get(city).and_then(|city| city.holder),
                    Target::Ruin(_) => None,
                    Target::Capital => Some(PLAYER_SIDE),
                };
                let built = |side: Option<usize>| {
                    self.capital
                        .as_ref()
                        .filter(|_| side == Some(PLAYER_SIDE))
                        .map(|capital| &capital.buildings)
                };
                let buildings = [built(side), built(foe_side)];
                let carry = [self.played(side), self.played(foe_side)];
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
                    // Ruins lend their guard no armor, as a city does.
                    Target::Ruin(ruin) => {
                        let ruin = &self.ruins[ruin];
                        Foe::Garrison {
                            garrison: &ruin.guard,
                            tile: ruin.tile,
                            guard: 0,
                        }
                    }
                    Target::Capital => match &self.capital {
                        Some(capital) => Foe::Garrison {
                            garrison: &capital.garrison,
                            tile: capital.tile,
                            guard: CAPITAL_GUARD,
                        },
                        None => {
                            // Taken in the meantime: no battle.
                            self.mode = Mode::Map;
                            self.fade.animate_to(0.0, BATTLE_FADE, Easing::EaseOutCubic);
                            return;
                        }
                    },
                };
                self.battle.start(
                    &mut self.figures,
                    hero,
                    foe,
                    buildings,
                    carry,
                    &self.models,
                    &self.portraits,
                    &self.faces,
                    &kit,
                );
                self.mode = Mode::Battle;
                self.router.reset();
                self.fade.animate_to(0.0, BATTLE_FADE, Easing::EaseOutCubic);
            }
            Mode::ToMap if faded_in => {
                let garrison = match (self.battle_city, self.battle_ruin) {
                    (Some(city), _) => self.cities.get_mut(city).map(|city| &mut city.garrison),
                    (None, Some((ruin, _))) => self.ruins.get_mut(ruin).map(|ruin| &mut ruin.guard),
                    (None, None) if self.battle_capital => {
                        self.capital.as_mut().map(|capital| &mut capital.garrison)
                    }
                    (None, None) => None,
                };
                let end = self
                    .battle
                    .finish(&mut self.figures, garrison)
                    .unwrap_or_default();
                // The gold and the city go to the side that fought on the left.
                let side = self.battle_side;
                self.treasuries[side].gold = self.treasuries[side].gold.saturating_add(end.gold);
                // Its garrison beaten, the city is that side's.
                if let Some(city) = self.battle_city.take()
                    && end.garrison_fell
                    && let Some(city) = self.cities.get_mut(city)
                    && city.take(side)
                {
                    tracing::info!(tile = ?city.tile, level = city.level(), side, "city taken");
                }
                // Its garrison beaten, the capital falls (the game is lost for its side).
                if std::mem::take(&mut self.battle_capital) && end.garrison_fell {
                    self.lose_capital();
                }
                // Their guard beaten to the last fighter, the ruins give the hero what lies
                // inside (before a fallen figure leaves the list: the hero stood).
                if let Some((ruin, hero)) = self.battle_ruin.take()
                    && end.garrison_fell
                {
                    self.loot_ruin(ruin, hero);
                }
                if let Some((beaten, foe)) = end.beaten {
                    self.step_back(beaten, foe);
                }
                if let Some(fallen) = end.fallen {
                    self.remove_figure(fallen);
                }
                self.mode = Mode::Map;
                self.router.reset();
                self.shown_tile = None;
                self.fade.animate_to(0.0, BATTLE_FADE, Easing::EaseOutCubic);
            }
            Mode::ToBattle { .. } | Mode::Battle | Mode::ToMap => {}
        }
    }

    /// The map fades into the battle of the player's figure `hero` against `target`.
    fn go_to_battle(&mut self, hero: usize, target: Target) {
        self.mode = Mode::ToBattle { hero, target };
        self.followed = None;
        self.glide.stop();
        self.minimap_drag = false;
        self.keys = HeldKeys::default();
        self.drag = None;
        self.turn_drag = None;
        self.fade
            .animate_to(1.0, BATTLE_FADE, Easing::EaseInOutCubic);
    }

    /// Figure `index` lost a battle to whoever stands on `foe` and got away: it steps back
    /// from there onto a free tile (see [`path::step_back`]), unless it stands in a city or
    /// has nowhere to go.
    fn step_back(&mut self, index: usize, foe: (usize, usize)) {
        let Some(at) = self.figures.get(index).map(Figure::tile) else {
            return;
        };
        let walls = self.cities.iter().any(|city| city.tile == at)
            || (self.capital.as_ref()).is_some_and(|capital| capital.tile == at);
        if walls {
            return;
        }
        let taken = |tile: (usize, usize)| {
            self.prop_tiles.contains(&tile)
                || self.is_place(tile)
                || (self.figures.iter()).any(|other| !other.is_gone() && other.tile() == tile)
        };
        let Some(tile) = path::step_back(&self.map, at, foe, taken) else {
            return;
        };
        tracing::info!(index, ?at, ?tile, "a beaten hero steps back");
        // (Whatever walk brought it here is over.)
        self.walk = self.walk.take().filter(|walk| walk.hero != index);
        self.figures[index].walk([figure::tile_center(tile)]);
        self.set_goal(index, None);
        self.plan = None;
        self.ways = None;
    }

    /// Whether something the map placed stands on `tile` that a figure enters or takes.
    fn is_place(&self, tile: (usize, usize)) -> bool {
        self.sites.iter().any(|place| place.tile == tile)
            || self.cities.iter().any(|place| place.tile == tile)
            || self.treasures.iter().any(|place| place.tile == tile)
            || self.is_visited(tile)
            || self.ruins.iter().any(|place| place.tile == tile)
            || (self.capital.as_ref()).is_some_and(|place| place.tile == tile)
    }

    /// Figure `index` fell for good: it leaves the map, and what points at figures
    /// follows the ones that stay (the selection, the rival's heroes still to act; a
    /// planned way may lead to the fallen one). The game may be over then.
    fn remove_figure(&mut self, index: usize) {
        if index >= self.figures.len() {
            return;
        }
        let fell = self.figures.remove(index).owner();
        let follow = |at: usize| match at.cmp(&index) {
            std::cmp::Ordering::Less => Some(at),
            std::cmp::Ordering::Equal => None,
            std::cmp::Ordering::Greater => Some(at - 1),
        };
        self.selected = self.selected.and_then(follow);
        self.followed = self.followed.and_then(follow);
        self.keep_visit = self.keep_visit.and_then(follow);
        self.goals = self
            .goals
            .iter()
            .filter_map(|&(hero, goal)| Some((follow(hero)?, goal)))
            .collect();
        self.rested = self
            .rested
            .iter()
            .filter_map(|&hero| follow(hero))
            .collect();
        self.walk = None;
        self.ways = None;
        if let Some(turn) = &mut self.rival_turn {
            turn.heroes = turn
                .heroes
                .iter()
                .filter_map(|&hero| follow(hero))
                .collect();
            turn.acting = turn.acting.and_then(|(hero, prize)| {
                let prize = match prize {
                    Some(Prize::Figure(at)) => follow(at).map(Prize::Figure),
                    other => other,
                };
                Some((follow(hero)?, prize))
            });
        }
        self.plan = None;
        tracing::info!(figures = self.figures.len(), "a fallen figure left the map");
        self.check_outcome(Some(fell));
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
    /// there (see [`Self::order`]), and with none selected clears the selection, or opens
    /// the capital it is on. While that figure walks, a click anywhere stops it.
    fn click_map(&mut self) {
        let clicked = self.clicked_figure();
        let commander = self.commander();
        if let Some(hero) = commander.filter(|&hero| self.figures[hero].is_walking()) {
            self.halt(hero);
            return;
        }
        match (clicked, commander) {
            (Some(index), Some(hero)) if !self.is_mine(&self.figures[index]) => {
                let tile = self.figures[index].tile();
                self.order(hero, tile);
            }
            (Some(index), _) => {
                // The hero already chosen, clicked where it stands at a merchant's, a
                // wizard's tower, a mercenary camp, a training camp or a market: its
                // window opens again.
                if self.selected == Some(index)
                    && !self.figures[index].is_walking()
                    && !figure::is_spy(self.figures[index].kind())
                {
                    if let Some(merchant) = self.merchant_of(index) {
                        self.open_trade(merchant, index);
                        return;
                    }
                    if let Some(tower) = self.tower_of(index) {
                        self.open_tower(tower);
                        return;
                    }
                    if let Some(camp) = self.camp_of(index) {
                        self.open_camp(camp, index);
                        return;
                    }
                    if self.training_camp_of(index).is_some() {
                        self.open_training(index);
                        return;
                    }
                    if let Some(market) = self.market_of(index) {
                        self.open_market(market);
                        return;
                    }
                }
                self.select(index);
            }
            (None, Some(hero)) => {
                if let Some(tile) = self.hovered_tile() {
                    self.order(hero, tile);
                }
            }
            (None, None) => {
                self.selected = None;
                self.plan = None;
                // With nobody to send there, the capital opens (once nobody walks).
                let capital = self
                    .hovered_tile()
                    .is_some_and(|tile| self.is_own_capital(tile));
                if capital && self.capital_button.enabled {
                    self.open_capital();
                }
            }
        }
    }

    /// A click where the pointer is, on the map or over the window of the place a hero is
    /// at: whether it is the second of a double one on a hero of the player's (selected by
    /// the first), which opens its squad. Only clicks on the map begin a double one.
    fn hero_clicked_twice(&mut self) -> bool {
        let hero = self
            .clicked_figure()
            .filter(|&index| self.is_mine(&self.figures[index]));
        let Some(hero) = hero else {
            self.hero_clicks.forget();
            return false;
        };
        let twice = self.hero_clicks.click(hero, Instant::now());
        if !twice && self.at_a_place() {
            self.hero_clicks.forget();
        }
        // (A click while it walks stops it.)
        twice && self.selected == Some(hero) && !self.figures[hero].is_walking()
    }

    /// Whether the window of a place on the map is open: a merchant's, a wizard's tower's,
    /// a mercenary or training camp's or a market's.
    fn at_a_place(&self) -> bool {
        self.merchant_view.is_open()
            || self.tower_view.is_open()
            || self.camp_view.is_open()
            || self.training_view.is_open()
            || self.market_view.is_open()
    }

    /// Closes it.
    fn close_place(&mut self) {
        self.close_trade();
        self.close_tower();
        self.close_camp();
        self.close_training();
        self.close_market();
    }

    /// The figure a click selects or attacks: the one whose body is under the pointer, or
    /// that stands on the tile there.
    fn clicked_figure(&self) -> Option<usize> {
        self.figure_under_pointer().or_else(|| {
            let tile = self.hovered_tile()?;
            (0..self.figures.len())
                .find(|&index| self.figures[index].tile() == tile && !self.unseen(index))
        })
    }

    /// The figure that takes the orders: the selected one, if it is the player's.
    fn commander(&self) -> Option<usize> {
        self.selected
            .filter(|&index| index < self.figures.len() && self.is_mine(&self.figures[index]))
    }

    /// Selects figure `index`; its way to where it was sent shows again (see
    /// [`Self::refresh_ways`]).
    fn select(&mut self, index: usize) {
        if self.selected != Some(index) {
            self.plan = None;
        }
        self.selected = Some(index);
    }

    /// Stops the player's figure `hero` on the next tile of its walk: the points of the
    /// steps left out are its again, and it does not attack at the end.
    fn halt(&mut self, hero: usize) {
        let left_out = self.figures[hero].halt();
        let attacking = self.attack_target.is_some_and(|(walker, _)| walker == hero);
        if left_out == 0 && !attacking {
            return;
        }
        if let Some(walk) = self.walk.take().filter(|walk| walk.hero == hero) {
            let walked = walk.costs.len().saturating_sub(left_out);
            let spent: u32 = walk.costs[..walked].iter().sum();
            self.figures[hero].moves = walk.before.saturating_sub(spent);
            // It may go on there later.
            self.set_goal(hero, Some(walk.goal));
            tracing::info!(left_out, moves_left = self.figures[hero].moves, "halted");
        }
        if attacking {
            self.attack_target = None;
        }
        self.keep_visit = self.keep_visit.filter(|&visitor| visitor != hero);
        self.plan = None;
    }

    /// Remembers where figure `hero` was sent, or forgets it.
    fn set_goal(&mut self, hero: usize, goal: Option<(usize, usize)>) {
        self.goals.retain(|&(sent, _)| sent != hero);
        self.goals.extend(goal.map(|goal| (hero, goal)));
    }

    /// Whether figure `index` still has something to do this turn for the player.
    fn can_act(&self, index: usize) -> bool {
        let figure = &self.figures[index];
        self.is_mine(figure)
            && !figure.is_gone()
            && !figure.is_walking()
            && figure.moves > 0
            && !self.rested.contains(&index)
    }

    /// Selects the next hero with something to do after the selected one (the previous
    /// one if `back`), round from the last to the first, and shows it.
    fn select_next(&mut self, back: bool) {
        let count = self.figures.len();
        let from = self.selected.filter(|&index| index < count);
        let next = (1..=count)
            .map(|step| match (from, back) {
                (Some(from), false) => (from + step) % count,
                (Some(from), true) => (from + count - step) % count,
                (None, false) => step - 1,
                (None, true) => count - step,
            })
            .find(|&index| self.can_act(index));
        if let Some(index) = next {
            self.select_and_show(index);
        }
    }

    fn select_and_show(&mut self, index: usize) {
        self.select(index);
        self.followed = Some(index).filter(|&index| self.figures[index].is_walking());
        self.glide.focus_on(self.figures[index].position());
    }

    /// The view goes along with the followed figure, `pace` times as fast as usual, while
    /// it walks and the player sees it.
    fn follow_walker(&mut self, pace: f32) {
        let Some(walker) = self.followed else { return };
        if let Some(figure) = self.figures.get(walker)
            && !self.unseen(walker)
        {
            let position = self.camera.clamp_to_map(figure.position());
            self.glide.follow(position, pace);
        }
        if !self.figures.get(walker).is_some_and(Figure::is_walking) {
            self.followed = None;
        }
    }

    /// An order from the keyboard; false (and nothing done) unless the map takes orders.
    pub fn map_key(&mut self, key: MapKey) -> bool {
        if !self.on_map() {
            return false;
        }
        self.casting = None;
        match key {
            MapKey::NextHero => self.select_next(false),
            MapKey::PreviousHero => self.select_next(true),
            MapKey::Hero(number) => {
                let hero = (0..self.figures.len())
                    .filter(|&index| {
                        self.is_mine(&self.figures[index]) && !self.figures[index].is_gone()
                    })
                    .nth(number);
                if let Some(hero) = hero {
                    self.select_and_show(hero);
                }
            }
            MapKey::Continue => {
                let plan = self
                    .plan
                    .as_ref()
                    .filter(|plan| Some(plan.hero) == self.selected)
                    .map(|plan| (plan.hero, plan.goal));
                if let Some((hero, goal)) = plan {
                    self.order(hero, goal);
                }
            }
            MapKey::Finish => {
                if let Some(hero) = self.commander() {
                    if !self.rested.contains(&hero) {
                        self.rested.push(hero);
                    }
                    self.select_next(false);
                }
            }
            MapKey::EndTurn => self.end_turn(),
            MapKey::Capital if self.capital_button.enabled => self.open_capital(),
            MapKey::Spells if self.spells_button.enabled => self.open_spells(),
            MapKey::Squad if self.squad_figure().is_some() => self.open_squad(),
            MapKey::Capital | MapKey::Spells | MapKey::Squad => {}
            MapKey::UsualView => {
                // The short way round: the target is kept within a few turns of zero.
                let turns = ((self.yaw_target - START_YAW) / TAU).round();
                self.yaw_target = START_YAW + turns * TAU;
                self.pitch_target = PITCH;
            }
        }
        self.refresh_hover();
        true
    }

    /// Space went down or up: figures walk faster while it is held on the map, the
    /// rival's too. False unless the map is on.
    pub fn hurry(&mut self, pressed: bool) -> bool {
        let watching = self.on_map()
            || (self.rival_turn.is_some() && self.mode == Mode::Map && !self.exit_dialog_open);
        self.hurry = pressed && watching;
        watching
    }

    /// The figures walk and the battle goes at `speed` from now on.
    pub fn set_speed(&mut self, speed: AnimationSpeed) {
        self.speed = speed;
    }

    /// Like [`Self::set_speed`], as the player asked for it: a note tells of it.
    pub fn change_speed(&mut self, speed: AnimationSpeed) {
        self.set_speed(speed);
        self.speed_note = self.language.animation_speed(speed);
        self.speed_note_left = SPEED_NOTE_TIME;
    }

    /// "End turn" lights up, breathing slowly, once no hero has anything left to do.
    fn beckon_end_turn(&mut self, dt: f32) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let idle = self.on_map()
            && !self.figures.iter().any(Figure::is_walking)
            && !(0..self.figures.len()).any(|index| self.can_act(index));
        let light = if idle {
            self.beckon = (self.beckon + dt * BECKON_SPEED) % TAU;
            BECKON * (0.6 - 0.4 * self.beckon.cos())
        } else {
            self.beckon = 0.0;
            0.0
        };
        let shown = &mut self.end_turn_button.beckon;
        *shown += (light - *shown) * (1.0 - (-BECKON_SHARPNESS * dt).exp());
    }

    /// What a click where the pointer is would do.
    fn act_under_pointer(&self) -> Act {
        let turned = self.drag.is_some() || self.turn_drag.is_some();
        if turned || self.minimap_drag {
            return Act::Drag;
        }
        let covered = self.exit_dialog_open || self.end_dialog_open || self.leaving;
        if self.rival_turn.is_some() && self.mode == Mode::Map && !covered {
            return Act::Wait;
        }
        let Some(tile) = self.hovered_tile() else {
            return Act::Nothing;
        };
        if let Some(spell) = self.casting {
            return match self.aimed(spell) {
                Some((_, _, Ok(()))) => Act::Cast,
                _ => Act::NoCast,
            };
        }
        let commander = self.commander();
        if commander.is_some_and(|hero| self.figures[hero].is_walking()) {
            return Act::Nothing;
        }
        let clicked = self.clicked_figure();
        if let Some(index) = clicked.filter(|&index| self.is_mine(&self.figures[index])) {
            return if self.selected != Some(index) {
                Act::Select
            } else if self.hold_of(index).is_some() {
                Act::View
            } else if self.is_visited(self.figures[index].tile())
                && !figure::is_spy(self.figures[index].kind())
            {
                Act::Visit
            } else {
                Act::Nothing
            };
        }
        let Some(hero) = commander else {
            return if clicked.is_none() && self.is_own_capital(tile) {
                Act::View
            } else {
                Act::Nothing
            };
        };
        let tile = clicked.map_or(tile, |index| self.figures[index].tile());
        if self.figures[hero].tile() == tile {
            return Act::Nothing;
        }
        let leads = self
            .ways
            .as_ref()
            .is_some_and(|ways| ways.hero == hero && ways.map.cost_to(tile).is_some());
        if !leads {
            return Act::Barred;
        }
        let spy = figure::is_spy(self.figures[hero].kind());
        if self.target_at(hero, tile).is_some() {
            return if spy { Act::Deed } else { Act::Attack };
        }
        let side = side_of(&self.figures[hero]);
        let home = self.is_own_capital(tile)
            || (self.cities.iter()).any(|city| city.tile == tile && city.holder == side);
        if home {
            Act::Enter
        } else if spy {
            // (It takes nothing and trades nowhere.)
            Act::Go
        } else if self.is_visited(tile) {
            Act::Visit
        } else if (self.treasures.iter()).any(|treasure| !treasure.taken && treasure.tile == tile) {
            Act::Take
        } else {
            Act::Go
        }
    }

    /// Whether the capital stands on `tile` and is the side's at the computer.
    fn is_own_capital(&self, tile: (usize, usize)) -> bool {
        self.seat == PLAYER_SIDE
            && (self.capital.as_ref()).is_some_and(|capital| capital.tile == tile)
    }

    /// Whether a place stands on `tile` whose window opens for a hero there: a
    /// merchant's, a wizard's tower, a mercenary or training camp or a market.
    fn is_visited(&self, tile: (usize, usize)) -> bool {
        self.merchants.iter().any(|place| place.tile == tile)
            || self.towers.iter().any(|place| place.tile == tile)
            || self.camps.iter().any(|place| place.tile == tile)
            || (self.training_camps.iter()).any(|place| place.tile == tile)
            || self.markets.iter().any(|place| place.tile == tile)
    }

    /// The mouse pointer's look for what a click would do.
    pub fn pointer(&self) -> Pointer {
        if self.mode == Mode::Battle && !self.exit_dialog_open && !self.leaving {
            return self.battle.pointer(self.pointer.get().map(Vec2::from));
        }
        let at = self.pointer.get();
        if self.squad_view_in_front() && at.is_some_and(|at| self.squad_view.turns_hero(at)) {
            return Pointer::Take;
        }
        self.act.pointer()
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

    /// What an order of the player's figure `hero` to `tile` attacks: an enemy there, a
    /// city someone else holds and guards, ruins someone guards, or the capital an enemy
    /// of its side guards; for a spy, its mark (anyone's but its side's, whatever the
    /// treaty; see [`super::spy`]).
    fn target_at(&self, hero: usize, tile: (usize, usize)) -> Option<Target> {
        let side = side_of(&self.figures[hero]);
        if figure::is_spy(self.figures[hero].kind()) {
            return self.spy_mark_at(side, tile);
        }
        let enemy = self.figures.iter().position(|figure| {
            self.diplomacy.hostile(side, side_of(figure))
                && !figure.is_gone()
                && figure.tile() == tile
        });
        let city = self
            .cities
            .iter()
            .position(|city| city.tile == tile && self.is_guarded_from(side, city));
        let ruin = self
            .ruins
            .iter()
            .position(|ruin| ruin.tile == tile && ruin.guarded());
        enemy
            .map(Target::Figure)
            .or(city.map(Target::City))
            .or(ruin.map(Target::Ruin))
            .or(self.is_walled_from(side, tile).then_some(Target::Capital))
    }

    /// Whether `city` is someone else's than `side`'s and guarded, to be fought for: one
    /// held by a side at peace is closed instead.
    fn is_guarded_from(&self, side: Option<usize>, city: &City) -> bool {
        city.holder != side && !city.unguarded() && open_to(&self.diplomacy, side, city.holder)
    }

    /// Whether the player's capital stands on `tile`, its garrison to be fought by `side`
    /// first.
    fn is_walled_from(&self, side: Option<usize>, tile: (usize, usize)) -> bool {
        side != Some(PLAYER_SIDE)
            && self.diplomacy.hostile(side, Some(PLAYER_SIDE))
            && self
                .capital
                .as_ref()
                .is_some_and(|capital| capital.tile == tile && !capital.garrison.units().is_empty())
    }

    /// Whether the player's figure `hero` cannot walk onto `tile`: under the fog of war,
    /// something stands there, or what someone else holds or guards.
    fn is_barred(&self, hero: usize, tile: (usize, usize)) -> bool {
        let side = side_of(&self.figures[hero]);
        // A spy enters no city but its side's, and no capital but its own.
        let spy = figure::is_spy(self.figures[hero].kind());
        let capital = side != Some(PLAYER_SIDE)
            && self
                .capital
                .as_ref()
                .is_some_and(|capital| capital.tile == tile);
        !self.fogs[self.seat].is_seen(tile)
            || self.prop_tiles.contains(&tile)
            || self
                .figures
                .iter()
                .enumerate()
                .any(|(index, other)| index != hero && !other.is_gone() && other.tile() == tile)
            || self.cities.iter().any(|city| {
                city.tile == tile
                    && (self.is_guarded_from(side, city)
                        || !open_to(&self.diplomacy, side, city.holder)
                        || (spy && city.holder != side))
            })
            || self
                .ruins
                .iter()
                .any(|ruin| ruin.tile == tile && ruin.guarded())
            || (capital
                && (spy
                    || !self.diplomacy.hostile(side, Some(PLAYER_SIDE))
                    || self.is_walled_from(side, tile)))
    }

    /// The ways of the player's figure `hero` from where it stands, over what the side at
    /// the computer knows of the map: what it can attack ends a way.
    fn paths_of(&self, hero: usize) -> PathMap {
        PathMap::new(&self.map, self.figures[hero].tile(), |tile| {
            if !self.is_barred(hero, tile) {
                Passage::Open
            } else if self.fogs[self.seat].is_seen(tile) && self.target_at(hero, tile).is_some() {
                Passage::End
            } else {
                Passage::Closed
            }
        })
    }

    /// A hash of all that [`Self::paths_of`] and the reach of figure `hero` depend on.
    fn ways_key(&self, hero: usize) -> u64 {
        let mut hasher = DefaultHasher::new();
        let fog = &self.fogs[self.seat];
        (hero, self.figures[hero].moves, self.seat, fog.version()).hash(&mut hasher);
        stance_row(self.diplomacy.stance()).hash(&mut hasher);
        for figure in &self.figures {
            (figure.tile(), side_of(figure), figure.is_gone()).hash(&mut hasher);
        }
        for city in &self.cities {
            (city.holder, city.unguarded()).hash(&mut hasher);
        }
        for ruin in &self.ruins {
            ruin.guarded().hash(&mut hasher);
        }
        self.capital
            .as_ref()
            .is_some_and(|capital| capital.garrison.units().is_empty())
            .hash(&mut hasher);
        hasher.finish()
    }

    /// Finds the selected figure's ways again when something they depend on changed, and
    /// its way to where it was sent (forgetting that when none leads there now). None
    /// while it walks, or when it is not the player's to order.
    fn refresh_ways(&mut self) {
        let hero = self.commander().filter(|&hero| {
            let figure = &self.figures[hero];
            !figure.is_walking() && !figure.is_gone() && self.mode == Mode::Map
        });
        let Some(hero) = hero.filter(|_| self.rival_turn.is_none()) else {
            self.ways = None;
            return;
        };
        let key = self.ways_key(hero);
        if self.ways.as_ref().is_some_and(|ways| ways.key == key) {
            return;
        }
        let map = self.paths_of(hero);
        let moves = self.figures[hero].moves;
        let (width, height) = (self.map.width(), self.map.height());
        let mut reach: Vec<bool> = (0..width * height)
            .map(|index| map.within((index % width, index / width), moves))
            .collect();
        // Its own tile is no hole in the light over the rest.
        if reach.contains(&true) {
            let (x, y) = self.figures[hero].tile();
            if let Some(own) = reach.get_mut(y * width + x) {
                *own = true;
            }
        }
        let goal = self
            .goals
            .iter()
            .find(|&&(sent, _)| sent == hero)
            .map(|&(_, goal)| goal);
        self.plan = goal.and_then(|goal| {
            let tiles = map.to(goal).filter(|tiles| tiles.len() > 1)?;
            Some(Plan { hero, goal, tiles })
        });
        if self.plan.is_none() {
            self.set_goal(hero, None);
        }
        self.ways = Some(Ways {
            key,
            hero,
            map,
            reach,
        });
        self.ways_stale = true;
    }

    /// Orders figure `hero` to `tile` (see [`Self::target_at`] for what it attacks
    /// there). The first order to a tile shows the way there; the same order again sets
    /// off: the figure walks the steps this turn's movement points pay for, and attacks
    /// if the points reach the enemy too (see [`turns`]); the rest of the way stays shown
    /// for the turns after. Orders wait while the figure walks, or another one walks up
    /// to an enemy; a tile it cannot reach clears the plan, and so does one under the fog
    /// of war, which no way crosses.
    fn order(&mut self, hero: usize, tile: (usize, usize)) {
        if self.figures[hero].is_walking() || self.attack_target.is_some() {
            return;
        }
        let side = side_of(&self.figures[hero]);
        // A spy walks up to its mark whatever the treaty and takes nothing.
        let spy = figure::is_spy(self.figures[hero].kind());
        // A treaty refuses the order: no attack on the other side, no taking its places.
        if let Some(other) = self.at_peace_over(side, tile).filter(|_| !spy) {
            let stance = self
                .language
                .tr(STANCES_WITH[stance_row(self.diplomacy.stance())][other]);
            self.find_note = Some((self.language.no_attacks(stance), false));
            self.find_note_left = FIND_NOTE_TIME;
            self.set_goal(hero, None);
            self.plan = None;
            return;
        }
        let way = self.paths_of(hero).to(tile);
        let Some(tiles) = way.filter(|tiles| tiles.len() > 1) else {
            tracing::debug!(?tile, "no way there");
            self.set_goal(hero, None);
            self.plan = None;
            return;
        };
        let target = self.target_at(hero, tile);
        let confirmed = self
            .plan
            .as_ref()
            .is_some_and(|plan| plan.hero == hero && plan.goal == tile);
        let costs = self.way_costs(hero, &tiles);
        let walker = &self.figures[hero];
        let steps = turns::turns_of_steps(&costs, walker.moves, walker.move_points());
        let now = steps.iter().take_while(|&&turn| turn == 0).count();
        if !confirmed || now == 0 {
            // Asked for the first time, or nothing left to walk with this turn: the way
            // shows.
            self.set_goal(hero, Some(tile));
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
        // An attack is paid for as it sets off; a spy pays only for the way, its deed
        // taking the rest of the turn (going back pays nothing more).
        let paid = if spy { walked } else { now };
        let figure = &mut self.figures[hero];
        let before = figure.moves;
        figure.moves = before.saturating_sub(costs[..paid].iter().sum());
        figure.walk(tiles[1..=walked].iter().copied().map(figure::tile_center));
        tracing::info!(
            steps = walked,
            moves_left = figure.moves,
            attack = attack.is_some(),
            "walking"
        );
        self.walk = Some(Walk {
            hero,
            goal: tile,
            before,
            costs: costs[..walked].to_vec(),
        });
        self.followed = Some(hero);
        self.edge_armed = false;
        self.rested.retain(|&rested| rested != hero);
        self.attack_target = attack.map(|target| (hero, target));
        let to_keep = self
            .capital
            .as_ref()
            .is_some_and(|capital| capital.tile == tile)
            || self.cities.iter().any(|city| city.tile == tile)
            || self.is_visited(tile);
        self.keep_visit = (reached && attack.is_none() && to_keep && !spy).then_some(hero);
        self.set_goal(hero, (!reached).then_some(tile));
        self.plan = (!reached).then(|| Plan {
            hero,
            goal: tile,
            tiles: tiles[now..].to_vec(),
        });
    }

    /// "End turn": the player's turn ends and the rival's begins (see
    /// [`Self::begin_turns`]).
    fn end_turn(&mut self) {
        let began = self.turns.end_turn();
        self.begin_turns(began);
    }

    /// The sides in `began` begin their turns, in order: a side's mines, sources and
    /// cities pay it (the player's capital too, and a new week restocks the camps and
    /// markets), and its figures get their movement points back (a hero with respite
    /// heals its squad a little). The last of them plays on: the rival at once (see
    /// [`Self::play_rival`]); the player once the autosave is written.
    fn begin_turns(&mut self, began: Vec<usize>) {
        self.rested.clear();
        self.walk = None;
        for side in began {
            // War declared by this side begins now.
            if self.diplomacy.turn_begins(side, self.turns.day()) {
                tracing::info!(side, day = self.turns.day(), "war began");
            }
            if side == PLAYER_SIDE {
                let income = self.income_of(PLAYER_SIDE);
                self.treasuries[PLAYER_SIDE].add(income);
                if let Some(capital) = &mut self.capital {
                    capital.buildings.new_turn();
                }
                self.spellbook.new_turn();
                self.casting = None;
                // A new week: every camp has the map's mercenaries again, every market
                // at least the map's stock.
                let day = self.turns.day();
                if camps::new_week(day) {
                    for camp in &mut self.camps {
                        camp.restock();
                    }
                    for market in &mut self.markets {
                        market.restock();
                    }
                    tracing::info!(
                        day,
                        camps = self.camps.len(),
                        markets = self.markets.len(),
                        "a new week: camps and markets restocked"
                    );
                }
                tracing::info!(
                    gold = self.treasuries[PLAYER_SIDE].gold,
                    income = income.gold,
                    mana = self.treasuries[PLAYER_SIDE].mana(PLAYER_MANA),
                    "income paid"
                );
                self.heal_in_keeps(PLAYER_SIDE);
            } else if side == RIVAL_SIDE {
                let income = self.income_of(RIVAL_SIDE);
                self.treasuries[RIVAL_SIDE].add(income);
                tracing::info!(
                    gold = self.treasuries[RIVAL_SIDE].gold,
                    income = income.gold,
                    "the rival's income paid"
                );
                // The rival's heroes heal in its cities when a person plays it.
                if self.played(Some(RIVAL_SIDE)) {
                    self.heal_in_keeps(RIVAL_SIDE);
                }
            }
            for figure in &mut self.figures {
                if side_of(figure) == Some(side) {
                    // A spell's ward lasts until its side's next turn.
                    figure.ward = 0;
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
        tracing::info!(
            day = self.turns.day(),
            side = self.turns.current(),
            "turn began"
        );
        if self.turns.controller() == Controller::Ai {
            let heroes: VecDeque<usize> = (0..self.figures.len())
                .filter(|&index| side_of(&self.figures[index]) == Some(self.turns.current()))
                .collect();
            tracing::info!(heroes = heroes.len(), "the rival's turn");
            self.rival_turn = Some(RivalTurn {
                heroes,
                acting: None,
                pause: RIVAL_START,
            });
            self.casting = None;
            self.attack_target = None;
            self.keys = HeldKeys::default();
            self.drag = None;
            self.turn_drag = None;
        } else {
            // A person's turn begins: keep it, in case the game is lost or left (once
            // a walk ordered last turn has ended and, with two players, the curtain is
            // lifted; see `update`).
            self.autosave_due = true;
            if self.hotseat {
                self.lower_curtain(self.turns.current());
            } else {
                self.greet(self.turns.current());
            }
        }
    }

    /// `side`'s person begins the turn: what the other side answered or declared shows
    /// at the top, and an offer made to it opens for its answer.
    fn greet(&mut self, side: usize) {
        if let Some(news) = self.diplomacy.take_news(side) {
            let other = diplomacy::other(side);
            let text = match news.told {
                Told::Accepted => ANSWERS[other][offered_column(news.stance)][1],
                Told::Refused => ANSWERS[other][offered_column(news.stance)][0],
                Told::WarDeclared => WAR_DECLARED[other],
            };
            self.find_note = Some((self.language.tr(text).to_owned(), false));
            self.find_note_left = FIND_NOTE_TIME;
        }
        if self.diplomacy.offer_to(side).is_some() {
            self.open_talk(Talk::Offer);
        }
    }

    /// "Diplomacy": the dialog for how the side at the computer stands with the other;
    /// a note instead while its offer waits or war is declared.
    fn open_diplomacy(&mut self) {
        let other = diplomacy::other(self.seat);
        let note = match (self.diplomacy.declared_by(), self.diplomacy.offer()) {
            (Some(by), _) if by == self.seat => Some(WAR_BEGINS[other]),
            (Some(by), _) => Some(WAR_DECLARED[by]),
            (None, Some(offer)) if offer.from == self.seat => Some(OFFER_WAITS[other]),
            _ => None,
        };
        if let Some(note) = note {
            self.find_note = Some((self.language.tr(note).to_owned(), false));
            self.find_note_left = FIND_NOTE_TIME;
            return;
        }
        if self.diplomacy.offer_to(self.seat).is_some() {
            self.open_talk(Talk::Offer);
            return;
        }
        self.open_talk(match self.diplomacy.stance() {
            Stance::War => Talk::War,
            Stance::Peace => Talk::Peace,
            Stance::Alliance => Talk::Alliance,
        });
    }

    fn open_talk(&mut self, talk: Talk) {
        self.talk = Some(talk);
        self.talk_dialogs[talk.index()].show();
        self.casting = None;
        self.keys = HeldKeys::default();
        self.drag = None;
        self.turn_drag = None;
        self.router.reset();
        self.refresh_hover();
    }

    fn close_talk(&mut self) {
        self.talk = None;
        self.router.reset();
        self.refresh_hover();
    }

    /// The left button of a diplomacy dialog (or Enter).
    fn talk_confirmed(&mut self, talk: Talk) {
        match talk {
            Talk::War => self.make_offer(Stance::Peace),
            Talk::Peace => self.make_offer(Stance::Alliance),
            Talk::Alliance => self.open_talk(Talk::Declare),
            Talk::Declare => self.declare_war(),
            Talk::Offer => self.answer_offer(true),
        }
    }

    /// The right button of a diplomacy dialog.
    fn talk_cancelled(&mut self, talk: Talk) {
        match talk {
            Talk::War | Talk::Alliance | Talk::Declare => self.close_talk(),
            Talk::Peace => self.open_talk(Talk::Declare),
            Talk::Offer => self.answer_offer(false),
        }
    }

    /// The side at the computer offers `stance` to the other: a person answers as their
    /// turn begins; the game at once (peace when it is the weaker, an alliance after a
    /// week of peace; see [`Diplomacy::accepts`]).
    fn make_offer(&mut self, stance: Stance) {
        self.close_talk();
        let (side, other) = (self.seat, diplomacy::other(self.seat));
        let note = if self.turns.controller_of(other) == Controller::Human {
            if !self.diplomacy.propose(side, stance) {
                return;
            }
            OFFER_SENT[other]
        } else {
            let weaker = self.might_of(other) < self.might_of(side);
            let day = self.turns.day();
            let accepts = self.diplomacy.accepts(stance, weaker, day);
            if accepts {
                self.diplomacy.agree(stance, day);
            }
            tracing::info!(?stance, weaker, accepts, "the rival answered an offer");
            ANSWERS[other][offered_column(stance)][usize::from(accepts)]
        };
        self.find_note = Some((self.language.tr(note).to_owned(), false));
        self.find_note_left = FIND_NOTE_TIME;
    }

    /// The side at the computer declares war: it begins with its next turn.
    fn declare_war(&mut self) {
        self.close_talk();
        let other = diplomacy::other(self.seat);
        if self.diplomacy.declare_war(self.seat) {
            tracing::info!(side = self.seat, "war declared");
            self.find_note = Some((self.language.tr(WAR_BEGINS[other]).to_owned(), false));
            self.find_note_left = FIND_NOTE_TIME;
        }
    }

    /// The side at the computer answers the other's offer: taken, the new stance shows.
    fn answer_offer(&mut self, accept: bool) {
        self.close_talk();
        let day = self.turns.day();
        if let Some(offer) = self.diplomacy.answer(self.seat, accept, day) {
            tracing::info!(stance = ?offer.stance, accept, "an offer answered");
            if accept {
                let stance = self
                    .language
                    .tr(STANCES_WITH[stance_row(offer.stance)][offer.from]);
                self.find_note = Some((self.language.stance_since(stance, day), false));
                self.find_note_left = FIND_NOTE_TIME;
            }
        }
    }

    /// The message of diplomacy dialog `talk` for the side at the computer.
    fn talk_message(&self, talk: Talk) -> String {
        let language = self.language;
        let other = diplomacy::other(self.seat);
        match talk {
            Talk::War | Talk::Peace | Talk::Alliance => {
                let stance = STANCES_WITH[stance_row(self.diplomacy.stance())][other];
                language.stance_since(language.tr(stance), self.diplomacy.since())
            }
            Talk::Declare => language.tr(WAR_BEGINS[other]).to_owned(),
            Talk::Offer => self
                .diplomacy
                .offer_to(self.seat)
                .map_or("", |offer| {
                    language.tr(OFFERS[offer.from][offered_column(offer.stance)])
                })
                .to_owned(),
        }
    }

    /// How strong `side` is, all told (see [`clash::might`]): its heroes' squads and
    /// the garrisons of its cities and capital.
    fn might_of(&self, side: usize) -> u64 {
        let heroes = self
            .figures
            .iter()
            .filter(|figure| !figure.is_gone() && side_of(figure) == Some(side))
            .map(|figure| clash::might(Party::Hero(figure)));
        let cities = self
            .cities
            .iter()
            .filter(|city| city.holder == Some(side))
            .map(|city| {
                clash::might(Party::Garrison {
                    garrison: &city.garrison,
                    guard: city.guard(),
                })
            });
        let capital = self
            .capital
            .as_ref()
            .filter(|_| side == PLAYER_SIDE)
            .map(|capital| {
                clash::might(Party::Garrison {
                    garrison: &capital.garrison,
                    guard: CAPITAL_GUARD,
                })
            });
        heroes.chain(cities).chain(capital).sum()
    }

    /// The other side of `side`'s if a figure, city or capital of it stands on `tile`
    /// while the two are at peace (an order there is refused).
    fn at_peace_over(&self, side: Option<usize>, tile: (usize, usize)) -> Option<usize> {
        let other = side.map(diplomacy::other)?;
        if self.diplomacy.hostile(side, Some(other)) {
            return None;
        }
        let figure = self.figures.iter().any(|figure| {
            !figure.is_gone() && figure.tile() == tile && side_of(figure) == Some(other)
        });
        let city = self
            .cities
            .iter()
            .any(|city| city.tile == tile && city.holder == Some(other));
        let capital = other == PLAYER_SIDE
            && self
                .capital
                .as_ref()
                .is_some_and(|capital| capital.tile == tile);
        (figure || city || capital).then_some(other)
    }

    /// Two players at one computer: the map hides behind the curtain until `side`'s
    /// player begins the turn (see [`Self::lift_curtain`]).
    fn lower_curtain(&mut self, side: usize) {
        self.curtain = Some(side);
        self.curtain_dialogs[side].show();
        self.talk = None;
        self.spy_at = None;
        // What the last player found or saved is not the next one's to read.
        self.find_note = None;
        self.save_note = None;
        self.casting = None;
        self.attack_target = None;
        self.keep_visit = None;
        self.plan = None;
        self.keys = HeldKeys::default();
        self.drag = None;
        self.turn_drag = None;
        self.router.reset();
        self.refresh_hover();
    }

    /// "Begin turn": the side behind the curtain sits at the computer; the map shows
    /// what it has seen, the view on its hero (the one it had selected, or its first).
    fn lift_curtain(&mut self) {
        let Some(side) = self.curtain.take() else {
            return;
        };
        self.seat = side;
        self.fogs[side].show_again();
        let mine = |index: usize| {
            self.figures
                .get(index)
                .is_some_and(|figure| self.is_mine(figure))
        };
        let selected = match self.selected {
            Some(index) if mine(index) => Some(index),
            _ => (0..self.figures.len()).find(|&index| mine(index)),
        };
        self.selected = selected;
        self.followed = None;
        self.glide.stop();
        if let Some(figure) = self.selected.and_then(|index| self.figures.get(index)) {
            self.camera.look_at(figure.position());
        }
        self.shown_tile = None;
        tracing::info!(side, day = self.turns.day(), "a player's turn began");
        self.router.reset();
        self.greet(side);
        self.refresh_hover();
    }

    /// The rival's turn goes on (on the map, with no dialog open): the hero acting walks
    /// on, the view following it while the player sees it; then it takes or attacks
    /// what it reached, and goes for its next goal while its points reach one (see
    /// [`ai::choose`]); then the next hero. Once none is left, the player's turn
    /// begins.
    fn play_rival(&mut self, dt: f32) {
        if self.mode != Mode::Map || self.exit_dialog_open || self.end_dialog_open || self.leaving {
            return;
        }
        let Some(acting) = self.rival_turn.as_ref().map(|turn| turn.acting) else {
            return;
        };
        if let Some((hero, prize)) = acting {
            if let Some(figure) = self.figures.get(hero)
                && figure.is_walking()
            {
                return;
            }
            // Arrived: then on to its next goal, if any (a fallen hero is gone).
            if let Some(turn) = &mut self.rival_turn {
                turn.acting = None;
                if hero < self.figures.len() {
                    turn.heroes.push_front(hero);
                }
            }
            if let Some(prize) = prize {
                self.rival_arrives(hero, prize);
            }
            return;
        }
        let Some(turn) = self.rival_turn.as_mut() else {
            return;
        };
        if turn.pause > 0.0 {
            if dt.is_finite() {
                turn.pause -= dt.max(0.0);
            }
            return;
        }
        match turn.heroes.pop_front() {
            Some(hero) => self.rival_sets_off(hero),
            None => {
                self.rival_turn = None;
                tracing::info!("the rival's turn ended");
                let began = self.turns.end_turn();
                self.begin_turns(began);
            }
        }
    }

    /// The goals the rival's `hero` may go for now (see [`ai`]), each with what it is:
    /// what it would take by stepping on, and what it would fight for if it takes its
    /// squad to be the stronger (see [`clash::stronger`]). What a figure stands on is
    /// that figure's to fight for first.
    fn rival_goals(&self, hero: usize) -> Vec<(Goal, Prize)> {
        let attacker = &self.figures[hero];
        let side = side_of(attacker);
        let standing = |tile: (usize, usize)| {
            self.figures
                .iter()
                .enumerate()
                .any(|(index, figure)| index != hero && !figure.is_gone() && figure.tile() == tile)
        };
        let goal = |tile, errand, worth| Goal {
            tile,
            errand,
            worth,
        };
        let mut goals = Vec::new();
        for (index, figure) in self.figures.iter().enumerate() {
            if index == hero || figure.is_gone() || !self.diplomacy.hostile(side, side_of(figure)) {
                continue;
            }
            let worth = match figure.owner() {
                Owner::Player => ai::WORTH_HERO,
                Owner::Neutral | Owner::Rival => ai::WORTH_NEUTRAL,
            };
            if clash::stronger(attacker, Party::Hero(figure)) {
                goals.push((
                    goal(figure.tile(), Errand::Fight, worth),
                    Prize::Figure(index),
                ));
            }
        }
        for (index, site) in self.sites.iter().enumerate() {
            if site.holder != side
                && open_to(&self.diplomacy, side, site.holder)
                && !standing(site.tile)
            {
                goals.push((
                    goal(site.tile, Errand::Take, ai::WORTH_SITE),
                    Prize::Site(index),
                ));
            }
        }
        for (index, city) in self.cities.iter().enumerate() {
            if city.holder == side
                || !open_to(&self.diplomacy, side, city.holder)
                || standing(city.tile)
            {
                continue;
            }
            let party = Party::Garrison {
                garrison: &city.garrison,
                guard: city.guard(),
            };
            let errand = if city.unguarded() {
                Errand::Take
            } else if clash::stronger(attacker, party) {
                Errand::Fight
            } else {
                continue;
            };
            goals.push((goal(city.tile, errand, ai::WORTH_CITY), Prize::City(index)));
        }
        if let Some(capital) = self.capital.as_ref().filter(|capital| {
            !standing(capital.tile) && self.diplomacy.hostile(side, Some(PLAYER_SIDE))
        }) {
            let party = Party::Garrison {
                garrison: &capital.garrison,
                guard: CAPITAL_GUARD,
            };
            let errand = if capital.garrison.units().is_empty() {
                Some(Errand::Take)
            } else {
                clash::stronger(attacker, party).then_some(Errand::Fight)
            };
            if let Some(errand) = errand {
                goals.push((
                    goal(capital.tile, errand, ai::WORTH_CAPITAL),
                    Prize::Capital,
                ));
            }
        }
        for (index, treasure) in self.treasures.iter().enumerate() {
            if !treasure.taken && !standing(treasure.tile) {
                goals.push((
                    goal(treasure.tile, Errand::Take, ai::WORTH_TREASURE),
                    Prize::Treasure(index),
                ));
            }
        }
        for (index, ruin) in self.ruins.iter().enumerate() {
            if ruin.looted || standing(ruin.tile) {
                continue;
            }
            let party = Party::Garrison {
                garrison: &ruin.guard,
                guard: 0,
            };
            let errand = if !ruin.guarded() {
                Errand::Take
            } else if clash::stronger(attacker, party) {
                Errand::Fight
            } else {
                continue;
            };
            goals.push((goal(ruin.tile, errand, ai::WORTH_RUINS), Prize::Ruin(index)));
        }
        goals
    }

    /// The rival's `hero` goes for its next goal (see [`ai::choose`]): it walks the
    /// steps its points pay for, seen where the player sees any of the way and at once
    /// in the fog (taking what it steps on all the same); nothing if no goal is in
    /// reach.
    fn rival_sets_off(&mut self, hero: usize) {
        if hero >= self.figures.len() {
            return;
        }
        let goals = self.rival_goals(hero);
        let listed: Vec<Goal> = goals.iter().map(|(goal, _)| *goal).collect();
        let figure = &self.figures[hero];
        let (from, moves, per_turn) = (figure.tile(), figure.moves, figure.move_points());
        let side = side_of(figure);
        let at_peace = !self.diplomacy.hostile(side, Some(PLAYER_SIDE));
        // Guarded cities, ruins and capital are fought from beside them, never crossed;
        // at peace the other side's cities and capital are closed.
        let taken =
            |at: (usize, usize)| {
                self.prop_tiles.contains(&at)
                    || self.figures.iter().enumerate().any(|(index, other)| {
                        index != hero && !other.is_gone() && other.tile() == at
                    })
                    || self.cities.iter().any(|city| {
                        city.tile == at
                            && city.holder != side
                            && (!city.unguarded() || !open_to(&self.diplomacy, side, city.holder))
                    })
                    || self
                        .ruins
                        .iter()
                        .any(|ruin| ruin.tile == at && ruin.guarded())
                    || self.capital.as_ref().is_some_and(|capital| {
                        capital.tile == at && (at_peace || !capital.garrison.units().is_empty())
                    })
            };
        let Some(chosen) = ai::choose(&self.map, from, moves, per_turn, &listed, &taken) else {
            tracing::debug!(hero, "the rival's hero has nothing in reach");
            return;
        };
        let prize = goals[chosen.goal].1;
        let walk: Vec<(usize, usize)> = chosen.tiles[1..=chosen.steps].to_vec();
        let seen = std::iter::once(from)
            .chain(walk.iter().copied())
            .chain(chosen.tiles.last().copied())
            .any(|tile| self.fogs[self.seat].is_seen(tile));
        tracing::info!(
            hero,
            ?prize,
            steps = chosen.steps,
            arrives = chosen.arrives,
            seen,
            "the rival's hero sets off"
        );
        let figure = &mut self.figures[hero];
        figure.moves = figure.moves.saturating_sub(chosen.cost);
        if seen {
            figure.walk(walk.iter().copied().map(figure::tile_center));
            self.followed = Some(hero);
        } else {
            // Out of sight: step by step at once, taking what lies on the way.
            let mut at = from;
            for &tile in &walk {
                let facing =
                    figure::facing_towards(figure::tile_center(at), figure::tile_center(tile))
                        .unwrap_or(self.figures[hero].facing());
                self.figures[hero].place(figure::tile_center(tile), facing);
                self.take_sites();
                self.take_treasures();
                at = tile;
            }
        }
        if let Some(turn) = &mut self.rival_turn {
            turn.acting = Some((hero, chosen.arrives.then_some(prize)));
            turn.pause = if seen { RIVAL_BEAT } else { 0.0 };
        }
    }

    /// The rival's `hero` reached `prize`: what it steps on it took on the way (see
    /// [`Self::take_sites`]); a figure of the player's it attacks in a battle the player
    /// plays; a neutral, a garrison or a guard it fights out of sight (see
    /// [`clash::fight_out`]), and a note tells the player how it ended where the player
    /// sees it, or where it was the player's.
    fn rival_arrives(&mut self, hero: usize, prize: Prize) {
        if hero >= self.figures.len() {
            return;
        }
        let seed = clock_seed();
        let (clash, tile, defender, players) = match prize {
            Prize::Site(_) | Prize::Treasure(_) => return,
            Prize::Figure(index) => {
                let Some(figure) = self.figures.get(index).filter(|_| index != hero) else {
                    return;
                };
                if self.played(side_of(figure)) {
                    tracing::info!(hero, player = index, "the rival attacks the player's hero");
                    self.go_to_battle(index, Target::Figure(hero));
                    return;
                }
                let (tile, name) = (figure.tile(), figure.kind().name);
                let (attacker, defender) = pair_mut(&mut self.figures, hero, index);
                let clash =
                    clash::fight_out(attacker, Defender::Hero(defender), Branches::Open, seed);
                // The fallen one's items go to the one that stands.
                match (clash.attacker_stands, clash.defender_stands) {
                    (true, false) => attacker.take_trophies(defender.gear.take_all(), false),
                    (false, true) => defender.take_trophies(attacker.gear.take_all(), false),
                    _ => {}
                }
                (clash, tile, name, false)
            }
            Prize::City(index) => {
                let Some(city) = self.cities.get_mut(index) else {
                    return;
                };
                if city.unguarded() {
                    return;
                }
                let players = city.holder == Some(PLAYER_SIDE);
                let branches = match &self.capital {
                    Some(capital) if players => Branches::Built(&capital.buildings),
                    _ => Branches::Open,
                };
                let guard = city.guard();
                let clash = clash::fight_out(
                    &mut self.figures[hero],
                    Defender::Garrison {
                        garrison: &mut city.garrison,
                        guard,
                    },
                    branches,
                    seed,
                );
                // Its garrison beaten, the city is the rival's.
                if !clash.defender_stands && city.take(RIVAL_SIDE) {
                    tracing::info!(tile = ?city.tile, "the rival took a city");
                }
                (clash, city.tile, GARRISON, players)
            }
            Prize::Capital => {
                let Some(capital) = self.capital.as_mut() else {
                    return;
                };
                if capital.garrison.units().is_empty() {
                    return;
                }
                let branches = Branches::of(Some(&capital.buildings));
                let clash = clash::fight_out(
                    &mut self.figures[hero],
                    Defender::Garrison {
                        garrison: &mut capital.garrison,
                        guard: CAPITAL_GUARD,
                    },
                    branches,
                    seed,
                );
                let tile = capital.tile;
                if !clash.defender_stands {
                    self.lose_capital();
                }
                (clash, tile, "Capital", true)
            }
            Prize::Ruin(index) => {
                let Some(ruin) = self.ruins.get_mut(index) else {
                    return;
                };
                if !ruin.guarded() {
                    return;
                }
                let clash = clash::fight_out(
                    &mut self.figures[hero],
                    Defender::Garrison {
                        garrison: &mut ruin.guard,
                        guard: 0,
                    },
                    Branches::Open,
                    seed,
                );
                let tile = ruin.tile;
                if clash.attacker_stands && !clash.defender_stands {
                    self.rival_loots(index, hero);
                }
                (clash, tile, Ruin::GUARD, false)
            }
        };
        let attacker = self.figures[hero].kind().name;
        if players || self.fogs[self.seat].is_seen(tile) {
            let language = self.language;
            let winner = clash.winner.map(|winner| match winner {
                Winner::Attacker => language.tr(attacker),
                Winner::Defender => language.tr(defender),
            });
            let note = language.battle_told(language.tr(attacker), language.tr(defender), winner);
            self.find_note = Some((note, false));
            self.find_note_left = FIND_NOTE_TIME;
        }
        // Whoever lost and lives steps back from the other.
        match (clash.winner, prize) {
            (Some(Winner::Attacker), Prize::Figure(index)) if clash.defender_stands => {
                let foe = self.figures[hero].tile();
                self.step_back(index, foe);
            }
            (Some(Winner::Defender), _) if clash.attacker_stands => self.step_back(hero, tile),
            _ => {}
        }
        // The fallen leave the map (the hero last: indices shift).
        if let Prize::Figure(index) = prize
            && !clash.defender_stands
        {
            self.remove_figure(index);
            let hero = if index < hero { hero - 1 } else { hero };
            if !clash.attacker_stands {
                self.remove_figure(hero);
            }
        } else if !clash.attacker_stands {
            self.remove_figure(hero);
        }
    }

    /// The rival took the player's capital: it is gone, and the game lost.
    fn lose_capital(&mut self) {
        if self.capital.take().is_none() {
            return;
        }
        self.capital_lost = true;
        self.squad_view.close();
        tracing::info!("the rival took the capital");
        self.check_outcome(None);
    }

    /// The rival's `hero` loots ruin `index`, its guard beaten: the gold into the
    /// rival's treasury, the items to the hero (worn where it has places for them).
    fn rival_loots(&mut self, index: usize, hero: usize) {
        let (Some(ruin), Some(figure)) = (self.ruins.get_mut(index), self.figures.get_mut(hero))
        else {
            return;
        };
        let mut found = Gear::default();
        if let Some(loot) = ruin.loot(&mut self.treasuries[RIVAL_SIDE], &mut found) {
            figure.take_trophies(found.take_all(), false);
            tracing::info!(tile = ?ruin.tile, gold = loot.gold, "the rival looted ruins");
        }
    }

    /// As `side`'s turn begins, its heroes standing in its capital or cities heal, with
    /// their squads, by the share the place gives; on the player's, each garrison (a
    /// city's anybody or nobody holds too) heals as well.
    fn heal_in_keeps(&mut self, side: usize) {
        if side == PLAYER_SIDE {
            if let Some(capital) = &mut self.capital {
                capital.garrison.rest(CAPITAL_HEAL);
            }
            for city in &mut self.cities {
                let heal = city.heal();
                city.garrison.rest(heal);
            }
        }
        for index in 0..self.figures.len() {
            if side_of(&self.figures[index]) != Some(side) {
                continue;
            }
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

    /// What comes into `side`'s treasury as each of its turns begins: its mines',
    /// sources' and cities', and the player's capital's gold and mana.
    fn income_of(&self, side: usize) -> Treasury {
        let mut income = self
            .capital
            .as_ref()
            .filter(|_| side == PLAYER_SIDE)
            .map(|_| Treasury::capital_income(PLAYER_MANA))
            .unwrap_or_default();
        income.add(income_of_sites(&self.sites, side));
        income.add(income_of_cities(&self.cities, side));
        income
    }

    /// The player's and the rival's figures take the gold mines and mana sources they
    /// step on, walking through or stopping, and the cities nobody guards that they walk
    /// into; the rival's walking into the player's capital nobody guards takes it.
    fn take_sites(&mut self) {
        let figures = &self.figures;
        let diplomacy = self.diplomacy;
        // The side of a figure standing on `tile` (neutrals take nothing).
        let taker = |tile: (usize, usize)| {
            let middle = figure::tile_center(tile);
            figures
                .iter()
                .filter(|figure| {
                    !figure.is_gone() && figure.position().distance(middle) < SITE_REACH
                })
                .find_map(taking_side)
        };
        for site in &mut self.sites {
            if let Some(side) = taker(site.tile)
                && open_to(&diplomacy, Some(side), site.holder)
                && site.take(side)
            {
                tracing::info!(kind = %site.kind.key(), tile = ?site.tile, side, "site taken");
            }
        }
        for city in &mut self.cities {
            if let Some(side) = taker(city.tile)
                && city.unguarded()
                && open_to(&diplomacy, Some(side), city.holder)
                && city.take(side)
            {
                tracing::info!(tile = ?city.tile, level = city.level(), side, "city taken");
            }
        }
        let lost = self.capital.as_ref().is_some_and(|capital| {
            capital.garrison.units().is_empty()
                && taker(capital.tile) == Some(RIVAL_SIDE)
                && diplomacy.hostile(Some(RIVAL_SIDE), Some(PLAYER_SIDE))
        });
        if lost {
            self.lose_capital();
        }
    }

    /// The player's and the rival's figures take the treasures and bags of goods they
    /// step on, walking through or stopping: riches into the side's treasury, goods to
    /// the figure that stepped there (into the bag of a figure a person plays; the
    /// game's wears what it has places for). Ruins nobody guards are looted the same
    /// way.
    fn take_treasures(&mut self) {
        for treasure in self.treasures.iter_mut().filter(|treasure| !treasure.taken) {
            let middle = figure::tile_center(treasure.tile);
            let Some(hero) = self.figures.iter_mut().find(|figure| {
                taking_side(figure).is_some()
                    && !figure.is_gone()
                    && figure.position().distance(middle) < SITE_REACH
            }) else {
                continue;
            };
            let Some(side) = side_of(hero) else {
                continue;
            };
            if self.turns.controller_of(side) != Controller::Human {
                let mut found = Gear::default();
                if treasure.take(&mut self.treasuries[side], &mut found) {
                    hero.take_trophies(found.take_all(), false);
                    tracing::info!(tile = ?treasure.tile, kind = treasure.name(), "the rival took a treasure");
                }
                continue;
            }
            if !treasure.take(&mut self.treasuries[side], &mut hero.gear) {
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
        // Ruins nobody guards (a map's) are looted by walking in, as a treasure is taken.
        for index in 0..self.ruins.len() {
            let ruin = &self.ruins[index];
            if ruin.looted || ruin.guarded() {
                continue;
            }
            let middle = figure::tile_center(ruin.tile);
            let hero = self.figures.iter().position(|figure| {
                taking_side(figure).is_some()
                    && !figure.is_gone()
                    && figure.position().distance(middle) < SITE_REACH
            });
            match hero {
                Some(hero) if self.played(side_of(&self.figures[hero])) => {
                    self.loot_ruin(index, hero);
                }
                Some(hero) => self.rival_loots(index, hero),
                None => {}
            }
        }
    }

    /// Figure `hero`, played by a person, loots ruin `index`, once nobody of its guard
    /// stands: the gold into its side's treasury, the items into its bag; a note says
    /// what it found.
    fn loot_ruin(&mut self, index: usize, hero: usize) {
        let (Some(ruin), Some(figure)) = (self.ruins.get_mut(index), self.figures.get_mut(hero))
        else {
            return;
        };
        let Some(side) = side_of(figure) else {
            return;
        };
        let Some(loot) = ruin.loot(&mut self.treasuries[side], &mut figure.gear) else {
            return;
        };
        let language = self.language;
        let names: Vec<&str> = loot
            .items
            .iter()
            .map(|item| language.tr(item.name))
            .collect();
        tracing::info!(
            tile = ?ruin.tile,
            gold = loot.gold,
            items = loot.items.len(),
            "ruins looted"
        );
        self.find_note = Some((language.ruins_looted(loot.gold, &names), false));
        self.find_note_left = FIND_NOTE_TIME;
    }

    /// Whether the game can be saved now: on the map, nobody walking, the game not over.
    fn can_save(&self) -> bool {
        self.saves_dir.is_some()
            && self.on_map()
            && self.ended.is_none()
            && self.attack_target.is_none()
            && !self.figures.iter().any(Figure::is_walking)
    }

    /// The figure whose squad "Squad" opens: the selected one, if it is the person's at
    /// the computer.
    fn squad_figure(&self) -> Option<usize> {
        self.selected.filter(|&index| {
            self.figures
                .get(index)
                .is_some_and(|figure| self.is_mine(figure))
        })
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

    /// The hold whose garrison the squad screen shows: a scouted city's or capital's,
    /// else the one the figure shown stands in; with no figure, the capital's.
    fn squad_view_hold(&self) -> Option<Hold> {
        match (self.scouted, self.squad_view.figure()) {
            (Some(Target::City(city)), _) => Some(Hold::City(city)),
            (Some(Target::Capital), _) => Some(Hold::Capital),
            (Some(_), _) => None,
            (None, Some(index)) => self.hold_of(index),
            (None, None) => Some(Hold::Capital),
        }
    }

    /// What a spy of `side` ordered onto `tile` goes for: a figure, a city or the capital
    /// that is not its side's (see [`super::spy`]).
    fn spy_mark_at(&self, side: Option<usize>, tile: (usize, usize)) -> Option<Target> {
        let figure = self.figures.iter().position(|figure| {
            !figure.is_gone() && figure.tile() == tile && side_of(figure) != side
        });
        let city = self
            .cities
            .iter()
            .position(|city| city.tile == tile && city.holder != side);
        let capital = self
            .capital
            .as_ref()
            .is_some_and(|capital| capital.tile == tile && side != Some(PLAYER_SIDE));
        figure
            .map(Target::Figure)
            .or(city.map(Target::City))
            .or(capital.then_some(Target::Capital))
    }

    /// Whose `target` is and whether anyone stands in it to poison; `None` for what no
    /// spy goes for (ruins) or what is gone.
    fn mark_of(&self, target: Target) -> Option<Mark> {
        match target {
            Target::Figure(index) => self.figures.get(index).map(|figure| Mark {
                side: side_of(figure),
                fighters: true,
            }),
            Target::City(index) => self.cities.get(index).map(|city| Mark {
                side: city.holder,
                fighters: !city.garrison.units().is_empty(),
            }),
            Target::Capital => self.capital.as_ref().map(|capital| Mark {
                side: Some(PLAYER_SIDE),
                fighters: !capital.garrison.units().is_empty(),
            }),
            Target::Ruin(_) => None,
        }
    }

    /// `target` named for the spy's window: what the hero is called, the city's sign, or the
    /// capital.
    fn mark_name(&self, target: Target) -> String {
        let language = self.language;
        match target {
            Target::Figure(index) => self
                .figures
                .get(index)
                .map_or_else(String::new, |figure| figure.called(language).to_owned()),
            Target::City(index) => self
                .cities
                .get(index)
                .map_or_else(String::new, |city| language.city(city.level())),
            Target::Capital | Target::Ruin(_) => language.tr("Capital").to_owned(),
        }
    }

    /// The spy `spy` stands beside `target`: its window offers the deeds the rules
    /// allow (the others grayed out).
    fn open_spy(&mut self, spy: usize, target: Target) {
        let (Some(mark), Some(side)) = (
            self.mark_of(target),
            self.figures.get(spy).and_then(side_of),
        ) else {
            return;
        };
        for (index, deed) in Deed::ALL.into_iter().enumerate() {
            let allowed = spy::allowed(deed, side, mark, &self.diplomacy);
            self.spy_dialog.set_enabled(index, allowed);
        }
        self.spy_at = Some((spy, target));
        self.spy_dialog.show();
        self.selected = Some(spy);
        self.plan = None;
        self.casting = None;
        self.keys = HeldKeys::default();
        self.drag = None;
        self.turn_drag = None;
        self.router.reset();
        self.refresh_hover();
    }

    fn close_spy(&mut self) {
        self.spy_at = None;
        self.router.reset();
        self.refresh_hover();
    }

    /// The spy whose window is open does `deed` to its mark, spending the rest of its
    /// turn. Caught at stealing or poisoning, it is put to death; scouting lifts the fog
    /// round the mark and shows its squad or garrison; stealing takes a share of its
    /// side's gold; poison takes a share of each of its fighters' health. A note says
    /// how it went.
    fn spy_deed(&mut self, deed: Deed) {
        let Some((spy, target)) = self.spy_at.take() else {
            return;
        };
        self.router.reset();
        let (Some(mark), Some(side)) = (
            self.mark_of(target),
            self.figures.get(spy).and_then(side_of),
        ) else {
            self.refresh_hover();
            return;
        };
        if !spy::allowed(deed, side, mark, &self.diplomacy) {
            self.refresh_hover();
            return;
        }
        // One deed a turn.
        self.figures[spy].moves = 0;
        let worked = spy::succeeds(deed, clock_seed());
        tracing::info!(?deed, ?target, worked, "a spy's deed");
        let note = if !worked {
            self.remove_figure(spy);
            Some(
                self.language
                    .tr("The spy was caught and put to death.")
                    .to_owned(),
            )
        } else {
            match deed {
                Deed::Scout => {
                    self.spy_scouts(side, target);
                    None
                }
                Deed::Steal => mark.side.map(|victim| {
                    let gold = spy::loot(self.treasuries[victim].gold);
                    self.treasuries[victim].gold -= gold;
                    self.treasuries[side].gold += gold;
                    self.language.spy_stole(gold, victim)
                }),
                Deed::Poison => {
                    let percent = spy::POISON_PERCENT;
                    let lost = match target {
                        Target::Figure(index) => {
                            let figure = &mut self.figures[index];
                            let leader = squad::sapped(figure.health, figure.max_health(), percent);
                            figure.health -= leader;
                            leader + figure.squad.sap(percent)
                        }
                        Target::City(index) => self.cities[index].garrison.sap(percent),
                        Target::Capital => self
                            .capital
                            .as_mut()
                            .map_or(0, |capital| capital.garrison.sap(percent)),
                        Target::Ruin(_) => 0,
                    };
                    let garrison = !matches!(target, Target::Figure(_));
                    Some(self.language.spy_poisoned(lost, garrison))
                }
            }
        };
        if let Some(note) = note {
            self.find_note = Some((note, false));
            self.find_note_left = FIND_NOTE_TIME;
        }
        self.refresh_hover();
    }

    /// A spy of `side` scouted `target`: the side's fog lifts round it, and the squad
    /// screen shows its squad or garrison, only to look at.
    fn spy_scouts(&mut self, side: usize, target: Target) {
        let tile = match target {
            Target::Figure(index) => self.figures.get(index).map(Figure::tile),
            Target::City(index) => self.cities.get(index).map(|city| city.tile),
            Target::Capital => self.capital.as_ref().map(|capital| capital.tile),
            Target::Ruin(_) => None,
        };
        if let Some(tile) = tile {
            self.fogs[side].reveal(tile, spy::SCOUT_RADIUS);
        }
        let (figure, keep) = match target {
            Target::Figure(index) => (Some(index), None),
            Target::City(index) => (None, Some(self.keep_of(Hold::City(index)))),
            Target::Capital => (None, Some(Keep::Capital { heal: CAPITAL_HEAL })),
            Target::Ruin(_) => return,
        };
        self.scouted = Some(target);
        self.squad_view.open_watched(figure, keep);
        let kit = Rc::clone(&self.kit);
        self.squad_view.layout(self.scale, self.viewport, &kit);
        self.keys = HeldKeys::default();
        self.drag = None;
        self.turn_drag = None;
        self.router.reset();
    }

    fn close_squad(&mut self) {
        self.squad_view.close();
        self.scouted = None;
        self.buildings_view.close();
        self.hire_view.close();
        self.router.reset();
        self.refresh_hover();
    }

    /// The hero's window opened over the garrison's screen, or closed.
    fn turn_squad_view(&mut self) {
        let kit = Rc::clone(&self.kit);
        self.squad_view.layout(self.scale, self.viewport, &kit);
        self.router.reset();
        self.refresh_hover();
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
        let gold = self.treasuries[self.seat].gold;
        match self.hire_view.target() {
            None => Vec::new(),
            Some(HireFor::Hero) => {
                let occupied = self.capital_occupied();
                hire::heroes()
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
                hire::fighters()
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
        match ranks.hire(offer, cell, &mut self.treasuries[self.seat]) {
            Ok(()) => {
                tracing::info!(
                    kind = offer.kind.name,
                    into = ?grid,
                    cell = %cell.name(),
                    gold = self.treasuries[self.seat].gold,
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
        let standing = hire::hero_standing(
            offer,
            self.treasuries[self.seat].gold,
            self.capital_occupied(),
        );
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
        self.treasuries[self.seat].gold -= offer.price;
        self.selected = Some(hero);
        self.plan = None;
        tracing::info!(
            kind = offer.kind.name,
            tile = ?tile,
            gold = self.treasuries[self.seat].gold,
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
            .refresh(&capital.buildings, self.treasuries[self.seat].gold);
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
        // The cards shown change only while the book is closed (a spell bought at a
        // tower): place them again.
        let kit = self.kit.clone();
        self.spells_view.layout(self.scale, self.viewport, &kit);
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
            .refresh(&self.spellbook, buildings, &self.treasuries[self.seat]);
    }

    /// "Learn": the faction learns `spell`, if it may and the treasury holds the mana.
    fn learn_spell(&mut self, spell: &'static Spell) {
        let none = Buildings::default();
        let buildings = self
            .capital
            .as_ref()
            .map_or(&none, |capital| &capital.buildings);
        match self
            .spellbook
            .learn(spell, buildings, &mut self.treasuries[self.seat])
        {
            Ok(()) => tracing::info!(
                spell = spell.key,
                mana = self.treasuries[self.seat].mana(self.spellbook.mana_of(spell)),
                "spell learned"
            ),
            Err(standing) => tracing::warn!(spell = spell.key, ?standing, "not learned"),
        }
        self.refresh_spells();
        self.refresh_hover();
    }

    /// "Cast": the book closes and `spell` waits for a tile of the map (see
    /// [`Self::cast_at_pointer`]).
    fn aim_spell(&mut self, spell: &'static Spell) {
        self.close_spells();
        let language = self.language;
        let prompt = language.tr(spell.effect.aim().prompt());
        self.cast_hint = (language.cast_hint(language.tr(spell.name), prompt), false);
        self.casting = Some(spell);
        // A note of an earlier find or cast would hide under the hint.
        self.find_note = None;
    }

    /// Where `spell` is aimed: the tile under the pointer (a figure's body counts for its
    /// tile), the figure there that a spell could reach, and whether this one may be cast
    /// at it. `None` off the map.
    fn aimed(&self, spell: &Spell) -> Option<Aimed> {
        let under = self.figure_under_pointer();
        let tile = under
            .map(|index| self.figures[index].tile())
            .or_else(|| self.hovered_tile())?;
        // The figure standing there, if the player can see it.
        let standing = under.or_else(|| {
            (0..self.figures.len()).find(|&index| {
                let figure = &self.figures[index];
                figure.tile() == tile && !figure.is_gone() && !self.unseen(index)
            })
        });
        // A squad of a side at peace is neither the caster's own nor its foe: no spell
        // reaches it.
        let standing = standing.filter(|&index| {
            let figure = &self.figures[index];
            self.is_mine(figure) || self.diplomacy.hostile(Some(self.seat), side_of(figure))
        });
        let may = spells::aim_at(
            spell.effect,
            self.fogs[self.seat].is_seen(tile),
            standing.map(|index| self.is_mine(&self.figures[index])),
        );
        Some((tile, standing, may))
    }

    /// A click on the map with a spell aimed: casts it at the tile under the pointer (a
    /// figure's body counts for its tile), paid in mana, and says what it did; or says
    /// why it would do nothing there, and the spell stays aimed.
    fn cast_at_pointer(&mut self) {
        let Some(spell) = self.casting else {
            return;
        };
        if self.spellbook.casting(spell, &self.treasuries[self.seat]) != Casting::Ready {
            self.casting = None;
            return;
        }
        let Some((tile, standing, aimed)) = self.aimed(spell) else {
            return;
        };
        let befell = match (aimed, spell.effect, standing) {
            (Err(miss), ..) => Err(miss),
            (Ok(()), SpellEffect::Reveal(radius), _) => {
                if self.fogs[self.seat].reveal(tile, radius as f32) {
                    Ok(spells::Cast::Revealed)
                } else {
                    Err(Miss::Clear)
                }
            }
            (Ok(()), effect, Some(index)) => {
                let figure = &mut self.figures[index];
                let whole = figure.max_health();
                spells::befall(
                    effect,
                    &mut figure.health,
                    whole,
                    &mut figure.squad,
                    &mut figure.ward,
                )
            }
            // Only the fog's spell is aimed at a tile with nobody on it.
            (Ok(()), _, None) => Err(Miss::NoOwn),
        };
        let language = self.language;
        let note = match befell {
            Ok(cast) => {
                // Ready, checked above: the treasury holds the mana.
                let paid = self
                    .spellbook
                    .pay_cast(spell, &mut self.treasuries[self.seat]);
                debug_assert!(paid.is_ok());
                tracing::info!(
                    spell = spell.key,
                    ?tile,
                    ?cast,
                    mana = self.treasuries[self.seat].mana(self.spellbook.mana_of(spell)),
                    "spell cast"
                );
                self.casting = None;
                language.cast_result(language.tr(spell.name), cast)
            }
            Err(miss) => {
                tracing::info!(spell = spell.key, ?tile, ?miss, "cast does nothing there");
                language.tr(miss.text()).to_owned()
            }
        };
        self.find_note = Some((note, false));
        self.find_note_left = FIND_NOTE_TIME;
    }

    /// "Build": `building` goes up in the capital, if it may and the treasury pays.
    fn build(&mut self, building: &'static Building) {
        let Some(capital) = &mut self.capital else {
            return;
        };
        match capital
            .buildings
            .build(building, &mut self.treasuries[self.seat])
        {
            Ok(()) => tracing::info!(
                building = building.key,
                gold = self.treasuries[self.seat].gold,
                "building built"
            ),
            Err(standing) => tracing::warn!(building = building.key, ?standing, "not built"),
        }
        self.buildings_view
            .refresh(&capital.buildings, self.treasuries[self.seat].gold);
        self.refresh_hover();
    }

    /// Where figure `index` stands by a garrison of its side's: in the capital (the
    /// player's), or a city its side holds.
    fn hold_of(&self, index: usize) -> Option<Hold> {
        let figure = self.figures.get(index)?;
        let side = side_of(figure)?;
        if figure.is_gone() {
            return None;
        }
        let tile = figure.tile();
        if side == PLAYER_SIDE
            && self
                .capital
                .as_ref()
                .is_some_and(|capital| capital.tile == tile)
        {
            return Some(Hold::Capital);
        }
        self.cities
            .iter()
            .position(|city| city.tile == tile && city.holder == Some(side))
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
                    affordable: price.is_some_and(|price| self.treasuries[self.seat].gold >= price),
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
        if city.grow(&mut self.treasuries[self.seat]) {
            tracing::info!(
                tile = ?city.tile,
                level = city.level(),
                gold = self.treasuries[self.seat].gold,
                "city upgraded"
            );
        }
    }

    /// Once the player's figure ordered to the capital, a city, a merchant, a wizard's
    /// tower, a mercenary camp, a training camp or a market has arrived (and the map is
    /// free of other windows), its screen opens: the place's garrison beside the squad if
    /// the place is the player's, the merchant's stall, the tower's spells, the camp's
    /// mercenaries, the lessons for the hero's squad, or the market's deals.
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
        } else if let Some(merchant) = self.merchant_of(hero) {
            self.selected = Some(hero);
            self.open_trade(merchant, hero);
        } else if let Some(tower) = self.tower_of(hero) {
            self.selected = Some(hero);
            self.open_tower(tower);
        } else if let Some(camp) = self.camp_of(hero) {
            self.selected = Some(hero);
            self.open_camp(camp, hero);
        } else if self.training_camp_of(hero).is_some() {
            self.selected = Some(hero);
            self.open_training(hero);
        } else if let Some(market) = self.market_of(hero) {
            self.selected = Some(hero);
            self.open_market(market);
        }
    }

    /// The mercenary camp on whose tile figure `index` stands, if it is the side's at the
    /// computer.
    fn camp_of(&self, index: usize) -> Option<usize> {
        let figure = self.figures.get(index)?;
        if !self.is_mine(figure) || figure.is_gone() {
            return None;
        }
        let tile = figure.tile();
        self.camps.iter().position(|camp| camp.tile == tile)
    }

    /// The camp's mercenaries over the map, for `hero` to hire into its squad.
    fn open_camp(&mut self, camp: usize, hero: usize) {
        tracing::info!(tile = ?self.camps[camp].tile, "the hero visits a mercenary camp");
        self.hiring_at = Some((camp, hero));
        self.camp_view.open();
        self.refresh_camp();
        self.router.reset();
        self.refresh_hover();
    }

    /// "Back" or Esc: the map again.
    fn close_camp(&mut self) {
        self.hiring_at = None;
        self.camp_view.close();
        self.router.reset();
        self.refresh_hover();
    }

    /// The camp window as things stand: its mercenaries for the hero's squad, the gold,
    /// and the day new ones come.
    fn refresh_camp(&mut self) {
        let Some((camp, hero)) = self.hiring_at else {
            return;
        };
        let squad = &self.figures[hero].squad;
        let gold = self.treasuries[self.seat].gold;
        let header = CampHeader {
            gold,
            used: squad.used(),
            leadership: squad.leadership(),
            next_week: camps::next_week(self.turns.day()),
        };
        let camp = &self.camps[camp];
        self.camp_view
            .refresh(camp, |index| camp.standing(index, squad, gold), header);
    }

    /// The hero at the camp hires mercenary `index` into its squad for gold; the camp
    /// says so.
    fn hire_mercenary(&mut self, index: usize) {
        let Some((camp, hero)) = self.hiring_at else {
            return;
        };
        let squad = &mut self.figures[hero].squad;
        match self.camps[camp].hire(index, squad, &mut self.treasuries[self.seat]) {
            Some(Ok(mercenary)) => {
                let price = mercenary.price();
                tracing::info!(
                    kind = mercenary.kind.name,
                    level = mercenary.level,
                    price,
                    gold = self.treasuries[self.seat].gold,
                    "mercenary hired"
                );
                let language = self.language;
                let text = language.hired_mercenary(
                    &language.mercenary(language.tr(mercenary.kind.name), mercenary.level),
                    &language.gold_amount(price),
                );
                self.camp_view.tell(text);
            }
            Some(Err(standing)) => {
                tracing::debug!(index, ?standing, "mercenary not hired");
            }
            None => {}
        }
        self.refresh_camp();
        self.refresh_hover();
    }

    /// The training camp on whose tile figure `index` stands, if it is the side's at the
    /// computer.
    fn training_camp_of(&self, index: usize) -> Option<usize> {
        let figure = self.figures.get(index)?;
        if !self.is_mine(figure) || figure.is_gone() {
            return None;
        }
        let tile = figure.tile();
        self.training_camps
            .iter()
            .position(|camp| camp.tile == tile)
    }

    /// The training camp's lessons over the map, for `hero` and the fighters it leads.
    fn open_training(&mut self, hero: usize) {
        tracing::info!(tile = ?self.figures[hero].tile(), "the hero visits a training camp");
        self.training = Some(hero);
        self.training_view.open();
        self.refresh_training();
        self.router.reset();
        self.refresh_hover();
    }

    /// "Back" or Esc: the map again (where a hero that gained levels chooses its skills).
    fn close_training(&mut self) {
        self.training = None;
        self.training_view.close();
        self.router.reset();
        self.refresh_hover();
    }

    /// The training window as things stand: the lessons of the hero and its fighters,
    /// and the gold.
    fn refresh_training(&mut self) {
        let Some(hero) = self.training else {
            return;
        };
        let figure = &self.figures[hero];
        let gold = self.treasuries[self.seat].gold;
        let pupils = training::pupils(
            figure.kind(),
            figure.rank,
            &figure.squad,
            Branches::of(self.capital.as_ref().map(|capital| &capital.buildings)),
            gold,
        );
        (self.training_view).refresh(figure.called(self.language), pupils, gold);
    }

    /// The hero at the training camp pays for `trainee`'s lesson: its bar fills and it
    /// grows as after a battle. The camp says so.
    fn train(&mut self, trainee: Trainee) {
        let Some(hero) = self.training else {
            return;
        };
        let branches = Branches::of(self.capital.as_ref().map(|capital| &capital.buildings));
        let figure = &mut self.figures[hero];
        let (kind, rank, branches) = match trainee {
            Trainee::Hero => (figure.kind(), figure.rank, Branches::Hero),
            Trainee::Unit(index) => match figure.squad.units().get(index) {
                Some(unit) => (unit.kind, unit.rank, branches),
                None => return,
            },
        };
        let lesson = Lesson::of(kind, rank, branches);
        let standing = lesson.standing(kind, self.treasuries[self.seat].gold);
        if standing != training::Standing::Ready {
            tracing::debug!(?trainee, ?standing, "no lesson");
            return;
        }
        self.treasuries[self.seat].gold -= lesson.price;
        let growth = match trainee {
            Trainee::Hero => figure.gain_experience(lesson.points),
            Trainee::Unit(index) => figure
                .squad
                .gain(index, lesson.points, branches)
                .unwrap_or(Growth::Same),
        };
        tracing::info!(
            kind = kind.name,
            points = lesson.points,
            price = lesson.price,
            into = %grows_into(growth, Language::English),
            gold = self.treasuries[self.seat].gold,
            "a fighter trained"
        );
        let language = self.language;
        let text = language.trained(
            language.tr(kind.name),
            &grows_into(growth, language),
            &language.gold_amount(lesson.price),
        );
        self.training_view.tell(text);
        self.refresh_training();
        self.refresh_hover();
    }

    /// The resource market on whose tile figure `index` stands, if it is the side's at the
    /// computer.
    fn market_of(&self, index: usize) -> Option<usize> {
        let figure = self.figures.get(index)?;
        if !self.is_mine(figure) || figure.is_gone() {
            return None;
        }
        let tile = figure.tile();
        self.markets.iter().position(|market| market.tile == tile)
    }

    /// The market's deals over the map.
    fn open_market(&mut self, market: usize) {
        tracing::info!(tile = ?self.markets[market].tile, "the hero visits a market");
        self.market_at = Some(market);
        self.market_view.open();
        self.refresh_market();
        self.router.reset();
        self.refresh_hover();
    }

    /// "Back" or Esc: the map again.
    fn close_market(&mut self) {
        self.market_at = None;
        self.market_view.close();
        self.router.reset();
        self.refresh_hover();
    }

    /// The market window as things stand: its deals for the treasury, and the day its
    /// new stock comes.
    fn refresh_market(&mut self) {
        let Some(market) = self.market_at else {
            return;
        };
        let offers = self.markets[market].offers(&self.treasuries[self.seat]);
        let next_week = camps::next_week(self.turns.day());
        self.market_view
            .refresh(offers, self.treasuries[self.seat], next_week);
    }

    /// The player makes `deal` at the market: mana for gold or gold for mana. The market
    /// says what it did.
    fn trade_mana(&mut self, deal: Deal) {
        let Some(market) = self.market_at else {
            return;
        };
        match self.markets[market].trade(deal, &mut self.treasuries[self.seat]) {
            Some(Ok(offer)) => {
                tracing::info!(
                    ?deal,
                    amount = offer.amount,
                    price = offer.gold,
                    gold = self.treasuries[self.seat].gold,
                    mana = self.treasuries[self.seat].mana(deal.kind()),
                    "mana traded"
                );
                let language = self.language;
                let text = language.deal(
                    matches!(deal, Deal::Buy(_)),
                    &language.mana_amount(deal.kind(), offer.amount),
                    &language.gold_amount(offer.gold),
                );
                self.market_view.tell(text);
            }
            refused => tracing::debug!(?deal, ?refused, "no deal"),
        }
        self.refresh_market();
        self.refresh_hover();
    }

    /// The wizard's tower on whose tile figure `index` stands, if it is the side's at the
    /// computer. The Ash Forge has no spell book yet: its heroes find nothing to buy
    /// there.
    fn tower_of(&self, index: usize) -> Option<usize> {
        let figure = self.figures.get(index)?;
        if !self.is_mine(figure) || figure.is_gone() || self.seat != PLAYER_SIDE {
            return None;
        }
        let tile = figure.tile();
        self.towers.iter().position(|tower| tower.tile == tile)
    }

    /// The wizard's tower's spells over the map, to buy.
    fn open_tower(&mut self, tower: usize) {
        tracing::info!(tile = ?self.towers[tower].tile, "the hero visits a wizard's tower");
        self.visiting = Some(tower);
        self.tower_view.open();
        self.tower_view.refresh(
            &self.towers[tower],
            &self.spellbook,
            self.treasuries[self.seat].gold,
        );
        self.router.reset();
        self.refresh_hover();
    }

    /// "Back" or Esc: the map again.
    fn close_tower(&mut self) {
        self.visiting = None;
        self.tower_view.close();
        self.router.reset();
        self.refresh_hover();
    }

    /// The faction buys `spell` at the tower visited, for gold; the tower says so.
    fn buy_spell(&mut self, spell: &'static Spell) {
        let Some(tower) = self.visiting else {
            return;
        };
        match self.spellbook.buy(spell, &mut self.treasuries[self.seat]) {
            Ok(()) => {
                tracing::info!(
                    spell = spell.key,
                    price = spell.price,
                    gold = self.treasuries[self.seat].gold,
                    "spell bought"
                );
                let language = self.language;
                let price = language.gold_amount(spell.price);
                self.tower_view
                    .tell(language.bought_spell(language.tr(spell.name), &price));
            }
            Err(offer) => tracing::debug!(spell = spell.key, ?offer, "spell not bought"),
        }
        self.tower_view.refresh(
            &self.towers[tower],
            &self.spellbook,
            self.treasuries[self.seat].gold,
        );
        self.refresh_hover();
    }

    /// The merchant on whose tile figure `index` stands, if it is the side's at the
    /// computer.
    fn merchant_of(&self, index: usize) -> Option<usize> {
        let figure = self.figures.get(index)?;
        if !self.is_mine(figure) || figure.is_gone() {
            return None;
        }
        let tile = figure.tile();
        self.merchants
            .iter()
            .position(|merchant| merchant.tile == tile)
    }

    /// The merchant's stall over the map, for `hero` to trade there.
    fn open_trade(&mut self, merchant: usize, hero: usize) {
        tracing::info!(tile = ?self.merchants[merchant].tile, "the hero visits a merchant");
        self.trading = Some((merchant, hero));
        self.merchant_view.open();
        self.merchant_view.refresh(
            &self.merchants[merchant],
            &self.figures[hero],
            self.treasuries[self.seat].gold,
        );
        self.router.reset();
        self.refresh_hover();
    }

    /// "Back" or Esc: the map again.
    fn close_trade(&mut self) {
        self.trading = None;
        self.merchant_view.close();
        self.router.reset();
        self.refresh_hover();
    }

    /// The hero trading buys the stall's ware at `index` (`buy`) or sells the item at
    /// `index` of its bag; the stall says what came of it.
    fn trade(&mut self, buy: bool, index: usize) {
        let Some((merchant, hero)) = self.trading else {
            return;
        };
        let stall = &mut self.merchants[merchant];
        let gear = &mut self.figures[hero].gear;
        let language = self.language;
        let deal = if buy {
            stall
                .buy(index, &mut self.treasuries[self.seat], gear)
                .map(|bought| bought.map(|item| (item, item.price)))
        } else {
            stall
                .sell(index, &mut self.treasuries[self.seat], gear)
                .map(Ok)
        };
        match deal {
            Some(Ok((item, price))) => {
                tracing::info!(
                    item = item.key,
                    price,
                    buy,
                    gold = self.treasuries[self.seat].gold,
                    "deal"
                );
                let text = language.deal(buy, language.tr(item.name), &language.gold_amount(price));
                self.merchant_view.tell(text, false);
            }
            Some(Err(reason)) => self
                .merchant_view
                .tell(language.tr(reason).to_owned(), true),
            None => {}
        }
        self.merchant_view.refresh(
            &self.merchants[merchant],
            &self.figures[hero],
            self.treasuries[self.seat].gold,
        );
        self.refresh_hover();
    }

    /// Heroes that gained levels choose their skills once the map is free of other
    /// windows: one nobody plays (a neutral, the computer's) at once, one of the side at
    /// the computer in the skill window (one hero and one level at a time). A hero of
    /// the other person's (two players at one computer) chooses in its own turn.
    fn offer_skills(&mut self) {
        if !self.on_map() {
            return;
        }
        let turns = &self.turns;
        let played = |figure: &Figure| {
            side_of(figure).is_some_and(|side| turns.controller_of(side) == Controller::Human)
        };
        for figure in self.figures.iter_mut().filter(|figure| !played(figure)) {
            while figure.skill_picks > 0 {
                let offered = skills::offer(&figure.skills, clock_seed());
                let Some(skill) = skills::ai_pick(&offered) else {
                    figure.skill_picks = 0;
                    break;
                };
                figure.learn(skill);
                tracing::info!(
                    skill = skill.key,
                    kind = figure.kind().name,
                    "an enemy hero learned a skill"
                );
            }
        }
        let Some(index) = self
            .figures
            .iter()
            .position(|figure| self.is_mine(figure) && figure.skill_picks > 0)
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
    fn learn_skill(&mut self, skill: &'static Skill) {
        let Some(index) = self.skill_view.figure() else {
            return;
        };
        self.skill_view.close();
        if let Some(figure) = self.figures.get_mut(index) {
            figure.learn(skill);
            tracing::info!(
                skill = skill.key,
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
            if figure.is_gone() {
                continue;
            }
            let kind = figure.kind().key;
            if self.selected == Some(index) {
                selected = Some(figures.len());
            }
            let (x, y) = figure.tile();
            let units = saved_units(figure.squad.units());
            figures.push(SavedFigure {
                kind: kind.to_owned(),
                name: figure.own_name().map(str::to_owned),
                tile: [x, y],
                player: figure.player,
                neutral: figure.neutral,
                facing: figure.facing(),
                health: figure.health,
                level: figure.rank.level,
                experience: figure.rank.experience,
                moves: figure.moves,
                leader_cell: Some(figure.squad.leader_cell().name()),
                skills: figure
                    .skills
                    .iter()
                    .map(|skill| skill.key.to_owned())
                    .collect(),
                skill_picks: figure.skill_picks,
                ward: figure.ward,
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
            gold: self.treasuries[PLAYER_SIDE].gold,
            camera: self.camera.center().to_array(),
            camera_yaw: self.yaw_target,
            selected,
            seen: self.fogs[PLAYER_SIDE].to_rows(),
            figures,
            mana: self.treasuries[PLAYER_SIDE].saved_mana(),
            rival_gold: self.treasuries[RIVAL_SIDE].gold,
            rival_mana: self.treasuries[RIVAL_SIDE].saved_mana(),
            hotseat: self.hotseat,
            side: if self.hotseat {
                self.turns.current()
            } else {
                PLAYER_SIDE
            },
            rival_seen: if self.hotseat {
                self.fogs[RIVAL_SIDE].to_rows()
            } else {
                Vec::new()
            },
            diplomacy: saved_diplomacy(&self.diplomacy),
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
            spells_cast: self.spellbook.cast_keys(),
            merchants: self
                .merchants
                .iter()
                .map(|merchant| SavedMerchant {
                    tile: [merchant.tile.0, merchant.tile.1],
                    wares: merchant.keys(),
                })
                .collect(),
            camps: self
                .camps
                .iter()
                .map(|camp| SavedCamp {
                    tile: [camp.tile.0, camp.tile.1],
                    mercenaries: camp
                        .left()
                        .iter()
                        .map(|mercenary| SavedMercenary {
                            kind: mercenary.kind.key.to_owned(),
                            level: mercenary.level,
                        })
                        .collect(),
                })
                .collect(),
            markets: self
                .markets
                .iter()
                .map(|market| SavedMarket {
                    tile: [market.tile.0, market.tile.1],
                    mana: market
                        .left()
                        .map(|(kind, left)| (kind.key().to_owned(), left))
                        .collect(),
                })
                .collect(),
            ruins: self
                .ruins
                .iter()
                .map(|ruin| SavedRuin {
                    tile: [ruin.tile.0, ruin.tile.1],
                    looted: ruin.looted,
                    guard: saved_units(ruin.guard.units()),
                })
                .collect(),
        }
    }

    /// After a figure of `fell` falls: once that side has none left, the dialog says how the
    /// game ended (once; the player may stay on the map after it).
    fn check_outcome(&mut self, fell: Option<Owner>) {
        if self.ended.is_some() {
            return;
        }
        let owners = self.figures.iter().map(Figure::owner);
        let (capital, lost) = (self.capital.is_some(), self.capital_lost);
        let Some(outcome) = turns::outcome(owners, fell, capital, lost) else {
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

    /// The camera as it will rest once a zoom or a turn under way is done.
    fn heading(&self) -> Option<IsoCamera> {
        let moving = (self.camera.zoom() - self.zoom_target).abs() > 1e-3
            || (self.camera.yaw() - self.yaw_target).abs() > 1e-4
            || (self.camera.pitch() - self.pitch_target).abs() > 1e-4;
        (moving && self.mode == Mode::Map).then(|| {
            let mut camera = self.camera;
            camera.zoom_at(self.zoom_anchor, self.zoom_target);
            camera.set_yaw(self.yaw_target);
            camera.set_pitch(self.pitch_target);
            camera
        })
    }

    /// Smooth turn: the camera's yaw and pitch approach their targets, the closer the
    /// slower (the same `dt` makes the same progress at any frame rate).
    fn turn_towards_target(&mut self, dt: f32) {
        // Both are kept within a few turns of zero, so many turns lose no precision.
        let whole = (self.yaw_target / TAU).trunc() * TAU;
        if whole != 0.0 {
            self.yaw_target -= whole;
            self.camera.set_yaw(self.camera.yaw() - whole);
        }
        let t = 1.0 - (-TURN_SHARPNESS * dt.max(0.0)).exp();
        let towards = |from: f32, target: f32| {
            let next = from + (target - from) * t;
            if (next - target).abs() <= 1e-4 {
                target
            } else {
                next
            }
        };
        let (yaw, pitch) = (self.camera.yaw(), self.camera.pitch());
        self.camera.set_yaw(towards(yaw, self.yaw_target));
        self.camera.set_pitch(towards(pitch, self.pitch_target));
    }

    /// The circle on what the pointer is over, as Gallean's: with a spell aimed, on its
    /// tile; else on a figure's or a place's, and with a hero to send on any the player has
    /// seen, unless no way leads there. Not under the selected figure, which has its own.
    fn pointed_circle(&self) -> Option<((usize, usize), Tells)> {
        if let Some(spell) = self.casting {
            return self.aimed(spell).map(|(tile, ..)| (tile, Tells::Aimed));
        }
        if matches!(self.act, Act::Drag | Act::Wait) {
            return None;
        }
        let hovered = self.hovered_tile()?;
        let clicked = self.clicked_figure();
        if clicked.is_some() && clicked == self.selected {
            return None;
        }
        let tile = clicked.map_or(hovered, |index| self.figures[index].tile());
        let object = clicked.is_some() || self.is_place(tile);
        let led = self.commander().is_some() && self.act != Act::Barred;
        let attacked = self.act == Act::Attack;
        let tells = if attacked {
            Tells::Attack
        } else {
            Tells::Pointed
        };
        ((object || led) && self.fogs[self.seat].is_seen(tile)).then_some((tile, tells))
    }

    /// The movement points each step of the way `tiles` takes figure `hero`; the last one's
    /// are the attack's if there is something to attack, or a spy's deed's.
    fn way_costs(&self, hero: usize, tiles: &[(usize, usize)]) -> Vec<u32> {
        let costs = path::step_costs(&self.map, tiles);
        let figure = &self.figures[hero];
        let (left, per_turn) = (figure.moves, figure.move_points());
        if (tiles.last()).is_none_or(|&end| self.target_at(hero, end).is_none()) {
            costs
        } else if figure::is_spy(figure.kind()) {
            turns::with_deed(costs, left, per_turn)
        } else {
            turns::with_attack(costs, left, per_turn)
        }
    }

    /// Whether the hero's planned way ends in an attack.
    fn plan_attacks(&self, plan: &Plan) -> bool {
        self.target_at(plan.hero, plan.goal).is_some()
    }

    /// The way planned for the selected hero, if there is one, and its steps.
    fn shown_plan(&self) -> Option<(&Plan, Vec<Step>)> {
        let plan = (self.plan.as_ref()).filter(|plan| Some(plan.hero) == self.selected)?;
        let hero = self.figures.get(plan.hero)?;
        let costs = self.way_costs(plan.hero, &plan.tiles);
        let turns = turns::turns_of_steps(&costs, hero.moves, hero.move_points());
        let steps = trail::steps(&plan.tiles, &costs, &turns, self.plan_attacks(plan));
        Some((plan, steps))
    }

    /// The circle where the planned way ends.
    fn goal_circle(&self) -> Option<((usize, usize), Tells)> {
        let (plan, steps) = self.shown_plan()?;
        Some((plan.goal, steps.last()?.tells))
    }

    /// What the circle under the selected figure and the light about it tell.
    fn selected_tells(&self) -> Option<(usize, Tells)> {
        let index = self.selected?;
        let figure = self.figures.get(index)?;
        let tells = if self.is_mine(figure) {
            if figure.moves > 0 {
                Tells::Selected
            } else {
                Tells::Spent
            }
        } else if self.diplomacy.hostile(Some(self.seat), side_of(figure)) {
            Tells::Foe
        } else {
            Tells::Pointed
        };
        Some((index, tells))
    }

    /// The figure the player is about to attack: the one under the pointer, or the one the
    /// planned way ends at.
    fn attacked_figure(&self) -> Option<usize> {
        let at = |hero: usize, tile| match self.target_at(hero, tile) {
            Some(Target::Figure(enemy)) => Some(enemy),
            _ => None,
        };
        let pointed = (self.act == Act::Attack)
            .then(|| self.clicked_figure())
            .flatten();
        pointed.or_else(|| {
            let (plan, _) = self.shown_plan()?;
            at(plan.hero, plan.goal)
        })
    }

    /// The whole map, drawn into `scene`, as the background.
    fn draw_map(&mut self, frame: &mut UiFrame, scene: &mut SceneFrame, material: SpriteMaterial) {
        let selected = self.selected_tells();
        let attacked = self.attacked_figure();
        let goal = self.goal_circle();
        // On the goal its own circle says enough.
        let pointed = (self.pointed_circle())
            .filter(|(tile, _)| self.casting.is_some() || goal.is_none_or(|(at, _)| at != *tile));
        let on_tile = |(tile, tells)| (figure::tile_center(tile), tells);
        let under = selected.map(|(index, tells)| (self.figures[index].position(), tells));
        let circles = [under, goal.map(on_tile), pointed.map(on_tile)];
        self.scenery.draw(&self.camera, scene);
        scene.view.ground_marks = circles.map(|circle| {
            circle.map(|(at, tells)| rune_circle::mark(at, tells, self.circle_angle))
        });
        scene.heading = (self.heading().as_ref()).map(super::scenery::Scenery::seen_by);
        let before = self.drawn_by.replace(self.camera);
        scene.view.ground_since = before.and_then(|before| self.camera.ground_since(&before));
        scene.view.fog = true;
        scene.view.reach = self.ways.is_some() && self.casting.is_none();
        for (index, figure) in self.figures.iter_mut().enumerate() {
            if side_of(figure) != Some(self.seat) && !self.fogs[self.seat].is_seen(figure.tile()) {
                continue;
            }
            let singled = selected
                .filter(|(one, _)| *one == index)
                .map(|(_, tells)| tells);
            let light = if attacked == Some(index) {
                Tells::Attack.light()
            } else {
                singled.and_then(Tells::light)
            };
            figure.draw(&self.camera, self.scenery.relief(), light, scene);
        }
        let [w, h] = self.viewport;
        widgets::push_image(
            &mut frame.background,
            self.scene_textures[0],
            Rect::new(0.0, 0.0, w, h),
            FULL_UV,
            material,
        );
    }

    /// The UI frame, and the 3D layer's models in `scene`.
    pub fn build_frame(
        &mut self,
        renderer: &mut UiRenderer,
        frame: &mut UiFrame,
        scene: &mut SceneFrame,
    ) {
        let kit = Rc::clone(&self.kit);
        frame.group_opacity = if self.battle.is_fighting() {
            1.0
        } else {
            self.opening.value()
        };
        frame.group_replaced = std::mem::take(&mut self.replaced);
        let hovered_tile = self.hovered_tile();
        let material = game_image_material(&self.display);
        if self.battle.is_fighting() {
            self.battle.draw_field(
                frame,
                scene,
                &kit,
                &mut self.figures,
                self.scene_textures[0],
                material,
            );
        } else {
            self.draw_map(frame, scene, material);
            let dark = (self.backdrop.value() * 255.0).round() as u8;
            if dark > 0 {
                let [width, height] = self.viewport;
                let all = Rect::new(0.0, 0.0, width, height);
                let black = [0, 0, 0, dark];
                widgets::push_flat(&mut frame.background, &kit, all, black);
            }
        }
        if hovered_tile != self.shown_tile {
            self.shown_tile = hovered_tile;
            // The terrain, the land (on maps with more than one) and the tile.
            let lands = self.scenery.lands().filter(|lands| lands.count() > 1);
            // What lies under the fog of war is not told.
            let text = hovered_tile
                .filter(|&tile| self.fogs[self.seat].is_seen(tile))
                .and_then(|(x, y)| self.map.get(x, y).map(|terrain| (x, y, terrain)))
                .map(|(x, y, terrain)| {
                    let land = lands
                        .and_then(|lands| lands.get(x, y))
                        .and_then(|land| data::get().landscape.lands.get(land))
                        .map(|land| format!(" · {}", self.language.tr(land.name)))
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
                        .or_else(|| {
                            self.merchants
                                .iter()
                                .any(|merchant| merchant.tile == (x, y))
                                .then(|| self.language.tr(Merchant::NAME).to_owned())
                        })
                        .or_else(|| {
                            self.towers
                                .iter()
                                .any(|tower| tower.tile == (x, y))
                                .then(|| self.language.tr(Tower::NAME).to_owned())
                        })
                        .or_else(|| {
                            self.camps
                                .iter()
                                .any(|camp| camp.tile == (x, y))
                                .then(|| self.language.tr(Camp::NAME).to_owned())
                        })
                        .or_else(|| {
                            self.training_camps
                                .iter()
                                .any(|camp| camp.tile == (x, y))
                                .then(|| self.language.tr(TrainingCamp::NAME).to_owned())
                        })
                        .or_else(|| {
                            self.markets
                                .iter()
                                .any(|market| market.tile == (x, y))
                                .then(|| self.language.tr(Market::NAME).to_owned())
                        })
                        .or_else(|| {
                            self.ruins
                                .iter()
                                .find(|ruin| ruin.tile == (x, y))
                                .map(|ruin| self.language.tr(ruin.name()).to_owned())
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
            let pointer = self.pointer.last();
            (self.battle).draw(renderer, frame, &kit, &self.figures, pointer);
        } else if let Some(over) = self.over_map() {
            self.draw_over_map(renderer, frame, scene, &kit, over, material);
        } else {
            self.draw_signs(renderer, frame, &kit);
            self.draw_plan(renderer, frame);
            self.draw_hud(renderer, frame, &kit);
        }
        if self.speed_note_left > 0.0 {
            renderer.set_label_text(self.speed_label, &self.speed_note);
            let letters = self.speed_note.chars().count();
            let [top, ..] = FIND_NOTE;
            self.draw_note_plate(frame, &kit, self.speed_label, letters, top);
        }

        if self.end_dialog_open {
            // A defeat says why: the capital taken, or the last figure fallen (the text
            // is set once; `set_message` skips the same text).
            if self.ended == Some(Outcome::Defeat) {
                let message = match (self.hotseat, self.capital_lost) {
                    (false, true) => CAPITAL_LOST_MESSAGE,
                    (false, false) => DEFEAT_MESSAGE,
                    (true, true) => DAWN_CAPITAL_LOST_MESSAGE,
                    (true, false) => DAWN_BEATEN_MESSAGE,
                };
                self.defeat_dialog
                    .set_message(renderer, self.language.tr(message));
            }
            self.end_dialog().draw(frame, &kit);
        }
        // Two players: nothing of the map shows between their turns; "Return to the main
        // menu?" stands alone over the curtain.
        if let Some(side) = self.curtain {
            widgets::push_flat(
                &mut frame.popup_under,
                &kit,
                Rect::new(0.0, 0.0, self.viewport[0], self.viewport[1]),
                CURTAIN_COLOR,
            );
            if !self.exit_dialog_open {
                self.curtain_dialogs[side].draw(frame, &kit);
            }
        }
        if let Some(talk) = self.talk
            && !self.exit_dialog_open
        {
            let message = self.talk_message(talk);
            let dialog = &mut self.talk_dialogs[talk.index()];
            dialog.set_message(renderer, &message);
            dialog.draw(frame, &kit);
        }
        if let Some((_, target)) = self.spy_at
            && !self.exit_dialog_open
        {
            let message = self
                .language
                .spy_mark(&self.mark_name(target), spy::SUCCESS_IN_TEN);
            self.spy_dialog.set_message(renderer, &message);
            self.spy_dialog.draw(frame, &kit);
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

    /// The window `over` the map; the hero in its own one is drawn into `scene`, which
    /// shows through `material`.
    fn draw_over_map(
        &mut self,
        renderer: &mut UiRenderer,
        frame: &mut UiFrame,
        scene: &mut SceneFrame,
        kit: &UiKit,
        over: Over,
        material: SpriteMaterial,
    ) {
        let hovered = self.router.hovered();
        let gold = self.treasuries[self.seat].gold;
        match over {
            Over::Skills => {
                let figure = self.skill_view.figure();
                if let Some(figure) = figure.and_then(|index| self.figures.get(index)) {
                    self.skill_view.draw(renderer, frame, kit, figure, hovered);
                }
            }
            Over::Hire => (self.hire_view).draw(renderer, frame, kit, gold, &self.portraits),
            Over::Spells => {
                (self.spells_view).draw(renderer, frame, kit, &self.treasuries[self.seat]);
            }
            Over::Merchant => self.merchant_view.draw(renderer, frame, kit, hovered),
            Over::Tower => self.tower_view.draw(renderer, frame, kit, hovered),
            Over::Camp => (self.camp_view).draw(renderer, frame, kit, hovered, &self.portraits),
            Over::Training => {
                (self.training_view).draw(renderer, frame, kit, hovered, &self.portraits);
            }
            Over::Market => self.market_view.draw(renderer, frame, kit, hovered),
            Over::Buildings => self.buildings_view.draw(renderer, frame, kit, gold),
            Over::Squad | Over::Hero => {
                let hold = self.squad_view_hold();
                let index = self.squad_view.figure();
                if over == Over::Hero
                    && let Some(figure) = index.and_then(|index| self.figures.get_mut(index))
                {
                    let front = self.scene_textures[1];
                    (self.squad_view).draw_chamber(frame, scene, kit, figure, front, material);
                }
                self.squad_view.draw(
                    renderer,
                    frame,
                    kit,
                    index.and_then(|index| self.figures.get(index)),
                    garrison_of(hold, &self.capital, &self.cities),
                    &self.portraits,
                    hovered,
                    self.pointer.last(),
                );
            }
        }
    }

    /// The signs of the capital, of the gold mines and mana sources, of the cities, of the
    /// treasures and bags of goods still lying, of the merchants, of the wizard's towers,
    /// of the mercenary camps, of the training camps, of the markets and of the ruins
    /// (looted or not) that the player has seen (until they have looks of their own):
    /// each name on a plate hung under its tile's middle, edged in gold when the player
    /// holds it.
    fn draw_signs(&mut self, renderer: &mut UiRenderer, frame: &mut UiFrame, kit: &UiKit) {
        // A city that grew says so.
        for (city, sign) in self.cities.iter().zip(&mut self.city_signs) {
            if sign.1 != city.level() {
                let text = self.language.city(city.level());
                renderer.set_label_text(sign.0, &text);
                *sign = (sign.0, city.level(), text.chars().count());
            }
        }
        // Looted ruins say so.
        for (ruin, sign) in self.ruins.iter().zip(&mut self.ruin_signs) {
            if sign.1 != ruin.looted {
                renderer.set_label_text(sign.0, self.language.tr(ruin.name()));
                sign.1 = ruin.looted;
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
        let merchant_letters = letters_of(Merchant::NAME);
        let merchants = self
            .merchants
            .iter()
            .zip(&self.merchant_labels)
            .map(|(merchant, &label)| (merchant.tile, label, merchant_letters, None));
        let tower_letters = letters_of(Tower::NAME);
        let towers = self
            .towers
            .iter()
            .zip(&self.tower_labels)
            .map(|(tower, &label)| (tower.tile, label, tower_letters, None));
        let camp_letters = letters_of(Camp::NAME);
        let camps = self
            .camps
            .iter()
            .zip(&self.camp_labels)
            .map(|(camp, &label)| (camp.tile, label, camp_letters, None));
        let training_letters = letters_of(TrainingCamp::NAME);
        let training_camps = self
            .training_camps
            .iter()
            .zip(&self.training_labels)
            .map(|(camp, &label)| (camp.tile, label, training_letters, None));
        let market_letters = letters_of(Market::NAME);
        let markets = self
            .markets
            .iter()
            .zip(&self.market_labels)
            .map(|(market, &label)| (market.tile, label, market_letters, None));
        let ruins = self
            .ruins
            .iter()
            .zip(&self.ruin_signs)
            .map(|(ruin, &(label, _))| (ruin.tile, label, letters_of(ruin.name()), None));
        for (tile, label, letters, holder) in capital
            .into_iter()
            .chain(sites)
            .chain(cities)
            .chain(treasures)
            .chain(merchants)
            .chain(towers)
            .chain(camps)
            .chain(training_camps)
            .chain(markets)
            .chain(ruins)
        {
            if !self.fogs[self.seat].is_seen(tile) {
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

    /// The selected figure's planned way (see [`super::trail`]).
    fn draw_plan(&mut self, renderer: &mut UiRenderer, frame: &mut UiFrame) {
        let Some((plan, steps)) = self.shown_plan() else {
            return;
        };
        let Some(&from) = plan.tiles.first() else {
            return;
        };
        self.trail.draw(
            renderer,
            frame,
            &self.marks,
            (&self.camera, self.scenery.relief()),
            self.scale,
            (from, &steps),
        );
    }

    /// The minimap's marks: every place and figure the side at the computer knows of,
    /// the more important ones later (they lie over the others).
    fn minimap_marks(&self) -> Vec<minimap::Mark> {
        let fog = &self.fogs[self.seat];
        let color_of = |side: Option<usize>| side.map_or(MARK_NOBODY, |side| MARK_SIDES[side]);
        let mut found = Vec::new();
        let mut add = |tile: (usize, usize), kind: MarkKind, color: [u8; 4]| {
            if fog.is_seen(tile) {
                found.push(minimap::Mark {
                    at: figure::tile_center(tile),
                    kind,
                    color,
                    selected: false,
                });
            }
        };
        let places = self.merchants.iter().map(|merchant| merchant.tile);
        let places = places
            .chain(self.towers.iter().map(|tower| tower.tile))
            .chain(self.camps.iter().map(|camp| camp.tile))
            .chain(self.training_camps.iter().map(|camp| camp.tile))
            .chain(self.markets.iter().map(|market| market.tile));
        for tile in places {
            add(tile, MarkKind::Place, MARK_PLACE);
        }
        for treasure in self.treasures.iter().filter(|treasure| !treasure.taken) {
            add(treasure.tile, MarkKind::Find, MARK_FIND);
        }
        for ruin in &self.ruins {
            add(ruin.tile, MarkKind::Ruin, MARK_NOBODY);
        }
        for site in &self.sites {
            add(site.tile, MarkKind::Site, color_of(site.holder));
        }
        for city in &self.cities {
            add(city.tile, MarkKind::City, color_of(city.holder));
        }
        if let Some(capital) = &self.capital {
            add(capital.tile, MarkKind::Capital, MARK_SIDES[PLAYER_SIDE]);
        }
        for (index, figure) in self.figures.iter().enumerate() {
            if !figure.is_gone() && !self.unseen(index) {
                found.push(minimap::Mark {
                    at: figure.position(),
                    kind: MarkKind::Figure,
                    color: color_of(side_of(figure)),
                    selected: self.selected == Some(index),
                });
            }
        }
        // The selected one on top.
        found.sort_by_key(|mark| mark.selected);
        found
    }

    /// The day (top right; with two players, whose turn it is too), the selected
    /// figure's movement points (bottom left, above the tile's name) and "End turn"
    /// (bottom right).
    fn draw_hud(&mut self, renderer: &mut UiRenderer, frame: &mut UiFrame, kit: &UiKit) {
        let found = self.minimap_marks();
        self.minimap
            .draw(frame, kit, &self.marks, &self.camera, &found);
        let day = self.turns.day();
        if self.shown_day != Some((day, self.seat)) {
            self.shown_day = Some((day, self.seat));
            let language = self.language;
            let text = if self.hotseat {
                language.day_of(day, language.tr(FACTIONS[self.seat]))
            } else {
                language.day(day)
            };
            renderer.set_label_text(self.day_label, &text);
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
        let income = self.income_of(self.seat);
        if self.shown_treasury != Some((self.treasuries[self.seat], income)) {
            self.shown_treasury = Some((self.treasuries[self.seat], income));
            let language = self.language;
            renderer.set_label_text(
                self.gold_label,
                &language.gold(self.treasuries[self.seat].gold, income.gold),
            );
            for (kind, label) in Mana::ALL.into_iter().zip(self.mana_labels) {
                let text = language.resource(
                    language.tr(kind.name()),
                    self.treasuries[self.seat].mana(kind),
                    income.mana(kind),
                );
                renderer.set_label_text(label, &text);
            }
        }
        let shown_mana = Mana::ALL
            .into_iter()
            .zip(self.mana_labels)
            .filter(|&(kind, _)| self.treasuries[self.seat].mana(kind) > 0 || income.mana(kind) > 0)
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
            .filter(|figure| self.is_mine(figure))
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
        self.diplomacy_button.draw(frame, &kit.button, self.scale);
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
        self.draw_notes(renderer, frame, kit);
    }

    /// On plates at the top's middle, under that of the animations' speed: what to choose while a spell is aimed, and under
    /// it (or there alone) what the last treasure, bag of goods or cast gave.
    fn draw_notes(&mut self, renderer: &mut UiRenderer, frame: &mut UiFrame, kit: &UiKit) {
        let [mut top, h, _] = FIND_NOTE;
        if self.speed_note_left > 0.0 {
            top += h + NOTE_GAP;
        }
        if self.rival_turn.is_some() && self.mode == Mode::Map {
            let letters = self.language.tr("Rival's turn").chars().count();
            self.draw_note_plate(frame, kit, self.rival_label, letters, top);
            top += h + NOTE_GAP;
        }
        if self.casting.is_some() && self.on_map() {
            let (text, shown) = &mut self.cast_hint;
            if !*shown {
                *shown = true;
                renderer.set_label_text(self.cast_label, text);
            }
            let letters = text.chars().count();
            self.draw_note_plate(frame, kit, self.cast_label, letters, top);
            top += h + NOTE_GAP;
        }
        let Some((text, shown)) = self.find_note.as_mut() else {
            return;
        };
        if !*shown {
            *shown = true;
            renderer.set_label_text(self.find_note_label, text);
        }
        let letters = text.chars().count();
        self.draw_note_plate(frame, kit, self.find_note_label, letters, top);
    }

    /// A plate at the top's middle, `top` reference px down, sized for `letters`, with
    /// `label` on it.
    fn draw_note_plate(
        &self,
        frame: &mut UiFrame,
        kit: &UiKit,
        label: LabelId,
        letters: usize,
        top: f32,
    ) {
        let [_, h, size] = FIND_NOTE;
        // A letter takes about half the text size, with room at the sides (as a sign).
        let letters = letters as f32;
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
            label,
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
        if self.squad_view_in_front() {
            let figure = self.squad_view.figure();
            let figure = figure.and_then(|index| self.figures.get(index));
            self.squad_view.scroll(notches, figure);
            self.refresh_hover();
            return;
        }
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

    /// Pointer near a screen edge (only while the window has focus, nothing is dragged and
    /// the pointer has moved since it came): which way to pan. Over a button or the
    /// minimap, only at the very edge.
    fn edge_direction(&self) -> Vec2 {
        let dragging = self.drag.is_some() || self.turn_drag.is_some() || self.minimap_drag;
        if !self.focused || !self.edge_armed || dragging {
            return Vec2::ZERO;
        }
        self.edge_push()
    }

    /// Which way the edge under the pointer would pan, if it lies on one.
    fn edge_push(&self) -> Vec2 {
        let Some([x, y]) = self.pointer.get() else {
            return Vec2::ZERO;
        };
        let zone = if self.over_hud { EDGE_RIM } else { EDGE_ZONE };
        edge_pan(
            Vec2::new(x, y),
            Vec2::from(self.viewport),
            zone * self.scale,
        )
    }

    /// The tile under the pointer; none under a button or the minimap.
    fn hovered_tile(&self) -> Option<(usize, usize)> {
        if !self.on_map() || self.over_hud {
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
        self.minimap.layout(self.scale);
        self.exit_dialog.layout(self.scale, self.viewport, &kit);
        self.victory_dialog.layout(self.scale, self.viewport, &kit);
        self.defeat_dialog.layout(self.scale, self.viewport, &kit);
        for dialog in self
            .curtain_dialogs
            .iter_mut()
            .chain(self.talk_dialogs.iter_mut())
        {
            dialog.layout(self.scale, self.viewport, &kit);
        }
        self.spy_dialog.layout(self.scale, self.viewport, &kit);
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
        // "Diplomacy" over "Spells".
        let diplomacy_row = spells_row + 1.0;
        self.diplomacy_button.place(
            widgets::scaled(
                self.scale,
                width - END_TURN_MARGIN - w,
                height
                    - END_TURN_MARGIN
                    - diplomacy_row * h
                    - (diplomacy_row - 1.0) * STONE_BUTTON_GAP,
                w,
                h,
            ),
            &kit.button,
        );
        self.squad_view.layout(self.scale, self.viewport, &kit);
        self.buildings_view.layout(self.scale, self.viewport, &kit);
        self.spells_view.layout(self.scale, self.viewport, &kit);
        self.hire_view.layout(self.scale, self.viewport, &kit);
        self.merchant_view.layout(self.scale, self.viewport, &kit);
        self.tower_view.layout(self.scale, self.viewport, &kit);
        self.camp_view.layout(self.scale, self.viewport, &kit);
        self.training_view.layout(self.scale, self.viewport, &kit);
        self.market_view.layout(self.scale, self.viewport, &kit);
        self.skill_view.layout(self.scale, self.viewport);
    }

    fn refresh_hover(&mut self) {
        let mut over_hud = false;
        let mut over_minimap = false;
        let hovered = match self.pointer.get() {
            Some([x, y]) if self.exit_dialog_open && !self.leaving => self
                .exit_dialog
                .hit_test(x, y, &self.kit, EXIT_DIALOG_ID)
                .interactive(),
            Some([x, y]) if self.end_dialog_open && !self.leaving => self
                .end_dialog()
                .hit_test(x, y, &self.kit, END_DIALOG_ID)
                .interactive(),
            Some([x, y]) if self.curtain.is_some() && !self.leaving => {
                self.curtain.and_then(|side| {
                    self.curtain_dialogs[side]
                        .hit_test(x, y, &self.kit, CURTAIN_ID)
                        .interactive()
                })
            }
            Some([x, y]) if self.talk.is_some() && !self.leaving => self.talk.and_then(|talk| {
                self.talk_dialogs[talk.index()]
                    .hit_test(x, y, &self.kit, TALK_ID)
                    .interactive()
            }),
            Some([x, y]) if self.spy_at.is_some() && !self.leaving => self
                .spy_dialog
                .hit_test(x, y, &self.kit, SPY_ID)
                .interactive(),
            Some([x, y]) if self.mode == Mode::Battle && !self.leaving => {
                self.battle.hit_test(x, y, &self.kit).interactive()
            }
            Some([x, y]) if self.skill_view.figure().is_some() && !self.leaving => {
                self.skill_view.hit_test(x, y).interactive()
            }
            Some([x, y]) if self.spells_view.is_open() && !self.leaving => {
                self.spells_view.hit_test(x, y, &self.kit).interactive()
            }
            Some([x, y]) if self.merchant_view.is_open() && !self.leaving => {
                self.merchant_view.hit_test(x, y, &self.kit).interactive()
            }
            Some([x, y]) if self.tower_view.is_open() && !self.leaving => {
                self.tower_view.hit_test(x, y, &self.kit).interactive()
            }
            Some([x, y]) if self.camp_view.is_open() && !self.leaving => {
                self.camp_view.hit_test(x, y, &self.kit).interactive()
            }
            Some([x, y]) if self.training_view.is_open() && !self.leaving => {
                self.training_view.hit_test(x, y, &self.kit).interactive()
            }
            Some([x, y]) if self.market_view.is_open() && !self.leaving => {
                self.market_view.hit_test(x, y, &self.kit).interactive()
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
                        self.diplomacy_button
                            .hit_target(DIPLOMACY_ID, &self.kit.button),
                    ]
                    .into_iter()
                    .chain(capital),
                    x,
                    y,
                );
                over_minimap = hit == Hit::Nothing && self.minimap.contains(Vec2::new(x, y));
                over_hud = over_minimap || hit != Hit::Nothing;
                hit.interactive()
            }
            _ => None,
        };
        self.over_hud = over_hud;
        self.over_minimap = over_minimap;
        self.router.set_hovered(hovered);
    }
}

/// The garrison of `hold`.
fn garrison_of<'a>(
    hold: Option<Hold>,
    capital: &'a Option<Capital>,
    cities: &'a [City],
) -> Option<&'a Garrison> {
    match hold? {
        Hold::Capital => capital.as_ref().map(|capital| &capital.garrison),
        Hold::City(city) => cities.get(city).map(|city| &city.garrison),
    }
}

/// The skills a save names, each once; a name the game does not know is skipped.
fn saved_skills(keys: &[String]) -> Vec<&'static Skill> {
    let mut known = Vec::new();
    for key in keys {
        match skills::named(key) {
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

/// A camp's mercenary of the kind named `kind` (a map's or a save's) at `level`, if
/// the kind is known.
fn mercenary_of(kind: &str, level: u32) -> Option<Mercenary> {
    let Some(known) = figure::kind_named(kind) else {
        tracing::error!(%kind, "a camp hires out an unknown kind");
        return None;
    };
    Some(Mercenary::new(known, level))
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
/// The side `figure` plays on: the player's or the rival's; none for a neutral.
/// The row of [`STANCES_WITH`] for `stance`.
fn stance_row(stance: Stance) -> usize {
    match stance {
        Stance::War => 0,
        Stance::Peace => 1,
        Stance::Alliance => 2,
    }
}

/// The column of [`ANSWERS`] and [`OFFERS`] for an offered stance (peace 0, an
/// alliance 1).
fn offered_column(stance: Stance) -> usize {
    usize::from(stance == Stance::Alliance)
}

/// The diplomacy dialog open over the map (see docs/design.md "Diplomacy"), an index
/// into the screen's `talk_dialogs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Talk {
    /// At war: "Make peace", "Back".
    War,
    /// At peace: "Make an alliance", "Declare war".
    Peace,
    /// Allied: "Declare war", "Back".
    Alliance,
    /// "Declare war?": "Declare war", "Cancel".
    Declare,
    /// The other side's offer: "Accept", "Refuse".
    Offer,
}

impl Talk {
    /// Each dialog's title and buttons, in `talk_dialogs` order.
    const DIALOGS: [(&str, [&str; 2]); 5] = [
        ("Diplomacy", ["Make peace", "Back"]),
        ("Diplomacy", ["Make an alliance", "Declare war"]),
        ("Diplomacy", ["Declare war", "Back"]),
        ("Declare war?", ["Declare war", "Cancel"]),
        ("An offer", ["Accept", "Refuse"]),
    ];

    fn index(self) -> usize {
        self as usize
    }
}

/// Whether a figure of `side` may take or fight for a place `holder` holds: nobody's,
/// its own, or a side it is at war with (a treaty closes the rest).
fn open_to(diplomacy: &Diplomacy, side: Option<usize>, holder: Option<usize>) -> bool {
    holder.is_none() || holder == side || diplomacy.hostile(side, holder)
}

/// Diplomacy as a save keeps it: nothing at war with nothing under way.
fn saved_diplomacy(diplomacy: &Diplomacy) -> Option<SavedDiplomacy> {
    if *diplomacy == Diplomacy::default() {
        return None;
    }
    let offer = diplomacy.offer();
    let news = diplomacy.news();
    Some(SavedDiplomacy {
        stance: diplomacy.stance().key().to_owned(),
        since: diplomacy.since(),
        war_declared_by: diplomacy.declared_by(),
        offer_from: offer.map(|offer| offer.from),
        offer: offer.map_or("", |offer| offer.stance.key()).to_owned(),
        news_to: news.map(|news| news.to),
        news: news.map_or("", |news| news.told.key()).to_owned(),
        news_stance: news.map_or("", |news| news.stance.key()).to_owned(),
    })
}

/// The diplomacy a save kept; what it does not make sense of is dropped.
fn restored_diplomacy(saved: &SavedDiplomacy) -> Diplomacy {
    let stance = Stance::from_key(&saved.stance).unwrap_or_default();
    let offer = saved
        .offer_from
        .zip(Stance::from_key(&saved.offer))
        .map(|(from, stance)| diplomacy::Offer { from, stance });
    let news = saved
        .news_to
        .zip(Told::from_key(&saved.news))
        .map(|(to, told)| diplomacy::News {
            to,
            told,
            stance: Stance::from_key(&saved.news_stance).unwrap_or_default(),
        });
    Diplomacy::restored(stance, saved.since, saved.war_declared_by, offer, news)
}

/// The side that takes the mines, cities, treasures and ruins `figure` steps on: its own,
/// but nobody's for a neutral or a spy (see [`super::spy`]).
fn taking_side(figure: &Figure) -> Option<usize> {
    side_of(figure).filter(|_| !figure::is_spy(figure.kind()))
}

fn side_of(figure: &Figure) -> Option<usize> {
    match figure.owner() {
        Owner::Player => Some(PLAYER_SIDE),
        Owner::Rival => Some(RIVAL_SIDE),
        Owner::Neutral => None,
    }
}

/// Items `a` and `b` of `items` (two different ones), both to change.
fn pair_mut<T>(items: &mut [T], a: usize, b: usize) -> (&mut T, &mut T) {
    if a < b {
        let (low, high) = items.split_at_mut(b);
        (&mut low[a], &mut high[0])
    } else {
        let (low, high) = items.split_at_mut(a);
        (&mut high[0], &mut low[b])
    }
}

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

/// Units as a save keeps them.
fn saved_units(units: &[Unit]) -> Vec<SavedUnit> {
    units
        .iter()
        .map(|unit| SavedUnit {
            kind: unit.kind.key.to_owned(),
            cell: unit.cell().name(),
            health: unit.health,
            level: unit.rank.level,
            experience: unit.rank.experience,
        })
        .collect()
}

/// The window's change of size took the UI scale from `before` to `now`: shows the same
/// view of the world, with the closest and the farthest as far from it as they were.
fn rescale_zoom(camera: &mut IsoCamera, before: f32, now: f32) {
    let zoom = camera.zoom() * now / before;
    camera.set_zoom_range(MIN_ZOOM * now, MAX_ZOOM * now);
    camera.zoom_at(camera.viewport() / 2.0, zoom);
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

/// In how many steps figures walk on by `dt` seconds: so many that nobody walks past a find
/// or a mine within one, however fast.
fn walking_steps(dt: f32) -> usize {
    ((figure::RUN_SPEED * dt / SITE_REACH).ceil() as usize).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::render::FrameTarget;
    use crate::engine::render::scene_renderer::SceneRenderer;

    /// The game's screens as pictures, with no window: how they look and what they do.
    /// `SCREEN_STEPS` says what happens in a new game with the assets in the working
    /// directory, step by step, in pixels of a picture `SCREEN_WIDTH` wide (16:9): `click 800 450`,
    /// `twice`, `right`, `move`, `hold` (the button goes down) and `drop` (it comes up) all
    /// take a place, `wheel` the notches, `wait` the seconds, `shot` a name; `back` is Esc.
    /// `type` puts its words into the hero's name, `erase` and `left` are keys in it, `enter`
    /// ends it. `pause` sets the seconds that go by after each step. `save` saves the game
    /// beside the pictures, and `SCREEN_LOAD` names a save to begin with.
    /// The pictures go to `SCREEN_OUT`:
    ///
    /// `SCREEN_STEPS="click 1432 710; shot squad" cargo test screens_to_pictures -- --ignored`
    #[test]
    fn nobody_walks_past_a_find_however_fast() {
        let fastest = AnimationSpeed::FASTEST.factor() * HURRY;
        for dt in [0.004, 1.0 / 60.0, 1.0 / 30.0, 0.1] {
            let dt = dt * fastest;
            let step = figure::RUN_SPEED * dt / walking_steps(dt) as f32;
            assert!(step <= SITE_REACH + 1e-5, "{step} tiles at once");
        }
        assert_eq!(walking_steps(1.0 / 60.0), 1);
        assert_eq!([walking_steps(0.0), walking_steps(f32::NAN)], [1, 1]);
    }

    #[test]
    fn the_pointer_tells_what_a_click_would_do() {
        // What costs a fight or a spell looks like casting, what opens a place like the
        // place; an order to walk, or one that leads nowhere, leaves the plain pointer.
        for (act, pointer) in [
            (Act::Attack, Pointer::Cast),
            (Act::Cast, Pointer::Cast),
            (Act::NoCast, Pointer::CastBarred),
            (Act::Deed, Pointer::Negotiate),
            (Act::Take, Pointer::Take),
            (Act::Enter, Pointer::EnterCity),
            (Act::View, Pointer::ViewCity),
            (Act::Visit, Pointer::Visit),
            (Act::Select, Pointer::Select),
            (Act::Wait, Pointer::Wait),
        ] {
            assert_eq!(act.pointer(), pointer, "{act:?}");
        }
        for act in [Act::Nothing, Act::Drag, Act::Go, Act::Barred] {
            assert_eq!(act.pointer(), Pointer::Arrow, "{act:?}");
        }
    }

    #[test]
    #[ignore = "draws pictures on the GPU"]
    fn screens_to_pictures() {
        let _ = tracing_subscriber::fmt()
            .with_env_filter("warn,disciples2_rust=info,wgpu_hal=off")
            .try_init();
        let set = |name: &str, or: &str| std::env::var(name).unwrap_or_else(|_| or.to_owned());
        let width: u32 = set("SCREEN_WIDTH", "1600").parse().unwrap();
        let size = [width, width * 9 / 16];
        let out = std::env::var_os("SCREEN_OUT").map_or_else(std::env::temp_dir, PathBuf::from);
        let options = wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            ..Default::default()
        };
        let instance = wgpu::Instance::default();
        let adapter = pollster::block_on(instance.request_adapter(&options)).unwrap();
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default())).unwrap();
        let gpu = Gpu {
            device: &device,
            queue: &queue,
        };
        let format = wgpu::TextureFormat::Rgba8UnormSrgb;
        let assets = crate::engine::assets::assets_dir();
        data::load(&assets.join("data"));
        let fonts = crate::game::locale::UI_FONTS.map(|font| assets.join(font));
        let mut renderer = UiRenderer::new(&device, &queue, format, &fonts);
        // (See `GraphicsSettings::from_env`.)
        let graphics = GraphicsSettings::from_env("SCREEN_GRAPHICS");
        let quality = graphics.scene_quality(true);
        let mut scene = SceneRenderer::new(&device, &queue, format, quality);
        scene.set_scale(graphics.resolution_scale.share());
        scene.ensure_target(&device, size);
        let layers = [
            renderer.create_view_texture(&device, "3D layer", scene.target_view()),
            renderer.create_view_texture(&device, "3D layer's front", scene.front_view()),
        ];
        let kit = Rc::new(UiKit::load(gpu, &mut renderer, &assets.join("ui")));
        let saved = std::env::var_os("SCREEN_LOAD");
        let saved = saved.map(|path| save::read(Path::new(&path)).unwrap());
        let mut screen = WorldScreen::new(
            gpu,
            &mut renderer,
            &mut scene,
            layers,
            kit,
            &assets,
            size,
            DisplaySettings {
                language: Language::Ukrainian,
                ..Default::default()
            },
            &graphics,
            None,
            saved.as_ref(),
            false,
        )
        .unwrap_or_else(|problem| panic!("{problem}"));
        let picture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("screen picture"),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = picture.create_view(&Default::default());
        let (mut frame, mut models) = (UiFrame::default(), SceneFrame::default());
        let pass = |screen: &mut WorldScreen, seconds: f32| {
            for _ in 0..(seconds * 60.0).ceil() as usize {
                screen.update(1.0 / 60.0);
            }
        };
        pass(&mut screen, 1.0);
        // (How long since the last picture.)
        let mut passed = 0.0;
        let mut pause = 0.3;
        for step in set("SCREEN_STEPS", "shot map").split(';') {
            let mut words = step.split_whitespace();
            let Some(what) = words.next() else { continue };
            let words: Vec<&str> = words.collect();
            let number = |index: usize| -> f32 { words[index].parse().unwrap() };
            if matches!(what, "click" | "twice" | "right" | "move" | "hold" | "drop") {
                screen.pointer_moved(number(0), number(1));
            }
            match what {
                "click" | "twice" => {
                    for _ in 0..if what == "twice" { 2 } else { 1 } {
                        screen.pointer_pressed();
                        screen.pointer_released();
                    }
                }
                "right" => {
                    screen.drag_pressed();
                    screen.drag_released();
                }
                "hold" => screen.pointer_pressed(),
                "drop" => screen.pointer_released(),
                "move" => {}
                "wheel" => screen.scroll_lines(number(0)),
                "back" => screen.back(),
                "faster" | "slower" => {
                    for _ in 0..number(0) as usize {
                        screen.change_speed(match what {
                            "faster" => screen.speed.faster(),
                            _ => screen.speed.slower(),
                        });
                    }
                }
                "type" => screen.type_text(&words.join(" ")),
                "erase" => screen.type_key(TextKey::Erase),
                "left" => screen.type_key(TextKey::Left),
                "enter" => screen.finish_typing(),
                "wait" => {
                    pass(&mut screen, number(0));
                    passed += number(0);
                }
                "pause" => pause = number(0),
                "save" => {
                    save::write_new(&out, &screen.snapshot()).unwrap();
                }
                "shot" => {
                    // (Twice: what the first frame asks for is there in the second.)
                    for _ in 0..2 {
                        frame.clear();
                        models.clear();
                        screen.upload(&queue, &mut scene);
                        screen.build_frame(&mut renderer, &mut frame, &mut models);
                        frame.fade_closed(std::mem::take(&mut passed) / WINDOW_GONE);
                        let target = FrameTarget {
                            device: &device,
                            queue: &queue,
                            view: &view,
                            width: size[0],
                            height: size[1],
                        };
                        let mut encoder = device.create_command_encoder(&Default::default());
                        if !models.is_empty() {
                            scene.render(&target, &mut encoder, &models);
                        }
                        renderer.render(&target, &mut encoder, &frame);
                        queue.submit([encoder.finish()]);
                    }
                    let shown = SceneRenderer::read_texture(&picture, &device, &queue);
                    image::RgbaImage::from_raw(shown.width, shown.height, shown.pixels)
                        .unwrap()
                        .save(out.join(format!("{}.png", words[0])))
                        .unwrap();
                }
                _ => panic!("no such step: {step}"),
            }
            pass(&mut screen, pause);
            passed += pause;
        }
    }

    #[test]
    fn the_farthest_view_is_the_same_in_a_window_of_any_size() {
        let viewport = Vec2::new(1280.0, 720.0);
        let small = ui_scale(viewport.into());
        let map = Vec2::splat(48.0);
        let farthest = MIN_ZOOM * small;
        let mut camera = IsoCamera::new(map, viewport, farthest, farthest, MAX_ZOOM * small);
        // Made large and small again, it still shows as much and no more.
        for (viewport, before, now) in [
            (Vec2::new(1920.0, 1080.0), small, 1.0),
            (Vec2::new(1280.0, 720.0), 1.0, small),
        ] {
            camera.set_viewport(viewport);
            rescale_zoom(&mut camera, before, now);
            assert!((camera.zoom() - MIN_ZOOM * now).abs() < 1e-3);
            assert!((camera.clamp_zoom_value(1.0) - MIN_ZOOM * now).abs() < 1e-3);
        }
        // A closer view keeps its place between the two.
        camera.zoom_at(viewport / 2.0, 200.0 * small);
        camera.set_viewport(Vec2::new(1920.0, 1080.0));
        rescale_zoom(&mut camera, small, 1.0);
        assert!((camera.zoom() - 200.0).abs() < 1e-2);
    }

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
        assert_eq!(keys.tilt(), 0.0);
        keys.lower = true;
        assert_eq!(keys.tilt(), -1.0);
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
            CAPITAL_LOST_MESSAGE,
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
    fn diplomacy_texts_are_translated() {
        let titles = Talk::DIALOGS
            .into_iter()
            .flat_map(|(title, buttons)| std::iter::once(title).chain(buttons));
        let texts = titles
            .chain(STANCES_WITH.into_iter().flatten())
            .chain(ANSWERS.into_iter().flatten().flatten())
            .chain(OFFERS.into_iter().flatten())
            .chain(OFFER_SENT)
            .chain(OFFER_WAITS)
            .chain(WAR_BEGINS)
            .chain(WAR_DECLARED);
        for text in texts {
            assert!(crate::game::locale::is_translated(text), "{text}");
        }
    }

    #[test]
    fn spy_texts_are_translated() {
        let texts = ["Spy", "The spy was caught and put to death.", "Capital"]
            .into_iter()
            .chain(SPY_BUTTONS)
            .chain([figure::SPY.name]);
        for text in texts {
            assert!(crate::game::locale::is_translated(text), "{text}");
        }
        // A button per deed, then "Back".
        assert_eq!(SPY_BUTTONS.len(), spy::Deed::ALL.len() + 1);
        assert_eq!(SPY_BUTTONS[SPY_BACK], "Back");
    }

    #[test]
    fn diplomacy_goes_into_a_save_and_back() {
        assert_eq!(saved_diplomacy(&Diplomacy::default()), None);
        let mut diplomacy = Diplomacy::default();
        diplomacy.agree(Stance::Peace, 3);
        assert!(diplomacy.propose(RIVAL_SIDE, Stance::Alliance));
        assert!(diplomacy.answer(PLAYER_SIDE, false, 5).is_some());
        assert!(diplomacy.declare_war(PLAYER_SIDE));
        let saved = saved_diplomacy(&diplomacy).expect("at peace");
        assert_eq!(saved.stance, "peace");
        assert_eq!(restored_diplomacy(&saved), diplomacy);
        let mut odd = saved.clone();
        odd.stance = "truce".into();
        assert_eq!(
            restored_diplomacy(&odd).stance(),
            Stance::War,
            "unknown: war"
        );
    }

    #[test]
    fn treaties_close_the_other_sides_places_only() {
        let mut diplomacy = Diplomacy::default();
        let (dawn, forge) = (Some(PLAYER_SIDE), Some(RIVAL_SIDE));
        assert!(open_to(&diplomacy, forge, dawn));
        diplomacy.agree(Stance::Peace, 2);
        assert!(!open_to(&diplomacy, forge, dawn));
        assert!(open_to(&diplomacy, forge, forge), "its own");
        assert!(open_to(&diplomacy, forge, None), "nobody's");
    }

    #[test]
    fn hotseat_texts_are_translated() {
        let texts = [
            "Begin turn",
            DAWN_WINS,
            FORGE_WINS,
            FORGE_BEATEN_MESSAGE,
            DAWN_CAPITAL_LOST_MESSAGE,
            DAWN_BEATEN_MESSAGE,
        ];
        for text in texts
            .into_iter()
            .chain(FACTIONS)
            .chain(CURTAIN_TITLES)
            .chain(CURTAIN_MESSAGES)
        {
            assert!(crate::game::locale::is_translated(text), "{text}");
        }
    }
}
