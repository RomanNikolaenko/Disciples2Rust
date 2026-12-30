//! The minimap at the screen's top left: the map's ground on a dark ellipse, turned with
//! the camera, with a mark for every place and figure the player knows of and a frame
//! round what the screen shows. Pressing it moves the view there.
//!
//! Its shape (the map's diamond in an ellipse), the marks by kind with dark outlines and
//! their order follow Gallean's minimap (Apache-2.0, see licenses/GALLEAN.md).

use glam::{Mat2, Vec2};

use super::fog::Fog;
use super::marks::{self, Marks};
use crate::engine::assets::RgbaImage;
use crate::engine::render::Gpu;
use crate::engine::render::texture::{create_texture, write_texture};
use crate::engine::render::ui_renderer::{
    Sprite, SpriteMaterial, SpriteShape, TextureSetId, UiFrame, UiRenderer,
};
use crate::engine::scene::iso_camera::{IsoCamera, PITCH};
use crate::engine::ui::geometry::Rect;
use crate::game::menus::widgets::{self, FULL_UV, UiKit};

/// Reference px: the plate's distance from the screen's corner, half the width the map
/// takes whichever way it is turned, the plate's rim round it and its edge.
const MARGIN: f32 = 26.0;
const HALF_WIDTH: f32 = 172.0;
const RIM: f32 = 8.0;
const EDGE: f32 = 2.0;
/// Colors (sRGB): the plate, its edge, the line round the map, the frame round what the
/// screen shows, and the marks' outlines.
const PLATE: [u8; 4] = [14, 12, 11, 235];
const PLATE_EDGE: [u8; 4] = [150, 112, 70, 255];
/// The plate's picture: pixels to a reference one.
const PLATE_DETAIL: f32 = 2.0;
const MAP_EDGE: [u8; 4] = [96, 78, 56, 255];
const VIEW: [u8; 4] = [250, 236, 206, 235];
const VIEW_LINE: f32 = 1.6;
const OUTLINE: [u8; 4] = [12, 9, 7, 255];
/// How much wider than its mark the outline is, reference px.
const OUTLINE_WIDTH: f32 = 2.4;

/// What a mark stands for: its shape and size.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MarkKind {
    Capital,
    City,
    /// A gold mine or a mana source.
    Site,
    Ruin,
    /// A merchant, a tower, a camp or a market.
    Place,
    /// A treasure or a bag of goods.
    Find,
    Figure,
}

/// A mark on the minimap.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mark {
    /// A map point.
    pub at: Vec2,
    pub kind: MarkKind,
    pub color: [u8; 4],
    /// Ringed: the figure selected.
    pub selected: bool,
}

pub struct Minimap {
    /// The ground as the map shows it (see `Scenery::picture`), and its copy on the GPU
    /// under the fog.
    ground: RgbaImage,
    texture: wgpu::Texture,
    picture: TextureSetId,
    /// The ellipse under it, with its edge.
    plate: TextureSetId,
    /// The map's size, tiles.
    map: Vec2,
    /// The plate's middle and half its size without the rim, screen px.
    center: Vec2,
    half: Vec2,
    scale: f32,
}

