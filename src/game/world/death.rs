//! What a fighter's death looks like where its kind has no clip of its own falling: it reels
//! from the blow and freezes, crumbles away from the top down while embers or pale souls
//! leave it (see [`Figure::fall`](super::figure::Figure::fall)), and under them its bones come
//! to lie in its cell, where they stay to the battle's end. One that is raised again is put
//! together the other way round.
//!
//! The order is that of Gallean's battle (Apache-2.0, see licenses/GALLEAN.md): the blow's own
//! pose, the kind's own sight of death over the body, halfway through which what is left of it
//! takes its place. There it is pictures; here all of it is made of models and light.

use std::f32::consts::{PI, TAU};
use std::path::Path;

use glam::{Mat4, Vec3};
use serde::Deserialize;

use super::arena::chance;
use crate::engine::model::fbx::{self, LoadOptions};
use crate::engine::model::{Animator, SkinnedModel};
use crate::engine::render::Gpu;
use crate::engine::render::scene_renderer::{Crumbling, Look, ModelId, SceneFrame, SceneRenderer};
use crate::engine::render::ui_renderer::Sprite;
use crate::engine::scene::stage_camera::StageCamera;
use crate::engine::ui::geometry::Rect;
use crate::game::menus::gothic::{self, GothicArt};
use crate::game::settings::quality::EffectsDetail;

/// It reels from the blow for this long, coming to a stand over the last of it; then it
/// crumbles away over this long (seconds).
const REELS: f32 = 0.45;
const STILLS: f32 = 0.2;
const CRUMBLES: f32 = 1.3;
/// Its bones begin to show when this share of that has passed, over this long.
const BONES_AT: f32 = 0.45;
const BONES_TAKE: f32 = 0.5;
/// What leaves it is in the air this much longer.
const LINGERS: f32 = 1.1;

/// When nothing is left of it but its bones, and when the air is clear too (seconds after
/// the blow).
pub const OVER: f32 = REELS + CRUMBLES;
pub const CLEAR: f32 = OVER + LINGERS;
/// One raised again is whole in this share of the time it took to crumble.
pub const RAISED_IN: f32 = 0.6;

/// How fast the pose it reels in still moves `time` seconds after the blow (1: as the clip
/// goes, 0: frozen).
pub fn pace(time: f32) -> f32 {
    1.0 - eased((time - (REELS - STILLS)) / STILLS)
}

/// How much of the body is gone (0..1).
pub fn gone(time: f32) -> f32 {
    ((time - REELS) / CRUMBLES).clamp(0.0, 1.0)
}

/// How much of its bones shows (0..1).
pub fn bones(time: f32) -> f32 {
    eased((time - REELS - BONES_AT * CRUMBLES) / BONES_TAKE)
}

/// 0 to 1, slow at both ends.
fn eased(along: f32) -> f32 {
    let along = along.clamp(0.0, 1.0);
    along * along * (3.0 - 2.0 * along)
}

/// What leaves a kind as it dies (`death_effect` in `assets/data/units.toml`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeathEffect {
    /// It burns away: embers and black smoke.
    #[default]
    Embers,
    /// Souls it held leave it: pale lights, cold mist.
    Souls,
}

impl DeathEffect {
    /// The color the body's edges glow in (linear).
    pub fn glow(self) -> [f32; 3] {
        match self {
            Self::Embers => [1.7, 0.30, 0.03],
            Self::Souls => [0.14, 0.72, 0.56],
        }
    }

    /// A light in the air: its middle and what it casts about it; the smoke (sRGB).
    fn colors(self) -> ([u8; 3], [u8; 3], [u8; 4]) {
        match self {
            Self::Embers => ([255, 190, 96], [226, 76, 18], [20, 15, 14, 150]),
            Self::Souls => ([222, 250, 240], [70, 176, 156], [62, 88, 90, 84]),
        }
    }
}

/// A dying fighter on the stage: where it stands, how tall and wide it is (stage units), and
/// which it is (no two go alike).
#[derive(Debug, Clone, Copy)]
pub struct Dying {
    pub feet: Vec3,
    pub tall: f32,
    pub wide: f32,
    pub seed: u32,
    pub effect: DeathEffect,
}

/// Something in the air: where from the feet, how bright (0..1), and its size (1: as large as
/// they come).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Mote {
    at: Vec3,
    bright: f32,
    size: f32,
}

