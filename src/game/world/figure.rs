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
//! A map shows no figure whose model a checkout lacks (models whose license does not
//! allow publishing them stay out of the repository, see `.gitignore`).

use std::collections::VecDeque;
use std::f32::consts::{PI, TAU};
use std::path::Path;
use std::rc::Rc;

use glam::{Mat4, Vec2, Vec3};

use super::battle::{Affliction, Aid, Drain, Effect, Fighter, Reach, Side, Source, Threat};
use super::data;
use super::death::{self, DeathEffect};
use super::experience::{self, Branches, Growth, Rank};
use super::items::{self, Change, Gear, Item, Use};
use super::relief::Relief;
use super::skills::{self, Skill};
use super::squad::{Cell, Member, Squad};
use super::turns::Owner;
use crate::engine::model::fbx::{self, LoadOptions};
use crate::engine::model::{Animator, ModelError, SkinnedModel};
use crate::engine::render::scene_renderer::{
    Crumbling, Halo, Look, ModelId, SceneFrame, SceneRenderer,
};
use crate::engine::scene::iso_camera::{IsoCamera, START_YAW};
use crate::engine::scene::stage_camera::StageCamera;
use crate::game::locale::Language;

/// What a kind of figure looks like on the map, the clips it plays and how it fights: an
/// entry of `assets/data/units.toml` (see [`super::data`]). Each has one address while the
/// game runs: the world screen tells them apart by it.
#[derive(Debug)]
pub struct FigureKind {
    /// How maps and saves name it.
    pub key: &'static str,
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
    /// Played once when it falls, ending lying down; without one it crumbles away and
    /// leaves its bones (see [`super::death`]), and this is what leaves it meanwhile.
    pub death: Option<&'static str>,
    pub death_effect: DeathEffect,
    /// A picture of the figure for the battle screen (relative to the assets
    /// directory); optional.
    pub portrait: Option<&'static str>,
    /// A large creature's picture for its wide card; without one the other stands in the
    /// middle of it.
    pub wide_portrait: Option<&'static str>,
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
    /// Battle: how sure its blows are, and what they are made of (see
    /// [`Fighter::accuracy`]); whether it strikes again right after a strike, and the
    /// health its blows give it.
    pub accuracy: u32,
    pub source: Source,
    pub twice: bool,
    pub drain: Option<Drain>,
    /// Battle: the percent of a blow its hide or armor takes off, what never harms it, and
    /// what does not the first time in a battle.
    pub armor: u32,
    pub immune: &'static [Threat],
    pub resists: &'static [Threat],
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
    /// A spy (docs/design.md "Spies"): a hero that walks alone, leading nobody, and
    /// scouts, steals or poisons instead of fighting.
    pub spy: bool,
    /// What it strikes with, and a few words about it (English), for the window that tells
    /// of a fighter (see [`super::fighter_window`]); a kind may do without either.
    pub strike: Option<&'static str>,
    pub about: Option<&'static str>,
}

/// How far the light about a figure singled out reaches (tiles).
const LIGHT_REACH: f32 = 0.2;

/// The first units, taken out of the game to make room for new ones (2026-12-27): the
/// tests of the rules still fight, hire and grow with them.
#[cfg(test)]
pub use super::samples::*;

/// The kind maps and saves call `key` (in a map's file, `[[figures]] kind`).
pub fn kind_named(key: &str) -> Option<&'static FigureKind> {
    data::get()
        .units
        .iter()
        .copied()
        .find(|kind| kind.key == key)
}

/// Whether `kind` is a spy's (it leads nobody and takes nothing on the map).
pub fn is_spy(kind: &FigureKind) -> bool {
    kind.spy
}

