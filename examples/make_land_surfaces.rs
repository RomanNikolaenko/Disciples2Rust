//! Makes the ground surfaces of the lands but the green one, whose grass is a model's (see
//! assets/textures/lands/SOURCES.md): for each a color map (sRGB, occlusion
//! baked in; alpha: how much of the color shines by itself, for lava) and a normal map
//! (OpenGL convention, green up the image; blue: how much of it is grass or snow; alpha:
//! the height, 0 its lowest place and 1 its highest), both tileable, [`SIDE`] x [`SIDE`],
//! lossless WebP. And two fine textures that sharpen them close up, blades and grain (red:
//! half how light it is against its surroundings; green, blue: the normal's x and y).
//!
//! A surface is built, not photographed: every blade of grass, stone, crust plate and
//! root is laid into a height field with its own color, the higher hiding the lower, so
//! color and normals agree exactly. The height written is only that of the large forms
//! (stones, plates, roots, mounds): the ground shader draws real depth out of it, and a
//! blade raised so would look like a wall of wax. The project's CC0 scans (`assets/textures/ground_cc0`) give the plain
//! materials (rock, soil, snow) their grain. Everything is drawn from fixed seeds: the
//! same surfaces come out every time.
//!
//! Usage:
//!   cargo run --release --example make_land_surfaces -- <ground_cc0 folder> <output folder> [land…]
//!
//! Prints each surface's depth (tiles between its lowest and highest place): the
//! `depth` of its layer in the map's `scenery.toml`.
//!
//! Units: tiles (the surface spans [`SPAN`]); x to the right of the image, y down.
//! Colors are linear while they are worked on.

use std::f32::consts::{PI, TAU};
use std::path::{Path, PathBuf};

/// Pixels a side of the images written, and of the canvas they are drawn on.
const SIDE: usize = 1024;
const CANVAS: usize = 2 * SIDE;
/// The canvas pixels one written pixel gathers along each side (from the first of its own
/// two) and their shares: a little of its neighbours' too, or thin slanting blades would
/// be written as strings of beads.
const GATHERED: [(i32, f32); 4] = [(-1, 0.125), (0, 0.375), (1, 0.375), (2, 0.125)];
/// The steepest side the depth has: on a steeper one the shader, looking down at a slant,
/// would stretch a few pixels of the picture into hair.
const STEEPEST: f32 = 1.0;
/// Tiles one repeat covers.
const SPAN: f32 = 6.0;
const PIXELS_PER_TILE: f32 = CANVAS as f32 / SPAN;

type Color = [f32; 3];

const LANDS: [(&str, Recipe); 5] = [
    ("dwarf", dwarf),
    ("heretic", heretic),
    ("undead", undead),
    ("elf", elf),
    ("neutral", neutral),
];

/// The fine textures: 1 unit here is a small share of a tile, as the map lays them.
const FINE: [(&str, Recipe); 2] = [("blades", blades), ("grain", grain)];

