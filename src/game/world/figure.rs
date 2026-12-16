//! Figures on the world map: animated 3D models standing on it (the hero and
//! creatures). A [`FigureKind`] says what a figure looks like, which of its clips it
//! plays when, and how it fights; its model is loaded once ([`FigureModel`]) and shared
//! by every [`Figure`] of that kind.
//!
//! A figure idles in place, runs along a path it is given (turning to face where it
//! goes), and plays a strike or a flinch once when a battle asks, or falls and stays
//! lying; every change of clip blends from the pose on screen. Health persists between
//! battles.
//!
//! Frames, in order: model space (+Y up, front +Z, see `engine::model`) → normalized
//! (feet at the origin, rest height 1) → scaled to the kind's height in tiles, turned by
//! the figure's facing (0: front towards +z, the map's south; it keeps its turn when the
//! camera turns) and placed on its map point in the world (see
//! `engine::scene::iso_camera`) → the camera's clip space. The figures are lit in the
//! camera's view frame, like the scenery.
//!
//! Art, with the LICENSE.txt beside each: the knight is `models/hero/knight.fbx`
//! ("LowPoly Animated Knight" by Quaternius, CC0). Other models are used when present but
//! not published with the game, their licenses not allowing it or unknown: the paladin
//! `models/hero/paladin.fbx` (Mixamo's paladin, downloaded clips merged in Blender),
//! the user's Meshy AI characters (`models/aegis_knight/`, rigged by Meshy, and five
//! rigged in Blender, see [`standing`]),
//! `models/hero/sword_and_shield_run.fbx` (a Mixamo character, a loader test fixture) and
//! `models/dragon/dragon.fbx` ("BGE Dragon 2.0" by 3DHaupt); a map shows no figure whose
//! model a checkout lacks, and tests that need them skip without them.

use std::collections::VecDeque;
use std::f32::consts::{PI, TAU};
use std::path::Path;
use std::rc::Rc;

use glam::{Mat4, Vec2, Vec3};

use super::battle::{Affliction, Aid, Effect, Fighter, Reach, Side};
use super::experience::{self, Rank};
use super::items::{self, Gear, Item, Use};
use super::relief::Relief;
use super::skills::{self, Skill};
use super::squad::{Cell, Member, Squad};
use crate::engine::model::fbx::{self, LoadOptions};
use crate::engine::model::{Animator, ModelError, SkinnedModel};
use crate::engine::render::scene_renderer::{ModelId, SceneFrame, SceneRenderer};
use crate::engine::scene::iso_camera::{IsoCamera, START_YAW};

