//! Makes the pictures of the ground that are made from others (see
//! assets/textures/lands/SOURCES.md), into the folder they lie in:
//!
//! - `neutral_color.webp` and `autumn_color.webp`: the green land's grass
//!   (`carpet_color.webp`) in the colors of the neutral and the autumn land. They lie over
//!   its own normal map, as nothing in it moves;
//! - `grain_fine.webp`: the grain of soil, stone and snow that sharpens them close up (red:
//!   half how light it is against its surroundings; green, blue: the normal's x and y),
//!   out of two of the project's CC0 scans (`assets/textures/ground_cc0`).
//!
//! The same pictures come out every time: tileable, lossless WebP.
//!
//! Usage:
//!   cargo run --release --example make_land_surfaces -- <ground_cc0 folder> <lands folder>
//!
//! Units: tiles (the grain spans [`SPAN`]); x to the right of the image, y down. Colors are
//! linear while they are worked on.

use std::f32::consts::TAU;
use std::path::{Path, PathBuf};

/// Pixels a side of the grain written, and of the canvas it is drawn on.
const SIDE: usize = 1024;
const CANVAS: usize = 2 * SIDE;
/// The canvas pixels one written pixel gathers along each side (from the first of its own
/// two) and their shares: a little of its neighbours' too, or fine lines would be written
/// as strings of beads.
const GATHERED: [(i32, f32); 4] = [(-1, 0.125), (0, 0.375), (1, 0.375), (2, 0.125)];
/// Tiles one repeat covers.
const SPAN: f32 = 6.0;
const PIXELS_PER_TILE: f32 = CANVAS as f32 / SPAN;

type Color = [f32; 3];

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [photos, out] = args.as_slice() else {
        return Err("usage: make_land_surfaces <ground_cc0 folder> <lands folder>".into());
    };
    let photos = Photos {
        folder: PathBuf::from(photos),
    };
    let out = Path::new(out);
    for grass in [&NEUTRAL, &AUTUMN] {
        println!("{}", grass.write(out)?);
    }
    println!("{}", grain(&photos)?.write(out, "grain")?);
    Ok(())
}

// ---------------------------------------------------------------------------------------
// Grass of another color
// ---------------------------------------------------------------------------------------

/// The green land's grass turned blade by blade: its deep green blades become `deep`, the
/// yellowish ones `yellow`, the rest `middle` (linear, each as bright as its blades are on
/// the whole); how light each is against the others stays.
struct Grass {
    name: &'static str,
    deep: Color,
    middle: Color,
    yellow: Color,
}

/// Dry: dull olive, turning to hay.
const NEUTRAL: Grass = Grass {
    name: "neutral",
    deep: [0.058, 0.063, 0.022],
    middle: [0.097, 0.091, 0.036],
    yellow: [0.160, 0.134, 0.062],
};

/// Russet, orange and gold.
const AUTUMN: Grass = Grass {
    name: "autumn",
    deep: [0.084, 0.034, 0.005],
    middle: [0.098, 0.044, 0.006],
    yellow: [0.108, 0.060, 0.010],
};

