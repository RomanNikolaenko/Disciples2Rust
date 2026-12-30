//! A mouse pointer drawn by the game and shown by the system, so that it never lags behind
//! the hand: rows of square frames are put together at the screen's scale, and each frame
//! becomes a system cursor the first time it is shown.

use std::collections::HashMap;
use std::hash::Hash;

use winit::event_loop::ActiveEventLoop;
use winit::window::{Cursor, CursorIcon, CustomCursor, Window};

use crate::engine::assets::RgbaImage;

/// A pointer's frames: a row of squares.
#[derive(Debug, Clone, PartialEq)]
pub struct CursorArt {
    row: RgbaImage,
}

impl CursorArt {
    /// `None` unless `row` is as wide as a whole number of squares of its height.
    pub fn from_row(row: RgbaImage) -> Option<Self> {
        let whole = row.height > 0 && row.width > 0 && row.width.is_multiple_of(row.height);
        (whole && row.pixels.len() == (row.width * row.height * 4) as usize).then_some(Self { row })
    }

    pub fn frames(&self) -> usize {
        (self.row.width / self.row.height) as usize
    }

    /// The frame shown `time` seconds into a loop of `seconds`.
    pub fn frame_at(&self, time: f32, seconds: f32) -> usize {
        let round = (time / seconds.max(1e-3)).rem_euclid(1.0);
        // (Not a number: the first.)
        ((round * self.frames() as f32) as usize).min(self.frames() - 1)
    }

    /// The mean of what `frame` shows from (`x0`, `y0`) to (`x1`, `y1`) (0..1 across it):
    /// colors times alpha, and alpha, 0..255. Nothing lies past its edges.
    fn mean(&self, frame: usize, [x0, y0, x1, y1]: [f32; 4]) -> [f32; 4] {
        let side = self.row.height as f32;
        let (left, right) = (x0 * side, x1 * side);
        let (top, bottom) = (y0 * side, y1 * side);
        let first = (frame.min(self.frames() - 1) as u32 * self.row.height) as usize;
        let mut sum = [0.0; 4];
        let within = |from: f32, to: f32| {
            let last = to.ceil().clamp(0.0, side) as usize;
            (from.floor().clamp(0.0, side) as usize)..last
        };
        for y in within(top, bottom) {
            let high = bottom.min(y as f32 + 1.0) - top.max(y as f32);
            for x in within(left, right) {
                let wide = right.min(x as f32 + 1.0) - left.max(x as f32);
                let at = (y * self.row.width as usize + first + x) * 4;
                let pixel = &self.row.pixels[at..at + 4];
                let alpha = f32::from(pixel[3]) * wide * high;
                for (sum, &color) in sum.iter_mut().zip(&pixel[..3]) {
                    *sum += f32::from(color) * alpha / 255.0;
                }
                sum[3] += alpha;
            }
        }
        let area = ((right - left) * (bottom - top)).max(1e-6);
        sum.map(|value| value / area)
    }
}

/// One of the pictures a pointer is put together of.
#[derive(Debug, Clone, Copy)]
pub struct CursorLayer<'a> {
    pub art: &'a CursorArt,
    pub frame: usize,
    /// Where its upper left corner lies, right and down of the pointer's (points).
    pub at: f32,
    /// How large its side is (points).
    pub side: f32,
}

/// `layers`, each over the ones before it, at `scale` pixels a point.
pub fn compose(layers: &[CursorLayer], scale: f32) -> RgbaImage {
    let reach = (layers.iter()).fold(0.0f32, |reach, layer| reach.max(layer.at + layer.side));
    let side = (reach * scale).ceil().max(1.0) as u32;
    let mut pixels = Vec::with_capacity((side * side * 4) as usize);
    for index in 0..side * side {
        let (x, y) = ((index % side) as f32, (index / side) as f32);
        let mut color = [0.0f32; 4];
        for layer in layers {
            let across = |pixel: f32| (pixel / scale - layer.at) / layer.side;
            let over = (layer.art).mean(
                layer.frame,
                [across(x), across(y), across(x + 1.0), across(y + 1.0)],
            );
            let through = 1.0 - over[3] / 255.0;
            for (under, over) in color.iter_mut().zip(over) {
                *under = *under * through + over;
            }
        }
        let alpha = color[3];
        let straight = |value: f32| match alpha > 0.0 {
            true => (value * 255.0 / alpha).round().clamp(0.0, 255.0) as u8,
            false => 0,
        };
        let [r, g, b, _] = color;
        let alpha = alpha.round().clamp(0.0, 255.0) as u8;
        pixels.extend([straight(r), straight(g), straight(b), alpha]);
    }
    RgbaImage {
        width: side,
        height: side,
        pixels,
    }
}

/// What a pointer looks like at one moment.
pub struct CursorPicture {
    pub image: RgbaImage,
    /// The pixel that points.
    pub hot_spot: [u16; 2],
}

