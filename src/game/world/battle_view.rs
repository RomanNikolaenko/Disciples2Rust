//! The battle screen: when the player's figure attacks an enemy on the map, the view
//! closes in on where they met and the two squads fight there in turns (rules in
//! [`super::battle`]).
//!
//! Both squads stand in formation across the screen, the player's on the left, facing
//! each other: front lines in the middle, lanes from the far one (the squad's top) to
//! the near one. The leaders are the map's own figures, stepped into place; the units
//! they lead get bodies for the battle only. A city's garrison fights with nobody
//! leading it (see [`Foe`]). A strike plays the attacker's swing and,
//! as the blow lands, each target's flinch, a damage number over its head and the new
//! health on its card; a fatal blow plays the target's fall instead, and the outcome
//! shows once the last one lies still: after a victory, with the gold taken, the
//! experience each fighter left standing gained and who grew (see
//! [`super::experience`]). Going back to the map applies it all.
//!
//! Each side's cards sit in a 2x3 grid at its screen edge, laid out as the squad stands
//! (front columns towards the middle); the round and whose turn it is show at the top,
//! the player's orders (attack, defend, wait, retreat, auto-battle) at the bottom left.
//! On a fighter's turn the enemies it can reach are outlined: a click on one strikes it
//! ("Attack" strikes the one the fighter would choose on its own). A fighter that can
//! help its own side outlines those it can help too, in green: a click on one heals it,
//! or raises a war cry. Poison, paralysis and war cries show as tags at the top of the
//! cards, and words over the fighters' heads as they take hold; what befalls a fighter
//! as its turn comes (poison, a lost turn) shows for a moment before the turn goes on.
//!
//! On the player's hero's turn "Item" lists the potions and scrolls it carries over the
//! button: a click on one outlines whom it can be used on (in green for a potion, on
//! the player's side), and a click on one of those uses it up. The enemy's hero uses
//! its own on its own (see [`Battle::choose`]).
//!
//! UI coordinates are 1920x1080 reference pixels scaled with the UI, anchored to the
//! viewport's edges (cards at the sides, orders at the bottom), so wide windows keep
//! them at the edges.

use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use glam::{Vec2, Vec3};

use super::battle::{
    Affliction, Aid, Battle, Boons, Effect, Fighter, Help, Lasting, Order, Outcome, Reach, Side,
    Spoils, Strike, Tick, Usage,
};
use super::buildings::{self as capital_buildings, Buildings};
use super::experience::{self, Branches, Growth, Rank};
use super::figure::{self, Figure, FigureKind, FigureModel, facing_towards};
use super::items::{self, Item, Use};
use super::relief::Relief;
use super::skills::{self, Skill};
use super::squad::{Cell, Garrison, LANES, Line, Unit};
use crate::engine::render::ui_renderer::{
    LabelId, SpriteMaterial, TextAlign, TextStyle, TextureSetId, UiFrame, UiRenderer,
};
use crate::engine::scene::iso_camera::{IsoCamera, START_YAW};
use crate::engine::ui::geometry::Rect;
use crate::engine::ui::hit::{Hit, HitShape, HitTarget, topmost_hit};
use crate::game::locale::Language;
use crate::game::menus::widgets::{
    self, FULL_UV, STONE_BUTTON_SIZE, StoneButton, UiKit, palette, push_flat, push_image,
};

/// The formation (tiles): the gap between the two front lines, between a squad's front
/// and back lines, and between its lanes.
const FRONT_GAP: f32 = 0.9;
const LINE_GAP: f32 = 0.6;
const LANE_GAP: f32 = 0.72;
/// The battle camera's zoom (reference pixels per world unit, scaled with the UI) and
/// where on screen the formation's middle goes (fractions of the viewport).
const BATTLE_ZOOM: f32 = 300.0;
const BATTLE_FOCUS: [f32; 2] = [0.5, 0.62];
/// A fighter acting on its own waits this long first; a defence or a wait shows this
/// long before the turn passes (seconds).
const THINK_PAUSE: f32 = 0.7;
const DEFEND_PAUSE: f32 = 0.8;
const WAIT_PAUSE: f32 = 0.5;
/// A heal or a war cry, and what befell fighters as their turns came, show this long.
const AID_PAUSE: f32 = 1.0;
const TICK_PAUSE: f32 = 1.0;
/// A strike by a figure that has no swing to play: when it lands and ends (seconds).
const PLAIN_STRIKE: (f32, f32) = (0.25, 0.7);
/// The outcome shows when this share of the last fall has played.
const FALL_SHOWN: f32 = 0.8;
/// Damage numbers rise this far (reference px) over their life (seconds).
const POPUP_RISE: f32 = 80.0;
const POPUP_LIFE: f32 = 1.4;
const POPUP_TEXT_SIZE: f32 = 36.0;
const POPUP_DAMAGE: [u8; 4] = [255, 96, 72, 255];
const POPUP_DEFEND: [u8; 4] = [150, 205, 255, 255];
const POPUP_WAIT: [u8; 4] = [230, 220, 190, 255];
const POPUP_HEAL: [u8; 4] = [120, 224, 110, 255];
const POPUP_POISON: [u8; 4] = [168, 214, 64, 255];
const POPUP_PARALYSIS: [u8; 4] = [176, 160, 255, 255];
const POPUP_RALLY: [u8; 4] = [255, 204, 96, 255];
const POPUP_ITEM: [u8; 4] = [240, 226, 180, 255];
/// A second word over the same head goes this many text heights lower.
const POPUP_LINE: f32 = 1.1;

/// Card grids (reference px): slot size, the gap between slots, margin from the screen
/// edge, top.
const SLOT: [f32; 2] = [112.0, 128.0];
const SLOT_GAP: f32 = 10.0;
const GRID_MARGIN: f32 = 24.0;
const GRID_TOP: f32 = 300.0;
/// The health band at a card's bottom, and the bar inside it (reference px).
const HEALTH_BAND: f32 = 30.0;
const HEALTH_BAR: f32 = 5.0;
const CARD_FILL: [u8; 4] = [16, 13, 11, 235];
const CARD_EMPTY: [u8; 4] = [10, 8, 7, 150];
const CARD_EMPTY_BORDER: [u8; 4] = [60, 45, 27, 255];
const CARD_ENEMY_BORDER: [u8; 4] = [128, 44, 32, 255];
const CARD_TARGET_BORDER: [u8; 4] = [236, 120, 64, 255];
const CARD_TARGET_HOVER: [u8; 4] = [255, 214, 120, 255];
const CARD_AID_BORDER: [u8; 4] = [96, 186, 92, 255];
const CARD_AID_HOVER: [u8; 4] = [170, 240, 150, 255];
/// The band at a card's top that tags what lasts on its fighter (reference px).
const TAG_BAND: f32 = 22.0;
const TAG_TEXT_SIZE: f32 = 14.0;
const CARD_FALLEN: [u8; 4] = [0, 0, 0, 150];
const NO_PORTRAIT: [u8; 4] = [44, 36, 30, 255];
const HEALTH_PLAYER: [u8; 4] = [86, 168, 70, 255];
const HEALTH_ENEMY: [u8; 4] = [196, 52, 38, 255];
const HEALTH_EMPTY: [u8; 4] = [48, 20, 16, 255];
const DEFEAT_COLOR: [u8; 4] = [224, 92, 70, 255];

/// The hero's supplies, listed upwards over "Item" (reference px): a row's size, the gap
/// between rows, its name's and its effect's text size; the most rows (kinds) listed.
const SUPPLY_ROW: [f32; 2] = [460.0, 58.0];
const SUPPLY_GAP: f32 = 6.0;
const SUPPLY_NAME_SIZE: f32 = 20.0;
const SUPPLY_DETAIL_SIZE: f32 = 15.0;
const SUPPLY_ROWS: usize = 8;
const SUPPLY_HOVER: [u8; 4] = [190, 140, 86, 255];

/// Orders at the bottom left (reference px): size, label size, gap, margin.
const ORDER_SIZE: [f32; 2] = [220.0, 56.0];
const ORDER_TEXT_SIZE: f32 = 21.0;
const ORDER_GAP: f32 = 14.0;
const ORDER_MARGIN: f32 = 40.0;

/// Button ids, from [`BUTTON_BASE`]: the world screen keeps its own below it. "Auto-
/// battle" and "Manual" share a place: one shows at a time.
pub const BUTTON_BASE: usize = 110;
const ATTACK: usize = 0;
const DEFEND: usize = 1;
const WAIT: usize = 2;
const RETREAT: usize = 3;
const AUTO: usize = 4;
const MANUAL: usize = 5;
const ITEM: usize = 6;
const TO_MAP: usize = 7;
const BUTTON_TEXTS: [&str; 8] = [
    "Attack",
    "Defend",
    "Wait",
    "Retreat",
    "Auto-battle",
    "Manual",
    "Item",
    "To the map",
];
/// The orders in their places from the left ("Manual" takes "Auto-battle"'s).
const ORDER_PLACES: [usize; 6] = [ATTACK, DEFEND, WAIT, ITEM, RETREAT, AUTO];
/// Cards' ids follow the buttons', one per fighter; the supplies' rows follow the
/// cards'.
const CARD_BASE: usize = BUTTON_BASE + 16;
const SUPPLY_BASE: usize = CARD_BASE + MAX_FIGHTERS;
/// The most fighters the screen shows: two full squads.
const MAX_FIGHTERS: usize = 2 * 2 * LANES;

/// Texts the battle screen shows (translated, see the test below).
const YOUR_TURN: &str = "Your turn";
const ENEMY_TURN: &str = "Enemy's turn";
const VICTORY: &str = "Victory!";
const DEFEAT: &str = "Defeat";
const DEFENDING: &str = "Defending";
const WAITING: &str = "Waiting";
const PICK_TARGET: &str = "Click an enemy to attack";
const PICK_SPELL: &str = "Click an enemy: the spell falls on the whole squad";
const PICK_HEAL: &str = "Click an enemy to attack, or a wounded fighter of yours to heal";
const PICK_WAR_CRY: &str = "Click an enemy to attack, or one of yours to raise a war cry";
const WAR_CRY: &str = "War cry!";
const POISONED: &str = "Poisoned";
const PARALYZED: &str = "Paralyzed";
const LOSES_TURN: &str = "Loses the turn";
const POISON_TAG: &str = "Poison";
const PARALYSIS_TAG: &str = "Paralysis";
const NO_TARGET: &str = "No enemy in reach: defend or wait";
const PICK_SUPPLY: &str = "Choose an item to use";
const PICK_WOUNDED: &str = "Click a wounded fighter of yours";
const PICK_AFFLICTED: &str = "Click a poisoned or paralyzed fighter of yours";
const PICK_OWN: &str = "Click a fighter of yours";
const PICK_ENEMY: &str = "Click an enemy";
const PICK_STORM: &str = "Click an enemy: the storm strikes the whole squad";
const CURED: &str = "Cured";
const WARD_TAG: &str = "Ward";
const AUTO_ON: &str = "Auto-battle is on";

