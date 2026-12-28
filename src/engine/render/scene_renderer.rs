//! The 3D layer: models drawn into an offscreen target that the UI composites as one
//! image (see `UiRenderer::create_view_texture`).
//!
//! Why offscreen: the 3D world needs a depth buffer and multisampling, and the UI passes
//! have neither. Drawing the world into its own target, cleared to transparent, gives a
//! premultiplied image that the UI places like any sprite, under the HUD and dialogs.
//!
//! Two kinds of draws share the target and its depth buffer:
//! - **figures**: skinned, animated models, one draw each, with their own block of a
//!   shared uniform buffer (matrices, light, joints) bound with a dynamic offset;
//! - **scenery**: static models (baked into their rest pose when uploaded, see
//!   [`SceneRenderer::create_static_model`]) drawn instanced: one draw per model and
//!   part for all its copies, each copy a matrix and a tint in an instance buffer. The
//!   scenery is lit in the same frame as the figures and fades to black at the map's
//!   edges.
//!
//! The ground is scenery too, drawn by its own pipeline when ground detail is set (see
//! [`GroundDetail`]): surfaces with depth (color, normal and height in texture arrays),
//! tiled in world space without visible repeats, mixed by weight maps over the map and
//! lit by the sun through their normals. Without detail it shows its painted texture.
//!
//! Each model has vertex and index buffers and, per part, the bind group of its texture
//! (mipmapped, sRGB). Textures are shared by key across models (every tree uses the same
//! bark), and parts without one use a 1x1 white texture.
//!
//! The target starts at 1x1 and then matches the surface size (reallocated only when
//! that changes), so a frame without models costs no full-screen buffers. Uniform and
//! instance buffers grow when a frame needs more and are reused after.

use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use bytemuck::{Pod, Zeroable};
use glam::{Mat2, Mat4, Vec2, Vec3};
use wgpu::util::DeviceExt as _;

use super::FrameTarget;
use super::texture::{create_texture_array, create_texture_with_mips, mip_chain};
use crate::engine::assets::RgbaImage;
use crate::engine::model::{MAX_JOINTS, ModelTexture, SkinnedModel, SkinnedVertex};

pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Samples per pixel when the adapter supports it for the target formats; otherwise 1.
pub const PREFERRED_SAMPLES: u32 = 4;

/// Handle to a model uploaded with [`SceneRenderer::create_model`] or
/// [`SceneRenderer::create_static_model`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelId(usize);

#[cfg(test)]
impl ModelId {
    /// A handle for tests that draw nothing.
    pub fn for_test(slot: usize) -> Self {
        Self(slot)
    }
}

/// Lighting shared by every draw of a frame, in the lighting frame (+Z towards the
/// viewer) the draws' matrices lead to.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SceneLight {
    /// Towards the light; normalized when used.
    pub direction: Vec3,
    /// 0..1: how lit the side away from the light stays.
    pub ambient: f32,
    /// Strength of the rim light on silhouettes.
    pub rim: f32,
}

impl Default for SceneLight {
    fn default() -> Self {
        Self {
            direction: Vec3::new(-0.5, 0.7, 0.5),
            ambient: 0.35,
            rim: 0.08,
        }
    }
}

/// What a frame's view and light owe to its camera (see [`SceneView`] and [`SceneLight`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SceneCamera {
    pub clip_from_world: Mat4,
    pub light_from_world: Mat4,
    pub sight_slant: Vec2,
    pub light_direction: Vec3,
}

/// The camera and map the scenery is drawn for. World space: x and z across the map (one
/// unit per tile), +Y up.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SceneView {
    pub clip_from_world: Mat4,
    /// World → lighting frame (a rotation).
    pub light_from_world: Mat4,
    /// The map's size along x and z; zero for no edge fade.
    pub map_size: Vec2,
    /// World units over which scenery fades to black towards the map's edges.
    pub edge_fade: f32,
    /// The line of sight as a world (x, z) step per unit of height, towards the eye: the
    /// ground draws its square frame where the flat square shows along it (see
    /// [`GroundSquare`]); zero draws it straight down.
    pub sight_slant: Vec2,
    /// A square frame the ground draws over itself (the hovered tile); only the ground
    /// with detail draws it.
    pub ground_square: Option<GroundSquare>,
    /// A turning ring the ground draws over itself (under the selected figure); only the
    /// ground with detail draws it.
    pub ground_ring: Option<GroundRing>,
    /// Where the wind blows: a unit world (x, z) direction, for copies that sway (see
    /// [`PropInstance::swaying`]).
    pub wind: Vec2,
    /// Seconds the wind has blown, kept small by the caller (the shader's sines lose
    /// precision past some hours).
    pub wind_time: f32,
    /// Whether the tiles the sight map has not seen (see [`SceneRenderer::set_sight`])
    /// draw dark: the ground and the scenery on them.
    pub fog: bool,
    /// Whether the ground shows the tiles the sight map marks as within reach; only the
    /// ground with detail draws it.
    pub reach: bool,
}

impl Default for SceneView {
    fn default() -> Self {
        Self {
            clip_from_world: Mat4::IDENTITY,
            light_from_world: Mat4::IDENTITY,
            map_size: Vec2::ZERO,
            edge_fade: 0.0,
            sight_slant: Vec2::ZERO,
            ground_square: None,
            ground_ring: None,
            wind: Vec2::X,
            wind_time: 0.0,
            fog: false,
            reach: false,
        }
    }
}

/// A square frame over the ground, axis-aligned in world x and z: drawn where the flat
/// square at `height` shows (carried along [`SceneView::sight_slant`]), over whatever
/// ground lies there, so it keeps its shape on any slope.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GroundSquare {
    /// World (x, z) of its corner with the smallest coordinates.
    pub corner: Vec2,
    /// World height of its plane.
    pub height: f32,
    /// Side, world units.
    pub side: f32,
    /// Width of its lines, world units.
    pub width: f32,
    /// Linear color, shown unlit.
    pub color: [f32; 3],
}

/// A round emblem painted on the ground straight below a point (so it follows the
/// slopes): a band of runes between gold rims, points outwards and inwards, the outer
/// parts turned by `angle` and the inner points the other way (see
/// `shaders/ground.wgsl`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GroundRing {
    /// World (x, z) of its middle.
    pub center: Vec2,
    /// Outer radius, world units.
    pub radius: f32,
    /// Turn, radians.
    pub angle: f32,
    /// Linear color of its gold, shown unlit.
    pub color: [f32; 3],
}

/// One placed copy of a static model.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct PropInstance {
    pub world_from_model: [[f32; 4]; 4],
    /// rgb: color multiplier; a: 0 lit, 1 shown in its own colors (ground art that
    /// already has its light painted in).
    pub tint: [f32; 4],
    /// The wind's hold on it (see [`Self::swaying`]): x, how far its top moves (world
    /// units, 0: still); y, its phase (radians); z, 1 / its top's height (model units); w,
    /// 1 when it bends blade by blade (see [`Self::by_blades`]).
    pub sway: [f32; 4],
}

impl PropInstance {
    pub fn new(world_from_model: Mat4, tint: [f32; 4]) -> Self {
        Self {
            world_from_model: world_from_model.to_cols_array_2d(),
            tint,
            sway: [0.0; 4],
        }
    }

    /// The copy bends in the wind (`shaders/props.wgsl`): its top, `top` model units up
    /// (the model standing on its origin), moves up to about `reach` world units, its
    /// base stays put; `phase` (radians) sets it apart from its neighbours.
    pub fn swaying(mut self, reach: f32, phase: f32, top: f32) -> Self {
        if reach > 0.0 && top > 1e-6 {
            self.sway = [reach, phase, 1.0 / top, 0.0];
        }
        self
    }

    /// A swaying copy bends like grass: each of its blades about its own root, where a
    /// bush moves as one crown. Its model has to know its strands (see
    /// [`SceneRenderer::create_plant_model`]).
    pub fn by_blades(mut self) -> Self {
        self.sway[3] = 1.0;
        self
    }
}

#[derive(Debug, Clone, PartialEq)]
struct SceneDraw {
    model: ModelId,
    clip_from_model: Mat4,
    light_from_model: Mat4,
    /// Into [`SceneFrame::joints`].
    joints: Range<usize>,
}

#[derive(Debug, Clone, PartialEq)]
struct PropBatch {
    model: ModelId,
    /// Into [`SceneFrame::instances`].
    instances: Range<u32>,
    /// Drawn with the ground's detail.
    ground: bool,
}

/// Most surface layers the ground mixes: two RGBA weight maps of four.
pub const MAX_GROUND_LAYERS: usize = 8;

/// One surface of the ground.
#[derive(Debug, Clone, Copy)]
pub struct GroundLayer<'a> {
    /// Albedo, sRGB; alpha: how much of the color shines by itself where the layer has a
    /// `glow` (lava).
    pub color: &'a RgbaImage,
    /// Tangent-space normal, OpenGL convention (green up the image), its x and y stored
    /// 0.5·n + 0.5; blue: how much of the surface is grass or snow, which `blades` sharpen and `grain` does
    /// not; alpha: the height, 0 the surface's lowest place and 1 its highest (what sticks out
    /// wins where layers meet).
    pub normal: &'a RgbaImage,
    /// World units one repeat covers.
    pub size: f32,
    /// World units from its lowest place to its highest; 0: flat as a picture.
    pub depth: f32,
    /// How far tiling may turn it: 1 any way, 0 not at all (surfaces with a direction).
    pub turn: f32,
    /// How strongly it shines where its color's alpha says so (0: not at all).
    pub glow: f32,
    /// How much snow the wind blows over it, and how much mist lies on it (0..1).
    pub drift: f32,
    pub mist: f32,
    /// World units one repeat of the fine blades covers on its grass (0: none), and how
    /// strongly the fine grain shows on the rest of it (0..1): see [`GroundDetail::fine`].
    pub blades: f32,
    pub grain: f32,
}

/// The ground's surfaces and where each of them lies (see `shaders/ground.wgsl`).
#[derive(Debug, Clone, Copy)]
pub struct GroundDetail<'a> {
    /// 1..=[`MAX_GROUND_LAYERS`] layers, every image the size of the first layer's color.
    pub layers: &'a [GroundLayer<'a>],
    /// Textures that sharpen the layers seen from close by, blades of grass and grain, the
    /// size of the layers' images. Red: half how light it is against its surroundings;
    /// green, blue: the normal's x and y as in [`GroundLayer::normal`].
    pub fine: Option<[&'a RgbaImage; 2]>,
    /// Linear weights over the map (texel (0, 0) at its north-west corner): layers 0..4
    /// in the first image's r, g, b, a, layers 4..8 in the second's (the same size).
    /// Where they sum to zero (water) the ground shows its own painted texture.
    pub weights: [&'a RgbaImage; 2],
    /// Red: a brightness multiplier over the ground's own texture area (contact
    /// shadows), mapped like that texture.
    pub shade: &'a RgbaImage,
    /// Multiplies the lit surfaces' colors.
    pub brightness: f32,
    /// Scales the slopes of the normal maps (1: as they are).
    pub relief: f32,
}

/// Group 2 of the ground pipeline's uniforms; mirrors `Detail` in `shaders/ground.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct DetailUniforms {
    /// x: layer count; y: brightness; z: relief; w: 1 with fine textures.
    params: [f32; 4],
    /// Each layer's size, depth, turn and glow.
    layers: [[f32; 4]; MAX_GROUND_LAYERS],
    /// Each layer's drift and mist, four layers per entry.
    drifts: [[f32; 4]; 2],
    mists: [[f32; 4]; 2],
    /// Each layer's blades and grain; z, w: unused.
    fines: [[f32; 4]; MAX_GROUND_LAYERS],
}

impl DetailUniforms {
    fn new(detail: &GroundDetail<'_>) -> Self {
        let mut uniforms = Self {
            params: [
                detail.layers.len().min(MAX_GROUND_LAYERS) as f32,
                detail.brightness.max(0.0),
                detail.relief.max(0.0),
                f32::from(u8::from(detail.fine.is_some())),
            ],
            layers: [[1.0, 0.0, 0.0, 0.0]; MAX_GROUND_LAYERS],
            drifts: [[0.0; 4]; 2],
            mists: [[0.0; 4]; 2],
            fines: [[0.0; 4]; MAX_GROUND_LAYERS],
        };
        for (index, layer) in detail.layers.iter().take(MAX_GROUND_LAYERS).enumerate() {
            uniforms.layers[index] = [
                layer.size.max(1e-3),
                layer.depth.max(0.0),
                layer.turn.clamp(0.0, 1.0),
                layer.glow.max(0.0),
            ];
            uniforms.drifts[index / 4][index % 4] = layer.drift.clamp(0.0, 1.0);
            uniforms.mists[index / 4][index % 4] = layer.mist.clamp(0.0, 1.0);
            uniforms.fines[index] = [layer.blades.max(0.0), layer.grain.clamp(0.0, 1.0), 0.0, 0.0];
        }
        uniforms
    }
}