/// The system's cursors made so far, and the one the window shows. `K` tells pointers
/// apart.
pub struct Cursors<K> {
    /// `None`: it could not be made (the system's own shows instead).
    made: HashMap<(K, usize), Option<CustomCursor>>,
    scale: f32,
    shown: Option<(K, usize)>,
    /// Seconds the pointer shown has been on.
    time: f32,
}

impl<K> Default for Cursors<K> {
    fn default() -> Self {
        Self {
            made: HashMap::new(),
            scale: 0.0,
            shown: None,
            time: 0.0,
        }
    }
}

impl<K: Copy + Eq + Hash> Cursors<K> {
    /// Shows `pointer` over `window`, `dt` seconds after the last time: a new one begins
    /// its loop anew. `frame_at` tells the frame for the seconds it has been on, `draw`
    /// makes a frame at `scale`, and `plain` is the system's own cursor in its stead.
    #[allow(clippy::too_many_arguments)]
    pub fn show(
        &mut self,
        event_loop: &ActiveEventLoop,
        window: &Window,
        pointer: K,
        dt: f32,
        scale: f32,
        frame_at: impl Fn(f32) -> usize,
        draw: impl FnOnce(usize) -> Option<CursorPicture>,
        plain: CursorIcon,
    ) {
        if self.scale != scale {
            self.made.clear();
            self.scale = scale;
            self.shown = None;
        }
        let same = self.shown.is_some_and(|(shown, _)| shown == pointer);
        self.time = if same { self.time + dt.max(0.0) } else { 0.0 };
        let next = (pointer, frame_at(self.time));
        if self.shown == Some(next) {
            return;
        }
        self.shown = Some(next);
        let made = self.made.entry(next).or_insert_with(|| {
            let CursorPicture { image, hot_spot } = draw(next.1)?;
            let (width, height) = (
                u16::try_from(image.width).ok()?,
                u16::try_from(image.height).ok()?,
            );
            CustomCursor::from_rgba(image.pixels, width, height, hot_spot[0], hot_spot[1])
                .inspect_err(|error| tracing::warn!(%error, "no cursor of this picture"))
                .ok()
                .map(|source| event_loop.create_custom_cursor(source))
        });
        window.set_cursor(match made {
            Some(cursor) => Cursor::from(cursor.clone()),
            None => Cursor::from(plain),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two frames of 2x2: red on its left half; then blue all over, half clear.
    fn art() -> CursorArt {
        let (red, clear, blue) = ([255, 0, 0, 255], [0; 4], [0, 0, 255, 128]);
        let line = [red, clear, blue, blue].concat();
        CursorArt::from_row(RgbaImage {
            width: 4,
            height: 2,
            pixels: [line.clone(), line].concat(),
        })
        .expect("two squares")
    }

    fn pixel(image: &RgbaImage, x: u32, y: u32) -> [u8; 4] {
        let at = ((y * image.width + x) * 4) as usize;
        std::array::from_fn(|channel| image.pixels[at + channel])
    }

    #[test]
    fn a_row_is_cut_into_squares() {
        assert_eq!(art().frames(), 2);
        assert_eq!(CursorArt::from_row(RgbaImage::solid(3, 2, [0; 4])), None);
        assert_eq!(CursorArt::from_row(RgbaImage::solid(0, 0, [0; 4])), None);
    }

    #[test]
    fn frames_go_round() {
        let art = art();
        let at = |time| art.frame_at(time, 2.0);
        assert_eq!(
            [at(0.0), at(0.9), at(1.1), at(1.99), at(2.1)],
            [0, 0, 1, 1, 0]
        );
        assert_eq!(at(f32::NAN), 0);
        assert!(art.frame_at(1.0, 0.0) < 2);
    }

    #[test]
    fn a_picture_is_drawn_at_the_screens_scale() {
        let art = art();
        let layer = CursorLayer {
            art: &art,
            frame: 0,
            at: 0.0,
            side: 2.0,
        };
        let twice = compose(&[layer], 2.0);
        assert_eq!((twice.width, twice.height), (4, 4));
        assert_eq!(pixel(&twice, 1, 3), [255, 0, 0, 255]);
        assert_eq!(pixel(&twice, 2, 0), [0; 4]);
        // Shrunk, a pixel half red keeps its color and is half clear.
        let half = compose(&[layer], 0.5);
        assert_eq!((half.width, half.height), (1, 1));
        assert_eq!(pixel(&half, 0, 0), [255, 0, 0, 128]);
    }

    #[test]
    fn a_layer_lies_over_the_one_before() {
        let art = art();
        let layers = [(0, 0.0), (1, 1.0)].map(|(frame, at)| CursorLayer {
            art: &art,
            frame,
            at,
            side: 2.0,
        });
        let both = compose(&layers, 1.0);
        assert_eq!((both.width, both.height), (3, 3));
        assert_eq!(pixel(&both, 0, 0), [255, 0, 0, 255]);
        assert_eq!(pixel(&both, 2, 2), [0, 0, 255, 128]);
        // (Half clear blue over nothing, for the first frame is clear there.)
        assert_eq!(pixel(&both, 1, 1), [0, 0, 255, 128]);
    }
}
