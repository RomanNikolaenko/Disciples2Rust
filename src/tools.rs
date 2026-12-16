//! Developer tools run from the command line instead of the game; built only with the
//! `bake-tool` feature, so release builds do not carry them.
//!
//! ```text
//! cargo run --release --features bake-tool -- --bake-sprites <model.fbx|.gltf> <out.toml> [cell texels]
//!     [--hide NAME]... [--saturation NAME=S]... [--tint NAME=R,G,B]...
//!     [--scale S] [--stretch Y] [--texture MATERIAL=FILE]... [--only NODE]
//! cargo run --release --features bake-tool -- --sprite-from-image <image> <out.toml> <W,H> <X,Y> [cell texels]
//! ```
//!
//! `--sprite-from-image` makes a painted picture (a bush, a rock drawn for an isometric
//! map) into sprites a map can use like baked ones: one cell shown at every turn. `W,H`
//! is the size the picture covers on the map and `X,Y` where its top-left corner lies
//! from the middle of the tile it stands on, both in pixels of a tile 64 pixels wide
//! (a 2:1 diamond, 64 x 32), so the picture keeps the size and place it was painted for
//! whatever its own resolution; the middle of the tile is where the prop stands. It
//! writes the description to `out.toml` and the atlas beside it as `out.webp`.
//!
//! glTF models are read too (static meshes and their base color textures; a WebP beside
//! a texture is preferred, as for FBX), since some ship their texture mapping only there;
//! `--only` keeps the meshes under nodes whose names contain NODE (one tree of a row).
//!
//! The options change the model's textures before baking, each texture whose file name
//! contains NAME: `--hide` makes it transparent, so its parts are cut away (a tree's
//! leaves, for a bare tree); `--saturation` and `--tint` change its colors in linear
//! light, as a map's ground layers do (saturation first). One model so gives several
//! looks of the same shape and size: a tree in leaf, in autumn, under snow, dead.
//! `--scale` and `--stretch` are written into the description: the sprites are drawn
//! that many times the model's size, and that many times taller, so looks made from
//! different models match (a fir, a bush, a rock drawn as a spike). `--texture` gives a
//! material (by name) a color texture (relative to the model's folder) when the file
//! links it to none although its meshes are mapped for one.
//!
//! `--bake-sprites` loads a model with its textures, as the game would, and bakes it into
//! one sprite per turn, lit and framed exactly as a map's sprites (see
//! `game::world::scenery::bake_sprites`), on a GPU without a window. It writes the
//! description to `out.toml` and the atlas beside it as `out.webp` (lossless,
//! premultiplied RGBA). For models too heavy to ship or to load while a map opens: a map
//! then names the description as a kind's `baked` sprites.

use std::path::Path;
use std::time::Instant;

use anyhow::{Context as _, bail};

use glam::{Mat4, Quat, Vec3};

use crate::engine::assets::{self, RgbaImage};
use crate::engine::model::fbx::{self, LoadOptions};
use crate::engine::model::{
    Joint, MeshPart, ModelTexture, NodeTransform, SkeletonNode, SkinnedModel, SkinnedVertex,
};
use crate::engine::render::scene_renderer::{DEPTH_FORMAT, PREFERRED_SAMPLES, SceneRenderer};
use crate::game::world::scenery::{BakedSprites, METERS_PER_TILE, adjust_color, bake_sprites};

/// Texels per sprite cell unless the command line says otherwise.
const DEFAULT_CELL: u32 = 512;
/// The same for a picture's single cell: a tile-wide picture gets about one texel per
/// screen pixel at half the map's closest zoom at 1920x1080 (see `MAX_ZOOM` in
/// src/game/world/screen.rs), half a texel at the closest.
const DEFAULT_PICTURE_CELL: u32 = 512;
/// Pixels across a map tile in the measures `--sprite-from-image` takes.
const PICTURE_TILE_WIDTH: f32 = 64.0;
/// The atlas's format: sRGB, red first, as WebP stores it.
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

/// Runs the tool the command line names, if it names one.
pub fn run_from_args() -> Option<anyhow::Result<()>> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("--bake-sprites") => Some(bake(&args[1..])),
        Some("--sprite-from-image") => Some(sprite_from_image(&args[1..])),
        _ => None,
    }
}