/// What a kind of figure looks like on the map, the clips it plays and how it fights.
#[derive(Debug)]
pub struct FigureKind {
    /// Its name as the interface shows it (English, translated by the locale).
    pub name: &'static str,
    /// The model, relative to the assets directory.
    pub model: &'static str,
    /// Looped while the figure has nothing else to do; `None` keeps the rest pose.
    pub idle: Option<&'static str>,
    /// Looped while it walks a path (on the spot: the figure moves itself).
    pub run: Option<&'static str>,
    /// Played once to strike, and how many seconds into it the blow lands.
    pub attack: Option<(&'static str, f32)>,
    /// Played once when struck.
    pub hit: Option<&'static str>,
    /// Played once when it falls, ending lying down (without one it sinks into the
    /// ground).
    pub death: Option<&'static str>,
    /// A picture of the figure for the battle screen (relative to the assets
    /// directory); optional.
    pub portrait: Option<&'static str>,
    /// Rest-pose height, in tiles. Figures are not to scale with the scenery: the map
    /// shows a man nearly as tall as a tree.
    pub height_tiles: f32,
    /// Turn about +Y away from facing the viewer as the camera starts, until it first
    /// turns somewhere; negative turns it to the screen's left.
    pub facing: f32,
    /// Battle: health when whole, and the smallest and largest damage of a blow.
    pub health: u32,
    pub damage: [u32; 2],
    /// A large creature fills both places of its lane in a squad and counts two
    /// towards leadership (see [`super::squad`]).
    pub large: bool,
    /// Battle: the higher, the earlier it acts in a round; and whom its attack reaches.
    pub initiative: u32,
    pub reach: Reach,
    /// Experience to fill its bar at the first level (see [`super::experience`]).
    pub experience: u32,
    /// Experience the victors share when it falls (at the first level), and the gold
    /// the player takes for it.
    pub worth: u32,
    pub gold: u32,
    /// The next kind of its branch, which a full bar makes it; `None` at the end of
    /// its branch.
    pub upgrade: Option<&'static FigureKind>,
    /// Battle: what its blows do besides damage, and what it may do for its own side
    /// instead of striking (at the first level).
    pub affliction: Option<Affliction>,
    pub aid: Option<Aid>,
}

/// Mixamo's paladin with sword and shield: idles, runs, strikes, reels from a blow to
/// the head and falls on its back.
pub static PALADIN: FigureKind = FigureKind {
    name: "Paladin",
    model: "models/hero/paladin.fbx",
    idle: Some("Idle"),
    run: Some("Run"),
    // The sword arm is fastest 0.83 s in: the blow lands then.
    attack: Some(("Attack", 0.85)),
    hit: Some("Hit"),
    death: Some("Death"),
    portrait: Some("models/hero/paladin_portrait.webp"),
    height_tiles: 0.85,
    facing: 0.4,
    health: 100,
    damage: [18, 28],
    large: false,
    initiative: 50,
    reach: Reach::Melee,
    experience: 150,
    worth: 60,
    gold: 60,
    upgrade: None,
    affliction: None,
    // A paladin's prayer mends a wounded fighter of its squad.
    aid: Some(Aid::Heal(30)),
};

/// The Azure Aegis Knight (the user's Meshy AI character): runs with its own clip; its
/// idle, strike, flinch and fall are the paladin's, retargeted onto it (see its folder's
/// SOURCES.md).
pub static AEGIS_KNIGHT: FigureKind = FigureKind {
    name: "Aegis Knight",
    model: "models/aegis_knight/aegis_knight.fbx",
    idle: Some("Idle"),
    run: Some("Run"),
    attack: Some(("Attack", 0.85)),
    hit: Some("Hit"),
    death: Some("Death"),
    portrait: Some("models/aegis_knight/aegis_knight_portrait.webp"),
    height_tiles: 0.85,
    facing: 0.4,
    health: 100,
    damage: [18, 28],
    large: false,
    initiative: 50,
    reach: Reach::Melee,
    experience: 100,
    worth: 35,
    gold: 30,
    upgrade: Some(&GILDED_AEGIS),
    affliction: None,
    aid: None,
};

/// One of the user's Meshy AI characters made without a skeleton (see each folder's
/// SOURCES.md), rigged in Blender: root at the feet, torso from the waist and head from
/// the neck (weights by height, so the pose, cloak and robe all follow), plus the arm
/// that holds its weapon with the weapon itself (both arms for the dancer's two blades,
/// the staff from the harbinger's hand). Five clips: it breathes and looks about, bobs
/// as it runs, strikes with its own weapon (an axe chop, a sword cut, a halberd chop, a
/// staff levelled at the foe, two blade slashes; the blow lands 0.75 s in), reels back
/// when struck and falls on its back.
const fn standing(
    name: &'static str,
    model: &'static str,
    portrait: &'static str,
    initiative: u32,
) -> FigureKind {
    FigureKind {
        name,
        model,
        idle: Some("Idle"),
        run: Some("Run"),
        attack: Some(("Attack", 0.75)),
        hit: Some("Hit"),
        death: Some("Death"),
        portrait: Some(portrait),
        height_tiles: 0.85,
        facing: 0.4,
        health: 100,
        damage: [18, 28],
        large: false,
        initiative,
        reach: Reach::Melee,
        experience: 120,
        worth: 45,
        gold: 40,
        upgrade: None,
        affliction: None,
        aid: None,
    }
}

/// An orc warlord with an axe; its war cry makes its whole squad strike harder.
pub static IRONBOUND_WARLORD: FigureKind = FigureKind {
    aid: Some(Aid::WarCry {
        percent: 25,
        turns: 2,
    }),
    experience: 150,
    worth: 60,
    gold: 60,
    ..standing(
        "Ironbound Warlord",
        "models/ironbound_warlord/ironbound_warlord.fbx",
        "models/ironbound_warlord/ironbound_warlord_portrait.webp",
        50,
    )
};
/// A gilded knight with sword and shield: what an Aegis Knight becomes with
/// experience, so sturdier and harder-hitting.
pub static GILDED_AEGIS: FigureKind = FigureKind {
    health: 125,
    damage: [22, 32],
    experience: 160,
    worth: 55,
    gold: 50,
    ..standing(
        "Gilded Aegis",
        "models/gilded_aegis/gilded_aegis.fbx",
        "models/gilded_aegis/gilded_aegis_portrait.webp",
        50,
    )
};
/// A stone-armored sentinel with a spear and a tower shield: slow, and the sturdiest;
/// a blow of its shield may stun a foe for a turn.
pub static STONEBOUND_SENTINEL: FigureKind = FigureKind {
    health: 130,
    affliction: Some(Affliction::Paralysis { chance: 50 }),
    ..standing(
        "Stonebound Sentinel",
        "models/stonebound_sentinel/stonebound_sentinel.fbx",
        "models/stonebound_sentinel/stonebound_sentinel_portrait.webp",
        35,
    )
};
/// A horned, robed caster with a staff: its fire falls on the whole enemy squad, each
/// blow weaker than a sword's.
pub static CRIMSON_HARBINGER: FigureKind = FigureKind {
    health: 80,
    damage: [10, 16],
    reach: Reach::Magic,
    ..standing(
        "Crimson Harbinger",
        "models/crimson_harbinger/crimson_harbinger.fbx",
        "models/crimson_harbinger/crimson_harbinger_portrait.webp",
        40,
    )
};
/// A dark elf with two curved blades, poisoned.
pub static UNDERDARK_BLADE_DANCER: FigureKind = FigureKind {
    gold: 50,
    affliction: Some(Affliction::Poison {
        damage: 6,
        turns: 3,
    }),
    ..standing(
        "Underdark Blade Dancer",
        "models/underdark_blade_dancer/underdark_blade_dancer.fbx",
        "models/underdark_blade_dancer/underdark_blade_dancer_portrait.webp",
        60,
    )
};

/// Every kind rigged with three bones, for tests.
#[cfg(test)]
const STANDING: [&FigureKind; 5] = [
    &IRONBOUND_WARLORD,
    &GILDED_AEGIS,
    &STONEBOUND_SENTINEL,
    &CRIMSON_HARBINGER,
    &UNDERDARK_BLADE_DANCER,
];

/// A low-poly knight, standing idle (its file also holds walking, running, sword and
/// death clips).
pub static KNIGHT: FigureKind = FigureKind {
    name: "Knight",
    model: "models/hero/knight.fbx",
    idle: Some("Idle"),
    run: None,
    attack: None,
    hit: None,
    death: None,
    portrait: None,
    height_tiles: 0.85,
    facing: -0.4,
    health: 100,
    damage: [15, 25],
    large: false,
    initiative: 50,
    reach: Reach::Melee,
    experience: 100,
    worth: 35,
    gold: 30,
    upgrade: None,
    affliction: None,
    aid: None,
};

/// A dragon resting on the map ("Idel_New" is the file's own spelling). The model's
/// head points along +X, so a turn of about -127° brings it towards the viewer and the
/// screen's left.
pub static DRAGON: FigureKind = FigureKind {
    name: "Dragon",
    model: "models/dragon/dragon.fbx",
    idle: Some("Idel_New"),
    run: None,
    attack: None,
    hit: None,
    death: None,
    portrait: None,
    height_tiles: 1.0,
    facing: -2.2,
    health: 300,
    damage: [30, 45],
    large: true,
    initiative: 35,
    reach: Reach::Magic,
    experience: 300,
    worth: 150,
    gold: 200,
    upgrade: None,
    affliction: None,
    aid: None,
};

/// Every name [`kind_named`] knows.
const KIND_NAMES: [&str; 9] = [
    "paladin",
    "aegis_knight",
    "ironbound_warlord",
    "gilded_aegis",
    "stonebound_sentinel",
    "crimson_harbinger",
    "underdark_blade_dancer",
    "knight",
    "dragon",
];

/// The name [`kind_named`] gives `kind` by (for saves).
pub fn kind_name(kind: &'static FigureKind) -> Option<&'static str> {
    KIND_NAMES
        .into_iter()
        .find(|name| kind_named(name).is_some_and(|named| std::ptr::eq(named, kind)))
}

/// The kind a map's `scenery.toml` names in `[[figures]] kind`. Kinds are statics, not
/// constants, so that each has one address: the world screen tells them apart by it.
pub fn kind_named(name: &str) -> Option<&'static FigureKind> {
    match name {
        "paladin" => Some(&PALADIN),
        "aegis_knight" => Some(&AEGIS_KNIGHT),
        "ironbound_warlord" => Some(&IRONBOUND_WARLORD),
        "gilded_aegis" => Some(&GILDED_AEGIS),
        "stonebound_sentinel" => Some(&STONEBOUND_SENTINEL),
        "crimson_harbinger" => Some(&CRIMSON_HARBINGER),
        "underdark_blade_dancer" => Some(&UNDERDARK_BLADE_DANCER),
        "knight" => Some(&KNIGHT),
        "dragon" => Some(&DRAGON),
        _ => None,
    }
}

/// Where the feet stand inside a tile (tile units from its north-west corner).
const FEET_IN_TILE: Vec2 = Vec2::new(0.5, 0.5);
/// Walking speed, tiles per second.
const RUN_SPEED: f32 = 2.2;
/// How quickly a figure turns to face where it goes (1/s, exponential; frame-rate
/// independent).
const TURN_SHARPNESS: f32 = 12.0;
/// Seconds over which one clip hands over to the next.
const CROSS_FADE: f32 = 0.2;
/// A fallen figure sinks into the ground over this many seconds.
const SINK_TIME: f32 = 1.4;

/// The middle of `tile`, as a map point.
pub fn tile_center(tile: (usize, usize)) -> Vec2 {
    Vec2::new(tile.0 as f32, tile.1 as f32) + FEET_IN_TILE
}

/// The facing (turn about +Y) that points a figure's front from `from` towards `to`
/// (map points); `None` when they coincide.
pub fn facing_towards(from: Vec2, to: Vec2) -> Option<f32> {
    let along = to - from;
    // Front +Z turned by `a` about +Y points to (sin a, cos a) in map (x, y).
    (along.length_squared() > 1e-8).then(|| along.x.atan2(along.y))
}

/// A kind's model, loaded and uploaded once and shared by its figures.
pub struct FigureModel {
    kind: &'static FigureKind,
    model: SkinnedModel,
    gpu: ModelId,
    /// Normalized model space: feet at the origin, rest height 1.
    normalize: Mat4,
    /// How far the rest pose reaches sideways from the feet, in heights.
    half_width: f32,
    /// The kind's clips, found in the model.
    clips: Clips,
}

/// Clip indices of a kind's roles in its model.
#[derive(Debug, Clone, Copy, Default)]
struct Clips {
    idle: Option<usize>,
    run: Option<usize>,
    attack: Option<(usize, f32)>,
    hit: Option<usize>,
    death: Option<usize>,
}

impl Clips {
    fn find(kind: &FigureKind, model: &SkinnedModel, path: &Path) -> Self {
        let find = |name: Option<&str>| {
            let name = name?;
            let found = model.find_clip(name);
            if found.is_none() {
                tracing::warn!(path = %path.display(), clip = name, "clip not found");
            }
            found
        };
        Self {
            idle: find(kind.idle),
            run: find(kind.run),
            attack: kind
                .attack
                .and_then(|(name, impact)| Some((find(Some(name))?, impact))),
            hit: find(kind.hit),
            death: find(kind.death),
        }
    }
}

impl FigureModel {
    /// Reads `kind`'s model file: the slow part of loading, without the GPU, so it may
    /// run on any thread.
    pub fn read(kind: &'static FigureKind, assets_dir: &Path) -> Result<SkinnedModel, ModelError> {
        fbx::load_with(&assets_dir.join(kind.model), LoadOptions::default())
    }

