//! How a planned way is drawn over the map: dashes that march from the figure towards the
//! goal, a diamond on each tile between them, and over each step the movement points the
//! way there takes in all. What this turn's points do not reach is gray. (The circles at
//! its ends lie on the ground: see [`super::rune_circle`].)
//!
//! The look and what the numbers count follow Gallean's (WorldPathGeometry, its path
//! overlay and theme; Apache-2.0, see licenses/GALLEAN.md), whose lengths were set for a map
//! of [`UNITS_PER_TILE`] pixels a tile.

use std::f32::consts::{SQRT_2, TAU};

use glam::{Vec2, Vec3};

use super::figure;
use super::marks::{self, Marks};
use super::relief::Relief;
use super::rune_circle::{self, Tells};
use crate::engine::render::ui_renderer::{LabelId, TextAlign, TextStyle, UiFrame, UiRenderer};
use crate::engine::scene::iso_camera::IsoCamera;
use crate::engine::ui::geometry::Rect;
use crate::game::menus::widgets;

/// Lengths below are in units: this many of them are a tile's width on the screen, until
/// the view comes so near that one would be larger than the second (reference px).
const UNITS_PER_TILE: f32 = 64.0;
const LARGEST_UNIT: f32 = 3.0;
/// A dash and the gap after it, the stroke's width, that of its bright middle and its
/// outline's, how far the outline sticks out at the ends, and how fast the dashes march (a
/// second).
const DASH: f32 = 4.0;
const GAP: f32 = 3.0;
const WIDTH: f32 = 1.6;
const MIDDLE: f32 = 0.7;
const OUTLINE: f32 = 2.8;
const OVERHANG: f32 = 0.4;
const MARCH: f32 = 6.0;
/// The line is cut into this many pieces a step, to follow the relief.
const PIECES: usize = 4;
/// A diamond's size, its outline's width, and how large its layers are, from the rim in:
/// the change from the outer color to the inner, the dark ground, and the middle.
const DIAMOND: Vec2 = Vec2::new(13.2, 10.4);
const DIAMOND_OUTLINE: f32 = 2.6;
const DIAMOND_LAYERS: [f32; 3] = [0.8, 0.55, 0.25];
/// The dashes keep this far from a diamond's middle, and from the circles at the way's
/// start and end (shares of a circle's radius).
const CLEAR_OF_DIAMOND: f32 = 9.0;
const CLEAR_OF_CIRCLES: [f32; 2] = [0.5625, 0.6875];
/// A number's size and its outline's reach, and the gap between it and what is under it.
const NUMBER: f32 = 9.0;
const NUMBER_OUTLINE: f32 = 1.2;
const NUMBER_GAP: f32 = 2.0;
/// How high the digits are (a share of the text's size).
const DIGITS_HEIGHT: f32 = 0.73;
/// Colors (sRGB): the outlines, and the ground within a diamond. The others are the
/// circles' (see [`Tells::colors`]).
const RIM: [u8; 4] = [30, 21, 12, 210];
const GROUND: [u8; 4] = [56, 40, 24, 255];

/// One step of a way.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    /// Where it leads.
    pub tile: (usize, usize),
    /// The movement points of the way up to its end.
    pub spent: u32,
    /// What its colors tell: [`Tells::Goal`], [`Tells::Attack`] or [`Tells::Later`].
    pub tells: Tells,
}

/// The steps along `tiles` (the figure's own first), costing `costs` and taken in `turns`
/// (0: this one; see [`super::turns::turns_of_steps`]); at the end it may be to `attack`.
pub fn steps(tiles: &[(usize, usize)], costs: &[u32], turns: &[u32], attack: bool) -> Vec<Step> {
    let mut spent = 0_u32;
    (tiles.iter().skip(1).zip(costs).zip(turns))
        .map(|((&tile, &cost), &turn)| {
            spent = spent.saturating_add(cost);
            let tells = match (turn, attack) {
                (0, false) => Tells::Goal,
                (0, true) => Tells::Attack,
                _ => Tells::Later,
            };
            Step { tile, spent, tells }
        })
        .collect()
}

/// Draws ways; keeps the numbers' labels and the march's time.
#[derive(Debug, Default)]
pub struct TrailView {
    /// One a step.
    numbers: Vec<LabelId>,
    /// How far the dashes have marched, units (within one dash and gap).
    marched: f32,
}

impl TrailView {
    pub fn update(&mut self, dt: f32) {
        if dt.is_finite() && dt > 0.0 {
            self.marched = (self.marched + MARCH * dt) % (DASH + GAP);
        }
    }