impl Grass {
    /// Writes `<name>_color.webp` into `folder`, out of the green one there.
    fn write(&self, folder: &Path) -> Result<String, String> {
        let path = folder.join("carpet_color.webp");
        let green = image::open(&path)
            .map_err(|error| format!("{}: {error}", path.display()))?
            .to_rgba8();
        let (width, height) = green.dimensions();
        let colors: Vec<Color> = green
            .pixels()
            .map(|pixel| {
                let [r, g, b, _] = pixel.0.map(|c| linear(f32::from(c) / 255.0));
                [r, g, b]
            })
            .collect();
        let light = |[r, g, b]: Color| 0.2126 * r + 0.7152 * g + 0.0722 * b;
        let mean = colors.iter().map(|color| light(*color)).sum::<f32>() / colors.len() as f32;
        // How far from green to yellow a place is, over the few pixels a blade is wide: the
        // picture's grain is not to turn into confetti.
        let warmth = |x: u32, y: u32| {
            let (mut red, mut greenness) = (0.0, 0.0);
            for dy in [height - 1, 0, 1] {
                for dx in [width - 1, 0, 1] {
                    let (x, y) = ((x + dx) % width, (y + dy) % height);
                    let [r, g, _] = colors[(y * width + x) as usize];
                    red += r;
                    greenness += g;
                }
            }
            red / greenness.max(1e-4)
        };
        let warmths: Vec<f32> = (0..width * height)
            .map(|index| warmth(index % width, index / width))
            .collect();
        let mut sorted = warmths.clone();
        sorted.sort_by(f32::total_cmp);
        let at = |share: f32| sorted[((sorted.len() - 1) as f32 * share) as usize];
        let (deep, middle, yellow) = (at(0.08), at(0.5), at(0.94));
        let mut turned = image::RgbaImage::new(width, height);
        for ((pixel, color), warmth) in turned.pixels_mut().zip(&colors).zip(&warmths) {
            let hue = mix(
                mix(self.deep, self.middle, smoothstep(deep, middle, *warmth)),
                self.yellow,
                smoothstep(middle, yellow, *warmth),
            );
            let [r, g, b] = scale(hue, light(*color) / mean).map(|c| byte(srgb(c)));
            *pixel = image::Rgba([r, g, b, 0]);
        }
        let path = folder.join(format!("{}_color.webp", self.name));
        turned
            .save(&path)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        Ok(format!("{}: the green carpet's size and depth", self.name))
    }
}

// ---------------------------------------------------------------------------------------
// The grain
// ---------------------------------------------------------------------------------------

/// The grain of soil, stone and snow from close by.
fn grain(photos: &Photos) -> Result<Canvas, String> {
    let dirt = photos.load("dirt_floor")?;
    let rock = photos.load("rocks_ground_02")?;
    let mut canvas = Canvas::new(|at| {
        let (fine, coarse) = (dirt.at(at, 2.0), rock.at(at, 1.0));
        let rough = fbm(at, 60, 3, 92);
        let height = 0.10 * fine.height + 0.05 * coarse.height + 0.02 * rough;
        let light = 0.5 * fine.light * (0.7 + 0.3 * coarse.light) * (1.0 + 0.3 * rough);
        (height, light)
    });
    canvas.shade(0.6);
    Ok(canvas)
}

/// A tileable field of heights (tiles), and how light each place is.
struct Canvas {
    z: Vec<f32>,
    light: Vec<f32>,
}

impl Canvas {
    fn new(point: impl Fn([f32; 2]) -> (f32, f32)) -> Self {
        let (z, light) = (0..CANVAS * CANVAS)
            .map(|index| {
                point(
                    [index % CANVAS, index / CANVAS]
                        .map(|pixel| (pixel as f32 + 0.5) / PIXELS_PER_TILE),
                )
            })
            .unzip();
        Self { z, light }
    }

    /// Darkens what lies lower than its surroundings, near and far, by up to `strength`.
    fn shade(&mut self, strength: f32) {
        for (radius, weight) in [(0.018, 0.40), (0.06, 0.35), (0.18, 0.25)] {
            let around = blurred(&self.z, (radius * PIXELS_PER_TILE) as usize);
            for ((light, &z), &mean) in self.light.iter_mut().zip(&self.z).zip(&around) {
                let sunk = ((mean - z) / (radius * 0.7)).clamp(-0.4, 1.0);
                *light *= 1.0 - strength * weight * sunk;
            }
        }
    }

    /// How the height rises along x and y at a pixel.
    fn slope(&self, x: i32, y: i32) -> [f32; 2] {
        let z = |dx: i32, dy: i32| self.z[wrapped(x + dx, y + dy)];
        [z(1, 0) - z(-1, 0), z(0, 1) - z(0, -1)].map(|rise| rise * 0.5 * PIXELS_PER_TILE)
    }

    /// Writes a fine texture as `<name>_fine.webp`: how light it is against what lies
    /// around it (so that it changes no color as a whole), and its normals.
    fn write(self, out: &Path, name: &str) -> Result<String, String> {
        let around = blurred(&self.light, CANVAS / 14);
        let mut pixels = Vec::with_capacity(SIDE * SIDE * 4);
        for y in 0..SIDE {
            for x in 0..SIDE {
                let (mut ratio, mut slope) = (0.0, [0.0f32; 2]);
                for ([px, py], share) in gathered(x, y) {
                    let index = wrapped(px, py);
                    ratio += self.light[index] / around[index].max(1e-4) * share;
                    let here = self.slope(px, py);
                    slope[0] += here[0] * share;
                    slope[1] += here[1] * share;
                }
                pixels.push(byte(ratio * 0.5));
                pixels.extend(normal_bytes(slope));
                pixels.push(255);
            }
        }
        let path = out.join(format!("{name}_fine.webp"));
        image::RgbaImage::from_raw(SIDE as u32, SIDE as u32, pixels)
            .ok_or("a texture of the wrong size")?
            .save(&path)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        Ok(format!("{name}: a fine texture"))
    }
}