/// A change to the textures whose file names contain `name`.
#[derive(Debug, Clone, PartialEq)]
enum Change {
    Hide,
    Saturation(f32),
    Tint([f32; 3]),
}

/// The options after the positional arguments (see the module).
struct Options {
    /// Texture name parts and their changes, in order.
    changes: Vec<(String, Change)>,
    scale: f32,
    stretch: f32,
    /// Material names and the textures to give them.
    textures: Vec<(String, String)>,
    /// Only the meshes under nodes whose names contain this (glTF).
    only: Option<String>,
}

/// The options after the positional arguments (see the module).
fn parse_changes(args: &[String]) -> anyhow::Result<Options> {
    let mut changes = Vec::new();
    let (mut scale, mut stretch) = (1.0, 1.0);
    let mut textures = Vec::new();
    let mut only = None;
    let mut args = args.iter();
    while let Some(flag) = args.next() {
        let value = args
            .next()
            .with_context(|| format!("{flag} needs a value"))?;
        let change = match flag.as_str() {
            "--scale" => {
                scale = value.parse().context("--scale")?;
                continue;
            }
            "--stretch" => {
                stretch = value.parse().context("--stretch")?;
                continue;
            }
            "--only" => {
                only = Some(value.clone());
                continue;
            }
            "--texture" => {
                let (material, file) = value
                    .split_once('=')
                    .with_context(|| format!("--texture {value}: expected MATERIAL=FILE"))?;
                textures.push((material.to_string(), file.to_string()));
                continue;
            }
            "--hide" => (value.clone(), Change::Hide),
            "--saturation" | "--tint" => {
                let (name, numbers) = value
                    .split_once('=')
                    .with_context(|| format!("{flag} {value}: expected NAME=..."))?;
                let numbers: Vec<f32> = numbers
                    .split(',')
                    .map(|n| n.trim().parse::<f32>())
                    .collect::<Result<_, _>>()
                    .with_context(|| format!("{flag} {value}: numbers"))?;
                let change = match (flag.as_str(), numbers.as_slice()) {
                    ("--saturation", &[s]) => Change::Saturation(s),
                    ("--tint", &[r, g, b]) => Change::Tint([r, g, b]),
                    _ => bail!("{flag} {value}: wrong count of numbers"),
                };
                (name.to_string(), change)
            }
            other => bail!("unknown option {other}"),
        };
        changes.push(change);
    }
    Ok(Options {
        changes,
        scale,
        stretch,
        textures,
        only,
    })
}

/// `model` with `changes` applied to its textures.
fn change_textures(
    model: SkinnedModel,
    changes: &[(String, Change)],
) -> anyhow::Result<SkinnedModel> {
    if changes.is_empty() {
        return Ok(model);
    }
    let mut textures = model.textures().to_vec();
    for (name, change) in changes {
        let mut matched = false;
        for texture in textures
            .iter_mut()
            .filter(|texture| texture.key.contains(name.as_str()))
        {
            matched = true;
            match change {
                Change::Hide => {
                    texture.image =
                        RgbaImage::solid(texture.image.width, texture.image.height, [0; 4]);
                }
                Change::Saturation(s) => adjust_color(&mut texture.image, *s, [1.0; 3]),
                Change::Tint(tint) => adjust_color(&mut texture.image, 1.0, *tint),
            }
        }
        if !matched {
            bail!("no texture's name contains {name:?}");
        }
        tracing::info!(name, ?change, "textures changed");
    }
    let parts = model.parts().to_vec();
    model
        .with_textures(textures, parts)
        .map_err(anyhow::Error::msg)
}