/// Why `detail` cannot be uploaded, if it cannot.
fn check_ground_detail(detail: &GroundDetail<'_>) -> Result<(), String> {
    let Some(first) = detail.layers.first() else {
        return Err("no ground layers".into());
    };
    if detail.layers.len() > MAX_GROUND_LAYERS {
        return Err(format!(
            "{} ground layers, at most {MAX_GROUND_LAYERS}",
            detail.layers.len()
        ));
    }
    let side = (first.color.width, first.color.height);
    for (index, layer) in detail.layers.iter().enumerate() {
        for image in [layer.color, layer.normal] {
            if (image.width, image.height) != side {
                return Err(format!(
                    "ground layer {index} is {}x{}, the first {}x{}",
                    image.width, image.height, side.0, side.1
                ));
            }
        }
    }
    for image in detail.fine.into_iter().flatten() {
        if (image.width, image.height) != side {
            return Err(format!(
                "a fine ground texture is {}x{}, the layers {}x{}",
                image.width, image.height, side.0, side.1
            ));
        }
    }
    let [low, high] = detail.weights;
    if (low.width, low.height) != (high.width, high.height) {
        return Err("the two ground weight maps differ in size".into());
    }
    Ok(())
}

/// Everything the 3D layer draws in one frame. Reused between frames.
#[derive(Debug, Default)]
pub struct SceneFrame {
    pub light: SceneLight,
    pub view: SceneView,
    /// Where a camera that zooms or turns is coming to rest, if known: the ground is
    /// drawn for it beforehand, so that it is sharp once there.
    pub heading: Option<SceneCamera>,
    draws: Vec<SceneDraw>,
    joints: Vec<Mat4>,
    batches: Vec<PropBatch>,
    instances: Vec<PropInstance>,
}

impl SceneFrame {
    pub fn clear(&mut self) {
        self.draws.clear();
        self.joints.clear();
        self.batches.clear();
        self.instances.clear();
        self.light = SceneLight::default();
        self.view = SceneView::default();
        self.heading = None;
    }

    pub fn is_empty(&self) -> bool {
        self.draws.is_empty() && self.batches.is_empty()
    }

    /// Queues a skinned `model` posed by `joints` (model space; at most [`MAX_JOINTS`]
    /// are used). `clip_from_model` places it on screen (clip space of the scene
    /// target); `light_from_model` turns its normals into the lighting frame.
    pub fn push(
        &mut self,
        model: ModelId,
        clip_from_model: Mat4,
        light_from_model: Mat4,
        joints: &[Mat4],
    ) {
        let start = self.joints.len();
        self.joints
            .extend_from_slice(&joints[..joints.len().min(MAX_JOINTS)]);
        self.draws.push(SceneDraw {
            model,
            clip_from_model,
            light_from_model,
            joints: start..self.joints.len(),
        });
    }

    /// Queues copies of a static model (one uploaded with
    /// [`SceneRenderer::create_static_model`]), drawn with [`Self::view`].
    pub fn push_props(
        &mut self,
        model: ModelId,
        instances: impl IntoIterator<Item = PropInstance>,
    ) {
        let start = self.instances.len() as u32;
        self.instances.extend(instances);
        let end = self.instances.len() as u32;
        if end == start {
            return;
        }
        match self.batches.last_mut() {
            Some(batch)
                if batch.model == model && batch.instances.end == start && !batch.ground =>
            {
                batch.instances.end = end;
            }
            _ => self.batches.push(PropBatch {
                model,
                instances: start..end,
                ground: false,
            }),
        }
    }

    /// Queues the ground (a static model) with the detail set by
    /// [`SceneRenderer::set_ground_detail`]; without detail it is drawn like scenery.
    pub fn push_ground(&mut self, model: ModelId, instance: PropInstance) {
        let start = self.instances.len() as u32;
        self.instances.push(instance);
        self.batches.push(PropBatch {
            model,
            instances: start..start + 1,
            ground: true,
        });
    }
}

/// One figure draw's uniform block; mirrors `Draw` in `shaders/skinned.wgsl` (no
/// implicit padding: every member is a multiple of 16 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct DrawUniforms {
    clip_from_model: [[f32; 4]; 4],
    light_from_model: [[f32; 4]; 4],
    light: [f32; 4],
    surface: [f32; 4],
    joints: [[[f32; 4]; 4]; MAX_JOINTS],
}

impl DrawUniforms {
    fn new(draw: &SceneDraw, light: &SceneLight, joints: &[Mat4]) -> Self {
        let mut uniforms = Self {
            clip_from_model: draw.clip_from_model.to_cols_array_2d(),
            light_from_model: draw.light_from_model.to_cols_array_2d(),
            light: light_vector(light),
            // No per-draw color change yet: white keeps the materials' colors.
            surface: [1.0, 1.0, 1.0, light.rim],
            joints: [Mat4::IDENTITY.to_cols_array_2d(); MAX_JOINTS],
        };
        for (slot, joint) in uniforms.joints.iter_mut().zip(joints) {
            *slot = joint.to_cols_array_2d();
        }
        uniforms
    }
}

/// The scenery's per-frame uniforms; mirrors `Frame` in `shaders/props.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
struct PropsUniforms {
    clip_from_world: [[f32; 4]; 4],
    light_from_world: [[f32; 4]; 4],
    light: [f32; 4],
    surface: [f32; 4],
    map: [f32; 4],
    /// The ground square: corner x, z, side, line width; and its color, a 1 when shown.
    square: [f32; 4],
    square_color: [f32; 4],
    /// The sight slant (x, z), the ground square's height, a 1 to show the reach.
    sight: [f32; 4],
    /// The wind's direction (x, z), its time (seconds), unused.
    wind: [f32; 4],
    /// The ground ring: middle x, z, radius, angle; and its color, a 1 when shown.
    ring: [f32; 4],
    ring_color: [f32; 4],
}

impl PropsUniforms {
    fn new(view: &SceneView, light: &SceneLight) -> Self {
        Self {
            clip_from_world: view.clip_from_world.to_cols_array_2d(),
            light_from_world: view.light_from_world.to_cols_array_2d(),
            light: light_vector(light),
            surface: [1.0, 1.0, 1.0, light.rim],
            map: [
                view.map_size.x,
                view.map_size.y,
                view.edge_fade,
                if view.fog { 1.0 } else { 0.0 },
            ],
            square: view.ground_square.map_or([0.0; 4], |square| {
                [square.corner.x, square.corner.y, square.side, square.width]
            }),
            square_color: view.ground_square.map_or([0.0; 4], |square| {
                let [r, g, b] = square.color;
                [r, g, b, 1.0]
            }),
            sight: [
                view.sight_slant.x,
                view.sight_slant.y,
                view.ground_square.map_or(0.0, |square| square.height),
                if view.reach { 1.0 } else { 0.0 },
            ],
            wind: [view.wind.x, view.wind.y, view.wind_time, 0.0],
            ring: view.ground_ring.map_or([0.0; 4], |ring| {
                [ring.center.x, ring.center.y, ring.radius, ring.angle]
            }),
            ring_color: view.ground_ring.map_or([0.0; 4], |ring| {
                let [r, g, b] = ring.color;
                [r, g, b, 1.0]
            }),
        }
    }
}

/// What the ground's cache shows (see `shaders/ground.wgsl`, Cache): while a frame's
/// key equals the cache's, drawing the ground again would draw the same picture.
#[derive(Debug, Clone, PartialEq)]
struct GroundKey {
    /// The frame's uniforms without what the cover draws over the cache each frame.
    uniforms: PropsUniforms,
    /// The ground's batches: each model and its copies.
    ground: Vec<(ModelId, Vec<PropInstance>)>,
    /// [`SceneRenderer::ground_changes`] as the frame is drawn.
    changes: u64,
}

impl GroundKey {
    fn new(frame: &SceneFrame, changes: u64) -> Self {
        Self::seen(frame, &frame.view, &frame.light, changes)
    }

    /// The ground of `frame`, but by `view` and `light`.
    fn seen(frame: &SceneFrame, view: &SceneView, light: &SceneLight, changes: u64) -> Self {
        let mut uniforms = PropsUniforms::new(view, light);
        uniforms.square = [0.0; 4];
        uniforms.square_color = [0.0; 4];
        uniforms.sight[2] = 0.0;
        uniforms.sight[3] = 0.0;
        uniforms.wind = [0.0; 4];
        uniforms.ring = [0.0; 4];
        uniforms.ring_color = [0.0; 4];
        let ground = frame
            .batches
            .iter()
            .filter(|batch| batch.ground)
            .map(|batch| {
                let copies = frame
                    .instances
                    .get(batch.instances.start as usize..batch.instances.end as usize)
                    .unwrap_or_default();
                (batch.model, copies.to_vec())
            })
            .collect();
        Self {
            uniforms,
            ground,
            changes,
        }
    }
}

impl GroundKey {
    /// The ground of `frame` as the camera it is heading for will see it.
    fn heading(frame: &SceneFrame, changes: u64) -> Option<Self> {
        let camera = frame.heading?;
        let view = SceneView {
            clip_from_world: camera.clip_from_world,
            light_from_world: camera.light_from_world,
            sight_slant: camera.sight_slant,
            ..frame.view
        };
        let light = SceneLight {
            direction: camera.light_direction,
            ..frame.light
        };
        Some(Self::seen(frame, &view, &light, changes))
    }

    /// How the picture moved since `old` was drawn if the camera only panned: by whole
    /// pixels (see `IsoCamera::view`), less than `size` (the cache's) each way. An
    /// orthographic camera's pan moves every point of the picture alike, so the old
    /// picture, moved, is the new one where it reaches.
    fn shift_since(&self, old: &GroundKey, size: [u32; 2]) -> Option<Shift> {
        if self.changes != old.changes || self.ground != old.ground {
            return None;
        }
        let (now, was) = (&self.uniforms, &old.uniforms);
        let mut same = *was;
        same.clip_from_world = now.clip_from_world;
        if same != *now {
            return None;
        }
        let close = |a: f32, b: f32| (a - b).abs() <= 1e-6 * a.abs().max(b.abs()).max(1.0);
        // Orthographic (w stays 1), turned and scaled alike: only the translation moved.
        let orthographic = |m: &[[f32; 4]; 4]| (0..3).all(|c| m[c][3] == 0.0) && m[3][3] == 1.0;
        if !orthographic(&now.clip_from_world) || !orthographic(&was.clip_from_world) {
            return None;
        }
        let turned_alike = (0..3).all(|column| {
            (0..3).all(|row| {
                close(
                    now.clip_from_world[column][row],
                    was.clip_from_world[column][row],
                )
            })
        });
        if !turned_alike {
            return None;
        }
        let moved = |row: usize| now.clip_from_world[3][row] - was.clip_from_world[3][row];
        // Clip x and y run -1..1 across the target, y up; pixels run down.
        let pixels = [
            moved(0) * size[0] as f32 / 2.0,
            -moved(1) * size[1] as f32 / 2.0,
        ];
        let whole = pixels.map(f32::round);
        let fits = (0..2).all(|axis| {
            (pixels[axis] - whole[axis]).abs() < 0.01 && whole[axis].abs() < size[axis] as f32
        });
        fits.then(|| Shift {
            pixels: whole.map(|pixels| pixels as i32),
        })
    }
}

impl GroundKey {
    /// How far out on the picture of `page` the edges of this frame's view lie: 1 when both
    /// show the same part of the ground, more where this one reaches past the picture's
    /// edges (2: as far again). Told at the ground's own height; `None` for a camera the
    /// ground cannot be told by.
    fn reach_on(&self, page: &GroundKey) -> Option<f32> {
        // Orthographic cameras: clip (x, y) from the ground's (x, z) at height 0.
        let ground = |m: &[[f32; 4]; 4]| {
            let across = Mat2::from_cols_array(&[m[0][0], m[0][1], m[2][0], m[2][1]]);
            (across, Vec2::new(m[3][0], m[3][1]))
        };
        let (now, now_at) = ground(&self.uniforms.clip_from_world);
        let (was, was_at) = ground(&page.uniforms.clip_from_world);
        if now.determinant().abs() < 1e-12 {
            return None;
        }
        let back = now.inverse();
        let reach = [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)]
            .into_iter()
            .map(|(x, y)| was * (back * (Vec2::new(x, y) - now_at)) + was_at)
            .fold(0.0, |far: f32, at| far.max(at.abs().max_element()));
        reach.is_finite().then_some(reach)
    }

    /// The same ground seen by a camera that shows `span` times as much of it each way.
    fn widened(&self, span: f32) -> GroundKey {
        let mut wide = self.clone();
        for column in &mut wide.uniforms.clip_from_world {
            column[0] /= span;
            column[1] /= span;
        }
        wide
    }

    /// Whether the picture of `page` shows all of this frame's view.
    fn covered_by(&self, page: &GroundKey) -> bool {
        self.reach_on(page).is_some_and(|reach| reach <= COVERED)
    }

    /// The ground to draw the next sharp picture of (see [`Redraw::Band`]) while the camera
    /// goes from this frame's to `heading`: a camera that zooms out will see all it does on
    /// its way, so it is drawn as seen from there. One that zooms in or turns sees more
    /// until it is there: enough of that to cover the view from the middle of the way on.
    fn next_towards(&self, heading: Option<&GroundKey>) -> GroundKey {
        let Some(heading) = heading else {
            return self.clone();
        };
        match self.reach_on(heading) {
            Some(reach) if reach <= COVERED => heading.clone(),
            Some(reach) => heading.widened(reach.sqrt().min(AROUND_SPAN)),
            None => self.clone(),
        }
    }

    /// How many pixels of the picture of `page` lie across one of this frame's (its
    /// sharpness: under 1 it blurs).
    fn pixels_of(&self, page: &GroundKey) -> f32 {
        let across = |m: &[[f32; 4]; 4]| Vec3::new(m[0][0], m[1][0], m[2][0]).length();
        let now = across(&self.uniforms.clip_from_world);
        across(&page.uniforms.clip_from_world) / now.max(f32::MIN_POSITIVE)
    }
}