/// What the world screen has to act on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BattleEvent {
    /// The battle is over and the player goes back to the map.
    Leave,
}

/// What a finished battle leaves the map with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct BattleEnd {
    /// The figure (index into the world screen's list) whose whole squad fell.
    pub fallen: Option<usize>,
    /// The city's garrison fought fell to the last fighter.
    pub garrison_fell: bool,
    /// The gold the player took.
    pub gold: u32,
}

/// Whom the player's squad fights.
#[derive(Debug, Clone, Copy)]
pub enum Foe<'a> {
    /// The squad of the map's figure at this index (in the world screen's list).
    Figure(usize),
    /// A city's garrison, nobody leading it, standing on the city's tile; its
    /// defenders gain `guard` armor.
    Garrison {
        garrison: &'a Garrison,
        tile: (usize, usize),
        guard: u32,
    },
}

/// The most armor a garrison's defender reaches with its city's guard (percent of each
/// blow taken off).
const MOST_GUARDED_ARMOR: u32 = 90;
/// The name over a garrison's cards.
const GARRISON: &str = "Garrison";

/// Lines under the outcome: the gold taken, the experience gained, who grew and the
/// items taken (those with something to tell, from the top); the first one's top below
/// the screen's middle, the step between them and their text size.
const SUMMARY_LINES: usize = 4;
const SUMMARY_TOP: f32 = 4.0;
const SUMMARY_STEP: f32 = 36.0;
const SUMMARY_TEXT_SIZE: f32 = 22.0;
/// The panel under the outcome, its summary and the way back (reference px wide, from
/// this far above the screen's middle), so that they read over the fighters.
const SUMMARY_PANEL: [f32; 2] = [1000.0, 104.0];
const SUMMARY_FILL: [u8; 4] = [16, 13, 11, 205];
/// Where the way back stands below the screen's middle.
const BELOW_SUMMARY: f32 = SUMMARY_TOP + SUMMARY_LINES as f32 * SUMMARY_STEP + 20.0;

/// Where the fight stands.
#[derive(Debug, Clone)]
enum Phase {
    /// Waiting for the player's order.
    Choose,
    /// A fighter is about to act on its own (seconds left): the enemy's, or the
    /// player's in an auto-battle.
    Thinks(f32),
    /// A strike on its way: seconds until the blow lands and until the swing is over.
    Strike {
        strike: Strike,
        until_impact: f32,
        until_done: f32,
        landed: bool,
    },
    /// A defence, a wait or an aid by `fighter`, or what befell it as its turn came,
    /// being shown (seconds left).
    Pause {
        fighter: usize,
        left: f32,
    },
    Over,
}

/// The body a fighter has in the 3D view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Body {
    /// A leader: the map's figure at this index.
    Leader(usize),
    /// A unit: a figure made for the battle (index into [`Fight::troops`]).
    Troop(usize),
    /// A unit whose kind has no model in this build: a card only.
    Missing,
}

/// What lasts on a fighter, as its card shows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Lasts {
    poisoned: Option<Lasting>,
    paralyzed: bool,
    rallied: Option<Lasting>,
    warded: Option<Lasting>,
}

impl Lasts {
    fn of(fighter: &Fighter) -> Self {
        Self {
            poisoned: fighter.poisoned,
            paralyzed: fighter.paralyzed,
            rallied: fighter.rallied,
            warded: fighter.warded,
        }
    }
}

/// A row of the hero's supplies: what it does, the first such supply's index in the
/// hero's supplies, and how many the hero has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct SupplyRow {
    effect: Effect,
    first: usize,
    count: usize,
}

/// The battle in progress.
struct Fight {
    rules: Battle,
    /// Per fighter (the rules' order): its kind, body, portrait and, for a unit, its
    /// index in its leader's squad.
    kinds: Vec<&'static FigureKind>,
    /// Per fighter: its level and experience as the battle began.
    ranks: Vec<Rank>,
    bodies: Vec<Body>,
    portraits: Vec<Option<TextureSetId>>,
    units: Vec<Option<usize>>,
    /// Bodies made for the battle.
    troops: Vec<Figure>,
    /// The leaders' figure indices (player's, enemy's) in the world screen's list;
    /// `None` for a city's garrison, which nobody leads.
    leaders: [Option<usize>; 2],
    /// Where the leaders stood and faced on the map, to put them back.
    home: [(Vec2, f32); 2],
    /// The map's camera, to give back.
    map_camera: IsoCamera,
    /// The map point between the squads.
    middle: Vec2,
    phase: Phase,
    /// Health on the cards: catches up with the rules as each blow lands.
    shown_health: Vec<u32>,
    /// What lasts on each fighter, on the cards: catches up with the rules as a blow
    /// lands, an aid or a defence shows, or what befell fighters as their turns came.
    shown_lasts: Vec<Lasts>,
    /// The player's fighters act on their own.
    auto: bool,
    /// The player's capital's buildings, which open the branches its fighters grow
    /// along (`None` without a capital: every branch open).
    buildings: Option<Buildings>,
    /// Once it is over: what each side took, and what each fighter grows into.
    spoils: Option<(Spoils, Vec<Growth>)>,
    /// The items the enemy's leader wears and carries, which a victory takes.
    trophies: Vec<&'static Item>,
    /// The player's hero's supplies are listed over "Item".
    supplies_open: bool,
    /// The supply chosen from them (an index into the hero's supplies): the cards
    /// outline whom it can be used on.
    chosen: Option<usize>,
}

impl Fight {
    /// The cards' tags catch up with the rules: those of `fighters`, or (`None`)
    /// everyone's. A blow, an aid or a turn's start shows only for whom it touched, as
    /// the rules may already have started the next turn (its poison shows as it pops).
    fn show_lasts(&mut self, fighters: Option<&[usize]>) {
        let all: Vec<usize> = (0..self.shown_lasts.len()).collect();
        for &index in fighters.unwrap_or(&all) {
            if let (Some(shown), Some(fighter)) = (
                self.shown_lasts.get_mut(index),
                self.rules.fighters().get(index),
            ) {
                *shown = Lasts::of(fighter);
            }
        }
    }

    /// What the battle gave, as things stand, and what that makes of each fighter (a
    /// leader never changes kind). [`BattleView::finish`] applies the same.
    fn settle(&self) -> (Spoils, Vec<Growth>) {
        let spoils = self.rules.spoils();
        let growths = (0..self.kinds.len())
            .map(|index| {
                let points = self.rules.experience_of(&spoils, index);
                let mut rank = self.ranks[index];
                let branches = if self.units[index].is_none() {
                    Branches::Hero
                } else {
                    self.branches(self.rules.fighters()[index].side)
                };
                experience::gain(self.kinds[index], &mut rank, points, branches).1
            })
            .collect();
        (spoils, growths)
    }

    /// The branches the units of `side` grow along: the player's those its capital
    /// opened, the enemies' every one (they have no capital yet).
    fn branches(&self, side: Side) -> Branches<'_> {
        match side {
            Side::Player => Branches::of(self.buildings.as_ref()),
            Side::Enemy => Branches::Open,
        }
    }

    fn body<'a>(&'a self, figures: &'a [Figure], fighter: usize) -> Option<&'a Figure> {
        match self.bodies.get(fighter)? {
            Body::Leader(index) => figures.get(*index),
            Body::Troop(index) => self.troops.get(*index),
            Body::Missing => None,
        }
    }

    fn body_mut<'a>(
        &'a mut self,
        figures: &'a mut [Figure],
        fighter: usize,
    ) -> Option<&'a mut Figure> {
        match self.bodies.get(fighter)? {
            Body::Leader(index) => figures.get_mut(*index),
            Body::Troop(index) => self.troops.get_mut(*index),
            Body::Missing => None,
        }
    }

    /// The fighter whose move it shows: the striker's while a blow is on its way.
    fn active(&self) -> Option<usize> {
        match &self.phase {
            Phase::Over => None,
            Phase::Strike { strike, .. } => Some(strike.attacker),
            Phase::Pause { fighter, .. } => Some(*fighter),
            Phase::Choose | Phase::Thinks(_) => Some(self.rules.current()),
        }
    }

    /// Whom the player may click to strike now (with a scroll, if one is chosen).
    fn targets(&self) -> Vec<usize> {
        match (&self.phase, self.chosen_supply()) {
            (Phase::Choose, Some((supply, effect))) if effect.on_foes() => {
                self.rules.supplied(self.rules.current(), supply)
            }
            (Phase::Choose, Some(_)) => Vec::new(),
            (Phase::Choose, None) => self.rules.targets(self.rules.current()),
            _ => Vec::new(),
        }
    }

    /// Whom the player may click to help now (with a potion, if one is chosen).
    fn aided(&self) -> Vec<usize> {
        match (&self.phase, self.chosen_supply()) {
            (Phase::Choose, Some((supply, effect))) if !effect.on_foes() => {
                self.rules.supplied(self.rules.current(), supply)
            }
            (Phase::Choose, Some(_)) => Vec::new(),
            (Phase::Choose, None) => self.rules.aided(self.rules.current()),
            _ => Vec::new(),
        }
    }

    /// The supply chosen, and what it does.
    fn chosen_supply(&self) -> Option<(usize, Effect)> {
        let supply = self.chosen?;
        let fighter = self.rules.fighters().get(self.rules.current())?;
        Some((supply, *fighter.supplies.get(supply)?))
    }

    /// The supplies the player may use now (on the player's turn, the hero's: no one
    /// else carries any), a row per kind in the order they were first carried.
    fn supply_rows(&self) -> Vec<SupplyRow> {
        let Some(fighter) = self.rules.fighters().get(self.rules.current()) else {
            return Vec::new();
        };
        if !matches!(self.phase, Phase::Choose) || fighter.side != Side::Player {
            return Vec::new();
        }
        let mut rows: Vec<SupplyRow> = Vec::new();
        for (index, &effect) in fighter.supplies.iter().enumerate() {
            match rows.iter_mut().find(|row| row.effect == effect) {
                Some(row) => row.count += 1,
                None => rows.push(SupplyRow {
                    effect,
                    first: index,
                    count: 1,
                }),
            }
        }
        rows.truncate(SUPPLY_ROWS);
        rows
    }

    /// Lists the supplies no more, nor keeps one chosen.
    fn close_supplies(&mut self) {
        self.supplies_open = false;
        self.chosen = None;
    }
}