fn bake(args: &[String]) -> anyhow::Result<()> {
    let [model_path, out, rest @ ..] = args else {
        bail!("usage: --bake-sprites <model.fbx> <out.toml> [cell texels] [options]");
    };
    let (cell, options) = match rest.first() {
        Some(text) if !text.starts_with("--") => (text.parse().context("cell texels")?, &rest[1..]),
        _ => (DEFAULT_CELL, rest),
    };
    let Options {
        changes,
        scale,
        stretch,
        textures,
        only,
    } = parse_changes(options)?;
    let started = Instant::now();
    let material_textures: Vec<(&str, &str)> = textures
        .iter()
        .map(|(material, file)| (material.as_str(), file.as_str()))
        .collect();
    let path = Path::new(model_path);
    let gltf = path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| matches!(extension.to_ascii_lowercase().as_str(), "gltf" | "glb"));
    let model = if gltf {
        load_gltf(path, only.as_deref())?
    } else {
        if only.is_some() {
            bail!("--only works on glTF models");
        }
        fbx::load_with(
            path,
            LoadOptions {
                material_textures: &material_textures,
                ..LoadOptions::default()
            },
        )?
    };
    let model = change_textures(model, &changes)?;
    tracing::info!(
        triangles = model.indices().len() / 3,
        vertices = model.vertices().len(),
        seconds = started.elapsed().as_secs_f32(),
        "model loaded"
    );

    let instance =
        wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
        power_preference: wgpu::PowerPreference::HighPerformance,
        ..Default::default()
    }))
    .context("no GPU adapter")?;
    tracing::info!(adapter = %adapter.get_info().name, "GPU adapter selected");
    // As much as the adapter allows: heavy models need large vertex buffers.
    let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        label: Some("bake device"),
        required_features: wgpu::Features::empty(),
        required_limits: adapter.limits(),
        ..Default::default()
    }))
    .context("no GPU device")?;
    let multisampled = [FORMAT, DEPTH_FORMAT].iter().all(|&format| {
        let flags = adapter.get_texture_format_features(format).flags;
        flags.sample_count_supported(PREFERRED_SAMPLES)
            && (format.is_depth_stencil_format()
                || flags.contains(wgpu::TextureFormatFeatureFlags::MULTISAMPLE_RESOLVE))
    });
    let samples = if multisampled { PREFERRED_SAMPLES } else { 1 };

    let mut scene = SceneRenderer::new(&device, &queue, FORMAT, samples);
    let id = scene.create_static_model(&device, &queue, &model);
    let (atlas, mut baked) =
        bake_sprites(&model, id, cell, &device, &queue, &mut scene).map_err(anyhow::Error::msg)?;
    baked.scale = scale;
    baked.stretch = stretch;

    let image_path = write_sprites(Path::new(out), &atlas, &mut baked)?;
    tracing::info!(
        atlas = %image_path.display(),
        size = baked.size,
        half = baked.half,
        center_y = baked.center_y,
        seconds = started.elapsed().as_secs_f32(),
        "sprites baked"
    );
    Ok(())
}

/// The triangles of one material while a glTF model is read.
#[derive(Default)]
struct MaterialTriangles {
    vertices: Vec<SkinnedVertex>,
    indices: Vec<u32>,
}