/// A pan of the camera as the ground's cache sees it (see [`GroundKey::shift_since`]).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Shift {
    /// Whole pixels the picture moved right and down.
    pixels: [i32; 2],
}

impl Shift {
    /// The `shift.xy` of the uniform `page` of `shaders/ground.wgsl`.
    fn uniform(&self) -> [f32; 2] {
        self.pixels.map(|pixels| pixels as f32)
    }

    /// The parts of a `size` picture moved by this that the old picture does not reach
    /// (x, y, width, height; empty ones zero wide): the band of columns it moved away
    /// from, and the band of rows beside that band.
    fn exposed(&self, size: [u32; 2]) -> [[u32; 4]; 2] {
        let [width, height] = size;
        let [right, down] = self.pixels;
        let columns = right.unsigned_abs().min(width);
        let rows = down.unsigned_abs().min(height);
        let column_x = if right > 0 { 0 } else { width - columns };
        let row_y = if down > 0 { 0 } else { height - rows };
        let row_x = if right > 0 { columns } else { 0 };
        [
            [column_x, 0, columns, if columns > 0 { height } else { 0 }],
            [
                row_x,
                row_y,
                if rows > 0 { width - columns } else { 0 },
                rows,
            ],
        ]
    }
}

/// How the ground's cache follows a frame (see [`Shown::plan`]).
#[derive(Debug, Clone, Copy, PartialEq)]
enum Redraw {
    /// The sharp picture is the frame's ground, and the one around it is ready.
    Keep,
    /// The camera panned: the picture moves, and the ground is drawn where it does not
    /// reach.
    Shift(Shift),
    /// A picture is drawn a band of rows a frame (see [`band_rows`]) and shows once whole.
    /// While anything but a pan changes the view (a zoom, a turn, spreading lands) it is
    /// the next sharp one: the last stays meanwhile, laid on the ground where it was
    /// drawn, and beyond its edges the one around it shows.
    Band {
        /// At rest: it is the picture around the view.
        around: bool,
        /// Whatever was being drawn is given up.
        anew: bool,
    },
    /// The sharp picture is drawn whole at once: there is nothing to show meanwhile (the
    /// first frame, a jump).
    Full,
}

/// How many frames a picture takes: its cost spread so that no frame bears more than this
/// share of it.
const PAGE_BANDS: u32 = 6;

/// How many times as much ground as the view the picture around it shows each way, in as
/// many pixels.
const AROUND_SPAN: f32 = 2.0;

/// How far out (see [`GroundKey::reach_on`]) a view lies at most on a picture that shows all of
/// it: the camera stands on whole pixels, so that its edges may be told a pixel or two past
/// the picture's, where the picture's last pixels do.
const COVERED: f32 = 1.004;

/// How far out the view may lie on the picture around it before
/// that is drawn anew at rest; just drawn it is `1.0 / AROUND_SPAN`.
const AROUND_FITS: std::ops::RangeInclusive<f32> = 0.3..=0.7;

/// The sharp picture gives way to the one around it as the camera zooms out this many
/// times: about here that one is as sharp as the screen, and both would show their border.
const AROUND_TAKES_OVER: std::ops::Range<f32> = 1.4..1.9;

/// The rows of band `band` of a picture `height` rows tall (see [`Redraw::Band`]): the first
/// and how many.
fn band_rows(height: u32, band: u32) -> (u32, u32) {
    let rows = height.div_ceil(PAGE_BANDS);
    let first = (band * rows).min(height);
    (first, rows.min(height - first))
}

/// A picture being drawn band by band.
#[derive(Debug)]
struct Drawing {
    ground: GroundKey,
    /// The next band to draw.
    band: u32,
    around: bool,
}

/// What the pages of the ground's cache show.
#[derive(Debug, Default)]
struct Shown {
    /// The ground of the sharp picture; `None` until drawn.
    sharp: Option<GroundKey>,
    /// The ground of the picture around it.
    around: Option<GroundKey>,
    drawing: Option<Drawing>,
}

impl Shown {
    /// How the pages, `size` big, follow a frame whose ground is `key`. Whatever moves
    /// keeps moving smoothly: but for a jump no frame bears the cost of a whole picture.
    fn plan(&self, key: &GroundKey, size: [u32; 2]) -> Redraw {
        let Some(sharp) = &self.sharp else {
            return Redraw::Full;
        };
        if sharp == key {
            let ready = self.around.as_ref().is_some_and(|around| {
                key.reach_on(around)
                    .is_some_and(|reach| AROUND_FITS.contains(&reach))
                    && around.changes == key.changes
                    && around.uniforms.light_from_world == key.uniforms.light_from_world
            });
            if ready {
                return Redraw::Keep;
            }
            let goes_on = self.drawing.as_ref().is_some_and(|drawing| {
                drawing.around && drawing.ground == key.widened(AROUND_SPAN)
            });
            return Redraw::Band {
                around: true,
                anew: !goes_on,
            };
        }
        if let Some(shift) = key.shift_since(sharp, size) {
            return Redraw::Shift(shift);
        }
        let around = self.around.as_ref();
        if !key.covered_by(sharp) && !around.is_some_and(|around| key.covered_by(around)) {
            return Redraw::Full;
        }
        // What is being drawn is of use unless the camera went far from it. (It may show
        // lands that spread since: they do so every frame, and it must get done.)
        let of_use = self.drawing.as_ref().is_some_and(|drawing| {
            !drawing.around
                && key
                    .reach_on(&drawing.ground)
                    .is_some_and(|reach| reach <= AROUND_SPAN)
        });
        Redraw::Band {
            around: false,
            anew: !of_use,
        }
    }
}

/// The ground as `fs_main` of `shaders/ground.wgsl` last drew it (see Cache there), in pages
/// the size of the 3D layer: two for the sharp picture, one showing the last while the next
/// is drawn into the other, and one for the ground around the view. The pages keep colors
/// only: the ground's mesh gives the depth as it is shown.
struct GroundCache {
    size: [u32; 2],
    pages: [GroundPage; 2],
    around: wgpu::TextureView,
    /// The multisampled colors drawn into and resolved into a page: it keeps a picture's
    /// bands from frame to frame, so nothing else may draw into it meanwhile. `None`
    /// without multisampling.
    scratch: Option<wgpu::TextureView>,
    /// Their [`PageUniforms`].
    uniforms: wgpu::Buffer,
    /// Which page shows the sharp picture.
    front: usize,
    shown: Shown,
}

/// The uniform `page` of `shaders/ground.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct PageUniforms {
    /// The cameras the sharp picture and the one around it were drawn by.
    sharp_from_world: [[f32; 4]; 4],
    around_from_world: [[f32; 4]; 4],
    /// See [`Shift::uniform`]; then 1 when there is a picture around, and the sharp one's
    /// share where both show.
    shift: [f32; 4],
    /// The 3D layer's size (pixels); 1 when the sharp picture is the frame's own, pixel for
    /// pixel; unused.
    layer: [f32; 4],
}

struct GroundPage {
    /// The resolved color, single-sampled.
    color: wgpu::TextureView,
    /// It with the page around, the uniforms and the sampler, for `fs_cover` and
    /// `fs_shift` (group 1).
    bind_group: wgpu::BindGroup,
}

impl GroundCache {
    fn new(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        color_format: wgpu::TextureFormat,
        samples: u32,
        size: [u32; 2],
    ) -> Self {
        let around = create_texture_view(device, "ground around", color_format, 1, size);
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ground cache pages"),
            size: std::mem::size_of::<PageUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let page = || {
            let color = create_texture_view(device, "ground cache", color_format, 1, size);
            let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("ground cache"),
                layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 7,
                        resource: wgpu::BindingResource::TextureView(&color),
                    },
                    wgpu::BindGroupEntry {
                        binding: 8,
                        resource: uniforms.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 9,
                        resource: wgpu::BindingResource::Sampler(sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 10,
                        resource: wgpu::BindingResource::TextureView(&around),
                    },
                ],
            });
            GroundPage { color, bind_group }
        };
        Self {
            size,
            pages: [page(), page()],
            scratch: (samples > 1).then(|| {
                create_texture_view(device, "ground cache scratch", color_format, samples, size)
            }),
            around,
            uniforms,
            front: 0,
            shown: Shown::default(),
        }
    }

    /// The page that shows the sharp picture.
    fn front(&self) -> &GroundPage {
        &self.pages[self.front]
    }

    /// The uniforms to show the pages with in a frame whose ground is `key`, moving the
    /// front one by `shift` meanwhile.
    fn page_uniforms(&self, key: &GroundKey, shift: Option<Shift>) -> PageUniforms {
        let [width, height] = self.size.map(|side| side as f32);
        let (sharp, around) = (self.shown.sharp.as_ref(), self.shown.around.as_ref());
        let camera = |page: Option<&GroundKey>| {
            page.map_or([[0.0; 4]; 4], |page| page.uniforms.clip_from_world)
        };
        let flag = |on: bool| f32::from(u8::from(on));
        let [right, down] = shift.map_or([0.0; 2], |shift| shift.uniform());
        // How many times the camera has zoomed out since the sharp picture.
        let out = sharp.map_or(1.0, |sharp| key.pixels_of(sharp));
        let over =
            (out - AROUND_TAKES_OVER.start) / (AROUND_TAKES_OVER.end - AROUND_TAKES_OVER.start);
        PageUniforms {
            sharp_from_world: camera(sharp),
            around_from_world: camera(around),
            shift: [
                right,
                down,
                flag(around.is_some()),
                1.0 - over.clamp(0.0, 1.0),
            ],
            layer: [width, height, flag(sharp == Some(key)), 0.0],
        }
    }
}

/// A 2D texture to draw into, `size` big; a single-sampled color (a page) is read from
/// too.
fn create_texture_view(
    device: &wgpu::Device,
    label: &str,
    format: wgpu::TextureFormat,
    samples: u32,
    size: [u32; 2],
) -> wgpu::TextureView {
    let usage = if samples > 1 || format == DEPTH_FORMAT {
        wgpu::TextureUsages::RENDER_ATTACHMENT
    } else {
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING
    };
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: size[0],
                height: size[1],
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: samples,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        })
        .create_view(&wgpu::TextureViewDescriptor::default())
}

/// A pass that draws the ground into a page of its cache: `color` and what it resolves into.
fn begin_page_pass<'encoder>(
    encoder: &'encoder mut wgpu::CommandEncoder,
    (color, resolve_target): (&wgpu::TextureView, Option<&wgpu::TextureView>),
    ops: wgpu::Operations<wgpu::Color>,
    depth: &wgpu::TextureView,
) -> wgpu::RenderPass<'encoder> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("ground cache pass"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: color,
            depth_slice: None,
            resolve_target,
            ops,
        })],
        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
            view: depth,
            depth_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Clear(1.0),
                store: wgpu::StoreOp::Discard,
            }),
            stencil_ops: None,
        }),
        ..Default::default()
    })
}

/// The ground's own look (`fs_main` of `shaders/ground.wgsl`), as it is drawn into its cache.
struct GroundDraw<'a> {
    pipeline: &'a wgpu::RenderPipeline,
    detail: &'a wgpu::BindGroup,
    instances: &'a wgpu::Buffer,
    models: &'a [Option<GpuModel>],
    frame: &'a SceneFrame,
}

impl GroundDraw<'_> {
    /// Draws it within each of `areas` (x, y, width, height; empty ones nothing); the
    /// pass's group 0 tells the camera.
    fn draw(&self, pass: &mut wgpu::RenderPass<'_>, areas: &[[u32; 4]]) {
        pass.set_pipeline(self.pipeline);
        pass.set_bind_group(2, self.detail, &[]);
        pass.set_vertex_buffer(1, self.instances.slice(..));
        for &[x, y, width, height] in areas {
            if width > 0 && height > 0 {
                pass.set_scissor_rect(x, y, width, height);
                draw_ground(pass, self.models, self.frame, true);
            }
        }
    }
}