    /// Reads the models of `kinds` side by side, a thread each, in `kinds`' order.
    pub fn read_all(
        kinds: &[&'static FigureKind],
        assets_dir: &Path,
    ) -> Vec<(&'static FigureKind, Result<SkinnedModel, ModelError>)> {
        std::thread::scope(|scope| {
            let reading: Vec<_> = kinds
                .iter()
                .map(|&kind| (kind, scope.spawn(move || Self::read(kind, assets_dir))))
                .collect();
            reading
                .into_iter()
                .map(|(kind, thread)| {
                    let model = thread.join().unwrap_or_else(|_| {
                        Err(ModelError::Invalid {
                            path: assets_dir.join(kind.model),
                            problem: "reading it failed unexpectedly".into(),
                        })
                    });
                    (kind, model)
                })
                .collect()
        })
    }

    /// Puts `model`, as [`Self::read`] gave it for `kind`, on the GPU.
    pub fn upload(
        kind: &'static FigureKind,
        assets_dir: &Path,
        model: Result<SkinnedModel, ModelError>,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &mut SceneRenderer,
    ) -> Result<Rc<Self>, ModelError> {
        let path = assets_dir.join(kind.model);
        let model = model?;
        let normalize = normalization(&model).ok_or_else(|| ModelError::Invalid {
            path: path.clone(),
            problem: "the model has no height".into(),
        })?;
        let size = model.bounds().size();
        let half_width = size.x.max(size.z) / size.y / 2.0;
        let clips = Clips::find(kind, &model, &path);
        let gpu = scene.create_model(device, queue, &model);
        Ok(Rc::new(Self {
            kind,
            model,
            gpu,
            normalize,
            half_width,
            clips,
        }))
    }

    pub fn kind(&self) -> &'static FigureKind {
        self.kind
    }

