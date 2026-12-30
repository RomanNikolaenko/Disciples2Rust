//! The squad screen: a figure's squad over the dimmed map, laid out as the battle screen
//! shows the player's side: the back line on the left, the front line on the right,
//! lanes top to bottom. Fighters are dragged as in Gallean (see `licenses/GALLEAN.md`):
//! as one leaves its card in the pointer's hand, every place it may go to lights up; let
//! go over one, it stands there and whoever stood there takes its old place (a large
//! creature moves its whole lane, see [`Squad::swap`]); let go elsewhere, it stays where
//! it was. The right button, and only that, tells of a fighter (see
//! [`super::fighter_window`]).
//!
//! A hero that stands in no garrison has a window of its own round its squad (see
//! [`super::hero_window`]), with all its items: those it wears and those in its bag (see
//! [`super::bag`]). They are dragged the same way, or moved with a double click: onto the
//! hero to be worn, into the bag to be taken off, a healing potion onto a wounded fighter
//! (see [`super::squad_moves`]).
//!
//! In the capital or a city of the player's (its hero standing on its tile) the screen
//! shows the garrison on the left and the squad on the right, and fighters move between
//! them the same way (see [`squad::transfer`]): the leader stays with its squad, the
//! squad takes no more than its leadership and the garrison no more than its places; a
//! refused move says why in the hint. Each card there shows the fighter's level and how
//! full its experience bar is (see [`super::experience`]); the skills the leader has
//! learned are listed under its leadership (see [`super::skills`]). In a city, what its
//! level gives shows over the garrison, and "Upgrade" under it raises the level for the
//! gold it costs (see [`super::economy::City`]). In the capital "Buildings" stands there
//! instead and opens its buildings (see [`super::buildings_view`]). A double
//! click on the hero there opens its own window over the screen; "Close" leads back.
//!
//! The capital's screen also opens with nobody standing there ("Capital" on the map):
//! the garrison on the left, and an empty hero's card on the right instead of a squad.
//! In the capital a click on an empty place (of the garrison, or of the squad of the
//! hero standing there) or on the empty hero's card opens the hiring window (see
//! [`super::hire_view`]).
//!
//! UI coordinates are 1920x1080 reference pixels on the centered canvas (see
//! [`widgets::canvas_origin`]).

use std::time::Instant;

use super::bag::{self, Bag, Spot};
use super::battle::Side;
use super::clash::{self, Party};
use super::economy::CAPITAL_GUARD;
use super::experience::{self, Rank};
use super::fighter_window::{About, FighterWindow};
use super::figure::{Figure, FigureKind, NAME_LETTERS};
use super::hero_window::{self, HeroWindow, Plate, Stance};
use super::items;
use super::skill_view::known_skills;
#[cfg(doc)]
use super::squad::{self, Squad};
use super::squad::{Cell, Garrison, Grid, LANES, Line, Member};
use super::squad_moves::{self, Held, Onto};
use crate::engine::render::scene_renderer::SceneFrame;
use crate::engine::render::ui_renderer::{
    LabelId, SpriteMaterial, TextAlign, TextStyle, TextureSetId, UiFrame, UiRenderer,
};
use crate::engine::ui::drag::{DoubleClick, Drag};
use crate::engine::ui::geometry::Rect;
use crate::engine::ui::hit::{Hit, HitShape, HitTarget, topmost_hit};
use crate::engine::ui::text_field::{TextField, TextKey};
use crate::game::locale::Language;
use crate::game::menus::gothic::{self, Face, Portrait, fitted};
use crate::game::menus::widgets::{
    self, STONE_BUTTON_SIZE, StoneButton, UiKit, canvas_origin, canvas_scaled, palette, push_flat,
};
use crate::game::settings::quality::EffectsDetail;

/// Places in a grid. Pointer ids from `base`: the squad's places (in [`Cell::all`]
/// order), the garrison's, then "Close", "Upgrade", "Buildings", the empty hero's card,
/// the hero's items, the whole screen while the window over it is open, and the hero's
/// name in its window.
const PLACES: usize = 2 * LANES;
const CLOSE: usize = 2 * PLACES;
const UPGRADE: usize = CLOSE + 1;
const BUILDINGS: usize = UPGRADE + 1;
const HERO: usize = BUILDINGS + 1;
const ITEMS: usize = HERO + 1;
const WINDOW: usize = ITEMS + bag::IDS;
const NAME: usize = WINDOW + 1;
/// Where the fighters' names begin among the texts shown (see [`SquadView`]'s `shown`).
const NAMES_FROM: usize = 6;
/// How many pointer ids the screen takes from its base.
pub const IDS: usize = NAME + 1;

const CAPITAL_TITLE: &str = "CAPITAL";
const CITY_TITLE: &str = "CITY";
const UPGRADE_TEXT: &str = "Upgrade";
const BUILDINGS_TEXT: &str = "Buildings";
const TOP_LEVEL: &str = "The city is at its highest level";
const LINE_NAMES: [&str; 2] = ["Back line", "Front line"];
const HINT: &str =
    "Drag fighters · double-click the hero to see its items · right-click anyone to learn of them";
/// In the hero's window, where there is less room.
const HERO_HINT: &str = "Drag fighters and items";
/// There, while the hero's name is pointed at, and while it is typed.
const NAME_HINT: &str = "Click to give the hero a name";
const NAMING_HINT: &str = "Enter: keep it · Esc: leave it";
/// In the capital, where an empty place hires: with a hero there, and without.
const CAPITAL_HERO_HINT: &str = "Drag fighters · click an empty place to hire one · double-click the hero to see its items · right-click anyone to learn of them";
const CAPITAL_HINT: &str =
    "Drag fighters · click an empty place to hire one · right-click anyone to learn of them";
/// Over the right side of a capital nobody stands in, and on its empty hero's card.
const NO_HERO: &str = "No hero in the capital";
const HIRE_HERO: &str = "Hire a hero";
const CLOSE_TEXT: &str = "Close";
/// The hint of a squad or garrison a spy scouted: only to look at.
const WATCHING_HINT: &str = "What your spy saw";

// Reference layout, centered on x = 960.
const CENTER_X: f32 = 960.0;
/// With the garrison shown: the middles of its grid and of the squad's.
const GARRISON_X: f32 = 690.0;
const SQUAD_X: f32 = 1230.0;
/// Top, height and text size of the title, the leader's line and the lines' names.
const TITLE_ROW: [f32; 3] = [92.0, 64.0, 46.0];
const LEADER_ROW: [f32; 3] = [160.0, 36.0, 26.0];
/// The leader's skills, under its line.
const SKILLS_ROW: [f32; 3] = [198.0, 26.0, 17.0];
const LINE_ROW: [f32; 3] = [234.0, 30.0, 20.0];
/// A card (its picture's shape; two and the gap between them make a large one's), the
/// gaps between the lines and between lanes, and the grid's top.
const CARD: [f32; 2] = [133.5, 192.0];
const CARD_GAP: [f32; 2] = [12.5, 14.0];
const GRID_TOP: f32 = 274.0;
/// The band at a portrait's foot (reference px of the card's picture): the name's height
/// in it, and its own with the level and the experience's bar under that; the name's
/// and the level's text sizes, and the bar with its colors.
const NAME_BAND: f32 = 20.0;
const RANK_BAND: f32 = 36.0;
const NAME_SIZE: f32 = 14.0;
const RANK_SIZE: f32 = 11.5;
const RANK_BAR: f32 = 2.5;
const RANK_FILL: [u8; 4] = [222, 168, 76, 255];
const RANK_EMPTY: [u8; 4] = [44, 40, 40, 255];
const BAND_FILL: [u8; 4] = [4, 4, 6, 222];
const HINT_ROW: [f32; 3] = [896.0, 30.0, 20.0];
const CLOSE_TOP: f32 = 950.0;
/// The price of the next level, under "Upgrade".
const PRICE_ROW: [f32; 3] = [1020.0, 28.0, 18.0];

