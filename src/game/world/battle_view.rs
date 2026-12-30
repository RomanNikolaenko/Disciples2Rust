//! The battle screen: when the player's figure attacks an enemy on the map, the two
//! squads fight in turns on a battlefield of their own (rules in [`super::battle`]).
//!
//! Both squads stand in formation across the battlefield (see [`super::arena`]), the
//! player's at the far left, the enemy's at the near right: front lines in the middle,
//! lanes from the far one (the squad's top) to the near one. The leaders are the map's own
//! figures, stepped into place; the units they lead get bodies for the battle only. A city's garrison
//! fights with nobody leading it (see [`Foe`]). A strike plays the attacker's swing and,
//! as the blow lands, each target's flinch, a damage number over its head and the new
//! health on its card; a fatal blow plays the target's fall instead, and the outcome
//! shows once the last one lies still: after a victory, with the gold taken, the
//! experience each fighter left standing gained and who grew (see
//! [`super::experience`]). Going back to the map applies it all.
//!
//! The window is the owner's mockup of it (see [`super::battle_frame`]). Each side's cards
//! sit in a 2x3 grid at its screen edge, laid out as the squad stands (front columns
//! towards the middle); the round and whose turn it is show in a line at the top. In the
//! bottom corners each side's fighter that matters now looks out of a round frame, its
//! name and health on the plate beside it: whoever acts, is struck or is pointed at (see
//! [`Fight::faced`]). The player's orders (defend, wait, retreat, auto-battle) are
//! medals in the hub between the two plates; the one pointed at says its name over the
//! hub. On a fighter's turn the enemies it can reach are outlined, and their cells of the
//! grid the squads stand on light up: a click on one, on the field or on its card, strikes
//! it (there is no order for it: the owner's word of 2026-12-29). A fighter that can help
//! its own side outlines those it can help too, in green: a click on one heals it, or
//! raises a war cry. Poison, paralysis and war cries show as tags at the foot of the
//! portraits, and words over the fighters' heads as they take hold; what befalls a fighter
//! as its turn comes (poison, a lost turn) shows for a moment before the turn goes on.
//!
//! The potions and scrolls of the player's hero lie in the two sockets beside the face in
//! the player's corner: on the hero's turn one is dragged with the mouse onto whom it is
//! for, a fighter of the player's or (a scroll) an enemy, on the field or on its card (the
//! owner's word of 2026-12-29). The enemy's hero uses its own on its own (see
//! [`Battle::choose`]).
//!
//! UI coordinates are 1920x1080 reference pixels scaled with the UI, anchored to the
//! viewport's edges (cards at the sides, orders at the bottom), so wide windows keep
//! them at the edges.

use std::collections::VecDeque;
use std::rc::Rc;
use std::time::{SystemTime, UNIX_EPOCH};

use glam::{Vec2, Vec3};

use super::arena::{self, Standing};
use super::bag::supply_icon;
use super::battle::{
    Aid, Battle, Boons, Effect, Fighter, Help, Ill, Landing, Lasting, Order, Outcome, Reach, Side,
    Spoils, Strike, Tick, Usage,
};
use super::battle_frame::{self, BattleArt, Held, Layout, SOCKETS};
use super::buildings::{self as capital_buildings, Buildings};
use super::clash::{self, Party};
use super::death::{self, Bones, Dying};
use super::experience::{self, Branches, Growth, Rank};
use super::fighter_window::{About, FighterWindow};
use super::figure::{self, Figure, FigureKind, FigureModel, facing_towards};
use super::items::{self, Item, Use};
use super::skills;
use super::squad::{Cell, Garrison, LANES, Unit};
use super::squad_view::picture_of;
use crate::engine::render::scene_renderer::{SceneFrame, SceneRenderer};
use crate::engine::render::ui_renderer::{
    LabelId, SpriteMaterial, TextAlign, TextStyle, TextureSetId, UiFrame, UiRenderer,
};
use crate::engine::scene::stage_camera::StageCamera;
use crate::engine::ui::geometry::Rect;
use crate::engine::ui::hit::{Hit, HitShape, HitTarget, topmost_hit};
use crate::game::locale::Language;
use crate::game::menus::gothic::{self, Portrait, RoundButton};
use crate::game::menus::pointer::Pointer;
use crate::game::menus::widgets::{
    self, Opening, STONE_BUTTON_SIZE, StoneButton, UiKit, palette, push_flat,
};
use crate::game::settings::quality::EffectsDetail;

/// How many embers fly over the battlefield.
const EMBERS: u32 = 26;
/// A fighter acting on its own waits this long first; a defence or a wait shows this
/// long before the turn passes (seconds).
const THINK_PAUSE: f32 = 0.7;
const DEFEND_PAUSE: f32 = 0.8;
const WAIT_PAUSE: f32 = 0.5;
/// A heal or a war cry, and what befell fighters as their turns came, show this long.
const AID_PAUSE: f32 = 1.0;
const TICK_PAUSE: f32 = 1.0;
/// Between one that leaves the field and the next.
const LEAVE_PAUSE: f32 = 0.5;
/// A strike by a figure that has no swing to play: when it lands and ends (seconds).
const PLAIN_STRIKE: (f32, f32) = (0.25, 0.7);
/// The outcome shows when this share of the last fall has played.
const FALL_SHOWN: f32 = 0.8;
/// Damage numbers rise this far (reference px) over their life (seconds).
const POPUP_RISE: f32 = 80.0;
const POPUP_LIFE: f32 = 1.4;
/// However fast the battle goes, what shows over the fighters has to be read: it passes at
/// most this many times as fast.
const POPUP_FASTEST: f32 = 2.0;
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

/// How a card lights up: whoever's turn it is, whom the player may strike, and
/// whom it may help.
const LIGHT_ACTIVE: [u8; 4] = [240, 225, 110, 255];
const LIGHT_TARGET: [u8; 4] = [216, 40, 30, 255];
const LIGHT_TARGET_HOVER: [u8; 4] = [255, 126, 78, 255];
const LIGHT_AID: [u8; 4] = [66, 168, 74, 255];
const LIGHT_AID_HOVER: [u8; 4] = [160, 240, 140, 255];
/// The band at a portrait's foot that tags what lasts on its fighter, and the text's size;
/// that of a health's number on its card (reference px).
const TAG_BAND: f32 = 22.0;
const TAG_TEXT_SIZE: f32 = 15.0;
const HEALTH_TEXT_SIZE: f32 = 19.0;
/// How large a large creature's bones are, to a man's.
const LARGE_BONES: f32 = 1.45;
/// How wide a fighter's shadow is, a share of its height.
const SHADOW_SHARE: f32 = 0.36;
const DEFEAT_COLOR: [u8; 4] = [224, 72, 58, 255];
/// The text sizes of the two lines on a corner's plate: a name and its health.
const PLATE_TEXT_SIZES: [f32; 2] = [23.0, 20.0];
/// The round and whose turn it is, and the hint under them, at the top (top, height, text
/// size), and the shade they are read against (width, height).
const TURN_ROW: [f32; 3] = [12.0, 30.0, 22.0];
const HINT_ROW: [f32; 3] = [44.0, 24.0, 17.0];
const TOP_SHADE: [f32; 2] = [900.0, 150.0];

/// Over the hub, the name of the order pointed at (how far above the bottom edge its
/// middle is, height, text size).
const ORDER_NAME: [f32; 3] = [battle_frame::HUB_TOP + 22.0, 28.0, 21.0];

/// What is told of the supply pointed at, beside its socket (from the left edge, how wide):
/// its name, what it does, how to use it (how far above the bottom edge each line's middle
/// is, height, text size); and how large one is as it is dragged, to its socket.
const SUPPLY_TOLD: [f32; 2] = [452.0, 520.0];
const SUPPLY_LINES: [[f32; 3]; 3] = [
    [283.0, 28.0, 21.0],
    [258.0, 24.0, 17.0],
    [235.0, 24.0, 17.0],
];
const DRAGGED: f32 = 1.25;
const SUPPLY_LIGHT: [u8; 4] = [240, 190, 90, 120];

/// Button ids, from [`BUTTON_BASE`]: the world screen keeps its own below it. "Auto-
/// battle" and "Manual" share a place: one shows at a time.
pub const BUTTON_BASE: usize = 110;
const DEFEND: usize = 0;
const WAIT: usize = 1;
const RETREAT: usize = 2;
const AUTO: usize = 3;
const MANUAL: usize = 4;
const TO_MAP: usize = 5;
const BUTTON_TEXTS: [&str; 6] = [
    "Defend",
    "Wait",
    "Retreat",
    "Auto-battle",
    "Manual",
    "To the map",
];
/// The orders in the hub's seats: the top one, then against the clock ("Manual" takes
/// "Auto-battle"'s). An attack has none: it is a click on whom to strike.
const ORDER_SEATS: [usize; battle_frame::SEATS.len()] = [DEFEND, RETREAT, AUTO, WAIT];
/// Cards' ids follow the buttons', one per fighter.
const CARD_BASE: usize = BUTTON_BASE + 16;
/// The sockets' ids follow the cards'.
const SOCKET_BASE: usize = CARD_BASE + MAX_FIGHTERS;
/// The window that tells of a fighter takes every click while it is open.
const WINDOW: usize = SOCKET_BASE + SOCKETS.len();
/// One past the battle's last pointer id: the world screen's views above it start here
/// or later.
pub const IDS_END: usize = WINDOW + 1;
/// The most fighters the screen shows: two full squads.
const MAX_FIGHTERS: usize = 2 * 2 * LANES;

/// Texts the battle screen shows (translated, see the test below).
const YOUR_TURN: &str = "Your turn";
const ENEMY_TURN: &str = "Enemy's turn";
const VICTORY: &str = "Victory!";
const DEFEAT: &str = "Defeat";
const RETREATED: &str = "The squad retreated";
const DEFENDING: &str = "Defending";
const WAITING: &str = "Waiting";
const PICK_TARGET: &str = "Click an enemy to attack · right-click anyone to learn of them";
const PICK_SPELL: &str = "Click an enemy: the spell falls on the whole squad";
const PICK_HEAL: &str = "Click an enemy to attack, or a wounded fighter of yours to heal";
const PICK_WAR_CRY: &str = "Click an enemy to attack, or one of yours to raise a war cry";
const PICK_AID: &str = "Click an enemy to attack, or a fighter of yours to help";
const PICK_LAST_AID: &str = "The battle is won: heal your own, or defend to leave it";
const WAR_CRY: &str = "War cry!";
const URGED: &str = "Acts at once";
const RETREATING: &str = "Retreats";
const MISSED: &str = "Miss";
const WARDED_OFF: &str = "No effect";
const LOSES_TURN: &str = "Loses the turn";
const NO_TARGET: &str = "No enemy in reach: defend or wait";
const GIVE_WOUNDED: &str = "Drag it onto a wounded fighter of yours";
const GIVE_AFFLICTED: &str = "Drag it onto a poisoned or paralyzed fighter of yours";
const GIVE_OWN: &str = "Drag it onto a fighter of yours";
const GIVE_ENEMY: &str = "Drag it onto an enemy";
const GIVE_STORM: &str = "Drag it onto an enemy: the storm strikes the whole squad";
const NOT_NEEDED: &str = "No one needs it now";
const HERO_USES: &str = "The hero uses it on its own turn";
const CURED: &str = "Cured";
const WARD_TAG: &str = "Ward";
const ARMOR_TAG: &str = "Protection";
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
    /// The figure whose side lost but got away, and the tile it was beaten from.
    pub beaten: Option<(usize, (usize, usize))>,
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
    /// A city's garrison or the guard of ruins, nobody leading it, standing on its
    /// tile; its defenders gain `guard` armor.
    Garrison {
        garrison: &'a Garrison,
        tile: (usize, usize),
        guard: u32,
    },
}