    /// Frees the GPU copy; figures of this model draw nothing afterwards.
    pub fn release(&self, scene: &mut SceneRenderer) {
        scene.release_model(self.gpu);
    }
}

pub struct Figure {
    model: Rc<FigureModel>,
    animator: Animator,
    /// Map point the feet stand on.
    position: Vec2,
    /// Turn about +Y (radians; 0: front towards +z), and the turn it is heading for.
    facing: f32,
    facing_target: f32,
    /// Map points still to walk through, the next first.
    path: VecDeque<Vec2>,
    /// A clip played once, and the seconds it has played.
    once: Option<(usize, f32)>,
    /// Seconds since it started sinking (fallen, a kind without a death clip), if it
    /// has.
    sinking: Option<f32>,
    /// It has fallen: its death clip plays and holds; nothing else plays after.
    fallen: bool,
    /// The player commands this figure.
    pub player: bool,
    /// Health left (at most [`Self::max_health`]).
    pub health: u32,
    /// Its level and experience (see [`super::experience`]).
    pub rank: Rank,
    /// Movement points left this turn (see [`super::turns`]).
    pub moves: u32,
    /// The units it leads, and where it stands among them.
    pub squad: Squad,
    /// The skills it has learned (see [`super::skills`]), in the order learned.
    pub skills: Vec<Skill>,
    /// Levels it has gained without choosing a skill for them yet.
    pub skill_picks: u32,
    /// The items it wears and carries (see [`super::items`]); change what it wears with
    /// [`Self::wear`] and [`Self::take_off`], which keep its health and leadership in
    /// step.
    pub gear: Gear,
}

impl Figure {
    /// A figure standing in the middle of `tile`, idling, whole, leading nobody (from
    /// the front line's middle).
    pub fn new(model: Rc<FigureModel>, tile: (usize, usize), player: bool) -> Self {
        let mut animator = Animator::new(&model.model);
        if let Some(idle) = model.clips.idle {
            animator.play(idle);
        }
        let facing = START_YAW + model.kind.facing;
        Self {
            animator,
            position: tile_center(tile),
            facing,
            facing_target: facing,
            path: VecDeque::new(),
            once: None,
            sinking: None,
            fallen: false,
            player,
            health: model.kind.health,
            rank: Rank::FIRST,
            moves: super::turns::MOVE_POINTS,
            squad: Squad::new(model.kind, Cell::FRONT_MIDDLE),
            skills: Vec::new(),
            skill_picks: 0,
            gear: Gear::default(),
            model,
        }
    }

    pub fn kind(&self) -> &'static FigureKind {
        self.model.kind
    }

    /// Its health when whole, at its level, with its skills and the items it wears.
    pub fn max_health(&self) -> u32 {
        let base = experience::at_level(self.model.kind.health, self.rank.level);
        skills::more(skills::hero_health(base, &self.skills), self.gear.health())
    }

    /// The movement points it gets each turn.
    pub fn move_points(&self) -> u32 {
        skills::move_points(&self.skills) + self.gear.moves()
    }

    /// It as a fighter of `side` in battle: at its level, with its health, its skills
    /// and the items it wears.
    pub fn fighter(&self, side: Side) -> Fighter {
        let mut fighter = Fighter::of(
            self.kind(),
            self.rank.level,
            side,
            self.squad.leader_cell(),
            self.health,
        );
        skills::strengthen(&mut fighter, &self.skills, true);
        items::strengthen(&mut fighter, &self.gear);
        fighter.health = self.health.min(fighter.max_health);
        fighter.supplies = self.gear.supplies();
        fighter
    }