/// Draws the ground's batches of `frame` with the pipeline and the frame set on `pass`;
/// `painted` binds their own textures (group 1).
fn draw_ground(
    pass: &mut wgpu::RenderPass<'_>,
    models: &[Option<GpuModel>],
    frame: &SceneFrame,
    painted: bool,
) {
    for batch in frame.batches.iter().filter(|batch| batch.ground) {
        let Some(Some(model)) = models.get(batch.model.0) else {
            continue;
        };
        if !model.baked {
            continue;
        }
        pass.set_vertex_buffer(0, model.vertices.slice(..));
        pass.set_index_buffer(model.indices.slice(..), wgpu::IndexFormat::Uint32);
        for part in &model.parts {
            if painted {
                pass.set_bind_group(1, part.texture.as_ref(), &[]);
            }
            pass.draw_indexed(part.indices.clone(), 0, batch.instances.clone());
        }
    }
}

/// Unit vector towards the light, and the ambient level.
fn light_vector(light: &SceneLight) -> [f32; 4] {
    let direction = light.direction.normalize_or(Vec3::Z);
    [direction.x, direction.y, direction.z, light.ambient]
}

struct GpuPart {
    indices: Range<u32>,
    texture: Rc<wgpu::BindGroup>,
}

struct GpuModel {
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    parts: Vec<GpuPart>,
    /// Baked into its rest pose: drawn as scenery, not as a figure.
    baked: bool,
}

struct SceneTarget {
    size: [u32; 2],
    /// Multisampled color, resolved into `resolve`; `None` without multisampling.
    multisampled: Option<wgpu::TextureView>,
    resolve: wgpu::TextureView,
    depth: wgpu::TextureView,
}

pub struct SceneRenderer {
    color_format: wgpu::TextureFormat,
    samples: u32,
    skinned_pipeline: wgpu::RenderPipeline,
    props_pipeline: wgpu::RenderPipeline,
    ground_pipeline: wgpu::RenderPipeline,
    /// The ground's mesh with its look from its cache and the frame's overlays
    /// (`fs_cover`).
    cover_pipeline: wgpu::RenderPipeline,
    /// Moves the ground's cache from page to page as the camera pans (`fs_shift`).
    shift_pipeline: wgpu::RenderPipeline,
    cover_layout: wgpu::BindGroupLayout,
    /// Reads a page of the ground's cache where it was drawn by another camera.
    cache_sampler: wgpu::Sampler,
    detail_layout: wgpu::BindGroupLayout,
    /// The ground's detail, once set, and its weight maps (replaced in place by
    /// [`SceneRenderer::update_ground_weights`]).
    detail: Option<wgpu::BindGroup>,
    ground_weights: Option<wgpu::Texture>,
    /// The shade of the ground's detail (replaced in place by
    /// [`SceneRenderer::update_ground_shade`]).
    ground_shade: Option<wgpu::Texture>,
    /// The ground with its detail, drawn when what it shows changes (see
    /// `shaders/ground.wgsl`, Cache).
    ground_cache: Option<GroundCache>,
    /// Counts the changes to what the ground shows besides the frame's uniforms and
    /// copies: its detail, its weight maps, the models.
    ground_changes: u64,
    uniform_layout: wgpu::BindGroupLayout,
    uniform_buffer: wgpu::Buffer,
    uniform_bind_group: wgpu::BindGroup,
    /// Bytes per figure draw in the uniform buffer (aligned for dynamic offsets).
    stride: u64,
    /// Figure draws the uniform buffer holds.
    capacity: usize,
    staging: Vec<u8>,
    props_layout: wgpu::BindGroupLayout,
    props_uniforms: wgpu::Buffer,
    props_bind_group: wgpu::BindGroup,
    /// The same for the camera a page of the ground's cache is drawn by.
    page_uniforms: wgpu::Buffer,
    page_bind_group: wgpu::BindGroup,
    /// What the player has seen of the map and what is within reach on it, a pair of
    /// bytes a tile (see [`SceneRenderer::set_sight`]); 1x1 until a map sets it.
    sight: wgpu::Texture,
    sight_sampler: wgpu::Sampler,
    instance_buffer: wgpu::Buffer,
    /// Instances the instance buffer holds.
    instance_capacity: usize,
    texture_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    /// For parts without a texture.
    white: Rc<wgpu::BindGroup>,
    /// Textures by key; an entry nobody else holds is dropped when a model is released.
    textures: HashMap<String, Rc<wgpu::BindGroup>>,
    models: Vec<Option<GpuModel>>,
    target: SceneTarget,
}