    /// The way from the tile `from` along `steps`.
    pub fn draw(
        &mut self,
        renderer: &mut UiRenderer,
        frame: &mut UiFrame,
        marks: &Marks,
        (camera, relief): (&IsoCamera, &Relief),
        scale: f32,
        (from, steps): ((usize, usize), &[Step]),
    ) {
        let on_screen = |point: Vec2| {
            camera.point_to_screen(Vec3::new(point.x, relief.height(point.x, point.y), point.y))
        };
        // How large a tile is on the screen, seen from its corner as the map usually is.
        let unit = (camera.zoom() * SQRT_2 / UNITS_PER_TILE).min(LARGEST_UNIT * scale);
        let viewport = camera.viewport();
        let margin = Vec2::splat(DIAMOND.x.max(3.0 * NUMBER) * unit);
        let visible =
            |low: Vec2, high: Vec2| high.cmpge(-margin).all() && low.cmple(viewport + margin).all();
        let last = steps.len().saturating_sub(1);
        let sprites = &mut frame.group_sprites;

        let mut start = figure::tile_center(from);
        for (index, step) in steps.iter().enumerate() {
            let (a, b) = (start, figure::tile_center(step.tile));
            start = b;
            let (seen_a, seen_b) = (on_screen(a), on_screen(b));
            if !visible(seen_a.min(seen_b), seen_a.max(seen_b)) {
                continue;
            }
            let clear = |circle: Option<f32>| match circle {
                Some(share) => share * rune_circle::RADIUS / a.distance(b),
                None => CLEAR_OF_DIAMOND * unit / seen_a.distance(seen_b),
            };
            let [first, end] = CLEAR_OF_CIRCLES;
            let begins = clear((index == 0).then_some(first));
            let ends = 1.0 - clear((index == last).then_some(end));
            // (Not a number, too: seen from beside, a step along the view has no length.)
            if begins.is_nan() || ends.is_nan() || begins >= ends {
                continue;
            }
            let line: Vec<Vec2> = (0..=PIECES)
                .map(|piece| begins + (ends - begins) * piece as f32 / PIECES as f32)
                .map(|along| on_screen(a.lerp(b, along)))
                .collect();
            let marching = dashes(&line, DASH * unit, GAP * unit, self.marched * unit);
            let [inner, outer] = step.tells.colors();
            for (width, color, more) in [
                (OUTLINE, RIM, OVERHANG),
                (WIDTH, outer, 0.0),
                (MIDDLE, inner, 0.0),
            ] {
                for &[from, to] in &marching {
                    let more = (to - from).normalize_or_zero() * more * unit;
                    let stroke = [from - more, to + more];
                    marks::push_line(sprites, marks.line, stroke, width * unit, color);
                }
            }
        }

        for step in &steps[..last] {
            let at = on_screen(figure::tile_center(step.tile));
            if !visible(at, at) {
                continue;
            }
            let [inner, outer] = step.tells.colors();
            let [change, ground, middle] = DIAMOND_LAYERS;
            let mut soft = inner;
            soft[3] /= 2;
            let outlined = DIAMOND + DIAMOND_OUTLINE * SQRT_2;
            for (size, color) in [
                (outlined, RIM),
                (DIAMOND, outer),
                (DIAMOND * change, soft),
                (DIAMOND * ground, GROUND),
                (DIAMOND * middle, inner),
            ] {
                marks::push_mark(sprites, marks.diamond, at, size * unit, color);
            }
        }

        while self.numbers.len() < steps.len() {
            let style = TextStyle {
                bold: false,
                align: TextAlign::Center,
            };
            self.numbers.push(renderer.create_label("", style));
        }
        let size = (NUMBER * unit).round();
        for (index, (step, &label)) in steps.iter().zip(&self.numbers).enumerate() {
            let middle = figure::tile_center(step.tile);
            let at = on_screen(middle);
            if !visible(at, at) {
                continue;
            }
            // How far up the screen what it stands over reaches.
            let under = if index == last {
                let radius = CLEAR_OF_CIRCLES[1] * rune_circle::RADIUS;
                let [across, down] =
                    [Vec2::X, Vec2::Y].map(|way| on_screen(middle + way * radius).y - at.y);
                across.hypot(down)
            } else {
                DIAMOND.y / 2.0 * unit
            };
            let line = at.y - under - NUMBER_GAP * unit - DIGITS_HEIGHT * size / 2.0;
            let rect = Rect::new(
                at.x - 2.0 * size,
                line - 0.65 * size,
                4.0 * size,
                1.3 * size,
            );
            renderer.set_label_text(label, &step.spent.to_string());
            for way in 0..8 {
                let off = Vec2::from_angle(way as f32 / 8.0 * TAU) * NUMBER_OUTLINE * unit;
                let rect = Rect::new(rect.x + off.x, rect.y + off.y, rect.w, rect.h);
                widgets::push_label(frame, label, rect, size, RIM, false);
            }
            let [color, _] = step.tells.colors();
            widgets::push_label(frame, label, rect, size, color, false);
        }
    }
}