impl Minimap {
    /// The minimap of a `map` tiles large whose ground looks like `ground`; dark until
    /// [`Self::show`].
    pub fn new(
        gpu: Gpu<'_>,
        renderer: &mut UiRenderer,
        map: [usize; 2],
        ground: RgbaImage,
    ) -> Self {
        let texture = create_texture(
            gpu.device,
            gpu.queue,
            "minimap",
            [ground.width, ground.height],
            wgpu::TextureFormat::Rgba8UnormSrgb,
            4,
            &ground.pixels,
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let picture = renderer.create_view_texture(gpu.device, "minimap", &view);
        let plate = plate_image();
        let plate =
            renderer.create_texture_set(gpu.device, gpu.queue, "minimap plate", &plate, None);
        Self {
            ground,
            texture,
            picture,
            plate,
            map: Vec2::new(map[0] as f32, map[1] as f32),
            center: Vec2::ZERO,
            half: Vec2::ZERO,
            scale: 1.0,
        }
    }

    pub fn layout(&mut self, scale: f32) {
        self.scale = scale;
        self.half = Vec2::new(HALF_WIDTH, HALF_WIDTH * PITCH.sin()) * scale;
        self.center = (Vec2::splat(MARGIN + RIM) * scale + self.half).round();
    }

    /// Whether screen point `at` is on the plate.
    pub fn contains(&self, at: Vec2) -> bool {
        let half = self.half + RIM * self.scale;
        half.min_element() > 0.0 && ((at - self.center) / half).length_squared() <= 1.0
    }

    /// The ground looks different now (its lands changed).
    pub fn set_ground(&mut self, ground: RgbaImage) {
        if [ground.width, ground.height] == [self.ground.width, self.ground.height] {
            self.ground = ground;
        }
    }

    /// Shows the ground under `fog` from now on.
    pub fn show(&self, queue: &wgpu::Queue, fog: &Fog) {
        let pixels = under_fog(&self.ground, self.map, |tile| fog.is_seen(tile));
        write_texture(queue, &self.texture, 4, &pixels);
    }

    /// From map steps to screen px on the plate. It turns with `camera` but keeps the usual
    /// tilt, which the plate is made for: seen from beside, the map would be a line.
    fn axes(&self, camera: &IsoCamera) -> Mat2 {
        IsoCamera::ground_axes_at(camera.yaw(), PITCH)
            * (self.half.x * 2.0 / self.map.length().max(1.0))
    }

    fn to_screen(&self, axes: Mat2, point: Vec2) -> Vec2 {
        self.center + axes * (point - self.map / 2.0)
    }

    /// The map point under screen point `at`, the nearest one on the map.
    pub fn map_point(&self, camera: &IsoCamera, at: Vec2) -> Vec2 {
        let point = self.axes(camera).inverse() * (at - self.center) + self.map / 2.0;
        if point.is_finite() {
            camera.clamp_to_map(point)
        } else {
            camera.center()
        }
    }

    /// Draws it with `found` marked, later marks over earlier ones.
    pub fn draw(
        &self,
        frame: &mut UiFrame,
        kit: &UiKit,
        marks: &Marks,
        camera: &IsoCamera,
        found: &[Mark],
    ) {
        let axes = self.axes(camera);
        let plate = (self.half + (RIM + EDGE) * self.scale) * 2.0;
        let sprites = &mut frame.group_sprites;
        marks::push_mark(sprites, self.plate, self.center, plate, [255; 4]);
        let corners = [
            Vec2::ZERO,
            Vec2::new(self.map.x, 0.0),
            Vec2::new(0.0, self.map.y),
            self.map,
        ]
        .map(|corner| self.to_screen(axes, corner));
        sprites.push(Sprite {
            textures: self.picture,
            shape: SpriteShape::Quad {
                corners: corners.map(|corner| corner.to_array()),
                uv: FULL_UV,
            },
            material: SpriteMaterial::PLAIN,
        });
        // The line round the map also hides the picture's jagged edge.
        for [a, b] in [[0, 1], [1, 3], [3, 2], [2, 0]] {
            marks::push_line(
                sprites,
                marks.line,
                [corners[a], corners[b]],
                (2.0 * self.scale).max(1.5),
                MAP_EDGE,
            );
        }
        for mark in found {
            self.draw_mark(sprites, marks, self.to_screen(axes, mark.at), mark);
        }
        // What the screen shows: the ground turns with the camera on both, so its frame
        // stands upright.
        let shown = self.view_frame(axes, camera);
        let clip = frame.group_mark();
        let line = (VIEW_LINE * self.scale).round().max(1.0);
        for side in [
            Rect::new(shown.x, shown.y, shown.w, line),
            Rect::new(shown.x, shown.y + shown.h - line, shown.w, line),
            Rect::new(shown.x, shown.y + line, line, shown.h - 2.0 * line),
            Rect::new(
                shown.x + shown.w - line,
                shown.y + line,
                line,
                shown.h - 2.0 * line,
            ),
        ] {
            widgets::push_flat(&mut frame.group_sprites, kit, side, VIEW);
        }
        let corner = self.center - plate / 2.0;
        frame.clip_group_since(clip, Rect::new(corner.x, corner.y, plate.x, plate.y));
    }

    /// The part of the plate the screen shows, in whole pixels.
    fn view_frame(&self, axes: Mat2, camera: &IsoCamera) -> Rect {
        let middle = self.to_screen(axes, camera.center());
        let to_plate = self.half.x * 2.0 / self.map.length().max(1.0) / camera.zoom().max(1e-3);
        // The lower the camera, the more of the ground its height spans.
        let tall = PITCH.sin() / camera.pitch().sin();
        let size = camera.viewport() * Vec2::new(1.0, tall) * to_plate;
        let size = size.round().max(Vec2::splat(4.0));
        let corner = (middle - size / 2.0).round();
        Rect::new(corner.x, corner.y, size.x, size.y)
    }

    fn draw_mark(&self, sprites: &mut Vec<Sprite>, marks: &Marks, at: Vec2, mark: &Mark) {
        let (shape, size) = match mark.kind {
            MarkKind::Capital => (marks.diamond, 17.0),
            MarkKind::City => (marks.diamond, 13.0),
            MarkKind::Site => (marks.diamond, 9.0),
            MarkKind::Ruin => (marks.triangle, 9.0),
            MarkKind::Place => (marks.square, 5.5),
            MarkKind::Find => (marks.disc, 5.0),
            MarkKind::Figure => (marks.disc, 8.5),
        };
        let size = size * self.scale;
        let edge = OUTLINE_WIDTH * self.scale;
        let mut layer = |shape, size: f32, color| {
            marks::push_mark(sprites, shape, at, Vec2::splat(size), color);
        };
        if mark.selected {
            layer(shape, size + 2.4 * edge, VIEW);
        }
        layer(shape, size + edge, OUTLINE);
        layer(shape, size, mark.color);
        if mark.kind == MarkKind::Capital {
            layer(shape, size * 0.52, OUTLINE);
            layer(shape, size * 0.34, mark.color);
        }
    }
}

/// The plate: an ellipse with a thin edge, its colors as they are (straight alpha).
fn plate_image() -> RgbaImage {
    let half = Vec2::new(HALF_WIDTH, HALF_WIDTH * PITCH.sin()) + RIM + EDGE;
    let size = (half * 2.0 * PLATE_DETAIL).ceil();
    let (width, height) = (size.x as u32, size.y as u32);
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let at = (Vec2::new(x as f32, y as f32) + 0.5) / PLATE_DETAIL - half;
            // About how deep inside the ellipse the pixel lies, reference px.
            let part = at / half;
            let slope = (part / half).length().max(1e-6);
            let depth = (1.0 - part.length_squared()) / (2.0 * slope);
            let shade = |low: f32, high: f32| ((depth - low) / (high - low)).clamp(0.0, 1.0);
            let (shown, inside) = (shade(0.0, 1.0), shade(EDGE, EDGE + 1.0));
            for channel in 0..4 {
                let [edge, fill] = [PLATE_EDGE, PLATE].map(|color| f32::from(color[channel]));
                let value = edge + (fill - edge) * inside;
                let share = if channel == 3 { shown } else { 1.0 };
                pixels.push((value * share).round() as u8);
            }
        }
    }
    RgbaImage {
        width,
        height,
        pixels,
    }
}