    /// Puts on the item at `index` of its bag (see [`Gear::wear`]); refused (with the
    /// reason) if the item it takes off gives leadership its squad needs.
    pub fn wear(&mut self, index: usize) -> Result<(), &'static str> {
        self.regear(|gear| gear.wear(index).is_some())
    }

    /// Takes off the item worn at `place` (see [`Gear::take_off`]); refused (with the
    /// reason) if it gives leadership the squad needs.
    pub fn take_off(&mut self, place: usize) -> Result<(), &'static str> {
        self.regear(|gear| gear.take_off(place))
    }

    /// Takes `items` won in battle: the player's hero into its bag (the player chooses
    /// what to wear), another wears those it has places for.
    /// Drinks the healing potion at `index` of its bag for `member` of its squad (on
    /// the map): it gets the potion's health back, never above whole. Returns the
    /// health it got; refused (with the reason) for another item or a whole member.
    pub fn drink(&mut self, index: usize, member: Member) -> Result<u32, &'static str> {
        let Some(&item) = self.gear.bag().get(index) else {
            return Err(items::IN_BATTLE_ONLY);
        };
        let Use::Supply(Effect::Heal(amount)) = item.kind else {
            return Err(items::IN_BATTLE_ONLY);
        };
        let healed = match member {
            Member::Leader => {
                let whole = self.max_health();
                let healed = amount.min(whole.saturating_sub(self.health));
                self.health += healed;
                healed
            }
            Member::Unit(unit) => self.squad.heal(unit, amount),
        };
        if healed == 0 {
            return Err(items::WHOLE);
        }
        self.gear.take(index);
        Ok(healed)
    }

    pub fn take_trophies(&mut self, items: Vec<&'static Item>) {
        for item in items {
            if self.player {
                self.gear.carry(item);
            } else {
                self.gear.give(item);
            }
        }
        self.squad.set_extra_leadership(self.gear.leadership());
    }

    /// Changes its gear with `change` (which says whether it changed anything), unless
    /// its squad would then need more leadership than it has. Its health keeps its share
    /// of the whole (see [`items::rescaled`]); a change of movement shows next turn.
    fn regear(&mut self, change: impl FnOnce(&mut Gear) -> bool) -> Result<(), &'static str> {
        let mut gear = self.gear.clone();
        if !change(&mut gear) {
            return Ok(());
        }
        if self.squad.used() > self.squad.leadership_with(gear.leadership()) {
            return Err(items::NO_LEADERSHIP);
        }
        let before = self.max_health();
        self.gear = gear;
        self.squad.set_extra_leadership(self.gear.leadership());
        self.health = items::rescaled(self.health, before, self.max_health());
        Ok(())
    }

    /// Learns `skill` for one of the levels it has gained (a skill it knows already
    /// is not learned twice). Health that toughness adds comes whole.
    pub fn learn(&mut self, skill: Skill) {
        self.skill_picks = self.skill_picks.saturating_sub(1);
        if self.skills.contains(&skill) {
            return;
        }
        let before = self.max_health();
        self.skills.push(skill);
        let gained = self.max_health().saturating_sub(before);
        self.health = self.health.saturating_add(gained).min(self.max_health());
    }

    /// The map point its feet stand on.
    pub fn position(&self) -> Vec2 {
        self.position
    }

    /// The tile its feet stand on (a walking figure: the one it is crossing).
    pub fn tile(&self) -> (usize, usize) {
        let at = self.position.max(Vec2::ZERO);
        (at.x as usize, at.y as usize)
    }

    /// Walks through `points` (map points, in order), running and turning to face the
    /// way; an empty list stops it where it is.
    pub fn walk(&mut self, points: impl IntoIterator<Item = Vec2>) {
        self.path = points.into_iter().collect();
        self.choose_clip();
    }

    pub fn is_walking(&self) -> bool {
        !self.path.is_empty()
    }

    /// Stands it on map point `position` at once, facing `facing` (stopping any walk).
    pub fn place(&mut self, position: Vec2, facing: f32) {
        self.position = position;
        self.facing = facing;
        self.facing_target = facing;
        self.path.clear();
        self.choose_clip();
    }

    /// The facing it has now.
    pub fn facing(&self) -> f32 {
        self.facing
    }

    /// Plays its strike once; the seconds until the blow lands and until the strike is
    /// over. `None` for a kind that cannot strike.
    pub fn strike(&mut self) -> Option<(f32, f32)> {
        let (clip, impact) = self.model.clips.attack?;
        let duration = self.model.model.clips()[clip].duration;
        self.play_once(clip);
        Some((impact.min(duration), duration))
    }

    /// Plays its flinch once, if its kind has one.
    pub fn flinch(&mut self) {
        if let Some(clip) = self.model.clips.hit {
            self.play_once(clip);
        }
    }

    /// It has fallen: plays its death clip once and stays lying (a kind without one
    /// sinks into the ground instead). The seconds until it lies still.
    pub fn fall(&mut self) -> f32 {
        if self.fallen {
            return 0.0;
        }
        self.fallen = true;
        self.once = None;
        self.path.clear();
        match self.model.clips.death {
            Some(clip) => {
                self.animator.cross_fade_and_hold(clip, CROSS_FADE);
                self.model.model.clips()[clip].duration
            }
            None => {
                self.sinking = Some(0.0);
                SINK_TIME
            }
        }
    }

    /// It gets back up after a fall (a leader whose squad won): standing and idling
    /// again.
    pub fn rise(&mut self) {
        if !self.fallen {
            return;
        }
        self.fallen = false;
        self.sinking = None;
        self.once = None;
        self.choose_clip();
    }

    /// Whether it has fallen and sunk out of sight.
    pub fn is_gone(&self) -> bool {
        self.sinking.is_some_and(|time| time >= SINK_TIME)
    }

    /// The world point just above its head, standing on `relief`.
    pub fn above_head(&self, relief: &Relief) -> Vec3 {
        let feet = self.feet(relief);
        feet + Vec3::Y * self.model.kind.height_tiles * 1.1
    }

    fn play_once(&mut self, clip: usize) {
        self.once = Some((clip, 0.0));
        self.animator.cross_fade(clip, CROSS_FADE, true);
    }

    /// The clip its state asks for: a strike or flinch in progress, else running while
    /// it walks, else idling; a fallen figure keeps its death clip.
    fn choose_clip(&mut self) {
        if self.fallen {
            return;
        }
        let clips = self.model.clips;
        let wanted = match self.once {
            Some((clip, _)) => Some(clip),
            None if self.is_walking() => clips.run.or(clips.idle),
            None => clips.idle,
        };
        if let Some(clip) = wanted {
            self.animator.cross_fade(clip, CROSS_FADE, false);
        }
    }

    pub fn update(&mut self, dt: f32) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        self.walk_on(dt);
        if let Some((clip, played)) = self.once.as_mut() {
            *played += dt;
            // Hand back before the clip's end, so the fade never shows it wrap round.
            let duration = self.model.model.clips()[*clip].duration;
            if *played >= duration - CROSS_FADE {
                self.once = None;
                self.choose_clip();
            }
        }
        if let Some(time) = self.sinking.as_mut() {
            *time = (*time + dt).min(SINK_TIME);
        }
        let turn = wrap_angle(self.facing_target - self.facing);
        self.facing += turn * (1.0 - (-TURN_SHARPNESS * dt).exp());
        self.animator.advance(&self.model.model, dt);
    }

    /// Moves along the path by `dt` seconds of running.
    fn walk_on(&mut self, dt: f32) {
        let mut step = RUN_SPEED * dt;
        while let Some(&next) = self.path.front() {
            let along = next - self.position;
            let distance = along.length();
            if let Some(facing) = facing_towards(self.position, next) {
                self.facing_target = facing;
            }
            if step < distance {
                self.position += along / distance * step;
                return;
            }
            step -= distance;
            self.position = next;
            self.path.pop_front();
            if self.path.is_empty() {
                self.choose_clip();
            }
        }
    }

    /// The world point its feet stand on, on `relief` (lower while it sinks).
    pub fn feet(&self, relief: &Relief) -> Vec3 {
        let sunk = self.sinking.map_or(0.0, |time| {
            let t = (time / SINK_TIME).clamp(0.0, 1.0);
            t * t * self.model.kind.height_tiles * 1.2
        });
        Vec3::new(
            self.position.x,
            relief.height(self.position.x, self.position.y) - sunk,
            self.position.y,
        )
    }

    /// Queues the figure for the 3D layer, standing on `relief`, unless it is off
    /// screen or gone. True when queued.
    pub fn draw(&mut self, camera: &IsoCamera, relief: &Relief, frame: &mut SceneFrame) -> bool {
        if self.is_gone() {
            return false;
        }
        let feet = self.feet(relief);
        let screen = camera.point_to_screen(feet);
        let viewport = camera.viewport();
        let height = self.model.kind.height_tiles;
        // Generous screen bounds: a height up, a rest-pose half width (plus a margin for
        // the animation) sideways, in pixels at this zoom.
        let reach = camera.zoom() * height * (1.0 + self.model.half_width) * 1.5;
        if screen.x + reach < 0.0
            || screen.x - reach > viewport.x
            || screen.y + reach < 0.0
            || screen.y - reach > viewport.y
        {
            return false;
        }
        let turn = Mat4::from_rotation_y(self.facing);
        let world_from_model = world_from_model(feet, height, turn) * self.model.normalize;
        let clip_from_model = camera.clip_from_world() * world_from_model;
        let light_from_model = camera.view_rotation() * turn;
        let joints = self.animator.joint_matrices(&self.model.model);
        frame.push(self.model.gpu, clip_from_model, light_from_model, joints);
        true
    }
}

/// `angle` brought into -π..π.
fn wrap_angle(angle: f32) -> f32 {
    if !angle.is_finite() {
        return 0.0;
    }
    (angle + PI).rem_euclid(TAU) - PI
}

/// Normalized space → world: `height` tiles tall, turned by `turn`, feet on world point
/// `feet`.
fn world_from_model(feet: Vec3, height: f32, turn: Mat4) -> Mat4 {
    Mat4::from_translation(feet) * turn * Mat4::from_scale(Vec3::splat(height))
}