/// Seconds from one showing of the caret to the next.
const CARET_BLINK: f32 = 1.0;

/// How far the pointer goes with something before it is dragged (reference px).
const DRAG_FROM: f32 = 5.0;

/// How a card's frame lights up: the fighter dragged, where what is dragged may go, the
/// one of those it is over, and whatever is pointed at.
const LIGHT_PICKED: [u8; 4] = [250, 190, 90, 255];
const LIGHT_OPEN: [u8; 4] = [116, 142, 92, 255];
const LIGHT_AIMED: [u8; 4] = [206, 240, 160, 255];
const LIGHT_HOVER: [u8; 4] = [150, 176, 190, 255];
/// The hint when a move is refused.
const REFUSED: [u8; 4] = [226, 120, 96, 255];

/// What the world screen has to act on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SquadEvent {
    Close,
    /// Raise the city a level.
    Upgrade,
    /// Open the capital's buildings.
    Buildings,
    /// Hire a fighter into this empty place of the capital's garrison or of the squad of
    /// the hero standing there.
    Hire(Grid, Cell),
    /// Hire a hero into the capital nobody stands in.
    HireHero,
    /// The hero's window opened over the garrison's screen, or closed: lay it out again.
    Turned,
}

/// Where the garrison beside the squad stands, and what the screen tells of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keep {
    /// The capital, whose fighters regain this share of their health (percent) each
    /// turn.
    Capital { heal: u32 },
    /// A city of the player's: its level, the gold it brings each turn, the share its
    /// fighters heal each turn and the armor its defenders gain; the next level's price
    /// (`None` at the highest) and whether the treasury holds it.
    City {
        level: u32,
        gold: u32,
        heal: u32,
        guard: u32,
        price: Option<u32>,
        affordable: bool,
    },
}

/// Who stands in a place, as the screen tells fighters apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Who {
    Leader,
    Unit(Grid, usize),
}

pub struct SquadView {
    open: bool,
    /// The figure whose squad is shown (an index into the world screen's figures); with
    /// none, the capital's garrison shows alone.
    figure: Option<usize>,
    /// The garrison shown beside the squad: the capital's or a city's.
    keep: Option<Keep>,
    /// The hero's own window is open over the garrison's screen.
    hero_open: bool,
    /// What the pointer holds, and where that may be dropped (found as it begins to be
    /// dragged).
    drag: Drag<Held>,
    open_to: Vec<Onto>,
    /// The last click on an item or a fighter.
    clicks: DoubleClick<Held>,
    /// The place of the fighter the window over the screen tells of.
    told_of: Option<(Grid, Cell)>,
    /// The hero's name while it is typed, and when a key last changed it (see `time`).
    naming: Option<TextField>,
    typed_at: f32,
    /// Why the last move was refused (an English text), until the next click.
    refused: Option<&'static str>,
    /// Someone else's squad or garrison a spy scouted: shown, never changed (only
    /// "Close" answers).
    watching: bool,
    base: usize,
    language: Language,
    hero_window: HeroWindow,
    /// How the hero stands in it.
    stance: Stance,
    bag: Bag,
    /// What of a row the wheel has turned so far.
    wheel: f32,
    fighter_window: FighterWindow,
    effects: EffectsDetail,
    /// The seconds the embers round the hero's window have flown.
    time: f32,
    capital_title: LabelId,
    city_title: LabelId,
    leader: LabelId,
    skills: LabelId,
    /// Over the garrison: its places taken and open, then what the keep gives.
    garrison_name: LabelId,
    perks: LabelId,
    price: LabelId,
    /// On the empty hero's card.
    hire_hero: LabelId,
    /// The lines' names over each grid: the squad's, then the garrison's.
    lines: [[LabelId; 2]; 2],
    hint: LabelId,
    /// A name, a health and a level label per place of each grid (the squad's places in
    /// [`Cell::all`] order, then the garrison's); a large creature uses its front
    /// place's.
    names: [LabelId; 2 * PLACES],
    healths: [LabelId; 2 * PLACES],
    ranks: [LabelId; 2 * PLACES],
    /// Texts the labels show now, in the order: leader, hint, skills, the garrison's
    /// line, its perks, the price, names, healths, levels.
    shown: Vec<String>,
    close: StoneButton,
    upgrade: StoneButton,
    buildings: StoneButton,
    scale: f32,
    origin: [f32; 2],
    viewport: [f32; 2],
}