impl SceneRenderer {
    /// `color_format` is the composited target's format (the surface's, so the UI can
    /// sample it like its other textures); `samples` is 1 or a count the adapter supports
    /// for `color_format` and [`DEPTH_FORMAT`].
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        color_format: wgpu::TextureFormat,
        samples: u32,
    ) -> Self {
        let block_size = std::mem::size_of::<DrawUniforms>() as u64;
        let uniform_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("skinned draw layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: wgpu::BufferSize::new(block_size),
                },
                count: None,
            }],
        });
        // The frame's uniforms, and the sight map with its sampler.
        let props_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("scenery frame layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: wgpu::BufferSize::new(
                            std::mem::size_of::<PropsUniforms>() as u64,
                        ),
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("model texture layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let vertex_stride = std::mem::size_of::<SkinnedVertex>() as wgpu::BufferAddress;
        let skinned_attributes = wgpu::vertex_attr_array![
            0 => Float32x3,
            1 => Float32x3,
            2 => Float32x3,
            3 => Float32x2,
            4 => Float32,
            5 => Uint8x4,
            6 => Float32x4,
        ];
        // The scenery reads the same vertices without their joints, plus one instance
        // (four matrix columns, a tint and the wind's hold) per copy. Where a figure's
        // vertex has its weights, a plant's has its strand (see `create_plant_model`).
        let [position, normal, color, uv, texture_weight] = wgpu::vertex_attr_array![
            0 => Float32x3,
            1 => Float32x3,
            2 => Float32x3,
            3 => Float32x2,
            4 => Float32,
        ];
        let strand = wgpu::VertexAttribute {
            format: wgpu::VertexFormat::Float32x4,
            offset: std::mem::offset_of!(SkinnedVertex, weights) as wgpu::BufferAddress,
            shader_location: 11,
        };
        let static_attributes = [position, normal, color, uv, texture_weight, strand];
        let instance_attributes = wgpu::vertex_attr_array![
            5 => Float32x4,
            6 => Float32x4,
            7 => Float32x4,
            8 => Float32x4,
            9 => Float32x4,
            10 => Float32x4,
        ];
        let skinned_pipeline = create_pipeline(
            device,
            "skinned",
            include_str!("../../../shaders/skinned.wgsl"),
            "fs_main",
            &[&uniform_layout, &texture_layout],
            &[wgpu::VertexBufferLayout {
                array_stride: vertex_stride,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &skinned_attributes,
            }],
            color_format,
            samples,
        );
        let props_source = include_str!("../../../shaders/props.wgsl");
        #[cfg(test)]
        let props_source = &shader_as_it_is("props.wgsl", props_source);
        let props_pipeline = create_pipeline(
            device,
            "scenery",
            props_source,
            "fs_main",
            &[&props_layout, &texture_layout],
            &[
                wgpu::VertexBufferLayout {
                    array_stride: vertex_stride,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &static_attributes,
                },
                wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<PropInstance>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &instance_attributes,
                },
            ],
            color_format,
            samples,
        );

        let detail_layout = create_detail_layout(device);
        let ground_source = include_str!("../../../shaders/ground.wgsl");
        #[cfg(test)]
        let ground_source = &shader_as_it_is("ground.wgsl", ground_source);
        let ground_buffers = [
            wgpu::VertexBufferLayout {
                array_stride: vertex_stride,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &static_attributes,
            },
            wgpu::VertexBufferLayout {
                array_stride: std::mem::size_of::<PropInstance>() as wgpu::BufferAddress,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &instance_attributes,
            },
        ];
        let ground_pipeline = create_pipeline(
            device,
            "ground",
            ground_source,
            "fs_main",
            &[&props_layout, &texture_layout, &detail_layout],
            &ground_buffers,
            color_format,
            samples,
        );
        let cover_layout = create_cover_layout(device);
        let cache_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ground cache sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let cover_pipeline = create_pipeline(
            device,
            "ground cover",
            ground_source,
            "fs_cover",
            &[&props_layout, &cover_layout, &detail_layout],
            &ground_buffers,
            color_format,
            samples,
        );
        let shift_pipeline = create_shift_pipeline(
            device,
            ground_source,
            &[&props_layout, &cover_layout],
            color_format,
            samples,
        );

        let alignment = u64::from(device.limits().min_uniform_buffer_offset_alignment);
        let stride = block_size.div_ceil(alignment) * alignment;
        let capacity = 1;
        let (uniform_buffer, uniform_bind_group) =
            create_uniforms(device, &uniform_layout, stride, capacity);
        let frame_uniforms = || {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("scenery frame uniforms"),
                size: std::mem::size_of::<PropsUniforms>() as u64,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        // Linear between tile middles, so the edge of what was seen is soft.
        let sight_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("sight sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let sight = create_sight(device, queue, [1, 1], &[[u8::MAX, 0]]);
        let frame_binding = |uniforms: &wgpu::Buffer| {
            create_props_bind_group(device, &props_layout, uniforms, &sight, &sight_sampler)
        };
        let props_uniforms = frame_uniforms();
        let props_bind_group = frame_binding(&props_uniforms);
        let page_uniforms = frame_uniforms();
        let page_bind_group = frame_binding(&page_uniforms);
        let instance_capacity = 256;
        let instance_buffer = create_instance_buffer(device, instance_capacity);
        let target = SceneTarget::new(device, color_format, samples, [1, 1]);
        // Texture coordinates outside 0..1 repeat, as FBX textures wrap by default.
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("model texture sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let white = Rc::new(texture_bind_group(
            device,
            queue,
            &texture_layout,
            &sampler,
            "white model texture",
            &RgbaImage::solid(1, 1, [255; 4]),
        ));
        tracing::info!(samples, ?color_format, "3D layer ready");
        Self {
            color_format,
            samples,
            skinned_pipeline,
            props_pipeline,
            ground_pipeline,
            cover_pipeline,
            shift_pipeline,
            cover_layout,
            cache_sampler,
            detail_layout,
            detail: None,
            ground_weights: None,
            ground_shade: None,
            ground_cache: None,
            ground_changes: 0,
            uniform_layout,
            uniform_buffer,
            uniform_bind_group,
            stride,
            capacity,
            staging: Vec::new(),
            props_layout,
            props_uniforms,
            props_bind_group,
            page_uniforms,
            page_bind_group,
            sight,
            sight_sampler,
            instance_buffer,
            instance_capacity,
            texture_layout,
            sampler,
            white,
            textures: HashMap::new(),
            models: Vec::new(),
            target,
        }
    }

    /// Uploads a skinned model (a figure); the slot of a released model is reused.
    pub fn create_model(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        model: &SkinnedModel,
    ) -> ModelId {
        self.upload(device, queue, model, model.vertices(), false)
    }

    /// Uploads a model baked into its rest pose, to draw as scenery with
    /// [`SceneFrame::push_props`].
    pub fn create_static_model(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        model: &SkinnedModel,
    ) -> ModelId {
        self.upload(device, queue, model, &model.rest_pose_vertices(), true)
    }

    /// Uploads a static model whose copies may bend blade by blade in the wind (see
    /// [`PropInstance::by_blades`]).
    pub fn create_plant_model(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        model: &SkinnedModel,
    ) -> ModelId {
        let mut vertices = model.rest_pose_vertices();
        let strands = model.strands(&vertices);
        for (vertex, strand) in vertices.iter_mut().zip(strands) {
            vertex.weights = strand;
        }
        self.upload(device, queue, model, &vertices, true)
    }

    fn upload(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        model: &SkinnedModel,
        vertices: &[SkinnedVertex],
        baked: bool,
    ) -> ModelId {
        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("model vertices"),
            contents: bytemuck::cast_slice(vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("model indices"),
            contents: bytemuck::cast_slice(model.indices()),
            usage: wgpu::BufferUsages::INDEX,
        });
        let parts = model
            .parts()
            .iter()
            .map(|part| GpuPart {
                indices: part.indices.clone(),
                texture: match part.texture.and_then(|index| model.textures().get(index)) {
                    Some(texture) => self.texture(device, queue, texture),
                    None => Rc::clone(&self.white),
                },
            })
            .collect();
        let gpu = GpuModel {
            vertices: vertex_buffer,
            indices: index_buffer,
            parts,
            baked,
        };
        self.ground_changes += 1;
        match self.models.iter().position(Option::is_none) {
            Some(slot) => {
                self.models[slot] = Some(gpu);
                ModelId(slot)
            }
            None => {
                self.models.push(Some(gpu));
                ModelId(self.models.len() - 1)
            }
        }
    }

    /// The bind group of `texture`, shared with every model that uses the same key.
    fn texture(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        texture: &ModelTexture,
    ) -> Rc<wgpu::BindGroup> {
        if let Some(existing) = self.textures.get(&texture.key) {
            return Rc::clone(existing);
        }
        let bind_group = Rc::new(texture_bind_group(
            device,
            queue,
            &self.texture_layout,
            &self.sampler,
            &texture.key,
            &texture.image,
        ));
        self.textures
            .insert(texture.key.clone(), Rc::clone(&bind_group));
        bind_group
    }

    /// Uploads the ground's detail (replacing any before); the ground drawn with
    /// [`SceneFrame::push_ground`] uses it from then on. Nothing changes if `detail` is
    /// unusable (see [`GroundDetail`]).
    pub fn set_ground_detail(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        detail: &GroundDetail<'_>,
    ) -> Result<(), String> {
        check_ground_detail(detail)?;
        let started = std::time::Instant::now();
        // Mip chains for every color and normal map, built side by side.
        let (colors, mut normals): (Vec<Vec<RgbaImage>>, Vec<Vec<RgbaImage>>) =
            std::thread::scope(|scope| {
                let workers: Vec<_> = detail
                    .layers
                    .iter()
                    .map(|layer| {
                        scope.spawn(move || (mip_chain(layer.color), mip_chain(layer.normal)))
                    })
                    .collect();
                workers
                    .into_iter()
                    .map(|worker| worker.join().map_err(|_| "a mip chain failed".to_string()))
                    .collect::<Result<Vec<_>, String>>()
            })?
            .into_iter()
            .unzip();
        // The fine textures lie after the layers' normals in their array.
        normals.extend(detail.fine.into_iter().flatten().map(mip_chain));
        let array_view = |texture: &wgpu::Texture| {
            texture.create_view(&wgpu::TextureViewDescriptor {
                dimension: Some(wgpu::TextureViewDimension::D2Array),
                ..Default::default()
            })
        };
        // Colors are sRGB; normals, heights and weights are data (linear).
        let colors = array_view(&create_texture_array(
            device,
            queue,
            "ground colors",
            wgpu::TextureFormat::Rgba8UnormSrgb,
            &colors,
        ));
        let normals = array_view(&create_texture_array(
            device,
            queue,
            "ground normals",
            wgpu::TextureFormat::Rgba8Unorm,
            &normals,
        ));
        let weights_texture = create_texture_array(
            device,
            queue,
            "ground weights",
            wgpu::TextureFormat::Rgba8Unorm,
            &detail.weights.map(|image| vec![image.clone()]),
        );
        let weights = array_view(&weights_texture);
        let red: Vec<u8> = detail.shade.pixels.iter().step_by(4).copied().collect();
        let shade_texture = super::texture::create_texture(
            device,
            queue,
            "ground shade",
            [detail.shade.width, detail.shade.height],
            wgpu::TextureFormat::R8Unorm,
            1,
            &red,
        );
        let shade = shade_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("ground detail uniforms"),
            contents: bytemuck::bytes_of(&DetailUniforms::new(detail)),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let map_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ground map sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        // The camera sees the ground at a slant: anisotropic filtering keeps it sharp
        // into the distance (adapters without it ignore the clamp).
        let surface_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ground surface sampler"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: 4,
            ..Default::default()
        });
        self.detail = Some(device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ground detail"),
            layout: &self.detail_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&weights),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&map_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&colors),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&normals),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::Sampler(&surface_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(&shade),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: buffer.as_entire_binding(),
                },
            ],
        }));
        self.ground_weights = Some(weights_texture);
        self.ground_shade = Some(shade_texture);
        self.ground_changes += 1;
        tracing::info!(
            layers = detail.layers.len(),
            ms = started.elapsed().as_millis(),
            "ground surfaces uploaded"
        );
        Ok(())
    }

    /// Replaces the ground's weight maps (see [`GroundDetail::weights`]) with `weights`,
    /// the size of those uploaded with the detail: where the surfaces lie changes, the
    /// surfaces themselves stay.
    pub fn update_ground_weights(
        &mut self,
        queue: &wgpu::Queue,
        weights: [&RgbaImage; 2],
    ) -> Result<(), String> {
        let Some(texture) = &self.ground_weights else {
            return Err("the ground has no detail".into());
        };
        self.ground_changes += 1;
        let size = texture.size();
        for (layer, image) in weights.into_iter().enumerate() {
            if (image.width, image.height) != (size.width, size.height)
                || image.pixels.len() != image.width as usize * image.height as usize * 4
            {
                return Err(format!(
                    "ground weights of {}x{} for maps of {}x{}",
                    image.width, image.height, size.width, size.height
                ));
            }
            queue.write_texture(
                wgpu::TexelCopyTextureInfo {
                    texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d {
                        x: 0,
                        y: 0,
                        z: layer as u32,
                    },
                    aspect: wgpu::TextureAspect::All,
                },
                &image.pixels,
                wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(image.width * 4),
                    rows_per_image: Some(image.height),
                },
                wgpu::Extent3d {
                    width: image.width,
                    height: image.height,
                    depth_or_array_layers: 1,
                },
            );
        }
        Ok(())
    }

    /// Replaces the ground's shade (see [`GroundDetail::shade`]) from texel `from` up to
    /// but without `to` with what `shade`, the size of the one uploaded with the detail,
    /// has there.
    pub fn update_ground_shade(
        &mut self,
        queue: &wgpu::Queue,
        shade: &RgbaImage,
        from: [usize; 2],
        to: [usize; 2],
    ) -> Result<(), String> {
        let Some(texture) = &self.ground_shade else {
            return Err("the ground has no detail".into());
        };
        let size = texture.size();
        let (width, height) = (shade.width as usize, shade.height as usize);
        if (shade.width, shade.height) != (size.width, size.height)
            || shade.pixels.len() != width * height * 4
        {
            return Err(format!(
                "a ground shade of {width}x{height} for one of {}x{}",
                size.width, size.height
            ));
        }
        let [x0, y0] = from;
        let (x1, y1) = (to[0].min(width), to[1].min(height));
        if x0 >= x1 || y0 >= y1 {
            return Ok(());
        }
        let red: Vec<u8> = (y0..y1)
            .flat_map(|y| {
                let row = &shade.pixels[(y * width + x0) * 4..(y * width + x1) * 4];
                row.iter().step_by(4).copied()
            })
            .collect();
        self.ground_changes += 1;
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: x0 as u32,
                    y: y0 as u32,
                    z: 0,
                },
                aspect: wgpu::TextureAspect::All,
            },
            &red,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some((x1 - x0) as u32),
                rows_per_image: Some((y1 - y0) as u32),
            },
            wgpu::Extent3d {
                width: (x1 - x0) as u32,
                height: (y1 - y0) as u32,
                depth_or_array_layers: 1,
            },
        );
        Ok(())
    }

    /// Drops what the ground's cache shows, so that it is drawn whole again.
    #[cfg(test)]
    pub fn clear_ground_cache(&mut self) {
        self.ground_cache = None;
    }

    /// The composited image as it was last drawn (its format must be RGBA).
    #[cfg(test)]
    pub fn read_target(&self, device: &wgpu::Device, queue: &wgpu::Queue) -> RgbaImage {
        let [width, height] = self.target.size;
        let row = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("3D layer readback"),
            size: u64::from(row) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
        let texture = self.target.resolve.texture();
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(height),
                },
            },
            texture.size(),
        );
        queue.submit([encoder.finish()]);
        buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, |result| result.unwrap());
        device.poll(wgpu::PollType::wait_indefinitely()).unwrap();
        let mapped = buffer.slice(..).get_mapped_range().unwrap();
        let pixels = mapped
            .chunks_exact(row as usize)
            .flat_map(|line| line[..width as usize * 4].iter().copied())
            .collect();
        RgbaImage {
            width,
            height,
            pixels,
        }
    }

    /// Drops the ground's detail.
    pub fn clear_ground_detail(&mut self) {
        self.detail = None;
        self.ground_weights = None;
        self.ground_shade = None;
        self.ground_cache = None;
        self.ground_changes += 1;
    }

    /// Sets what the player has seen of a `size` map and what is within reach on it: a
    /// pair of bytes a tile, a row after another, the first 255 for seen and 0 for not
    /// (between: partly), the second 255 for within reach and 0 for not. Views with
    /// [`SceneView::fog`] darken what was not seen; the ground lights and edges what is
    /// within reach.
    pub fn set_sight(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        size: [u32; 2],
        tiles: &[[u8; 2]],
    ) -> Result<(), String> {
        let current = self.sight.size();
        if [current.width, current.height] == size {
            return self.update_sight(queue, tiles);
        }
        check_sight(size, tiles)?;
        self.sight = create_sight(device, queue, size, tiles);
        let binding = |uniforms: &wgpu::Buffer| {
            create_props_bind_group(
                device,
                &self.props_layout,
                uniforms,
                &self.sight,
                &self.sight_sampler,
            )
        };
        self.props_bind_group = binding(&self.props_uniforms);
        self.page_bind_group = binding(&self.page_uniforms);
        Ok(())
    }

    /// Rewrites the sight map set by [`Self::set_sight`] in place (`tiles` is the same
    /// size).
    pub fn update_sight(&self, queue: &wgpu::Queue, tiles: &[[u8; 2]]) -> Result<(), String> {
        let extent = self.sight.size();
        check_sight([extent.width, extent.height], tiles)?;
        queue.write_texture(
            self.sight.as_image_copy(),
            bytemuck::cast_slice(tiles),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(extent.width * 2),
                rows_per_image: Some(extent.height),
            },
            extent,
        );
        Ok(())
    }

    /// Frees a model's GPU memory (and textures no other model uses); drawing it
    /// afterwards draws nothing.
    pub fn release_model(&mut self, model: ModelId) {
        if let Some(slot) = self.models.get_mut(model.0) {
            *slot = None;
        }
        self.ground_changes += 1;
        self.textures
            .retain(|_, bind_group| Rc::strong_count(bind_group) > 1);
    }

    /// Makes the target `size` (physical pixels). True when it was (re)created, so views
    /// of it held elsewhere must be refreshed.
    pub fn ensure_target(&mut self, device: &wgpu::Device, size: [u32; 2]) -> bool {
        let size = size.map(|side| side.max(1));
        if self.target.size == size {
            return false;
        }
        self.target = SceneTarget::new(device, self.color_format, self.samples, size);
        true
    }

    /// The composited image (single-sampled, premultiplied alpha).
    pub fn target_view(&self) -> &wgpu::TextureView {
        &self.target.resolve
    }

    /// Clears the target and draws `frame` into it: the scenery, then the figures. Call
    /// [`Self::ensure_target`] first with the surface size.
    pub fn render(
        &mut self,
        target: &FrameTarget<'_>,
        encoder: &mut wgpu::CommandEncoder,
        frame: &SceneFrame,
    ) {
        self.upload_draws(target.device, target.queue, frame);
        self.upload_props(target.device, target.queue, frame);
        // The ground with its detail comes from its cache (see `shaders/ground.wgsl`).
        let cached = self.detail.is_some() && frame.batches.iter().any(|batch| batch.ground);
        if cached {
            self.update_ground_cache(target.device, target.queue, encoder, frame);
        }
        let scene = &self.target;
        let cache = self.ground_cache.as_ref().filter(|_| cached);
        let (view, resolve_target) = match &scene.multisampled {
            Some(multisampled) => (multisampled, Some(&scene.resolve)),
            None => (&scene.resolve, None),
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("3D layer pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    // Only the resolved image is needed afterwards.
                    store: if resolve_target.is_some() {
                        wgpu::StoreOp::Discard
                    } else {
                        wgpu::StoreOp::Store
                    },
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &scene.depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });

        if let (Some(cache), Some(detail)) = (cache, &self.detail) {
            // The ground's mesh, its look from the cache (see `fs_cover`): the mesh costs
            // little without its own look, and gives exact depth at every sample.
            pass.set_pipeline(&self.cover_pipeline);
            pass.set_bind_group(0, &self.props_bind_group, &[]);
            pass.set_bind_group(1, &cache.front().bind_group, &[]);
            pass.set_bind_group(2, detail, &[]);
            pass.set_vertex_buffer(1, self.instance_buffer.slice(..));
            draw_ground(&mut pass, &self.models, frame, false);
        }
        if !frame.batches.is_empty() {
            let mut ground_bound = None;
            for batch in &frame.batches {
                if cached && batch.ground {
                    continue;
                }
                let Some(Some(model)) = self.models.get(batch.model.0) else {
                    continue;
                };
                if !model.baked {
                    continue;
                }
                let detail = self.detail.as_ref().filter(|_| batch.ground);
                if ground_bound != Some(detail.is_some()) {
                    match detail {
                        Some(detail) => {
                            pass.set_pipeline(&self.ground_pipeline);
                            pass.set_bind_group(2, detail, &[]);
                        }
                        None => pass.set_pipeline(&self.props_pipeline),
                    }
                    pass.set_bind_group(0, &self.props_bind_group, &[]);
                    pass.set_vertex_buffer(1, self.instance_buffer.slice(..));
                    ground_bound = Some(detail.is_some());
                }
                pass.set_vertex_buffer(0, model.vertices.slice(..));
                pass.set_index_buffer(model.indices.slice(..), wgpu::IndexFormat::Uint32);
                for part in &model.parts {
                    pass.set_bind_group(1, part.texture.as_ref(), &[]);
                    pass.draw_indexed(part.indices.clone(), 0, batch.instances.clone());
                }
            }
        }

        pass.set_pipeline(&self.skinned_pipeline);
        for (index, draw) in frame.draws.iter().enumerate() {
            let Some(Some(model)) = self.models.get(draw.model.0) else {
                continue;
            };
            if model.baked {
                continue;
            }
            let offset = (index as u64 * self.stride) as u32;
            pass.set_bind_group(0, &self.uniform_bind_group, &[offset]);
            pass.set_vertex_buffer(0, model.vertices.slice(..));
            pass.set_index_buffer(model.indices.slice(..), wgpu::IndexFormat::Uint32);
            for part in &model.parts {
                pass.set_bind_group(1, part.texture.as_ref(), &[]);
                pass.draw_indexed(part.indices.clone(), 0, 0..1);
            }
        }
    }

    /// Draws the ground's batches of `frame` with their detail into the ground's cache,
    /// unless it already shows them so (or there is no detail). The frame's uniforms
    /// and copies must be uploaded.
    fn update_ground_cache(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        frame: &SceneFrame,
    ) {
        let size = self.target.size;
        if self
            .ground_cache
            .as_ref()
            .is_none_or(|cache| cache.size != size)
        {
            self.ground_cache = Some(GroundCache::new(
                device,
                &self.cover_layout,
                &self.cache_sampler,
                self.color_format,
                self.samples,
                size,
            ));
        }
        let key = GroundKey::new(frame, self.ground_changes);
        let (Some(cache), Some(detail)) = (self.ground_cache.as_mut(), &self.detail) else {
            return;
        };
        let ground = GroundDraw {
            pipeline: &self.ground_pipeline,
            detail,
            instances: &self.instance_buffer,
            models: &self.models,
            frame,
        };
        let plan = cache.shown.plan(&key, cache.size);
        let heading = GroundKey::heading(frame, self.ground_changes);
        let heading = heading.as_ref();
        let whole = |ground: GroundKey| Drawing {
            ground,
            band: 0,
            around: false,
        };
        // Whatever else was being drawn is out of date.
        let going_on = cache.shown.drawing.take();
        let (drawing, shift) = match plan {
            Redraw::Keep => (None, None),
            Redraw::Shift(shift) => (Some(whole(key.clone())), Some(shift)),
            Redraw::Full => {
                let ahead = heading.filter(|heading| key.covered_by(heading));
                (Some(whole(ahead.unwrap_or(&key).clone())), None)
            }
            Redraw::Band { around, anew } => {
                let drawing = going_on.filter(|_| !anew).unwrap_or_else(|| Drawing {
                    ground: if around {
                        key.widened(AROUND_SPAN)
                    } else {
                        key.next_towards(heading)
                    },
                    band: 0,
                    around,
                });
                (Some(drawing), None)
            }
        };
        if let Some(mut drawing) = drawing {
            let by_bands = matches!(plan, Redraw::Band { .. });
            let camera = &drawing.ground.uniforms;
            queue.write_buffer(&self.page_uniforms, 0, bytemuck::bytes_of(camera));
            // A picture keeps its bands in the scratch from frame to frame, and is
            // resolved with the last; anything else is drawn whole in one pass.
            let first = drawing.band == 0;
            let last = !by_bands || drawing.band + 1 == PAGE_BANDS;
            let behind = 1 - cache.front;
            let page = if drawing.around {
                &cache.around
            } else {
                &cache.pages[behind].color
            };
            let (view, resolve_target, store) = match &cache.scratch {
                Some(scratch) if last => (scratch, Some(page), wgpu::StoreOp::Discard),
                Some(scratch) => (scratch, None, wgpu::StoreOp::Store),
                None => (page, None, wgpu::StoreOp::Store),
            };
            if drawing.around && cache.scratch.is_none() {
                // Its page is drawn into band by band.
                cache.shown.around = None;
            }
            let load = if first {
                wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
            } else {
                wgpu::LoadOp::Load
            };
            // Each band is drawn whole within its rows: no depth carries over.
            let mut pass = begin_page_pass(
                encoder,
                (view, resolve_target),
                wgpu::Operations { load, store },
                &self.target.depth,
            );
            pass.set_bind_group(0, &self.page_bind_group, &[]);
            let [width, height] = cache.size;
            if let Some(shift) = shift {
                pass.set_pipeline(&self.shift_pipeline);
                pass.set_bind_group(1, &cache.front().bind_group, &[]);
                pass.draw(0..3, 0..1);
                ground.draw(&mut pass, &shift.exposed(cache.size));
            } else if by_bands {
                let (y, rows) = band_rows(height, drawing.band);
                ground.draw(&mut pass, &[[0, y, width, rows]]);
            } else {
                ground.draw(&mut pass, &[[0, 0, width, height]]);
            }
            drop(pass);
            if !last {
                drawing.band += 1;
                cache.shown.drawing = Some(drawing);
            } else if drawing.around {
                cache.shown.around = Some(drawing.ground);
            } else {
                cache.front = behind;
                cache.shown.sharp = Some(drawing.ground);
            }
        }
        let uniforms = cache.page_uniforms(&key, shift);
        queue.write_buffer(&cache.uniforms, 0, bytemuck::bytes_of(&uniforms));
    }

    /// Writes every figure draw's uniform block, growing the buffer if needed.
    fn upload_draws(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, frame: &SceneFrame) {
        if frame.draws.is_empty() {
            return;
        }
        if frame.draws.len() > self.capacity {
            self.capacity = frame.draws.len().next_power_of_two();
            (self.uniform_buffer, self.uniform_bind_group) =
                create_uniforms(device, &self.uniform_layout, self.stride, self.capacity);
        }
        self.staging.clear();
        self.staging
            .resize(frame.draws.len() * self.stride as usize, 0);
        for (index, draw) in frame.draws.iter().enumerate() {
            let joints = frame.joints.get(draw.joints.clone()).unwrap_or_default();
            let uniforms = DrawUniforms::new(draw, &frame.light, joints);
            let start = index * self.stride as usize;
            let bytes = bytemuck::bytes_of(&uniforms);
            self.staging[start..start + bytes.len()].copy_from_slice(bytes);
        }
        queue.write_buffer(&self.uniform_buffer, 0, &self.staging);
    }

    /// Writes the scenery's frame uniforms and instances, growing the buffer if needed.
    fn upload_props(&mut self, device: &wgpu::Device, queue: &wgpu::Queue, frame: &SceneFrame) {
        if frame.batches.is_empty() {
            return;
        }
        let uniforms = PropsUniforms::new(&frame.view, &frame.light);
        queue.write_buffer(&self.props_uniforms, 0, bytemuck::bytes_of(&uniforms));
        if frame.instances.len() > self.instance_capacity {
            self.instance_capacity = frame.instances.len().next_power_of_two();
            self.instance_buffer = create_instance_buffer(device, self.instance_capacity);
        }
        queue.write_buffer(
            &self.instance_buffer,
            0,
            bytemuck::cast_slice(&frame.instances),
        );
    }
}