/// A number or word rising over a fighter's head (`line` 1: under another one).
struct Popup {
    label: LabelId,
    fighter: usize,
    age: f32,
    color: [u8; 4],
    line: f32,
}

/// The battle screen's interface, made once with the world screen and reused for each
/// battle, and the battle in progress, if any.
pub struct BattleView {
    fight: Option<Fight>,
    language: Language,
    round_label: LabelId,
    status_label: LabelId,
    hint_label: LabelId,
    title_label: LabelId,
    summary_labels: [LabelId; SUMMARY_LINES],
    /// The leaders' names over their squads' cards.
    name_labels: [LabelId; 2],
    health_labels: [LabelId; MAX_FIGHTERS],
    /// What lasts on each fighter (poison, paralysis, a war cry).
    tag_labels: [LabelId; MAX_FIGHTERS],
    /// The supplies' rows: each one's name (with how many) and what it does.
    supply_labels: [[LabelId; 2]; SUPPLY_ROWS],
    /// Texts the labels show now (set again only when they change): round, status,
    /// hint, title, the names, the healths, the tags, the summary, then the supplies.
    shown_texts: Vec<String>,
    buttons: [StoneButton; 8],
    /// Labels for popups, used in turn, and texts to give them at the next draw.
    popup_labels: [LabelId; MAX_FIGHTERS],
    next_popup: usize,
    popups: Vec<Popup>,
    pending_popup_texts: Vec<(LabelId, String)>,
    /// The pointer's id (see [`Self::hit_test`]), for lighting the card under it.
    hovered: Option<usize>,
    scale: f32,
    viewport: [f32; 2],
}

impl BattleView {
    pub fn new(renderer: &mut UiRenderer, language: Language) -> Self {
        let centered = TextStyle::CENTERED;
        let bold = TextStyle {
            bold: true,
            align: TextAlign::Center,
        };
        let mut buttons = BUTTON_TEXTS.map(|text| StoneButton::new(renderer, text, true));
        for button in &mut buttons[..TO_MAP] {
            button.size = ORDER_SIZE;
            button.text_size = ORDER_TEXT_SIZE;
        }
        let view = Self {
            fight: None,
            language,
            round_label: renderer.create_label("", bold),
            status_label: renderer.create_label("", centered),
            hint_label: renderer.create_label("", centered),
            title_label: renderer.create_label("", bold),
            summary_labels: [(); SUMMARY_LINES].map(|_| renderer.create_label("", centered)),
            name_labels: [(); 2].map(|_| renderer.create_label("", bold)),
            health_labels: [(); MAX_FIGHTERS].map(|_| renderer.create_label("", centered)),
            tag_labels: [(); MAX_FIGHTERS].map(|_| renderer.create_label("", centered)),
            supply_labels: [(); SUPPLY_ROWS].map(|_| {
                [
                    renderer.create_label(
                        "",
                        TextStyle {
                            bold: true,
                            align: TextAlign::Left,
                        },
                    ),
                    renderer.create_label(
                        "",
                        TextStyle {
                            bold: false,
                            align: TextAlign::Left,
                        },
                    ),
                ]
            }),
            shown_texts: vec![
                String::new();
                6 + 2 * MAX_FIGHTERS + SUMMARY_LINES + 2 * SUPPLY_ROWS
            ],
            buttons,
            popup_labels: [(); MAX_FIGHTERS].map(|_| renderer.create_label("", bold)),
            next_popup: 0,
            popups: Vec::new(),
            pending_popup_texts: Vec::new(),
            hovered: None,
            scale: 1.0,
            viewport: [0.0; 2],
        };
        for button in &view.buttons {
            button.relabel(renderer, language);
        }
        view
    }

    pub fn is_fighting(&self) -> bool {
        self.fight.is_some()
    }

    /// Whether the map's figure at `index` leads one of the squads fighting.
    pub fn is_leader(&self, index: usize) -> bool {
        self.fight
            .as_ref()
            .is_some_and(|fight| fight.leaders.contains(&Some(index)))
    }

    /// Where the ring goes: under the fighter whose move it is (if it has a body), and
    /// whether it is the player's; `None` once the battle is over.
    pub fn active_ring(&self, figures: &[Figure]) -> Option<(Vec2, bool)> {
        let fight = self.fight.as_ref()?;
        let active = fight.active()?;
        let body = fight.body(figures, active)?;
        let side = fight.rules.fighters().get(active)?.side;
        Some((body.position(), side == Side::Player))
    }

    /// The bodies made for the battle, to animate and draw with the map's figures.
    pub fn troops_mut(&mut self) -> &mut [Figure] {
        match &mut self.fight {
            Some(fight) => &mut fight.troops,
            None => &mut [],
        }
    }