/// What a city's garrison is called where a battle with it is told.
pub const GARRISON: &str = "Garrison";

/// Lines under the outcome: the gold taken, the experience gained, who grew and the
/// items taken (those with something to tell, from the top); the first one's top below
/// the screen's middle, the step between them and their text size.
const SUMMARY_LINES: usize = 4;
/// What dims the battle under it.
const OUTCOME_SHADE: [u8; 4] = [0, 0, 0, 90];
const SUMMARY_TOP: f32 = 4.0;
const SUMMARY_STEP: f32 = 36.0;
const SUMMARY_TEXT_SIZE: f32 = 22.0;
/// The panel under the outcome, its summary and the way back (reference px wide, from
/// this far above the screen's middle), so that they read over the fighters.
const SUMMARY_PANEL: [f32; 2] = [1040.0, 140.0];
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
    /// It is on its way off the field, or off it by the rules already: its card says so
    /// until it is seen to leave.
    retreating: bool,
    eaten: [(Ill, Option<Lasting>); 3],
    paralyzed: bool,
    petrified: bool,
    rallied: Option<Lasting>,
    weakened: Option<Lasting>,
    slowed: Option<Lasting>,
    shattered: u32,
    warded: Option<Lasting>,
}

impl Lasts {
    fn of(fighter: &Fighter) -> Self {
        Self {
            retreating: fighter.retreating.is_some() || fighter.fled,
            eaten: fighter.eaten(),
            paralyzed: fighter.paralyzed > 0,
            petrified: fighter.petrified > 0,
            rallied: fighter.rallied,
            weakened: fighter.weakened,
            slowed: fighter.slowed,
            shattered: fighter.shattered,
            warded: fighter.warded,
        }
    }
}

/// What is told as `ill` takes hold of a fighter, and its short name for a card's tag.
fn told_ill(ill: Ill) -> [&'static str; 2] {
    match ill {
        Ill::Poison => ["Poisoned", "Poison"],
        Ill::Frostbite => ["Frostbitten", "Frostbite"],
        Ill::Blister => ["Scalded", "Burns"],
        Ill::Paralysis => ["Paralyzed", "Paralysis"],
        Ill::Petrify => ["Petrified", "Stone"],
        Ill::Fear => ["Flees", RETREATING],
        Ill::Weaken => ["Weakened", "Blows"],
        Ill::Slow => ["Slowed", "Slow"],
        Ill::Shatter => ["Armor broken", ARMOR_TAG],
    }
}

/// The colour of a word or a tag about `ill`.
fn ill_color(ill: Ill) -> [u8; 4] {
    if ill.eats() {
        POPUP_POISON
    } else {
        POPUP_PARALYSIS
    }
}

/// The battle in progress.
struct Fight {
    rules: Battle,
    /// Per fighter (the rules' order): its kind, body, portrait and, for a unit, its
    /// index in its leader's squad.
    kinds: Vec<&'static FigureKind>,
    /// Per fighter: the name of its own, which only a leader may have.
    names: Vec<Option<String>>,
    /// Per fighter: its level and experience as the battle began.
    ranks: Vec<Rank>,
    bodies: Vec<Body>,
    portraits: Vec<Option<Portrait>>,
    /// Per fighter: its portrait cut round.
    faces: Vec<Option<TextureSetId>>,
    units: Vec<Option<usize>>,
    /// Bodies made for the battle.
    troops: Vec<Figure>,
    /// The leaders' figure indices (player's, enemy's) in the world screen's list;
    /// `None` for a city's garrison, which nobody leads.
    leaders: [Option<usize>; 2],
    /// Where the leaders stood and faced on the map, to put them back.
    home: [(Vec2, f32); 2],
    /// The map point the leaders' places on the battlefield count from.
    middle: Vec2,
    phase: Phase,
    /// Health on the cards: catches up with the rules as each blow lands.
    shown_health: Vec<u32>,
    /// What lasts on each fighter, on the cards: catches up with the rules as a blow
    /// lands, an aid or a defence shows, or what befell fighters as their turns came.
    shown_lasts: Vec<Lasts>,
    /// Who has been seen leaving the field.
    away: Vec<bool>,
    /// What befell fighters as their turns came and has not shown yet (see [`next_shown`]).
    ticks: VecDeque<Tick>,
    /// The player's fighters act on their own.
    auto: bool,
    /// Per side (player's, enemy's): the buildings of its capital, which open the
    /// branches its fighters grow along (`None` without a capital: every branch open).
    buildings: [Option<Buildings>; 2],
    /// Per side: whether a person plays it, so that its leader carries the trophies it
    /// wins in its bag (the game's wears them).
    carry: [bool; 2],
    /// Once it is over: what each side took, and what each fighter grows into.
    spoils: Option<(Spoils, Vec<Growth>)>,
    /// The items the enemy's leader wears and carries, which a victory takes.
    trophies: Vec<&'static Item>,
    /// What the player's hero took into battle, in the sockets.
    sockets: [Option<Effect>; items::SOCKETS],
    /// The socket whose supply the pointer drags.
    dragged: Option<usize>,
}

impl Fight {
    /// What the fighter `index` is called: by its own name, or by its kind's.
    fn called(&self, index: usize, language: Language) -> &str {
        (self.names[index].as_deref()).unwrap_or_else(|| language.tr(self.kinds[index].name))
    }

    /// The player's hero, whose supplies the sockets hold: the one no unit's place is for.
    fn hero(&self) -> Option<usize> {
        (self.rules.fighters().iter().zip(&self.units))
            .position(|(fighter, unit)| fighter.side == Side::Player && unit.is_none())
    }

    /// The supply in `socket`, unless it is used up: its index among the hero's, and what
    /// it does.
    fn supply(&self, socket: usize) -> Option<(usize, Effect)> {
        let effect = (*self.sockets.get(socket)?)?;
        let hero = self.rules.fighters().get(self.hero()?)?;
        let supply = hero.supplies.iter().position(|&left| left == effect)?;
        Some((supply, effect))
    }

    /// The supply that lies in `socket` for all to see: only the hero has any, so there is
    /// none while its corner shows another fighter (`hovered` as for [`Self::faced`]).
    fn shown_supply(&self, socket: usize, hovered: Option<usize>) -> Option<Effect> {
        let shown = self.faced(Side::Player, hovered);
        let (_, effect) = self.supply(socket)?;
        (shown.is_some() && shown == self.hero()).then_some(effect)
    }

    /// Whether the player's hero may act now.
    fn hero_chooses(&self) -> bool {
        matches!(self.phase, Phase::Choose) && self.hero() == Some(self.rules.current())
    }

    /// Whom the player may give the supply in `socket` now.
    fn takers(&self, socket: usize) -> Vec<usize> {
        match self.supply(socket) {
            Some((supply, _)) if self.hero_chooses() => {
                self.rules.supplied(self.rules.current(), supply)
            }
            _ => Vec::new(),
        }
    }

    /// Whom the supply dragged may be given on `side`; `None` if none is.
    fn takers_on(&self, side: Side) -> Option<Vec<usize>> {
        let mut takers = self.takers(self.dragged?);
        takers.retain(|&index| self.rules.fighters()[index].side == side);
        Some(takers)
    }

