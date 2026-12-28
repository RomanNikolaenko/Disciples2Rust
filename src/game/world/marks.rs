//! The small shapes the map's paths and the minimap are drawn with: white pictures with
//! soft edges, tinted and stretched where they are used.

use glam::Vec2;

use crate::engine::assets::RgbaImage;
use crate::engine::render::GpuContext;
use crate::engine::render::ui_renderer::{
    Sprite, SpriteMaterial, SpriteShape, TextureSetId, UiRenderer,
};
use crate::engine::ui::geometry::Rect;
use crate::game::menus::widgets::{self, FULL_UV};

/// A shape's picture side (px), and how many of them its edge fades over: enough to stay
/// smooth when drawn much smaller.
const SIDE: u32 = 64;
const SOFT: f32 = 3.5;
/// A line's picture: a few pixels, as lines are drawn a few pixels wide.
const LINE: [u32; 2] = [16, 8];
/// The ring's inner radius, a share of its outer one.
const RING_HOLE: f32 = 0.8;

/// The pictures on the GPU.
#[derive(Debug, Clone, Copy)]
pub struct Marks {
    pub disc: TextureSetId,
    pub diamond: TextureSetId,
    /// Points up.
    pub triangle: TextureSetId,
    pub square: TextureSetId,
    pub ring: TextureSetId,
    /// A soft-edged stroke, along its picture's width (see [`push_line`]).
    pub line: TextureSetId,
}

impl Marks {
    pub fn new(gpu: &GpuContext, renderer: &mut UiRenderer) -> Self {
        let mut upload = |name: &str, image: &RgbaImage| {
            renderer.create_texture_set(gpu.device(), gpu.queue(), name, image, None)
        };
        Self {
            disc: upload("map mark: disc", &shape_image(disc)),
            diamond: upload("map mark: diamond", &shape_image(diamond)),
            triangle: upload("map mark: triangle", &shape_image(triangle)),
            square: upload("map mark: square", &shape_image(square)),
            ring: upload("map mark: ring", &shape_image(ring)),
            line: upload("map mark: line", &line_image()),
        }
    }
}

/// How deep inside each shape a point lies (px of a [`SIDE`] picture; outside: below 0),
/// `at` measured from the picture's middle.
fn disc(at: Vec2, radius: f32) -> f32 {
    radius - at.length()
}

fn diamond(at: Vec2, radius: f32) -> f32 {
    (radius - at.x.abs() - at.y.abs()) * std::f32::consts::FRAC_1_SQRT_2
}

fn square(at: Vec2, radius: f32) -> f32 {
    radius - at.abs().max_element()
}

fn triangle(at: Vec2, radius: f32) -> f32 {
    // Its sides run from the top's middle to the bottom corners.
    let side = Vec2::new(2.0, 1.0).normalize();
    let slanted = (at.y + radius) * side.y - at.x.abs() * side.x;
    slanted.min(radius - at.y)
}

fn ring(at: Vec2, radius: f32) -> f32 {
    (radius - at.length()).min(at.length() - radius * RING_HOLE)
}

/// A white picture of a shape filling it, its edge fading out inwards (straight alpha).
fn shape_image(depth: impl Fn(Vec2, f32) -> f32) -> RgbaImage {
    let radius = SIDE as f32 / 2.0;
    let mut pixels = Vec::with_capacity((SIDE * SIDE * 4) as usize);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let at = Vec2::new(x as f32, y as f32) + 0.5 - radius;
            let alpha = (depth(at, radius) / SOFT).clamp(0.0, 1.0);
            pixels.extend_from_slice(&[255, 255, 255, (alpha * 255.0).round() as u8]);
        }
    }
    RgbaImage {
        width: SIDE,
        height: SIDE,
        pixels,
    }
}