type Recipe = fn(&Photos) -> Result<Canvas, String>;
type Writer = fn(Canvas, &Path, &str) -> Result<String, String>;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [photos, out, wanted @ ..] = args.as_slice() else {
        return Err("usage: make_land_surfaces <ground_cc0 folder> <output folder> [land…]".into());
    };
    let photos = Photos {
        folder: PathBuf::from(photos),
    };
    let out = PathBuf::from(out);
    std::fs::create_dir_all(&out)?;
    let results: Vec<Result<String, String>> = std::thread::scope(|scope| {
        let lands = LANDS.map(|(name, recipe)| (name, recipe, Canvas::write as Writer));
        let fine = FINE.map(|(name, recipe)| (name, recipe, Canvas::write_fine as Writer));
        let workers: Vec<_> = lands
            .into_iter()
            .chain(fine)
            .filter(|(name, ..)| wanted.is_empty() || wanted.iter().any(|w| w == name))
            .map(|(name, recipe, write)| {
                let (photos, out) = (&photos, &out);
                scope.spawn(move || write(recipe(photos)?, out, name))
            })
            .collect();
        workers
            .into_iter()
            .map(|worker| {
                worker
                    .join()
                    .unwrap_or_else(|_| Err("a surface failed".into()))
            })
            .collect()
    });
    for result in results {
        println!("{}", result?);
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------
// The lands
// ---------------------------------------------------------------------------------------

/// Wind-carved snow, drifts and small ripples, with crags breaking through.
fn dwarf(photos: &Photos) -> Result<Canvas, String> {
    let rock = photos.load("rocks_ground_02")?;
    let snow = photos.load("clean_fresh_snow")?;
    // Drifts: long low ridges along the wind, larger under smaller.
    let mut drifts = vec![0.0f32; CANVAS * CANVAS];
    let mut rng = Rng::new(2);
    let wind = -0.42;
    for (count, length, width, height, turn) in [
        (420, [0.8, 1.9], [0.10, 0.22], [0.010, 0.028], 0.25),
        (2600, [0.25, 0.7], [0.025, 0.055], [0.003, 0.009], 0.22),
        (16000, [0.05, 0.17], [0.007, 0.013], [0.002, 0.0055], 0.30),
    ] {
        for _ in 0..count {
            let sign = if rng.unit() < 0.5 { 1.0 } else { -1.0 };
            ridge(
                &mut drifts,
                rng.point(),
                wind + rng.signed() * turn,
                rng.range(length[0], length[1]),
                rng.range(width[0], width[1]),
                sign * rng.range(height[0], height[1]),
            );
        }
    }
    let mut canvas = Canvas::new(|at| {
        let grain = snow.at(at, 4.0);
        let drift = drifts[index_of(at)];
        let snow_z = drift + 0.05 * fbm(at, 3, 3, 31) + 0.008 * grain.height;
        // Crags: layered rock broken into tilted facets, rising in patches.
        let bent = warp(at, 5, 0.20, 32);
        let big = cells(bent, 9, 33);
        let small = cells(warp(at, 13, 0.08, 39), 26, 34);
        let grit = rock.at(at, 2.0);
        let rough = fbm(at, 38, 3, 40);
        let layers = ((bent[1] * 9.0 + bent[0] * 2.0 + 1.5 * big.level) * TAU).sin();
        // Small ones, many and unlike: a big one would be known again
        // wherever the surface repeats.
        let patch = 1.5 * fbm(warp(at, 9, 0.25, 29), 6, 4, 35) + 0.45 * fbm(at, 2, 2, 28) - 0.66;
        let crag = big.tilt * 0.16
            + small.tilt * 0.050
            + small.level * 0.030
            + 0.012 * layers
            + 0.014 * rough
            - 0.030 * (1.0 - smoothstep(0.0, 0.035, small.edge));
        let rock_z = -0.13 + 0.24 * smoothstep(-0.14, 0.34, patch) + 0.75 * crag;
        // Snow lies on what faces up, thinning towards the crags' heads.
        let bare = smoothstep(0.000, 0.012, rock_z - snow_z);
        let flat = small.level + 0.6 * noise(at, 20, 37) - 2.2 * small.tilt.abs();
        let dusted = smoothstep(0.30, 0.55, flat);
        let white = mix([0.80, 0.83, 0.88], [0.93, 0.93, 0.92], 0.5 + 18.0 * drift);
        // Old grass and dust blown over the snow, faint.
        let dust = smoothstep(0.10, 0.50, fbm(at, 5, 3, 38)) * smoothstep(0.0, 0.004, -drift);
        let white = mix(white, [0.70, 0.60, 0.46], 0.35 * dust);
        let tone = (0.65 + 0.35 * grit.light)
            * (0.60 + 0.55 * small.level + 0.10 * layers)
            * (1.0 + 0.5 * rough);
        let stone = scale([0.205, 0.198, 0.190], tone);
        let covered = bare * (1.0 - 0.9 * dusted);
        Point {
            z: rock_z.max(snow_z),
            body: rock_z.max(snow_z),
            color: mix(scale(white, 0.75 + 0.25 * grain.light), stone, covered),
            glow: 0.0,
            soft: 0.85 * (1.0 - covered),
        }
    });
    // Stubble of last year's grass, laid down by the wind.
    for _ in 0..2600 {
        let at = rng.point();
        if fbm(at, 4, 3, 27) < rng.range(-0.25, 0.45) {
            continue;
        }
        let length = rng.range(0.025, 0.085);
        let color = scale(
            mix([0.30, 0.28, 0.26], [0.36, 0.26, 0.15], rng.unit()),
            rng.range(0.7, 1.5),
        );
        let z = canvas.z[index_of(at)];
        canvas.blade(&Blade {
            at,
            angle: wind + rng.signed() * 0.35,
            bend: rng.signed() * 0.4,
            length,
            width: rng.range(0.007, 0.012),
            z,
            rise: length * 0.08,
            base: color,
            tip: scale(color, 1.3),
        });
    }
    canvas.shade(0.55);
    Ok(canvas)
}

/// A black crust of broad broken plates; in a few places lava shows in the cracks between
/// them, under a dark skin torn into glowing threads.
fn heretic(photos: &Photos) -> Result<Canvas, String> {
    let rock = photos.load("rocks_ground_02")?;
    let soil = photos.load("dry_ground_rocks")?;
    let mut canvas = Canvas::new(|at| {
        let bent = warp(warp(at, 4, 0.22, 41), 14, 0.06, 42);
        let big = cells(bent, 8, 43);
        let small = cells(bent, 19, 44);
        let grit = rock.at(at, 2.0);
        let grain = soil.at(at, 3.0);
        // Where the lava runs near the surface.
        let heat = fbm(at, 4, 4, 45) + 0.35 * noise(at, 11, 46);
        let hot = smoothstep(0.05, 0.42, heat);
        // Away from it most cracks have closed.
        let open = smoothstep(-0.10, 0.30, fbm(at, 7, 3, 50)).max(smoothstep(-0.05, 0.2, heat));
        let width = 0.004 + 0.012 * open * (0.5 + 0.5 * noise(at, 9, 47)) + 0.032 * hot;
        let deep = (1.0 - smoothstep(width * 0.6, width + 0.045, big.edge)) * (0.25 + 0.75 * open);
        let split = smoothstep(0.05, 0.35, noise(at, 8, 48) + 0.3 * open);
        let fine = (1.0 - smoothstep(0.002, 0.018, small.edge)) * split;
        let rough = fbm(at, 34, 4, 51);
        let plate = 0.055 * big.level
            + 0.050 * big.tilt
            + 0.018 * small.level * split
            + 0.022 * small.tilt * split
            + 0.022 * rough
            + 0.030 * grit.height
            + 0.018 * grain.height;
        let bottom = -0.105;
        let crust = plate * (1.0 - deep) + bottom * deep - 0.024 * fine * (1.0 - deep);
        // The melt lies in the hot cracks, hottest along their middle. Its skin has cooled
        // to a dark crust, torn into threads, and whole only where it hardly moves.
        let flow = 0.5 + 0.5 * fbm(at, 16, 3, 49);
        let melt = (1.0 - smoothstep(width * 0.15, width * 1.25, big.edge)) * hot;
        let skin = cells(warp(at, 40, 0.018, 57), 84, 58);
        let torn = (1.0 - smoothstep(0.0, 0.004 + 0.012 * melt * flow, skin.edge))
            * smoothstep(0.30, 0.75, melt);
        let bare = smoothstep(0.55, 0.95, melt * (0.45 + 0.75 * flow));
        let shine = melt
            * (0.24 * melt
                + 0.05 * skin.level
                + (0.75 * torn * (0.4 + 0.6 * flow)).max(0.9 * bare));
        // The stone right beside it is just hot enough to be seen glowing.
        let near = (-big.edge / 0.030).exp() * hot * hot * 0.17 * (0.3 + 0.7 * grit.light);
        let glow = shine.max(near).min(1.0);
        let level = -0.048 + 0.006 * skin.level * (1.0 - bare);
        let z = crust.max(level * hot + bottom * (1.0 - hot));
        let ash = smoothstep(0.0, 0.5, fbm(at, 5, 4, 56) + 0.5 * big.level - 0.3);
        let stone = scale(
            mix([0.024, 0.016, 0.011], [0.046, 0.036, 0.029], ash),
            (0.55 + 0.6 * big.level + 0.35 * rough) * (0.55 * grit.light + 0.45 * grain.light),
        );
        Point {
            z,
            body: z - 0.022 * rough - 0.010 * (grit.height - 0.5),
            color: mix(stone, lava(glow), smoothstep(0.0, 0.22, glow)),
            glow,
            soft: 0.0,
        }
    });
    canvas.shade(0.9);
    Ok(canvas)
}

/// The color of what glows by how hot it is (0..1): a dull red through orange to a pale
/// yellow, as hot stone does.
fn lava(heat: f32) -> Color {
    const HEATS: [(f32, Color); 5] = [
        (0.0, [0.16, 0.012, 0.003]),
        (0.3, [0.50, 0.040, 0.005]),
        (0.6, [0.92, 0.170, 0.014]),
        (0.85, [1.00, 0.400, 0.060]),
        (1.0, [1.00, 0.620, 0.190]),
    ];
    let above = HEATS.iter().position(|(at, _)| heat < *at);
    match above {
        None => HEATS[HEATS.len() - 1].1,
        Some(0) => HEATS[0].1,
        Some(index) => {
            let ((from, low), (to, high)) = (HEATS[index - 1], HEATS[index]);
            mix(low, high, (heat - from) / (to - from))
        }
    }
}

/// Dead mud: humps, pits and half-sunk dark roots, a few pale ones like bones.
fn undead(photos: &Photos) -> Result<Canvas, String> {
    let dirt = photos.load("dirt_floor")?;
    let litter = photos.load("forrest_ground_01")?;
    let mut humps = vec![0.0f32; CANVAS * CANVAS];
    let mut rng = Rng::new(4);
    for _ in 0..230 {
        let radius = rng.range(0.10, 0.36);
        let sign = if rng.unit() < 0.45 { -0.7 } else { 1.0 };
        hump(
            &mut humps,
            rng.point(),
            radius,
            sign * rng.range(0.018, 0.055) * (radius / 0.3),
            &mut rng,
        );
    }
    let mut canvas = Canvas::new(|at| {
        let grain = dirt.at(at, 3.0);
        let twigs = litter.at(at, 2.0);
        let crack = cells(warp(at, 9, 0.10, 51), 17, 52);
        let dry = smoothstep(0.0, 0.35, fbm(at, 3, 3, 53));
        let split = (1.0 - smoothstep(0.004, 0.030, crack.edge)) * dry;
        let body = humps[index_of(at)] + 0.040 * fbm(at, 5, 4, 54) - 0.030 * split;
        let z = body + 0.026 * (twigs.height - 0.5) + 0.018 * (grain.height - 0.5);
        let tone = 0.75 + 0.55 * fbm(at, 4, 4, 55);
        let mud = mix(
            [0.044, 0.036, 0.021],
            [0.066, 0.055, 0.035],
            0.5 + noise(at, 7, 56),
        );
        Point {
            z,
            body,
            color: scale(
                mud,
                tone * (0.5 * grain.light + 0.5 * twigs.light) * (1.0 - 0.6 * split),
            ),
            glow: 0.0,
            soft: 0.0,
        }
    });
    // Dark roots, half sunk, gnarled and forking.
    let bed = canvas.z.clone();
    for _ in 0..240 {
        let at = rng.point();
        let tone = rng.range(0.6, 1.25);
        canvas.root(
            &Root {
                at,
                angle: rng.unit() * TAU,
                length: rng.range(0.30, 1.1),
                width: rng.range(0.016, 0.050),
                rise: rng.range(-0.55, 0.10),
                wander: rng.range(0.9, 1.9),
                branches: 2,
                base: scale([0.050, 0.039, 0.024], tone),
                tip: scale([0.034, 0.027, 0.017], tone),
            },
            &bed,
            &mut rng,
        );
    }
    // Pale ones, in a few tangles.
    for _ in 0..8 {
        let heart = rng.point();
        let lean = rng.unit() * TAU;
        for _ in 0..rng.count(4, 8) {
            let at = [
                heart[0] + rng.signed() * 0.10,
                heart[1] + rng.signed() * 0.10,
            ];
            canvas.root(
                &Root {
                    at,
                    angle: lean + rng.signed() * 1.1,
                    length: rng.range(0.16, 0.46),
                    width: rng.range(0.018, 0.034),
                    rise: rng.range(-0.55, -0.15),
                    wander: rng.range(1.0, 2.2),
                    branches: 2,
                    base: [0.34, 0.30, 0.225],
                    tip: [0.56, 0.52, 0.43],
                },
                &bed,
                &mut rng,
            );
        }
    }
    canvas.shade(1.0);
    Ok(canvas)
}

/// Autumn moss, orange and olive, around flat gray stones.
fn elf(photos: &Photos) -> Result<Canvas, String> {
    let moss = photos.load("dark_forest_moss")?;
    let dirt = photos.load("dirt_floor")?;
    let rock = photos.load("aerial_grass_rock")?;
    let bare = |at: [f32; 2]| smoothstep(0.16, 0.34, fbm(at, 3, 4, 61));
    let mut canvas = Canvas::new(|at| {
        let grain = dirt.at(at, 3.0);
        let soft = moss.at(at, 3.0);
        let open = bare(at);
        let earth = scale([0.088, 0.050, 0.027], grain.light);
        let under = scale([0.022, 0.016, 0.004], soft.light);
        Point {
            z: 0.035 * fbm(at, 5, 3, 62) + 0.02 * grain.height,
            body: 0.035 * fbm(at, 5, 3, 62) + (1.0 - open) * (0.012 + 0.036 * fbm(at, 15, 2, 65)),
            color: mix(under, earth, open),
            glow: 0.0,
            soft: 0.0,
        }
    });
    let mut rng = Rng::new(5);
    // Stones in loose groups, the moss growing over their rims.
    let stony = |at: [f32; 2]| fbm(at, 3, 3, 63) * 1.4;
    for _ in 0..1500 {
        let at = rng.point();
        let here = stony(at);
        if here < rng.range(0.16, 0.62) {
            continue;
        }
        let tone = rng.range(0.65, 1.2);
        let warm = rng.unit();
        let radius = rng.range(0.035, 0.14) * (0.7 + here);
        canvas.stone(
            &Stone {
                at,
                radius,
                z: rng.range(-0.03, -0.005),
                height: rng.range(0.030, 0.052),
                color: scale(
                    mix([0.062, 0.056, 0.036], [0.092, 0.066, 0.040], warm),
                    tone,
                ),
            },
            &rock,
            &mut rng,
        );
    }
    for _ in 0..230_000 {
        let at = rng.point();
        if bare(at) > rng.range(0.15, 1.1) {
            continue;
        }
        // Orange and olive mingle everywhere, one or the other ahead in places.
        let hue = smoothstep(-0.55, 0.55, fbm(at, 6, 4, 64) + rng.signed() * 0.50);
        let olive = mix([0.034, 0.034, 0.004], [0.072, 0.062, 0.010], rng.unit());
        let rust = mix([0.080, 0.032, 0.005], [0.165, 0.062, 0.010], rng.unit());
        let color = mix(olive, rust, hue);
        let length = rng.range(0.030, 0.075);
        canvas.blade(&Blade {
            at,
            angle: rng.unit() * TAU,
            bend: rng.signed() * 1.6,
            length,
            width: rng.range(0.009, 0.015),
            z: rng.range(0.012, 0.034) + 0.035 * fbm(at, 5, 3, 62) + 0.040 * fbm(at, 15, 2, 65),
            rise: length * rng.range(0.05, 0.25),
            base: scale(color, 0.40),
            tip: scale(color, 1.25),
        });
    }
    canvas.shade(0.85);
    Ok(canvas)
}

/// Dry olive-brown soil with pebbles and dead grass.
fn neutral(photos: &Photos) -> Result<Canvas, String> {
    let dirt = photos.load("dirt_floor")?;
    let dry = photos.load("grass_ground")?;
    let rock = photos.load("rocks_ground_02")?;
    let mut canvas = Canvas::new(|at| {
        let grain = dirt.at(at, 3.0);
        let thatch = dry.at(at, 2.0);
        let tone = 0.86 + 0.42 * fbm(at, 4, 4, 71);
        let soil = mix(
            [0.080, 0.060, 0.024],
            [0.105, 0.085, 0.036],
            0.5 + noise(at, 6, 72),
        );
        Point {
            z: 0.045 * fbm(at, 4, 4, 73) + 0.024 * thatch.height + 0.020 * grain.height,
            body: 0.045 * fbm(at, 4, 4, 73) + 0.022,
            color: scale(soil, tone * (0.5 * grain.light + 0.5 * thatch.light)),
            glow: 0.0,
            soft: 0.0,
        }
    });
    let mut rng = Rng::new(6);
    // Pebbles, gathered in places.
    for _ in 0..4200 {
        let at = rng.point();
        if fbm(at, 4, 3, 75) < rng.range(-0.05, 0.45) {
            continue;
        }
        let size = rng.unit();
        let tone = rng.range(0.7, 1.3);
        canvas.stone(
            &Stone {
                at,
                radius: 0.012 + 0.062 * size * size * size,
                z: rng.range(-0.012, 0.004),
                height: rng.range(0.018, 0.034) + 0.03 * size * size * size,
                color: scale([0.118, 0.098, 0.062], tone),
            },
            &rock,
            &mut rng,
        );
    }
    // Dead grass lying flat, combed one way.
    for _ in 0..60_000 {
        let at = rng.point();
        if fbm(at, 5, 3, 76) < rng.range(-0.35, 0.30) {
            continue;
        }
        let color = mix([0.085, 0.066, 0.026], [0.185, 0.145, 0.062], rng.unit());
        canvas.blade(&Blade {
            at,
            angle: flow(at, 77) + rng.signed() * 0.6,
            bend: rng.signed() * 1.0,
            length: rng.range(0.06, 0.15),
            width: rng.range(0.006, 0.010),
            z: rng.range(0.004, 0.030),
            rise: rng.range(0.0, 0.016),
            base: scale(color, 0.55),
            tip: color,
        });
    }
    canvas.shade(0.85);
    Ok(canvas)
}

/// Blades of grass seen from close by, thick and combed about one way.
fn blades(_: &Photos) -> Result<Canvas, String> {
    let mut canvas = Canvas::new(|_| Point {
        z: 0.0,
        body: 0.0,
        color: [0.10; 3],
        glow: 0.0,
        soft: 0.0,
    });
    let mut rng = Rng::new(7);
    for _ in 0..24_000 {
        let at = rng.point();
        let tone = rng.range(0.40, 1.30);
        let length = rng.range(0.30, 0.85);
        canvas.blade(&Blade {
            at,
            angle: flow(at, 91) + rng.signed() * 1.0,
            bend: rng.signed() * 1.2,
            length,
            width: rng.range(0.026, 0.046),
            z: rng.range(0.0, 0.14),
            rise: length * rng.range(0.02, 0.18),
            base: [tone * 0.30; 3],
            tip: [tone * 1.15; 3],
        });
    }
    canvas.shade(0.9);
    Ok(canvas)
}

/// The grain of soil, stone and snow from close by.
fn grain(photos: &Photos) -> Result<Canvas, String> {
    let dirt = photos.load("dirt_floor")?;
    let rock = photos.load("rocks_ground_02")?;
    let mut canvas = Canvas::new(|at| {
        let (fine, coarse) = (dirt.at(at, 2.0), rock.at(at, 1.0));
        let rough = fbm(at, 60, 3, 92);
        Point {
            z: 0.10 * fine.height + 0.05 * coarse.height + 0.02 * rough,
            body: 0.0,
            color: [0.5 * fine.light * (0.7 + 0.3 * coarse.light) * (1.0 + 0.3 * rough); 3],
            glow: 0.0,
            soft: 0.0,
        }
    });
    canvas.shade(0.6);
    Ok(canvas)
}

// ---------------------------------------------------------------------------------------
// The canvas
// ---------------------------------------------------------------------------------------

struct Point {
    z: f32,
    /// The height of the large forms alone (see [`Canvas::body`]).
    body: f32,
    color: Color,
    glow: f32,
    /// How much of it is grass or snow (see [`Canvas::soft`]).
    soft: f32,
}

/// A tileable height field (tiles) with a color, and how much of it shines by itself.
struct Canvas {
    z: Vec<f32>,
    /// The height of the large forms alone, without blades and grain: what the
    /// ground shader gives depth.
    body: Vec<f32>,
    /// 1 where grass or snow shows, not stone or soil: the fine grain stays off it.
    soft: Vec<f32>,
    color: Vec<Color>,
    glow: Vec<f32>,
}

/// A curved, tapering blade lying on the ground, its tip risen.
struct Blade {
    at: [f32; 2],
    angle: f32,
    /// How far it turns along its length, radians.
    bend: f32,
    length: f32,
    width: f32,
    z: f32,
    rise: f32,
    base: Color,
    tip: Color,
}

struct Stone {
    at: [f32; 2],
    radius: f32,
    z: f32,
    height: f32,
    color: Color,
}

/// A winding round root, thinning to its end, with branches.
struct Root {
    at: [f32; 2],
    angle: f32,
    length: f32,
    width: f32,
    /// How high its axis lies above the ground, in its own radii.
    rise: f32,
    /// How far it strays from its heading, about, in radians.
    wander: f32,
    branches: u32,
    base: Color,
    tip: Color,
}

impl Canvas {
    fn new(point: impl Fn([f32; 2]) -> Point) -> Self {
        let mut canvas = Self {
            z: Vec::with_capacity(CANVAS * CANVAS),
            body: Vec::with_capacity(CANVAS * CANVAS),
            soft: Vec::with_capacity(CANVAS * CANVAS),
            color: Vec::with_capacity(CANVAS * CANVAS),
            glow: Vec::with_capacity(CANVAS * CANVAS),
        };
        for index in 0..CANVAS * CANVAS {
            let at = [index % CANVAS, index / CANVAS]
                .map(|pixel| (pixel as f32 + 0.5) / PIXELS_PER_TILE);
            let Point {
                z,
                body,
                color,
                glow,
                soft,
            } = point(at);
            canvas.soft.push(soft);
            canvas.z.push(z);
            canvas.body.push(body);
            canvas.color.push(color);
            canvas.glow.push(glow);
        }
        canvas
    }

    /// Calls `paint` with every pixel within `radius` of `at` (its index and its offset
    /// from `at`, tiles).
    fn around(at: [f32; 2], radius: f32, mut paint: impl FnMut(usize, f32, f32)) {
        let middle = at.map(|c| c * PIXELS_PER_TILE);
        let reach = radius * PIXELS_PER_TILE;
        let [x0, y0] = middle.map(|c| (c - reach - 0.5).ceil() as i32);
        let [x1, y1] = middle.map(|c| (c + reach - 0.5).floor() as i32);
        for y in y0..=y1 {
            let dy = (y as f32 + 0.5 - middle[1]) / PIXELS_PER_TILE;
            for x in x0..=x1 {
                let dx = (x as f32 + 0.5 - middle[0]) / PIXELS_PER_TILE;
                if dx * dx + dy * dy <= radius * radius {
                    paint(wrapped(x, y), dx, dy);
                }
            }
        }
    }

    /// Lays `color` at height `z` on a pixel unless something higher is there; `soft`: a
    /// blade's.
    fn put(&mut self, index: usize, z: f32, color: Color, soft: f32) {
        if z > self.z[index] {
            self.z[index] = z;
            self.color[index] = color;
            self.glow[index] = 0.0;
            self.soft[index] = soft;
        }
    }

    /// Lays something solid: as [`Self::put`], and the large forms rise with it.
    fn put_solid(&mut self, index: usize, z: f32, color: Color) {
        self.put(index, z, color, 0.0);
        self.body[index] = self.body[index].max(z);
    }

    fn blade(&mut self, blade: &Blade) {
        let steps = (blade.length * PIXELS_PER_TILE / 0.8).ceil().max(2.0);
        let stride = blade.length / steps;
        let mut at = blade.at;
        for step in 0..=steps as u32 {
            let t = step as f32 / steps;
            let half = blade.width * 0.5 * (0.55 + 0.45 * (t * 4.0).min(1.0)) * (1.0 - t * t);
            let half = half.max(0.6 / PIXELS_PER_TILE);
            let z = blade.z + blade.rise * (t * PI * 0.62).sin();
            let color = mix(blade.base, blade.tip, t);
            Self::around(at, half, |index, dx, dy| {
                let across = (dx * dx + dy * dy) / (half * half);
                self.put(index, z - 0.35 * half * across, color, 1.0);
            });
            let angle = blade.angle + blade.bend * t;
            at[0] += angle.cos() * stride;
            at[1] += angle.sin() * stride;
        }
    }

    /// A stone with a flat, worn top and an uneven outline, its grain from `photo`.
    fn stone(&mut self, stone: &Stone, photo: &Photo, rng: &mut Rng) {
        let waves: [(f32, f32, f32); 4] = [2.0, 3.0, 5.0, 8.0]
            .map(|n: f32| (n, rng.range(0.05, 0.22) / n.sqrt(), rng.unit() * TAU));
        let lean = [rng.signed() * 0.35, rng.signed() * 0.35];
        let offset = rng.point();
        Self::around(stone.at, stone.radius * 1.4, |index, dx, dy| {
            let theta = dy.atan2(dx);
            let outline: f32 = 1.0
                + waves
                    .iter()
                    .map(|(n, size, turn)| size * (n * theta + turn).sin())
                    .sum::<f32>();
            let r = (dx * dx + dy * dy).sqrt() / (stone.radius * outline);
            if r >= 1.0 {
                return;
            }
            let grit = photo.at(
                [stone.at[0] + dx + offset[0], stone.at[1] + dy + offset[1]],
                3.0,
            );
            let round = (1.0 - r.powi(5)).max(0.0).sqrt();
            let tilt = (dx * lean[0] + dy * lean[1]) * 0.6;
            let z = stone.z + stone.height * round + tilt + 0.012 * (grit.height - 0.5);
            self.put_solid(index, z, scale(stone.color, 0.35 + 0.65 * grit.light));
        });
    }

    /// Draws a root and its branches over `bed`, the ground's heights before any root (its
    /// own thickness must not lift it).
    fn root(&mut self, root: &Root, bed: &[f32], rng: &mut Rng) {
        let stride = 1.0 / PIXELS_PER_TILE;
        let steps = (root.length / stride).ceil().max(2.0);
        let mut at = root.at;
        // Its way strays about one heading, so it never curls up.
        let way = rng.count(0, 1 << 20);
        let stray = |t: f32| {
            let bend = |span: f32, seed| noise([t * root.length / span, 0.4], 64, seed);
            root.wander * (1.2 * bend(2.6, way) + 0.7 * bend(0.9, way + 1))
        };
        let start = stray(0.0);
        // It rests on the ground it crosses, smoothed along its way.
        let mut ground = bed[index_of(at)];
        let fork = rng.range(0.3, 0.7);
        for step in 0..steps as u32 {
            let t = step as f32 / steps;
            let half = root.width * 0.5 * (1.0 - 0.85 * t) * (0.4 + 0.6 * (t * 8.0).min(1.0));
            let knots = 1.0 + 0.35 * noise([t * root.length, 0.7], 64, way + 2);
            let half = (half * knots).max(0.8 / PIXELS_PER_TILE);
            ground += (bed[index_of(at)] - ground) * 0.03;
            let axis = ground + half * root.rise;
            let color = mix(root.base, root.tip, t);
            // Earth lies against its sides, so that it does not stand on walls.
            if step % 4 == 0 {
                Self::around(at, half * 4.0, |index, dx, dy| {
                    let beside = ((dx * dx + dy * dy).sqrt() - half).max(0.0);
                    let side = axis - beside * 0.8;
                    self.z[index] = self.z[index].max(side);
                    self.body[index] = self.body[index].max(side);
                });
            }
            Self::around(at, half, |index, dx, dy| {
                let d = (dx * dx + dy * dy) / (half * half);
                self.put_solid(index, axis + half * (1.0 - d).max(0.0).sqrt(), color);
            });
            let angle = root.angle + stray(t) - start;
            at[0] += angle.cos() * stride;
            at[1] += angle.sin() * stride;
            if root.branches > 0 && (t - fork).abs() < 0.5 / steps {
                let side = if rng.unit() < 0.5 { 1.0 } else { -1.0 };
                let branch = Root {
                    at,
                    angle: angle + side * rng.range(0.4, 1.0),
                    length: root.length * rng.range(0.35, 0.6),
                    width: half * 1.5,
                    branches: root.branches - 1,
                    base: color,
                    ..*root
                };
                self.root(&branch, bed, rng);
            }
        }
    }

    /// Darkens what lies lower than its surroundings, near and far, by up to `strength`.
    fn shade(&mut self, strength: f32) {
        for (radius, weight) in [(0.018, 0.40), (0.06, 0.35), (0.18, 0.25)] {
            let around = blurred(&self.z, (radius * PIXELS_PER_TILE) as usize);
            for ((color, &z), (&mean, &glow)) in
                (self.color.iter_mut().zip(&self.z)).zip(around.iter().zip(&self.glow))
            {
                let sunk = ((mean - z) / (radius * 0.7)).clamp(-0.4, 1.0);
                let light = 1.0 - strength * weight * sunk;
                *color = scale(*color, light + (1.0 - light) * glow);
            }
        }
    }

    /// Writes the surface's two images as `<name>_color.webp` and `<name>_normal.webp`;
    /// what it is like, for the map's description.
    fn write(self, out: &Path, name: &str) -> Result<String, String> {
        // Heights span all but the most extreme places, so one peak does not flatten the
        // rest.
        let body = blurred(&gentle(&self.body, STEEPEST), 3);
        let mut sorted: Vec<f32> = body.iter().step_by(7).copied().collect();
        sorted.sort_by(f32::total_cmp);
        let at = |share: f32| sorted[((sorted.len() - 1) as f32 * share) as usize];
        let (low, high) = (at(0.001), at(0.999));
        let depth = (high - low).max(1e-4);
        let mut color = Vec::with_capacity(SIDE * SIDE * 4);
        let mut normal = Vec::with_capacity(SIDE * SIDE * 4);
        let mut mean = [0.0f64; 3];
        for y in 0..SIDE {
            for x in 0..SIDE {
                let mut rgb = [0.0f32; 3];
                let mut glow = 0.0;
                let mut height = 0.0;
                let mut soft = 0.0;
                let mut slope = [0.0f32; 2];
                for ([px, py], share) in gathered(x, y) {
                    let index = wrapped(px, py);
                    for (sum, value) in rgb.iter_mut().zip(self.color[index]) {
                        *sum += value * share;
                    }
                    glow += self.glow[index] * share;
                    height += body[index] * share;
                    soft += self.soft[index] * share;
                    let here = self.slope(px, py);
                    slope[0] += here[0] * share;
                    slope[1] += here[1] * share;
                }
                normal.extend(normal_bytes(slope));
                normal.push(byte(soft));
                normal.push(byte((height - low) / depth));
                color.extend(rgb.map(|c| byte(srgb(c))));
                color.push(byte(glow));
                for (sum, value) in mean.iter_mut().zip(rgb) {
                    *sum += f64::from(value) / (SIDE * SIDE) as f64;
                }
            }
        }
        for (pixels, kind) in [(color, "color"), (normal, "normal")] {
            let path = out.join(format!("{name}_{kind}.webp"));
            image::RgbaImage::from_raw(SIDE as u32, SIDE as u32, pixels)
                .ok_or("a surface of the wrong size")?
                .save(&path)
                .map_err(|error| format!("{}: {error}", path.display()))?;
        }
        let mean = mean.map(|c| srgb(c as f32));
        Ok(format!(
            "{name}: size = {SPAN:.1}, depth = {depth:.3}, mean sRGB {:.3} {:.3} {:.3}",
            mean[0], mean[1], mean[2]
        ))
    }

    /// How the height rises along x and y at a pixel.
    fn slope(&self, x: i32, y: i32) -> [f32; 2] {
        let z = |dx: i32, dy: i32| self.z[wrapped(x + dx, y + dy)];
        [z(1, 0) - z(-1, 0), z(0, 1) - z(0, -1)].map(|rise| rise * 0.5 * PIXELS_PER_TILE)
    }

    /// Writes a fine texture as `<name>_fine.webp`: how light it is against what lies
    /// around it (so that it changes no color as a whole), and its normals.
    fn write_fine(self, out: &Path, name: &str) -> Result<String, String> {
        let light: Vec<f32> = self
            .color
            .iter()
            .map(|c| (c[0] + c[1] + c[2]) / 3.0)
            .collect();
        let around = blurred(&light, CANVAS / 14);
        let mut pixels = Vec::with_capacity(SIDE * SIDE * 4);
        for y in 0..SIDE {
            for x in 0..SIDE {
                let (mut ratio, mut slope) = (0.0, [0.0f32; 2]);
                for ([px, py], share) in gathered(x, y) {
                    let index = wrapped(px, py);
                    ratio += light[index] / around[index].max(1e-4) * share;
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

/// Adds a long soft ridge (a hollow where `height` is negative) to `field`.
fn ridge(field: &mut [f32], at: [f32; 2], angle: f32, length: f32, width: f32, height: f32) {
    let (sin, cos) = angle.sin_cos();
    Canvas::around(at, length, |index, dx, dy| {
        let along = (dx * cos + dy * sin) / (length * 0.5);
        // Steeper on the lee side, as the wind leaves drifts.
        let across = (dy * cos - dx * sin) / width;
        let across = if across > 0.0 { across * 1.7 } else { across };
        let shape = (-(along * along) * 2.0 - across * across * 3.0).exp();
        field[index] += height * shape;
    });
}

/// Adds a round hump with a softly uneven rim (a pit where `height` is negative).
fn hump(field: &mut [f32], at: [f32; 2], radius: f32, height: f32, rng: &mut Rng) {
    let (turn, second) = (rng.unit() * TAU, rng.unit() * TAU);
    Canvas::around(at, radius * 1.4, |index, dx, dy| {
        let theta = dy.atan2(dx);
        let outline = 1.0 + 0.16 * (2.0 * theta + turn).sin() + 0.10 * (3.0 * theta + second).sin();
        let r = (dx * dx + dy * dy).sqrt() / (radius * outline);
        let dome = 1.0 - smoothstep(0.45, 1.0, r);
        let rim = (-((r - 0.95) / 0.16).powi(2)).exp() * 0.35;
        field[index] += height * (dome - rim);
    });
}

/// `field` (heights in tiles) with no side steeper than `steepest`: halfway between the
/// highest such field below it and the lowest above it, so that a steep side leans both
/// into what it rises to and out over what it rises from.
fn gentle(field: &[f32], steepest: f32) -> Vec<f32> {
    let side = CANVAS as i32;
    let near = steepest / PIXELS_PER_TILE;
    let far = near * std::f32::consts::SQRT_2;
    let highest_below = |sign: f32| {
        let mut to: Vec<f32> = field.iter().map(|z| z * sign).collect();
        // There and back, twice, as the field repeats over its edges.
        for pass in 0..4 {
            let back = pass % 2 == 1;
            let way = if back { 1 } else { -1 };
            for step in 0..side * side {
                let step = if back { side * side - 1 - step } else { step };
                let (x, y) = (step % side, step / side);
                let mut z = to[wrapped(x, y)];
                for (dx, dy, rise) in [
                    (way, 0, near),
                    (0, way, near),
                    (1, way, far),
                    (-1, way, far),
                ] {
                    z = z.min(to[wrapped(x + dx, y + dy)] + rise);
                }
                to[wrapped(x, y)] = z;
            }
        }
        to
    };
    let (below, above) = (highest_below(1.0), highest_below(-1.0));
    below
        .iter()
        .zip(&above)
        .map(|(b, a)| (b - a) * 0.5)
        .collect()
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

/// The pixel at point `at` (tiles).
fn index_of(at: [f32; 2]) -> usize {
    let [x, y] = at.map(|c| (c * PIXELS_PER_TILE).floor() as i32);
    wrapped(x, y)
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

/// `at` strayed by up to about `reach` tiles.
fn warp(at: [f32; 2], waves: i32, reach: f32, seed: u32) -> [f32; 2] {
    [
        at[0] + reach * 1.6 * fbm(at, waves, 2, seed),
        at[1] + reach * 1.6 * fbm(at, waves, 2, seed + 5000),
    ]
}

/// The way grass is combed at `at`, radians: mostly one way, swirling.
fn flow(at: [f32; 2], seed: u32) -> f32 {
    -0.5 + 3.2 * fbm(at, 3, 2, seed)
}

/// A cell of a random mosaic.
struct Cell {
    /// How far (tiles) the nearest edge to another cell is.
    edge: f32,
    /// The cell's own number, 0..1.
    level: f32,
    /// How far `at` is up the cell's own random slope, about -0.5..0.5.
    tilt: f32,
}

/// The mosaic of `across` (whole) cells across the surface, at `at`.
fn cells(at: [f32; 2], across: i32, seed: u32) -> Cell {
    let size = SPAN / across as f32;
    let [x, y] = at.map(|c| c / size);
    let (cx, cy) = (x.floor() as i32, y.floor() as i32);
    let seat = |dx: i32, dy: i32| {
        let (i, j) = (cx + dx, cy + dy);
        let (wi, wj) = (i.rem_euclid(across), j.rem_euclid(across));
        [
            i as f32 + 0.12 + 0.76 * hash_unit(wi, wj, seed) - x,
            j as f32 + 0.12 + 0.76 * hash_unit(wi, wj, seed + 1) - y,
        ]
    };
    let mut nearest = (f32::INFINITY, 0, 0, [0.0f32; 2]);
    for (dx, dy) in (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| (dx, dy))) {
        let to = seat(dx, dy);
        let distance = to[0] * to[0] + to[1] * to[1];
        if distance < nearest.0 {
            nearest = (distance, dx, dy, to);
        }
    }
    let (_, nx, ny, own) = nearest;
    let mut edge = f32::INFINITY;
    for (dx, dy) in (-2..=2).flat_map(|dy| (-2..=2).map(move |dx| (nx + dx, ny + dy))) {
        if (dx, dy) == (nx, ny) {
            continue;
        }
        let other = seat(dx, dy);
        let between = [other[0] - own[0], other[1] - own[1]];
        let length = (between[0] * between[0] + between[1] * between[1]).sqrt();
        let middle = [(other[0] + own[0]) * 0.5, (other[1] + own[1]) * 0.5];
        edge = edge.min((middle[0] * between[0] + middle[1] * between[1]) / length.max(1e-6));
    }
    let (wi, wj) = ((cx + nx).rem_euclid(across), (cy + ny).rem_euclid(across));
    let slope = TAU * hash_unit(wi, wj, seed + 3);
    Cell {
        edge: edge * size,
        level: hash_unit(wi, wj, seed + 2),
        tilt: -(own[0] * slope.cos() + own[1] * slope.sin()),
    }
}

/// A small, fast random number generator (SplitMix64).
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9e37_79b9_7f4a_7c15))
    }

    fn unit(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 40) as f32 / (1u32 << 24) as f32
    }

    /// -1..1.
    fn signed(&mut self) -> f32 {
        self.unit() * 2.0 - 1.0
    }

    fn range(&mut self, low: f32, high: f32) -> f32 {
        low + (high - low) * self.unit()
    }

    /// A whole number, `low` to `high`, both included.
    fn count(&mut self, low: u32, high: u32) -> u32 {
        low + (self.unit() * (high - low + 1) as f32) as u32
    }

    /// Anywhere on the surface.
    fn point(&mut self) -> [f32; 2] {
        [self.unit() * SPAN, self.unit() * SPAN]
    }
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
