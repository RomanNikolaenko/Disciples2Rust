//! The stages the game's figures stand on when they are not on the map: the battlefield
//! (`assets/battle`, cut out of the owner's mockup by `examples/cut_battle_window.rs`) and
//! the hero's chamber (a piece of `assets/ui/gothic`, drawn by `tools/ui`). Each is a
//! picture; the figures are drawn over it in 3D by a camera that sees its ground as the
//! picture shows it, so that they stand on it.
//!
//! What moves about them (their shadows, the mist, the fires' light, the embers) is soft
//! spots of light laid flat, made here from the time alone.
//!
//! On the battlefield a map's point `(x, y)` counts from the point between the squads and
//! is the stage's `(x, 0, y)`: x to the right, y towards the viewer.

use std::f32::consts::{FRAC_1_SQRT_2, PI, TAU};

use glam::{Vec2, Vec3};

use super::battle::Side;
use super::marks;
use super::squad::{Cell, LANES, Line};
use crate::engine::render::scene_renderer::SceneLight;
use crate::engine::render::ui_renderer::{Sprite, SpriteMaterial, SpriteShape, TextureSetId};
use crate::engine::scene::stage_camera::{Stage, StageCamera};
use crate::engine::ui::geometry::Rect;
use crate::game::menus::gothic::{self, GothicArt};
use crate::game::menus::widgets::FULL_UV;
use crate::game::settings::quality::EffectsDetail;

/// The battlefield's picture. (One for every land yet.)
pub const PICTURE: &str = "battle/neutral.webp";

/// The camera of the battlefield: far away and seeing little, so that the farthest
/// fighters are three quarters of the nearest ones' size, as on the mockup; and the one
/// the chamber was drawn by (`CHAMBER_EYE` and so on in `tools/ui/gothic.py`).
pub const FIELD: Stage = Stage {
    eye: Vec3::new(0.0, 6.89, 14.25),
    pitch: 25.0,
    fov: 20.0,
    aspect: 16.0 / 9.0,
};
pub const CHAMBER: Stage = Stage {
    eye: Vec3::new(0.0, 1.0, 5.0),
    pitch: 5.3,
    fov: 24.0,
    aspect: gothic::CHAMBER.w / gothic::CHAMBER.h,
};

/// The battlefield's units to a tile of the map: how large its fighters are.
pub const SIZE: f32 = 1.45;

/// The grid the squads stand on, turned by 45 degrees to the viewer: the player's squad is
/// at its far left, the enemy's at its near right (the owner, 2026-12-29). The way from the
/// player's squad to the enemy's, and that from the top lane to the bottom one.
const ACROSS: Vec2 = Vec2::new(FRAC_1_SQRT_2, FRAC_1_SQRT_2);
const DOWN: Vec2 = Vec2::new(-FRAC_1_SQRT_2, FRAC_1_SQRT_2);
/// A cell's side, how far each side's cells begin from the middle, and the ground left
/// between a cell's line and its edge.
const CELL: f32 = 0.92;
const HALF_GAP: f32 = 0.17;
const CELL_INSET: f32 = 0.03;
/// How wide a fighter's body is to the pointer, a share of its height.
pub const BODY_SHARE: f32 = 0.5;

/// The grid's lines and ground (sRGB), and how strong the light in a lit cell is.
const GRID_LINE: [u8; 4] = [214, 198, 162, 150];
const GRID_FILL: [u8; 4] = [206, 188, 150, 12];
const GRID_LIT_ALPHA: u8 = 40;

/// The fires on the battlefield's picture (shares of it across and down), and how wide the
/// light of each is.
const FIRES: [[f32; 3]; 3] = [
    [0.266, 0.245, 0.13],
    [0.675, 0.243, 0.06],
    [0.765, 0.238, 0.09],
];

/// Which way `side`'s squad faces.
pub fn towards_enemy(side: Side) -> Vec2 {
    match side {
        Side::Player => ACROSS,
        Side::Enemy => -ACROSS,
    }
}

/// Where a fighter at `cell` of `side`'s squad stands from the middle of the field: in
/// the middle of its cell of the grid, the front lines facing each other across the gap,
/// the back lines behind them, the top lane farthest from the viewer; a large one stands
/// between its lane's two cells.
pub fn spot(side: Side, cell: Cell, large: bool) -> Vec2 {
    let back = match (large, cell.line) {
        (true, _) => 1.0,
        (false, Line::Front) => 0.5,
        (false, Line::Back) => 1.5,
    };
    let lane = cell.lane as f32 - (LANES - 1) as f32 / 2.0;
    DOWN * lane * CELL - towards_enemy(side) * (HALF_GAP + back * CELL)
}