/// White with a clear rim one pixel wide: sampled between pixels, the stroke's edges are
/// smooth at any slant.
fn line_image() -> RgbaImage {
    let [width, height] = LINE;
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let rim = x == 0 || y == 0 || x == width - 1 || y == height - 1;
            pixels.extend_from_slice(&[255, 255, 255, if rim { 0 } else { 255 }]);
        }
    }
    RgbaImage {
        width,
        height,
        pixels,
    }
}

/// `mark` filling a `size` box about `center`, in `color` (sRGB).
pub fn push_mark(
    sprites: &mut Vec<Sprite>,
    mark: TextureSetId,
    center: Vec2,
    size: Vec2,
    color: [u8; 4],
) {
    let corner = center - size / 2.0;
    widgets::push_image(
        sprites,
        mark,
        Rect::new(corner.x, corner.y, size.x, size.y),
        FULL_UV,
        SpriteMaterial::tinted(color),
    );
}

/// A straight stroke `width` px wide between two screen points, in `color` (sRGB), with
/// [`Marks::line`].
pub fn push_line(
    sprites: &mut Vec<Sprite>,
    line: TextureSetId,
    [from, to]: [Vec2; 2],
    width: f32,
    color: [u8; 4],
) {
    let Some(corners) = stroke([from, to], width) else {
        return;
    };
    sprites.push(Sprite {
        textures: line,
        shape: SpriteShape::Quad {
            corners: corners.map(|corner| corner.to_array()),
            uv: FULL_UV,
        },
        material: SpriteMaterial::tinted(color),
    });
}

/// The corners of a stroke (see [`SpriteShape::Quad`]); `None` between points too near
/// each other to have a direction. The picture's clear rim lies outside the width.
fn stroke([from, to]: [Vec2; 2], width: f32) -> Option<[Vec2; 4]> {
    let along = (to - from).try_normalize()?;
    let across = along.perp() * width / 2.0 * LINE[1] as f32 / (LINE[1] - 2) as f32;
    Some([from - across, to - across, from + across, to + across])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shapes_are_white_with_soft_edges_and_clear_corners() {
        let alpha = |image: &RgbaImage, x: u32, y: u32| {
            image.pixels[((y * image.width + x) * 4 + 3) as usize]
        };
        let middle = SIDE / 2;
        for (name, image, corner) in [
            ("disc", shape_image(disc), 0),
            ("diamond", shape_image(diamond), 0),
            ("triangle", shape_image(triangle), 0),
        ] {
            assert_eq!(alpha(&image, middle, middle), 255, "{name}");
            assert_eq!(alpha(&image, 0, 0), corner, "{name}");
            // The edge fades out over a few pixels.
            let edge = alpha(&image, middle, SIDE - 1);
            let inside = alpha(&image, middle, SIDE - 3);
            assert!(edge < 64 && edge < inside && inside < 255, "{name}");
            assert!(image.pixels.chunks(4).all(|px| px[..3] == [255; 3]));
        }
        // The triangle stands on its base.
        let up = shape_image(triangle);
        assert_eq!(alpha(&up, 6, 6), 0);
        assert_eq!(alpha(&up, 10, SIDE - 8), 255);
        // The ring is open in the middle.
        let round = shape_image(ring);
        assert_eq!(alpha(&round, middle, middle), 0);
        assert!(alpha(&round, 3, middle) > 200);
        assert_eq!(alpha(&shape_image(square), 6, 6), 255);
    }

    #[test]
    fn a_stroke_keeps_its_width_at_any_slant() {
        let [a, b, c, d] = stroke([Vec2::new(1.0, 1.0), Vec2::new(4.0, 5.0)], 6.0).unwrap();
        assert!((a.distance(b) - 5.0).abs() < 1e-4);
        assert!((a.distance(c) - 8.0).abs() < 1e-4, "its clear rim included");
        assert!((b - a).dot(c - a).abs() < 1e-3);
        assert!(((d - c) - (b - a)).length() < 1e-4);
        assert_eq!(stroke([Vec2::ONE, Vec2::ONE], 3.0), None);
    }
}