/// The canvas pixels a written pixel gathers, and their shares (see [`GATHERED`]).
fn gathered(x: usize, y: usize) -> impl Iterator<Item = ([i32; 2], f32)> {
    let [x, y] = [x, y].map(|c| (c * CANVAS / SIDE) as i32);
    GATHERED
        .into_iter()
        .flat_map(move |(dy, a)| GATHERED.map(|(dx, b)| ([x + dx, y + dy], a * b)))
}

/// The x and y of the normal on a slope, stored 0.5·n + 0.5. Up the image is towards
/// smaller y. Very steep sides keep some light.
fn normal_bytes(slope: [f32; 2]) -> [u8; 2] {
    let steep = (slope[0] * slope[0] + slope[1] * slope[1]).sqrt();
    let eased = 1.0 / (1.0 + 0.35 * steep);
    let n = [-slope[0] * eased, slope[1] * eased];
    let length = (n[0] * n[0] + n[1] * n[1] + 1.0).sqrt();
    n.map(|c| byte(c / length * 0.5 + 0.5))
}

/// The mean of `field` over a square of `radius` pixels around each, twice (tileable).
fn blurred(field: &[f32], radius: usize) -> Vec<f32> {
    let radius = radius.max(1) as i32;
    let pass = |from: &[f32], step: fn(i32, i32) -> usize| {
        let mut to = vec![0.0; from.len()];
        for line in 0..CANVAS as i32 {
            let mut sum: f64 = (-radius..=radius)
                .map(|at| f64::from(from[step(at, line)]))
                .sum();
            for at in 0..CANVAS as i32 {
                to[step(at, line)] = (sum / f64::from(2 * radius + 1)) as f32;
                sum += f64::from(from[step(at + radius + 1, line)]);
                sum -= f64::from(from[step(at - radius, line)]);
            }
        }
        to
    };
    let across: fn(i32, i32) -> usize = wrapped;
    let down: fn(i32, i32) -> usize = |at, line| wrapped(line, at);
    let once = pass(&pass(field, across), down);
    pass(&pass(&once, across), down)
}

/// The pixel at (`x`, `y`), the canvas repeating on every side.
fn wrapped(x: i32, y: i32) -> usize {
    let side = CANVAS as i32;
    (y.rem_euclid(side) * side + x.rem_euclid(side)) as usize
}

// ---------------------------------------------------------------------------------------
// Scans
// ---------------------------------------------------------------------------------------

struct Photos {
    folder: PathBuf,
}

/// A scanned surface: how light it is against its own mean, and its height (0..1).
struct Photo {
    side: usize,
    light: Vec<f32>,
    height: Vec<f32>,
}

struct Grain {
    light: f32,
    height: f32,
}

impl Photos {
    fn load(&self, name: &str) -> Result<Photo, String> {
        let open = |kind: &str| {
            let path = self.folder.join(format!("{name}_{kind}.webp"));
            image::open(&path)
                .map(|image| image.to_rgba8())
                .map_err(|error| format!("{}: {error}", path.display()))
        };
        let (color, normal) = (open("color")?, open("normal")?);
        if color.dimensions() != normal.dimensions() || color.width() != color.height() {
            return Err(format!(
                "{name}: its two images must be squares of one size"
            ));
        }
        let mut light: Vec<f32> = color
            .pixels()
            .map(|pixel| {
                let [r, g, b, _] = pixel.0.map(|c| linear(f32::from(c) / 255.0));
                0.2126 * r + 0.7152 * g + 0.0722 * b
            })
            .collect();
        let mean = (light.iter().sum::<f32>() / light.len() as f32).max(1e-4);
        for light in &mut light {
            *light /= mean;
        }
        Ok(Photo {
            side: color.width() as usize,
            light,
            height: normal.pixels().map(|p| f32::from(p.0[3]) / 255.0).collect(),
        })
    }
}

