//! How a planned way is drawn over the map: dashes that march from the figure towards the
//! goal, a numbered diamond where each turn's walk ends, and a ring round the goal.
//!
//! The look (marching dashes with a dark outline, diamonds with the turns' numbers, the
//! ellipse at the goal) follows Gallean's path overlay (Apache-2.0, see
//! licenses/GALLEAN.md).

use glam::{Vec2, Vec3};

use super::figure;
use super::marks::{self, Marks};
use super::relief::Relief;
use crate::engine::render::ui_renderer::{LabelId, TextAlign, TextStyle, UiFrame, UiRenderer};
use crate::engine::scene::iso_camera::{IsoCamera, PITCH};
use crate::engine::ui::geometry::Rect;
use crate::game::menus::widgets;

/// A dash and the gap after it, the stroke's width and its outline's (reference px), and
/// how fast the dashes march (reference px a second).
const DASH: f32 = 11.0;
const GAP: f32 = 8.0;
const WIDTH: f32 = 3.4;
const OUTLINE: f32 = 6.2;
const MARCH: f32 = 16.0;
/// The line is cut into this many pieces a step, to follow the relief.
const PIECES: usize = 4;
/// The numbered diamond's side: a share of a tile's width on screen, kept between two
/// sizes (reference px); and the number's height, a share of it.
const STOP: (f32, [f32; 2]) = (0.5, [26.0, 60.0]);
const NUMBER: f32 = 0.42;
/// The ring round the goal: its width in tiles.
const GOAL: f32 = 0.95;
/// Colors (sRGB): steps taken this turn and later, an attack's ring, the outlines and
/// the numbers.
const NOW: [u8; 4] = [246, 206, 120, 245];
const LATER: [u8; 4] = [204, 122, 92, 235];
const ATTACK: [u8; 4] = [232, 74, 48, 245];
const RIM: [u8; 4] = [24, 16, 8, 200];
const DIGITS: [u8; 4] = [30, 20, 10, 255];

/// A way to draw.
pub struct Trail<'a> {
    /// Its tiles, the figure's own first.
    pub tiles: &'a [(usize, usize)],
    /// The turn each of its steps is taken in, 0 now (see
    /// [`super::turns::turns_of_steps`]).
    pub turns: &'a [u32],
    /// It ends in an attack.
    pub attack: bool,
}

/// Draws ways; keeps the numbers' labels and the march's time.
#[derive(Debug, Default)]
pub struct TrailView {
    /// Label `n` reads `n + 1`.
    numbers: Vec<LabelId>,
    /// How far the dashes have marched, reference px (within one dash and gap).
    marched: f32,
}

impl TrailView {
    pub fn update(&mut self, dt: f32) {
        if dt.is_finite() && dt > 0.0 {
            self.marched = (self.marched + MARCH * dt) % (DASH + GAP);
        }
    }

    pub fn draw(
        &mut self,
        renderer: &mut UiRenderer,
        frame: &mut UiFrame,
        marks: &Marks,
        view: (&IsoCamera, &Relief),
        scale: f32,
        trail: &Trail<'_>,
    ) {
        let (camera, relief) = view;
        let on_screen = |point: Vec2| {
            camera.point_to_screen(Vec3::new(point.x, relief.height(point.x, point.y), point.y))
        };
        let viewport = camera.viewport();
        let visible = |at: Vec2, margin: f32| {
            at.cmpge(Vec2::splat(-margin)).all() && at.cmple(viewport + margin).all()
        };
        let Some(&goal) = trail.tiles.last() else {
            return;
        };

        // The goal's ring lies on the ground, under the dashes.
        let color_of = |turn: u32| if turn == 0 { NOW } else { LATER };
        let last_turn = trail.turns.last().copied().unwrap_or(0);
        let goal_at = on_screen(figure::tile_center(goal));
        let across = camera.zoom() * GOAL;
        let ring = Vec2::new(across, across * PITCH.sin());
        if visible(goal_at, across) {
            let color = if trail.attack {
                ATTACK
            } else {
                color_of(last_turn)
            };
            let sprites = &mut frame.group_sprites;
            marks::push_mark(sprites, marks.ring, goal_at, ring * 1.06, RIM);
            marks::push_mark(sprites, marks.ring, goal_at, ring, color);
        }

        // The line over the ground, each piece with the step it belongs to.
        let mut line = Vec::with_capacity(trail.tiles.len() * PIECES);
        for (step, pair) in trail.tiles.windows(2).enumerate() {
            let [from, to] = [pair[0], pair[1]].map(figure::tile_center);
            for piece in 0..PIECES {
                let t = piece as f32 / PIECES as f32;
                line.push((on_screen(from.lerp(to, t)), step));
            }
        }
        line.push((goal_at, trail.tiles.len().saturating_sub(2)));
        let marching = dashes(
            &line,
            DASH * scale,
            GAP * scale,
            self.marched * scale,
            |a, b| visible((a + b) / 2.0, a.distance(b) + DASH * scale),
        );
        for (width, outline) in [(OUTLINE * scale, true), (WIDTH * scale, false)] {
            // The outline sticks out past the dash's ends as well.
            let more = if outline {
                (OUTLINE - WIDTH) / 2.0 * scale
            } else {
                0.0
            };
            for dash in &marching {
                let along = (dash.to - dash.from).normalize_or_zero() * more;
                let turn = trail.turns.get(dash.step).copied().unwrap_or(0);
                marks::push_line(
                    &mut frame.group_sprites,
                    marks.line,
                    [dash.from - along, dash.to + along],
                    width,
                    if outline { RIM } else { color_of(turn) },
                );
            }
        }

        // Where each turn's walk ends, its number; a way walked at once needs none.
        if last_turn == 0 {
            return;
        }
        let (share, [low, high]) = STOP;
        let stop = (camera.zoom() * share).clamp(low * scale, high * scale);
        for (index, &turn) in trail.turns.iter().enumerate() {
            if trail.turns.get(index + 1) == Some(&turn) {
                continue;
            }
            let Some(&tile) = trail.tiles.get(index + 1) else {
                break;
            };
            let at = on_screen(figure::tile_center(tile));
            if !visible(at, stop) {
                continue;
            }
            let sprites = &mut frame.group_sprites;
            marks::push_mark(sprites, marks.diamond, at, Vec2::splat(stop), RIM);
            marks::push_mark(
                sprites,
                marks.diamond,
                at,
                Vec2::splat(stop * 0.84),
                color_of(turn),
            );
            let label = self.number(renderer, turn as usize);
            let size = (stop * NUMBER).round();
            widgets::push_label(
                frame,
                label,
                Rect::new(
                    (at.x - stop / 2.0).round(),
                    (at.y - size * 0.62).round(),
                    stop.round(),
                    (size * 1.3).round(),
                ),
                size,
                DIGITS,
                false,
            );
        }
    }