/// `ground` (a picture of a `map` tiles large) black where `seen` says no, softly
/// between tiles' middles.
fn under_fog(ground: &RgbaImage, map: Vec2, seen: impl Fn((usize, usize)) -> bool) -> Vec<u8> {
    let (width, height) = (ground.width as usize, ground.height as usize);
    let (columns, rows) = (map.x as usize, map.y as usize);
    let light = |x: f32, y: f32| {
        // The nearest tile on the map: its edge tiles go on past it.
        let tile = |value: f32, count: usize| (value.max(0.0) as usize).min(count.max(1) - 1);
        f32::from(u8::from(seen((tile(x, columns), tile(y, rows)))))
    };
    let mut pixels = ground.pixels.clone();
    for (index, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let at = Vec2::new((index % width) as f32, (index / width) as f32) + 0.5;
        let at = at / Vec2::new(width as f32, height as f32) * map - 0.5;
        let (low, part) = (at.floor(), at - at.floor());
        let row = |y: f32| {
            let [left, right] = [light(low.x, y), light(low.x + 1.0, y)];
            left + (right - left) * part.x
        };
        let [upper, lower] = [row(low.y), row(low.y + 1.0)];
        let kept = upper + (lower - upper) * part.y;
        for channel in &mut pixel[..3] {
            *channel = (f32::from(*channel) * kept).round() as u8;
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAP: Vec2 = Vec2::new(48.0, 48.0);

    #[test]
    fn unseen_ground_is_black_and_the_fogs_edge_is_soft() {
        let ground = RgbaImage::solid(16, 8, [200, 100, 50, 255]);
        let map = Vec2::new(4.0, 2.0);
        let pixels = under_fog(&ground, map, |(x, _)| x < 2);
        let red = |x: usize| pixels[(4 * 16 + x) * 4];
        assert_eq!((red(0), red(15)), (200, 0));
        assert!(red(7) < 200 && red(8) < red(7) && red(8) > 0);
        assert!(pixels.chunks(4).all(|pixel| pixel[3] == 255));
        assert_eq!(under_fog(&ground, map, |_| true), ground.pixels);
    }

    #[test]
    fn the_plate_is_an_ellipse_with_an_edge() {
        let plate = plate_image();
        let pixel = |x: u32, y: u32| {
            let index = ((y * plate.width + x) * 4) as usize;
            [0, 1, 2, 3].map(|channel| plate.pixels[index + channel])
        };
        let (across, down) = (plate.width / 2, plate.height / 2);
        assert_eq!(pixel(across, down), PLATE);
        assert_eq!(pixel(0, 0)[3], 0);
        assert_eq!(pixel(3, down), PLATE_EDGE);
        assert_eq!(pixel(across, 3), PLATE_EDGE);
    }

    /// The geometry without a GPU: the plate's scale and the camera's turn.
    fn axes(camera: &IsoCamera) -> Mat2 {
        IsoCamera::ground_axes_at(camera.yaw(), PITCH) * (HALF_WIDTH * 2.0 / MAP.length())
    }

    #[test]
    fn the_whole_map_stays_on_the_plate_as_it_turns() {
        let mut camera = IsoCamera::new(MAP, Vec2::new(1920.0, 1080.0), 42.0, 22.0, 768.0);
        let half = Vec2::new(HALF_WIDTH, HALF_WIDTH * PITCH.sin());
        for turn in 0..16 {
            camera.set_yaw(turn as f32 * 0.4);
            for corner in [Vec2::ZERO, Vec2::new(48.0, 0.0), Vec2::new(0.0, 48.0), MAP] {
                let at = axes(&camera) * (corner - MAP / 2.0) / half;
                assert!((at.length() - 1.0).abs() < 1e-3, "{at}");
            }
        }
    }
}
