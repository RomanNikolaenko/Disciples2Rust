//! The runic circle that lies under the selected hero, on the tile under the pointer and
//! where a planned way ends, and the light about a figure singled out.
//!
//! The circle (two rings, a band of runes between them, eight spikes, a dark halo under it
//! all), its turning and the colors of both follow Gallean's (WorldCursorGeometry,
//! RuneGeometry, Rune and its theme; Apache-2.0, see licenses/GALLEAN.md). It is drawn once
//! into a picture; the ground paints it in its two colors wherever it is wanted.

use std::f32::consts::{FRAC_PI_4, PI, TAU};

use glam::Vec2;

use crate::engine::assets::{RgbaImage, srgb_to_linear};
use crate::engine::render::scene_renderer::GroundMark;

/// The picture's side (px).
const SIDE: u32 = 512;
/// Lengths are shares of the circle's radius, to the long spikes' tips; the picture shows
/// this many of them each way: the halo's edge and a clear rim lie beyond the tips.
const SPAN: f32 = 1.06;
/// The circle's radius in tiles: the long spikes reach a tile's corners.
pub const RADIUS: f32 = std::f32::consts::FRAC_1_SQRT_2;
/// Its rings, from and to.
const RINGS: [[f32; 2]; 2] = [[0.57, 0.62], [0.33, 0.36]];
/// Its spikes: how many, half the angle of one's foot and of its waist (degrees), how far
/// out the waist is, and the tips of every other one.
const SPIKES: f32 = 8.0;
const FOOT: f32 = 10.0;
const WAIST: [f32; 2] = [2.2, 0.73];
const TIPS: [f32; 2] = [1.0, 0.84];
/// The runes' band, a rune's width against its height, the width of its strokes and how
/// much of its color shows; the room a rune takes, and the gap after a word.
const BAND: [f32; 2] = [0.39, 0.53];
const RUNE_WIDTH: f32 = 0.62;
const STROKE: f32 = 0.028;
const RUNES_SHOW: f32 = 0.8;
const GAP: f32 = 0.5;
/// The halo reaches this far from everything.
const HALO: f32 = 0.045;
/// The color changes from the one within to the one at the rim between these.
const GRADIENT: [f32; 2] = [0.33, 1.0];
/// How fast it turns (radians per second).
const TURN: f32 = PI / 6.0;

/// A rune: its strokes, each from point to point; across and down, -1 to 1.
type Rune = &'static [&'static [[f32; 2]]];

const GEBO: Rune = &[&[[-0.6, -1.0], [0.6, 1.0]], &[[0.6, -1.0], [-0.6, 1.0]]];
const OTHALA: Rune = &[&[
    [0.6, 1.0],
    [-0.55, -0.3],
    [0.0, -1.0],
    [0.55, -0.3],
    [-0.6, 1.0],
]];
const WUNJO: Rune = &[&[[-0.5, 1.0], [-0.5, -1.0], [0.5, -0.5], [-0.5, 0.0]]];
const HAGALAZ: Rune = &[
    &[[-0.6, -1.0], [-0.6, 1.0]],
    &[[0.6, -1.0], [0.6, 1.0]],
    &[[-0.6, -0.45], [0.6, 0.25]],
];
const EHWAZ: Rune = &[&[
    [-0.6, 1.0],
    [-0.6, -1.0],
    [0.0, -0.35],
    [0.6, -1.0],
    [0.6, 1.0],
]];
const RAIDO: Rune = &[&[
    [-0.55, 1.0],
    [-0.55, -1.0],
    [0.5, -0.5],
    [-0.55, 0.0],
    [0.6, 1.0],
]];
const FEHU: Rune = &[
    &[[-0.5, -1.0], [-0.5, 1.0]],
    &[[-0.5, -0.35], [0.6, -1.0]],
    &[[-0.5, 0.2], [0.6, -0.45]],
];
const ANSUZ: Rune = &[
    &[[-0.5, 1.0], [-0.5, -1.0], [0.6, -0.35]],
    &[[-0.5, -0.45], [0.6, 0.2]],
];
const TIWAZ: Rune = &[
    &[[0.0, -1.0], [0.0, 1.0]],
    &[[-0.6, -0.35], [0.0, -1.0], [0.6, -0.35]],
];
const LAGUZ: Rune = &[&[[-0.3, 1.0], [-0.3, -1.0], [0.5, -0.4]]];
const DAGAZ: Rune = &[&[
    [-0.8, -1.0],
    [0.8, 1.0],
    [0.8, -1.0],
    [-0.8, 1.0],
    [-0.8, -1.0],
]];
const SOWILO: Rune = &[&[[0.4, -1.0], [-0.5, -0.25], [0.5, 0.25], [-0.4, 1.0]]];
const COLON: Rune = &[&[[0.0, -0.55], [0.0, -0.35]], &[[0.0, 0.35], [0.0, 0.55]]];
/// What the band says, word by word.
const INSCRIPTION: [&[Rune]; 4] = [
    &[GEBO, OTHALA],
    &[WUNJO, HAGALAZ, EHWAZ, RAIDO, EHWAZ],
    &[FEHU, ANSUZ, TIWAZ, EHWAZ],
    &[LAGUZ, EHWAZ, ANSUZ, DAGAZ, SOWILO],
];