impl SceneTarget {
    fn new(
        device: &wgpu::Device,
        color_format: wgpu::TextureFormat,
        samples: u32,
        size: [u32; 2],
    ) -> Self {
        let size = size.map(|side| side.max(1));
        let texture = |label, format, samples, usage| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: size[0],
                    height: size[1],
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: samples,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
            })
        };
        let view =
            |texture: &wgpu::Texture| texture.create_view(&wgpu::TextureViewDescriptor::default());
        let attachment = wgpu::TextureUsages::RENDER_ATTACHMENT;
        Self {
            size,
            multisampled: (samples > 1).then(|| {
                view(&texture(
                    "3D layer (multisampled)",
                    color_format,
                    samples,
                    attachment,
                ))
            }),
            resolve: view(&texture(
                "3D layer",
                color_format,
                1,
                attachment
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    // Read back by tests that look at the picture.
                    | if cfg!(test) {
                        wgpu::TextureUsages::COPY_SRC
                    } else {
                        wgpu::TextureUsages::empty()
                    },
            )),
            depth: view(&texture(
                "3D layer depth",
                DEPTH_FORMAT,
                samples,
                attachment,
            )),
        }
    }
}

/// The shader `name` as its file is now (`built`: as it was built in, if there is none):
/// pictures drawn by tests show it without a rebuild.
#[cfg(test)]
fn shader_as_it_is(name: &str, built: &str) -> String {
    let shaders = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("shaders");
    std::fs::read_to_string(shaders.join(name)).unwrap_or_else(|_| built.to_string())
}

/// An opaque, depth-tested pipeline for one of the 3D layer's shaders, `fragment` its
/// fragment entry. No culling: the winding of imported meshes is not guaranteed, leaves
/// are seen from both sides, and the depth test hides the back faces of closed meshes
/// anyway.
#[allow(clippy::too_many_arguments)]
fn create_pipeline(
    device: &wgpu::Device,
    label: &str,
    source: &str,
    fragment: &str,
    bind_group_layouts: &[&wgpu::BindGroupLayout],
    buffers: &[wgpu::VertexBufferLayout<'_>],
    color_format: wgpu::TextureFormat,
    samples: u32,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let layouts: Vec<Option<&wgpu::BindGroupLayout>> = bind_group_layouts
        .iter()
        .map(|layout| Some(*layout))
        .collect();
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some(label),
        bind_group_layouts: &layouts,
        immediate_size: 0,
    });
    let buffers: Vec<Option<wgpu::VertexBufferLayout<'_>>> =
        buffers.iter().cloned().map(Some).collect();
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &buffers,
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: samples,
            ..Default::default()
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some(fragment),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: color_format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// Group 1 of the ground's cover and shift (`fs_cover`, `fs_shift` in
/// `shaders/ground.wgsl`): the sharp page of its cache, the uniforms, a sampler and the
/// page around it.
fn create_cover_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let page = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("ground cache layout"),
        entries: &[
            page(7),
            wgpu::BindGroupLayoutEntry {
                binding: 8,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(
                        std::mem::size_of::<PageUniforms>() as u64
                    ),
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 9,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
            page(10),
        ],
    })
}

/// A triangle over the target that writes a page of the ground's cache moved into the
/// other (`fs_shift`), color only.
fn create_shift_pipeline(
    device: &wgpu::Device,
    source: &str,
    bind_group_layouts: &[&wgpu::BindGroupLayout],
    color_format: wgpu::TextureFormat,
    samples: u32,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("ground shift"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let layouts: Vec<Option<&wgpu::BindGroupLayout>> = bind_group_layouts
        .iter()
        .map(|layout| Some(*layout))
        .collect();
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("ground shift"),
        bind_group_layouts: &layouts,
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("ground shift"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_cover"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::Always),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: samples,
            ..Default::default()
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_shift"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: color_format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// That `seen` holds a byte for each tile of a `size` map.
fn check_sight(size: [u32; 2], tiles: &[[u8; 2]]) -> Result<(), String> {
    if size[0] == 0 || size[1] == 0 || tiles.len() != size[0] as usize * size[1] as usize {
        return Err(format!(
            "{} sight tiles for a map of {}x{}",
            tiles.len(),
            size[0],
            size[1]
        ));
    }
    Ok(())
}

/// The sight map: a pair of linear bytes a tile, seen and within reach (masks are data,
/// not color).
fn create_sight(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    size: [u32; 2],
    tiles: &[[u8; 2]],
) -> wgpu::Texture {
    super::texture::create_texture(
        device,
        queue,
        "sight",
        size,
        wgpu::TextureFormat::Rg8Unorm,
        2,
        bytemuck::cast_slice(tiles),
    )
}

/// Group 0 of the scenery and ground pipelines: the frame's uniforms and the sight map.
fn create_props_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniforms: &wgpu::Buffer,
    sight: &wgpu::Texture,
    sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    let view = sight.create_view(&wgpu::TextureViewDescriptor::default());
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("scenery frame"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: uniforms.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

/// The ground detail's bind group layout (group 2 of `shaders/ground.wgsl`): the weight
/// maps (array) and the sampler for maps over the whole map, the color and normal arrays
/// and their tiling sampler, the shade map, and the uniforms.
fn create_detail_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let texture = |binding, view_dimension| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension,
            multisampled: false,
        },
        count: None,
    };
    let array = wgpu::TextureViewDimension::D2Array;
    let sampler = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("ground detail layout"),
        entries: &[
            texture(0, array),
            sampler(1),
            texture(2, array),
            texture(3, array),
            sampler(4),
            texture(5, wgpu::TextureViewDimension::D2),
            wgpu::BindGroupLayoutEntry {
                binding: 6,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(
                        std::mem::size_of::<DetailUniforms>() as u64
                    ),
                },
                count: None,
            },
        ],
    })
}

/// A mipmapped sRGB texture of `image` and its bind group.
fn texture_bind_group(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    label: &str,
    image: &RgbaImage,
) -> wgpu::BindGroup {
    let texture = create_texture_with_mips(
        device,
        queue,
        label,
        wgpu::TextureFormat::Rgba8UnormSrgb,
        &mip_chain(image),
    );
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some(label),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
        ],
    })
}