const MOTES: u32 = 46;
const PUFFS: u32 = 9;
/// The souls that rise from one, how long each is on its way, and the lights in its trail.
const WISPS: u32 = 3;
const WISP_LIFE: f32 = 1.35;
const TRAIL: u32 = 10;

impl Dying {
    /// A number in 0..1 of its own for each `index` and `salt`.
    fn of(&self, index: u32, salt: u32) -> f32 {
        chance(self.seed * 1009 + index * 23 + salt)
    }

    /// The `index`th mote, `time` seconds after the blow, if it is in the air: it leaves the
    /// body as that crumbles at its height.
    fn mote(&self, index: u32, time: f32) -> Option<Mote> {
        let of = |salt: u32| self.of(index, salt);
        let height = 0.04 + 0.92 * of(0);
        let born = REELS + CRUMBLES * (0.05 + 0.6 * (1.0 - height) + 0.25 * of(1));
        let life = 0.55 + 0.85 * of(2);
        let age = time - born;
        if !(0.0..life).contains(&age) {
            return None;
        }
        let along = age / life;
        let turn = of(3) * TAU + (of(4) - 0.5) * 3.0 * along;
        let away = self.wide * (0.10 + 0.32 * of(5)) * (1.0 + 0.7 * along);
        let rise = self.tall * (0.30 * age + 0.22 * age * age) * (0.5 + 0.9 * of(6));
        let flicker = 0.8 + 0.2 * (time * (9.0 + 8.0 * of(7)) + of(8) * TAU).sin();
        Some(Mote {
            at: Vec3::new(
                turn.cos() * away,
                height * self.tall + rise,
                turn.sin() * away,
            ),
            bright: (age / 0.08).min(1.0) * (1.0 - along).powf(0.7) * flicker,
            size: 0.35 + 0.65 * of(9),
        })
    }

    /// The `index`th puff of smoke: it spreads as it rises (its size is a share of the
    /// body's height).
    fn puff(&self, index: u32, time: f32) -> Option<Mote> {
        let of = |salt: u32| self.of(500 + index, salt);
        let life = 1.0 + 0.6 * of(0);
        let age = time - REELS - CRUMBLES * 0.75 * of(1);
        if !(0.0..life).contains(&age) {
            return None;
        }
        let along = age / life;
        let across = (of(2) - 0.5) * 0.7 * self.wide;
        let up = self.tall * (0.10 + 0.55 * of(3) + 0.28 * age);
        Some(Mote {
            at: Vec3::new(across, up, (of(4) - 0.5) * 0.3 * self.wide),
            bright: (along * PI).sin(),
            size: 0.38 + 0.5 * along,
        })
    }

    /// The `index`th soul on its way up and round, the `step`th light of its trail.
    fn wisp(&self, index: u32, step: u32, time: f32) -> Option<Mote> {
        let of = |salt: u32| self.of(900 + index, salt);
        let age = time - REELS - 0.12 - 0.3 * index as f32 - 0.035 * step as f32;
        if !(0.0..WISP_LIFE).contains(&age) {
            return None;
        }
        let along = age / WISP_LIFE;
        let turn = of(0) * TAU + (3.6 + of(1)) * along * if index % 2 == 0 { 1.0 } else { -1.0 };
        let away = self.wide * (0.12 + 0.30 * along);
        let last = 1.0 - step as f32 / TRAIL as f32;
        Some(Mote {
            at: Vec3::new(
                turn.cos() * away,
                self.tall * (0.45 + 0.95 * along * (0.6 + 0.4 * along)),
                turn.sin() * away,
            ),
            bright: (along * PI).sin() * last,
            size: 0.45 + 0.55 * last,
        })
    }

    /// The light it casts on the ground about it `time` seconds after the blow, under the
    /// stage's picture.
    pub fn push_light(
        &self,
        sprites: &mut Vec<Sprite>,
        art: &GothicArt,
        camera: &StageCamera,
        time: f32,
    ) {
        let (_, [r, g, b], _) = self.effect.colors();
        let along = ((time - 0.5 * REELS) / (CRUMBLES + 0.6)).clamp(0.0, 1.0);
        let alpha = (76.0 * (along * PI).sin()).round() as u8;
        let pool = camera.ground_circle(self.feet, self.wide * 1.5);
        gothic::push_spot(sprites, art, pool, [r, g, b, alpha]);
    }