/// What a circle tells by its colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tells {
    /// The selected hero, one with no steps left, and a foe looked at.
    Selected,
    Spent,
    Foe,
    /// What the pointer is over, and what a spell is aimed at.
    Pointed,
    Aimed,
    /// Where a way ends: this turn, later, and in an attack.
    Goal,
    Later,
    Attack,
}

impl Tells {
    /// The colors within and at the rim (sRGB and alpha).
    pub fn colors(self) -> [[u8; 4]; 2] {
        match self {
            Self::Selected => [[206, 228, 255, 245], [116, 176, 255, 240]],
            Self::Spent => [[236, 232, 222, 235], [168, 170, 176, 225]],
            Self::Foe | Self::Attack => [[255, 182, 156, 245], [206, 60, 46, 240]],
            Self::Pointed => [[255, 252, 190, 250], [222, 212, 72, 240]],
            Self::Aimed => [[222, 206, 255, 230], [132, 98, 214, 220]],
            Self::Goal => [[255, 238, 176, 250], [222, 172, 74, 240]],
            Self::Later => [[236, 232, 222, 235], [156, 150, 138, 225]],
        }
    }

    /// The light about a figure that the circle's meaning belongs to (linear), if it has
    /// any.
    pub fn light(self) -> Option<[f32; 3]> {
        let srgb: [u8; 3] = match self {
            Self::Selected => [116, 176, 255],
            Self::Spent => [168, 170, 176],
            Self::Foe | Self::Attack => [232, 64, 52],
            _ => return None,
        };
        Some(srgb.map(|value| srgb_to_linear(f32::from(value) / 255.0)))
    }
}

/// How far a circle has turned after `dt` more seconds.
pub fn turned(angle: f32, dt: f32) -> f32 {
    (angle + TURN * dt) % TAU
}

/// The circle about `center` (world x, z), turned by `angle`.
pub fn mark(center: Vec2, tells: Tells, angle: f32) -> GroundMark {
    let colors = tells.colors().map(|[r, g, b, a]| {
        let [r, g, b, a] = [r, g, b, a].map(|value| f32::from(value) / 255.0);
        [srgb_to_linear(r), srgb_to_linear(g), srgb_to_linear(b), a]
    });
    GroundMark {
        center,
        radius: RADIUS * SPAN,
        angle,
        colors,
    }
}