    /// Starts the battle of figure `player`'s squad (an index into `figures`) against
    /// `foe`: the leaders step into place, the units they lead (and a garrison's) get
    /// bodies from `models` (those whose kinds have one), and `camera` closes in on
    /// them (the map's view is kept to give back). `portraits` holds the kinds'
    /// pictures; `buildings` are the player's capital's (see [`Branches::of`]).
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        &mut self,
        figures: &mut [Figure],
        player: usize,
        foe: Foe,
        buildings: Option<&Buildings>,
        models: &[Rc<FigureModel>],
        portraits: &[(&'static FigureKind, TextureSetId)],
        camera: &mut IsoCamera,
        relief: &Relief,
        kit: &UiKit,
    ) {
        let enemy = match foe {
            Foe::Figure(enemy) => Some(enemy),
            Foe::Garrison { .. } => None,
        };
        let home_of = |index: usize| {
            let figure = &figures[index];
            (figure.position(), figure.facing())
        };
        // A garrison stands on its city's tile, facing the hero.
        let enemy_home = match foe {
            Foe::Figure(enemy) => home_of(enemy),
            Foe::Garrison { tile, .. } => {
                let at = figure::tile_center(tile);
                let facing = facing_towards(at, figures[player].position()).unwrap_or(START_YAW);
                (at, facing)
            }
        };
        let home = [home_of(player), enemy_home];
        let middle = (home[0].0 + home[1].0) / 2.0;
        let mut fighters = Vec::new();
        let mut kinds = Vec::new();
        let mut ranks = Vec::new();
        let mut bodies = Vec::new();
        let mut units = Vec::new();
        let mut troops = Vec::new();
        for (side, leader) in [(Side::Player, Some(player)), (Side::Enemy, enemy)] {
            // The side's units, the skills that strengthen them, the armor its city
            // lends them, and where their bodies come from.
            let (squad_units, side_skills, guard, tile, owned): (&[Unit], &[Skill], u32, _, _) =
                match (leader, foe) {
                    (Some(leader), _) => {
                        let figure = &figures[leader];
                        // The hero's skills strengthen it and its squad, its items it.
                        fighters.push(figure.fighter(side));
                        kinds.push(figure.kind());
                        ranks.push(figure.rank);
                        bodies.push(Body::Leader(leader));
                        units.push(None);
                        let skills: &[Skill] = &figure.skills;
                        (
                            figure.squad.units(),
                            skills,
                            0,
                            figure.tile(),
                            figure.player,
                        )
                    }
                    (
                        None,
                        Foe::Garrison {
                            garrison,
                            tile,
                            guard,
                        },
                    ) => (garrison.units(), &[], guard, tile, false),
                    (None, Foe::Figure(_)) => continue,
                };
            for (index, unit) in squad_units.iter().enumerate() {
                if fighters.len() >= MAX_FIGHTERS {
                    break;
                }
                let mut fighter =
                    Fighter::of(unit.kind, unit.rank.level, side, unit.cell(), unit.health);
                skills::strengthen(&mut fighter, side_skills, false);
                if guard > 0 {
                    fighter.armor = (fighter.armor + guard).min(MOST_GUARDED_ARMOR);
                }
                fighters.push(fighter);
                kinds.push(unit.kind);
                ranks.push(unit.rank);
                units.push(Some(index));
                let model = models
                    .iter()
                    .find(|model| std::ptr::eq(model.kind(), unit.kind));
                bodies.push(match model {
                    Some(model) => {
                        let body = Figure::new(Rc::clone(model), tile, owned);
                        troops.push(body);
                        Body::Troop(troops.len() - 1)
                    }
                    None => Body::Missing,
                });
            }
        }
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(1, |time| time.as_nanos() as u64);
        let mut rules = Battle::new(fighters, seed);
        rules.set_boons(Side::Player, skills::boons(&figures[player].skills));
        let enemy_boons = enemy.map_or_else(Boons::default, |enemy| {
            skills::boons(&figures[enemy].skills)
        });
        rules.set_boons(Side::Enemy, enemy_boons);
        let portraits = kinds
            .iter()
            .map(|kind| {
                portraits
                    .iter()
                    .find(|(known, _)| std::ptr::eq(*known, *kind))
                    .map(|(_, texture)| *texture)
            })
            .collect();
        let shown_health = rules.fighters().iter().map(|f| f.health).collect();
        let shown_lasts = rules.fighters().iter().map(Lasts::of).collect();
        let mut fight = Fight {
            rules,
            kinds,
            ranks,
            bodies,
            portraits,
            units,
            troops,
            leaders: [Some(player), enemy],
            home,
            map_camera: *camera,
            middle,
            phase: Phase::Choose,
            shown_health,
            shown_lasts,
            auto: false,
            buildings: buildings.cloned(),
            spoils: None,
            trophies: enemy.map_or_else(Vec::new, |enemy| {
                let gear = &figures[enemy].gear;
                let worn = gear.worn().iter().flatten();
                worn.chain(gear.bag()).copied().collect()
            }),
            supplies_open: false,
            chosen: None,
        };
        // Everyone steps into the formation, facing the other squad.
        for index in 0..fight.rules.fighters().len() {
            let fighter = &fight.rules.fighters()[index];
            let (side, cell, large) = (fighter.side, fighter.cell, fighter.large);
            let spot = formation_spot(middle, side, cell, large);
            let facing = facing_towards(spot, spot + towards_enemy(side)).unwrap_or(START_YAW);
            if let Some(body) = fight.body_mut(figures, index) {
                body.place(spot, facing);
            }
        }
        self.popups.clear();
        for button in &mut self.buttons {
            button.reset_animation();
        }
        tracing::info!(
            player,
            enemy,
            garrison = enemy.is_none(),
            fighters = fight.rules.fighters().len(),
            bodies = fight.troops.len(),
            "battle started"
        );
        self.fight = Some(fight);
        self.frame_camera(camera, relief);
        self.layout(self.scale, self.viewport, kit);
        self.next_turn(figures);
    }

    /// Points `camera` at the battle (after a resize too).
    pub fn frame_camera(&self, camera: &mut IsoCamera, relief: &Relief) {
        let Some(fight) = &self.fight else {
            return;
        };
        let middle = Vec3::new(
            fight.middle.x,
            relief.height(fight.middle.x, fight.middle.y),
            fight.middle.y,
        );
        *camera = battle_camera(*camera, middle, self.scale);
    }

    /// Ends the battle: the leaders go back where they stood on the map, they and their
    /// units with the health they have left (the units that fell leave their squads; a
    /// leader that fell while its squad held gets back up with 1 health) and the
    /// experience they gained (growing heals them whole; a leader's level widens its
    /// leadership), and `camera` gets the map's view back. `garrison` is the city's the
    /// battle was against, if it was: its units come out the same way. Returns the
    /// figure whose whole squad fell, if one did, for the caller to take off the map,
    /// whether the garrison fell, and the gold the player took; `None` if no battle was
    /// on.
    pub fn finish(
        &mut self,
        figures: &mut [Figure],
        camera: &mut IsoCamera,
        garrison: Option<&mut Garrison>,
    ) -> Option<BattleEnd> {
        let mut garrison = garrison;
        let fight = self.fight.take()?;
        let viewport = camera.viewport();
        *camera = fight.map_camera;
        camera.set_viewport(viewport);
        let spoils = fight.rules.spoils();
        let mut end = BattleEnd {
            fallen: None,
            garrison_fell: false,
            gold: spoils.gold,
        };
        let points = |at: usize| fight.rules.experience_of(&spoils, at);
        for (slot, side) in [Side::Player, Side::Enemy].into_iter().enumerate() {
            // This side's fighters: their index in the rules, and in the squad for units.
            let ours: Vec<(usize, &Fighter, Option<usize>)> = fight
                .rules
                .fighters()
                .iter()
                .zip(&fight.units)
                .enumerate()
                .filter(|(_, (fighter, _))| fighter.side == side)
                .map(|(at, (fighter, unit))| (at, fighter, *unit))
                .collect();
            let Some(index) = fight.leaders[slot] else {
                // A city's garrison: its units come out as a squad's do.
                if let Some(garrison) = garrison.take() {
                    end.garrison_fell = !ours.iter().any(|(_, fighter, _)| fighter.is_standing());
                    let results: Vec<(u32, u32)> = ours
                        .iter()
                        .map(|&(at, fighter, _)| (fighter.health, points(at)))
                        .collect();
                    garrison.after_battle(&results, fight.branches(side));
                }
                continue;
            };
            let figure = &mut figures[index];
            let (position, facing) = fight.home[slot];
            if !ours.iter().any(|(_, fighter, _)| fighter.is_standing()) {
                figure.health = 0;
                end.fallen = Some(index);
                continue;
            }
            figure.health = 1;
            if let Some(&(at, fighter, _)) = ours.iter().find(|(_, _, unit)| unit.is_none()) {
                figure.health = fighter.health.max(1);
                let before = figure.rank.level;
                let (_, growth) =
                    experience::gain(figure.kind(), &mut figure.rank, points(at), Branches::Hero);
                if growth.grew() {
                    figure.health = figure.max_health();
                    figure.squad.set_leader_level(figure.rank.level);
                    // Each level gained lets the hero learn a skill (chosen on the map).
                    let gained = figure.rank.level.saturating_sub(before);
                    figure.skill_picks = figure.skill_picks.saturating_add(gained);
                }
            }
            let results: Vec<(u32, u32)> = ours
                .iter()
                .filter(|(_, _, unit)| unit.is_some())
                .map(|&(at, fighter, _)| (fighter.health, points(at)))
                .collect();
            let grew = figure
                .squad
                .after_battle(&results, fight.branches(side))
                .into_iter()
                .filter(|growth| growth.grew())
                .count();
            tracing::info!(
                ?side,
                experience = spoils.experience_for(side),
                level = figure.rank.level,
                units_grew = grew,
                "experience shared"
            );
            figure.rise();
            figure.place(position, facing);
        }
        // The items of the leader whose whole squad fell go to the winner's (a garrison
        // that wins takes none: they are lost).
        if let Some(fallen) = end.fallen {
            let items = figures[fallen].gear.take_all();
            let winner = fight
                .leaders
                .into_iter()
                .flatten()
                .find(|&leader| leader != fallen && figures[leader].health > 0);
            if let Some(winner) = winner {
                tracing::info!(items = items.len(), "trophies taken");
                figures[winner].take_trophies(items);
            }
        }
        self.popups.clear();
        tracing::info!(
            outcome = ?fight.rules.outcome(),
            rounds = fight.rules.round(),
            gold = spoils.gold,
            "battle over"
        );
        Some(end)
    }

    pub fn layout(&mut self, scale: f32, viewport: [f32; 2], kit: &UiKit) {
        self.scale = scale;
        self.viewport = viewport;
        let width = viewport[0] / scale.max(1e-3);
        let height = viewport[1] / scale.max(1e-3);
        for (index, button) in self.buttons[..TO_MAP].iter_mut().enumerate() {
            let x = order_left(index);
            let y = height - ORDER_MARGIN - ORDER_SIZE[1];
            button.place(
                widgets::scaled(scale, x, y, ORDER_SIZE[0], ORDER_SIZE[1]),
                &kit.button,
            );
        }
        let [w, h] = STONE_BUTTON_SIZE;
        self.buttons[TO_MAP].place(
            widgets::scaled(scale, (width - w) / 2.0, height * 0.5 + BELOW_SUMMARY, w, h),
            &kit.button,
        );
    }

    /// The buttons shown, and the cards of the fighters the player may strike or help:
    /// the orders while the battle goes on, the way back once it is over.
    pub fn hit_test(&self, x: f32, y: f32, kit: &UiKit) -> Hit {
        let Some(fight) = &self.fight else {
            return Hit::Nothing;
        };
        let mut targets: Vec<HitTarget> = Vec::new();
        if matches!(fight.phase, Phase::Over) {
            targets.push(self.buttons[TO_MAP].hit_target(BUTTON_BASE + TO_MAP, &kit.button));
        } else {
            for index in self.shown_orders(fight) {
                let mut target = self.buttons[index].hit_target(BUTTON_BASE + index, &kit.button);
                target.interactive &= self.order_enabled(fight, index);
                targets.push(target);
            }
            if fight.supplies_open {
                for (row, supply) in fight.supply_rows().into_iter().enumerate() {
                    let reached = fight.rules.supplied(fight.rules.current(), supply.first);
                    targets.push(HitTarget {
                        id: SUPPLY_BASE + row,
                        shape: HitShape::Rectangle(self.supply_rect(row)),
                        interactive: !reached.is_empty(),
                    });
                }
            }
            for target in fight.targets().into_iter().chain(fight.aided()) {
                let fighter = &fight.rules.fighters()[target];
                targets.push(HitTarget {
                    id: CARD_BASE + target,
                    shape: HitShape::Rectangle(self.card_rect(
                        fighter.side,
                        fighter.cell,
                        fighter.large,
                    )),
                    interactive: true,
                });
            }
        }
        topmost_hit(targets, x, y)
    }

    /// The order buttons on screen: "Auto-battle" or "Manual", whichever applies.
    fn shown_orders(&self, fight: &Fight) -> [usize; 6] {
        ORDER_PLACES.map(|index| match index {
            AUTO if fight.auto => MANUAL,
            index => index,
        })
    }

    /// Whether an order button works now.
    fn order_enabled(&self, fight: &Fight, index: usize) -> bool {
        let choosing = matches!(fight.phase, Phase::Choose);
        match index {
            ATTACK => choosing && !fight.rules.targets(fight.rules.current()).is_empty(),
            ITEM => !fight.supply_rows().is_empty(),
            DEFEND | RETREAT => choosing,
            WAIT => choosing && fight.rules.can_wait(),
            AUTO | MANUAL => true,
            _ => false,
        }
    }

    /// A button or card was clicked (`id` from [`Self::hit_test`]).
    pub fn click(&mut self, id: usize, figures: &mut [Figure]) -> Option<BattleEvent> {
        let fight = self.fight.as_mut()?;
        if let Some(row) = id.checked_sub(SUPPLY_BASE) {
            // A click on the chosen one puts it back.
            if let Some(supply) = fight.supply_rows().get(row) {
                fight.chosen = match fight.chosen {
                    Some(chosen) if chosen == supply.first => None,
                    _ => Some(supply.first),
                };
            }
            return None;
        }
        if let Some(target) = id.checked_sub(CARD_BASE) {
            if let Some((supply, _)) = fight.chosen_supply() {
                if fight.targets().contains(&target) || fight.aided().contains(&target) {
                    self.act(Order::Use { supply, target }, figures);
                }
            } else if fight.targets().contains(&target) {
                self.act(Order::Attack(target), figures);
            } else if fight.aided().contains(&target) {
                self.act(Order::Aid(target), figures);
            }
            return None;
        }
        let choosing = matches!(fight.phase, Phase::Choose);
        match id.checked_sub(BUTTON_BASE)? {
            ITEM if choosing => {
                if fight.supplies_open {
                    fight.close_supplies();
                } else {
                    fight.supplies_open = !fight.supply_rows().is_empty();
                }
                None
            }
            ATTACK if choosing => {
                if let Some(target) = fight.rules.best_target() {
                    self.act(Order::Attack(target), figures);
                }
                None
            }
            DEFEND if choosing => {
                self.act(Order::Defend, figures);
                None
            }
            WAIT if choosing => {
                self.act(Order::Wait, figures);
                None
            }
            RETREAT if choosing => fight.rules.retreat().then_some(BattleEvent::Leave),
            AUTO if !fight.auto => {
                fight.auto = true;
                fight.close_supplies();
                tracing::info!("auto-battle on");
                if choosing {
                    fight.phase = Phase::Thinks(THINK_PAUSE);
                }
                None
            }
            MANUAL if fight.auto => {
                fight.auto = false;
                tracing::info!("auto-battle off");
                // A fighter of the player's about to act on its own waits for orders.
                if matches!(fight.phase, Phase::Thinks(_)) && fight.rules.turn() == Side::Player {
                    fight.phase = Phase::Choose;
                }
                None
            }
            TO_MAP if matches!(fight.phase, Phase::Over) => Some(BattleEvent::Leave),
            _ => None,
        }
    }

    /// Esc: closes the list of the hero's supplies; false if it was not open.
    pub fn close_supplies(&mut self) -> bool {
        match self.fight.as_mut() {
            Some(fight) if fight.supplies_open => {
                fight.close_supplies();
                true
            }
            _ => false,
        }
    }

    /// Enter / Space: back to the map once it is over.
    pub fn activate(&mut self) -> Option<BattleEvent> {
        let fight = self.fight.as_ref()?;
        matches!(fight.phase, Phase::Over).then_some(BattleEvent::Leave)
    }

    /// The fighter whose turn it is carries out `order`.
    fn act(&mut self, order: Order, figures: &mut [Figure]) {
        let Some(fight) = self.fight.as_mut() else {
            return;
        };
        fight.close_supplies();
        let fighter = fight.rules.current();
        match order {
            Order::Attack(target) => {
                if let Some(strike) = fight.rules.attack(target) {
                    self.start_strike(strike, figures);
                }
            }
            Order::Aid(target) => {
                if let Some(help) = fight.rules.aid(target) {
                    fight.phase = Phase::Pause {
                        fighter,
                        left: AID_PAUSE,
                    };
                    self.show_help(&help);
                }
            }
            Order::Defend => {
                if fight.rules.defend() {
                    fight.phase = Phase::Pause {
                        fighter,
                        left: DEFEND_PAUSE,
                    };
                    self.popup(fighter, self.language.tr(DEFENDING), POPUP_DEFEND, 0.0);
                }
            }
            Order::Wait => {
                if fight.rules.wait() {
                    fight.phase = Phase::Pause {
                        fighter,
                        left: WAIT_PAUSE,
                    };
                    self.popup(fighter, self.language.tr(WAITING), POPUP_WAIT, 0.0);
                }
            }
            Order::Use { supply, target } => {
                if let Some(usage) = fight.rules.use_supply(supply, target) {
                    self.show_usage(usage, figures);
                }
            }
        }
    }

    /// A supply was used up: it leaves its hero's bag (and the trophies, for the
    /// enemy's), its name shows over the hero's head, a scroll strikes as a blow does
    /// and a potion shows what it gave over its fighter's head and on its card.
    fn show_usage(&mut self, usage: Usage, figures: &mut [Figure]) {
        let Some(fight) = self.fight.as_mut() else {
            return;
        };
        let user = usage.user;
        if let Some(hero) = fight.body_mut(figures, user) {
            hero.gear.use_up(usage.effect);
        }
        if fight.rules.fighters()[user].side == Side::Enemy {
            let used = Use::Supply(usage.effect);
            if let Some(at) = fight.trophies.iter().position(|item| item.kind == used) {
                fight.trophies.remove(at);
            }
        }
        tracing::info!(user, effect = ?usage.effect, "supply used");
        let name = items::supplying(usage.effect).map_or("", |item| item.name);
        let name = self.language.tr(name);
        if !usage.hits.is_empty() {
            self.popup(user, name, POPUP_ITEM, 0.0);
            self.start_strike(
                Strike {
                    attacker: user,
                    hits: usage.hits,
                },
                figures,
            );
            return;
        }
        let Some((target, healed)) = usage.helped else {
            return;
        };
        let Some(fight) = self.fight.as_mut() else {
            return;
        };
        fight.phase = Phase::Pause {
            fighter: user,
            left: AID_PAUSE,
        };
        // What it gave, not the rules' health: poison may already have taken more as
        // the next turn came, which shows when the turn passes.
        let whole = fight.rules.fighters()[target].max_health;
        if let Some(shown) = fight.shown_health.get_mut(target) {
            *shown = shown.saturating_add(healed).min(whole);
        }
        fight.show_lasts(Some(&[user, target]));
        self.popup(user, name, POPUP_ITEM, 0.0);
        let (text, color) = match usage.effect {
            Effect::Heal(_) => (format!("+{healed}"), POPUP_HEAL),
            Effect::Cleanse => (self.language.tr(CURED).to_owned(), POPUP_HEAL),
            Effect::Might(lasting) => (format!("+{}%", lasting.amount), POPUP_RALLY),
            Effect::Ward(lasting) => (
                format!("{} {}%", self.language.tr(WARD_TAG), lasting.amount),
                POPUP_DEFEND,
            ),
            Effect::Fire(_) | Effect::Storm(_) | Effect::Bind => return,
        };
        let line = if target == user { 1.0 } else { 0.0 };
        self.popup(target, &text, color, line);
    }

    fn start_strike(&mut self, strike: Strike, figures: &mut [Figure]) {
        let Some(fight) = self.fight.as_mut() else {
            return;
        };
        // The attacker turns to its target as it swings (to the middle of the squad
        // for a spell).
        let targets: Vec<Vec2> = strike
            .hits
            .iter()
            .filter_map(|hit| fight.body(figures, hit.target).map(Figure::position))
            .collect();
        let (until_impact, until_done) = match fight.body_mut(figures, strike.attacker) {
            Some(body) => {
                if !targets.is_empty() {
                    let aim = targets.iter().copied().sum::<Vec2>() / targets.len() as f32;
                    if let Some(facing) = facing_towards(body.position(), aim) {
                        body.place(body.position(), facing);
                    }
                }
                body.strike().unwrap_or(PLAIN_STRIKE)
            }
            None => PLAIN_STRIKE,
        };
        fight.phase = Phase::Strike {
            strike,
            until_impact,
            until_done,
            landed: false,
        };
    }

    pub fn update(
        &mut self,
        dt: f32,
        figures: &mut [Figure],
        hovered: Option<usize>,
        pressed: Option<usize>,
    ) {
        self.hovered = hovered;
        for (index, button) in self.buttons.iter_mut().enumerate() {
            let id = Some(BUTTON_BASE + index);
            button.animate(hovered == id, pressed == id, dt);
        }
        self.popups.retain_mut(|popup| {
            popup.age += dt.max(0.0);
            popup.age < POPUP_LIFE
        });
        let Some(fight) = self.fight.as_mut() else {
            return;
        };
        for troop in &mut fight.troops {
            troop.update(dt);
        }
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let mut lands = None;
        let mut passes = false;
        let mut decides = false;
        match &mut fight.phase {
            Phase::Choose | Phase::Over => {}
            Phase::Thinks(left) => {
                *left -= dt;
                decides = *left <= 0.0;
            }
            Phase::Pause { left, .. } => {
                *left -= dt;
                passes = *left <= 0.0;
            }
            Phase::Strike {
                strike,
                until_impact,
                until_done,
                landed,
            } => {
                *until_impact -= dt;
                *until_done -= dt;
                if !*landed && *until_impact <= 0.0 {
                    *landed = true;
                    lands = Some(strike.clone());
                }
                passes = *landed && *until_done <= 0.0;
            }
        }
        if decides {
            let order = fight.rules.choose();
            self.act(order, figures);
        }
        if let Some(strike) = lands {
            self.land(&strike, figures);
        }
        if passes {
            self.next_turn(figures);
        }
    }

    /// The blow lands: each target flinches (or falls), its card and a number show it.
    fn land(&mut self, strike: &Strike, figures: &mut [Figure]) {
        let Some(fight) = self.fight.as_mut() else {
            return;
        };
        let mut lies_still: f32 = 0.0;
        for hit in &strike.hits {
            if let Some(body) = fight.body_mut(figures, hit.target) {
                if hit.fatal {
                    lies_still = lies_still.max(body.fall());
                } else {
                    body.flinch();
                }
            }
            // Not the rules' health: poison may already have taken more as the
            // struck one's turn came, which shows when the turn passes.
            if let Some(shown) = fight.shown_health.get_mut(hit.target) {
                *shown = shown.saturating_sub(hit.damage);
            }
        }
        let touched: Vec<usize> = std::iter::once(strike.attacker)
            .chain(strike.hits.iter().map(|hit| hit.target))
            .collect();
        fight.show_lasts(Some(&touched));
        // The outcome (or the next turn) waits for the falls to mostly play.
        if let Phase::Strike { until_done, .. } = &mut fight.phase {
            *until_done = until_done.max(lies_still * FALL_SHOWN);
        }
        for hit in &strike.hits {
            // A binding does no damage: only its paralysis shows.
            let harmless = hit.damage == 0 && hit.affliction.is_some();
            if !harmless {
                let text = format!("-{}", hit.damage);
                self.popup(hit.target, &text, POPUP_DAMAGE, 0.0);
            }
            let line = if harmless { 0.0 } else { 1.0 };
            match hit.affliction {
                Some(Affliction::Poison { .. }) => {
                    self.popup(hit.target, self.language.tr(POISONED), POPUP_POISON, line);
                }
                Some(Affliction::Paralysis { .. }) => {
                    self.popup(
                        hit.target,
                        self.language.tr(PARALYZED),
                        POPUP_PARALYSIS,
                        line,
                    );
                }
                None => {}
            }
        }
    }

    /// A heal shows the health it gave over the healed one's head and on its card; a
    /// war cry, a cry over the crier's and the strength it gives on the cards.
    fn show_help(&mut self, help: &Help) {
        let Some(fight) = self.fight.as_mut() else {
            return;
        };
        // What it gave, as for a potion (see `show_usage`).
        for &(index, healed) in &help.helped {
            let whole = fight.rules.fighters()[index].max_health;
            if let Some(shown) = fight.shown_health.get_mut(index) {
                *shown = shown.saturating_add(healed).min(whole);
            }
        }
        let touched: Vec<usize> = std::iter::once(help.helper)
            .chain(help.helped.iter().map(|&(index, _)| index))
            .collect();
        fight.show_lasts(Some(&touched));
        match help.aid {
            Aid::Heal(_) => {
                for &(index, healed) in &help.helped {
                    self.popup(index, &format!("+{healed}"), POPUP_HEAL, 0.0);
                }
            }
            // The cards tag who it strengthened: a word over each head would crowd
            // the cry's.
            Aid::WarCry { .. } => {
                self.popup(help.helper, self.language.tr(WAR_CRY), POPUP_RALLY, 0.0);
            }
        }
    }

    /// What befell fighters as their turns came: poison's damage (or a fall) and lost
    /// turns, over their heads and on their cards. Returns how long to show it, and
    /// whose it is (the last one's); `None` if nothing did.
    fn show_ticks(&mut self, figures: &mut [Figure]) -> Option<(usize, f32)> {
        let fight = self.fight.as_mut()?;
        let ticks = fight.rules.take_ticks();
        let mut shown = None;
        let mut lies_still: f32 = 0.0;
        let mut popups = Vec::new();
        for tick in &ticks {
            match *tick {
                Tick::Poison {
                    fighter,
                    damage,
                    fatal,
                } => {
                    if let Some(health) = fight.shown_health.get_mut(fighter) {
                        *health = health.saturating_sub(damage);
                    }
                    if let Some(body) = fight.body_mut(figures, fighter) {
                        if fatal {
                            lies_still = lies_still.max(body.fall());
                        } else {
                            body.flinch();
                        }
                    }
                    popups.push((fighter, format!("-{damage}"), POPUP_POISON));
                    shown = Some(fighter);
                }
                Tick::Paralyzed(fighter) => {
                    let text = self.language.tr(LOSES_TURN).to_owned();
                    popups.push((fighter, text, POPUP_PARALYSIS));
                    shown = Some(fighter);
                }
            }
        }
        let touched: Vec<usize> = ticks
            .iter()
            .map(|tick| match *tick {
                Tick::Poison { fighter, .. } | Tick::Paralyzed(fighter) => fighter,
            })
            .collect();
        fight.show_lasts(Some(&touched));
        for (fighter, text, color) in popups {
            self.popup(fighter, &text, color, 0.0);
        }
        shown.map(|fighter| (fighter, TICK_PAUSE.max(lies_still * FALL_SHOWN)))
    }

    /// The turn passes: to the player's choice, a fighter acting on its own, or the end;
    /// what befell fighters as their turns came shows first, for a moment.
    fn next_turn(&mut self, figures: &mut [Figure]) {
        if let Some((fighter, left)) = self.show_ticks(figures) {
            if let Some(fight) = self.fight.as_mut() {
                fight.phase = Phase::Pause { fighter, left };
            }
            return;
        }
        let Some(fight) = self.fight.as_mut() else {
            return;
        };
        // Whatever has not shown yet (a defender's war cry wearing off) does now.
        fight.show_lasts(None);
        fight.phase = if fight.rules.outcome().is_some() {
            if fight.spoils.is_none() {
                fight.spoils = Some(fight.settle());
            }
            Phase::Over
        } else if fight.rules.turn() == Side::Player && !fight.auto {
            Phase::Choose
        } else {
            Phase::Thinks(THINK_PAUSE)
        };
    }

    fn popup(&mut self, fighter: usize, text: &str, color: [u8; 4], line: f32) {
        let label = self.popup_labels[self.next_popup];
        self.next_popup = (self.next_popup + 1) % self.popup_labels.len();
        self.popups.retain(|popup| popup.label != label);
        self.pending_popup_texts.push((label, text.to_owned()));
        self.popups.push(Popup {
            label,
            fighter,
            age: 0.0,
            color,
            line,
        });
    }

    /// The supplies' row `row` (from the top) of those listed over "Item".
    fn supply_rect(&self, row: usize) -> Rect {
        let height = self.viewport[1] / self.scale.max(1e-3);
        let count = self
            .fight
            .as_ref()
            .map_or(0, |fight| fight.supply_rows().len());
        let [w, h] = SUPPLY_ROW;
        let bottom = height - ORDER_MARGIN - ORDER_SIZE[1] - ORDER_GAP;
        let top = bottom - count as f32 * (h + SUPPLY_GAP) + SUPPLY_GAP;
        widgets::scaled(
            self.scale,
            order_left(ITEM),
            top + row as f32 * (h + SUPPLY_GAP),
            w,
            h,
        )
    }

    /// The card of a fighter at `cell` of `side`'s squad: the player's grid at the left
    /// edge, the enemy's at the right, front columns towards the middle; a large one
    /// spans its lane.
    fn card_rect(&self, side: Side, cell: Cell, large: bool) -> Rect {
        let width = self.viewport[0] / self.scale.max(1e-3);
        let grid_width = 2.0 * SLOT[0] + SLOT_GAP;
        let left = match side {
            Side::Player => GRID_MARGIN,
            Side::Enemy => width - GRID_MARGIN - grid_width,
        };
        let column = match (side, cell.line) {
            (Side::Player, Line::Back) | (Side::Enemy, Line::Front) => 0.0,
            (Side::Player, Line::Front) | (Side::Enemy, Line::Back) => 1.0,
        };
        let y = GRID_TOP + cell.lane as f32 * (SLOT[1] + SLOT_GAP);
        let (x, w) = if large {
            (left, grid_width)
        } else {
            (left + column * (SLOT[0] + SLOT_GAP), SLOT[0])
        };
        widgets::scaled(self.scale, x, y, w, SLOT[1])
    }

    /// The battle's interface over the 3D view (group layer).
    pub fn draw(
        &mut self,
        renderer: &mut UiRenderer,
        frame: &mut UiFrame,
        kit: &UiKit,
        camera: &IsoCamera,
        relief: &Relief,
        figures: &[Figure],
    ) {
        for (label, text) in self.pending_popup_texts.drain(..) {
            renderer.set_label_text(label, &text);
        }
        let Some(fight) = &self.fight else {
            return;
        };
        let language = self.language;
        let scale = self.scale;
        let width = self.viewport[0] / scale.max(1e-3);
        let height = self.viewport[1] / scale.max(1e-3);
        let at = |x: f32, y: f32, w: f32, h: f32| widgets::scaled(scale, x, y, w, h);
        let text_size = |size: f32| (size * scale).round();
        let fighters = fight.rules.fighters();

        let active = fight.active();
        let status = match active {
            Some(index) => {
                let whose = match fighters[index].side {
                    Side::Player => language.tr(YOUR_TURN),
                    Side::Enemy => language.tr(ENEMY_TURN),
                };
                format!("{whose} · {}", language.tr(fight.kinds[index].name))
            }
            None => String::new(),
        };
        let targets = fight.targets();
        let aided = fight.aided();
        let current = &fighters[fight.rules.current()];
        let supply_rows = fight.supply_rows();
        let hint = match fight.phase {
            Phase::Choose if fight.supplies_open => match fight.chosen_supply() {
                None => language.tr(PICK_SUPPLY),
                Some((_, Effect::Heal(_))) => language.tr(PICK_WOUNDED),
                Some((_, Effect::Cleanse)) => language.tr(PICK_AFFLICTED),
                Some((_, Effect::Might(_) | Effect::Ward(_))) => language.tr(PICK_OWN),
                Some((_, Effect::Storm(_))) => language.tr(PICK_STORM),
                Some((_, Effect::Fire(_) | Effect::Bind)) => language.tr(PICK_ENEMY),
            },
            Phase::Choose if targets.is_empty() && aided.is_empty() => language.tr(NO_TARGET),
            Phase::Choose if !aided.is_empty() => match current.aid {
                Some(Aid::Heal(_)) => language.tr(PICK_HEAL),
                _ => language.tr(PICK_WAR_CRY),
            },
            Phase::Choose if current.reach == Reach::Magic => language.tr(PICK_SPELL),
            Phase::Choose => language.tr(PICK_TARGET),
            Phase::Over => "",
            _ if fight.auto => language.tr(AUTO_ON),
            _ => "",
        };
        let title = match fight.rules.outcome() {
            Some(Outcome::Victory) => language.tr(VICTORY),
            Some(Outcome::Defeat) => language.tr(DEFEAT),
            Some(Outcome::Retreat) | None => "",
        };
        let leader_names = [0, 1].map(|slot| {
            let side = if slot == 0 { Side::Player } else { Side::Enemy };
            fighters
                .iter()
                .zip(&fight.units)
                .position(|(fighter, unit)| fighter.side == side && unit.is_none())
                .map_or_else(
                    // Nobody leads a garrison: its name stands over its cards.
                    || match fight.leaders[slot] {
                        None => language.tr(GARRISON).to_owned(),
                        Some(_) => String::new(),
                    },
                    |index| language.tr(fight.kinds[index].name).to_owned(),
                )
        });
        let mut texts = vec![
            language.round(fight.rules.round()),
            status,
            hint.to_owned(),
            title.to_owned(),
        ];
        texts.extend(leader_names);
        let healths = fighters
            .iter()
            .zip(&fight.shown_health)
            .map(|(fighter, health)| format!("{health}/{}", fighter.max_health));
        texts.extend(
            healths
                .chain(std::iter::repeat(String::new()))
                .take(MAX_FIGHTERS),
        );
        texts.extend(
            fight
                .shown_lasts
                .iter()
                .map(|lasts| tags(lasts, language).0)
                .chain(std::iter::repeat(String::new()))
                .take(MAX_FIGHTERS),
        );
        texts.extend(summary(fight, language));
        for row in 0..SUPPLY_ROWS {
            let shown = supply_rows.get(row).filter(|_| fight.supplies_open);
            match shown.and_then(|row| Some((row, items::supplying(row.effect)?))) {
                Some((row, item)) => {
                    texts.push(language.supply_count(item.name, row.count));
                    texts.push(language.effect(row.effect));
                }
                None => texts.extend([String::new(), String::new()]),
            }
        }
        let labels = [
            self.round_label,
            self.status_label,
            self.hint_label,
            self.title_label,
        ]
        .into_iter()
        .chain(self.name_labels)
        .chain(self.health_labels)
        .chain(self.tag_labels)
        .chain(self.summary_labels)
        .chain(self.supply_labels.into_iter().flatten());
        for ((label, text), shown) in labels.zip(&texts).zip(&mut self.shown_texts) {
            if shown != text {
                renderer.set_label_text(label, text);
                shown.clone_from(text);
            }
        }

        widgets::push_label(
            frame,
            self.round_label,
            at(0.0, 18.0, width, 44.0),
            text_size(30.0),
            palette::TEXT,
            true,
        );
        widgets::push_label(
            frame,
            self.status_label,
            at(0.0, 62.0, width, 32.0),
            text_size(22.0),
            palette::HEADING,
            true,
        );
        widgets::push_label(
            frame,
            self.hint_label,
            at(0.0, 96.0, width, 28.0),
            text_size(18.0),
            palette::TEXT,
            true,
        );

        let grid_width = 2.0 * SLOT[0] + SLOT_GAP;
        let grid_left = [GRID_MARGIN, width - GRID_MARGIN - grid_width];
        for (slot, side) in [Side::Player, Side::Enemy].into_iter().enumerate() {
            widgets::push_label(
                frame,
                self.name_labels[slot],
                at(
                    grid_left[slot] - 20.0,
                    GRID_TOP - 40.0,
                    grid_width + 40.0,
                    32.0,
                ),
                text_size(20.0),
                palette::TEXT,
                true,
            );
            // The empty places first; cards cover the taken ones.
            for cell in Cell::all() {
                let rect = self.card_rect(side, cell, false);
                draw_frame(frame, kit, rect, scale, CARD_EMPTY_BORDER, CARD_EMPTY);
            }
        }
        let hovered_card = self.hovered.and_then(|id| id.checked_sub(CARD_BASE));
        for (index, fighter) in fighters.iter().enumerate() {
            let rect = self.card_rect(fighter.side, fighter.cell, fighter.large);
            let hovered = hovered_card == Some(index);
            let border = if aided.contains(&index) {
                // Before the active one's own: a crier may rally itself.
                if hovered {
                    CARD_AID_HOVER
                } else {
                    CARD_AID_BORDER
                }
            } else if active == Some(index) {
                palette::HEADING
            } else if targets.contains(&index) {
                if hovered {
                    CARD_TARGET_HOVER
                } else {
                    CARD_TARGET_BORDER
                }
            } else {
                match fighter.side {
                    Side::Player => palette::ROW_LINE,
                    Side::Enemy => CARD_ENEMY_BORDER,
                }
            };
            draw_frame(frame, kit, rect, scale, border, CARD_FILL);
            let inset = (3.0 * scale).round();
            let inner = Rect::new(
                rect.x + inset,
                rect.y + inset,
                rect.w - 2.0 * inset,
                rect.h - 2.0 * inset,
            );
            // A portrait keeps its shape: centered in a large one's wide card.
            let picture_width = (inner.h * SLOT[0] / SLOT[1]).min(inner.w).round();
            let picture = Rect::new(
                (inner.x + (inner.w - picture_width) / 2.0).round(),
                inner.y,
                picture_width,
                inner.h,
            );
            match fight.portraits[index] {
                Some(portrait) => push_image(
                    &mut frame.group_sprites,
                    portrait,
                    picture,
                    FULL_UV,
                    SpriteMaterial::PLAIN,
                ),
                None => push_flat(&mut frame.group_sprites, kit, picture, NO_PORTRAIT),
            }
            let band = (HEALTH_BAND * scale).round();
            let bar = (HEALTH_BAR * scale).round().max(1.0);
            let band_rect = Rect::new(inner.x, inner.y + inner.h - band, inner.w, band);
            push_flat(&mut frame.group_sprites, kit, band_rect, [0, 0, 0, 170]);
            let health = fight.shown_health[index];
            let share = if fighter.max_health > 0 {
                health as f32 / fighter.max_health as f32
            } else {
                0.0
            };
            let bar_rect = Rect::new(inner.x, inner.y + inner.h - bar, inner.w, bar);
            push_flat(&mut frame.group_sprites, kit, bar_rect, HEALTH_EMPTY);
            let fill = match fighter.side {
                Side::Player => HEALTH_PLAYER,
                Side::Enemy => HEALTH_ENEMY,
            };
            push_flat(
                &mut frame.group_sprites,
                kit,
                Rect::new(bar_rect.x, bar_rect.y, (bar_rect.w * share).round(), bar),
                fill,
            );
            if health == 0 {
                push_flat(&mut frame.group_sprites, kit, inner, CARD_FALLEN);
            }
            // What lasts ends with the battle: no tags once it is over.
            let (tag_text, tag_color) = tags(&fight.shown_lasts[index], language);
            let over = matches!(fight.phase, Phase::Over);
            if !tag_text.is_empty() && health > 0 && !over {
                let tag_band = Rect::new(inner.x, inner.y, inner.w, (TAG_BAND * scale).round());
                push_flat(&mut frame.group_sprites, kit, tag_band, [0, 0, 0, 190]);
                if let Some(&label) = self.tag_labels.get(index) {
                    widgets::push_label(
                        frame,
                        label,
                        tag_band,
                        text_size(TAG_TEXT_SIZE),
                        tag_color,
                        true,
                    );
                }
            }
            if let Some(&label) = self.health_labels.get(index) {
                widgets::push_label(
                    frame,
                    label,
                    Rect::new(band_rect.x, band_rect.y, band_rect.w, band - bar),
                    text_size(18.0),
                    palette::TEXT,
                    true,
                );
            }
        }

        if matches!(fight.phase, Phase::Over) {
            let [panel_width, above] = SUMMARY_PANEL;
            let panel_height = above + BELOW_SUMMARY + STONE_BUTTON_SIZE[1] + 24.0;
            draw_frame(
                frame,
                kit,
                at(
                    (width - panel_width) / 2.0,
                    height * 0.5 - above,
                    panel_width,
                    panel_height,
                ),
                scale,
                palette::ROW_LINE,
                SUMMARY_FILL,
            );
            widgets::push_label(
                frame,
                self.title_label,
                at(0.0, height * 0.5 - 90.0, width, 84.0),
                text_size(64.0),
                match fight.rules.outcome() {
                    Some(Outcome::Defeat) => DEFEAT_COLOR,
                    _ => palette::HEADING,
                },
                true,
            );
            for (line, label) in self.summary_labels.into_iter().enumerate() {
                let top = height * 0.5 + SUMMARY_TOP + line as f32 * SUMMARY_STEP;
                widgets::push_label(
                    frame,
                    label,
                    at(0.0, top, width, SUMMARY_STEP - 4.0),
                    text_size(SUMMARY_TEXT_SIZE),
                    // Who grew and the items taken (after the gold and the
                    // experience, always there), in gold.
                    if line >= 2 {
                        palette::HEADING
                    } else {
                        palette::TEXT
                    },
                    true,
                );
            }
            self.buttons[TO_MAP].draw(frame, &kit.button, scale);
        } else {
            let shown = self.shown_orders(fight);
            let enabled = shown.map(|index| self.order_enabled(fight, index));
            for (index, enabled) in shown.into_iter().zip(enabled) {
                self.buttons[index].enabled = enabled;
                self.buttons[index].draw(frame, &kit.button, scale);
            }
            if fight.supplies_open {
                let hovered_row = self.hovered.and_then(|id| id.checked_sub(SUPPLY_BASE));
                for (row, supply) in supply_rows.iter().enumerate() {
                    let usable = !fight
                        .rules
                        .supplied(fight.rules.current(), supply.first)
                        .is_empty();
                    let border = if fight.chosen == Some(supply.first) {
                        palette::HEADING
                    } else if usable && hovered_row == Some(row) {
                        SUPPLY_HOVER
                    } else if usable {
                        palette::ROW_LINE
                    } else {
                        CARD_EMPTY_BORDER
                    };
                    let rect = self.supply_rect(row);
                    draw_frame(frame, kit, rect, scale, border, CARD_FILL);
                    let pad = (14.0 * scale).round();
                    let [name, detail] = self.supply_labels[row];
                    let text = if usable {
                        palette::TEXT
                    } else {
                        palette::TEXT_DISABLED
                    };
                    widgets::push_label(
                        frame,
                        name,
                        Rect::new(
                            rect.x + pad,
                            rect.y + 4.0 * scale,
                            rect.w - 2.0 * pad,
                            28.0 * scale,
                        ),
                        text_size(SUPPLY_NAME_SIZE),
                        if usable { palette::HEADING } else { text },
                        true,
                    );
                    widgets::push_label(
                        frame,
                        detail,
                        Rect::new(
                            rect.x + pad,
                            rect.y + 32.0 * scale,
                            rect.w - 2.0 * pad,
                            22.0 * scale,
                        ),
                        text_size(SUPPLY_DETAIL_SIZE),
                        text,
                        true,
                    );
                }
            }
        }

        let Some(fight) = &self.fight else {
            return;
        };
        for popup in &self.popups {
            // Over the fighter's head, or over its card if it has no body.
            let anchor = match fight.body(figures, popup.fighter) {
                Some(body) => camera.point_to_screen(body.above_head(relief)),
                None => {
                    let Some(fighter) = fight.rules.fighters().get(popup.fighter) else {
                        continue;
                    };
                    let rect = self.card_rect(fighter.side, fighter.cell, fighter.large);
                    Vec2::new(rect.x + rect.w / 2.0, rect.y + rect.h / 2.0)
                }
            };
            let progress = (popup.age / POPUP_LIFE).clamp(0.0, 1.0);
            let rise = POPUP_RISE * scale * (1.0 - (1.0 - progress).powi(2));
            let size = text_size(POPUP_TEXT_SIZE);
            let below = popup.line * POPUP_LINE * size;
            let mut color = popup.color;
            // Fully there for the first half, then fading.
            let alpha = (1.0 - (progress - 0.5).max(0.0) * 2.0).clamp(0.0, 1.0);
            color[3] = (f32::from(color[3]) * alpha).round() as u8;
            widgets::push_label(
                frame,
                popup.label,
                Rect::new(
                    anchor.x - 150.0 * scale,
                    anchor.y - rise - size + below,
                    300.0 * scale,
                    size * 1.3,
                ),
                size,
                color,
                true,
            );
        }
    }
}

/// A filled rectangle with a thin border around it.
pub(super) fn draw_frame(
    frame: &mut UiFrame,
    kit: &UiKit,
    rect: Rect,
    scale: f32,
    border: [u8; 4],
    fill: [u8; 4],
) {
    let thickness = (2.0 * scale).round().max(1.0);
    push_flat(
        &mut frame.group_sprites,
        kit,
        Rect::new(
            rect.x - thickness,
            rect.y - thickness,
            rect.w + 2.0 * thickness,
            rect.h + 2.0 * thickness,
        ),
        border,
    );
    push_flat(&mut frame.group_sprites, kit, rect, fill);
}

/// What lasts on a fighter, as its card's tag ("Poison 2 · +25%"), in the colour of the
/// first: poison, paralysis, a war cry.
fn tags(lasts: &Lasts, language: Language) -> (String, [u8; 4]) {
    let mut parts = Vec::new();
    let mut color = None;
    if let Some(poison) = lasts.poisoned {
        parts.push(format!("{} {}", language.tr(POISON_TAG), poison.turns));
        color.get_or_insert(POPUP_POISON);
    }
    if lasts.paralyzed {
        parts.push(language.tr(PARALYSIS_TAG).to_owned());
        color.get_or_insert(POPUP_PARALYSIS);
    }
    if let Some(rally) = lasts.rallied {
        parts.push(format!("+{}%", rally.amount));
        color.get_or_insert(POPUP_RALLY);
    }
    if let Some(ward) = lasts.warded {
        parts.push(format!("{} {}%", language.tr(WARD_TAG), ward.amount));
        color.get_or_insert(POPUP_DEFEND);
    }
    (parts.join(" · "), color.unwrap_or(palette::TEXT))
}

/// The lines under a victory (empty otherwise): the gold taken, the experience each of
/// the player's fighters left standing gained, and who grew into what.
fn summary(fight: &Fight, language: Language) -> [String; SUMMARY_LINES] {
    let (Some((spoils, growths)), Some(Outcome::Victory)) = (&fight.spoils, fight.rules.outcome())
    else {
        return Default::default();
    };
    let fighters = fight.rules.fighters();
    let grew: Vec<String> = growths
        .iter()
        .enumerate()
        .filter(|(index, _)| fighters[*index].side == Side::Player)
        .filter_map(|(index, growth)| {
            let name = language.tr(fight.kinds[index].name);
            match growth {
                Growth::Same => None,
                Growth::Level(level) => Some(language.reached_level(name, *level)),
                Growth::Became(kind) => Some(format!("{name} → {}", language.tr(kind.name))),
                // Its branch waits for a building of the capital.
                Growth::Waits(_) => capital_buildings::opening(fight.kinds[index])
                    .map(|building| language.waits_for(name, language.tr(building.name))),
            }
        })
        .collect();
    let names: Vec<&str> = fight
        .trophies
        .iter()
        .map(|item| language.tr(item.name))
        .collect();
    let mut lines = [
        language.trophies(spoils.gold),
        language.experience_each(spoils.experience_for(Side::Player)),
        grew.join(" · "),
        language.items_taken(&names),
    ]
    .into_iter()
    .filter(|line| !line.is_empty());
    std::array::from_fn(|_| lines.next().unwrap_or_default())
}

/// The screen's right, in map (x, y), for a camera at the start yaw; and towards that
/// camera (the eye looks from (sin, cos) of its yaw, see `IsoCamera::eye_direction_at`).
/// An order button's left edge (reference px): its place from the left.
fn order_left(index: usize) -> f32 {
    let index = if index == MANUAL { AUTO } else { index };
    let place = ORDER_PLACES
        .iter()
        .position(|&order| order == index)
        .unwrap_or(0);
    ORDER_MARGIN + place as f32 * (ORDER_SIZE[0] + ORDER_GAP)
}

fn screen_right() -> Vec2 {
    Vec2::new(START_YAW.cos(), -START_YAW.sin())
}

fn screen_near() -> Vec2 {
    Vec2::new(START_YAW.sin(), START_YAW.cos())
}

/// Which way `side`'s squad faces: the player's to the screen's right.
fn towards_enemy(side: Side) -> Vec2 {
    match side {
        Side::Player => screen_right(),
        Side::Enemy => -screen_right(),
    }
}

/// Where a fighter at `cell` of `side`'s squad stands for a battle about map point
/// `middle`, seen by a camera at the start yaw: the front lines face each other across
/// the middle, the back lines behind them, the top lane farthest from the camera; a
/// large one stands between its lane's two places.
pub fn formation_spot(middle: Vec2, side: Side, cell: Cell, large: bool) -> Vec2 {
    let across = FRONT_GAP / 2.0
        + match (large, cell.line) {
            (true, _) => LINE_GAP / 2.0,
            (false, Line::Front) => 0.0,
            (false, Line::Back) => LINE_GAP,
        };
    let lane = cell.lane as f32 - (LANES as f32 - 1.0) / 2.0;
    middle - towards_enemy(side) * across + screen_near() * lane * LANE_GAP
}

/// `camera` turned to the start yaw and closed in on world point `middle`, which it
/// shows at the battle focus.
fn battle_camera(mut camera: IsoCamera, middle: Vec3, scale: f32) -> IsoCamera {
    camera.set_yaw(START_YAW);
    let viewport = camera.viewport();
    camera.look_at(Vec2::new(middle.x, middle.z));
    camera.zoom_at(viewport / 2.0, BATTLE_ZOOM * scale);
    let focus = viewport * Vec2::from(BATTLE_FOCUS);
    let shown = camera.point_to_screen(middle);
    camera.pan_screen(focus - shown);
    camera
}

#[cfg(test)]
mod tests {
    use super::*;