/// Where the feet stand inside a tile (tile units from its north-west corner).
const FEET_IN_TILE: Vec2 = Vec2::new(0.5, 0.5);
/// Walking speed, tiles per second.
pub const RUN_SPEED: f32 = 2.2;
/// How quickly a figure turns to face where it goes (1/s, exponential; frame-rate
/// independent).
const TURN_SHARPNESS: f32 = 12.0;
/// Seconds over which one clip hands over to the next.
const CROSS_FADE: f32 = 0.2;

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
        let gpu = (scene.create_model(device, queue, &model))
            .map_err(|problem| ModelError::Invalid { path, problem })?;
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
    /// Seconds since the blow that felled it, for a kind without a death clip (see
    /// [`death`]); they run back as it is raised.
    dying: Option<f32>,
    /// It has fallen: its death clip plays and holds; nothing else plays after.
    fallen: bool,
    /// What the player calls it, if not by its kind's name (see [`Self::called`]).
    name: Option<String>,
    /// The player commands this figure.
    pub player: bool,
    /// Nobody's: it guards its tile and never leaves it (not the player's, nor the
    /// rival's; see [`Self::owner`]).
    pub neutral: bool,
    /// Health left (at most [`Self::max_health`]).
    pub health: u32,
    /// Its level and experience (see [`super::experience`]).
    pub rank: Rank,
    /// Movement points left this turn (see [`super::turns`]).
    pub moves: u32,
    /// The units it leads, and where it stands among them.
    pub squad: Squad,
    /// The skills it has learned (see [`super::skills`]), in the order learned.
    pub skills: Vec<&'static Skill>,
    /// Levels it has gained without choosing a skill for them yet.
    pub skill_picks: u32,
    /// The items it wears and carries (see [`super::items`]); change what it wears with
    /// [`Self::regear`], which keeps its health and leadership in step.
    pub gear: Gear,
    /// A spell's ward on its squad: the share (percent) of damage its fighters do not
    /// take in battle, until its side's next turn begins (0: none; see
    /// [`super::spells`]).
    pub ward: u32,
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
            dying: None,
            fallen: false,
            name: None,
            player,
            neutral: false,
            health: model.kind.health,
            rank: Rank::FIRST,
            moves: super::turns::MOVE_POINTS,
            squad: Squad::new(model.kind, Cell::FRONT_MIDDLE),
            skills: Vec::new(),
            skill_picks: 0,
            gear: Gear::default(),
            ward: 0,
            model,
        }
    }

    pub fn kind(&self) -> &'static FigureKind {
        self.model.kind
    }

    /// What it is called: by the name the player gave it, if any, or by its kind's.
    pub fn called(&self, language: Language) -> &str {
        (self.name.as_deref()).unwrap_or_else(|| language.tr(self.kind().name))
    }

    /// The name of its own, if it has one.
    pub fn own_name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// Calls it `name` from now on; by its kind again if there is nothing in that, or
    /// just the kind's own name.
    pub fn rename(&mut self, name: &str, language: Language) {
        let name = tidy_name(name);
        let own = !name.is_empty() && name != language.tr(self.kind().name);
        self.name = own.then_some(name);
    }

    /// Whose it is: the player's, a neutral, or else the rival's.
    pub fn owner(&self) -> Owner {
        if self.player {
            Owner::Player
        } else if self.neutral {
            Owner::Neutral
        } else {
            Owner::Rival
        }
    }

    /// Its health when whole, at its level, with its skills and the items it wears.
    pub fn max_health(&self) -> u32 {
        let base = experience::at_level(self.model.kind.health, self.rank.level);
        skills::more(skills::hero_health(base, &self.skills), self.gear.health())
    }

    /// It gains `points` of experience as a hero does (see [`experience::gain`]): only
    /// levels, each one adding to its squad's leadership and letting it learn a skill
    /// (chosen on the map). Growing heals it whole. Returns how it grew.
    pub fn gain_experience(&mut self, points: u32) -> Growth {
        let before = self.rank.level;
        let (_, growth) = experience::gain(self.kind(), &mut self.rank, points, Branches::Hero);
        if growth.grew() {
            self.health = self.max_health();
            self.squad.set_leader_level(self.rank.level);
            let gained = self.rank.level.saturating_sub(before);
            self.skill_picks = self.skill_picks.saturating_add(gained);
        }
        growth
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
        fighter.leads = true;
        fighter
    }

    /// Changes what it wears and carries; refused (with the reason) if its squad would
    /// then need more leadership than it has. Returns whether anything changed. Its
    /// health keeps its share of the whole (see [`items::rescaled`]); a change of
    /// movement shows next turn.
    pub fn regear(&mut self, change: Change) -> Result<bool, &'static str> {
        let gear = self.regeared(change)?;
        let changed = gear.is_some();
        if let Some(gear) = gear {
            let before = self.max_health();
            self.gear = gear;
            self.squad.set_extra_leadership(self.gear.leadership());
            self.health = items::rescaled(self.health, before, self.max_health());
        }
        Ok(changed)
    }

    /// Its gear as `change` would leave it, `None` if that changes nothing; refused as
    /// [`Self::regear`] is.
    pub fn regeared(&self, change: Change) -> Result<Option<Gear>, &'static str> {
        let mut gear = self.gear.clone();
        if !gear.change(change) {
            return Ok(None);
        }
        if self.squad.used() > self.squad.leadership_with(gear.leadership()) {
            return Err(items::NO_LEADERSHIP);
        }
        Ok(Some(gear))
    }

    /// The health the healing potion at `index` of its bag would give `member` of its
    /// squad, never above whole; refused (with the reason) for another item or a whole
    /// member.
    pub fn healing(&self, index: usize, member: Member) -> Result<u32, &'static str> {
        let Some(Use::Supply(Effect::Heal(amount))) =
            self.gear.bag().get(index).map(|item| item.kind)
        else {
            return Err(items::IN_BATTLE_ONLY);
        };
        let lost = match member {
            Member::Leader => self.max_health().saturating_sub(self.health),
            Member::Unit(unit) => (self.squad.units().get(unit))
                .map_or(0, |unit| unit.max_health().saturating_sub(unit.health)),
        };
        match amount.min(lost) {
            0 => Err(items::WHOLE),
            healed => Ok(healed),
        }
    }

    /// `member` of its squad drinks the healing potion at `index` of its bag, on the map
    /// (see [`Self::healing`]). Returns the health it got.
    pub fn drink(&mut self, index: usize, member: Member) -> Result<u32, &'static str> {
        let healed = self.healing(index, member)?;
        match member {
            Member::Leader => self.health += healed,
            Member::Unit(unit) => {
                self.squad.heal(unit, healed);
            }
        }
        self.gear.take(index);
        Ok(healed)
    }

    /// Takes `items` it won or found: into its bag when a person plays it (`carry`), to
    /// put on in its window; worn where it has places for them when the game plays it.
    pub fn take_trophies(&mut self, items: Vec<&'static Item>, carry: bool) {
        for item in items {
            if carry {
                self.gear.carry(item);
            } else {
                self.gear.give(item);
            }
        }
        self.squad.set_extra_leadership(self.gear.leadership());
    }

    /// Learns `skill` for one of the levels it has gained (a skill it knows already
    /// is not learned twice). Health that toughness adds comes whole.
    pub fn learn(&mut self, skill: &'static Skill) {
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

    /// Stops the walk at the next of its points, and returns how many it leaves out.
    pub fn halt(&mut self) -> usize {
        let left_out = self.path.len().saturating_sub(1);
        self.path.truncate(1);
        left_out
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

    /// Turns it to `facing` as it stands.
    pub fn turn_to(&mut self, facing: f32) {
        self.facing_target = facing;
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

    /// It has fallen: plays its death clip once and stays lying (a kind without one reels
    /// from the blow and crumbles away, see [`death`]). The seconds until it lies still.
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
                if let Some(hit) = self.model.clips.hit {
                    self.animator.cross_fade_and_hold(hit, CROSS_FADE);
                }
                self.dying = Some(0.0);
                death::OVER
            }
        }
    }

    /// It gets back up after a fall (raised, or a leader whose squad won): put together
    /// again if it had crumbled, standing and idling.
    pub fn rise(&mut self) {
        if !self.fallen {
            return;
        }
        self.fallen = false;
        self.dying = self.dying.map(|time| time.min(death::OVER));
        self.once = None;
        self.choose_clip();
    }

    /// Like [`Self::rise`], but it stands whole at once: its battle is over.
    pub fn stand_whole(&mut self) {
        self.rise();
        self.dying = None;
    }

    /// Whether it has fallen and nothing of it stands any more.
    pub fn is_gone(&self) -> bool {
        self.fallen && self.dying.is_some_and(|time| time >= death::OVER)
    }

    /// How its death goes, for a kind without a clip of it: the seconds since the blow (see
    /// [`death`]), and whether they run back.
    pub fn dying(&self) -> Option<(f32, bool)> {
        self.dying.map(|time| (time, !self.fallen))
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

    /// `dt` seconds pass, for what it does `speed` times as many: its walk, a strike, its
    /// death. Merely standing it breathes as it always does.
    pub fn update(&mut self, dt: f32, speed: f32) {
        let idle = !self.is_walking() && self.once.is_none() && self.dying.is_none();
        let breath = dt;
        let dt = dt * speed;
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
        let mut pace = 1.0;
        if let Some(time) = self.dying {
            if self.fallen {
                pace = death::pace(time);
                self.dying = Some((time + dt).min(death::CLEAR));
            } else {
                let left = time - dt / death::RAISED_IN;
                self.dying = (left > 0.0).then_some(left);
            }
        }
        let turn = wrap_angle(self.facing_target - self.facing);
        self.facing += turn * (1.0 - (-TURN_SHARPNESS * dt).exp());
        let played = if idle && !self.fallen {
            breath
        } else {
            dt * pace
        };
        self.animator.advance(&self.model.model, played);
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

    /// The world point its feet stand on, on `relief`.
    pub fn feet(&self, relief: &Relief) -> Vec3 {
        Vec3::new(
            self.position.x,
            relief.height(self.position.x, self.position.y),
            self.position.y,
        )
    }

    /// Queues the figure for the 3D layer on a stage seen by `camera`: its feet at `feet`,
    /// facing `facing`, `size` stage units to a tile; nothing if it is gone.
    pub fn draw_on_stage(
        &mut self,
        camera: &StageCamera,
        feet: Vec3,
        facing: f32,
        size: f32,
        frame: &mut SceneFrame,
    ) {
        if self.is_gone() {
            return;
        }
        let views = (camera.clip_from_world(), camera.view_rotation());
        self.push(views, feet, facing, size, None, frame);
    }

    /// Queues the figure standing at world point `feet` for a camera's `views` (world →
    /// clip space and → the lighting frame), `size` world units to a tile, with `halo`
    /// about it.
    fn push(
        &mut self,
        (clip_from_world, light_from_world): (Mat4, Mat4),
        feet: Vec3,
        facing: f32,
        size: f32,
        halo: Option<Halo>,
        frame: &mut SceneFrame,
    ) {
        let turn = Mat4::from_rotation_y(facing);
        let height = self.model.kind.height_tiles * size;
        let world_from_model = world_from_model(feet, height, turn) * self.model.normalize;
        let crumbling = (self.dying)
            .map(death::gone)
            .filter(|&gone| gone > 0.0)
            .map(|gone| Crumbling {
                gone,
                glow: self.model.kind.death_effect.glow(),
                height: self.model.normalize.row(1),
            });
        let joints = self.animator.joint_matrices(&self.model.model);
        frame.push(
            self.model.gpu,
            clip_from_world * world_from_model,
            light_from_world * turn,
            joints,
            Look {
                crumbling,
                halo,
                ..Look::default()
            },
        );
    }

    /// Queues the figure for the 3D layer, standing on `relief`, with light of the color
    /// `light` (linear) about it, unless it is off screen or gone. True when queued.
    pub fn draw(
        &mut self,
        camera: &IsoCamera,
        relief: &Relief,
        light: Option<[f32; 3]>,
        frame: &mut SceneFrame,
    ) -> bool {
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
        let halo = light.map(|color| {
            // Its box on screen as it rests, and a quarter more for how it moves.
            let tall = camera.zoom() * height * 1.25;
            let wide = tall * self.model.half_width;
            let (deep, high) = (wide * camera.pitch().sin(), tall * camera.pitch().cos());
            Halo {
                color,
                reach: camera.zoom() * LIGHT_REACH,
                bounds: [
                    screen.x - wide,
                    screen.y - high - deep,
                    screen.x + wide,
                    screen.y + deep,
                ],
            }
        });
        let views = (camera.clip_from_world(), camera.view_rotation());
        self.push(views, feet, self.facing, 1.0, halo, frame);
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

/// The most letters a hero's name may have.
pub const NAME_LETTERS: usize = 20;

/// `name` as one line of at most [`NAME_LETTERS`], with single spaces only between its
/// words.
fn tidy_name(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    let letters = words.join(" ");
    let letters = letters.chars().filter(|letter| !letter.is_control());
    letters
        .take(NAME_LETTERS)
        .collect::<String>()
        .trim_end()
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_is_found_by_the_name_it_is_saved_by() {
        for &kind in &data::get().units {
            assert!(std::ptr::eq(kind_named(kind.key).expect(kind.key), kind));
        }
        assert!(kind_named("griffin").is_none());
    }

    #[test]
    fn normalized_figures_stand_on_the_origin_and_are_one_unit_tall() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/post.fbx");
        let model = fbx::load_with(&path, LoadOptions::default()).unwrap();
        let normalize = normalization(&model).unwrap();
        let bounds = model.bounds();
        let low = normalize.transform_point3(Vec3::new(0.0, bounds.min.y, 0.0));
        let high = normalize.transform_point3(Vec3::new(0.0, bounds.max.y, 0.0));
        assert!(low.y.abs() < 1e-5 && (high.y - 1.0).abs() < 1e-5);
    }

    #[test]
    fn kinds_are_found_by_their_names() {
        assert!(std::ptr::eq(kind_named("paladin").unwrap(), *PALADIN));
        assert!(std::ptr::eq(
            kind_named("aegis_knight").unwrap(),
            *AEGIS_KNIGHT
        ));
        assert!(std::ptr::eq(kind_named("knight").unwrap(), *KNIGHT));
        assert!(std::ptr::eq(kind_named("dragon").unwrap(), *DRAGON));
        assert!(std::ptr::eq(kind_named("spy").unwrap(), *SPY));
        assert!(is_spy(&SPY) && !is_spy(&KNIGHT));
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

    #[test]
    fn a_name_is_one_tidy_line() {
        assert_eq!(tidy_name("  Морґул \t Сірий\n"), "Морґул Сірий");
        assert_eq!(tidy_name(" \r\n "), "");
        assert_eq!(tidy_name("a\u{7}b"), "ab");
        // Cut to its room, never after a space.
        let long = "Володар Попелястих Земель";
        assert_eq!(tidy_name(long), "Володар Попелястих З");
        assert_eq!(
            tidy_name("Володар Попелястихх Земель"),
            "Володар Попелястихх"
        );
    }
}