/// The circle's picture as [`GroundMark`] wants it.
pub fn picture() -> RgbaImage {
    let radius = SIDE as f32 / 2.0;
    let scale = radius / SPAN;
    let strokes = strokes();
    // How far each pixel lies from the nearest stroke of a rune.
    let mut from_runes = vec![f32::INFINITY; (SIDE * SIDE) as usize];
    let margin = STROKE + HALO + 2.0 / scale;
    for &[from, to] in &strokes {
        let low = ((from.min(to) - margin) * scale + radius).max(Vec2::ZERO);
        let high = ((from.max(to) + margin) * scale + radius).min(Vec2::splat(SIDE as f32));
        for y in low.y as u32..high.y as u32 {
            for x in low.x as u32..high.x as u32 {
                let at = (Vec2::new(x as f32, y as f32) + 0.5 - radius) / scale;
                let nearest = &mut from_runes[(y * SIDE + x) as usize];
                *nearest = nearest.min(from_stroke(at, [from, to]));
            }
        }
    }
    let cover = |depth: f32| (depth * scale + 0.5).clamp(0.0, 1.0);
    let byte = |share: f32| (share.clamp(0.0, 1.0) * 255.0).round() as u8;
    let mut pixels = Vec::with_capacity(from_runes.len() * 4);
    for (index, from_rune) in from_runes.into_iter().enumerate() {
        let (x, y) = (index as u32 % SIDE, index as u32 / SIDE);
        let at = (Vec2::new(x as f32, y as f32) + 0.5 - radius) / scale;
        let out = at.length();
        let from_rings = RINGS.map(|[from, to]| (from - out).max(out - to));
        let from_frame = from_rings[0].min(from_rings[1]).min(from_spike(at));
        // The runes end where their band does.
        let from_rune = from_rune.max(BAND[0] - out).max(out - BAND[1]);
        let shown = cover(-from_frame).max(cover(-from_rune) * RUNES_SHOW);
        let halo = cover(HALO - from_frame.min(from_rune));
        let outwards = (out - GRADIENT[0]) / (GRADIENT[1] - GRADIENT[0]);
        pixels.extend([byte(shown), byte(halo), byte(outwards), 255]);
    }
    RgbaImage {
        width: SIDE,
        height: SIDE,
        pixels,
    }
}

/// The strokes of all the band's runes, in the circle's lengths (right and down): counter-
/// clockwise from the top, each rune's head towards the middle.
fn strokes() -> Vec<[Vec2; 2]> {
    let half_height = (BAND[1] - BAND[0]) / 2.0;
    let half = Vec2::new(half_height * RUNE_WIDTH, half_height);
    let middle = (BAND[0] + BAND[1]) / 2.0;
    let room: f32 = (INSCRIPTION.iter())
        .map(|word| word.len() as f32 + GAP)
        .sum();
    let mut strokes = Vec::new();
    let mut put = |rune: Rune, taken: f32| {
        let (sin, cos) = (-TAU / 4.0 - taken / room * TAU).sin_cos();
        let place = |[x, y]: [f32; 2]| {
            let [x, y] = [x * half.x, y * half.y + middle];
            Vec2::new(sin * x + cos * y, sin * y - cos * x)
        };
        for stroke in rune {
            strokes.extend(
                stroke
                    .windows(2)
                    .map(|pair| [place(pair[0]), place(pair[1])]),
            );
        }
    };
    let mut taken = 0.0;
    for word in INSCRIPTION {
        for rune in word {
            put(rune, taken + 0.5);
            taken += 1.0;
        }
        put(COLON, taken + GAP / 2.0);
        taken += GAP;
    }
    strokes
}

/// How far `at` lies from a stroke with square ends (inside it: below 0).
fn from_stroke(at: Vec2, [from, to]: [Vec2; 2]) -> f32 {
    let along = (to - from).normalize_or(Vec2::X);
    let local = at - (from + to) / 2.0;
    let half = Vec2::new(from.distance(to) / 2.0 + STROKE / 2.0, STROKE / 2.0);
    from_box(Vec2::new(local.dot(along), local.dot(along.perp())), half)
}

fn from_box(at: Vec2, half: Vec2) -> f32 {
    let past = at.abs() - half;
    past.max(Vec2::ZERO).length() + past.max_element().min(0.0)
}