/// The corners of the cell whose fighter stands at `spot`, where its lines run: the
/// farthest one, the right, the left and the nearest.
fn corners(spot: Vec2) -> [Vec3; 4] {
    let half = CELL / 2.0 - CELL_INSET;
    [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)].map(|(across, down)| {
        let at = spot + (ACROSS * across + DOWN * down) * half;
        Vec3::new(at.x, 0.0, at.y)
    })
}

/// A fighter on the field, to the pointer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Standing {
    /// What [`pointed`] tells it by.
    pub index: usize,
    /// See [`spot`].
    pub spot: Vec2,
    /// Its height in stage units.
    pub tall: f32,
    pub large: bool,
}

/// Whom of `standing` the screen position `at` points at: the nearest to the viewer whose
/// body is there, else the one whose cell's ground it is.
pub fn pointed(camera: &StageCamera, standing: &[Standing], at: Vec2) -> Option<usize> {
    let body = standing
        .iter()
        .filter(|one| {
            let feet = Vec3::new(one.spot.x, 0.0, one.spot.y);
            let head = camera.point_to_screen(feet + Vec3::Y * one.tall);
            let low = camera.point_to_screen(feet);
            let half = one.tall * camera.scale_at(feet) * BODY_SHARE / 2.0;
            Rect::new(low.x - half, head.y, 2.0 * half, low.y - head.y).contains(at.x, at.y)
        })
        .max_by(|a, b| a.spot.y.total_cmp(&b.spot.y));
    let ground = || {
        let ground = camera.ground_at(at)?;
        let on = Vec2::new(ground.x, ground.z);
        standing
            .iter()
            .find(|one| stands_on(one.spot, one.large, on))
    };
    body.or_else(ground).map(|one| one.index)
}

/// Whether the ground at `at` (from the middle of the field) belongs to a fighter that
/// stands at `spot`.
fn stands_on(spot: Vec2, large: bool, at: Vec2) -> bool {
    let from = at - spot;
    let along = if large { CELL } else { CELL / 2.0 };
    from.dot(ACROSS).abs() < along && from.dot(DOWN).abs() < CELL / 2.0
}

/// Draws the grid's cell of a fighter at `spot`: its lines over the ground, `scale`
/// pixels to a reference one, in the color it is `lit` with if any (then filled with that
/// light too). `white` and `line` are the pictures of a flat color and of a stroke.
pub fn push_cell(
    sprites: &mut Vec<Sprite>,
    [white, line]: [TextureSetId; 2],
    camera: &StageCamera,
    spot: Vec2,
    lit: Option<[u8; 4]>,
    scale: f32,
) {
    let [far, right, left, near] = corners(spot).map(|corner| camera.point_to_screen(corner));
    let fill = lit.map_or(GRID_FILL, |[r, g, b, _]| [r, g, b, GRID_LIT_ALPHA]);
    sprites.push(Sprite {
        textures: white,
        shape: SpriteShape::Quad {
            corners: [far, right, left, near].map(|at| at.to_array()),
            uv: FULL_UV,
        },
        material: SpriteMaterial::tinted(fill),
    });
    let edges = [[far, right], [right, near], [near, left], [left, far]];
    // A dark stroke under a light one: seen on pale stones and on dark earth alike.
    let (color, width) = match lit {
        Some([r, g, b, _]) => ([r, g, b, 255], 3.4),
        None => (GRID_LINE, 2.8),
    };
    for (color, width) in [([0, 0, 0, 120], width + 3.0), (color, width)] {
        for edge in edges {
            marks::push_line(sprites, line, edge, width * scale, color);
        }
    }
}

/// The light on the battlefield: a break in the clouds, strong and from the side, so that
/// the fighters stand out against the dark field; the far side of them stays dark.
pub fn field_light() -> SceneLight {
    SceneLight {
        direction: Vec3::new(-0.6, 0.7, 0.42),
        ambient: 0.12,
        rim: 0.07,
        color: Vec3::new(1.5, 1.4, 1.28),
    }
}

/// The light in the hero's chamber: from the front, the runes glowing behind.
pub fn chamber_light() -> SceneLight {
    SceneLight {
        direction: Vec3::new(-0.45, 0.55, 0.7),
        ambient: 0.36,
        rim: 0.22,
        color: Vec3::new(1.0, 0.92, 0.82),
    }
}