impl SquadView {
    /// Pointer ids run from `base` (see [`Self::hit_test`]).
    pub fn new(
        renderer: &mut UiRenderer,
        language: Language,
        base: usize,
        effects: EffectsDetail,
    ) -> Self {
        let centered = TextStyle::CENTERED;
        let bold = TextStyle {
            bold: true,
            align: TextAlign::Center,
        };
        let close = StoneButton::new(renderer, CLOSE_TEXT, true);
        close.relabel(renderer, language);
        let upgrade = StoneButton::new(renderer, UPGRADE_TEXT, false);
        upgrade.relabel(renderer, language);
        let buildings = StoneButton::new(renderer, BUILDINGS_TEXT, true);
        buildings.relabel(renderer, language);
        let mut line_names =
            || LINE_NAMES.map(|name| gothic::label(renderer, language.tr(name), centered));
        let lines = [line_names(), line_names()];
        Self {
            open: false,
            figure: None,
            keep: None,
            hero_open: false,
            drag: Drag::default(),
            open_to: Vec::new(),
            clicks: DoubleClick::default(),
            told_of: None,
            naming: None,
            typed_at: 0.0,
            refused: None,
            watching: false,
            base,
            language,
            effects,
            hero_window: HeroWindow::new(renderer, language),
            stance: Stance::default(),
            bag: Bag::new(renderer, language),
            wheel: 0.0,
            fighter_window: FighterWindow::new(renderer, language),
            time: 0.0,
            capital_title: renderer.create_label(language.tr(CAPITAL_TITLE), bold),
            city_title: renderer.create_label(language.tr(CITY_TITLE), bold),
            leader: renderer.create_label("", centered),
            skills: renderer.create_label("", centered),
            garrison_name: renderer.create_label("", centered),
            perks: renderer.create_label("", centered),
            price: renderer.create_label("", centered),
            hire_hero: renderer.create_label(language.tr(HIRE_HERO), bold),
            lines,
            hint: renderer.create_label("", centered),
            names: [(); 2 * PLACES].map(|_| gothic::label(renderer, "", bold)),
            healths: [(); 2 * PLACES].map(|_| gothic::label(renderer, "", bold)),
            ranks: [(); 2 * PLACES].map(|_| gothic::label(renderer, "", centered)),
            shown: vec![String::new(); NAMES_FROM + 6 * PLACES],
            close,
            upgrade,
            buildings,
            scale: 1.0,
            origin: [0.0; 2],
            viewport: [0.0; 2],
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// The figure whose squad is open, if one is.
    pub fn figure(&self) -> Option<usize> {
        self.figure.filter(|_| self.open)
    }

    /// Opens `figure`'s squad, beside the garrison of `keep` if it stands in one, or
    /// with no figure the capital's garrison alone (`keep` is then the capital's). Lay
    /// the screen out again after it (a city's screen has "Upgrade", the capital's
    /// "Buildings").
    pub fn open(&mut self, figure: Option<usize>, keep: Option<Keep>) {
        self.open = true;
        self.watching = false;
        self.figure = figure;
        self.set_keep(keep);
        self.settle();
        self.stance = Stance::default();
        self.bag.open();
        self.close.reset_animation();
        self.upgrade.reset_animation();
        self.buildings.reset_animation();
    }

    /// Nothing dragged, clicked, refused nor told of: as it opens and closes.
    fn settle(&mut self) {
        self.hero_open = false;
        self.put_back();
        self.clicks.forget();
        self.told_of = None;
        self.refused = None;
        self.naming = None;
        self.wheel = 0.0;
    }

    /// Whether the hero's name is being typed.
    pub fn is_naming(&self) -> bool {
        self.naming.is_some()
    }

    /// Whether the pointer's id `hovered` is the hero's name.
    pub fn is_name(&self, hovered: Option<usize>) -> bool {
        hovered == Some(self.base + NAME)
    }

    /// The line the hero's name is typed in, for what is typed now.
    pub fn typed(&mut self) -> Option<&mut TextField> {
        self.typed_at = self.time;
        self.naming.as_mut()
    }

    /// The name typed is `figure`'s from now on.
    pub fn finish_naming(&mut self, figure: Option<&mut Figure>) {
        if let Some((field, figure)) = self.naming.take().zip(figure) {
            figure.rename(field.text(), self.language);
            tracing::info!(name = figure.own_name(), "the hero is named");
        }
    }

    /// Whether the caret shows now: at each key, then on and off.
    fn caret_shows(&self) -> bool {
        (self.time - self.typed_at).rem_euclid(CARET_BLINK) < CARET_BLINK / 2.0
    }

    /// Opens, only to look at, the squad of someone else's `figure` or (with none) the
    /// garrison of `keep`, as a spy scouted it: no moves, no hiring, no upgrade, no
    /// items. Lay the screen out again after it.
    pub fn open_watched(&mut self, figure: Option<usize>, keep: Option<Keep>) {
        self.open(figure, keep);
        self.watching = true;
        self.upgrade.enabled = false;
    }

    /// Whether the squad or garrison shown is only to look at (see
    /// [`Self::open_watched`]).
    pub fn is_watching(&self) -> bool {
        self.open && self.watching
    }

    /// What the keep shown gives now (its level and the treasury change).
    pub fn set_keep(&mut self, keep: Option<Keep>) {
        self.keep = keep;
        self.upgrade.enabled = matches!(
            keep,
            Some(Keep::City {
                affordable: true,
                price: Some(_),
                ..
            })
        );
    }

    /// The keep whose garrison is on the screen: not while the hero's window is open over
    /// it.
    fn shown_keep(&self) -> Option<Keep> {
        self.keep.filter(|_| !self.hero_open)
    }

    /// The hero's window shows: a hero's squad with no garrison beside it.
    pub fn in_hero_window(&self) -> bool {
        self.shown_keep().is_none() && self.figure.is_some()
    }

    fn in_city(&self) -> bool {
        matches!(self.shown_keep(), Some(Keep::City { .. }))
    }

    fn in_capital(&self) -> bool {
        matches!(self.shown_keep(), Some(Keep::Capital { .. }))
    }

    pub fn close(&mut self) {
        self.open = false;
        self.watching = false;
        self.figure = None;
        self.settle();
    }

    /// Esc: the name stays as it was before it was typed, what is dragged goes back, the window that tells of a fighter closes, or the
    /// hero's own over a garrison's screen does; whether any of them did (lay the screen
    /// out again after it).
    pub fn step_back(&mut self) -> bool {
        self.naming.take().is_some()
            || self.put_back()
            || self.told_of.take().is_some()
            || (self.open && std::mem::take(&mut self.hero_open))
    }

    pub fn layout(&mut self, scale: f32, viewport: [f32; 2], kit: &UiKit) {
        self.scale = scale;
        self.viewport = viewport;
        self.origin = canvas_origin(scale, viewport);
        let [w, h] = STONE_BUTTON_SIZE;
        // In a city "Upgrade" stands under the garrison, in the capital "Buildings", and
        // "Close" under the squad; what a spy saw has it in the middle.
        let close_x = if self.shown_keep().is_some() && !self.watching {
            SQUAD_X
        } else {
            CENTER_X
        };
        let close = if self.in_hero_window() {
            // In the window's own corner.
            let [w, h] = hero_window::BUTTON;
            let [left, up] = hero_window::CORNER;
            let [x, y] = [hero_window::BUTTON_LEFT, hero_window::BUTTON_TOP];
            self.at(left + x, up + y, w, h)
        } else {
            self.at(close_x - w / 2.0, CLOSE_TOP, w, h)
        };
        self.close.place(close, &kit.button);
        self.bag.layout(scale, self.origin);
        let rect = self.at(GARRISON_X - w / 2.0, CLOSE_TOP, w, h);
        self.upgrade.place(rect, &kit.button);
        self.buildings.place(rect, &kit.button);
    }

    /// The squad's places (when shown), the garrison's (when shown), then "Close" and,
    /// in a city, "Upgrade" or, in the capital, "Buildings" (and the empty hero's card
    /// when nobody stands there), or in the hero's window its items, from the id base
    /// given to [`Self::new`]. While something is dragged there is nothing to click.
    pub fn hit_test(&self, x: f32, y: f32, kit: &UiKit) -> Hit {
        // Any click closes the window over the screen.
        if self.told_of.is_some() {
            return Hit::Interactive(self.base + WINDOW);
        }
        if self.drag.dragged().is_some() {
            return Hit::Nothing;
        }
        let cells = self.grids().into_iter().flat_map(|grid| {
            Cell::all().map(|cell| HitTarget {
                id: self.base + place_id(grid, cell),
                shape: HitShape::Rectangle(self.card_rect(grid, cell)),
                interactive: true,
            })
        });
        let close = self.close.hit_target(self.base + CLOSE, &kit.button);
        let common = cells.chain([close]);
        if self.watching {
            return topmost_hit(common, x, y);
        }
        let upgrade = self
            .in_city()
            .then(|| self.upgrade.hit_target(self.base + UPGRADE, &kit.button));
        let buildings = self.in_capital().then(|| {
            self.buildings
                .hit_target(self.base + BUILDINGS, &kit.button)
        });
        let hero = self.hero_wanted().then(|| HitTarget {
            id: self.base + HERO,
            shape: HitShape::Rectangle(self.hero_rect()),
            interactive: true,
        });
        let items = self
            .in_hero_window()
            .then(|| self.bag.hit_targets(self.base + ITEMS));
        let name = self.in_hero_window().then(|| HitTarget {
            id: self.base + NAME,
            shape: HitShape::Rectangle(hero_window::plate_rect(self.scale, self.origin)),
            interactive: true,
        });
        topmost_hit(
            common
                .chain(upgrade)
                .chain(buildings)
                .chain(hero)
                .chain(name)
                .chain(items.into_iter().flatten()),
            x,
            y,
        )
    }

    /// What is under the hero's window when `figure`'s is shown (see
    /// [`HeroWindow::draw_chamber`]).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_chamber(
        &self,
        frame: &mut UiFrame,
        scene: &mut SceneFrame,
        kit: &UiKit,
        figure: &mut Figure,
        front: TextureSetId,
        material: SpriteMaterial,
    ) {
        HeroWindow::draw_chamber(
            frame,
            scene,
            kit,
            figure,
            self.stance,
            front,
            material,
            self.time,
            self.scale,
            self.origin,
            self.viewport,
            &self.effects,
        );
    }

    /// The capital with nobody standing in it: its screen offers a hero.
    fn hero_wanted(&self) -> bool {
        self.in_capital() && self.figure.is_none() && !self.watching
    }

    /// What is at the screen position (`x`, `y`) for something to be dropped on.
    fn onto_at(&self, x: f32, y: f32) -> Option<Onto> {
        let place = self.grids().into_iter().find_map(|grid| {
            let mut cells = Cell::all().into_iter();
            let cell = cells.find(|&cell| self.card_rect(grid, cell).contains(x, y))?;
            Some(Onto::Place(grid, cell))
        });
        if place.is_some() || !self.in_hero_window() || self.watching {
            return place;
        }
        match self.bag.landing(x, y) {
            Some(Spot::Worn(place)) => Some(Onto::Worn(place)),
            Some(Spot::Bag(index)) => Some(Onto::Bag(index)),
            _ => self.on_stage(x, y).then_some(Onto::Hero),
        }
    }

    /// Whether the screen position (`x`, `y`) is where the hero stands in its window.
    fn on_stage(&self, x: f32, y: f32) -> bool {
        let Rect {
            x: left,
            y: top,
            w,
            h,
        } = gothic::HERO_STAGE;
        let [across, down] = hero_window::CORNER;
        self.in_hero_window() && self.at(across + left, down + top, w, h).contains(x, y)
    }

    /// Whether the hero can be taken there to turn it round, or is being turned: beside
    /// the places for what it wears, even one a spy saw.
    pub fn turns_hero(&self, [x, y]: [f32; 2]) -> bool {
        if self.stance.is_held() {
            return true;
        }
        self.told_of.is_none()
            && self.drag.dragged().is_none()
            && self.on_stage(x, y)
            && (self.bag.landing(x, y)).is_none_or(|spot| !matches!(spot, Spot::Worn(_)))
    }

    /// The pointer went down at (`x`, `y`): it holds the fighter or the item there, if
    /// any, to drag it, or the hero in its window, to turn it round.
    pub fn press(
        &mut self,
        [x, y]: [f32; 2],
        figure: Option<&Figure>,
        garrison: Option<&Garrison>,
    ) {
        if self.turns_hero([x, y]) {
            self.stance.hold(x);
            return;
        }
        if self.watching || self.told_of.is_some() {
            return;
        }
        let held = self.onto_at(x, y).and_then(|onto| match onto {
            Onto::Place(grid, cell) => {
                who_at(figure, garrison, grid, cell).map(|_| Held::Fighter(grid, cell))
            }
            Onto::Worn(place) => held_item(Spot::Worn(place), figure?),
            Onto::Bag(index) => held_item(Spot::Bag(index), figure?),
            Onto::Hero => None,
        });
        if let Some(held) = held {
            self.drag.hold(held, [x, y]);
        }
    }

    /// The pointer moved to `at`. Once it has gone some way with what it holds, that is
    /// dragged, and every place it may be dropped on lights up. Whether that began now.
    pub fn pointer_moved(
        &mut self,
        at: [f32; 2],
        figure: Option<&Figure>,
        garrison: Option<&Garrison>,
    ) -> bool {
        self.stance.moved(at[0], self.scale);
        let Some(held) = self.drag.moved(at, DRAG_FROM * self.scale) else {
            return false;
        };
        self.refused = None;
        self.clicks.forget();
        let garrison = garrison.filter(|_| self.shown_keep().is_some());
        let places = (self.grids().into_iter())
            .flat_map(|grid| Cell::all().map(|cell| Onto::Place(grid, cell)));
        let items = (0..items::PLACES.len())
            .map(Onto::Worn)
            .chain([Onto::Bag(usize::MAX)])
            .filter(|_| self.in_hero_window());
        self.open_to = places
            .chain(items)
            .filter(|&onto| squad_moves::would(held, onto, figure, garrison))
            .collect();
        true
    }

    /// The pointer came up at (`x`, `y`): what was dragged is dropped there, or goes back
    /// if it may not be (the hint then says why). Whether anything was dragged; if not,
    /// it was a click.
    pub fn release(
        &mut self,
        [x, y]: [f32; 2],
        figure: Option<&mut Figure>,
        garrison: Option<&mut Garrison>,
    ) -> bool {
        self.stance.let_go();
        self.open_to.clear();
        let Some(held) = self.drag.release() else {
            return false;
        };
        let garrison = garrison.filter(|_| self.shown_keep().is_some());
        if let Some(onto) = self.onto_at(x, y) {
            self.refused = squad_moves::drop_onto(held, onto, figure, garrison).err();
        }
        true
    }

    /// What is held or dragged goes back to its place; whether anything was dragged.
    pub fn put_back(&mut self) -> bool {
        self.stance.let_go();
        self.open_to.clear();
        self.drag.release().is_some()
    }

    /// The wheel turned by `notches` (up: positive) over the hero's window: its bag
    /// scrolls.
    pub fn scroll(&mut self, notches: f32, figure: Option<&Figure>) {
        let Some(figure) = figure.filter(|_| self.in_hero_window() && !self.watching) else {
            return;
        };
        if self.told_of.is_some() || !notches.is_finite() {
            return;
        }
        self.wheel += notches;
        let rows = self.wheel.trunc();
        self.wheel -= rows;
        self.bag.scroll(-rows as i32, figure.gear.bag().len());
    }

    /// A click on `id` (from [`Self::hit_test`]) at the time `now`, `None` for a click
    /// off everything; `garrison` is the keep's when it shows.
    pub fn click(
        &mut self,
        id: Option<usize>,
        now: Instant,
        figure: Option<&mut Figure>,
        garrison: Option<&Garrison>,
    ) -> Option<SquadEvent> {
        self.refused = None;
        if self.told_of.take().is_some() {
            return None;
        }
        let local = id.and_then(|id| id.checked_sub(self.base))?;
        if local == CLOSE {
            let over = std::mem::take(&mut self.hero_open);
            return Some(if over {
                SquadEvent::Turned
            } else {
                SquadEvent::Close
            });
        }
        if let Some((grid, cell)) = place_of(local) {
            let garrison = garrison.filter(|_| self.shown_keep().is_some());
            let Some(who) = who_at(figure.as_deref(), garrison, grid, cell) else {
                self.clicks.forget();
                // An empty place of the capital hires.
                let hires = self.in_capital() && !self.watching;
                return hires.then_some(SquadEvent::Hire(grid, cell));
            };
            // Beside a garrison a double click on the hero shows its items. (The window
            // that tells of a fighter is the right button's: see [`Self::look_at`].)
            let twice = self.clicks.click(Held::Fighter(grid, cell), now);
            if !twice || who != Who::Leader || self.in_hero_window() || self.watching {
                return None;
            }
            self.hero_open = true;
            self.stance = Stance::default();
            self.bag.open();
            return Some(SquadEvent::Turned);
        }
        if self.watching {
            return None;
        }
        match local {
            UPGRADE => (self.in_city() && self.upgrade.enabled).then_some(SquadEvent::Upgrade),
            BUILDINGS => self.in_capital().then_some(SquadEvent::Buildings),
            HERO => self.hero_wanted().then_some(SquadEvent::HireHero),
            NAME => {
                // All of it selected, to type another; the next click puts the caret in it.
                if let Some(field) = self.typed() {
                    field.press(TextKey::End);
                } else {
                    let called = figure?.called(self.language);
                    self.naming = Some(TextField::new(called, NAME_LETTERS));
                }
                None
            }
            _ => {
                let spot = local.checked_sub(ITEMS).and_then(|id| self.bag.spot(id))?;
                self.click_item(spot, now, figure?);
                None
            }
        }
    }

    /// A click on the hero's items: the second one on an item puts it on, takes it off,
    /// or gives the hero the potion.
    fn click_item(&mut self, spot: Spot, now: Instant, figure: &mut Figure) {
        let rows = match spot {
            Spot::Earlier => -1,
            Spot::Later => 1,
            Spot::Worn(_) | Spot::Bag(_) => 0,
        };
        self.bag.scroll(rows, figure.gear.bag().len());
        let Some(held) = held_item(spot, figure) else {
            self.clicks.forget();
            return;
        };
        if !self.clicks.click(held, now) {
            return;
        }
        let onto = if matches!(held, Held::Worn(_)) {
            Onto::Bag(usize::MAX)
        } else {
            Onto::Hero
        };
        self.refused = match squad_moves::drop_onto(held, onto, Some(figure), None) {
            // The hero is whole: the potion may be for another.
            Err(items::WHOLE) if !figure.squad.units().is_empty() => Some(bag::HEAL_HOW),
            done => done.err(),
        };
    }

    /// The right button went down at (`x`, `y`): the window tells of the fighter there,
    /// or closes. Whether anything changed.
    pub fn look_at(
        &mut self,
        [x, y]: [f32; 2],
        figure: Option<&Figure>,
        garrison: Option<&Garrison>,
    ) -> bool {
        if self.drag.dragged().is_some() {
            return false;
        }
        let before = self.told_of.take();
        if before.is_none()
            && let Some(Onto::Place(grid, cell)) = self.onto_at(x, y)
        {
            let there = who_at(figure, garrison, grid, cell);
            self.told_of = there.map(|_| (grid, cell));
        }
        self.told_of != before
    }

    pub fn animate(&mut self, hovered: Option<usize>, pressed: Option<usize>, dt: f32) {
        if dt.is_finite() {
            self.time += dt.max(0.0);
        }
        self.fighter_window.animate(self.told_of.is_some(), dt);
        let close = Some(self.base + CLOSE);
        self.close.animate(hovered == close, pressed == close, dt);
        let upgrade = Some(self.base + UPGRADE);
        self.upgrade
            .animate(hovered == upgrade, pressed == upgrade, dt);
        let buildings = Some(self.base + BUILDINGS);
        self.buildings
            .animate(hovered == buildings, pressed == buildings, dt);
    }

    /// Draws the squad of `figure` over the map, beside `garrison` when it shows (with
    /// no figure, the capital's garrison alone); `hovered` is the pointer's id, and
    /// `pointer` where it is or was last seen.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &mut self,
        renderer: &mut UiRenderer,
        frame: &mut UiFrame,
        kit: &UiKit,
        figure: Option<&Figure>,
        garrison: Option<&Garrison>,
        portraits: &[(&'static FigureKind, Portrait)],
        hovered: Option<usize>,
        pointer: Option<[f32; 2]>,
    ) {
        let garrison = garrison.filter(|_| self.shown_keep().is_some());
        if let Some(figure) = figure {
            self.bag.scroll(0, figure.gear.bag().len());
        }
        let pointed = self.pointed(hovered, pointer);
        self.draw_screen(
            renderer, frame, kit, figure, garrison, portraits, hovered, pointed,
        );
        if let (Some(held), Some(at)) = (self.drag.dragged(), pointer) {
            self.draw_dragged(frame, kit, held, at, figure, garrison, portraits);
        } else if let (Some(Onto::Worn(_) | Onto::Bag(_)), Some(figure)) = (pointed, figure) {
            let spot = pointed.and_then(spot_of);
            let gear = &figure.gear;
            if let Some(spot) = spot.filter(|_| self.told_of.is_none()) {
                self.bag.tell(renderer, frame, kit, gear, spot);
            }
        }
        self.draw_told(renderer, frame, kit, figure, garrison, portraits);
    }

    /// What the pointer is on: what a drop would go to while something is dragged, what
    /// it would click otherwise.
    fn pointed(&self, hovered: Option<usize>, pointer: Option<[f32; 2]>) -> Option<Onto> {
        if self.stance.is_held() {
            return None;
        }
        if self.drag.dragged().is_some() {
            return pointer.and_then(|[x, y]| self.onto_at(x, y));
        }
        let local = hovered?.checked_sub(self.base)?;
        if let Some((grid, cell)) = place_of(local) {
            return Some(Onto::Place(grid, cell));
        }
        match self.bag.spot(local.checked_sub(ITEMS)?)? {
            Spot::Worn(place) => Some(Onto::Worn(place)),
            Spot::Bag(index) => Some(Onto::Bag(index)),
            Spot::Earlier | Spot::Later => None,
        }
    }

    /// The fighter's card or the item `held`, in the pointer's hand at (`x`, `y`), over
    /// everything.
    #[allow(clippy::too_many_arguments)]
    fn draw_dragged(
        &self,
        frame: &mut UiFrame,
        kit: &UiKit,
        held: Held,
        [x, y]: [f32; 2],
        figure: Option<&Figure>,
        garrison: Option<&Garrison>,
        portraits: &[(&'static FigureKind, Portrait)],
    ) {
        let item = |spot| figure.and_then(|figure| item_at(spot, figure));
        let item = match held {
            Held::Worn(place) => item(Spot::Worn(place)),
            Held::Carried(index) => item(Spot::Bag(index)),
            Held::Fighter(grid, cell) => {
                let Some(card) = card_at(figure, garrison, grid, cell) else {
                    return;
                };
                let Rect { w, h, .. } = self.member_rect(grid, card.large, cell);
                let rect = Rect::new((x - w / 2.0).round(), (y - h / 2.0).round(), w, h);
                // (Cards are drawn into the group layer: the overlay stands in for it.)
                std::mem::swap(&mut frame.group_sprites, &mut frame.overlay_sprites);
                let face = card.face(portraits);
                gothic::push_card(frame, kit, rect, card.large, face, Some(LIGHT_PICKED));
                std::mem::swap(&mut frame.group_sprites, &mut frame.overlay_sprites);
                return;
            }
        };
        if let Some(item) = item {
            self.bag.draw_dragged(frame, kit, item, [x, y]);
        }
    }

    /// The window that tells of a fighter, if it is open.
    fn draw_told(
        &mut self,
        renderer: &mut UiRenderer,
        frame: &mut UiFrame,
        kit: &UiKit,
        figure: Option<&Figure>,
        garrison: Option<&Garrison>,
        portraits: &[(&'static FigureKind, Portrait)],
    ) {
        let Some((grid, cell)) = self.told_of else {
            return;
        };
        let guard = match self.shown_keep() {
            Some(Keep::City { guard, .. }) => guard,
            Some(Keep::Capital { .. }) => CAPITAL_GUARD,
            None => 0,
        };
        let party = match grid {
            Grid::Squad => figure.map(Party::Hero),
            Grid::Garrison => garrison.map(|garrison| Party::Garrison { garrison, guard }),
        };
        let side = if self.watching {
            Side::Enemy
        } else {
            Side::Player
        };
        let card = card_at(figure, garrison, grid, cell);
        let (Some(party), Some(card)) = (party, card) else {
            self.told_of = None;
            return;
        };
        let unit = match card.who {
            Who::Leader => None,
            Who::Unit(_, index) => Some(index),
        };
        let line = clash::line_up(party, side);
        let Some((fighter, _)) = line.iter().find(|(_, at)| *at == unit) else {
            return;
        };
        let about = About {
            kind: card.kind,
            name: card.name(figure, self.language),
            rank: card.rank,
            fighter,
            health: card.health,
            lasts: String::new(),
            portrait: picture_of(portraits, card.kind),
        };
        let size = self.viewport.map(|side| side / self.scale.max(1e-3));
        self.fighter_window
            .draw(renderer, frame, kit, &about, size, self.scale);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_screen(
        &mut self,
        renderer: &mut UiRenderer,
        frame: &mut UiFrame,
        kit: &UiKit,
        figure: Option<&Figure>,
        garrison: Option<&Garrison>,
        portraits: &[(&'static FigureKind, Portrait)],
        hovered: Option<usize>,
        pointed: Option<Onto>,
    ) {
        let scale = self.scale;
        let language = self.language;
        let in_hero_window = self.in_hero_window();
        // Texts: set again only when they change.
        let leader = figure.map_or_else(
            || language.tr(NO_HERO).to_owned(),
            |figure| {
                format!(
                    "{} · {}",
                    figure.called(language),
                    language.leadership(figure.squad.used(), figure.squad.leadership())
                )
            },
        );
        let hint = language.tr(match self.refused {
            _ if self.watching => WATCHING_HINT,
            _ if self.naming.is_some() => NAMING_HINT,
            Some(refused) => refused,
            None if hovered == Some(self.base + NAME) => NAME_HINT,
            None if in_hero_window => HERO_HINT,
            None if self.in_capital() && figure.is_some() => CAPITAL_HERO_HINT,
            None if self.in_capital() => CAPITAL_HINT,
            None => HINT,
        });
        let skills = figure.map_or(String::new(), |figure| {
            known_skills(&figure.skills, language)
        });
        let places = garrison.map_or(String::new(), |garrison| {
            language.garrison(garrison.used(), garrison.places())
        });
        let (perks, price) = match self.shown_keep() {
            Some(Keep::Capital { heal }) => (language.city_perks(None, 0, heal, 0), String::new()),
            Some(Keep::City {
                level,
                gold,
                heal,
                guard,
                price,
                ..
            }) => (
                language.city_perks(Some(level), gold, heal, guard),
                price.map_or_else(
                    || language.tr(TOP_LEVEL).to_owned(),
                    |price| language.upgrade_price(level + 1, price),
                ),
            ),
            None => (String::new(), String::new()),
        };
        let mut texts = vec![leader, hint.to_owned(), skills, places, perks, price];
        let mut names = vec![String::new(); 2 * PLACES];
        let mut healths = vec![String::new(); 2 * PLACES];
        let mut ranks = vec![String::new(); 2 * PLACES];
        for grid in self.grids() {
            for cell in Cell::all() {
                let Some(card) = card_at(figure, garrison, grid, cell) else {
                    continue;
                };
                if card.shown_from(cell) {
                    let index = place_id(grid, cell);
                    names[index] = card.name(figure, language).to_owned();
                    healths[index] = format!("{} / {}", card.health, card.max_health);
                    ranks[index] = language.rank(
                        card.rank.level,
                        card.rank.experience,
                        experience::needed(card.kind, card.rank.level),
                    );
                }
            }
        }
        texts.extend(names);
        texts.extend(healths);
        texts.extend(ranks);
        let labels = [
            self.leader,
            self.hint,
            self.skills,
            self.garrison_name,
            self.perks,
            self.price,
        ]
        .into_iter()
        .chain(self.names)
        .chain(self.healths)
        .chain(self.ranks);
        for ((label, text), shown) in labels.zip(&texts).zip(&mut self.shown) {
            if text != shown {
                renderer.set_label_text(label, text);
                shown.clone_from(text);
            }
        }

        if let Some(figure) = figure.filter(|_| in_hero_window) {
            self.hero_window.draw(
                renderer,
                frame,
                kit,
                figure,
                picture_of(portraits, figure.kind()),
                Plate {
                    typed: self
                        .naming
                        .as_ref()
                        .map(|field| (field, self.caret_shows())),
                    open: !self.watching,
                    pointed: hovered == Some(self.base + NAME),
                },
                (hint, self.refused.is_some()),
                scale,
                self.origin,
            );
            if !self.watching {
                let away = match self.drag.dragged() {
                    Some(Held::Worn(place)) => Some(Spot::Worn(place)),
                    Some(Held::Carried(index)) => Some(Spot::Bag(index)),
                    _ => None,
                };
                let pointed = pointed.and_then(spot_of);
                self.bag
                    .draw(frame, kit, &figure.gear, pointed, away, |spot| match spot {
                        Spot::Worn(place) => self.open_to.contains(&Onto::Worn(place)),
                        Spot::Bag(_) => self.open_to.contains(&Onto::Bag(usize::MAX)),
                        Spot::Earlier | Spot::Later => false,
                    });
            }
        }
        let text_size = |size: f32| (size * scale).round();
        let row = |[top, h, _]: [f32; 3]| self.at(CENTER_X - 600.0, top, 1200.0, h);
        // A row over one grid (as wide as the gap to the other allows).
        let over =
            |grid: Grid, [top, h, _]: [f32; 3]| self.at(self.grid_x(grid) - 270.0, top, 540.0, h);
        let title = match self.shown_keep() {
            Some(Keep::Capital { .. }) => Some(self.capital_title),
            Some(Keep::City { .. }) => Some(self.city_title),
            None => None,
        };
        if let Some(title) = title {
            widgets::push_label(
                frame,
                title,
                row(TITLE_ROW),
                text_size(TITLE_ROW[2]),
                palette::TEXT,
                true,
            );
        }
        // A garrison a spy saw stands alone: no word of a hero.
        let beside = self.shown_keep().is_some();
        if beside && (figure.is_some() || !self.watching) {
            widgets::push_label(
                frame,
                self.leader,
                over(Grid::Squad, LEADER_ROW),
                text_size(LEADER_ROW[2]),
                palette::HEADING,
                true,
            );
        }
        if beside && figure.is_some_and(|figure| !figure.skills.is_empty()) {
            // Wider than the grid: the list may be long.
            let [top, h, _] = SKILLS_ROW;
            widgets::push_label(
                frame,
                self.skills,
                self.at(SQUAD_X - 340.0, top, 680.0, h),
                text_size(SKILLS_ROW[2]),
                palette::TEXT,
                true,
            );
        }
        if beside {
            widgets::push_label(
                frame,
                self.garrison_name,
                over(Grid::Garrison, LEADER_ROW),
                text_size(LEADER_ROW[2]),
                palette::HEADING,
                true,
            );
            widgets::push_label(
                frame,
                self.perks,
                over(Grid::Garrison, SKILLS_ROW),
                text_size(SKILLS_ROW[2]),
                palette::TEXT,
                true,
            );
        }
        for grid in self.grids() {
            for (line, label) in [Line::Back, Line::Front]
                .into_iter()
                .zip(self.lines[grid_slot(grid)])
            {
                let card = self.card_rect(grid, Cell { line, lane: 0 });
                let [top, h, size] = self.line_row();
                let y = self.at(0.0, top, 0.0, h);
                let rect = Rect::new(card.x - 40.0 * scale, y.y, card.w + 80.0 * scale, y.h);
                let color = if in_hero_window {
                    gothic::GOLD
                } else {
                    palette::TEXT
                };
                widgets::push_label(frame, label, rect, text_size(size), color, true);
            }
        }

        let who = |onto: Onto| match onto {
            Onto::Place(grid, cell) => who_at(figure, garrison, grid, cell),
            _ => None,
        };
        let dragging = self.drag.dragged().is_some();
        let picked = match self.drag.dragged() {
            Some(Held::Fighter(grid, cell)) => who(Onto::Place(grid, cell)),
            _ => None,
        };
        let pointed_who = pointed.and_then(who);
        // Who stands in the places something may be dropped on.
        let open: Vec<Who> = self.open_to.iter().copied().filter_map(who).collect();
        for grid in self.grids() {
            for cell in Cell::all() {
                let Some(card) = card_at(figure, garrison, grid, cell) else {
                    // An empty place lights up where a click or a drop does something: in
                    // the capital it hires.
                    let place = Onto::Place(grid, cell);
                    let here = pointed == Some(place);
                    let light = match (dragging, self.open_to.contains(&place)) {
                        (true, true) => Some(if here { LIGHT_AIMED } else { LIGHT_OPEN }),
                        (true, false) => None,
                        _ => (here && self.in_capital() && !self.watching).then_some(LIGHT_HOVER),
                    };
                    let rect = self.card_rect(grid, cell);
                    gothic::push_card(frame, kit, rect, false, Face::Empty, light);
                    continue;
                };
                if !card.shown_from(cell) {
                    continue;
                }
                let rect = self.member_rect(grid, card.large, cell);
                let here = pointed_who == Some(card.who);
                let light = if picked == Some(card.who) {
                    Some(LIGHT_PICKED)
                } else if open.contains(&card.who) {
                    Some(if here { LIGHT_AIMED } else { LIGHT_OPEN })
                } else {
                    (here && !dragging).then_some(LIGHT_HOVER)
                };
                self.draw_card(
                    frame,
                    kit,
                    rect,
                    place_id(grid, cell),
                    &card,
                    portraits,
                    light,
                );
            }
        }
        if self.hero_wanted() {
            let rect = self.hero_rect();
            let light = (hovered == Some(self.base + HERO)).then_some(LIGHT_HOVER);
            gothic::push_card(frame, kit, rect, false, Face::Empty, light);
            widgets::push_label(
                frame,
                self.hire_hero,
                rect,
                text_size(NAME_SIZE),
                palette::HEADING,
                true,
            );
        }

        if in_hero_window {
            let scale = scale * hero_window::BUTTON_TEXT;
            self.close.draw(frame, &kit.button, scale);
            return;
        }
        widgets::push_label(
            frame,
            self.hint,
            row(HINT_ROW),
            text_size(HINT_ROW[2]),
            if self.refused.is_some() {
                REFUSED
            } else {
                palette::TEXT_DISABLED
            },
            true,
        );
        self.close.draw(frame, &kit.button, scale);
        if self.watching {
            return;
        }
        if self.in_city() {
            self.upgrade.draw(frame, &kit.button, scale);
            widgets::push_label(
                frame,
                self.price,
                over(Grid::Garrison, PRICE_ROW),
                text_size(PRICE_ROW[2]),
                palette::TEXT,
                true,
            );
        }
        if self.in_capital() {
            self.buildings.draw(frame, &kit.button, scale);
        }
    }

    /// A fighter's card: its portrait behind the frame, a band with its name (and beside
    /// a garrison, where no vellum tells of it, its level and experience bar) and its
    /// health; `index` is its place's label index.
    #[allow(clippy::too_many_arguments)]
    fn draw_card(
        &self,
        frame: &mut UiFrame,
        kit: &UiKit,
        rect: Rect,
        index: usize,
        card: &Card,
        portraits: &[(&'static FigureKind, Portrait)],
        light: Option<[u8; 4]>,
    ) {
        let k = rect.h / gothic::CARD[1];
        let face = card.face(portraits);
        gothic::push_card(frame, kit, rect, card.large, face, light);
        gothic::push_card_health(frame, self.healths[index], rect);
        // (In the hero's window the cards are small: a click tells the rest.)
        if self.in_hero_window() {
            return;
        }

        let band = gothic::card_band(rect, RANK_BAND);
        push_flat(&mut frame.group_sprites, kit, band, BAND_FILL);
        let name = Rect::new(band.x, band.y, band.w, (NAME_BAND * k).round());
        let text = &self.shown[NAMES_FROM + index];
        widgets::push_label(
            frame,
            self.names[index],
            name,
            fitted((NAME_SIZE * k).round(), text, name.w - 8.0 * k),
            if card.who == Who::Leader {
                palette::HEADING
            } else {
                palette::TEXT
            },
            true,
        );
        let bar = (RANK_BAR * k).round().max(1.0);
        let bar_rect = Rect::new(band.x, band.y + band.h - bar, band.w, bar);
        push_flat(&mut frame.group_sprites, kit, bar_rect, RANK_EMPTY);
        let needed = experience::needed(card.kind, card.rank.level);
        let share = (card.rank.experience as f32 / needed as f32).clamp(0.0, 1.0);
        push_flat(
            &mut frame.group_sprites,
            kit,
            Rect::new(bar_rect.x, bar_rect.y, (bar_rect.w * share).round(), bar),
            RANK_FILL,
        );
        widgets::push_label(
            frame,
            self.ranks[index],
            Rect::new(band.x, name.y + name.h, band.w, band.h - name.h - bar),
            (RANK_SIZE * k).round(),
            gothic::SILVER,
            true,
        );
    }

    /// The grids shown: the squad's (when a figure's is), and the garrison's with it.
    fn grids(&self) -> Vec<Grid> {
        let squad = self.figure.map(|_| Grid::Squad);
        let garrison = self.shown_keep().map(|_| Grid::Garrison);
        squad.into_iter().chain(garrison).collect()
    }

    /// The empty hero's card of a capital nobody stands in: where the squad's middle
    /// lane would be, centered.
    fn hero_rect(&self) -> Rect {
        let [w, h] = CARD;
        self.at(SQUAD_X - w / 2.0, GRID_TOP + h + CARD_GAP[1], w, h)
    }

    /// The middle of `grid` (reference x).
    fn grid_x(&self, grid: Grid) -> f32 {
        match (self.shown_keep().is_some(), grid) {
            (false, _) => {
                let [w, _] = hero_window::CARD;
                let middle = hero_window::GRID[0] + w + hero_window::CARD_GAP[0] / 2.0;
                hero_window::CORNER[0] + middle
            }
            // A garrison a spy saw stands alone, in the middle.
            (true, Grid::Garrison) if self.watching && self.figure.is_none() => CENTER_X,
            (true, Grid::Squad) => SQUAD_X,
            (true, Grid::Garrison) => GARRISON_X,
        }
    }

    /// The card of one place of `grid` (the back line on the left).
    fn card_rect(&self, grid: Grid, cell: Cell) -> Rect {
        let ([w, h], [line_gap, lane_gap], top) = if self.in_hero_window() {
            (
                hero_window::CARD,
                hero_window::CARD_GAP,
                hero_window::CORNER[1] + hero_window::GRID[1],
            )
        } else {
            (CARD, CARD_GAP, GRID_TOP)
        };
        let left = self.grid_x(grid) - w - line_gap / 2.0;
        let x = match cell.line {
            Line::Back => left,
            Line::Front => left + w + line_gap,
        };
        self.at(x, top + cell.lane as f32 * (h + lane_gap), w, h)
    }

    /// The lines' names over a grid: top, height and text size.
    fn line_row(&self) -> [f32; 3] {
        if self.in_hero_window() {
            let [top, h, size] = hero_window::LINE_ROW;
            [hero_window::CORNER[1] + top, h, size]
        } else {
            LINE_ROW
        }
    }

    /// A fighter's card: its place's, or its whole lane's for a large creature.
    fn member_rect(&self, grid: Grid, large: bool, cell: Cell) -> Rect {
        if !large {
            return self.card_rect(grid, cell);
        }
        let back = self.card_rect(
            grid,
            Cell {
                line: Line::Back,
                lane: cell.lane,
            },
        );
        let front = self.card_rect(
            grid,
            Cell {
                line: Line::Front,
                lane: cell.lane,
            },
        );
        Rect::new(back.x, back.y, front.x + front.w - back.x, back.h)
    }

    fn at(&self, x: f32, y: f32, w: f32, h: f32) -> Rect {
        canvas_scaled(self.scale, self.origin, x, y, w, h)
    }
}

/// A place's pointer id (from the base) and label index.
fn place_id(grid: Grid, cell: Cell) -> usize {
    grid_slot(grid) * PLACES + cell.index()
}

/// The place a pointer id (from the base) stands for, if it is one.
fn place_of(local: usize) -> Option<(Grid, Cell)> {
    let grid = match local / PLACES {
        0 => Grid::Squad,
        1 => Grid::Garrison,
        _ => return None,
    };
    Some((grid, *Cell::all().get(local % PLACES)?))
}

fn grid_slot(grid: Grid) -> usize {
    match grid {
        Grid::Squad => 0,
        Grid::Garrison => 1,
    }
}

/// What `pictures` holds of `kind`, if anything.
pub(super) fn picture_of<T: Copy>(
    pictures: &[(&'static FigureKind, T)],
    kind: &'static FigureKind,
) -> Option<T> {
    pictures
        .iter()
        .find(|(known, _)| std::ptr::eq(*known, kind))
        .map(|(_, picture)| *picture)
}

/// The item of `figure` at `spot`.
fn item_at(spot: Spot, figure: &Figure) -> Option<&'static items::Item> {
    match spot {
        Spot::Worn(place) => figure.gear.worn().get(place).copied().flatten(),
        Spot::Bag(index) => figure.gear.bag().get(index).copied(),
        Spot::Earlier | Spot::Later => None,
    }
}

/// The same as what the pointer may hold.
fn held_item(spot: Spot, figure: &Figure) -> Option<Held> {
    item_at(spot, figure)?;
    match spot {
        Spot::Worn(place) => Some(Held::Worn(place)),
        Spot::Bag(index) => Some(Held::Carried(index)),
        Spot::Earlier | Spot::Later => None,
    }
}

fn spot_of(onto: Onto) -> Option<Spot> {
    match onto {
        Onto::Worn(place) => Some(Spot::Worn(place)),
        Onto::Bag(index) => Some(Spot::Bag(index)),
        Onto::Place(..) | Onto::Hero => None,
    }
}

/// Whoever stands in a place, as its card shows it.
struct Card {
    who: Who,
    large: bool,
    kind: &'static FigureKind,
    health: u32,
    max_health: u32,
    rank: Rank,
}

impl Card {
    /// What it is called: the hero, that of `figure`, may have a name of its own.
    fn name<'a>(&self, figure: Option<&'a Figure>, language: Language) -> &'a str {
        match figure {
            Some(figure) if self.who == Who::Leader => figure.called(language),
            _ => language.tr(self.kind.name),
        }
    }

    fn face(&self, portraits: &[(&'static FigureKind, Portrait)]) -> Face {
        Face::Fighter {
            portrait: picture_of(portraits, self.kind),
            fallen: self.health == 0,
            health: self.health as f32 / self.max_health.max(1) as f32,
        }
    }

    /// Whether `cell` is where its card is drawn from: its own place, or the front one
    /// of a large creature's lane.
    fn shown_from(&self, cell: Cell) -> bool {
        !self.large || cell.line == Line::Front
    }
}

/// Who stands in `cell` of `grid`: `figure`'s squad, or the capital's `garrison`.
fn who_at(
    figure: Option<&Figure>,
    garrison: Option<&Garrison>,
    grid: Grid,
    cell: Cell,
) -> Option<Who> {
    match grid {
        Grid::Squad => figure?.squad.at(cell).map(|member| match member {
            Member::Leader => Who::Leader,
            Member::Unit(index) => Who::Unit(Grid::Squad, index),
        }),
        Grid::Garrison => garrison?
            .at(cell)
            .map(|index| Who::Unit(Grid::Garrison, index)),
    }
}

/// The card of whoever stands in `cell` of `grid`.
fn card_at(
    figure: Option<&Figure>,
    garrison: Option<&Garrison>,
    grid: Grid,
    cell: Cell,
) -> Option<Card> {
    let who = who_at(figure, garrison, grid, cell)?;
    let unit = match who {
        Who::Leader => {
            let figure = figure?;
            return Some(Card {
                who,
                large: figure.squad.is_large(Member::Leader),
                kind: figure.kind(),
                health: figure.health,
                max_health: figure.max_health(),
                rank: figure.rank,
            });
        }
        Who::Unit(Grid::Squad, index) => figure?.squad.units().get(index)?,
        Who::Unit(Grid::Garrison, index) => garrison?.units().get(index)?,
    };
    Some(Card {
        who,
        large: unit.kind.large,
        kind: unit.kind,
        health: unit.health,
        max_health: unit.max_health(),
        rank: unit.rank,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_are_translated() {
        for text in [
            CAPITAL_TITLE,
            CITY_TITLE,
            UPGRADE_TEXT,
            BUILDINGS_TEXT,
            TOP_LEVEL,
            HINT,
            HERO_HINT,
            NAME_HINT,
            NAMING_HINT,
            CAPITAL_HERO_HINT,
            CAPITAL_HINT,
            NO_HERO,
            HIRE_HERO,
            CLOSE_TEXT,
            WATCHING_HINT,
        ]
        .into_iter()
        .chain(LINE_NAMES)
        {
            assert!(crate::game::locale::is_translated(text), "{text}");
        }
    }

    #[test]
    fn the_grid_fits_between_the_titles_and_the_hint() {
        const BOTTOM: f32 = GRID_TOP + LANES as f32 * (CARD[1] + CARD_GAP[1]) - CARD_GAP[1];
        const {
            assert!(GRID_TOP > LINE_ROW[0] + LINE_ROW[1]);
            assert!(BOTTOM < HINT_ROW[0]);
            assert!(HINT_ROW[0] + HINT_ROW[1] < CLOSE_TOP);
            assert!(CLOSE_TOP + STONE_BUTTON_SIZE[1] <= PRICE_ROW[0]);
            assert!(PRICE_ROW[0] + PRICE_ROW[1] <= 1080.0);
        }
    }

    #[test]
    fn the_garrison_and_the_squad_stand_apart_on_the_screen() {
        // Half a grid, and the room the lines' names take past it.
        const HALF: f32 = CARD[0] + CARD_GAP[0] / 2.0 + 40.0;
        const {
            assert!(GARRISON_X - HALF > 0.0);
            assert!(GARRISON_X + HALF < SQUAD_X - HALF);
            assert!(SQUAD_X + HALF < 1920.0);
        }
    }

    #[test]
    fn pointer_ids_name_each_place_of_each_grid_once() {
        for grid in [Grid::Squad, Grid::Garrison] {
            for cell in Cell::all() {
                assert_eq!(place_of(place_id(grid, cell)), Some((grid, cell)));
            }
        }
        for id in CLOSE..IDS {
            assert_eq!(place_of(id), None);
        }
    }
}