/// How far `at` lies from the nearest spike (inside it: below 0).
fn from_spike(at: Vec2) -> f32 {
    // Every spike lies alike about its own middle line, and both its halves do.
    let turn = at.y.atan2(at.x) / FRAC_PI_4;
    let nearest = turn.round();
    let away = ((turn - nearest) * TAU / SPIKES).abs();
    let at = at.length() * Vec2::new(away.cos(), away.sin());
    let corner = |degrees: f32, out: f32| out * Vec2::from_angle(degrees.to_radians());
    let foot = corner(FOOT, RINGS[0][0]);
    let waist = corner(WAIST[0], WAIST[1]);
    let tip = Vec2::new(TIPS[usize::from(nearest as i32 % 2 != 0)], 0.0);
    // Inside it is within every side; outside, the nearest side tells how far.
    let outline = [Vec2::new(foot.x, 0.0), foot, waist, tip];
    let mut distance = f32::INFINITY;
    let mut inside = false;
    for pair in outline.windows(2) {
        let [from, to] = [pair[0], pair[1]];
        let along = to - from;
        let share = ((at - from).dot(along) / along.length_squared()).clamp(0.0, 1.0);
        distance = distance.min(at.distance(from + along * share));
        // Its middle line closes the half: a ray towards it crosses each side once.
        if (from.x > at.x) != (to.x > at.x) {
            let y = from.y + (at.x - from.x) / along.x * along.y;
            inside |= at.y <= y;
        }
    }
    if inside { -distance } else { distance }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What the picture has at `at` (in the circle's lengths, right and down).
    fn seen(picture: &RgbaImage, at: Vec2) -> [u8; 4] {
        let place = (at / SPAN * 0.5 + 0.5) * SIDE as f32;
        let index = (place.y as u32 * SIDE + place.x as u32) as usize * 4;
        picture.pixels[index..index + 4].try_into().unwrap()
    }

    #[test]
    fn the_circle_has_its_rings_spikes_and_runes_on_a_dark_halo() {
        let picture = picture();
        assert_eq!(picture.pixels.len(), (SIDE * SIDE * 4) as usize);
        let out = |degrees: f32, out: f32| out * Vec2::from_angle(degrees.to_radians());
        for degrees in [20.0, 110.0, 200.0, 290.0] {
            assert_eq!(
                seen(&picture, out(degrees, 0.595))[..2],
                [255, 255],
                "outer ring"
            );
            assert_eq!(
                seen(&picture, out(degrees, 0.345))[..2],
                [255, 255],
                "inner ring"
            );
            assert_eq!(
                seen(&picture, out(degrees, 0.8))[..2],
                [0, 0],
                "between spikes"
            );
            assert_eq!(seen(&picture, out(degrees, 0.2))[..2], [0, 0], "its middle");
        }
        // Every other spike is a long one.
        for spike in 0..8 {
            let far = seen(&picture, out(45.0 * spike as f32, 0.9));
            assert_eq!(far[0] > 200, spike % 2 == 0, "spike {spike}");
            assert!(seen(&picture, out(45.0 * spike as f32, 0.78))[0] > 200);
        }
        // Dark just outside the ring, clear at the picture's rim.
        assert_eq!(seen(&picture, out(22.0, 0.65))[..2], [0, 255]);
        let clear = (0..SIDE).all(|x| picture.pixels[x as usize * 4..][..2] == [0, 0]);
        assert!(clear);
        // From one color to the other, outwards.
        let along = [0.3, 0.6, 1.0].map(|at| seen(&picture, out(5.0, at))[2]);
        assert!(along[0] == 0 && along[1] > 80 && along[1] < 130 && along[2] == 255);
        // The runes show a little less than the frame, only on their band.
        let runes: Vec<u8> = (0..720)
            .map(|step| seen(&picture, out(step as f32 / 2.0, 0.46))[0])
            .collect();
        let most = runes.iter().max().copied().unwrap_or_default();
        assert_eq!(most, (RUNES_SHOW * 255.0).round() as u8);
        assert!(runes.contains(&0));
    }

    #[test]
    fn the_inscription_goes_round_without_a_rune_over_another() {
        let strokes = strokes();
        assert!(!strokes.is_empty());
        for stroke in strokes.iter().flatten() {
            let out = stroke.length();
            assert!((BAND[0] - 0.01..BAND[1] + 0.01).contains(&out), "{out}");
        }
        // The first rune stands left of the top, its head towards the middle.
        let first = strokes[0].map(|end| end.length());
        assert!(strokes[0][0].x < 0.0 && strokes[0][0].y < 0.0);
        assert!(first[0] < first[1]);
    }

    #[test]
    fn only_figures_the_player_deals_with_have_light() {
        assert!(Tells::Selected.light().is_some_and(|[r, _, b]| b > r));
        assert!(Tells::Foe.light().is_some_and(|[r, _, b]| r > b));
        assert_eq!(Tells::Pointed.light(), None);
        let mark = mark(Vec2::new(3.5, 4.5), Tells::Selected, 0.5);
        assert_eq!((mark.center, mark.angle), (Vec2::new(3.5, 4.5), 0.5));
        assert!(mark.radius > 0.7 && mark.radius < 0.8, "a tile's corners");
        assert!(turned(TAU - 0.01, 1.0) < TURN);
    }
}