/// Model space → normalized space: the rest pose's feet (lowest point, horizontal center)
/// at the origin and its height scaled to 1. `None` for a flat model.
pub fn normalization(model: &SkinnedModel) -> Option<Mat4> {
    let bounds = model.bounds();
    let height = bounds.size().y;
    if !(height > 1e-6 && height.is_finite()) {
        return None;
    }
    let center = (bounds.min + bounds.max) / 2.0;
    let feet = Vec3::new(center.x, bounds.min.y, center.z);
    Some(Mat4::from_scale(Vec3::splat(1.0 / height)) * Mat4::from_translation(-feet))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_is_found_by_the_name_it_is_saved_by() {
        for name in KIND_NAMES {
            let kind = kind_named(name).expect(name);
            assert_eq!(kind_name(kind), Some(name));
        }
        assert!(kind_named("griffin").is_none());
    }

    fn load(kind: &FigureKind) -> SkinnedModel {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join(kind.model);
        fbx::load_with(&path, LoadOptions::default()).unwrap()
    }

    /// The model of `kind` if this checkout has it (some are not published).
    fn load_if_present(kind: &FigureKind) -> Option<SkinnedModel> {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join(kind.model);
        if !path.is_file() {
            eprintln!("skipped: {} is not in this checkout", kind.model);
            return None;
        }
        Some(fbx::load_with(&path, LoadOptions::default()).unwrap())
    }

    fn distinct_colors(model: &SkinnedModel) -> Vec<[u32; 3]> {
        let mut colors: Vec<[u32; 3]> = model
            .vertices()
            .iter()
            .map(|v| v.color.map(|c| (c * 1000.0).round() as u32))
            .collect();
        colors.sort_unstable();
        colors.dedup();
        colors
    }

    #[test]
    fn the_paladin_loads_textured_with_its_five_clips() {
        let Some(model) = load_if_present(&PALADIN) else {
            return;
        };
        // Body, helmet, sword and shield, weighted to Mixamo's skeleton.
        assert!((1..=128).contains(&model.joints().len()));
        // The five merged clips, as long as the downloads (60 frames a second there).
        assert_eq!(model.clips().len(), 5);
        for (name, frames) in [
            ("Idle", 152.0),
            ("Attack", 136.0),
            ("Run", 47.0),
            ("Hit", 86.0),
            ("Death", 131.0),
        ] {
            let clip = &model.clips()[model.find_clip(name).unwrap_or_else(|| panic!("{name}"))];
            assert!(
                (clip.duration - frames / 60.0).abs() < 0.02,
                "{name}: {}",
                clip.duration
            );
            assert!(!clip.tracks.is_empty(), "{name}");
        }
        // Its kind finds every role's clip, and the blow lands within the strike.
        let clips = Clips::find(&PALADIN, &model, Path::new(PALADIN.model));
        let (attack, impact) = clips.attack.unwrap();
        assert!(impact < model.clips()[attack].duration);
        assert!(clips.idle.is_some() && clips.run.is_some() && clips.hit.is_some());
        assert!(clips.death.is_some());
        // The color texture beside the file (WebP), 2048² there, scaled down.
        assert_eq!(model.textures().len(), 1);
        let texture = &model.textures()[0].image;
        assert_eq!((texture.width, texture.height), (1024, 1024));
        assert!(model.vertices().iter().all(|v| v.texture_weight > 0.0));
    }

    #[test]
    fn the_paladin_stands_upright_facing_the_viewer() {
        let Some(model) = load_if_present(&PALADIN) else {
            return;
        };
        // Its rest pose is a T-pose holding sword and shield, as wide as it is tall; the
        // feet are on the ground.
        let bounds = model.bounds();
        let size = bounds.size();
        assert!(size.y > 1.5 && size.y < 2.0, "{size}");
        assert!(bounds.min.y.abs() < size.y * 0.05, "{bounds:?}");
        // Facing +Z: the toes are in front of the ankles.
        let position = |name: &str| {
            let node = model.nodes().iter().position(|node| node.name == name);
            world_translation(&model, node.unwrap_or_else(|| panic!("{name}")))
        };
        for side in ["Left", "Right"] {
            let toe = position(&format!("mixamorig:{side}ToeBase"));
            let ankle = position(&format!("mixamorig:{side}Foot"));
            assert!(toe.z > ankle.z + size.y * 0.03, "{side}: {toe} vs {ankle}");
        }
    }

    #[test]
    fn the_paladins_clips_move_the_figure_but_keep_it_in_place() {
        if let Some(model) = load_if_present(&PALADIN) {
            for clip in ["Idle", "Attack", "Run", "Hit"] {
                assert_animates_in_place(&model, clip);
            }
        }
    }

    #[test]
    fn the_aegis_knight_loads_with_its_own_and_borrowed_clips() {
        let Some(model) = load_if_present(&AEGIS_KNIGHT) else {
            return;
        };
        assert!((1..=128).contains(&model.joints().len()));
        // Its own run and walk, and the paladin's four retargeted (as long as theirs).
        assert_eq!(model.clips().len(), 6);
        for (name, frames) in [
            ("Run", 38.0),
            ("Walk", 62.0),
            ("Idle", 152.0),
            ("Attack", 136.0),
            ("Hit", 86.0),
            ("Death", 131.0),
        ] {
            let clip = &model.clips()[model.find_clip(name).unwrap_or_else(|| panic!("{name}"))];
            assert!(
                (clip.duration - frames / 60.0).abs() < 0.02,
                "{name}: {}",
                clip.duration
            );
        }
        let clips = Clips::find(&AEGIS_KNIGHT, &model, Path::new(AEGIS_KNIGHT.model));
        assert!(clips.idle.is_some() && clips.run.is_some() && clips.attack.is_some());
        assert!(clips.hit.is_some() && clips.death.is_some());
        // Standing in its rest pose on the ground; the color texture beside the file.
        let size = model.bounds().size();
        assert!(size.y > 1.4 && size.y < 2.0, "{size}");
        assert!(model.bounds().min.y.abs() < size.y * 0.05);
        assert_eq!(model.textures().len(), 1);
        let texture = &model.textures()[0].image;
        assert_eq!((texture.width, texture.height), (1024, 1024));
        // The borrowed clips keep it on its feet, on the spot.
        for clip in ["Idle", "Attack", "Hit", "Run"] {
            assert_animates_in_place(&model, clip);
        }
    }

    #[test]
    fn the_rigged_characters_load_light_upright_and_animated() {
        for kind in STANDING {
            let Some(model) = load_if_present(kind) else {
                continue;
            };
            // Decimated for the map (a few faces cut where a weapon touched the body),
            // root, torso and head plus the arms and weapon that strike, its base color
            // beside it.
            assert!(model.indices().len() / 3 <= 40_000, "{}", kind.model);
            assert!((4..=5).contains(&model.joints().len()), "{}", kind.model);
            assert_eq!(model.textures().len(), 1, "{}", kind.model);
            // Its five clips, each role found; the blow lands within the strike.
            assert_eq!(model.clips().len(), 5, "{}", kind.model);
            for (name, seconds) in [
                ("Idle", 4.0),
                ("Run", 0.7),
                ("Attack", 1.6),
                ("Hit", 1.0),
                ("Death", 1.8),
            ] {
                let clip =
                    &model.clips()[model.find_clip(name).unwrap_or_else(|| panic!("{name}"))];
                assert!(
                    (clip.duration - seconds).abs() < 0.02,
                    "{name}: {}",
                    clip.duration
                );
            }
            let clips = Clips::find(kind, &model, Path::new(kind.model));
            let (attack, impact) = clips.attack.unwrap();
            assert!(impact < model.clips()[attack].duration);
            assert!(clips.idle.is_some() && clips.run.is_some());
            assert!(clips.hit.is_some() && clips.death.is_some());
            for clip in ["Idle", "Hit", "Run"] {
                assert_animates_in_place(&model, clip);
            }
            // The strike lunges forward, then ends where it began.
            let pose_at = |seconds: f32| {
                let mut animator = Animator::new(&model);
                animator.play(attack);
                animator.advance(&model, seconds);
                let joints = animator.joint_matrices(&model).to_vec();
                model.skinned_positions(&joints).collect::<Vec<Vec3>>()
            };
            let (start, end) = (pose_at(0.0), pose_at(model.clips()[attack].duration - 1e-3));
            let drift = start
                .iter()
                .zip(&end)
                .map(|(a, b)| a.distance(*b))
                .fold(0.0, f32::max);
            assert!(drift < 0.01, "{}: drift {drift}", kind.model);
            // The fall ends lying on its back: its mass low (the harbinger's flared robe
            // keeps it highest, its hem standing up like a disc), and nothing (a weapon
            // held across it, the sentinel's tower shield) higher than 60% of its
            // standing height.
            let mut animator = Animator::new(&model);
            animator.cross_fade_and_hold(clips.death.unwrap(), 0.0);
            animator.advance(&model, 5.0);
            let joints = animator.joint_matrices(&model).to_vec();
            let points: Vec<Vec3> = model.skinned_positions(&joints).collect();
            let height = model.bounds().size().y;
            let middle = points.iter().map(|p| p.y).sum::<f32>() / points.len() as f32;
            let top = points.iter().map(|p| p.y).fold(f32::MIN, f32::max);
            assert!(middle < height * 0.3, "{}: middle {middle}", kind.model);
            assert!(top < height * 0.6, "{}: top {top}", kind.model);
            // Standing on the origin, taller than deep.
            let bounds = model.bounds();
            let size = bounds.size();
            assert!(bounds.min.y.abs() < 1e-3, "{}: {bounds:?}", kind.model);
            assert!(size.y > size.z, "{}: {size}", kind.model);
            assert!(normalization(&model).is_some());
            let path = Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("assets")
                .join(kind.portrait.unwrap());
            assert!(path.is_file(), "{}", path.display());
        }
        for name in [
            "ironbound_warlord",
            "gilded_aegis",
            "stonebound_sentinel",
            "crimson_harbinger",
            "underdark_blade_dancer",
        ] {
            let kind = kind_named(name).unwrap();
            assert!(
                STANDING
                    .iter()
                    .any(|standing| std::ptr::eq(*standing, kind))
            );
        }
    }

    #[test]
    fn the_paladin_falls_and_stays_lying() {
        let Some(model) = load_if_present(&PALADIN) else {
            return;
        };
        let death = model.find_clip("Death").unwrap();
        let mut animator = Animator::new(&model);
        animator.play(model.find_clip("Idle").unwrap());
        animator.cross_fade_and_hold(death, CROSS_FADE);
        let height = model.bounds().size().y;
        let top = |animator: &mut Animator| {
            let joints = animator.joint_matrices(&model).to_vec();
            model
                .skinned_positions(&joints)
                .map(|p| p.y)
                .fold(f32::MIN, f32::max)
        };
        // Long after the clip's end it still lies: nothing higher than a third of the
        // standing height, the same pose as right at the end.
        animator.advance(&model, model.clips()[death].duration);
        let at_end = top(&mut animator);
        assert!(at_end < height / 3.0, "{at_end} of {height}");
        animator.advance(&model, 10.0);
        assert!((top(&mut animator) - at_end).abs() < 1e-4);
    }

    #[test]
    fn the_knight_loads_with_its_skeleton_and_clip() {
        let model = load(&KNIGHT);
        // One mesh weighted to the knight's 28 deforming bones.
        assert_eq!(model.joints().len(), 28);
        assert_eq!(model.indices().len(), 956 * 3);
        // Flat-shaded and low: few corners share a normal, so welding merges few.
        assert!(model.vertices().len() <= model.indices().len());
        // Twelve clips (idle, walk, run, sword, death…); the idle lasts 3⅓ s.
        assert_eq!(model.clips().len(), 12);
        let clip = &model.clips()[model.find_clip(KNIGHT.idle.unwrap()).unwrap()];
        assert!((clip.duration - 3.333).abs() < 0.01, "{}", clip.duration);
        assert!(!clip.tracks.is_empty());
        // One color per material (armor, skin, boots; linear RGB); no texture.
        assert_eq!(distinct_colors(&model).len(), 3);
        assert!(model.textures().is_empty());
        let weights_ok = model.vertices().iter().all(|v| {
            let total: f32 = v.weights.iter().sum();
            (total - 1.0).abs() < 1e-4
        });
        assert!(weights_ok);
    }

    #[test]
    fn the_knight_stands_upright_facing_the_viewer() {
        let model = load(&KNIGHT);
        let bounds = model.bounds();
        let size = bounds.size();
        // A standing figure, centered left-right, feet near the ground.
        assert!(size.y > size.z * 2.0, "{size}");
        assert!(bounds.min.y.abs() < size.y * 0.05, "{bounds:?}");
        assert!(
            (bounds.min.x + bounds.max.x).abs() < size.x * 0.05,
            "{bounds:?}"
        );
        // Facing +Z: the knee's pole target (where the knee bends towards) is in front
        // of the knee.
        let position = |name: &str| {
            let node = model.nodes().iter().position(|node| node.name == name);
            world_translation(&model, node.unwrap_or_else(|| panic!("{name}")))
        };
        let target = position("PoleTarget.L");
        let knee = position("LowerLeg.L");
        assert!(target.z > knee.z + 0.05, "{target} vs {knee}");
    }

    fn world_translation(model: &SkinnedModel, node: usize) -> Vec3 {
        let mut matrix = Mat4::IDENTITY;
        let mut current = Some(node);
        while let Some(index) = current {
            matrix = model.nodes()[index].rest.matrix() * matrix;
            current = model.nodes()[index].parent;
        }
        matrix.transform_point3(Vec3::ZERO)
    }

    #[test]
    fn the_knights_clip_moves_the_figure_but_keeps_it_in_place() {
        assert_animates_in_place(&load(&KNIGHT), KNIGHT.idle.unwrap());
    }

    fn assert_animates_in_place(model: &SkinnedModel, clip: &str) {
        let mut animator = Animator::new(model);
        animator.play(model.find_clip(clip).unwrap());
        let rest = model.bounds();
        let rest_positions: Vec<Vec3> = model
            .skinned_positions(Animator::new(model).joint_matrices(model))
            .collect();
        let centroid = |points: &[Vec3]| points.iter().copied().sum::<Vec3>() / points.len() as f32;
        let rest_center = centroid(&rest_positions);
        let mut moved = false;
        for _ in 0..20 {
            animator.advance(model, 0.17);
            let joints = animator.joint_matrices(model).to_vec();
            assert!(joints.iter().all(|m| m.is_finite()));
            let positions: Vec<Vec3> = model.skinned_positions(&joints).collect();
            // The clip stays on the spot: its mass shifts sideways by less than a fifth of
            // the height of the rest pose (it may crouch or lean).
            let shift = centroid(&positions) - rest_center;
            assert!(
                shift.x.hypot(shift.z) < rest.size().y * 0.2,
                "{clip}: shifted {shift}"
            );
            let lowest = positions.iter().map(|p| p.y).fold(f32::MAX, f32::min);
            assert!(
                (lowest - rest.min.y).abs() < rest.size().y * 0.1,
                "{clip}: feet stay on the ground ({lowest} vs {})",
                rest.min.y
            );
            moved |= positions
                .iter()
                .zip(&rest_positions)
                .any(|(a, b)| (*a - *b).length() > rest.size().y * 0.01);
        }
        assert!(moved, "{clip}: the clip animates");
    }

    #[test]
    fn the_dragon_loads_textured_with_its_clips() {
        let Some(model) = load_if_present(&DRAGON) else {
            return;
        };
        assert!(model.joints().len() > 64 && model.joints().len() <= 128);
        for clip in ["Fly_New", "Idel_New", "Run_New", "Walk_New"] {
            let index = model.find_clip(clip).unwrap_or_else(|| panic!("{clip}"));
            assert!(!model.clips()[index].tracks.is_empty(), "{clip}");
        }
        assert_eq!(
            model.textures().len(),
            1,
            "the color texture next to the model"
        );
        let texture = &model.textures()[0].image;
        // 4096x4096 in the file, scaled down.
        assert_eq!((texture.width, texture.height), (1024, 1024));
        let mut textured = model.vertices().iter().filter(|v| v.texture_weight > 0.0);
        assert!(textured.clone().count() > model.vertices().len() / 2);
        assert!(textured.all(|v| v.uv.iter().all(|c| (-0.01..=1.01).contains(c))));
    }

    #[test]
    fn normalized_figures_stand_on_the_origin_and_are_one_unit_tall() {
        let model = load(&KNIGHT);
        let normalize = normalization(&model).unwrap();
        let bounds = model.bounds();
        let low = normalize.transform_point3(Vec3::new(0.0, bounds.min.y, 0.0));
        let high = normalize.transform_point3(Vec3::new(0.0, bounds.max.y, 0.0));
        assert!(low.y.abs() < 1e-5 && (high.y - 1.0).abs() < 1e-5);
    }

    #[test]
    fn kinds_are_found_by_their_names() {
        assert!(std::ptr::eq(kind_named("paladin").unwrap(), &PALADIN));
        assert!(std::ptr::eq(
            kind_named("aegis_knight").unwrap(),
            &AEGIS_KNIGHT
        ));
        assert!(std::ptr::eq(kind_named("knight").unwrap(), &KNIGHT));
        assert!(std::ptr::eq(kind_named("dragon").unwrap(), &DRAGON));
        assert!(kind_named("griffin").is_none());
    }

    #[test]
    fn a_figure_stands_on_its_tile_at_its_height() {
        let feet = Vec3::new(23.5, 1.25, 14.5);
        let place = world_from_model(feet, 0.85, Mat4::from_rotation_y(0.7));
        assert!(place.transform_point3(Vec3::ZERO).abs_diff_eq(feet, 1e-5));
        let head = place.transform_point3(Vec3::Y);
        assert!(head.abs_diff_eq(Vec3::new(23.5, 2.1, 14.5), 1e-5));
        assert_eq!(tile_center((23, 14)), Vec2::new(23.5, 14.5));
    }

    #[test]
    fn facing_points_the_front_at_the_target() {
        let from = Vec2::new(5.0, 5.0);
        for to in [
            Vec2::new(8.0, 5.0),
            Vec2::new(5.0, 2.0),
            Vec2::new(3.0, 7.5),
        ] {
            let facing = facing_towards(from, to).unwrap();
            // The model's front (+Z) turned by the facing, in map (x, y).
            let front = Mat4::from_rotation_y(facing).transform_vector3(Vec3::Z);
            let along = (to - from).normalize();
            assert!(Vec2::new(front.x, front.z).abs_diff_eq(along, 1e-5), "{to}");
        }
        assert_eq!(facing_towards(from, from), None);
        // Turning takes the short way round.
        assert!((wrap_angle(3.0 * PI / 2.0) + PI / 2.0).abs() < 1e-5);
        assert!((wrap_angle(-0.25) + 0.25).abs() < 1e-6);
        assert_eq!(wrap_angle(f32::NAN), 0.0);
    }
}
