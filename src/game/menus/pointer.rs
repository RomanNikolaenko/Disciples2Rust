//! What the mouse pointer looks like: a dagger, and other pictures for what a click where
//! it is would do. Which pointer stands for what follows Gallean's (Apache-2.0, see
//! licenses/GALLEAN.md); the pictures are the game's own, drawn by
//! `tools/ui/pointers.py` as rows of frames.

use std::path::Path;

use winit::window::CursorIcon;

use super::widgets;
use crate::engine::assets;
use crate::engine::ui::cursor::{CursorArt, CursorLayer, CursorPicture, compose};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Pointer {
    #[default]
    Arrow,
    /// Selects a squad, or gives it what is dragged.
    Select,
    /// Takes what lies there.
    Take,
    /// Strikes, or casts a spell.
    Cast,
    /// Nobody to strike or cast at there.
    CastBarred,
    /// Heals or strengthens.
    Heal,
    HealBarred,
    /// A spy's deed.
    Negotiate,
    /// Somebody else's turn.
    Wait,
    /// Opens a city.
    ViewCity,
    /// Goes into a city.
    EnterCity,
    /// Goes to a place that sells or teaches, or opens it.
    Visit,
}

/// The side of a picture (points: pixels of the 1920x1080 layout).
const SIDE: f32 = 64.0;
/// How far to the right and down what goes beside the dagger lies.
const BESIDE: f32 = 9.0;
/// Pointers get no smaller nor larger than this (against the layout's own size).
const SCALES: [f32; 2] = [0.8, 3.0];

/// The pictures' files, and how long each goes round (seconds).
const ART: [(&str, f32); 11] = [
    ("arrow", 1.0),
    ("select", 1.0),
    ("take", 1.4),
    ("cast", 1.0),
    ("barred", 1.0),
    ("heal", 1.6),
    ("negotiate", 1.0),
    ("wait", 3.2),
    ("view", 2.4),
    ("enter", 2.6),
    ("visit", 1.3),
];
const ARROW: usize = 0;

impl Pointer {
    /// Its pictures (into [`ART`]), one over another.
    fn art(self) -> &'static [usize] {
        match self {
            Self::Arrow | Self::HealBarred => &[ARROW],
            Self::Select => &[1],
            Self::Take => &[2],
            Self::Cast => &[3],
            Self::CastBarred => &[4],
            Self::Heal => &[5],
            Self::Negotiate => &[6],
            Self::Wait => &[7],
            Self::ViewCity => &[ARROW, 8],
            Self::EnterCity => &[ARROW, 9],
            Self::Visit => &[ARROW, 10],
        }
    }

    /// The point that points (points from the picture's upper left corner).
    fn hot_spot(self) -> [f32; 2] {
        match self {
            Self::Arrow
            | Self::Heal
            | Self::HealBarred
            | Self::ViewCity
            | Self::EnterCity
            | Self::Visit => [2.0, 2.0],
            Self::Select => [8.0, 8.0],
            Self::Take => [10.0, 10.0],
            Self::Cast => [6.0, 14.5],
            Self::CastBarred => [15.0, 8.0],
            Self::Negotiate => [25.0, 3.0],
            Self::Wait => [24.0, 27.0],
        }
    }

    /// The system's own cursor in its stead, where a picture is missing.
    pub fn plain(self) -> CursorIcon {
        match self {
            Self::Arrow | Self::CastBarred | Self::HealBarred => CursorIcon::Default,
            Self::Cast | Self::Heal | Self::Negotiate => CursorIcon::Crosshair,
            Self::Wait => CursorIcon::Wait,
            Self::Select | Self::Take | Self::ViewCity | Self::EnterCity | Self::Visit => {
                CursorIcon::Pointer
            }
        }
    }
}

/// The pointers' pictures; one that failed to load is told of in the log.
pub struct Pointers {
    art: [Option<CursorArt>; ART.len()],
}

impl Pointers {
    pub fn load(ui_dir: &Path) -> Self {
        let dir = ui_dir.join("pointers");
        let art = ART.map(|(name, _)| {
            let path = dir.join(name).with_extension("webp");
            let row = assets::load_rgba(&path)
                .inspect_err(|error| tracing::warn!(%error, "no picture of a pointer"))
                .ok()?;
            let art = CursorArt::from_row(row);
            if art.is_none() {
                tracing::warn!(?path, "not a row of squares");
            }
            art
        });
        Self { art }
    }