    /// What is in the air about it `time` seconds after the blow, over the stage's picture.
    pub fn push(
        &self,
        sprites: &mut Vec<Sprite>,
        art: &GothicArt,
        camera: &StageCamera,
        time: f32,
        effects: &EffectsDetail,
    ) {
        let (core, halo, smoke) = self.effect.colors();
        let scale = camera.scale_at(self.feet);
        let mut spot = |at: Vec3, side: f32, [r, g, b]: [u8; 3], alpha: f32| {
            let middle = camera.point_to_screen(self.feet + at);
            let place = Rect::new(middle.x - side / 2.0, middle.y - side / 2.0, side, side);
            let alpha = alpha.clamp(0.0, 255.0).round() as u8;
            gothic::push_spot(sprites, art, place, [r, g, b, alpha]);
        };
        for mote in (0..effects.smoke_of(PUFFS)).filter_map(|index| self.puff(index, time)) {
            let [r, g, b, thick] = smoke;
            let side = mote.size * self.tall * scale * 1.5;
            spot(mote.at, side, [r, g, b], f32::from(thick) * mote.bright);
        }
        let lights = (0..effects.particles_of(MOTES)).filter_map(|index| self.mote(index, time));
        for mote in lights {
            let side = mote.size * scale * 0.17;
            if effects.glows {
                spot(mote.at, side, halo, 84.0 * mote.bright);
            }
            spot(mote.at, 0.26 * side, core, 255.0 * mote.bright);
        }
        if self.effect == DeathEffect::Souls {
            for index in 0..WISPS {
                let trail = (0..TRAIL).rev();
                for mote in trail.filter_map(|step| self.wisp(index, step, time)) {
                    let side = mote.size * scale * 0.42;
                    if effects.glows {
                        spot(mote.at, side, halo, 74.0 * mote.bright);
                    }
                    spot(mote.at, 0.34 * side, core, 165.0 * mote.bright);
                }
            }
        }
    }
}

/// The bones that are left of a fighter: which model, where in its cell (stage units: to the
/// right, towards the viewer), which way it is turned, and how wide it is.
const LAID: [(usize, [f32; 2], f32, f32); 5] = [
    (RIBS, [0.04, -0.06], 0.5, 0.46),
    (SKULL, [-0.21, 0.16], -0.35, 0.21),
    (BONE, [0.24, 0.17], 1.1, 0.34),
    (BONE, [-0.27, -0.14], 2.5, 0.30),
    (BONE, [0.06, 0.27], 0.2, 0.27),
];
/// They lie in the dirt, darker than who still stands (linear).
const BONES_TINT: [f32; 3] = [0.44, 0.40, 0.34];
const MODELS: [&str; 3] = ["ribs", "skull", "bone"];
const RIBS: usize = 0;
const SKULL: usize = 1;
const BONE: usize = 2;

struct Piece {
    model: ModelId,
    joints: Vec<Mat4>,
    /// Model space to one where it is 1 wide, over the point where it meets the ground.
    normalize: Mat4,
    /// How high it is there.
    top: f32,
}

impl Piece {
    fn new(model: &SkinnedModel, gpu: ModelId) -> Self {
        let bounds = model.bounds();
        let size = bounds.size();
        let wide = size.x.max(size.z).max(1e-6);
        let middle = (bounds.min + bounds.max) / 2.0;
        Self {
            model: gpu,
            joints: Animator::new(model).joint_matrices(model).to_vec(),
            normalize: Mat4::from_scale(Vec3::splat(1.0 / wide))
                * Mat4::from_translation(-Vec3::new(middle.x, 0.0, middle.z)),
            top: (bounds.max.y / wide).max(1e-3),
        }
    }
}

/// The models of the bones left on a battlefield (the land's own, `assets/models/bones`).
pub struct Bones {
    pieces: [Option<Piece>; MODELS.len()],
}

impl Bones {
    /// Loads them; what is missing is not left behind.
    pub fn load(assets_dir: &Path, gpu: Gpu<'_>, scene: &mut SceneRenderer) -> Self {
        let mut load = |name: &str| {
            let path = assets_dir.join(format!("models/bones/{name}.fbx"));
            let made = (fbx::load_with(&path, LoadOptions::default()))
                .map_err(|error| error.to_string())
                .and_then(|model| {
                    let id = scene.create_model(gpu.device, gpu.queue, &model)?;
                    Ok(Piece::new(&model, id))
                });
            match made {
                Ok(piece) => Some(piece),
                Err(error) => {
                    tracing::warn!(path = %path.display(), %error, "no such bones will be left");
                    None
                }
            }
        };
        Self {
            pieces: MODELS.map(&mut load),
        }
    }