/// `line` cut into dashes `dash` long and `gap` apart, moved `marched` along it.
fn dashes(line: &[Vec2], dash: f32, gap: f32, marched: f32) -> Vec<[Vec2; 2]> {
    let period = dash + gap;
    let mut found: Vec<[Vec2; 2]> = Vec::new();
    if dash.is_nan() || dash <= 0.0 || gap.is_nan() || gap <= 0.0 || !marched.is_finite() {
        return found;
    }
    // Where the piece starts in the pattern: 0..dash inside a dash, then the gap.
    let mut along = (-marched).rem_euclid(period);
    let mut open = false;
    for pair in line.windows(2) {
        let (from, to) = (pair[0], pair[1]);
        let length = from.distance(to);
        if !length.is_finite() || length <= 0.0 {
            continue;
        }
        let direction = (to - from) / length;
        let mut at = 0.0;
        while at < length {
            let inside = along < dash;
            let left = if inside { dash - along } else { period - along };
            let end = (at + left).min(length);
            if inside {
                let (a, b) = (from + direction * at, from + direction * end);
                match found.last_mut().filter(|_| open) {
                    // A dash round a bend of the line goes straight across it.
                    Some(last) => last[1] = b,
                    None => found.push([a, b]),
                }
            }
            let whole = at + left <= length;
            along = if whole {
                if inside { dash } else { 0.0 }
            } else {
                along + (end - at)
            };
            // Cut by the piece's end, the dash goes on in the next one.
            open = inside && !whole;
            at = end;
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_count_the_points_of_the_whole_way() {
        let tiles = [(1, 1), (2, 1), (3, 2), (4, 2)];
        let (costs, turns) = ([10, 15, 10], [0, 0, 1]);
        let told = |attack| {
            steps(&tiles, &costs, &turns, attack)
                .iter()
                .map(|step| (step.tile, step.spent, step.tells))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            told(false),
            [
                ((2, 1), 10, Tells::Goal),
                ((3, 2), 25, Tells::Goal),
                ((4, 2), 35, Tells::Later),
            ]
        );
        // An attack is red as far as this turn goes.
        assert_eq!(told(true)[1], ((3, 2), 25, Tells::Attack));
        assert_eq!(told(true)[2].2, Tells::Later);
        assert!(steps(&tiles[..1], &[], &[], false).is_empty());
        assert!(steps(&[], &[], &[], true).is_empty());
    }

    #[test]
    fn dashes_repeat_along_the_line_and_march() {
        let line = [Vec2::ZERO, Vec2::new(40.0, 0.0)];
        let found = dashes(&line, 6.0, 4.0, 0.0);
        assert_eq!(found.len(), 4);
        assert_eq!(found[1].map(|end| end.x), [10.0, 16.0]);
        // Marched on by 3: each starts 3 farther, the last of the one before coming in.
        let moved = dashes(&line, 6.0, 4.0, 3.0);
        assert_eq!(moved[0].map(|end| end.x), [3.0, 9.0]);
        let more = dashes(&line, 6.0, 4.0, 7.0);
        assert_eq!(more[0].map(|end| end.x), [0.0, 3.0]);
        // A whole period on, it looks the same.
        assert_eq!(dashes(&line, 6.0, 4.0, 10.0), found);
    }

    #[test]
    fn a_dash_goes_round_a_bend_and_nonsense_draws_nothing() {
        let line = [Vec2::ZERO, Vec2::new(12.0, 0.0), Vec2::new(12.0, 20.0)];
        let found = dashes(&line, 6.0, 4.0, 0.0);
        assert_eq!(found[1][0], Vec2::new(10.0, 0.0));
        assert!(found[1][1].abs_diff_eq(Vec2::new(12.0, 4.0), 1e-4));
        assert!(found[2][0].abs_diff_eq(Vec2::new(12.0, 8.0), 1e-4));

        assert!(dashes(&line, 0.0, 4.0, 0.0).is_empty());
        assert!(dashes(&line, f32::NAN, 4.0, 0.0).is_empty());
        assert!(dashes(&line, 6.0, 0.0, 0.0).is_empty());
        assert!(dashes(&line[..1], 6.0, 4.0, 0.0).is_empty());
        assert!(dashes(&[Vec2::ONE, Vec2::ONE], 6.0, 4.0, 0.0).is_empty());
    }
}