impl Photo {
    /// The scan laid `repeats` (whole) times across the surface, at `at` (tiles).
    fn at(&self, at: [f32; 2], repeats: f32) -> Grain {
        let [x, y] = at.map(|c| c / SPAN * repeats * self.side as f32 - 0.5);
        let (fx, fy) = (x - x.floor(), y - y.floor());
        let side = self.side as i32;
        let pixel = |dx: i32, dy: i32| {
            let (x, y) = (x.floor() as i32 + dx, y.floor() as i32 + dy);
            (y.rem_euclid(side) * side + x.rem_euclid(side)) as usize
        };
        let corners = [pixel(0, 0), pixel(1, 0), pixel(0, 1), pixel(1, 1)];
        let read = |map: &[f32]| {
            let [a, b, c, d] = corners.map(|index| map[index]);
            let (top, bottom) = (a + (b - a) * fx, c + (d - c) * fx);
            top + (bottom - top) * fy
        };
        Grain {
            light: read(&self.light),
            height: read(&self.height),
        }
    }
}

// ---------------------------------------------------------------------------------------
// Noise, all of it repeating with the surface
// ---------------------------------------------------------------------------------------

fn hash(x: i32, y: i32, seed: u32) -> u32 {
    let mut h = (x as u32).wrapping_mul(0x27d4_eb2d)
        ^ (y as u32).wrapping_mul(0x1656_67b1)
        ^ seed.wrapping_mul(0x9e37_79b9);
    h = (h ^ (h >> 15)).wrapping_mul(0x85eb_ca6b);
    h = (h ^ (h >> 13)).wrapping_mul(0xc2b2_ae35);
    h ^ (h >> 16)
}

fn hash_unit(x: i32, y: i32, seed: u32) -> f32 {
    (hash(x, y, seed) & 0x00ff_ffff) as f32 / 16_777_215.0
}

/// Gradient noise, about -0.7..0.7, `waves` (whole) features across the surface.
fn noise(at: [f32; 2], waves: i32, seed: u32) -> f32 {
    let [x, y] = at.map(|c| c / SPAN * waves as f32);
    let (cx, cy) = (x.floor() as i32, y.floor() as i32);
    let (fx, fy) = (x - x.floor(), y - y.floor());
    let ease = |t: f32| t * t * t * (t * (t * 6.0 - 15.0) + 10.0);
    let corner = |dx: i32, dy: i32| {
        let angle = TAU
            * hash_unit(
                (cx + dx).rem_euclid(waves),
                (cy + dy).rem_euclid(waves),
                seed,
            );
        angle.cos() * (fx - dx as f32) + angle.sin() * (fy - dy as f32)
    };
    let (sx, sy) = (ease(fx), ease(fy));
    let top = corner(0, 0) + (corner(1, 0) - corner(0, 0)) * sx;
    let bottom = corner(0, 1) + (corner(1, 1) - corner(0, 1)) * sx;
    top + (bottom - top) * sy
}

/// `octaves` of [`noise`], each twice as fine and half as strong.
fn fbm(at: [f32; 2], waves: i32, octaves: u32, seed: u32) -> f32 {
    (0..octaves)
        .map(|octave| noise(at, waves << octave, seed + octave * 101) / (1 << octave) as f32)
        .sum()
}

// ---------------------------------------------------------------------------------------
// Small sums
// ---------------------------------------------------------------------------------------

fn mix(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    [0, 1, 2].map(|c| a[c] + (b[c] - a[c]) * t)
}

fn scale(color: Color, by: f32) -> Color {
    color.map(|c| c * by)
}

fn smoothstep(from: f32, to: f32, x: f32) -> f32 {
    let t = ((x - from) / (to - from)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn byte(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn srgb(value: f32) -> f32 {
    let value = value.clamp(0.0, 1.0);
    if value <= 0.003_130_8 {
        value * 12.92
    } else {
        1.055 * value.powf(1.0 / 2.4) - 0.055
    }
}

fn linear(value: f32) -> f32 {
    if value <= 0.040_45 {
        value / 12.92
    } else {
        ((value + 0.055) / 1.055).powf(2.4)
    }
}