    pub fn release(&self, scene: &mut SceneRenderer) {
        for piece in self.pieces.iter().flatten() {
            scene.release_model(piece.model);
        }
    }

    /// Lays the bones of the fighter `seed` at `feet`, so much of them `shown` (0..1), `size`
    /// times as large as a man's.
    pub fn push(
        &self,
        frame: &mut SceneFrame,
        camera: &StageCamera,
        feet: Vec3,
        size: f32,
        seed: u32,
        shown: f32,
    ) {
        if shown <= 0.0 {
            return;
        }
        let of = |salt: u32| chance(seed * 131 + salt);
        // Each heap lies its own way, the skull always on the viewer's side.
        let lean = (of(0) - 0.5) * 0.9;
        let mirrored = if of(1) < 0.5 { -1.0 } else { 1.0 };
        for (index, (piece, [x, z], turn, wide)) in LAID.into_iter().enumerate() {
            let Some(piece) = &self.pieces[piece] else {
                continue;
            };
            let at = Mat4::from_rotation_y(lean)
                .transform_vector3(Vec3::new(x * mirrored, 0.0, z) * size);
            let own = (of(2 + index as u32) - 0.5) * 0.8;
            let turn = Mat4::from_rotation_y(turn * mirrored + lean + own);
            let world_from_model = Mat4::from_translation(feet + at)
                * turn
                * Mat4::from_scale(Vec3::splat(wide * size))
                * piece.normalize;
            let crumbling = (shown < 1.0).then(|| Crumbling {
                gone: 1.0 - shown,
                glow: [0.0; 3],
                height: piece.normalize.row(1) / piece.top,
            });
            frame.push(
                piece.model,
                camera.clip_from_world() * world_from_model,
                camera.view_rotation() * turn,
                &piece.joints,
                Look {
                    tint: BONES_TINT,
                    crumbling,
                    ..Look::default()
                },
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dying(effect: DeathEffect) -> Dying {
        Dying {
            feet: Vec3::ZERO,
            tall: 1.4,
            wide: 0.7,
            seed: 3,
            effect,
        }
    }

    #[test]
    fn it_reels_then_crumbles_as_its_bones_come_to_lie() {
        assert_eq!((pace(0.0), gone(0.0), bones(0.0)), (1.0, 0.0, 0.0));
        assert_eq!(pace(REELS), 0.0, "it freezes");
        assert_eq!(gone(REELS), 0.0, "before it begins to go");
        // Its bones show while some of it still stands, and are whole as it is gone.
        let half = REELS + 0.6 * CRUMBLES;
        assert!(gone(half) > 0.5 && gone(half) < 1.0 && bones(half) > 0.0);
        assert_eq!((gone(OVER), bones(OVER)), (1.0, 1.0));
        let mut last = (1.0, 0.0, 0.0);
        for step in 0..=100 {
            let time = CLEAR * step as f32 / 100.0;
            let now = (pace(time), gone(time), bones(time));
            assert!(now.0 <= last.0 && now.1 >= last.1 && now.2 >= last.2);
            last = now;
        }
    }

    #[test]
    fn what_leaves_it_is_gone_when_the_air_is_clear() {
        for effect in [DeathEffect::Embers, DeathEffect::Souls] {
            let dying = dying(effect);
            let in_the_air = |time: f32| {
                (0..MOTES)
                    .filter_map(|index| dying.mote(index, time))
                    .chain((0..PUFFS).filter_map(|index| dying.puff(index, time)))
                    .chain((0..WISPS).filter_map(|index| dying.wisp(index, 0, time)))
                    .collect::<Vec<Mote>>()
            };
            assert!(in_the_air(0.5 * REELS).is_empty(), "nothing before it goes");
            assert!(in_the_air(REELS + 0.6 * CRUMBLES).len() > 12);
            assert!(in_the_air(CLEAR + 0.5).is_empty());
            for step in 0..60 {
                for mote in in_the_air(CLEAR * step as f32 / 60.0) {
                    assert!((0.0..=1.0).contains(&mote.bright), "{mote:?}");
                    assert!(mote.at.y >= 0.0 && mote.at.y < 3.0 * dying.tall);
                }
            }
        }
    }

    #[test]
    fn its_bones_lie_in_its_cell() {
        for (_, [x, z], _, wide) in LAID {
            assert!(x.hypot(z) + wide / 2.0 < 0.5, "{x} {z}");
        }
        let assets = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets");
        for name in MODELS {
            assert!(assets.join(format!("models/bones/{name}.fbx")).is_file());
        }
    }
}