    fn camera() -> IsoCamera {
        IsoCamera::new(
            Vec2::splat(48.0),
            Vec2::new(1920.0, 1080.0),
            42.0,
            22.0,
            768.0,
        )
    }

    #[test]
    fn squads_face_off_across_the_screen_lanes_from_far_to_near() {
        let middle = Vec2::new(24.0, 25.0);
        let camera = camera();
        let on_screen = |side, cell: &str| {
            let spot = formation_spot(middle, side, Cell::parse(cell).unwrap(), false);
            camera.point_to_screen(Vec3::new(spot.x, 0.0, spot.y))
        };
        let player_front = on_screen(Side::Player, "front middle");
        let player_back = on_screen(Side::Player, "back middle");
        let enemy_front = on_screen(Side::Enemy, "front middle");
        let enemy_back = on_screen(Side::Enemy, "back middle");
        // Left to right: the player's back, its front, the enemy's front, its back.
        assert!(player_back.x < player_front.x);
        assert!(player_front.x < enemy_front.x);
        assert!(enemy_front.x < enemy_back.x);
        assert!((player_front.y - enemy_front.y).abs() < 1e-3);
        // The top lane is farthest, so highest on screen.
        let top = on_screen(Side::Player, "front top");
        let bottom = on_screen(Side::Player, "front bottom");
        assert!(top.y < player_front.y && player_front.y < bottom.y);
        assert!((top.x - bottom.x).abs() < 1e-3);
        // The two squads mirror each other about the middle.
        let [a, b] = [Side::Player, Side::Enemy]
            .map(|side| formation_spot(middle, side, Cell::FRONT_MIDDLE, false));
        assert!(((a + b) / 2.0).abs_diff_eq(middle, 1e-5));
        assert!((a.distance(b) - FRONT_GAP).abs() < 1e-5);
        // A large one stands between its lane's places.
        let front = formation_spot(middle, Side::Enemy, Cell::FRONT_MIDDLE, false);
        let back_cell = Cell::parse("back middle").unwrap();
        let back = formation_spot(middle, Side::Enemy, back_cell, false);
        let large = formation_spot(middle, Side::Enemy, Cell::FRONT_MIDDLE, true);
        assert!(large.abs_diff_eq((front + back) / 2.0, 1e-5));
    }