    /// The label of turn `turn` (0: this one, "1").
    fn number(&mut self, renderer: &mut UiRenderer, turn: usize) -> LabelId {
        while self.numbers.len() <= turn {
            let text = (self.numbers.len() + 1).to_string();
            self.numbers.push(renderer.create_label(
                &text,
                TextStyle {
                    bold: true,
                    align: TextAlign::Center,
                },
            ));
        }
        self.numbers[turn]
    }
}

/// One dash of a line, and the step it lies on (where it starts).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Dash {
    from: Vec2,
    to: Vec2,
    step: usize,
}

/// `line` (its points, each with the step its piece ahead belongs to) cut into dashes
/// `dash` long and `gap` apart, moved `marched` along it. Pieces `shown` says no to have
/// none (they keep their length, so the dashes elsewhere stay put).
fn dashes(
    line: &[(Vec2, usize)],
    dash: f32,
    gap: f32,
    marched: f32,
    shown: impl Fn(Vec2, Vec2) -> bool,
) -> Vec<Dash> {
    let period = dash + gap;
    let mut found: Vec<Dash> = Vec::new();
    if dash.is_nan() || dash <= 0.0 || gap.is_nan() || gap < 0.0 || !marched.is_finite() {
        return found;
    }
    // Where the piece starts in the pattern: 0..dash inside a dash, then the gap.
    let mut along = (-marched).rem_euclid(period);
    let mut open = false;
    for pair in line.windows(2) {
        let ((from, step), (to, _)) = (pair[0], pair[1]);
        let length = from.distance(to);
        if !length.is_finite() || length <= 0.0 {
            continue;
        }
        if !shown(from, to) {
            along = (along + length).rem_euclid(period);
            open = false;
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
                    Some(last) => last.to = b,
                    None => found.push(Dash {
                        from: a,
                        to: b,
                        step,
                    }),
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
            if gap <= 0.0 && along >= period {
                along = 0.0;
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(_: Vec2, _: Vec2) -> bool {
        true
    }

    #[test]
    fn dashes_repeat_along_the_line_and_march() {
        let line = [(Vec2::ZERO, 0), (Vec2::new(40.0, 0.0), 0)];
        let found = dashes(&line, 6.0, 4.0, 0.0, all);
        assert_eq!(found.len(), 4);
        assert_eq!((found[1].from.x, found[1].to.x), (10.0, 16.0));
        // Marched on by 3: each starts 3 farther, the last of the one before coming in.
        let moved = dashes(&line, 6.0, 4.0, 3.0, all);
        assert_eq!((moved[0].from.x, moved[0].to.x), (3.0, 9.0));
        let more = dashes(&line, 6.0, 4.0, 7.0, all);
        assert_eq!((more[0].from.x, more[0].to.x), (0.0, 3.0));
        // A whole period on, it looks the same.
        assert_eq!(dashes(&line, 6.0, 4.0, 10.0, all), found);
    }

    #[test]
    fn a_dash_goes_round_a_bend_and_keeps_its_step() {
        let line = [
            (Vec2::ZERO, 0),
            (Vec2::new(12.0, 0.0), 1),
            (Vec2::new(12.0, 20.0), 1),
        ];
        let found = dashes(&line, 6.0, 4.0, 0.0, all);
        assert_eq!(found[1].from, Vec2::new(10.0, 0.0));
        assert!(found[1].to.abs_diff_eq(Vec2::new(12.0, 4.0), 1e-4));
        assert_eq!((found[1].step, found[2].step), (0, 1));
        assert!(found[2].from.abs_diff_eq(Vec2::new(12.0, 8.0), 1e-4));
    }

    #[test]
    fn hidden_pieces_have_none_and_nonsense_draws_nothing() {
        let line = [
            (Vec2::ZERO, 0),
            (Vec2::new(25.0, 0.0), 1),
            (Vec2::new(60.0, 0.0), 1),
        ];
        let whole = dashes(&line, 6.0, 4.0, 0.0, all);
        let part = dashes(&line, 6.0, 4.0, 0.0, |from, _| from.x > 1.0);
        assert!(part.iter().all(|dash| dash.from.x >= 25.0));
        // The ones still shown stand where they stood.
        assert_eq!(part.last(), whole.last());
        assert!(dashes(&line, 0.0, 4.0, 0.0, all).is_empty());
        assert!(dashes(&line, f32::NAN, 4.0, 0.0, all).is_empty());
        assert!(dashes(&line[..1], 6.0, 4.0, 0.0, all).is_empty());
        assert!(dashes(&[(Vec2::ONE, 0), (Vec2::ONE, 0)], 6.0, 4.0, 0.0, all).is_empty());
    }
}