    /// What to do with the supply in `socket`, which does `effect`.
    fn how_to_use(&self, socket: usize, effect: Effect) -> &'static str {
        if !self.hero_chooses() {
            return HERO_USES;
        }
        if self.takers(socket).is_empty() {
            return NOT_NEEDED;
        }
        match effect {
            Effect::Heal(_) => GIVE_WOUNDED,
            Effect::Cleanse => GIVE_AFFLICTED,
            Effect::Might(_) | Effect::Ward(_) => GIVE_OWN,
            Effect::Storm(_) => GIVE_STORM,
            Effect::Fire(_) | Effect::Bind => GIVE_ENEMY,
        }
    }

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

    /// The cards of those `healed` show the health each got: not the rules', which poison
    /// may already have lessened as the next turn came (that shows when the turn passes).
    fn show_healed(&mut self, healed: &[(usize, u32)]) {
        for &(index, healed) in healed {
            let whole = self.rules.fighters()[index].max_health;
            if let Some(shown) = self.shown_health.get_mut(index) {
                *shown = shown.saturating_add(healed).min(whole);
            }
        }
    }

    /// What the battle gave, as things stand, and what that makes of each fighter (a
    /// leader never changes kind). [`BattleView::finish`] applies the same.
    fn settle(&self) -> (Spoils, Vec<Growth>) {
        let mut spoils = self.rules.spoils();
        let growths = (0..self.kinds.len())
            .map(|index| {
                let mut rank = self.ranks[index];
                let fighter = &self.rules.fighters()[index];
                let points = spoils.experience_of(index);
                let points = clash::learned(fighter, self.kinds[index], rank, points);
                if let Some(taken) = spoils.experience.get_mut(index) {
                    *taken = points;
                }
                let branches = if self.units[index].is_none() {
                    Branches::Hero
                } else {
                    self.branches(fighter.side)
                };
                experience::gain(self.kinds[index], &mut rank, points, branches).1
            })
            .collect();
        (spoils, growths)
    }

    /// The branches the units of `side` grow along: those its capital opened, every one
    /// for a side with no capital.
    fn branches(&self, side: Side) -> Branches<'_> {
        let slot = match side {
            Side::Player => 0,
            Side::Enemy => 1,
        };
        Branches::of(self.buildings[slot].as_ref())
    }

    /// `fighter` turns to where it should look as it stands: ahead, as its squad does, or
    /// back the way it came, once it retreats.
    fn look_ahead(&mut self, figures: &mut [Figure], fighter: usize) {
        let one = &self.rules.fighters()[fighter];
        // (Its turn may have come in the rules already, and not shown yet.)
        let facing = stance(one.side, one.retreating.is_some() || one.fled);
        if let Some(body) = self.body_mut(figures, fighter) {
            body.turn_to(facing);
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

    /// Whether the card of `fighter` shows it on the field.
    fn stands(&self, fighter: usize) -> bool {
        self.shown_health
            .get(fighter)
            .is_some_and(|&health| health > 0)
            && !self.away.get(fighter).is_some_and(|&away| away)
    }

    /// Where the feet of `body` stand on the battlefield.
    fn feet(&self, body: &Figure) -> Vec3 {
        let at = body.position() - self.middle;
        Vec3::new(at.x, 0.0, at.y)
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

    /// The fighter of `side` that its corner's frame shows: the one acting, the one
    /// pointed at (`hovered`) or being struck, else its leader while it stands, or whoever
    /// does.
    fn faced(&self, side: Side, hovered: Option<usize>) -> Option<usize> {
        let crowd: Vec<Shown> = (self.rules.fighters().iter().zip(&self.units).enumerate())
            .map(|(index, (fighter, unit))| Shown {
                side: fighter.side,
                leads: unit.is_none(),
                stands: self.stands(index),
            })
            .collect();
        let struck = match &self.phase {
            Phase::Strike { strike, .. } => (strike.hits.iter().map(|hit| hit.target))
                .find(|&target| crowd.get(target).is_some_and(|one| one.side == side)),
            _ => None,
        };
        pick_faced(&crowd, side, [self.active(), hovered, struck])
    }

    /// Whom the player may click to strike now, or drop the scroll dragged on.
    fn targets(&self) -> Vec<usize> {
        if let Some(takers) = self.takers_on(Side::Enemy) {
            return takers;
        }
        match self.phase {
            Phase::Choose => self.rules.targets(self.rules.current()),
            _ => Vec::new(),
        }
    }

    /// Whom the player may click to help now, or drop the potion dragged on.
    fn aided(&self) -> Vec<usize> {
        if let Some(takers) = self.takers_on(Side::Player) {
            return takers;
        }
        match self.phase {
            Phase::Choose => self.rules.aided(self.rules.current()),
            _ => Vec::new(),
        }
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
    /// The battlefield's picture, that of its grid's lines, and the seconds its mist and
    /// embers have moved.
    field: TextureSetId,
    line: TextureSetId,
    time: f32,
    art: BattleArt,
    /// What the fallen leave.
    bones: Bones,
    effects: EffectsDetail,
    /// The window that tells of a fighter, and whom it tells of while it is open.
    window: FighterWindow,
    told_of: Option<usize>,
    status_label: LabelId,
    hint_label: LabelId,
    title_label: LabelId,
    summary_labels: [LabelId; SUMMARY_LINES],
    /// How far the panel that tells of the battle's end has opened.
    outcome: Opening,
    /// The name of the order pointed at.
    order_label: LabelId,
    health_labels: [LabelId; MAX_FIGHTERS],
    /// The name and the health on each corner's frame.
    faced_labels: [[LabelId; 2]; 2],
    /// What lasts on each fighter (poison, paralysis, a war cry).
    tag_labels: [LabelId; MAX_FIGHTERS],
    /// What is told of the supply pointed at.
    supply_labels: [LabelId; SUPPLY_LINES.len()],
    /// Texts the labels show now (set again only when they change): the round and whose
    /// turn it is, the hint, the title, the healths, the tags, the summary, the corners' frames,
    /// the order pointed at, then the supply.
    shown_texts: Vec<String>,
    /// The orders, by their ids, and the way back.
    orders: [RoundButton; TO_MAP],
    to_map: StoneButton,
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
    /// `field` is the battlefield's picture ([`arena::PICTURE`]), `line` that of a stroke
    /// ([`super::marks::Marks`]), `art` the window's frame, `bones` what the fallen leave.
    pub fn new(
        renderer: &mut UiRenderer,
        language: Language,
        [field, line]: [TextureSetId; 2],
        art: BattleArt,
        bones: Bones,
        effects: EffectsDetail,
    ) -> Self {
        let centered = TextStyle::CENTERED;
        let bold = TextStyle {
            bold: true,
            align: TextAlign::Center,
        };
        let left = |bold| TextStyle {
            bold,
            align: TextAlign::Left,
        };
        let window = FighterWindow::new(renderer, language);
        let mut label = |style| gothic::label(renderer, "", style);
        let view = Self {
            fight: None,
            language,
            field,
            line,
            time: 0.0,
            art,
            bones,
            effects,
            window,
            told_of: None,
            status_label: label(bold),
            hint_label: label(centered),
            title_label: label(bold),
            summary_labels: [(); SUMMARY_LINES].map(|_| label(centered)),
            outcome: Opening::done(),
            order_label: label(bold),
            health_labels: [(); MAX_FIGHTERS].map(|_| label(bold)),
            faced_labels: [(); 2].map(|_| [label(left(true)), label(left(false))]),
            tag_labels: [(); MAX_FIGHTERS].map(|_| label(centered)),
            supply_labels: [true, false, false].map(|bold| label(left(bold))),
            shown_texts: vec![
                String::new();
                8 + 2 * MAX_FIGHTERS + SUMMARY_LINES + SUPPLY_LINES.len()
            ],
            popup_labels: [(); MAX_FIGHTERS].map(|_| label(bold)),
            // (Their pictures stand in `assets/ui/gothic/orders.webp` in the ids' order.)
            orders: std::array::from_fn(RoundButton::new),
            to_map: StoneButton::new(renderer, BUTTON_TEXTS[TO_MAP], true),
            next_popup: 0,
            popups: Vec::new(),
            pending_popup_texts: Vec::new(),
            hovered: None,
            scale: 1.0,
            viewport: [0.0; 2],
        };
        view.to_map.relabel(renderer, language);
        view
    }

    /// Frees what it has on the GPU.
    pub fn release(&self, scene: &mut SceneRenderer) {
        self.bones.release(scene);
    }

    pub fn is_fighting(&self) -> bool {
        self.fight.is_some()
    }

    /// Starts the battle of figure `player`'s squad (an index into `figures`) against
    /// `foe`: the leaders step into place, the units they lead (and a garrison's) get
    /// bodies from `models` (those whose kinds have one). `portraits` holds the kinds'
    /// pictures and `faces` those cut round; `buildings` are the capital's of each side (`player`'s, the foe's; see
    /// [`Branches::of`]), and `carry` says whether a person plays each side (see
    /// [`Figure::take_trophies`]).
    #[allow(clippy::too_many_arguments)]
    pub fn start(
        &mut self,
        figures: &mut [Figure],
        player: usize,
        foe: Foe,
        buildings: [Option<&Buildings>; 2],
        carry: [bool; 2],
        models: &[Rc<FigureModel>],
        portraits: &[(&'static FigureKind, Portrait)],
        faces: &[(&'static FigureKind, TextureSetId)],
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
                let facing = facing_towards(at, figures[player].position()).unwrap_or(0.0);
                (at, facing)
            }
        };
        let home = [home_of(player), enemy_home];
        let middle = (home[0].0 + home[1].0) / 2.0;
        let mut fighters = Vec::new();
        let mut kinds = Vec::new();
        let mut ranks = Vec::new();
        let mut retreating = Vec::new();
        let mut bodies = Vec::new();
        let mut names = Vec::new();
        let mut units = Vec::new();
        let mut troops = Vec::new();
        for (side, leader) in [(Side::Player, Some(player)), (Side::Enemy, enemy)] {
            // The side's fighters (see `clash::line_up`), the units they come from and
            // where their bodies come from.
            let (party, squad_units, tile, owned): (Party, &[Unit], _, _) = match (leader, foe) {
                (Some(leader), _) => {
                    let figure = &figures[leader];
                    (
                        Party::Hero(figure),
                        figure.squad.units(),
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
                        ..
                    },
                ) => (
                    Party::Garrison { garrison, guard },
                    garrison.units(),
                    tile,
                    false,
                ),
                (None, Foe::Figure(_)) => continue,
            };
            retreating.push((side, party.retreating()));
            for (fighter, unit) in clash::line_up(party, side) {
                if fighters.len() >= MAX_FIGHTERS {
                    break;
                }
                let (kind, rank, body) = match (unit, leader) {
                    // A unit: a body of its own, if its kind has a model.
                    (Some(index), _) => {
                        let unit = &squad_units[index];
                        let model = models
                            .iter()
                            .find(|model| std::ptr::eq(model.kind(), unit.kind));
                        let body = match model {
                            Some(model) => {
                                troops.push(Figure::new(Rc::clone(model), tile, owned));
                                Body::Troop(troops.len() - 1)
                            }
                            None => Body::Missing,
                        };
                        (unit.kind, unit.rank, body)
                    }
                    // The leader: its own body on the map.
                    (None, Some(leader)) => {
                        let figure = &figures[leader];
                        (figure.kind(), figure.rank, Body::Leader(leader))
                    }
                    (None, None) => continue,
                };
                let own = leader.filter(|_| unit.is_none());
                let own = own.and_then(|leader| figures[leader].own_name());
                names.push(own.map(str::to_owned));
                fighters.push(fighter);
                units.push(unit);
                kinds.push(kind);
                ranks.push(rank);
                bodies.push(body);
            }
        }
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(1, |time| time.as_nanos() as u64);
        let mut rules = Battle::new(fighters, seed);
        for (side, retreating) in retreating {
            rules.set_retreating(side, retreating);
        }
        rules.set_boons(Side::Player, skills::boons(&figures[player].skills));
        let enemy_boons = enemy.map_or_else(Boons::default, |enemy| {
            skills::boons(&figures[enemy].skills)
        });
        rules.set_boons(Side::Enemy, enemy_boons);
        let portraits = (kinds.iter().map(|kind| picture_of(portraits, kind))).collect();
        let faces = (kinds.iter().map(|kind| picture_of(faces, kind))).collect();
        let shown_health = rules.fighters().iter().map(|f| f.health).collect();
        let away = vec![false; rules.fighters().len()];
        let shown_lasts = rules.fighters().iter().map(Lasts::of).collect();
        let mut fight = Fight {
            rules,
            kinds,
            names,
            ranks,
            bodies,
            portraits,
            faces,
            units,
            troops,
            leaders: [Some(player), enemy],
            home,
            middle,
            phase: Phase::Choose,
            shown_health,
            shown_lasts,
            away,
            ticks: VecDeque::new(),
            auto: false,
            buildings: buildings.map(|buildings| buildings.cloned()),
            carry,
            spoils: None,
            trophies: enemy.map_or_else(Vec::new, |enemy| {
                let gear = &figures[enemy].gear;
                let worn = gear.worn().iter().flatten();
                worn.chain(gear.bag()).copied().collect()
            }),
            sockets: {
                let supplies = figures[player].gear.supplies();
                std::array::from_fn(|socket| supplies.get(socket).copied())
            },
            dragged: None,
        };
        // Everyone steps into the formation, facing the other squad.
        for index in 0..fight.rules.fighters().len() {
            let fighter = &fight.rules.fighters()[index];
            let (side, cell, large) = (fighter.side, fighter.cell, fighter.large);
            let spot = middle + arena::spot(side, cell, large);
            let facing = stance(side, false);
            if let Some(body) = fight.body_mut(figures, index) {
                body.place(spot, facing);
            }
        }
        self.popups.clear();
        for order in &mut self.orders {
            order.reset_animation();
        }
        self.to_map.reset_animation();
        tracing::info!(
            player,
            enemy,
            garrison = enemy.is_none(),
            fighters = fight.rules.fighters().len(),
            bodies = fight.troops.len(),
            "battle started"
        );
        self.fight = Some(fight);
        self.layout(self.scale, self.viewport, kit);
        self.next_turn(figures);
    }

    /// The battlefield under the interface: its picture, the grid and the shadows on it
    /// (background layer), the fighters (in `scene`, which `texture` shows
    /// through `material`), and the embers over them.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_field(
        &mut self,
        frame: &mut UiFrame,
        scene: &mut SceneFrame,
        kit: &UiKit,
        figures: &mut [Figure],
        texture: TextureSetId,
        material: SpriteMaterial,
    ) {
        let camera = self.camera();
        let art = &kit.gothic;
        let picture = camera.picture();
        let sprites = &mut frame.background;
        widgets::push_image(sprites, self.field, picture, widgets::FULL_UV, material);
        arena::push_mist(sprites, art, picture, self.time, &self.effects);
        arena::push_fires(sprites, art, picture, self.time, &self.effects);
        scene.light = arena::field_light();
        let Some(fight) = &self.fight else {
            return;
        };
        let lights = self.lights(fight);
        // The grid, whose cells light up as their fighters' cards do: those last, over
        // their neighbours' lines.
        let mut cells: Vec<(Vec2, Option<[u8; 4]>)> = [Side::Player, Side::Enemy]
            .into_iter()
            .flat_map(|side| Cell::all().map(|cell| (side, cell)))
            .map(|(side, cell)| {
                let holder = (fight.rules.fighters().iter()).position(|fighter| {
                    fighter.side == side
                        && fighter.cell.lane == cell.lane
                        && (fighter.large || fighter.cell == cell)
                        && fighter.is_standing()
                });
                let light = holder.and_then(|index| lights[index]);
                (arena::spot(side, cell, false), light)
            })
            .collect();
        cells.sort_by_key(|(_, light)| light.is_some());
        for (spot, light) in cells {
            arena::push_cell(
                sprites,
                [kit.white, self.line],
                &camera,
                spot,
                light,
                self.scale,
            );
        }
        let standing: Vec<(usize, Vec3)> = (0..fight.bodies.len())
            .filter_map(|index| {
                let body = fight.body(figures, index)?;
                if fight.away[index] {
                    return None;
                }
                let feet = fight.feet(body);
                // Of one that crumbled away its bones are left.
                let (time, _) = body.dying().unwrap_or_default();
                let shown = death::bones(time);
                let size = if body.kind().large { LARGE_BONES } else { 1.0 };
                self.bones
                    .push(scene, &camera, feet, size, index as u32, shown);
                arena::push_shadow(sprites, art, &camera, feet, 0.4 * size, 0.85 * shown);
                let width = body.kind().height_tiles * arena::SIZE * SHADOW_SHARE;
                let cast = 1.0 - death::gone(time);
                arena::push_shadow(sprites, art, &camera, feet, width, cast);
                if let Some((time, _)) = body.dying() {
                    dying_at(index, body, feet).push_light(sprites, art, &camera, time);
                }
                Some((index, feet))
            })
            .collect();
        if let Some(fight) = self.fight.as_mut() {
            for &(index, feet) in &standing {
                if let Some(body) = fight.body_mut(figures, index) {
                    let facing = body.facing();
                    body.draw_on_stage(&camera, feet, facing, arena::SIZE, scene);
                }
            }
        }
        let window = Rect::new(0.0, 0.0, self.viewport[0], self.viewport[1]);
        widgets::push_image(sprites, texture, window, widgets::FULL_UV, material);
        // What leaves those that die.
        if let Some(fight) = &self.fight {
            for (index, feet) in standing {
                // (Nothing leaves one that is raised.)
                if let Some(body) = fight.body(figures, index)
                    && let Some((time, false)) = body.dying()
                {
                    dying_at(index, body, feet).push(sprites, art, &camera, time, &self.effects);
                }
            }
        }
        let (scale, time) = (self.scale, self.time);
        arena::push_embers(sprites, art, window, scale, EMBERS, time, &self.effects);
    }

    /// The panel that tells how the battle ended (px).
    fn outcome_rect(&self) -> Rect {
        let Layout { width, height } = self.places();
        let [wide, above] = SUMMARY_PANEL;
        widgets::scaled(
            self.scale,
            (width - wide) / 2.0,
            height * 0.5 - above,
            wide,
            above + BELOW_SUMMARY + STONE_BUTTON_SIZE[1] + 46.0,
        )
    }

    /// The camera the battlefield is seen by.
    fn camera(&self) -> StageCamera {
        StageCamera::covering(arena::FIELD, Vec2::from(self.viewport))
    }

    /// How each fighter's card and the ground under it are lit: whoever acts, and whom
    /// the player may strike or help now (brighter under the pointer).
    fn lights(&self, fight: &Fight) -> Vec<Option<[u8; 4]>> {
        let hovered = self.hovered.and_then(|id| id.checked_sub(CARD_BASE));
        let (active, targets, aided) = (fight.active(), fight.targets(), fight.aided());
        (0..fight.kinds.len())
            .map(|index| {
                let hovered = hovered == Some(index);
                if aided.contains(&index) {
                    // Before the active one's own: a crier may rally itself.
                    Some(if hovered { LIGHT_AID_HOVER } else { LIGHT_AID })
                } else if active == Some(index) {
                    Some(LIGHT_ACTIVE)
                } else if targets.contains(&index) {
                    Some(if hovered {
                        LIGHT_TARGET_HOVER
                    } else {
                        LIGHT_TARGET
                    })
                } else {
                    None
                }
            })
            .collect()
    }

    /// Ends the battle: the leaders go back where they stood on the map, they and their
    /// units with the health they have left (the units that fell leave their squads; a
    /// leader that fell while its squad held gets back up with 1 health) and the
    /// experience they gained (growing heals them whole; a leader's level widens its
    /// leadership). `garrison` is the city's the
    /// battle was against, if it was: its units come out the same way. Returns the
    /// figure whose whole squad fell, if one did, for the caller to take off the map, or
    /// the one that lost and got away, whether the garrison fell, and the gold the player
    /// took; `None` if no battle was on.
    pub fn finish(
        &mut self,
        figures: &mut [Figure],
        garrison: Option<&mut Garrison>,
    ) -> Option<BattleEnd> {
        let mut garrison = garrison;
        let fight = self.fight.take()?;
        let spoils = fight.rules.spoils();
        let mut end = BattleEnd {
            fallen: None,
            beaten: None,
            garrison_fell: false,
            gold: spoils.gold,
        };
        let points = |at: usize| spoils.experience_of(at);
        for (slot, side) in [Side::Player, Side::Enemy].into_iter().enumerate() {
            // This side's fighters: their index in the rules, and in the squad for units.
            let ours = clash::fought(&fight.rules, &fight.units, side);
            let Some(index) = fight.leaders[slot] else {
                // A city's garrison: its units come out as a squad's do.
                if let Some(garrison) = garrison.take() {
                    end.garrison_fell =
                        clash::settle_garrison(garrison, &ours, points, fight.branches(side));
                }
                continue;
            };
            let figure = &mut figures[index];
            let Some(grew) = clash::settle_hero(figure, &ours, points, fight.branches(side)) else {
                end.fallen = Some(index);
                continue;
            };
            tracing::info!(
                ?side,
                level = figure.rank.level,
                units_grew = grew,
                "experience shared"
            );
            let (position, facing) = fight.home[slot];
            figure.stand_whole();
            figure.place(position, facing);
        }
        // A side that lost with someone left got away.
        let lost = fight.rules.outcome().map(|outcome| match outcome {
            Outcome::Victory => 1,
            Outcome::Defeat | Outcome::Retreat => 0,
        });
        end.beaten = lost
            .and_then(|slot: usize| Some((fight.leaders[slot]?, fight.home[1 - slot].0)))
            .filter(|&(leader, _)| end.fallen != Some(leader))
            .map(|(leader, foe)| (leader, (foe.x.max(0.0) as usize, foe.y.max(0.0) as usize)));
        // The items of the leader whose whole squad fell go to the winner's (a garrison
        // that wins takes none: they are lost).
        if let Some(fallen) = end.fallen {
            let items = figures[fallen].gear.take_all();
            let winner = (0..2).find_map(|slot| {
                let leader = fight.leaders[slot]?;
                (leader != fallen && figures[leader].health > 0).then_some((leader, slot))
            });
            if let Some((winner, slot)) = winner {
                tracing::info!(items = items.len(), "trophies taken");
                figures[winner].take_trophies(items, fight.carry[slot]);
            }
        }
        self.popups.clear();
        self.told_of = None;
        tracing::info!(
            outcome = ?fight.rules.outcome(),
            rounds = fight.rules.round(),
            gold = spoils.gold,
            "battle over"
        );
        Some(end)
    }

    /// Where the window's parts lie (reference px).
    fn places(&self) -> Layout {
        let [width, height] = self.viewport.map(|side| side / self.scale.max(1e-3));
        Layout { width, height }
    }

    pub fn layout(&mut self, scale: f32, viewport: [f32; 2], kit: &UiKit) {
        self.scale = scale;
        self.viewport = viewport;
        let layout = self.places();
        let Layout { width, height } = layout;
        for (index, order) in self.orders.iter_mut().enumerate() {
            let Rect { x, y, w, h } = layout.medal(seat_of(index));
            order.place(widgets::scaled(scale, x, y, w, h));
        }
        let [w, h] = STONE_BUTTON_SIZE;
        self.to_map.place(
            widgets::scaled(scale, (width - w) / 2.0, height * 0.5 + BELOW_SUMMARY, w, h),
            &kit.button,
        );
    }

    /// The fighter the pointer is on, of those it may choose.
    fn hovered_fighter(&self) -> Option<usize> {
        (self.hovered?.checked_sub(CARD_BASE)).filter(|&index| index < MAX_FIGHTERS)
    }

    /// The buttons shown, and the fighters the player may strike or help, on their cards
    /// and on the field (a fighter itself, or the ground of its cell): the orders while
    /// the battle goes on, the way back once it is over. While a supply is dragged, only
    /// those it may be dropped on.
    pub fn hit_test(&self, x: f32, y: f32, kit: &UiKit) -> Hit {
        let Some(fight) = &self.fight else {
            return Hit::Nothing;
        };
        // Any click closes the window.
        if self.told_of.is_some() {
            return Hit::Interactive(WINDOW);
        }
        let mut targets: Vec<HitTarget> = Vec::new();
        if matches!(fight.phase, Phase::Over) {
            targets.push(HitTarget {
                id: BUTTON_BASE + TO_MAP,
                shape: HitShape::Rectangle(self.outcome_rect()),
                interactive: false,
            });
            targets.push(self.to_map.hit_target(BUTTON_BASE + TO_MAP, &kit.button));
        } else {
            if fight.dragged.is_none() {
                for index in self.shown_orders(fight) {
                    let mut target = self.orders[index].hit_target(BUTTON_BASE + index);
                    target.interactive &= self.order_enabled(fight, index);
                    targets.push(target);
                }
                // (One that cannot be used now still tells what it is.)
                for socket in 0..SOCKETS.len() {
                    let shown = fight.shown_supply(socket, self.hovered_fighter());
                    targets.extend(shown.map(|_| HitTarget {
                        id: SOCKET_BASE + socket,
                        shape: HitShape::Ellipse(self.socket_rect(socket)),
                        interactive: true,
                    }));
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
        match topmost_hit(targets, x, y) {
            // (Once it is over nobody is offered.)
            Hit::Nothing => {
                let at = Vec2::new(x, y);
                let offered = fight.targets().into_iter().chain(fight.aided());
                (self.pointed_on_field(fight, offered, at))
                    .map_or(Hit::Nothing, |index| Hit::Interactive(CARD_BASE + index))
            }
            hit => hit,
        }
    }

    /// The fighter whose card, face or figure (or the cell it stands or lies in) is at the
    /// screen position `at`, whatever may be done with it now.
    fn whom_at(&self, at: Vec2) -> Option<usize> {
        let fight = self.fight.as_ref()?;
        if matches!(fight.phase, Phase::Over) && self.outcome_rect().contains(at.x, at.y) {
            return None;
        }
        let layout = self.places();
        let faces = [Side::Player, Side::Enemy].map(|side| {
            let Rect { x, y, w, h } = layout.face(side);
            let face = widgets::scaled(self.scale, x, y, w, h);
            let shown = fight.faced(side, self.hovered_fighter());
            shown.filter(|_| HitShape::Ellipse(face).contains(at.x, at.y))
        });
        (faces.into_iter().flatten().next()).or_else(|| self.fighter_at(fight, at))
    }

    /// The fighter whose card, or who itself on the field, is at the screen position `at`.
    fn fighter_at(&self, fight: &Fight, at: Vec2) -> Option<usize> {
        let fighters = fight.rules.fighters();
        let there = (0..fighters.len()).filter(|&index| !fight.away[index]);
        let mut cards = there.clone().filter(|&index| {
            let fighter = &fighters[index];
            let card = self.card_rect(fighter.side, fighter.cell, fighter.large);
            card.contains(at.x, at.y)
        });
        (cards.next()).or_else(|| self.pointed_on_field(fight, there, at))
    }

    /// The mouse pointer's look, the pointer being at the screen position `at`: what the
    /// fighter whose turn it is would do to whoever is there.
    pub fn pointer(&self, at: Option<Vec2>) -> Pointer {
        let Some((fight, at)) = self.fight.as_ref().zip(at) else {
            return Pointer::Arrow;
        };
        if self.told_of.is_some() || !matches!(fight.phase, Phase::Choose) {
            return Pointer::Arrow;
        }
        let offered = self.hovered_fighter();
        if fight.dragged.is_some() {
            return offered.map_or(Pointer::Arrow, |_| Pointer::Select);
        }
        // (An order or a supply under the pointer.)
        if self.hovered.is_some() && offered.is_none() {
            return Pointer::Arrow;
        }
        let fighters = fight.rules.fighters();
        let acting = &fighters[fight.rules.current()];
        let whom = offered.or_else(|| self.fighter_at(fight, at));
        whom.map_or(Pointer::Arrow, |index| {
            let own = fighters[index].side == acting.side;
            pointer_over(own && acting.aid.is_some(), offered.is_some())
        })
    }

    /// The right button went down at the screen position `at`: the window tells of the
    /// fighter there, or closes (on the one it tells of, or on nobody). Whether anything
    /// changed.
    pub fn look_at(&mut self, at: Vec2) -> bool {
        if self.is_dragging() {
            return false;
        }
        let whom = self.whom_at(at).filter(|_| self.fight.is_some());
        let before = self.told_of;
        self.told_of = whom.filter(|&index| before != Some(index));
        self.told_of != before
    }

    /// Closes the window that tells of a fighter. Whether it was open.
    pub fn close_window(&mut self) -> bool {
        self.told_of.take().is_some()
    }

    /// Who of `crowd` is pointed at on the field, at the screen position `at`.
    fn pointed_on_field(
        &self,
        fight: &Fight,
        crowd: impl Iterator<Item = usize>,
        at: Vec2,
    ) -> Option<usize> {
        let fighters = fight.rules.fighters();
        let crowd: Vec<Standing> = crowd
            .map(|index| {
                let fighter = &fighters[index];
                Standing {
                    index,
                    spot: arena::spot(fighter.side, fighter.cell, fighter.large),
                    tall: fight.kinds[index].height_tiles * arena::SIZE,
                    large: fighter.large,
                }
            })
            .collect();
        arena::pointed(&self.camera(), &crowd, at)
    }

    /// The order buttons on screen: "Auto-battle" or "Manual", whichever applies.
    fn shown_orders(&self, fight: &Fight) -> [usize; ORDER_SEATS.len()] {
        ORDER_SEATS.map(|index| match index {
            AUTO if fight.auto => MANUAL,
            index => index,
        })
    }

    /// Whether an order button works now.
    fn order_enabled(&self, fight: &Fight, index: usize) -> bool {
        let choosing = matches!(fight.phase, Phase::Choose);
        match index {
            DEFEND => choosing,
            RETREAT => choosing && fight.rules.can_retreat(),
            WAIT => choosing && fight.rules.can_wait(),
            AUTO | MANUAL => !matches!(fight.phase, Phase::Over),
            _ => false,
        }
    }

    /// A button or card was clicked (`id` from [`Self::hit_test`]).
    pub fn click(&mut self, id: usize, figures: &mut [Figure]) -> Option<BattleEvent> {
        let fight = self.fight.as_mut()?;
        if self.told_of.take().is_some() {
            return None;
        }
        if let Some(target) = id.checked_sub(CARD_BASE) {
            if fight.targets().contains(&target) {
                self.act(Order::Attack(target), figures);
            } else if fight.aided().contains(&target) {
                self.act(Order::Aid(target), figures);
            }
            return None;
        }
        let choosing = matches!(fight.phase, Phase::Choose);
        match id.checked_sub(BUTTON_BASE)? {
            DEFEND if choosing => {
                self.act(Order::Defend, figures);
                None
            }
            WAIT if choosing => {
                self.act(Order::Wait, figures);
                None
            }
            RETREAT if choosing => {
                self.act(Order::Retreat, figures);
                None
            }
            AUTO if !fight.auto => {
                fight.auto = true;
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

    /// The pointer went down on `id` (from [`Self::hit_test`]): a supply that may be used
    /// now leaves its socket with it. Whether one did.
    pub fn drag(&mut self, id: Option<usize>) -> bool {
        let Some(fight) = self.fight.as_mut() else {
            return false;
        };
        fight.dragged = id
            .and_then(|id| id.checked_sub(SOCKET_BASE))
            .filter(|&socket| !fight.takers(socket).is_empty());
        fight.dragged.is_some()
    }

    /// The pointer let go over `id`: the supply dragged is used on the fighter there, or
    /// goes back to its socket.
    pub fn drop_on(&mut self, id: Option<usize>, figures: &mut [Figure]) {
        let Some((fight, socket)) =
            (self.fight.as_ref()).and_then(|fight| Some((fight, fight.dragged?)))
        else {
            return;
        };
        let order = id
            .and_then(|id| id.checked_sub(CARD_BASE))
            .filter(|target| fight.takers(socket).contains(target))
            .zip(fight.supply(socket))
            .map(|(target, (supply, _))| Order::Use { supply, target });
        self.put_back();
        if let Some(order) = order {
            self.act(order, figures);
        }
    }

    /// The supply dragged goes back to its socket. Whether one was.
    pub fn put_back(&mut self) -> bool {
        (self.fight.as_mut()).is_some_and(|fight| fight.dragged.take().is_some())
    }

    pub fn is_dragging(&self) -> bool {
        (self.fight.as_ref()).is_some_and(|fight| fight.dragged.is_some())
    }

    /// Enter / Space: the window that tells of a fighter closes, or back to the map once
    /// the battle is over.
    pub fn activate(&mut self) -> Option<BattleEvent> {
        if self.close_window() {
            return None;
        }
        let fight = self.fight.as_ref()?;
        matches!(fight.phase, Phase::Over).then_some(BattleEvent::Leave)
    }

    /// The fighter whose turn it is carries out `order`.
    fn act(&mut self, order: Order, figures: &mut [Figure]) {
        let Some(fight) = self.fight.as_mut() else {
            return;
        };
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
                    self.show_help(&help, figures);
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
            Order::Retreat => {
                if fight.rules.retreat() {
                    fight.phase = Phase::Pause {
                        fighter,
                        left: WAIT_PAUSE,
                    };
                    fight.show_lasts(Some(&[fighter]));
                    fight.look_ahead(figures, fighter);
                    self.popup(fighter, self.language.tr(RETREATING), POPUP_WAIT, 0.0);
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
                    drained: Vec::new(),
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
        fight.show_healed(&[(target, healed)]);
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

    /// `dt` seconds pass; the battle itself goes `speed` times as fast.
    pub fn update(
        &mut self,
        dt: f32,
        speed: f32,
        figures: &mut [Figure],
        hovered: Option<usize>,
        pressed: Option<usize>,
    ) {
        self.hovered = hovered;
        if dt.is_finite() {
            self.time += dt.max(0.0);
        }
        for (index, order) in self.orders.iter_mut().enumerate() {
            let id = Some(BUTTON_BASE + index);
            order.animate(hovered == id, pressed == id, dt);
        }
        self.window.animate(self.told_of.is_some(), dt);
        let over = (self.fight.as_ref()).is_some_and(|fight| matches!(fight.phase, Phase::Over));
        self.outcome.follow(over, dt);
        let back = Some(BUTTON_BASE + TO_MAP);
        self.to_map.animate(hovered == back, pressed == back, dt);
        self.popups.retain_mut(|popup| {
            popup.age += dt.max(0.0) * speed.min(POPUP_FASTEST);
            popup.age < POPUP_LIFE
        });
        let Some(fight) = self.fight.as_mut() else {
            return;
        };
        for troop in &mut fight.troops {
            troop.update(dt, speed);
        }
        let dt = dt * speed;
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let mut lands = None;
        let mut attacker = None;
        let mut passes = false;
        let mut decides = false;
        match &mut fight.phase {
            Phase::Choose | Phase::Over => {}
            // The battle waits while the player reads of someone.
            Phase::Thinks(_) if self.told_of.is_some() => {}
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
                attacker = Some(strike.attacker);
                *until_impact -= dt;
                *until_done -= dt;
                if *landed {
                    passes = *until_done <= 0.0;
                } else if *until_impact <= 0.0 {
                    // (The turn passes later than this: a fall may have to be waited for.)
                    *landed = true;
                    lands = Some(strike.clone());
                }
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
            if let Some((attacker, fight)) = attacker.zip(self.fight.as_mut()) {
                fight.look_ahead(figures, attacker);
            }
            self.next_turn(figures);
        }
    }

    /// The blow lands: each target it hits flinches (or falls), its card and a number show
    /// it; a word tells of a miss, of a ward that held and of what takes hold of it, and
    /// numbers of the health the blow gave.
    fn land(&mut self, strike: &Strike, figures: &mut [Figure]) {
        let Some(fight) = self.fight.as_mut() else {
            return;
        };
        let mut lies_still: f32 = 0.0;
        for hit in (strike.hits.iter()).filter(|hit| hit.landing == Landing::Struck) {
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
        // Whom fear took turns its back at once.
        for hit in &strike.hits {
            if (hit.affliction).is_some_and(|affliction| affliction.kind == Ill::Fear) {
                fight.look_ahead(figures, hit.target);
            }
        }
        fight.show_healed(&strike.drained);
        let touched: Vec<usize> = std::iter::once(strike.attacker)
            .chain(strike.hits.iter().map(|hit| hit.target))
            .chain(strike.drained.iter().map(|&(index, _)| index))
            .collect();
        fight.show_lasts(Some(&touched));
        // The outcome (or the next turn) waits for the falls to mostly play.
        if let Phase::Strike { until_done, .. } = &mut fight.phase {
            *until_done = until_done.max(lies_still * FALL_SHOWN);
        }
        for hit in &strike.hits {
            let failed = match hit.landing {
                Landing::Struck => None,
                Landing::Missed => Some(MISSED),
                Landing::Warded => Some(WARDED_OFF),
            };
            if let Some(word) = failed {
                self.popup(hit.target, self.language.tr(word), POPUP_WAIT, 0.0);
                continue;
            }
            // (A binding does no damage: only its paralysis shows.)
            let mut line = 0.0;
            if hit.damage > 0 {
                let text = format!("-{}", hit.damage);
                self.popup(hit.target, &text, POPUP_DAMAGE, line);
                line = 1.0;
            }
            if let Some(affliction) = hit.affliction {
                let [told, _] = told_ill(affliction.kind);
                let color = ill_color(affliction.kind);
                self.popup(hit.target, self.language.tr(told), color, line);
            }
        }
        for &(index, healed) in &strike.drained {
            self.popup(index, &format!("+{healed}"), POPUP_HEAL, 0.0);
        }
    }

    /// An aid shows over the head of each it reached and on its card: the health it gave
    /// (one that fell gets back up), or a word; a war cry, a cry over the crier's and the
    /// strength it gives on the cards.
    fn show_help(&mut self, help: &Help, figures: &mut [Figure]) {
        let Some(fight) = self.fight.as_mut() else {
            return;
        };
        // What it gave, as for a potion (see `show_usage`).
        fight.show_healed(&help.helped);
        if matches!(help.aid, Aid::Revive(_)) {
            for &(index, _) in &help.helped {
                if let Some(body) = fight.body_mut(figures, index) {
                    body.rise();
                }
            }
        }
        let touched: Vec<usize> = std::iter::once(help.helper)
            .chain(help.helped.iter().map(|&(index, _)| index))
            .collect();
        fight.show_lasts(Some(&touched));
        let word = match help.aid {
            Aid::Heal(_) | Aid::HealAll(_) | Aid::Revive(_) => None,
            // The cards tag who it strengthened: a word over each head would crowd
            // the cry's.
            Aid::WarCry { .. } => {
                self.popup(help.helper, self.language.tr(WAR_CRY), POPUP_RALLY, 0.0);
                return;
            }
            Aid::Cure => Some((CURED, POPUP_HEAL)),
            Aid::Urge => Some((URGED, POPUP_RALLY)),
            Aid::Protect(_) => Some((WARD_TAG, POPUP_DEFEND)),
        };
        for &(index, healed) in &help.helped {
            match word {
                Some((word, color)) => self.popup(index, self.language.tr(word), color, 0.0),
                None => self.popup(index, &format!("+{healed}"), POPUP_HEAL, 0.0),
            }
        }
    }

    /// What befell fighters as their turns came: what poison and the like took (or a fall)
    /// and lost turns, over their heads and on their cards; those who leave the field are
    /// gone from it one after another, the rest of it shown before and after. Returns how
    /// long to show it, and whose it is (the last one's); `None` if nothing is left.
    fn show_ticks(&mut self, figures: &mut [Figure]) -> Option<(usize, f32)> {
        let fight = self.fight.as_mut()?;
        fight.ticks.extend(fight.rules.take_ticks());
        let ticks = next_shown(&mut fight.ticks);
        if let [Tick::Fled(fighter)] = *ticks {
            if let Some(away) = fight.away.get_mut(fighter) {
                *away = true;
            }
            fight.show_lasts(Some(&[fighter]));
            return Some((fighter, LEAVE_PAUSE));
        }
        let mut shown = None;
        let mut lies_still: f32 = 0.0;
        let mut popups: Vec<(usize, String, [u8; 4])> = Vec::new();
        for tick in &ticks {
            match *tick {
                Tick::Eaten {
                    fighter,
                    ill,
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
                    popups.push((fighter, format!("-{damage}"), ill_color(ill)));
                    shown = Some(fighter);
                }
                Tick::Held(fighter) => {
                    let text = self.language.tr(LOSES_TURN).to_owned();
                    popups.push((fighter, text, POPUP_PARALYSIS));
                    shown = Some(fighter);
                }
                Tick::Retreats(fighter) => {
                    let text = self.language.tr(RETREATING).to_owned();
                    popups.push((fighter, text, POPUP_WAIT));
                    shown = Some(fighter);
                }
                // (On its own, above.)
                Tick::Fled(_) => {}
            }
        }
        let touched: Vec<usize> = ticks
            .iter()
            .map(|tick| match *tick {
                Tick::Eaten { fighter, .. }
                | Tick::Held(fighter)
                | Tick::Retreats(fighter)
                | Tick::Fled(fighter) => fighter,
            })
            .collect();
        fight.show_lasts(Some(&touched));
        for (at, (fighter, text, color)) in popups.iter().enumerate() {
            // (One word under another over the same head.)
            let above = popups[..at].iter().filter(|(one, ..)| one == fighter);
            self.popup(*fighter, text, *color, above.count() as f32);
        }
        let left = TICK_PAUSE.max(lies_still * FALL_SHOWN);
        shown.map(|fighter| (fighter, left))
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

    /// The socket at `index` beside the player's face (px).
    fn socket_rect(&self, index: usize) -> Rect {
        let Rect { x, y, w, h } = self.places().socket(index);
        widgets::scaled(self.scale, x, y, w, h)
    }

    /// The card of a fighter at `cell` of `side`'s squad (px).
    fn card_rect(&self, side: Side, cell: Cell, large: bool) -> Rect {
        let Rect { x, y, w, h } = self.places().card(side, cell, large);
        widgets::scaled(self.scale, x, y, w, h)
    }

    /// The battle's interface over the 3D view (group layer); a supply dragged is where the
    /// `pointer` is.
    pub fn draw(
        &mut self,
        renderer: &mut UiRenderer,
        frame: &mut UiFrame,
        kit: &UiKit,
        figures: &[Figure],
        pointer: Option<[f32; 2]>,
    ) {
        for (label, text) in self.pending_popup_texts.drain(..) {
            renderer.set_label_text(label, &text);
        }
        let Some(fight) = &self.fight else {
            return;
        };
        let language = self.language;
        let scale = self.scale;
        let layout = self.places();
        let Layout { width, height } = layout;
        let at = |x: f32, y: f32, w: f32, h: f32| widgets::scaled(scale, x, y, w, h);
        let text_size = |size: f32| (size * scale).round();
        let fighters = fight.rules.fighters();

        let active = fight.active();
        let round = language.round(fight.rules.round());
        let status = match active {
            Some(index) => {
                let whose = match fighters[index].side {
                    Side::Player => language.tr(YOUR_TURN),
                    Side::Enemy => language.tr(ENEMY_TURN),
                };
                format!("{round} · {whose}")
            }
            None => round,
        };
        let targets = fight.targets();
        let aided = fight.aided();
        let current = &fighters[fight.rules.current()];
        let hint = match fight.phase {
            // (How to use it is told beside the sockets.)
            _ if fight.dragged.is_some() => "",
            Phase::Choose if fight.rules.is_mending() => language.tr(PICK_LAST_AID),
            Phase::Choose if targets.is_empty() && aided.is_empty() => language.tr(NO_TARGET),
            Phase::Choose if !aided.is_empty() => match current.aid {
                Some(Aid::Heal(_) | Aid::HealAll(_)) => language.tr(PICK_HEAL),
                Some(Aid::WarCry { .. }) => language.tr(PICK_WAR_CRY),
                _ => language.tr(PICK_AID),
            },
            Phase::Choose if current.reach == Reach::Magic => language.tr(PICK_SPELL),
            // (Once is enough for what every fighter does.)
            Phase::Choose if fight.rules.round() == 1 => language.tr(PICK_TARGET),
            Phase::Choose => "",
            Phase::Over => "",
            _ if fight.auto => language.tr(AUTO_ON),
            _ => "",
        };
        let title = match fight.rules.outcome() {
            Some(Outcome::Victory) => language.tr(VICTORY),
            Some(Outcome::Defeat) => language.tr(DEFEAT),
            Some(Outcome::Retreat) => language.tr(RETREATED),
            None => "",
        };
        let mut texts = vec![status, hint.to_owned(), title.to_owned()];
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
        let hovered = self.hovered_fighter();
        let faced = [Side::Player, Side::Enemy].map(|side| fight.faced(side, hovered));
        for index in faced {
            match index {
                Some(index) => {
                    texts.push(fight.called(index, language).to_owned());
                    let whole = fighters[index].max_health;
                    texts.push(language.hit_points(fight.shown_health[index], whole));
                }
                None => texts.extend([String::new(), String::new()]),
            }
        }
        // The order pointed at, if its medal can be.
        let pointed = (self.hovered)
            .and_then(|id| id.checked_sub(BUTTON_BASE))
            .filter(|order| *order < TO_MAP);
        texts.push(
            pointed
                .map_or("", |order| language.tr(BUTTON_TEXTS[order]))
                .to_owned(),
        );
        // What is told of the supply pointed at or dragged.
        let told = (fight.dragged)
            .or_else(|| self.hovered?.checked_sub(SOCKET_BASE))
            .and_then(|socket| Some((socket, fight.shown_supply(socket, hovered)?)));
        match told {
            Some((socket, effect)) => {
                let name = items::supplying(effect).map_or("", |item| item.name);
                texts.push(language.tr(name).to_owned());
                texts.push(language.effect(effect));
                texts.push(language.tr(fight.how_to_use(socket, effect)).to_owned());
            }
            None => texts.extend([const { String::new() }; SUPPLY_LINES.len()]),
        }
        let labels = [self.status_label, self.hint_label, self.title_label]
            .into_iter()
            .chain(self.health_labels)
            .chain(self.tag_labels)
            .chain(self.summary_labels)
            .chain(self.faced_labels.into_iter().flatten())
            .chain([self.order_label])
            .chain(self.supply_labels);
        for ((label, text), shown) in labels.zip(&texts).zip(&mut self.shown_texts) {
            if shown != text {
                renderer.set_label_text(label, text);
                shown.clone_from(text);
            }
        }

        let art = &kit.gothic;
        let over = matches!(fight.phase, Phase::Over);
        let held: Vec<Held> = (fighters.iter().enumerate())
            .map(|(index, fighter)| Held {
                side: fighter.side,
                cell: fighter.cell,
                large: fighter.large,
                portrait: fight.portraits[index],
                health: if fight.stands(index) {
                    fight.shown_health[index] as f32 / fighter.max_health.max(1) as f32
                } else {
                    0.0
                },
            })
            .collect();
        let faces = faced.map(|index| match index {
            Some(index) => (fight.faces[index], !fight.stands(index)),
            None => (None, true),
        });
        // (Only a hero has anywhere to keep supplies.)
        let supplied = faced[0].is_some() && faced[0] == fight.hero();
        battle_frame::push(frame, kit, &self.art, layout, scale, &held, faces, supplied);
        let lights = self.lights(fight);
        for (index, fighter) in fighters.iter().enumerate() {
            let rect = self.card_rect(fighter.side, fighter.cell, fighter.large);
            if let Some(color) = lights[index] {
                battle_frame::push_light(frame, kit, rect, scale, color);
            }
            if let Some(&label) = self.health_labels.get(index) {
                let plate = battle_frame::plate_of(rect, scale);
                let size = text_size(HEALTH_TEXT_SIZE);
                widgets::push_label(frame, label, plate, size, gothic::INK, false);
            }
            // What lasts ends with the battle: no tags once it is over.
            let (tag_text, tag_color) = tags(&fight.shown_lasts[index], language);
            if !tag_text.is_empty() && fight.stands(index) && !over {
                let window = battle_frame::portrait_of(rect, scale);
                let high = (TAG_BAND * scale).round();
                let band = Rect::new(window.x, window.y + window.h - high, window.w, high);
                push_flat(&mut frame.group_sprites, kit, band, [0, 0, 0, 200]);
                if let Some(&label) = self.tag_labels.get(index) {
                    let size = text_size(TAG_TEXT_SIZE);
                    widgets::push_label(frame, label, band, size, tag_color, true);
                }
            }
        }
        for (slot, side) in [Side::Player, Side::Enemy].into_iter().enumerate() {
            let name = faced[slot].map_or("", |index| fight.called(index, language));
            let lines = layout.name_lines(side).into_iter().zip(PLATE_TEXT_SIZES);
            for ((line, size), (label, text)) in
                lines.zip(self.faced_labels[slot].into_iter().zip([name, ""]))
            {
                let rect = at(line.x, line.y, line.w, line.h);
                let size = gothic::fitted(text_size(size), text, rect.w);
                widgets::push_label(frame, label, rect, size, gothic::INK, false);
            }
        }

        let [shade_width, shade_height] = TOP_SHADE;
        let shade = at(
            (width - shade_width) / 2.0,
            HINT_ROW[0] - 8.0 - shade_height / 2.0,
            shade_width,
            shade_height,
        );
        gothic::push_spot(&mut frame.group_sprites, art, shade, [0, 0, 0, 170]);
        for (label, [top, high, size], color) in [
            (self.status_label, TURN_ROW, gothic::GOLD),
            (self.hint_label, HINT_ROW, gothic::SILVER),
        ] {
            let rect = at(0.0, top, width, high);
            widgets::push_label(frame, label, rect, text_size(size), color, true);
        }

        if over {
            let window = [self.viewport[0], self.viewport[1]];
            (self.outcome).draw_popup(frame, kit, OUTCOME_SHADE, window);
            // (The panel's pieces are drawn into the group.)
            frame.swap_group_and_popup();
            let panel = self.outcome_rect();
            gothic::push_panel(frame, art, panel, scale, 1.0);
            let middle = panel.x + panel.w / 2.0;
            gothic::push_crest(frame, art, middle, panel.y + 10.0 * scale, scale);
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
            let plain = if fight.rules.spoils().gold > 0 { 2 } else { 1 };
            for (line, label) in self.summary_labels.into_iter().enumerate() {
                let top = height * 0.5 + SUMMARY_TOP + line as f32 * SUMMARY_STEP;
                widgets::push_label(
                    frame,
                    label,
                    at(0.0, top, width, SUMMARY_STEP - 4.0),
                    text_size(SUMMARY_TEXT_SIZE),
                    // Who grew and the items taken (after the gold, if any, and the
                    // experience), in gold.
                    if line >= plain {
                        palette::HEADING
                    } else {
                        palette::TEXT
                    },
                    true,
                );
            }
            self.to_map.draw(frame, &kit.button, scale);
            frame.swap_group_and_popup();
        }
        // (Once it is over they stay, dimmed: the hub's picture has others under them.)
        let shown = self.shown_orders(fight);
        let enabled = shown.map(|index| self.order_enabled(fight, index));
        for (index, enabled) in shown.into_iter().zip(enabled) {
            self.orders[index].enabled = enabled;
            self.orders[index].draw(frame, art);
        }
        if !over {
            // (One that is dragged is out of its socket.)
            for socket in (0..SOCKETS.len()).filter(|&socket| fight.dragged != Some(socket)) {
                let Some(effect) = fight.shown_supply(socket, hovered) else {
                    continue;
                };
                let rect = self.socket_rect(socket);
                let usable = !fight.takers(socket).is_empty();
                let sprites = &mut frame.group_sprites;
                if usable && told.is_some_and(|(pointed, _)| pointed == socket) {
                    let light = gothic::grown(rect, 0.35 * rect.w);
                    gothic::push_spot(sprites, art, light, SUPPLY_LIGHT);
                }
                gothic::push_supply(sprites, art, rect, supply_icon(effect), usable);
            }
            if told.is_some() {
                let [x, wide] = SUPPLY_TOLD;
                let [[top, ..], .., [foot, ..]] = SUPPLY_LINES;
                let shade = at(
                    x - 90.0,
                    height - top - 44.0,
                    wide + 40.0,
                    top - foot + 88.0,
                );
                gothic::push_spot(&mut frame.group_sprites, art, shade, [0, 0, 0, 235]);
                let colors = [gothic::GOLD, palette::TEXT, gothic::SILVER];
                for ((label, [up, high, size]), color) in
                    self.supply_labels.into_iter().zip(SUPPLY_LINES).zip(colors)
                {
                    let rect = at(x, height - up - high / 2.0, wide, high);
                    widgets::push_label(frame, label, rect, text_size(size), color, true);
                }
            }
            if pointed.is_some() {
                let [up, high, size] = ORDER_NAME;
                let (x, y) = (width / 2.0, height - up);
                let rect = at(x - 200.0, y - high / 2.0, 400.0, high);
                let shade = at(x - 170.0, y - high, 340.0, 2.0 * high);
                gothic::push_spot(&mut frame.group_sprites, art, shade, [0, 0, 0, 220]);
                let size = text_size(size);
                widgets::push_label(frame, self.order_label, rect, size, gothic::GOLD, true);
            }
        }

        let Some(fight) = &self.fight else {
            return;
        };
        let camera = self.camera();
        for popup in &self.popups {
            // Over the fighter's head, or over its card if it has no body.
            let anchor = match fight.body(figures, popup.fighter) {
                Some(body) => {
                    let head = body.kind().height_tiles * arena::SIZE * 1.1;
                    camera.point_to_screen(fight.feet(body) + Vec3::Y * head)
                }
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

        // The supply dragged, over everything.
        let dragged = (fight.dragged)
            .and_then(|socket| fight.supply(socket))
            .zip(pointer);
        if let Some(((_, effect), [x, y])) = dragged {
            let side = DRAGGED * self.socket_rect(0).w;
            let rect = Rect::new(x - side / 2.0, y - side / 2.0, side, side);
            let sprites = &mut frame.overlay_sprites;
            let light = gothic::grown(rect, 0.2 * side);
            gothic::push_spot(sprites, &kit.gothic, light, SUPPLY_LIGHT);
            gothic::push_supply(sprites, &kit.gothic, rect, supply_icon(effect), true);
        }

        if let Some(index) = self.told_of {
            let fighter = &fighters[index];
            // (Nothing lasts on one that is not there any more.)
            let mut lasts = if fight.stands(index) {
                tags(&fight.shown_lasts[index], language).0
            } else {
                String::new()
            };
            if fighter.defending {
                let defends = language.tr(DEFENDING);
                lasts = [lasts.as_str(), defends].join(if lasts.is_empty() { "" } else { " · " });
            }
            let about = About {
                kind: fight.kinds[index],
                name: fight.called(index, language),
                rank: fight.ranks[index],
                fighter,
                health: fight.shown_health[index],
                lasts,
                portrait: fight.portraits[index],
            };
            (self.window).draw(renderer, frame, kit, &about, [width, height], scale);
        }
    }
}

/// The fighter `index`, whose `body` is dying with its feet at `feet`.
fn dying_at(index: usize, body: &Figure, feet: Vec3) -> Dying {
    let tall = body.kind().height_tiles * arena::SIZE;
    Dying {
        feet,
        tall,
        wide: arena::BODY_SHARE * tall,
        seed: index as u32,
        effect: body.kind().death_effect,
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
/// first: its retreat, what eats and what holds it, what changes its blows, its place in
/// the round and its armor.
fn tags(lasts: &Lasts, language: Language) -> (String, [u8; 4]) {
    let mut parts = Vec::new();
    let mut color = None;
    let name = |ill: Ill| language.tr(told_ill(ill)[1]);
    if lasts.retreating {
        parts.push(language.tr(RETREATING).to_owned());
        color.get_or_insert(POPUP_WAIT);
    }
    for (ill, lasting) in lasts.eaten {
        if let Some(lasting) = lasting {
            parts.push(format!("{} {}", name(ill), lasting.turns));
            color.get_or_insert(ill_color(ill));
        }
    }
    for (holds, ill) in [
        (lasts.paralyzed, Ill::Paralysis),
        (lasts.petrified, Ill::Petrify),
        (lasts.slowed.is_some(), Ill::Slow),
    ] {
        if holds {
            parts.push(name(ill).to_owned());
            color.get_or_insert(ill_color(ill));
        }
    }
    if let Some(rally) = lasts.rallied {
        parts.push(format!("+{}%", rally.amount));
        color.get_or_insert(POPUP_RALLY);
    }
    if let Some(weakened) = lasts.weakened {
        parts.push(format!("−{}%", weakened.amount));
        color.get_or_insert(ill_color(Ill::Weaken));
    }
    if lasts.shattered > 0 {
        parts.push(format!("{} −{}", language.tr(ARMOR_TAG), lasts.shattered));
        color.get_or_insert(ill_color(Ill::Shatter));
    }
    if let Some(ward) = lasts.warded {
        parts.push(format!("{} {}%", language.tr(WARD_TAG), ward.amount));
        color.get_or_insert(POPUP_DEFEND);
    }
    (parts.join(" · "), color.unwrap_or(palette::TEXT))
}

/// The lines under a victory or a retreat (none under a defeat): the gold taken, the
/// experience the player's fighters that live gained, who grew into what, and the items
/// taken.
fn summary(fight: &Fight, language: Language) -> [String; SUMMARY_LINES] {
    let (Some((spoils, growths)), Some(Outcome::Victory | Outcome::Retreat)) =
        (&fight.spoils, fight.rules.outcome())
    else {
        return Default::default();
    };
    let fighters = fight.rules.fighters();
    let gained = (fighters.iter().zip(&spoils.experience))
        .filter(|(fighter, _)| fighter.side == Side::Player && fighter.is_alive())
        .map(|(_, &points)| points);
    let gained = [gained.clone().min(), gained.max()].map(Option::unwrap_or_default);
    let grew: Vec<String> = growths
        .iter()
        .enumerate()
        .filter(|(index, _)| fighters[*index].side == Side::Player)
        .filter_map(|(index, growth)| {
            let name = fight.called(index, language);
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
    // A leader that got away keeps its items.
    let left = (fighters.iter()).any(|one| one.side == Side::Enemy && one.is_alive());
    let names: Vec<&str> = (fight.trophies.iter())
        .filter(|_| !left)
        .map(|item| language.tr(item.name))
        .collect();
    // (Only a victory brings gold, and only for those that fell.)
    let gold = match spoils.gold {
        0 => String::new(),
        gold => language.trophies(gold),
    };
    let mut lines = [
        gold,
        language.experience_gained(gained),
        grew.join(" · "),
        language.items_taken(&names),
    ]
    .into_iter()
    .filter(|line| !line.is_empty());
    std::array::from_fn(|_| lines.next().unwrap_or_default())
}

/// What [`pick_faced`] needs to know of a fighter: its side, whether it leads it, and
/// whether its card still shows it standing.
struct Shown {
    side: Side,
    leads: bool,
    stands: bool,
}

/// The first of `wanted` that is of `side`; else its leader while it stands, or whoever
/// does, or the first of the fallen.
fn pick_faced(crowd: &[Shown], side: Side, wanted: [Option<usize>; 3]) -> Option<usize> {
    let ours = |index: &usize| crowd.get(*index).is_some_and(|one| one.side == side);
    let first =
        |fits: &dyn Fn(&Shown) -> bool| (0..crowd.len()).find(|at| ours(at) && fits(&crowd[*at]));
    (wanted.into_iter().flatten().find(ours))
        .or_else(|| first(&|one| one.leads && one.stands))
        .or_else(|| first(&|one| one.stands))
        .or_else(|| first(&|_| true))
}

/// An order's seat in the hub.
fn seat_of(index: usize) -> usize {
    let index = if index == MANUAL { AUTO } else { index };
    let seat = ORDER_SEATS.iter().position(|&order| order == index);
    seat.unwrap_or(0)
}

/// The pointer over a fighter the one acting could help (`helps`), or else strike, if it is
/// `offered` now: if not, it tells that nothing comes of a click there.
fn pointer_over(helps: bool, offered: bool) -> Pointer {
    match (helps, offered) {
        (true, true) => Pointer::Heal,
        (true, false) => Pointer::HealBarred,
        (false, true) => Pointer::Cast,
        (false, false) => Pointer::CastBarred,
    }
}

/// Where a fighter of `side` looks as it stands: at the other squad, or away from it once
/// it is `leaving`.
fn stance(side: Side, leaving: bool) -> f32 {
    let ahead = arena::towards_enemy(side);
    facing_towards(Vec2::ZERO, if leaving { -ahead } else { ahead }).unwrap_or(0.0)
}

/// Takes what shows next off `ticks`: one who leaves the field alone, else everything up
/// to the next who does.
fn next_shown(ticks: &mut VecDeque<Tick>) -> Vec<Tick> {
    let leaves = |tick: &Tick| matches!(tick, Tick::Fled(_));
    let together = match ticks.iter().position(leaves) {
        Some(0) => 1,
        Some(first) => first,
        None => ticks.len(),
    };
    ticks.drain(..together).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pointer_tells_a_blow_from_help_and_whom_neither_reaches() {
        assert_eq!(pointer_over(false, true), Pointer::Cast);
        assert_eq!(pointer_over(false, false), Pointer::CastBarred);
        assert_eq!(pointer_over(true, true), Pointer::Heal);
        assert_eq!(pointer_over(true, false), Pointer::HealBarred);
    }

    #[test]
    fn one_that_retreats_turns_its_back() {
        for side in [Side::Player, Side::Enemy] {
            let ahead = arena::towards_enemy(side);
            let front = |facing: f32| Vec2::new(facing.sin(), facing.cos());
            assert!(front(stance(side, false)).dot(ahead.normalize()) > 0.999);
            assert!(front(stance(side, true)).dot(ahead.normalize()) < -0.999);
        }
    }

    #[test]
    fn those_who_leave_go_one_after_another() {
        let mut ticks = VecDeque::from([
            Tick::Held(1),
            Tick::Retreats(2),
            Tick::Fled(0),
            Tick::Fled(3),
            Tick::Held(4),
        ]);
        assert_eq!(next_shown(&mut ticks), [Tick::Held(1), Tick::Retreats(2)]);
        assert_eq!(next_shown(&mut ticks), [Tick::Fled(0)]);
        assert_eq!(next_shown(&mut ticks), [Tick::Fled(3)]);
        assert_eq!(next_shown(&mut ticks), [Tick::Held(4)]);
        assert!(next_shown(&mut ticks).is_empty());
    }

    #[test]
    fn the_orders_have_a_seat_each() {
        let mut seats: Vec<usize> = ORDER_SEATS.into_iter().map(seat_of).collect();
        assert_eq!(seat_of(MANUAL), seat_of(AUTO), "one shows at a time");
        seats.sort_unstable();
        assert_eq!(seats, [0, 1, 2, 3]);
    }

    #[test]
    fn a_corner_shows_whom_the_fight_is_about() {
        let one = |side, leads, stands| Shown {
            side,
            leads,
            stands,
        };
        let (player, enemy) = (Side::Player, Side::Enemy);
        let mut crowd = [
            one(player, false, true),
            one(player, true, true),
            one(enemy, false, false),
            one(enemy, false, true),
        ];
        // Acting, then pointed at, then struck, each on its own side only.
        assert_eq!(
            pick_faced(&crowd, enemy, [Some(2), Some(0), Some(3)]),
            Some(2)
        );
        assert_eq!(
            pick_faced(&crowd, player, [Some(2), Some(0), Some(3)]),
            Some(0)
        );
        assert_eq!(pick_faced(&crowd, enemy, [None, Some(0), Some(3)]), Some(3));
        // Else the leader; with it down (or none), whoever stands.
        assert_eq!(pick_faced(&crowd, player, [None; 3]), Some(1));
        crowd[1].stands = false;
        assert_eq!(pick_faced(&crowd, player, [None; 3]), Some(0));
        assert_eq!(pick_faced(&crowd, enemy, [None; 3]), Some(3));
        crowd[3].stands = false;
        assert_eq!(pick_faced(&crowd, enemy, [None; 3]), Some(2));
        assert_eq!(pick_faced(&[], enemy, [Some(4), None, None]), None);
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
            PICK_AID,
            PICK_LAST_AID,
            WAR_CRY,
            URGED,
            RETREATED,
            RETREATING,
            MISSED,
            WARDED_OFF,
            LOSES_TURN,
            NO_TARGET,
            AUTO_ON,
            GIVE_WOUNDED,
            GIVE_AFFLICTED,
            GIVE_OWN,
            GIVE_ENEMY,
            GIVE_STORM,
            NOT_NEEDED,
            HERO_USES,
            CURED,
            WARD_TAG,
            ARMOR_TAG,
        ]) {
            assert!(crate::game::locale::is_translated(text), "{text}");
        }
        for text in Ill::ALL.into_iter().flat_map(told_ill) {
            assert!(crate::game::locale::is_translated(text), "{text}");
        }
        assert_eq!(Language::Ukrainian.round(3), "Раунд 3");
        assert_eq!(Language::English.round(3), "Round 3");
        for item in items::all() {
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
    fn an_orders_name_stands_over_the_hub() {
        const {
            assert!(ORDER_NAME[0] - ORDER_NAME[1] / 2.0 > battle_frame::HUB_TOP);
        }
    }
}