    /// Pixels a point for a window of `viewport` pixels, its interface enlarged by
    /// `ui_scale`, on a screen that shows things `density` times as large.
    pub fn scale(viewport: [f32; 2], ui_scale: f32, density: f32) -> f32 {
        let [least, most] = SCALES;
        let scale = widgets::ui_scale(viewport) * ui_scale;
        let density = if density.is_finite() { density } else { 1.0 };
        // (A sixteenth at a time: a window being resized does not make them all anew at
        // every step.)
        (scale.max(least * density).min(most) * 16.0).round() / 16.0
    }

    /// Which of its frames `pointer` shows `time` seconds after it came on: those of what
    /// moves in it.
    pub fn frame_at(&self, pointer: Pointer, time: f32) -> usize {
        let last = pointer.art().last().copied().unwrap_or(ARROW);
        (self.art[last].as_ref()).map_or(0, |art| art.frame_at(time, ART[last].1))
    }

    pub fn draw(&self, pointer: Pointer, frame: usize, scale: f32) -> Option<CursorPicture> {
        let layers = (pointer.art().iter().enumerate())
            .map(|(index, &art)| {
                Some(CursorLayer {
                    art: self.art[art].as_ref()?,
                    frame,
                    at: BESIDE * index as f32,
                    side: SIDE,
                })
            })
            .collect::<Option<Vec<_>>>()?;
        Some(CursorPicture {
            image: compose(&layers, scale),
            hot_spot: pointer.hot_spot().map(|at| (at * scale) as u16),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Pointer; 12] = [
        Pointer::Arrow,
        Pointer::Select,
        Pointer::Take,
        Pointer::Cast,
        Pointer::CastBarred,
        Pointer::Heal,
        Pointer::HealBarred,
        Pointer::Negotiate,
        Pointer::Wait,
        Pointer::ViewCity,
        Pointer::EnterCity,
        Pointer::Visit,
    ];

    fn pointers() -> Pointers {
        Pointers::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/ui"))
    }

    #[test]
    fn every_pointer_has_its_pictures() {
        let pointers = pointers();
        assert!(pointers.art.iter().all(Option::is_some));
        for pointer in ALL {
            for scale in [0.8, 1.0, 2.0] {
                let CursorPicture { image, hot_spot } =
                    pointers.draw(pointer, 0, scale).expect("it is drawn");
                let [x, y] = hot_spot.map(u32::from);
                assert!(x < image.width && y < image.height, "{pointer:?}");
                assert!(image.pixels.chunks(4).any(|pixel| pixel[3] == 255));
            }
        }
    }

    #[test]
    fn a_pointer_points_with_what_can_be_seen() {
        let pointers = pointers();
        for pointer in ALL {
            let CursorPicture { image, hot_spot } =
                pointers.draw(pointer, 0, 2.0).expect("it is drawn");
            let [x, y] = hot_spot.map(i64::from);
            let near = (-8..=8).flat_map(|dy| (-8..=8).map(move |dx| (x + dx, y + dy)));
            let seen = near.into_iter().any(|(x, y)| {
                let at = (y * i64::from(image.width) + x) * 4 + 3;
                usize::try_from(at)
                    .ok()
                    .and_then(|at| image.pixels.get(at))
                    .is_some_and(|&alpha| alpha > 200)
            });
            assert!(seen, "{pointer:?} points beside itself");
        }
    }

    #[test]
    fn pointers_move_and_come_round() {
        let pointers = pointers();
        let frames = |pointer: Pointer, seconds: f32| {
            let mut seen: Vec<usize> = (0..40)
                .map(|step| pointers.frame_at(pointer, seconds * step as f32 / 40.0))
                .collect();
            seen.dedup();
            seen.len()
        };
        assert_eq!(frames(Pointer::Arrow, 1.0), 1);
        assert!(frames(Pointer::Cast, 1.0) > 6);
        assert!(frames(Pointer::EnterCity, 2.6) > 6);
        assert_eq!(pointers.frame_at(Pointer::Wait, 3.2), 0);
    }

    #[test]
    fn pointers_grow_with_the_screen_and_stay_in_sight() {
        assert_eq!(Pointers::scale([1920.0, 1080.0], 1.0, 1.0), 1.0);
        assert_eq!(Pointers::scale([3840.0, 2160.0], 1.0, 2.0), 2.0);
        assert!(Pointers::scale([640.0, 480.0], 1.0, 1.0) > 0.7);
        assert!(Pointers::scale([7680.0, 4320.0], 2.0, 1.0) <= 3.0);
        assert_eq!(Pointers::scale([1920.0, 1080.0], 1.0, f32::NAN), 1.0);
    }
}