fn create_uniforms(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    stride: u64,
    capacity: usize,
) -> (wgpu::Buffer, wgpu::BindGroup) {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("skinned draw uniforms"),
        size: stride * capacity as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("skinned draw uniforms"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: &buffer,
                offset: 0,
                size: wgpu::BufferSize::new(std::mem::size_of::<DrawUniforms>() as u64),
            }),
        }],
    });
    (buffer, bind_group)
}

fn create_instance_buffer(device: &wgpu::Device, capacity: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("scenery instances"),
        size: (capacity * std::mem::size_of::<PropInstance>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::scene::iso_camera::IsoCamera;

    #[test]
    fn the_uniform_blocks_match_the_shader_layouts() {
        // WGSL: two mat4x4 (64 each), two vec4 (16 each), array<mat4x4, MAX_JOINTS>.
        assert_eq!(
            std::mem::size_of::<DrawUniforms>(),
            64 * 2 + 16 * 2 + 64 * MAX_JOINTS
        );
        assert_eq!(std::mem::offset_of!(DrawUniforms, light), 128);
        assert_eq!(std::mem::offset_of!(DrawUniforms, joints), 160);
        let source = include_str!("../../../shaders/skinned.wgsl");
        assert!(source.contains(&format!("const MAX_JOINTS: u32 = {MAX_JOINTS}u;")));
        // The scenery: two mat4x4 and nine vec4 (props.wgsl and ground.wgsl alike).
        assert_eq!(std::mem::size_of::<PropsUniforms>(), 64 * 2 + 16 * 9);
        assert_eq!(std::mem::offset_of!(PropsUniforms, map), 160);
        assert_eq!(std::mem::offset_of!(PropsUniforms, square_color), 192);
        assert_eq!(std::mem::offset_of!(PropsUniforms, sight), 208);
        assert_eq!(std::mem::offset_of!(PropsUniforms, wind), 224);
        assert_eq!(std::mem::offset_of!(PropsUniforms, ring), 240);
        assert_eq!(std::mem::offset_of!(PropsUniforms, ring_color), 256);
        for source in [
            include_str!("../../../shaders/props.wgsl"),
            include_str!("../../../shaders/ground.wgsl"),
        ] {
            assert!(source.contains("    square_color: vec4<f32>,\n"));
            assert!(source.contains("    sight: vec4<f32>,\n"));
            assert!(source.contains("    wind: vec4<f32>,\n"));
            assert!(source.contains("    ring: vec4<f32>,\n    ring_color: vec4<f32>,\n}"));
        }
        // The pages of the ground's cache: two mat4x4 and two vec4.
        assert_eq!(std::mem::size_of::<PageUniforms>(), 64 * 2 + 16 * 2);
        assert_eq!(std::mem::offset_of!(PageUniforms, shift), 128);
        let source = include_str!("../../../shaders/ground.wgsl");
        assert!(source.contains(
            "struct Page {\n    // The cameras the sharp page and the one around it were drawn by.\n    \
             sharp_from_world: mat4x4<f32>,\n    around_from_world: mat4x4<f32>,\n"
        ));
        let square = GroundSquare {
            corner: Vec2::new(3.0, 4.0),
            height: 2.5,
            side: 1.0,
            width: 0.05,
            color: [0.5, 0.25, 0.125],
        };
        let view = SceneView {
            sight_slant: Vec2::new(0.75, 0.5),
            ground_square: Some(square),
            wind: Vec2::new(0.6, 0.8),
            wind_time: 12.5,
            ..SceneView::default()
        };
        let uniforms = PropsUniforms::new(&view, &SceneLight::default());
        assert_eq!(uniforms.square, [3.0, 4.0, 1.0, 0.05]);
        assert_eq!(uniforms.square_color, [0.5, 0.25, 0.125, 1.0]);
        assert_eq!(uniforms.sight, [0.75, 0.5, 2.5, 0.0]);
        assert_eq!(uniforms.wind, [0.6, 0.8, 12.5, 0.0]);
        let hidden = PropsUniforms::new(&SceneView::default(), &SceneLight::default());
        assert_eq!(hidden.square_color[3], 0.0);
        assert_eq!(hidden.ring_color[3], 0.0);
        assert_eq!(hidden.map[3], 0.0, "no fog of war unless asked");
        let fogged = SceneView {
            fog: true,
            ..SceneView::default()
        };
        assert_eq!(
            PropsUniforms::new(&fogged, &SceneLight::default()).map[3],
            1.0
        );
        let ring = GroundRing {
            center: Vec2::new(5.5, 6.5),
            radius: 0.4,
            angle: 1.25,
            color: [1.0, 0.75, 0.25],
        };
        let view = SceneView {
            ground_ring: Some(ring),
            ..SceneView::default()
        };
        let uniforms = PropsUniforms::new(&view, &SceneLight::default());
        assert_eq!(uniforms.ring, [5.5, 6.5, 0.4, 1.25]);
        assert_eq!(uniforms.ring_color, [1.0, 0.75, 0.25, 1.0]);
    }

    #[test]
    fn vertex_and_instance_layouts_match_the_attributes() {
        // Locations 0..6: position, normal, color, uv, texture weight, joints, weights.
        assert_eq!(
            std::mem::size_of::<SkinnedVertex>(),
            12 * 3 + 8 + 4 + 4 + 16
        );
        assert_eq!(std::mem::offset_of!(SkinnedVertex, uv), 36);
        assert_eq!(std::mem::offset_of!(SkinnedVertex, texture_weight), 44);
        assert_eq!(std::mem::offset_of!(SkinnedVertex, joints), 48);
        assert_eq!(std::mem::offset_of!(SkinnedVertex, weights), 52);
        // Locations 5..10 of the scenery: four matrix columns, the tint, the sway.
        assert_eq!(std::mem::size_of::<PropInstance>(), 16 * 6);
        assert_eq!(std::mem::offset_of!(PropInstance, tint), 64);
        assert_eq!(std::mem::offset_of!(PropInstance, sway), 80);
        // The ground reads none of it but the matrix.
        assert!(
            include_str!("../../../shaders/props.wgsl").contains("@location(10) sway: vec4<f32>,")
        );
        // And 11, a plant's strand, where a figure's vertex has its weights.
        assert!(
            include_str!("../../../shaders/props.wgsl")
                .contains("@location(11) strand: vec4<f32>,")
        );
        // Still copies stay still; a swaying one keeps its top's height inverted.
        let still = PropInstance::new(Mat4::IDENTITY, [1.0; 4]);
        assert_eq!(still.sway, [0.0; 4]);
        assert_eq!(still.swaying(0.0, 1.0, 2.0).sway, [0.0; 4]);
        assert_eq!(still.swaying(0.25, 1.0, 2.0).sway, [0.25, 1.0, 0.5, 0.0]);
        assert_eq!(
            still.swaying(0.25, 1.0, 2.0).by_blades().sway,
            [0.25, 1.0, 0.5, 1.0]
        );
        // The uniform block fits the smallest binding size every adapter allows.
        assert!(std::mem::size_of::<DrawUniforms>() <= 16 * 1024);
    }

    #[test]
    fn draws_keep_their_own_joints_and_unused_ones_are_identity() {
        let mut frame = SceneFrame::default();
        let a = [Mat4::from_translation(Vec3::X); 2];
        let b = [Mat4::from_translation(Vec3::Y); 3];
        frame.push(ModelId(0), Mat4::IDENTITY, Mat4::IDENTITY, &a);
        frame.push(ModelId(1), Mat4::IDENTITY, Mat4::IDENTITY, &b);
        assert_eq!(frame.draws[0].joints, 0..2);
        assert_eq!(frame.draws[1].joints, 2..5);
        let second = &frame.draws[1];
        let uniforms =
            DrawUniforms::new(second, &frame.light, &frame.joints[second.joints.clone()]);
        assert_eq!(uniforms.joints[2], b[2].to_cols_array_2d());
        assert_eq!(uniforms.joints[3], Mat4::IDENTITY.to_cols_array_2d());
        let light = Vec3::from_slice(&uniforms.light[..3]);
        assert!((light.length() - 1.0).abs() < 1e-6);
        // More joints than the shader holds are cut off, not overrun.
        frame.push(
            ModelId(0),
            Mat4::IDENTITY,
            Mat4::IDENTITY,
            &[Mat4::IDENTITY; MAX_JOINTS + 5],
        );
        assert_eq!(frame.draws[2].joints.len(), MAX_JOINTS);
        frame.clear();
        assert!(frame.is_empty() && frame.joints.is_empty());
    }

    #[test]
    fn consecutive_copies_of_a_model_share_a_batch() {
        let mut frame = SceneFrame::default();
        let copy = PropInstance::new(Mat4::IDENTITY, [1.0; 4]);
        frame.push_props(ModelId(3), [copy; 2]);
        frame.push_props(ModelId(3), [copy]);
        frame.push_props(ModelId(4), [copy]);
        frame.push_props(ModelId(5), []);
        frame.push_props(ModelId(3), [copy]);
        let batches: Vec<(usize, Range<u32>)> = frame
            .batches
            .iter()
            .map(|batch| (batch.model.0, batch.instances.clone()))
            .collect();
        assert_eq!(batches, [(3, 0..3), (4, 3..4), (3, 4..5)]);
        assert!(!frame.is_empty());
    }

    fn validate(source: &str) {
        let module = match naga::front::wgsl::parse_str(source) {
            Ok(module) => module,
            Err(error) => panic!("{}", error.emit_to_string(source)),
        };
        let mut validator = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        );
        if let Err(error) = validator.validate(&module) {
            panic!("{}", error.emit_to_string(source));
        }
    }

    #[test]
    fn the_shaders_parse_and_validate() {
        validate(include_str!("../../../shaders/skinned.wgsl"));
        validate(include_str!("../../../shaders/props.wgsl"));
        validate(include_str!("../../../shaders/ground.wgsl"));
    }

    #[test]
    fn the_ground_cache_keeps_through_the_overlays_but_not_the_camera() {
        // A frame of the ground, standing `ground` across, and a bush.
        let frame = |view: SceneView, ground: Vec3| {
            let mut frame = SceneFrame {
                view,
                ..SceneFrame::default()
            };
            let copy = PropInstance::new(Mat4::from_translation(ground), [1.0; 4]);
            frame.push_ground(ModelId(0), copy);
            frame.push_props(ModelId(1), [PropInstance::new(Mat4::IDENTITY, [1.0; 4])]);
            frame
        };
        let view = SceneView {
            clip_from_world: Mat4::from_scale(Vec3::new(0.25, 0.3, 0.02)),
            ..SceneView::default()
        };
        let key = GroundKey::new(&frame(view, Vec3::ZERO), 3);
        assert_eq!(key.ground.len(), 1, "the ground's copies only");

        // What the cover draws over the cache never calls for a new one.
        let overlaid = SceneView {
            ground_square: Some(GroundSquare {
                corner: Vec2::new(2.0, 3.0),
                height: 1.5,
                side: 1.0,
                width: 0.05,
                color: [1.0; 3],
            }),
            ground_ring: Some(GroundRing {
                center: Vec2::new(2.5, 3.5),
                radius: 0.4,
                angle: 0.75,
                color: [1.0; 3],
            }),
            wind_time: 42.0,
            ..view
        };
        let mut swaying = frame(overlaid, Vec3::ZERO);
        swaying.push_props(ModelId(1), [PropInstance::new(Mat4::IDENTITY, [0.5; 4])]);
        assert_eq!(GroundKey::new(&swaying, 3), key);

        // A turned camera, a moved ground or another change to it does.
        let turned = SceneView {
            light_from_world: Mat4::from_rotation_y(0.5),
            ..view
        };
        assert_ne!(GroundKey::new(&frame(turned, Vec3::ZERO), 3), key);
        assert_ne!(GroundKey::new(&frame(view, Vec3::Y), 3), key);
        assert_ne!(GroundKey::new(&frame(view, Vec3::ZERO), 4), key);
    }

    /// A camera over a map 48 tiles across, seen by a `size` 3D layer.
    fn map_camera(size: [u32; 2]) -> IsoCamera {
        let mut camera = IsoCamera::new(
            Vec2::splat(48.0),
            Vec2::new(size[0] as f32, size[1] as f32),
            40.0,
            10.0,
            120.0,
        );
        camera.set_yaw(0.9);
        camera
    }

    /// The ground cache's key for a frame of the ground seen by `camera`, with the
    /// renderer's ground changes at `changes`.
    fn ground_key(camera: &IsoCamera, changes: u64) -> GroundKey {
        let view = SceneView {
            clip_from_world: camera.clip_from_world(),
            light_from_world: camera.view_rotation(),
            ..SceneView::default()
        };
        let mut frame = SceneFrame {
            view,
            ..SceneFrame::default()
        };
        frame.push_ground(ModelId(0), PropInstance::new(Mat4::IDENTITY, [1.0; 4]));
        GroundKey::new(&frame, changes)
    }

    #[test]
    fn a_pan_moves_the_ground_cache_by_whole_pixels() {
        let size = [1902, 1033];
        let mut camera = map_camera(size);
        let key = |camera: &IsoCamera| ground_key(camera, 1);
        let point = Vec3::new(20.0, 0.7, 30.0);
        let (before, seen) = (key(&camera), camera.point_to_screen(point));

        camera.pan_screen(Vec2::new(37.3, -12.6));
        let after = key(&camera);
        let shift = after.shift_since(&before, size).expect("a pan");
        let moved = camera.point_to_screen(point) - seen;
        assert_eq!(
            shift.pixels,
            [moved.x.round() as i32, moved.y.round() as i32]
        );
        assert!(moved.abs_diff_eq(moved.round(), 1e-2), "{moved}");

        // A zoom, a turn, a pan past the picture or a changed ground draws it all again.
        let mut zoomed = camera;
        zoomed.zoom_at(Vec2::new(500.0, 400.0), 50.0);
        assert_eq!(key(&zoomed).shift_since(&after, size), None);
        let mut turned = camera;
        turned.set_yaw(1.0);
        assert_eq!(key(&turned).shift_since(&after, size), None);
        assert_eq!(after.shift_since(&before, [16, 16]), None);
        let mut changed = after.clone();
        changed.changes += 1;
        assert_eq!(changed.shift_since(&before, size), None);
    }

    #[test]
    fn the_last_sharp_ground_stays_while_the_next_is_drawn() {
        let size = [800, 600];
        let camera = map_camera(size);
        let key = ground_key(&camera, 1);
        let around = |key: &GroundKey| key.widened(AROUND_SPAN);
        let band = |around, anew| Redraw::Band { around, anew };
        let drawing = |ground: GroundKey, around| {
            Some(Drawing {
                ground,
                band: 3,
                around,
            })
        };
        // Nothing drawn yet: drawn whole; then its surroundings are made ready.
        let mut shown = Shown::default();
        assert_eq!(shown.plan(&key, size), Redraw::Full);
        shown.sharp = Some(key.clone());
        assert_eq!(shown.plan(&key, size), band(true, true));
        shown.drawing = drawing(around(&key), true);
        assert_eq!(shown.plan(&key, size), band(true, false));
        shown.drawing = None;
        shown.around = Some(around(&key));
        assert_eq!(shown.plan(&key, size), Redraw::Keep);

        // A pan moves the picture; once at rest its surroundings follow, if it went far.
        let panned = |right: f32| {
            let mut panned = camera;
            panned.pan_screen(Vec2::new(right, -7.0));
            ground_key(&panned, 1)
        };
        assert!(matches!(shown.plan(&panned(300.0), size), Redraw::Shift(_)));
        shown.sharp = Some(panned(20.0));
        assert_eq!(shown.plan(&panned(20.0), size), Redraw::Keep);
        shown.sharp = Some(panned(300.0));
        assert_eq!(shown.plan(&panned(300.0), size), band(true, true));
        shown.sharp = Some(key.clone());

        // A zoom or a changed ground: the next picture is drawn band by band, whatever
        // else was being drawn, and goes on as the camera does.
        let zoomed = |zoom: f32| {
            let mut camera = camera;
            camera.zoom_at(Vec2::new(400.0, 300.0), zoom);
            ground_key(&camera, 1)
        };
        assert_eq!(shown.plan(&zoomed(60.0), size), band(false, true));
        assert_eq!(shown.plan(&ground_key(&camera, 2), size), band(false, true));
        shown.drawing = drawing(around(&key), true);
        assert_eq!(shown.plan(&zoomed(60.0), size), band(false, true));
        shown.drawing = drawing(zoomed(60.0), false);
        assert_eq!(shown.plan(&zoomed(70.0), size), band(false, false));
        assert_eq!(shown.plan(&zoomed(24.0), size), band(false, true));
        // Past the surroundings, or after a jump, there is nothing to show meanwhile.
        assert_eq!(shown.plan(&zoomed(19.0), size), Redraw::Full);
        let mut elsewhere = camera;
        elsewhere.look_at(Vec2::new(4.0, 4.0));
        assert_eq!(shown.plan(&ground_key(&elsewhere, 1), size), Redraw::Full);
    }

    #[test]
    fn the_next_ground_is_drawn_for_where_the_camera_is_heading() {
        let camera = map_camera([800, 600]);
        let zoomed = |zoom: f32| {
            let mut camera = camera;
            camera.zoom_at(Vec2::new(400.0, 300.0), zoom);
            ground_key(&camera, 1)
        };
        let key = zoomed(40.0);
        assert_eq!(key.next_towards(None), key);
        // Zooming out: from there all is seen on the way, too.
        assert_eq!(key.next_towards(Some(&zoomed(20.0))), zoomed(20.0));
        assert!(key.covered_by(&zoomed(20.0)) && !zoomed(20.0).covered_by(&key));
        // Zooming in: it covers the view from the middle of the way on.
        let next = key.next_towards(Some(&zoomed(90.0)));
        let reach = |zoom: f32| zoomed(zoom).reach_on(&next).expect("a camera");
        assert!((reach(60.0) - 1.0).abs() < 0.02, "{}", reach(60.0));
        assert!((zoomed(90.0).pixels_of(&next) - 1.0 / 1.5).abs() < 0.01);
        // A frame tells where its camera is heading.
        let mut frame = SceneFrame::default();
        assert_eq!(GroundKey::heading(&frame, 1), None);
        frame.heading = Some(SceneCamera {
            clip_from_world: camera.clip_from_world(),
            light_from_world: camera.view_rotation(),
            sight_slant: Vec2::X,
            light_direction: Vec3::Y,
        });
        let heading = GroundKey::heading(&frame, 1).expect("a heading");
        assert_eq!(
            heading.uniforms.clip_from_world,
            camera.clip_from_world().to_cols_array_2d()
        );
        assert_eq!(heading.uniforms.sight, [1.0, 0.0, 0.0, 0.0]);
    }

    #[test]
    fn a_view_knows_how_far_out_it_lies_on_a_picture() {
        let size = [800, 600];
        let camera = map_camera(size);
        let reach = |camera: &IsoCamera, page: &IsoCamera| {
            ground_key(camera, 1)
                .reach_on(&ground_key(page, 1))
                .expect("a camera over the ground")
        };
        assert!((reach(&camera, &camera) - 1.0).abs() < 1e-4);
        // Half the zoom shows twice as much of the ground, twice the zoom half.
        for (zoom, expected) in [(20.0, 2.0), (80.0, 0.5)] {
            let mut zoomed = camera;
            zoomed.zoom_at(Vec2::new(400.0, 300.0), zoom);
            assert!((reach(&zoomed, &camera) - expected).abs() < 0.01, "{zoom}");
        }
        // A pan by half the width reaches half a view past the edge.
        let mut panned = camera;
        panned.pan_screen(Vec2::new(400.0, 0.0));
        assert!((reach(&panned, &camera) - 2.0).abs() < 0.01);
        // The picture around the view shows twice as much.
        let key = ground_key(&camera, 1);
        let on_wide = (key.reach_on(&key.widened(AROUND_SPAN))).expect("a camera over the ground");
        assert!((on_wide - 1.0 / AROUND_SPAN).abs() < 1e-4);
        // No camera: nothing to tell.
        let mut flat = key.clone();
        flat.uniforms.clip_from_world = [[0.0; 4]; 4];
        assert_eq!(flat.reach_on(&key), None);
    }

    #[test]
    fn a_picture_is_drawn_band_by_band_over_every_row_once() {
        for height in [1, 7, 8, 9, 600, 1033] {
            let mut next = 0;
            for band in 0..PAGE_BANDS {
                let (first, rows) = band_rows(height, band);
                assert_eq!(first, next, "height {height}, band {band}");
                next += rows;
            }
            assert_eq!(next, height);
        }
        // No band takes much more than its share.
        assert!(band_rows(1033, 0).1 <= 1033 / PAGE_BANDS + 1);
    }

    #[test]
    fn a_shift_leaves_bands_at_the_edges_it_moved_away_from() {
        let shift = |right, down| Shift {
            pixels: [right, down],
        };
        // Right and up: the columns at the left, the rows at the bottom beside them.
        assert_eq!(shift(3, -2).exposed([10, 8]), [[0, 0, 3, 8], [3, 6, 7, 2]]);
        // Left and down: the columns at the right, the rows at the top beside them.
        assert_eq!(shift(-4, 5).exposed([10, 8]), [[6, 0, 4, 8], [0, 0, 6, 5]]);
        // Straight down: rows only.
        assert_eq!(shift(0, 1).exposed([10, 8]), [[10, 0, 0, 0], [0, 0, 10, 1]]);
        // Not at all: nothing.
        let none = shift(0, 0).exposed([10, 8]);
        assert!(none.iter().all(|area| area[2] == 0 || area[3] == 0));
    }

    #[test]
    fn the_ground_draws_alone_and_detail_uniforms_match_the_shader() {
        let mut frame = SceneFrame::default();
        let copy = PropInstance::new(Mat4::IDENTITY, [1.0; 4]);
        frame.push_ground(ModelId(0), copy);
        frame.push_props(ModelId(0), [copy]);
        assert_eq!(
            frame.batches.len(),
            2,
            "scenery never joins the ground's batch"
        );
        assert!(frame.batches[0].ground && !frame.batches[1].ground);
    }

    #[test]
    fn ground_detail_packs_its_layers_and_refuses_what_cannot_be_drawn() {
        // WGSL: vec4, array<vec4, 8>, array<vec4, 2>, array<vec4, 2>, array<vec4, 8>.
        assert_eq!(
            std::mem::size_of::<DetailUniforms>(),
            16 * (1 + 2 * MAX_GROUND_LAYERS + 4)
        );
        assert_eq!(std::mem::offset_of!(DetailUniforms, drifts), 144);
        assert_eq!(std::mem::offset_of!(DetailUniforms, fines), 208);
        let source = include_str!("../../../shaders/ground.wgsl");
        assert!(source.contains(&format!("const MAX_LAYERS: i32 = {MAX_GROUND_LAYERS};")));
        let big = RgbaImage::solid(4, 4, [128; 4]);
        let small = RgbaImage::solid(2, 2, [128; 4]);
        let layer = |size| GroundLayer {
            color: &big,
            normal: &big,
            size,
            depth: size * 0.1,
            turn: 1.0,
            glow: size * 0.5,
            drift: 0.0,
            mist: if size > 5.0 { 2.0 } else { 0.0 },
            blades: size * 0.25,
            grain: 1.5,
        };
        let layers: Vec<GroundLayer<'_>> = (1..=6).map(|i| layer(i as f32)).collect();
        let detail = GroundDetail {
            layers: &layers,
            fine: Some([&big, &big]),
            weights: [&small, &small],
            shade: &small,
            brightness: 1.5,
            relief: 2.0,
        };
        assert_eq!(check_ground_detail(&detail), Ok(()));
        let uniforms = DetailUniforms::new(&detail);
        assert_eq!(uniforms.params, [6.0, 1.5, 2.0, 1.0]);
        assert_eq!(uniforms.fines[1], [0.5, 1.0, 0.0, 0.0]);
        assert_eq!(uniforms.layers[1], [2.0, 0.2, 1.0, 1.0]);
        assert_eq!(uniforms.layers[7], [1.0, 0.0, 0.0, 0.0]);
        // The sixth layer's mist, no more than whole.
        assert_eq!(uniforms.mists, [[0.0; 4], [0.0, 1.0, 0.0, 0.0]]);
        assert_eq!(uniforms.drifts, [[0.0; 4]; 2]);

        let odd = [
            layer(1.0),
            GroundLayer {
                normal: &small,
                ..layer(1.0)
            },
        ];
        let too_many = [layer(1.0); MAX_GROUND_LAYERS + 1];
        for layers in [&[][..], &odd[..], &too_many[..]] {
            assert!(check_ground_detail(&GroundDetail { layers, ..detail }).is_err());
        }
        let mismatched = GroundDetail {
            weights: [&small, &big],
            ..detail
        };
        assert!(check_ground_detail(&mismatched).is_err());
        let odd_fine = GroundDetail {
            fine: Some([&big, &small]),
            ..detail
        };
        assert!(check_ground_detail(&odd_fine).is_err());
    }

    /// The ground shader's group 2 matches [`create_detail_layout`]: arrays where the
    /// layout has arrays.
    #[test]
    fn the_ground_shader_binds_what_the_layout_provides() {
        let module = naga::front::wgsl::parse_str(include_str!("../../../shaders/ground.wgsl"))
            .unwrap_or_else(|error| panic!("{error}"));
        let mut found = Vec::new();
        for (_, variable) in module.global_variables.iter() {
            let Some(binding) = &variable.binding else {
                continue;
            };
            if binding.group != 2 {
                continue;
            }
            let kind = match &module.types[variable.ty].inner {
                naga::TypeInner::Image { arrayed: true, .. } => "array",
                naga::TypeInner::Image { arrayed: false, .. } => "texture",
                naga::TypeInner::Sampler { .. } => "sampler",
                _ => "uniform",
            };
            found.push((binding.binding, kind));
        }
        found.sort();
        assert_eq!(
            found,
            [
                (0, "array"),
                (1, "sampler"),
                (2, "array"),
                (3, "array"),
                (4, "sampler"),
                (5, "texture"),
                (6, "uniform"),
            ]
        );
    }
}