/// The shadow under a figure `width` stage units wide whose feet are at `feet`; `cast` is
/// how much of it there is to cast one (0..1).
pub fn push_shadow(
    sprites: &mut Vec<Sprite>,
    art: &GothicArt,
    camera: &StageCamera,
    feet: Vec3,
    width: f32,
    cast: f32,
) {
    // Spots fade towards their edges: wider than what they stand for.
    for (reach, alpha) in [(1.6, 190.0), (0.85, 215.0)] {
        let rect = camera.ground_circle(feet, width * reach);
        let alpha = (alpha * cast.clamp(0.0, 1.0)).round() as u8;
        gothic::push_spot(sprites, art, rect, [4, 3, 3, alpha]);
    }
}

/// A number in 0..1 that looks random, always the same for `seed`.
pub(super) fn chance(seed: u32) -> f32 {
    let mut x = seed.wrapping_add(1).wrapping_mul(0x9e37_79b9);
    x ^= x >> 15;
    x = x.wrapping_mul(0x85eb_ca6b);
    x ^= x >> 13;
    x = x.wrapping_mul(0xc2b2_ae35);
    x ^= x >> 16;
    (x >> 8) as f32 / (1 << 24) as f32
}

/// The mist that drifts over the far edge of the battlefield, whose picture lies at
/// `picture`, `time` seconds in.
pub fn push_mist(
    sprites: &mut Vec<Sprite>,
    art: &GothicArt,
    picture: Rect,
    time: f32,
    effects: &EffectsDetail,
) {
    for bank in 0..effects.mist_banks {
        let of = |salt: u32| chance(bank * 7 + salt);
        let period = 70.0 + 50.0 * of(0);
        let way = if bank % 2 == 0 { 1.0 } else { -1.0 };
        let along = (way * time / period + of(1)).rem_euclid(1.0);
        // It comes and goes at the ends of its way.
        let alpha = (along * PI).sin() * (12.0 + 12.0 * of(2));
        let (w, h) = (0.62 + 0.3 * of(3), 0.10 + 0.07 * of(4));
        let x = -0.25 + 1.5 * along;
        let y = 0.24 + 0.07 * of(5);
        let rect = Rect::new(
            picture.x + (x - w / 2.0) * picture.w,
            picture.y + (y - h / 2.0) * picture.h,
            w * picture.w,
            h * picture.h,
        );
        gothic::push_spot(sprites, art, rect, [134, 136, 144, alpha.round() as u8]);
    }
}

/// The light of the fires on the battlefield's picture, which lies at `picture`: it dances,
/// each fire's its own way.
pub fn push_fires(
    sprites: &mut Vec<Sprite>,
    art: &GothicArt,
    picture: Rect,
    time: f32,
    effects: &EffectsDetail,
) {
    let time = if effects.fires_dance { time } else { 0.0 };
    for (index, [x, y, wide]) in FIRES.into_iter().enumerate() {
        let phase = index as f32 * 2.1;
        let dance = (time * 7.3 + phase).sin() * (time * 3.1 + 2.0 * phase).sin();
        let side = wide * picture.w * (1.0 + 0.05 * dance);
        let rect = Rect::new(
            picture.x + x * picture.w - side / 2.0,
            picture.y + y * picture.h - side / 2.0,
            side,
            side,
        );
        let alpha = (22.0 + 16.0 * dance).round() as u8;
        gothic::push_spot(sprites, art, rect, [255, 128, 44, alpha]);
    }
}

/// An ember in the air: where in 0..1 of its field (down from the top), how bright
/// (0..1), and its size (1: as large as they come).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Ember {
    at: Vec2,
    bright: f32,
    size: f32,
}

/// The `index`th ember `time` seconds in: each rises from near the foot, swaying, goes
/// out, and starts again elsewhere.
fn ember(index: u32, time: f32) -> Ember {
    let life = 5.0 + 5.0 * chance(index * 13);
    let turns = time / life + chance(index * 13 + 1);
    let along = turns.rem_euclid(1.0);
    // Its own way each time it starts (the count wraps, which nobody will see).
    let of = |salt: u32| chance(index * 13 + 2 + salt + (turns.floor() as i64 as u32) * 1009);
    let sway = (along * TAU * (0.8 + of(0)) + of(1) * TAU).sin() * 0.012;
    let x = of(2) + (of(3) - 0.35) * 0.16 * along + sway;
    let y = 1.02 - (0.30 + 0.45 * of(4)) * along;
    let flicker = 0.75 + 0.25 * (time * (7.0 + 6.0 * of(5)) + of(1) * TAU).sin();
    Ember {
        at: Vec2::new(x, y),
        bright: (along * PI).sin().max(0.0).sqrt() * flicker,
        size: 0.4 + 0.6 * of(6),
    }
}