    #[test]
    fn the_battle_camera_closes_in_on_the_fighters() {
        let middle = Vec3::new(24.0, 1.5, 25.0);
        let mut map_camera = camera();
        map_camera.set_yaw(2.0);
        let close = battle_camera(map_camera, middle, 1.0);
        assert_eq!(close.yaw(), START_YAW);
        assert!((close.zoom() - BATTLE_ZOOM).abs() < 1e-3);
        let shown = close.point_to_screen(middle);
        let focus = Vec2::new(1920.0, 1080.0) * Vec2::from(BATTLE_FOCUS);
        // The camera snaps to whole pixels: up to half a pixel off where the middle was
        // measured, and half again where the camera came to.
        assert!(shown.abs_diff_eq(focus, 1.0), "{shown} vs {focus}");
    }

    #[test]
    fn battle_texts_are_translated() {
        for text in BUTTON_TEXTS.into_iter().chain([
            YOUR_TURN,
            ENEMY_TURN,
            VICTORY,
            DEFEAT,
            DEFENDING,
            WAITING,
            PICK_TARGET,
            PICK_SPELL,
            PICK_HEAL,
            PICK_WAR_CRY,
            WAR_CRY,
            POISONED,
            PARALYZED,
            LOSES_TURN,
            POISON_TAG,
            PARALYSIS_TAG,
            NO_TARGET,
            AUTO_ON,
            PICK_SUPPLY,
            PICK_WOUNDED,
            PICK_AFFLICTED,
            PICK_OWN,
            PICK_ENEMY,
            PICK_STORM,
            CURED,
            WARD_TAG,
        ]) {
            assert!(crate::game::locale::is_translated(text), "{text}");
        }
        assert_eq!(Language::Ukrainian.round(3), "Раунд 3");
        assert_eq!(Language::English.round(3), "Round 3");
        for item in &items::ITEMS {
            if let Use::Supply(effect) = item.kind {
                assert!(
                    !Language::Ukrainian.effect(effect).is_empty(),
                    "{}",
                    item.key
                );
            }
        }
    }

    #[test]
    fn the_orders_and_the_supplies_fit_the_screen() {
        const {
            // Six orders in a row, on the narrowest screen the game lays out (4:3).
            assert!(ORDER_MARGIN + 6.0 * ORDER_SIZE[0] + 5.0 * ORDER_GAP <= 1440.0);
            // Every kind of supply listed over the orders, under the hint.
            let listed = SUPPLY_ROWS as f32 * (SUPPLY_ROW[1] + SUPPLY_GAP);
            assert!(1080.0 - ORDER_MARGIN - ORDER_SIZE[1] - ORDER_GAP - listed > 130.0);
        }
        let kinds = items::ITEMS
            .iter()
            .filter(|item| matches!(item.kind, Use::Supply(_)))
            .count();
        assert!(kinds <= SUPPLY_ROWS, "a row for every kind");
        assert_eq!(order_left(MANUAL), order_left(AUTO));
        assert!(order_left(ITEM) > order_left(WAIT) && order_left(ITEM) < order_left(RETREAT));
    }
}