/// A glTF model's static meshes as one model, in its scene's frame (Y up, meters, front
/// +Z, as the game's models): each mesh placed by its nodes, only those under nodes whose
/// names contain `only` if given. Materials keep their base color factor and texture.
fn load_gltf(path: &Path, only: Option<&str>) -> anyhow::Result<SkinnedModel> {
    let gltf = gltf::Gltf::open(path).with_context(|| path.display().to_string())?;
    let dir = path.parent().unwrap_or(Path::new("."));
    let buffers = gltf::import_buffers(&gltf.document, Some(dir), gltf.blob.clone())
        .context("glTF buffers")?;
    let materials = gltf.document.materials().len();
    // One group per material, and one for primitives without.
    let mut groups: Vec<MaterialTriangles> = (0..=materials)
        .map(|_| MaterialTriangles::default())
        .collect();
    let mut stack: Vec<(gltf::Node<'_>, Mat4, bool)> = gltf
        .document
        .scenes()
        .flat_map(|scene| scene.nodes())
        .map(|node| (node, Mat4::IDENTITY, false))
        .collect();
    while let Some((node, parent, kept)) = stack.pop() {
        let world = parent * Mat4::from_cols_array_2d(&node.transform().matrix());
        let kept =
            kept || only.is_none_or(|part| node.name().is_some_and(|name| name.contains(part)));
        if kept && let Some(mesh) = node.mesh() {
            let normal_matrix = glam::Mat3::from_mat4(world).inverse().transpose();
            for primitive in mesh.primitives() {
                if primitive.mode() != gltf::mesh::Mode::Triangles {
                    continue;
                }
                let reader = primitive.reader(|buffer| Some(&buffers[buffer.index()]));
                let Some(positions) = reader.read_positions() else {
                    continue;
                };
                let positions: Vec<[f32; 3]> = positions.collect();
                let normals: Vec<[f32; 3]> = reader
                    .read_normals()
                    .map_or_else(|| vec![[0.0, 1.0, 0.0]; positions.len()], Iterator::collect);
                let uvs: Vec<[f32; 2]> = reader.read_tex_coords(0).map_or_else(
                    || vec![[0.0; 2]; positions.len()],
                    |uvs| uvs.into_f32().collect(),
                );
                let material = primitive.material();
                let factor = material.pbr_metallic_roughness().base_color_factor();
                let textured = material
                    .pbr_metallic_roughness()
                    .base_color_texture()
                    .is_some();
                let group = &mut groups[material.index().unwrap_or(materials)];
                let base = group.vertices.len() as u32;
                for ((position, normal), uv) in positions.iter().zip(&normals).zip(&uvs) {
                    group.vertices.push(SkinnedVertex {
                        position: world.transform_point3(Vec3::from(*position)).to_array(),
                        normal: (normal_matrix * Vec3::from(*normal))
                            .normalize_or(Vec3::Y)
                            .to_array(),
                        color: [factor[0], factor[1], factor[2]],
                        uv: *uv,
                        texture_weight: if textured { 1.0 } else { 0.0 },
                        joints: [0; 4],
                        weights: [1.0, 0.0, 0.0, 0.0],
                    });
                }
                match reader.read_indices() {
                    Some(indices) => group.indices.extend(indices.into_u32().map(|i| base + i)),
                    None => group.indices.extend(base..base + positions.len() as u32),
                }
            }
        }
        for child in node.children() {
            stack.push((child, world, kept));
        }
    }

    // The groups one after another, each a part with its texture.
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let mut textures: Vec<ModelTexture> = Vec::new();
    let mut parts = Vec::new();
    for (index, group) in groups.into_iter().enumerate() {
        if group.indices.is_empty() {
            continue;
        }
        let file = match gltf
            .document
            .materials()
            .nth(index)
            .and_then(|material| material.pbr_metallic_roughness().base_color_texture())
            .map(|info| info.texture().source().source())
        {
            Some(gltf::image::Source::Uri { uri, .. }) => Some(dir.join(uri)),
            Some(gltf::image::Source::View { .. }) => bail!("embedded glTF images are not read"),
            None => None,
        };
        let texture = match file {
            Some(file) => {
                let found = [file.with_extension("webp"), file.clone()]
                    .into_iter()
                    .find(|path| path.is_file())
                    .with_context(|| format!("{}: texture not found", file.display()))?;
                let key = found.display().to_string();
                match textures.iter().position(|texture| texture.key == key) {
                    Some(slot) => Some(slot),
                    None => {
                        let image: RgbaImage = assets::load_rgba(&found)?;
                        textures.push(ModelTexture { key, image });
                        Some(textures.len() - 1)
                    }
                }
            }
            None => None,
        };
        let base = vertices.len() as u32;
        let start = indices.len() as u32;
        indices.extend(group.indices.iter().map(|i| base + i));
        vertices.extend(group.vertices);
        parts.push(MeshPart {
            indices: start..indices.len() as u32,
            texture,
        });
    }
    if indices.is_empty() {
        bail!("{}: no triangles (with --only {only:?})", path.display());
    }
    let root = SkeletonNode {
        name: "root".into(),
        parent: None,
        rest: NodeTransform {
            translation: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            scale: Vec3::ONE,
        },
        ignore_parent_scale: false,
    };
    let joint = Joint {
        node: 0,
        inverse_bind: Mat4::IDENTITY,
    };
    SkinnedModel::new(vertices, indices, vec![root], vec![joint], Vec::new())
        .and_then(|model| model.with_textures(textures, parts))
        .map_err(anyhow::Error::msg)
}

/// Writes `atlas` beside `out` as a lossless WebP of the same name, and `baked`, naming
/// it, to `out`. The atlas's path.
fn write_sprites(
    out: &Path,
    atlas: &RgbaImage,
    baked: &mut BakedSprites,
) -> anyhow::Result<std::path::PathBuf> {
    let image_path = out.with_extension("webp");
    baked.atlas = image_path
        .file_name()
        .and_then(|name| name.to_str())
        .context("the output needs a file name")?
        .to_string();
    if let Some(folder) = out.parent() {
        std::fs::create_dir_all(folder)?;
    }
    let file = std::io::BufWriter::new(std::fs::File::create(&image_path)?);
    image::codecs::webp::WebPEncoder::new_lossless(file).encode(
        &atlas.pixels,
        atlas.width,
        atlas.height,
        image::ExtendedColorType::Rgba8,
    )?;
    std::fs::write(out, baked.to_toml())?;
    Ok(image_path)
}

/// `--sprite-from-image <image> <out.toml> <W,H> <X,Y> [cell texels]` (see the module).
fn sprite_from_image(args: &[String]) -> anyhow::Result<()> {
    let [image_path, out, canvas, offset, rest @ ..] = args else {
        bail!("usage: --sprite-from-image <image> <out.toml> <W,H> <X,Y> [cell texels]");
    };
    let cell = match rest {
        [] => DEFAULT_PICTURE_CELL,
        [cell] => cell.parse().context("cell texels")?,
        _ => bail!("too many arguments"),
    };
    let image = assets::load_rgba(Path::new(image_path))?;
    let (atlas, mut baked) = picture_sprite(&image, pair(canvas)?, pair(offset)?, cell)?;
    let atlas_path = write_sprites(Path::new(out), &atlas, &mut baked)?;
    tracing::info!(
        atlas = %atlas_path.display(),
        half = baked.half,
        center_y = baked.center_y,
        "picture made into sprites"
    );
    Ok(())
}

/// "A,B" as two numbers.
fn pair(text: &str) -> anyhow::Result<[f32; 2]> {
    let numbers: Vec<f32> = text
        .split(',')
        .map(|part| part.trim().parse::<f32>())
        .collect::<Result<_, _>>()
        .with_context(|| format!("{text:?}: two numbers, as 49,41"))?;
    match numbers[..] {
        [a, b] if a.is_finite() && b.is_finite() => Ok([a, b]),
        _ => bail!("{text:?}: two numbers, as 49,41"),
    }
}

/// `image` (straight alpha, sRGB) as a one-cell sprite atlas of `cell` texels and its
/// description: the picture covers `canvas` (tile pixels, see the module) with its
/// top-left corner `offset` from the point it stands on, which becomes the sprite's
/// base, in the middle of its cell across. The cell is square around the picture, so
/// part of it may stay empty. Colors are premultiplied in linear light and stored sRGB,
/// as baked sprites are.
fn picture_sprite(
    image: &RgbaImage,
    canvas: [f32; 2],
    offset: [f32; 2],
    cell: u32,
) -> anyhow::Result<(RgbaImage, BakedSprites)> {
    let [width, height] = canvas;
    if !(width > 0.0 && height > 0.0 && cell >= 8 && image.width > 0 && image.height > 0) {
        bail!("a picture needs a size, and a cell of at least 8 texels");
    }
    // In tile pixels, y down: the base's place in the picture, and how far the picture
    // reaches from it.
    let base = [-offset[0], -offset[1]];
    let (above, below) = (base[1], height - base[1]);
    // The cell's middle, above the base, and its half side (a texel's margin around).
    let middle = (above - below) / 2.0;
    let half = base[0].max(width - base[0]).max((above + below) / 2.0) * (1.0 + 2.0 / cell as f32);
    let texels = cell as f32 / (2.0 * half);
    let (scaled_width, scaled_height) = (
        ((width * texels).round() as u32).max(1),
        ((height * texels).round() as u32).max(1),
    );

    // Premultiplied linear color, scaled as such (straight alpha would bleed the color
    // of transparent texels into the edges).
    let decode: [f32; 256] = std::array::from_fn(|value| {
        let c = value as f32 / 255.0;
        if c <= 0.040_45 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    });
    let linear: Vec<f32> = image
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .flat_map(|pixel| {
            let alpha = f32::from(pixel[3]) / 255.0;
            [
                decode[usize::from(pixel[0])] * alpha,
                decode[usize::from(pixel[1])] * alpha,
                decode[usize::from(pixel[2])] * alpha,
                alpha,
            ]
        })
        .collect();
    let linear = image::ImageBuffer::<image::Rgba<f32>, Vec<f32>>::from_raw(
        image.width,
        image.height,
        linear,
    )
    .context("picture size")?;
    let scaled = image::imageops::resize(
        &linear,
        scaled_width,
        scaled_height,
        image::imageops::FilterType::Lanczos3,
    );

    // Into the cell: its middle is the picture's point `middle` above the base.
    let left = (cell as f32 / 2.0 - base[0] * texels).round() as i64;
    let top = (cell as f32 / 2.0 - (base[1] - middle) * texels).round() as i64;
    let encode = |c: f32| {
        let c = c.clamp(0.0, 1.0);
        let e = if c <= 0.003_130_8 {
            c * 12.92
        } else {
            1.055 * c.powf(1.0 / 2.4) - 0.055
        };
        (e * 255.0).round() as u8
    };
    let mut atlas = RgbaImage::solid(cell, cell, [0; 4]);
    for (x, y, pixel) in scaled.enumerate_pixels() {
        let (cx, cy) = (left + i64::from(x), top + i64::from(y));
        if cx < 0 || cy < 0 || cx >= i64::from(cell) || cy >= i64::from(cell) {
            continue;
        }
        let alpha = pixel[3].clamp(0.0, 1.0);
        let at = (cy as usize * cell as usize + cx as usize) * 4;
        atlas.pixels[at..at + 4].copy_from_slice(&[
            encode(pixel[0].min(alpha)),
            encode(pixel[1].min(alpha)),
            encode(pixel[2].min(alpha)),
            (alpha * 255.0).round() as u8,
        ]);
    }

    // Model meters per tile pixel: a tile's diamond is its diagonal across the screen.
    let meters = METERS_PER_TILE * std::f32::consts::SQRT_2 / PICTURE_TILE_WIDTH;
    let baked = BakedSprites {
        version: 1,
        atlas: String::new(),
        size: cell,
        columns: 1,
        turns: 1,
        half: half * meters,
        center_y: middle * meters,
        scale: 1.0,
        stretch: 1.0,
    };
    Ok((atlas, baked))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A picture keeps its size and place on the map, its base the point it was
    /// painted to stand on, whatever its resolution.
    #[test]
    fn pictures_keep_their_size_and_base_whatever_their_resolution() {
        // 40 x 20 tile pixels, painted at 4 texels each: opaque left half, clear right.
        let mut image = RgbaImage::solid(160, 80, [0; 4]);
        for y in 0..80 {
            for x in 0..80 {
                let at = (y * 160 + x) * 4;
                image.pixels[at..at + 4].copy_from_slice(&[255, 255, 255, 255]);
            }
        }
        // Its top-left corner 20 left of and 15 above the base: the base is in the
        // middle across, 5 tile pixels above the bottom edge.
        let (atlas, baked) = picture_sprite(&image, [40.0, 20.0], [-20.0, -15.0], 64).unwrap();
        assert_eq!(
            (atlas.width, baked.size, baked.columns, baked.turns),
            (64, 64, 1, 1)
        );
        let meters = METERS_PER_TILE * std::f32::consts::SQRT_2 / PICTURE_TILE_WIDTH;
        // Half of the widest reach (20) and a texel's margin; the middle 5 above the base.
        assert!((baked.half - 20.0 * (1.0 + 2.0 / 64.0) * meters).abs() < 1e-4);
        assert!((baked.center_y - 5.0 * meters).abs() < 1e-4);
        assert!(BakedSprites::parse(&baked.to_toml()).is_ok());
        // The opaque half lies left of the cell's middle, the clear half right of it.
        let alpha = |x: u32, y: u32| atlas.pixels[((y * 64 + x) * 4 + 3) as usize];
        assert_eq!(alpha(20, 32), 255);
        assert_eq!(alpha(44, 32), 0);
        // Rows above and below the picture stay clear (it is twice as wide as tall).
        assert_eq!(alpha(20, 4), 0);
        assert_eq!(alpha(20, 60), 0);
        // Colors are premultiplied in linear light: no texel brighter there than its
        // alpha (stored sRGB, the byte itself may be larger).
        for pixel in atlas.pixels.as_chunks::<4>().0 {
            let stored = f32::from(pixel[0]) / 255.0;
            let linear = ((stored + 0.055) / 1.055).powf(2.4);
            assert!(
                linear <= f32::from(pixel[3]) / 255.0 + 1.0 / 255.0,
                "{pixel:?}"
            );
        }
        assert!(picture_sprite(&image, [0.0, 20.0], [0.0, 0.0], 64).is_err());
        assert!(pair("49,41").is_ok() && pair("49").is_err() && pair("a,b").is_err());
    }
}