/// `count` embers over `rect` (as many as `effects` leave), `scale` pixels to a reference
/// one.
pub fn push_embers(
    sprites: &mut Vec<Sprite>,
    art: &GothicArt,
    rect: Rect,
    scale: f32,
    count: u32,
    time: f32,
    effects: &EffectsDetail,
) {
    for index in 0..effects.particles_of(count) {
        let Ember { at, bright, size } = ember(index, time);
        let (x, y) = (rect.x + at.x * rect.w, rect.y + at.y * rect.h);
        let mut glow = |side: f32, [r, g, b]: [u8; 3], alpha: f32| {
            let side = side * size * scale;
            let place = Rect::new(x - side / 2.0, y - side / 2.0, side, side);
            let color = [r, g, b, (alpha * bright).round() as u8];
            gothic::push_spot(sprites, art, place, color);
        };
        if effects.glows {
            glow(34.0, [220, 70, 16], 70.0);
        }
        glow(9.0, [255, 176, 84], 255.0);
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::game::world::battle_frame;

    const WINDOW: Vec2 = Vec2::new(1920.0, 1080.0);

    #[test]
    fn squads_face_off_from_the_far_left_to_the_near_right() {
        let camera = StageCamera::covering(FIELD, WINDOW);
        let on_screen = |side, cell: String| {
            let at = spot(side, Cell::parse(&cell).unwrap(), false);
            camera.point_to_screen(Vec3::new(at.x, 0.0, at.y))
        };
        let lanes = ["top", "middle", "bottom"];
        for lane in lanes {
            // The player's back, its front, the enemy's front, its back: each to the right
            // of the one before and nearer.
            let row = [
                (Side::Player, "back"),
                (Side::Player, "front"),
                (Side::Enemy, "front"),
                (Side::Enemy, "back"),
            ]
            .map(|(side, line)| on_screen(side, format!("{line} {lane}")));
            for pair in row.windows(2) {
                assert!(pair[0].x + 60.0 < pair[1].x && pair[0].y + 30.0 < pair[1].y);
            }
        }
        // Lanes go from the far right to the near left.
        for side in [Side::Player, Side::Enemy] {
            let row = lanes.map(|lane| on_screen(side, format!("front {lane}")));
            for pair in row.windows(2) {
                assert!(pair[0].x > pair[1].x + 60.0 && pair[0].y + 30.0 < pair[1].y);
            }
        }
        // A large one stands between its lane's places.
        let place = |cell: &str, large| spot(Side::Enemy, Cell::parse(cell).unwrap(), large);
        let between = (place("front middle", false) + place("back middle", false)) / 2.0;
        assert!(place("front middle", true).abs_diff_eq(between, 1e-5));
    }

    #[test]
    fn a_squad_looks_along_the_grid_at_the_other() {
        let camera = StageCamera::covering(FIELD, WINDOW);
        let on_screen = |at: Vec2| camera.point_to_screen(Vec3::new(at.x, 0.0, at.y));
        for (side, other) in [(Side::Player, Side::Enemy), (Side::Enemy, Side::Player)] {
            for lane in ["top", "middle", "bottom"] {
                let front = Cell::parse(&format!("front {lane}")).unwrap();
                let (me, foe) = (spot(side, front, false), spot(other, front, false));
                let looks = on_screen(me + 0.5 * towards_enemy(side)) - on_screen(me);
                let foe = on_screen(foe) - on_screen(me);
                assert!(looks.angle_to(foe).abs() < 0.05, "{side:?} {lane}");
            }
        }
    }

    #[test]
    fn everyone_stands_between_the_cards_and_over_the_orders() {
        // (A whole screen, and a window as wide on it.)
        for window in [WINDOW, Vec2::new(1920.0, 991.0)] {
            let camera = StageCamera::covering(FIELD, window);
            let scale = window.y / 1080.0;
            let hub = window.y - battle_frame::HUB_TOP * scale;
            let aside = 360.0;
            for side in [Side::Player, Side::Enemy] {
                for cell in Cell::all() {
                    let at = spot(side, cell, false);
                    for corner in corners(at) {
                        let shown = camera.point_to_screen(corner);
                        assert!(shown.x > aside && shown.x < window.x - aside, "{shown}");
                        assert!(shown.y < hub, "{shown} over {hub}");
                    }
                    let head = Vec3::new(at.x, SIZE, at.y);
                    let shown = camera.point_to_screen(head);
                    assert!(shown.y > 130.0, "{shown}");
                }
            }
        }
    }

    #[test]
    fn every_place_has_a_cell_of_its_own() {
        let places: Vec<Vec2> = [Side::Player, Side::Enemy]
            .into_iter()
            .flat_map(|side| Cell::all().map(move |cell| spot(side, cell, false)))
            .collect();
        for (index, &place) in places.iter().enumerate() {
            for (other, &at) in places.iter().enumerate() {
                assert_eq!(stands_on(place, false, at), index == other);
            }
            for corner in corners(place) {
                assert!(stands_on(place, false, Vec2::new(corner.x, corner.z)));
            }
        }
        // A large one has its lane's two.
        let cell = Cell::parse("front middle").unwrap();
        let large = spot(Side::Enemy, cell, true);
        let has = places.iter().filter(|&&at| stands_on(large, true, at));
        assert_eq!(has.count(), 2);
        assert!(!stands_on(large, true, Vec2::ZERO), "the gap is nobody's");
    }

    #[test]
    fn a_click_finds_the_fighter_under_it() {
        let camera = StageCamera::covering(FIELD, WINDOW);
        let foe = |index, cell: &str| Standing {
            index,
            spot: spot(Side::Enemy, Cell::parse(cell).unwrap(), false),
            tall: 1.2,
            large: false,
        };
        let foes = [
            foe(0, "front top"),
            foe(1, "back top"),
            foe(2, "back bottom"),
        ];
        let shown = |at: Vec2, up: f32| camera.point_to_screen(Vec3::new(at.x, up, at.y));
        for one in &foes {
            // Its chest, its feet, and its cell's nearest corner.
            for up in [0.02, 0.8] {
                let at = shown(one.spot, up);
                assert_eq!(pointed(&camera, &foes, at), Some(one.index), "{up}");
            }
            let [.., near] = corners(one.spot).map(|corner| camera.point_to_screen(corner));
            assert_eq!(pointed(&camera, &foes, near), Some(one.index));
        }
        // Where one stands before another, the nearer one is meant.
        let pair = [foe(0, "front top"), foe(1, "back middle")];
        let head = shown(pair[1].spot, 1.1);
        let behind = [
            Standing {
                spot: pair[1].spot - Vec2::Y * 0.6,
                ..pair[0]
            },
            pair[1],
        ];
        assert_eq!(pointed(&camera, &behind[..1], head), Some(0));
        assert_eq!(pointed(&camera, &behind, head), Some(1));
        // The gap, the player's ground and the sky are nobody's.
        let own = spot(Side::Player, Cell::parse("back bottom").unwrap(), false);
        for at in [shown(DOWN, 0.0), shown(own, 0.0), Vec2::new(960.0, 5.0)] {
            assert_eq!(pointed(&camera, &foes, at), None);
        }
    }

    #[test]
    fn the_battlefield_s_picture_has_its_camera_s_shape() {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join(PICTURE);
        let image = crate::engine::assets::load_rgba(&path).unwrap();
        let shape = image.width as f32 / image.height as f32;
        assert!((shape - FIELD.aspect).abs() < 1e-3);
        assert!(image.pixels.chunks(4).all(|pixel| pixel[3] == 255));
    }

    #[test]
    fn embers_rise_go_out_and_never_jump_while_they_glow() {
        for index in 0..30 {
            let mut before = ember(index, 0.0);
            for step in 1..2000 {
                let now = ember(index, step as f32 / 60.0);
                assert!((0.0..=1.0).contains(&now.bright));
                let moved = now.at.distance(before.at);
                assert!(moved < 0.01 || now.bright < 0.25, "{index} moved {moved}");
                before = now;
            }
        }
    }

    #[test]
    fn chances_spread_evenly() {
        let values: Vec<f32> = (0..4000).map(chance).collect();
        assert!(values.iter().all(|value| (0.0..1.0).contains(value)));
        let mean = values.iter().sum::<f32>() / values.len() as f32;
        assert!((mean - 0.5).abs() < 0.03, "{mean}");
    }
}
