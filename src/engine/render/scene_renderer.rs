//! The 3D layer: models drawn into an offscreen target that the UI composites as one
//! image (see `UiRenderer::create_view_texture`).
//!
//! Why offscreen: the 3D world needs a depth buffer and multisampling, and the UI passes
//! have neither. Drawing the world into its own target, cleared to transparent, gives a
//! premultiplied image that the UI places like any sprite, under the HUD and dialogs.
//!
//! The ground and what stands on it are drawn apart. Only the things have edges for
//! multisampling to smooth, and four samples of every pixel of bare ground cost an
//! integrated graphics card milliseconds a frame. So the things are drawn alone with four
//! samples a pixel, hidden by the ground's depth, the ground with one, and the things are
//! laid over it (`shaders/things.wgsl`; it can also smooth the edges of things drawn with
//! one sample a pixel). The price: where the ground hides ground, at the
//! crest of a hill seen from low down, its edge is not smoothed (its rim has faded to black).
//!
//! Two kinds of draws make up the picture:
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
//! How much work goes into all of it is told by a [`SceneQuality`] when the renderer is made.
//!
//! Each model has vertex and index buffers and, per part, the bind group of its texture
//! (mipmapped, sRGB). Textures are shared by key across models (every tree uses the same
//! bark), and parts without one use a 1x1 white texture.
//!
//! The target starts at 1x1 and then matches the surface size, or a set share of it
//! ([`SceneRenderer::set_scale`]; reallocated only when that changes), so a frame without models costs no full-screen buffers. Uniform and
//! instance buffers grow when a frame needs more and are reused after.

use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use bytemuck::{Pod, Zeroable};
use glam::{Affine2, Mat2, Mat4, Vec2, Vec3, Vec4};
use wgpu::util::DeviceExt as _;

use super::FrameTarget;
use super::finish::{FinishedFrame, Finisher};
use super::scene_quality::{Constants, Edges, SceneQuality};
use super::texture::{create_texture_array, create_texture_with_mips, mip_chain};
use crate::engine::assets::RgbaImage;
use crate::engine::model::{MAX_JOINTS, ModelTexture, SkinnedModel, SkinnedVertex};

pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// The silhouettes of the figures with light about them: a channel for each.
const BODIES_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rg8Unorm;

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
    /// The light's color (linear), which everything lit takes on; white leaves the
    /// models' own.
    pub color: Vec3,
}

impl Default for SceneLight {
    fn default() -> Self {
        Self {
            direction: Vec3::new(-0.5, 0.7, 0.5),
            ambient: 0.35,
            rim: 0.08,
            color: Vec3::ONE,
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
    /// The line of sight as a world (x, z) step per unit of height, towards the eye.
    pub sight_slant: Vec2,
    /// Round marks the ground draws over itself, a later one over the earlier; only the
    /// ground with detail draws them.
    pub ground_marks: [Option<GroundMark>; MAX_GROUND_MARKS],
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
    /// Snow flying over a place on the map.
    pub snowstorm: Option<Snowstorm>,
    /// Where on the picture of the frame before (0..1 across and down) was what the ground
    /// shows at a place of this one, for blurring what moves; `None`: it did not move.
    pub ground_since: Option<Affine2>,
}

impl Default for SceneView {
    fn default() -> Self {
        Self {
            clip_from_world: Mat4::IDENTITY,
            light_from_world: Mat4::IDENTITY,
            map_size: Vec2::ZERO,
            edge_fade: 0.0,
            sight_slant: Vec2::ZERO,
            ground_marks: [None; MAX_GROUND_MARKS],
            wind: Vec2::X,
            wind_time: 0.0,
            fog: false,
            reach: false,
            snowstorm: None,
            ground_since: None,
        }
    }
}

/// Snow flying on [`SceneView::wind`] over a round place on the ground, which darkens
/// under it (`shaders/snowfall.wgsl`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Snowstorm {
    /// World (x, z) of its middle.
    pub center: Vec2,
    /// World height of the ground under it.
    pub ground: f32,
    /// World units from its middle to its rim.
    pub radius: f32,
    /// How strongly it blows, 0..1.
    pub strength: f32,
    /// Seconds it has blown: the flakes' places follow from it.
    pub age: f32,
    /// How many flakes fly in it.
    pub flakes: u32,
    /// Screen pixels per world unit: from afar flakes are drawn no thinner than they can
    /// be seen.
    pub zoom: f32,
}

/// Most round marks the ground shows at once.
pub const MAX_GROUND_MARKS: usize = 3;

/// A round mark painted on the ground straight below a point (so it follows the slopes):
/// the picture set by [`SceneRenderer::set_ground_mark`], turned, in two colors.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GroundMark {
    /// World (x, z) of its middle.
    pub center: Vec2,
    /// Half the picture's side, world units; the picture shows within this circle.
    pub radius: f32,
    /// Its turn, radians, clockwise seen from above.
    pub angle: f32,
    /// Linear colors, shown unlit, and how much of the ground each covers: the one within
    /// and the one at its rim.
    pub colors: [[f32; 4]; 2],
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
    /// 1 when it bends blade by blade (see [`Self::by_blades`]). Of a still copy dug into
    /// the ground (see [`Self::dug_in`]): y, how deep; z, 1 / how much of it is above.
    pub sway: [f32; 4],
    /// The snow lying on it (see [`Self::under_snow`]): rgb, its color; w, how much of it
    /// (0: none).
    pub snow: [f32; 4],
}

impl PropInstance {
    pub fn new(world_from_model: Mat4, tint: [f32; 4]) -> Self {
        Self {
            world_from_model: world_from_model.to_cols_array_2d(),
            tint,
            sway: [0.0; 4],
            snow: [0.0; 4],
        }
    }

    /// Snow of `color` (linear) lies on the copy where its surface faces up, in uneven
    /// caps (`shaders/props.wgsl`): the more of it (`amount`, 0..1), the steeper the sides
    /// it holds on.
    pub fn under_snow(mut self, amount: f32, color: [f32; 3]) -> Self {
        let [r, g, b] = color;
        self.snow = [r, g, b, amount.clamp(0.0, 1.0)];
        self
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

    /// A still copy, `top` model units high, stands `depth` of them deep in the ground: the
    /// ground climbs its foot unevenly and shades it (`shaders/props.wgsl`).
    pub fn dug_in(mut self, depth: f32, top: f32) -> Self {
        let above = top - depth;
        if self.sway[0] <= 0.0 && depth > 0.0 && above > 1e-6 {
            self.sway = [0.0, depth, 1.0 / above, 0.0];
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

/// How a figure crumbles away: raggedly, from its top down, the edges of what is left
/// glowing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Crumbling {
    /// How much of it is gone (0..1).
    pub gone: f32,
    /// The color its edges glow in (linear; black: they do not).
    pub glow: [f32; 3],
    /// What takes a point of the model (x, y, z, 1) to its height there: 0 at the feet, 1
    /// at the top.
    pub height: Vec4,
}

/// What is out of the ordinary about how a figure is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Look {
    /// The light on it is multiplied by this (linear).
    pub tint: [f32; 3],
    /// It is whole unless it is crumbling away.
    pub crumbling: Option<Crumbling>,
    /// Light about its outline, which singles it out; at most [`MAX_HALOS`] of a frame's
    /// figures have it.
    pub halo: Option<Halo>,
}

/// Most figures of a frame with light about them.
pub const MAX_HALOS: usize = 2;

/// Light about a figure (see `shaders/glow.wgsl`), over whatever stands beside it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Halo {
    /// Linear color, shown unlit.
    pub color: [f32; 3],
    /// Pixels it reaches from the figure.
    pub reach: f32,
    /// The figure's pixels on the screen, generously: left, top, right, bottom.
    pub bounds: [f32; 4],
}

impl Default for Look {
    fn default() -> Self {
        Self {
            tint: [1.0; 3],
            crumbling: None,
            halo: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct SceneDraw {
    model: ModelId,
    clip_from_model: Mat4,
    light_from_model: Mat4,
    look: Look,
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
    /// 0.5·n + 0.5; blue: how much of the surface is grass, which `grain` leaves alone;
    /// alpha: the height, 0 the surface's lowest place and 1 its highest (what sticks out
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
    /// How strongly the fine grain shows on it (0..1): see [`GroundDetail::fine`].
    pub grain: f32,
}

/// The ground's surfaces and where each of them lies (see `shaders/ground.wgsl`).
#[derive(Debug, Clone, Copy)]
pub struct GroundDetail<'a> {
    /// 1..=[`MAX_GROUND_LAYERS`] layers, every image the size of the first layer's color.
    pub layers: &'a [GroundLayer<'a>],
    /// A texture that sharpens the layers seen from close by, the grain of soil and stone,
    /// the size of the layers' images. Red: half how light it is against its surroundings;
    /// green, blue: the normal's x and y as in [`GroundLayer::normal`].
    pub fine: Option<&'a RgbaImage>,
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
    /// x: layer count; y: brightness; z: relief; w: 1 with a fine texture.
    params: [f32; 4],
    /// Each layer's size, depth, turn and glow.
    layers: [[f32; 4]; MAX_GROUND_LAYERS],
    /// Each layer's drift and mist, four layers per entry.
    drifts: [[f32; 4]; 2],
    mists: [[f32; 4]; 2],
    /// Each layer's grain, four layers per entry.
    grains: [[f32; 4]; 2],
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
            grains: [[0.0; 4]; 2],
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
            uniforms.grains[index / 4][index % 4] = layer.grain.clamp(0.0, 1.0);
        }
        uniforms
    }
}

/// Why a model of `vertices` and `indices` cannot be uploaded to a device whose buffers
/// hold at most `most` bytes, if it cannot: wgpu panics on a larger one. The game's models
/// are far smaller; one this large was not made light for the game.
fn check_model_size(vertices: usize, indices: usize, most: u64) -> Result<(), String> {
    let bytes = |count: usize, each: usize| count as u64 * each as u64;
    let needed = bytes(vertices, std::mem::size_of::<SkinnedVertex>())
        .max(bytes(indices, std::mem::size_of::<u32>()));
    if needed <= most {
        return Ok(());
    }
    Err(format!(
        "too large: {} triangles, {vertices} vertices need a buffer of {} MiB, the graphics \
         card takes {} MiB at most; make the model lighter",
        indices / 3,
        needed.div_ceil(1 << 20),
        most >> 20,
    ))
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
    if let Some(image) = detail.fine
        && (image.width, image.height) != side
    {
        return Err(format!(
            "the fine ground texture is {}x{}, the layers {}x{}",
            image.width, image.height, side.0, side.1
        ));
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
    /// Which of the draws come first before all the rest, and their light (see
    /// [`Self::begin_front`]).
    front: Option<(usize, SceneLight)>,
}

impl SceneFrame {
    pub fn clear(&mut self) {
        self.front = None;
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
        look: Look,
    ) {
        let start = self.joints.len();
        self.joints
            .extend_from_slice(&joints[..joints.len().min(MAX_JOINTS)]);
        self.draws.push(SceneDraw {
            model,
            clip_from_model,
            light_from_model,
            look,
            joints: start..self.joints.len(),
        });
    }

    /// The skinned models queued from here on stand apart from all queued before: in
    /// `light`, in a picture of their own ([`SceneRenderer::front_view`]), so that the UI
    /// can lay something between the two.
    pub fn begin_front(&mut self, light: SceneLight) {
        self.front = Some((self.draws.len(), light));
    }

    /// Where the draws in front begin; past the last if there are none.
    fn front_from(&self) -> usize {
        self.front.map_or(self.draws.len(), |(from, _)| from)
    }

    /// The figures with light about them, each with its draw's index.
    fn halos(&self) -> impl Iterator<Item = (usize, Halo)> + '_ {
        (self.draws.iter().enumerate())
            .filter_map(|(index, draw)| Some((index, draw.look.halo?)))
            .take(MAX_HALOS)
    }

    /// The light on the draw `index`.
    fn light_on(&self, index: usize) -> &SceneLight {
        match &self.front {
            Some((from, light)) if index >= *from => light,
            _ => &self.light,
        }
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
    height: [f32; 4],
    /// The glow of the edges, and how much is gone.
    crumbling: [f32; 4],
    joints: [[[f32; 4]; 4]; MAX_JOINTS],
}

impl DrawUniforms {
    fn new(draw: &SceneDraw, light: &SceneLight, joints: &[Mat4]) -> Self {
        let Look {
            tint, crumbling, ..
        } = draw.look;
        let [r, g, b, rim] = surface(light);
        let mut uniforms = Self {
            clip_from_model: draw.clip_from_model.to_cols_array_2d(),
            light_from_model: draw.light_from_model.to_cols_array_2d(),
            light: light_vector(light),
            surface: [r * tint[0], g * tint[1], b * tint[2], rim],
            height: crumbling.map_or([0.0; 4], |one| one.height.to_array()),
            crumbling: crumbling.map_or([0.0; 4], |one| {
                let [r, g, b] = one.glow;
                [r, g, b, one.gone.clamp(0.0, 1.0)]
            }),
            joints: [Mat4::IDENTITY.to_cols_array_2d(); MAX_JOINTS],
        };
        for (slot, joint) in uniforms.joints.iter_mut().zip(joints) {
            *slot = joint.to_cols_array_2d();
        }
        uniforms
    }
}

/// The uniform `lights` of `shaders/glow.wgsl`, one of its entries.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
struct HaloUniforms {
    /// The pixels it may reach: left, top, right, bottom.
    bounds: [f32; 4],
    /// Its color, and the channel of its figure's silhouette.
    color: [f32; 4],
    /// The target's size, how far it reaches, unused.
    size: [f32; 4],
}

impl HaloUniforms {
    /// `halo` about the figure in `channel` of the silhouettes, on a target of `size` with
    /// `grid` pixels to a screen pixel.
    fn new(halo: &Halo, channel: usize, size: [u32; 2], grid: Vec2) -> Self {
        let [width, height] = size.map(|side| side as f32);
        // The outline and the blur's last samples lie within the reach.
        let reach = (halo.reach * grid.y).max(1.0);
        let [left, top, right, bottom] = halo.bounds;
        let (left, right) = (left * grid.x, right * grid.x);
        let (top, bottom) = (top * grid.y, bottom * grid.y);
        let [r, g, b] = halo.color;
        Self {
            bounds: [
                (left - reach).clamp(0.0, width),
                (top - reach).clamp(0.0, height),
                (right + reach).clamp(0.0, width),
                (bottom + reach).clamp(0.0, height),
            ],
            color: [r, g, b, channel as f32],
            size: [width, height, reach, 0.0],
        }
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
    /// The sight slant (x, z), unused, a 1 to show the reach.
    sight: [f32; 4],
    /// The wind's direction (x, z), its time (seconds), unused.
    wind: [f32; 4],
    /// The ground's round marks, each one's middle x, z, radius (0: not shown) and angle,
    /// and its two colors.
    marks: [[f32; 4]; 3 * MAX_GROUND_MARKS],
    /// The snowstorm: middle x, z, radius, strength (0: none); and the ground's height
    /// under it, its age, the zoom, how many copies are drawn.
    storm: [f32; 4],
    storm_flight: [f32; 4],
}

impl PropsUniforms {
    fn new(view: &SceneView, light: &SceneLight) -> Self {
        let mut marks = [[0.0; 4]; 3 * MAX_GROUND_MARKS];
        for (slot, mark) in marks.as_chunks_mut().0.iter_mut().zip(&view.ground_marks) {
            if let Some(mark) = mark {
                let [within, rim] = mark.colors;
                let place = [mark.center.x, mark.center.y, mark.radius, mark.angle];
                *slot = [place, within, rim];
            }
        }
        Self {
            clip_from_world: view.clip_from_world.to_cols_array_2d(),
            light_from_world: view.light_from_world.to_cols_array_2d(),
            light: light_vector(light),
            surface: surface(light),
            map: [
                view.map_size.x,
                view.map_size.y,
                view.edge_fade,
                if view.fog { 1.0 } else { 0.0 },
            ],
            sight: [
                view.sight_slant.x,
                view.sight_slant.y,
                0.0,
                if view.reach { 1.0 } else { 0.0 },
            ],
            wind: [view.wind.x, view.wind.y, view.wind_time, 0.0],
            marks,
            storm: view.snowstorm.map_or([0.0; 4], |storm| {
                [
                    storm.center.x,
                    storm.center.y,
                    storm.radius.max(0.01),
                    storm.strength.clamp(0.0, 1.0),
                ]
            }),
            storm_flight: view.snowstorm.map_or([0.0; 4], |storm| {
                [storm.ground, storm.age, storm.zoom, storm.flakes as f32]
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
        uniforms.sight[3] = 0.0;
        uniforms.wind = [0.0; 4];
        uniforms.marks = [[0.0; 4]; 3 * MAX_GROUND_MARKS];
        uniforms.storm = [0.0; 4];
        uniforms.storm_flight = [0.0; 4];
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

    /// The ground to draw at once when nothing drawn shows this frame's view: the one the
    /// camera goes to (`heading`), if that shows it, or else enough around it to show the way
    /// there, so that the next frames need no other whole picture.
    fn at_once(&self, heading: Option<&GroundKey>) -> GroundKey {
        let Some(heading) = heading else {
            return self.clone();
        };
        if self.covered_by(heading) {
            return heading.clone();
        }
        match heading.reach_on(self) {
            Some(reach) if reach > COVERED => self.widened(reach.min(AROUND_SPAN)),
            _ => self.clone(),
        }
    }

    /// Whether the picture of `page` is a good one of the ground around this frame's view.
    fn amid(&self, page: &GroundKey) -> bool {
        page.changes == self.changes
            && page.uniforms.light_from_world == self.uniforms.light_from_world
            && self
                .reach_on(page)
                .is_some_and(|reach| AROUND_FITS.contains(&reach))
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

/// How the sharp picture of the ground follows a frame (see [`Shown::plan`]).
#[derive(Debug, Clone, Copy, PartialEq)]
enum Redraw {
    /// It is the frame's ground.
    Keep,
    /// The camera panned: the picture moves, and the ground is drawn where it does not
    /// reach.
    Shift(Shift),
    /// Anything but a pan changes the view (a zoom, a turn, spreading lands): the next
    /// picture is drawn a band of rows a frame (see [`band_rows`]) and shows once whole.
    /// The last stays meanwhile, laid on the ground where it was drawn, and beyond its
    /// edges the one around it shows.
    Band {
        /// Whatever was being drawn is given up.
        anew: bool,
    },
    /// The picture is drawn whole at once: there is nothing to show meanwhile (the first
    /// frame, a jump).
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
/// that is drawn anew; just drawn it is `1.0 / AROUND_SPAN`.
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
}

impl Drawing {
    fn new(ground: GroundKey) -> Self {
        Self { ground, band: 0 }
    }
}

/// What the pages of the ground's cache show.
#[derive(Debug, Default)]
struct Shown {
    /// The ground of the sharp picture; `None` until drawn.
    sharp: Option<GroundKey>,
    /// The ground of the picture around it.
    around: Option<GroundKey>,
    /// The next of each, while it is being drawn.
    next_sharp: Option<Drawing>,
    next_around: Option<Drawing>,
}

impl Shown {
    /// How the sharp picture, `size` big, follows a frame whose ground is `key`. Whatever
    /// moves keeps moving smoothly: but for a jump no frame bears the cost of a whole
    /// picture.
    fn plan(&self, key: &GroundKey, size: [u32; 2]) -> Redraw {
        let Some(sharp) = &self.sharp else {
            return Redraw::Full;
        };
        if sharp == key {
            return Redraw::Keep;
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
        let of_use = self.next_sharp.as_ref().is_some_and(|drawing| {
            key.reach_on(&drawing.ground)
                .is_some_and(|reach| reach <= AROUND_SPAN)
        });
        Redraw::Band { anew: !of_use }
    }

    /// Whether the picture around the view of `key` needs another band while the sharp one
    /// costs little (at rest, or in a pan: whatever the camera does next finds its
    /// surroundings ready), and whether that begins it `anew`.
    fn plan_around(&self, key: &GroundKey) -> Option<bool> {
        if self.around.as_ref().is_some_and(|around| key.amid(around)) {
            return None;
        }
        let goes_on = (self.next_around.as_ref()).is_some_and(|next| key.amid(&next.ground));
        Some(!goes_on)
    }
}

/// The ground as `fs_main` of `shaders/ground.wgsl` last drew it (see Cache there), in pages
/// the size of the 3D layer: two for the sharp picture and two for the ground around the
/// view, one of each showing the last while the next is drawn into the other. They keep
/// colors only: the ground's mesh gives the depth as it is shown. One sample a pixel is
/// enough for the ground, which has no edges but its hills' against the ground behind them.
struct GroundCache {
    size: [u32; 2],
    sharp: [wgpu::TextureView; 2],
    around: [wgpu::TextureView; 2],
    /// Each sharp page with each one around (`[sharp][around]`), the uniforms and the
    /// sampler, for `fs_cover` and `fs_shift` (group 1).
    bind_groups: [[wgpu::BindGroup; 2]; 2],
    /// Their [`PageUniforms`].
    uniforms: wgpu::Buffer,
    /// Which of the sharp pages and which of those around show.
    front: [usize; 2],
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

impl GroundCache {
    fn new(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        color_format: wgpu::TextureFormat,
        size: [u32; 2],
    ) -> Self {
        let pages = |label| {
            [0; 2].map(|_: usize| create_texture_view(device, label, color_format, 1, size))
        };
        let (sharp, around) = (pages("ground cache"), pages("ground around"));
        let uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ground cache pages"),
            size: std::mem::size_of::<PageUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = |sharp: &wgpu::TextureView, around: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("ground cache"),
                layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 7,
                        resource: wgpu::BindingResource::TextureView(sharp),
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
                        resource: wgpu::BindingResource::TextureView(around),
                    },
                ],
            })
        };
        let bind_groups =
            [0, 1].map(|s: usize| [0, 1].map(|a: usize| bind_group(&sharp[s], &around[a])));
        Self {
            size,
            sharp,
            around,
            bind_groups,
            uniforms,
            front: [0; 2],
            shown: Shown::default(),
        }
    }

    /// The pages that show.
    fn showing(&self) -> &wgpu::BindGroup {
        &self.bind_groups[self.front[0]][self.front[1]]
    }

    /// The sharp page to draw the next picture into, and the one around.
    fn next_sharp(&self) -> &wgpu::TextureView {
        &self.sharp[1 - self.front[0]]
    }

    fn next_around(&self) -> &wgpu::TextureView {
        &self.around[1 - self.front[1]]
    }

    /// Shows the sharp page just drawn, which holds `ground`.
    fn show_sharp(&mut self, ground: GroundKey) {
        self.front[0] = 1 - self.front[0];
        self.shown.sharp = Some(ground);
    }

    /// The same for the page around.
    fn show_around(&mut self, ground: GroundKey) {
        self.front[1] = 1 - self.front[1];
        self.shown.around = Some(ground);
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

/// A 2D texture to draw into, `size` big; a color is read from, too.
fn create_texture_view(
    device: &wgpu::Device,
    label: &str,
    format: wgpu::TextureFormat,
    samples: u32,
    size: [u32; 2],
) -> wgpu::TextureView {
    let usage = if format == DEPTH_FORMAT {
        wgpu::TextureUsages::RENDER_ATTACHMENT
    } else {
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING
    };
    // Tests read the pictures back.
    #[cfg(test)]
    let usage = if samples > 1 {
        usage
    } else {
        usage | wgpu::TextureUsages::COPY_SRC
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

/// A pass that draws into `color`; what `depth` holds is of no use after it.
fn begin_pass<'encoder>(
    encoder: &'encoder mut wgpu::CommandEncoder,
    label: &str,
    color: &wgpu::TextureView,
    load: wgpu::LoadOp<wgpu::Color>,
    depth: &wgpu::TextureView,
) -> wgpu::RenderPass<'encoder> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view: color,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load,
                store: wgpu::StoreOp::Store,
            },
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

/// A camera's uniforms with their bind group.
struct Camera {
    uniforms: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
}

/// The ground's own look (`fs_main` of `shaders/ground.wgsl`), as it is drawn into its cache.
struct GroundDraw<'a> {
    pipeline: &'a wgpu::RenderPipeline,
    shift_pipeline: &'a wgpu::RenderPipeline,
    detail: &'a wgpu::BindGroup,
    instances: &'a wgpu::Buffer,
    models: &'a [Option<GpuModel>],
    frame: &'a SceneFrame,
    queue: &'a wgpu::Queue,
    /// The pages' depth.
    depth: &'a wgpu::TextureView,
    size: [u32; 2],
}

impl GroundDraw<'_> {
    /// Draws `ground` into `page`, whole or, with a shift, where `moved` (the pages shown)
    /// leaves it bare.
    fn page(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        camera: &Camera,
        ground: &GroundKey,
        page: &wgpu::TextureView,
        moved: Option<(Shift, &wgpu::BindGroup)>,
    ) {
        let [width, height] = self.size;
        let clear = wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT);
        let mut pass = self.begin(encoder, camera, ground, page, clear);
        match moved {
            Some((shift, shown)) => {
                pass.set_pipeline(self.shift_pipeline);
                pass.set_bind_group(1, shown, &[]);
                pass.draw(0..3, 0..1);
                self.draw(&mut pass, &shift.exposed(self.size));
            }
            None => self.draw(&mut pass, &[[0, 0, width, height]]),
        }
    }

    /// Draws the next band of `drawing` into `page`; true once that is whole.
    fn band(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        camera: &Camera,
        drawing: &mut Drawing,
        page: &wgpu::TextureView,
    ) -> bool {
        let load = if drawing.band == 0 {
            wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
        } else {
            wgpu::LoadOp::Load
        };
        // Each band is drawn whole within its rows: no depth carries over.
        let mut pass = self.begin(encoder, camera, &drawing.ground, page, load);
        let (y, rows) = band_rows(self.size[1], drawing.band);
        self.draw(&mut pass, &[[0, y, self.size[0], rows]]);
        drawing.band += 1;
        drawing.band == PAGE_BANDS
    }

    fn begin<'encoder>(
        &self,
        encoder: &'encoder mut wgpu::CommandEncoder,
        camera: &Camera,
        ground: &GroundKey,
        page: &wgpu::TextureView,
        load: wgpu::LoadOp<wgpu::Color>,
    ) -> wgpu::RenderPass<'encoder> {
        let seen = bytemuck::bytes_of(&ground.uniforms);
        self.queue.write_buffer(&camera.uniforms, 0, seen);
        let mut pass = begin_pass(encoder, "ground cache pass", page, load, self.depth);
        pass.set_bind_group(0, &camera.bind_group, &[]);
        pass
    }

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

/// The light's color, and the rim's strength.
fn surface(light: &SceneLight) -> [f32; 4] {
    let [r, g, b] = light.color.to_array();
    [r, g, b, light.rim]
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

/// The 3D layer's image and what it is drawn with. The ground and what stands on it are
/// drawn apart: only the things have edges to smooth, and four samples of every pixel of the
/// bare ground would cost more than all the rest.
struct SceneTarget {
    size: [u32; 2],
    /// The things alone, premultiplied, with all their samples; and as `shaders/things.wgsl`
    /// reads them.
    things: wgpu::TextureView,
    things_bind_group: wgpu::BindGroup,
    things_depth: wgpu::TextureView,
    /// Silhouettes of the figures with light about them, a channel each; and as
    /// `shaders/glow.wgsl` reads them, with the lights.
    bodies: wgpu::TextureView,
    halo_bind_group: wgpu::BindGroup,
    /// The image: the ground with the things over it.
    layer: wgpu::TextureView,
    /// The image of what stands in front of it all (see [`SceneFrame::begin_front`]).
    front: wgpu::TextureView,
    /// The ground's own depth, single-sampled; for the pages of its cache too.
    ground_depth: wgpu::TextureView,
}

pub struct SceneRenderer {
    color_format: wgpu::TextureFormat,
    quality: SceneQuality,
    /// How large the target is beside the screen (see [`Self::set_scale`]), and the screen's
    /// size.
    scale: f32,
    screen: [u32; 2],
    /// `None` if nothing is done to the picture.
    finisher: Option<Finisher>,
    skinned_pipeline: wgpu::RenderPipeline,
    props_pipeline: wgpu::RenderPipeline,
    /// The ground's own look, into its cache.
    ground_pipeline: wgpu::RenderPipeline,
    /// The ground's mesh among the things: their depth only (`fs_hides`).
    hiding_pipeline: wgpu::RenderPipeline,
    /// The ground's mesh with its look from its cache and the frame's overlays
    /// (`fs_cover`).
    cover_pipeline: wgpu::RenderPipeline,
    /// Moves the ground's cache from page to page as the camera pans (`fs_shift`).
    shift_pipeline: wgpu::RenderPipeline,
    /// The flying snow, over everything else.
    snowfall_pipeline: wgpu::RenderPipeline,
    /// Lays the things over the ground.
    things_pipeline: wgpu::RenderPipeline,
    things_layout: wgpu::BindGroupLayout,
    /// The silhouettes of the figures with light about them, a pipeline for each channel,
    /// and that light.
    body_pipelines: [wgpu::RenderPipeline; MAX_HALOS],
    halo_pipeline: wgpu::RenderPipeline,
    halo_layout: wgpu::BindGroupLayout,
    halo_uniforms: wgpu::Buffer,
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
    /// The same for the cameras a sharp page of the ground's cache and one around the view
    /// are drawn by.
    sharp_camera: Camera,
    around_camera: Camera,
    /// What the player has seen of the map and what is within reach on it, a pair of
    /// bytes a tile (see [`SceneRenderer::set_sight`]); 1x1 until a map sets it.
    sight: wgpu::Texture,
    /// The picture of the ground's round marks (see [`SceneRenderer::set_ground_mark`]);
    /// 1x1 and clear until it is set.
    mark: wgpu::Texture,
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
    /// sample it like its other textures). `quality` stays as it is ([`Edges::Sampled`]
    /// only if the adapter supports as many samples for `color_format` and
    /// [`DEPTH_FORMAT`]).
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        color_format: wgpu::TextureFormat,
        quality: SceneQuality,
    ) -> Self {
        let samples = quality.samples();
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
        // The frame's uniforms, the sight map with its sampler, the round marks' picture.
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
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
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
        // (four matrix columns, a tint, the wind's hold and the snow) per copy. Where a
        // figure's vertex has its weights, a plant's has its strand (see
        // `create_plant_model`).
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
            12 => Float32x4,
        ];
        let opaque = wgpu::ColorTargetState {
            format: color_format,
            blend: None,
            write_mask: wgpu::ColorWrites::ALL,
        };
        let skinned = |label: &str, fragment: &str, color: wgpu::ColorTargetState, samples| {
            create_pipeline(
                device,
                label,
                include_str!("../../../shaders/skinned.wgsl"),
                fragment,
                &[&uniform_layout, &texture_layout],
                &[wgpu::VertexBufferLayout {
                    array_stride: vertex_stride,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &skinned_attributes,
                }],
                color,
                samples,
                &[],
            )
        };
        let skinned_pipeline = skinned("skinned", "fs_main", opaque.clone(), samples);
        let body_pipelines = [wgpu::ColorWrites::RED, wgpu::ColorWrites::GREEN].map(|channel| {
            let bodies = wgpu::ColorTargetState {
                format: BODIES_FORMAT,
                blend: None,
                write_mask: channel,
            };
            skinned("silhouettes", "fs_silhouette", bodies, 1)
        });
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
            opaque.clone(),
            samples,
            &quality.props_constants(),
        );

        let detail_layout = create_detail_layout(device);
        let ground_source = include_str!("../../../shaders/ground.wgsl");
        #[cfg(test)]
        let ground_source = &shader_as_it_is("ground.wgsl", ground_source);
        let ground_constants = quality.ground_constants();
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
            opaque.clone(),
            1,
            &ground_constants,
        );
        let hiding_pipeline = create_pipeline(
            device,
            "ground among the things",
            ground_source,
            "fs_hides",
            &[&props_layout],
            &ground_buffers,
            wgpu::ColorTargetState {
                write_mask: wgpu::ColorWrites::empty(),
                ..opaque.clone()
            },
            samples,
            &ground_constants,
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
            opaque.clone(),
            1,
            &ground_constants,
        );
        let shift_pipeline = create_screen_pipeline(
            device,
            "ground shift",
            ground_source,
            ["vs_cover", "fs_shift"],
            &[&props_layout, &cover_layout],
            color_format,
            None,
        );
        let things_layout = create_things_layout(device, samples);
        let things_pipeline = create_screen_pipeline(
            device,
            "things over the ground",
            include_str!("../../../shaders/things.wgsl"),
            [
                "vs_main",
                match quality.edges {
                    Edges::Rough => "fs_plain",
                    Edges::Smoothed => "fs_smoothed",
                    Edges::Sampled => "fs_sampled",
                },
            ],
            &[&things_layout],
            color_format,
            Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
        );
        let halo_layout = create_halo_layout(device);
        let halo_source = include_str!("../../../shaders/glow.wgsl");
        #[cfg(test)]
        let halo_source = &shader_as_it_is("glow.wgsl", halo_source);
        let halo_pipeline = create_screen_pipeline(
            device,
            "light about figures",
            halo_source,
            ["vs_main", "fs_main"],
            &[&halo_layout],
            color_format,
            Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
        );
        let halo_uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("lights about figures"),
            size: (std::mem::size_of::<HaloUniforms>() * MAX_HALOS) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let snowfall_source = include_str!("../../../shaders/snowfall.wgsl");
        #[cfg(test)]
        let snowfall_source = &shader_as_it_is("snowfall.wgsl", snowfall_source);
        let snowfall_pipeline = create_snowfall_pipeline(
            device,
            snowfall_source,
            &props_layout,
            color_format,
            samples,
            &quality.snowfall_constants(),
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
        // Linear between tile middles, so the edge of what was seen is soft; and between
        // the sizes of the round marks' picture.
        let sight_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("sight sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let sight = create_sight(device, queue, [1, 1], &[[u8::MAX, 0]]);
        let mark = create_mark(device, queue, &RgbaImage::solid(1, 1, [0; 4]));
        let pictures = [&sight, &mark];
        let frame_binding = |uniforms: &wgpu::Buffer| {
            create_props_bind_group(device, &props_layout, uniforms, pictures, &sight_sampler)
        };
        let props_uniforms = frame_uniforms();
        let props_bind_group = frame_binding(&props_uniforms);
        let camera = || {
            let uniforms = frame_uniforms();
            let bind_group = frame_binding(&uniforms);
            Camera {
                uniforms,
                bind_group,
            }
        };
        let (sharp_camera, around_camera) = (camera(), camera());
        let instance_capacity = 256;
        let instance_buffer = create_instance_buffer(device, instance_capacity);
        let parts = TargetParts {
            things_layout: &things_layout,
            halo_layout: &halo_layout,
            halo_uniforms: &halo_uniforms,
            sampler: &sight_sampler,
        };
        let target = SceneTarget::new(device, &parts, color_format, samples, [1, 1]);
        // Texture coordinates outside 0..1 repeat, as FBX textures wrap by default.
        let sampler = quality.sampler(device, "model texture sampler");
        let white = Rc::new(texture_bind_group(
            device,
            queue,
            &texture_layout,
            &sampler,
            "white model texture",
            &[RgbaImage::solid(1, 1, [255; 4])],
        ));
        tracing::info!(?quality, ?color_format, "3D layer ready");
        let finisher = (!quality.finish.is_nothing())
            .then(|| Finisher::new(device, color_format, quality.finish, &target.layer));
        Self {
            color_format,
            quality,
            scale: 1.0,
            screen: [1, 1],
            finisher,
            skinned_pipeline,
            props_pipeline,
            ground_pipeline,
            hiding_pipeline,
            cover_pipeline,
            shift_pipeline,
            snowfall_pipeline,
            things_pipeline,
            things_layout,
            body_pipelines,
            halo_pipeline,
            halo_layout,
            halo_uniforms,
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
            sharp_camera,
            around_camera,
            sight,
            mark,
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

    /// Uploads a skinned model (a figure); the slot of a released model is reused. The
    /// error says why it cannot be uploaded (see [`check_model_size`]), as with the other
    /// kinds of models.
    pub fn create_model(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        model: &SkinnedModel,
    ) -> Result<ModelId, String> {
        self.upload(device, queue, model, model.vertices(), false)
    }

    /// Uploads a model baked into its rest pose, to draw as scenery with
    /// [`SceneFrame::push_props`].
    pub fn create_static_model(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        model: &SkinnedModel,
    ) -> Result<ModelId, String> {
        self.upload(device, queue, model, &model.rest_pose_vertices(), true)
    }

    /// Uploads a static model whose copies may bend blade by blade in the wind (see
    /// [`PropInstance::by_blades`]).
    pub fn create_plant_model(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        model: &SkinnedModel,
    ) -> Result<ModelId, String> {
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
    ) -> Result<ModelId, String> {
        check_model_size(
            vertices.len(),
            model.indices().len(),
            device.limits().max_buffer_size,
        )?;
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
        Ok(match self.models.iter().position(Option::is_none) {
            Some(slot) => {
                self.models[slot] = Some(gpu);
                ModelId(slot)
            }
            None => {
                self.models.push(Some(gpu));
                ModelId(self.models.len() - 1)
            }
        })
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
            &self.quality.sized(mip_chain(&texture.image)),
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
        let quality = self.quality;
        let sizes = |image: &RgbaImage| quality.sized(mip_chain(image));
        let layers = (detail.layers.iter()).map(|layer| (layer.color, layer.normal));
        let mut colors: Vec<Vec<RgbaImage>> = Vec::new();
        let mut normals: Vec<Vec<RgbaImage>> = Vec::new();
        for (color, normal) in std::thread::scope(|scope| {
            let workers: Vec<_> = layers
                .map(|(color, normal)| scope.spawn(move || (sizes(color), sizes(normal))))
                .collect();
            workers
                .into_iter()
                .map(|worker| worker.join().map_err(|_| "a mip chain failed".to_string()))
                .collect::<Result<Vec<_>, String>>()
        })? {
            colors.push(color);
            normals.push(normal);
        }
        // The fine texture lies after the layers' normals in their array.
        normals.extend(detail.fine.map(sizes));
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
        // into the distance.
        let surface_sampler = self.quality.sampler(device, "ground surface sampler");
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
        Self::read_texture(self.target_view().texture(), device, queue)
    }

    /// The pixels of `texture` (its format must be RGBA).
    #[cfg(test)]
    pub fn read_texture(
        texture: &wgpu::Texture,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
    ) -> RgbaImage {
        let [width, height] = [texture.width(), texture.height()];
        let row = (width * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("3D layer readback"),
            size: u64::from(row) * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = device.create_command_encoder(&Default::default());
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
        self.bind_frame(device);
        Ok(())
    }

    /// Sets the picture of the ground's round marks (see [`GroundMark`]), linear: red, how
    /// much of a mark's color shows; green, how much of the shade under it; blue, which of
    /// its colors, from 0 for the one within to 255 for the one at its rim.
    pub fn set_ground_mark(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        picture: &RgbaImage,
    ) {
        self.mark = create_mark(device, queue, picture);
        self.bind_frame(device);
    }

    /// Makes the frame's bind groups anew after one of their pictures was replaced.
    fn bind_frame(&mut self, device: &wgpu::Device) {
        let binding = |uniforms: &wgpu::Buffer| {
            create_props_bind_group(
                device,
                &self.props_layout,
                uniforms,
                [&self.sight, &self.mark],
                &self.sight_sampler,
            )
        };
        self.props_bind_group = binding(&self.props_uniforms);
        for camera in [&mut self.sharp_camera, &mut self.around_camera] {
            camera.bind_group = binding(&camera.uniforms);
        }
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
        self.screen = size.map(|side| side.max(1));
        let size = self.scaled(size);
        if self.target.size == size {
            return false;
        }
        let parts = TargetParts {
            things_layout: &self.things_layout,
            halo_layout: &self.halo_layout,
            halo_uniforms: &self.halo_uniforms,
            sampler: &self.sight_sampler,
        };
        let samples = self.quality.samples();
        self.target = SceneTarget::new(device, &parts, self.color_format, samples, size);
        if let Some(finisher) = &mut self.finisher {
            finisher.follow(device, &self.target.layer);
        }
        true
    }

    /// What it was made with.
    pub fn quality(&self) -> &SceneQuality {
        &self.quality
    }

    /// The image is drawn at `scale` (0..=1) of the screen's size each way from the next
    /// [`Self::ensure_target`] on, to be stretched over it.
    pub fn set_scale(&mut self, scale: f32) {
        if scale.is_finite() {
            self.scale = scale.clamp(0.1, 1.0);
        }
    }

    /// The target's size for a screen of `size`.
    fn scaled(&self, size: [u32; 2]) -> [u32; 2] {
        size.map(|side| ((side as f32 * self.scale).round() as u32).max(1))
    }

    /// How many pixels the target has to one of a screen of `size`, across and down: what the
    /// camera's picture snaps to (`IsoCamera::set_grid`).
    pub fn grid(&self, size: [u32; 2]) -> Vec2 {
        let [width, height] = self.scaled(size);
        let screen = Vec2::new(size[0].max(1) as f32, size[1].max(1) as f32);
        Vec2::new(width as f32, height as f32) / screen
    }

    /// The composited image (single-sampled, premultiplied alpha), finished.
    pub fn target_view(&self) -> &wgpu::TextureView {
        (self.finisher.as_ref()).map_or(&self.target.layer, Finisher::view)
    }

    /// The image of what stands in front (see [`SceneFrame::begin_front`]); only a frame
    /// with something there draws it anew.
    pub fn front_view(&self) -> &wgpu::TextureView {
        &self.target.front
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
        let clear = wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT);
        // The things on their own, hidden by the ground where they stand in it.
        let things = &scene.things;
        let mut pass = begin_pass(encoder, "things pass", things, clear, &scene.things_depth);
        if cached {
            pass.set_pipeline(&self.hiding_pipeline);
            pass.set_bind_group(0, &self.props_bind_group, &[]);
            pass.set_vertex_buffer(1, self.instance_buffer.slice(..));
            draw_ground(&mut pass, &self.models, frame, false);
        }
        if !frame.batches.is_empty() {
            pass.set_pipeline(&self.props_pipeline);
            pass.set_bind_group(0, &self.props_bind_group, &[]);
            pass.set_vertex_buffer(1, self.instance_buffer.slice(..));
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
                pass.set_vertex_buffer(0, model.vertices.slice(..));
                pass.set_index_buffer(model.indices.slice(..), wgpu::IndexFormat::Uint32);
                for part in &model.parts {
                    pass.set_bind_group(1, part.texture.as_ref(), &[]);
                    pass.draw_indexed(part.indices.clone(), 0, batch.instances.clone());
                }
            }
        }

        pass.set_pipeline(&self.skinned_pipeline);
        self.draw_skinned(&mut pass, frame, 0..frame.front_from());

        // Over all the rest, which hides what flies behind it. The storm's uniforms go up
        // with the scenery's.
        let storm = frame.view.snowstorm.filter(|storm| storm.strength > 0.0);
        if let Some(storm) = storm.filter(|_| !frame.batches.is_empty()) {
            pass.set_pipeline(&self.snowfall_pipeline);
            pass.set_bind_group(0, &self.props_bind_group, &[]);
            pass.draw(0..6, 0..storm.flakes);
        }
        drop(pass);

        // The figures with light about them once more, only where they are.
        let halos = self.upload_halos(target.queue, frame);
        if halos > 0 {
            let depth = &scene.ground_depth;
            let mut pass = begin_pass(encoder, "silhouettes pass", &scene.bodies, clear, depth);
            for ((index, _), pipeline) in frame.halos().zip(&self.body_pipelines) {
                pass.set_pipeline(pipeline);
                self.draw_skinned(&mut pass, frame, index..index + 1);
            }
        }

        // The ground, the things over it, and the light about figures.
        let layer = &scene.layer;
        let mut pass = begin_pass(encoder, "3D layer pass", layer, clear, &scene.ground_depth);
        let cache = self.ground_cache.as_ref().filter(|_| cached);
        if let (Some(cache), Some(detail)) = (cache, &self.detail) {
            // The ground's mesh, its look from the cache (see `fs_cover`).
            pass.set_pipeline(&self.cover_pipeline);
            pass.set_bind_group(0, &self.props_bind_group, &[]);
            pass.set_bind_group(1, cache.showing(), &[]);
            pass.set_bind_group(2, detail, &[]);
            pass.set_vertex_buffer(1, self.instance_buffer.slice(..));
            draw_ground(&mut pass, &self.models, frame, false);
        }
        pass.set_pipeline(&self.things_pipeline);
        pass.set_bind_group(0, &scene.things_bind_group, &[]);
        pass.draw(0..3, 0..1);
        if halos > 0 {
            pass.set_pipeline(&self.halo_pipeline);
            pass.set_bind_group(0, &scene.halo_bind_group, &[]);
            pass.draw(0..6, 0..halos);
        }
        drop(pass);
        if let Some(finisher) = &self.finisher {
            let frame = FinishedFrame {
                whole: cached,
                ground_since: frame.view.ground_since,
                time: frame.view.wind_time,
            };
            finisher.run(target.queue, encoder, &frame);
        }

        // What stands in front, through the same targets into its own picture.
        if frame.front.is_some() {
            let mut pass = begin_pass(encoder, "front pass", things, clear, &scene.things_depth);
            pass.set_pipeline(&self.skinned_pipeline);
            self.draw_skinned(&mut pass, frame, frame.front_from()..frame.draws.len());
            drop(pass);
            let depth = &scene.ground_depth;
            let mut pass = begin_pass(encoder, "3D front pass", &scene.front, clear, depth);
            pass.set_pipeline(&self.things_pipeline);
            pass.set_bind_group(0, &scene.things_bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
    }

    /// Writes the lights about `frame`'s figures; how many there are.
    fn upload_halos(&self, queue: &wgpu::Queue, frame: &SceneFrame) -> u32 {
        let mut lights = [HaloUniforms::zeroed(); MAX_HALOS];
        let mut count = 0;
        for (light, (_, halo)) in lights.iter_mut().zip(frame.halos()) {
            *light = HaloUniforms::new(&halo, count, self.target.size, self.grid(self.screen));
            count += 1;
        }
        if count > 0 {
            queue.write_buffer(&self.halo_uniforms, 0, bytemuck::bytes_of(&lights));
        }
        count as u32
    }

    /// Draws the skinned models `which` of `frame`'s, with the pipeline that is set.
    fn draw_skinned(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        frame: &SceneFrame,
        which: Range<usize>,
    ) {
        for (index, draw) in frame.draws.iter().enumerate() {
            let Some(Some(model)) = self.models.get(draw.model.0) else {
                continue;
            };
            if model.baked || !which.contains(&index) {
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
                size,
            ));
        }
        let key = GroundKey::new(frame, self.ground_changes);
        let (Some(cache), Some(detail)) = (self.ground_cache.as_mut(), &self.detail) else {
            return;
        };
        let ground = GroundDraw {
            pipeline: &self.ground_pipeline,
            shift_pipeline: &self.shift_pipeline,
            detail,
            instances: &self.instance_buffer,
            models: &self.models,
            frame,
            queue,
            depth: &self.target.ground_depth,
            size,
        };
        let plan = cache.shown.plan(&key, size);
        let heading = GroundKey::heading(frame, self.ground_changes);
        let heading = heading.as_ref();
        // Whatever sharp picture was being drawn is out of date, unless it goes on.
        let next = cache.shown.next_sharp.take();
        let camera = &self.sharp_camera;
        let mut shift = None;
        match plan {
            Redraw::Keep => {}
            Redraw::Shift(moved) => {
                let from = Some((moved, cache.showing()));
                ground.page(encoder, camera, &key, cache.next_sharp(), from);
                cache.show_sharp(key.clone());
                shift = Some(moved);
            }
            Redraw::Full => {
                let whole = key.at_once(heading);
                ground.page(encoder, camera, &whole, cache.next_sharp(), None);
                cache.show_sharp(whole);
            }
            Redraw::Band { anew } => {
                let mut next = (next.filter(|_| !anew))
                    .unwrap_or_else(|| Drawing::new(key.next_towards(heading)));
                if ground.band(encoder, camera, &mut next, cache.next_sharp()) {
                    cache.show_sharp(next.ground);
                } else {
                    cache.shown.next_sharp = Some(next);
                }
            }
        }
        if matches!(plan, Redraw::Keep | Redraw::Shift(_))
            && let Some(anew) = cache.shown.plan_around(&key)
        {
            let mut next = (cache.shown.next_around.take().filter(|_| !anew))
                .unwrap_or_else(|| Drawing::new(key.widened(AROUND_SPAN)));
            if ground.band(encoder, &self.around_camera, &mut next, cache.next_around()) {
                cache.show_around(next.ground);
            } else {
                cache.shown.next_around = Some(next);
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
            let uniforms = DrawUniforms::new(draw, frame.light_on(index), joints);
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
        let mut uniforms = PropsUniforms::new(&frame.view, &frame.light);
        // The storm's zoom counts the target's pixels.
        uniforms.storm_flight[2] *= self.grid(self.screen).y;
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

/// What a [`SceneTarget`]'s bind groups are made of besides its own pictures.
struct TargetParts<'a> {
    things_layout: &'a wgpu::BindGroupLayout,
    halo_layout: &'a wgpu::BindGroupLayout,
    halo_uniforms: &'a wgpu::Buffer,
    sampler: &'a wgpu::Sampler,
}

impl SceneTarget {
    fn new(
        device: &wgpu::Device,
        parts: &TargetParts<'_>,
        color_format: wgpu::TextureFormat,
        samples: u32,
        size: [u32; 2],
    ) -> Self {
        let size = size.map(|side| side.max(1));
        let view =
            |label, format, samples| create_texture_view(device, label, format, samples, size);
        let things = view("things", color_format, samples);
        let things_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("things"),
            layout: parts.things_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: things_binding(samples),
                    resource: wgpu::BindingResource::TextureView(&things),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(parts.sampler),
                },
            ],
        });
        let bodies = view("silhouettes", BODIES_FORMAT, 1);
        let halo_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("light about figures"),
            layout: parts.halo_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&bodies),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(parts.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: parts.halo_uniforms.as_entire_binding(),
                },
            ],
        });
        Self {
            size,
            things,
            things_bind_group,
            things_depth: view("things depth", DEPTH_FORMAT, samples),
            bodies,
            halo_bind_group,
            layer: view("3D layer", color_format, 1),
            front: view("3D layer's front", color_format, 1),
            ground_depth: view("ground depth", DEPTH_FORMAT, 1),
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
/// fragment entry and `constants` its `override`s. No culling: the winding of imported
/// meshes is not guaranteed, leaves are seen from both sides, and the depth test hides the
/// back faces of closed meshes anyway.
#[allow(clippy::too_many_arguments)]
fn create_pipeline(
    device: &wgpu::Device,
    label: &str,
    source: &str,
    fragment: &str,
    bind_group_layouts: &[&wgpu::BindGroupLayout],
    buffers: &[wgpu::VertexBufferLayout<'_>],
    color: wgpu::ColorTargetState,
    samples: u32,
    constants: Constants<'_>,
) -> wgpu::RenderPipeline {
    let compilation = || wgpu::PipelineCompilationOptions {
        constants,
        ..Default::default()
    };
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
            compilation_options: compilation(),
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
            compilation_options: compilation(),
            targets: &[Some(color)],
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

/// Group 0 of `shaders/glow.wgsl`: the silhouettes, their sampler and the lights.
fn create_halo_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty,
        count: None,
    };
    let size = (std::mem::size_of::<HaloUniforms>() * MAX_HALOS) as u64;
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("light about figures layout"),
        entries: &[
            entry(
                0,
                wgpu::ShaderStages::FRAGMENT,
                wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            ),
            entry(
                1,
                wgpu::ShaderStages::FRAGMENT,
                wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            ),
            entry(
                2,
                wgpu::ShaderStages::VERTEX_FRAGMENT,
                wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(size),
                },
            ),
        ],
    })
}

/// Where `shaders/things.wgsl` reads the picture of the things: a multisampled texture or a
/// plain one.
fn things_binding(samples: u32) -> u32 {
    if samples > 1 { 0 } else { 1 }
}

/// Group 0 of `shaders/things.wgsl`: the picture of the things and its sampler.
fn create_things_layout(device: &wgpu::Device, samples: u32) -> wgpu::BindGroupLayout {
    let sampled = samples > 1;
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("things layout"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: things_binding(samples),
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float {
                        filterable: !sampled,
                    },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: sampled,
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
    })
}

/// A triangle over a single-sampled target, color only: `entries` are the shader's vertex and
/// fragment entries.
fn create_screen_pipeline(
    device: &wgpu::Device,
    label: &str,
    source: &str,
    entries: [&str; 2],
    bind_group_layouts: &[&wgpu::BindGroupLayout],
    color_format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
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
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some(entries[0]),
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
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some(entries[1]),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format: color_format,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// The pipeline of the flying snow (`shaders/snowfall.wgsl`), which makes its own quads:
/// blended over the picture (premultiplied), hidden by what stands before it, hiding
/// nothing itself.
fn create_snowfall_pipeline(
    device: &wgpu::Device,
    source: &str,
    frame_layout: &wgpu::BindGroupLayout,
    color_format: wgpu::TextureFormat,
    samples: u32,
    constants: Constants<'_>,
) -> wgpu::RenderPipeline {
    let compilation = || wgpu::PipelineCompilationOptions {
        constants,
        ..Default::default()
    };
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("snowfall"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("snowfall"),
        bind_group_layouts: &[Some(frame_layout)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("snowfall"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            compilation_options: compilation(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(false),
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
            entry_point: Some("fs_main"),
            compilation_options: compilation(),
            targets: &[Some(wgpu::ColorTargetState {
                format: color_format,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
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

/// The picture of the ground's round marks, linear (it is data, not color), in all sizes.
fn create_mark(device: &wgpu::Device, queue: &wgpu::Queue, picture: &RgbaImage) -> wgpu::Texture {
    super::texture::create_texture_with_mips(
        device,
        queue,
        "round mark",
        wgpu::TextureFormat::Rgba8Unorm,
        &super::texture::mip_chain(picture),
    )
}

/// Group 0 of the scenery and ground pipelines: the frame's uniforms, the sight map and the
/// round marks' picture.
fn create_props_bind_group(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    uniforms: &wgpu::Buffer,
    pictures: [&wgpu::Texture; 2],
    sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    let [sight, mark] =
        pictures.map(|one| one.create_view(&wgpu::TextureViewDescriptor::default()));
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
                resource: wgpu::BindingResource::TextureView(&sight),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(&mark),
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

/// An sRGB texture of a picture in all its `sizes`, from the largest down, and its bind group.
fn texture_bind_group(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
    label: &str,
    sizes: &[RgbaImage],
) -> wgpu::BindGroup {
    let texture = create_texture_with_mips(
        device,
        queue,
        label,
        wgpu::TextureFormat::Rgba8UnormSrgb,
        sizes,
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
        // WGSL: two mat4x4 (64 each), four vec4 (16 each), array<mat4x4, MAX_JOINTS>.
        assert_eq!(
            std::mem::size_of::<DrawUniforms>(),
            64 * 2 + 16 * 4 + 64 * MAX_JOINTS
        );
        assert_eq!(std::mem::offset_of!(DrawUniforms, light), 128);
        assert_eq!(std::mem::offset_of!(DrawUniforms, height), 160);
        assert_eq!(std::mem::offset_of!(DrawUniforms, crumbling), 176);
        assert_eq!(std::mem::offset_of!(DrawUniforms, joints), 192);
        let source = include_str!("../../../shaders/skinned.wgsl");
        assert!(source.contains(&format!("const MAX_JOINTS: u32 = {MAX_JOINTS}u;")));
        // The scenery: two mat4x4 and sixteen vec4 (alike in all the shaders that read it).
        assert_eq!(std::mem::size_of::<PropsUniforms>(), 64 * 2 + 16 * 16);
        assert_eq!(std::mem::offset_of!(PropsUniforms, map), 160);
        assert_eq!(std::mem::offset_of!(PropsUniforms, sight), 176);
        assert_eq!(std::mem::offset_of!(PropsUniforms, wind), 192);
        assert_eq!(std::mem::offset_of!(PropsUniforms, marks), 208);
        assert_eq!(std::mem::offset_of!(PropsUniforms, storm), 352);
        assert_eq!(std::mem::offset_of!(PropsUniforms, storm_flight), 368);
        let marks = format!("marks: array<vec4<f32>, {}>,", 3 * MAX_GROUND_MARKS);
        for source in [
            include_str!("../../../shaders/props.wgsl"),
            include_str!("../../../shaders/ground.wgsl"),
            include_str!("../../../shaders/snowfall.wgsl"),
        ] {
            // The fields in order, whatever is said of them.
            let start = source.find("struct Frame {").unwrap();
            let block = &source[start..start + source[start..].find('}').unwrap()];
            let fields: Vec<&str> = block
                .lines()
                .skip(1)
                .map(str::trim)
                .filter(|line| !line.starts_with("//") && !line.is_empty())
                .collect();
            let expected = [
                "clip_from_world: mat4x4<f32>,",
                "light_from_world: mat4x4<f32>,",
                "light: vec4<f32>,",
                "surface: vec4<f32>,",
                "map: vec4<f32>,",
                "sight: vec4<f32>,",
                "wind: vec4<f32>,",
                marks.as_str(),
                "storm: vec4<f32>,",
                "storm_flight: vec4<f32>,",
            ];
            assert_eq!(fields, expected);
        }
        // The pages of the ground's cache: two mat4x4 and two vec4.
        assert_eq!(std::mem::size_of::<PageUniforms>(), 64 * 2 + 16 * 2);
        assert_eq!(std::mem::offset_of!(PageUniforms, shift), 128);
        let source = include_str!("../../../shaders/ground.wgsl");
        assert!(source.contains(
            "struct Page {\n    // The cameras the sharp page and the one around it were drawn by.\n    \
             sharp_from_world: mat4x4<f32>,\n    around_from_world: mat4x4<f32>,\n"
        ));
        assert!(source.contains(&format!("const MARKS: u32 = {MAX_GROUND_MARKS}u;")));
        // The lights about figures: three vec4 each.
        assert_eq!(std::mem::size_of::<HaloUniforms>(), 48);
        let source = include_str!("../../../shaders/glow.wgsl");
        assert!(source.contains(&format!("lights: array<Light, {MAX_HALOS}>;")));
        let view = SceneView {
            sight_slant: Vec2::new(0.75, 0.5),
            wind: Vec2::new(0.6, 0.8),
            wind_time: 12.5,
            ..SceneView::default()
        };
        let uniforms = PropsUniforms::new(&view, &SceneLight::default());
        assert_eq!(uniforms.sight, [0.75, 0.5, 0.0, 0.0]);
        assert_eq!(uniforms.wind, [0.6, 0.8, 12.5, 0.0]);
        let hidden = PropsUniforms::new(&SceneView::default(), &SceneLight::default());
        assert!(hidden.marks.iter().all(|entry| *entry == [0.0; 4]));
        assert_eq!(hidden.map[3], 0.0, "no fog of war unless asked");
        let fogged = SceneView {
            fog: true,
            ..SceneView::default()
        };
        assert_eq!(
            PropsUniforms::new(&fogged, &SceneLight::default()).map[3],
            1.0
        );
        let mark = GroundMark {
            center: Vec2::new(5.5, 6.5),
            radius: 0.4,
            angle: 1.25,
            colors: [[1.0, 0.75, 0.25, 0.9], [0.5, 0.25, 0.0, 0.8]],
        };
        let view = SceneView {
            ground_marks: [None, Some(mark), None],
            ..SceneView::default()
        };
        let uniforms = PropsUniforms::new(&view, &SceneLight::default());
        assert_eq!(uniforms.marks[..3], [[0.0; 4]; 3], "the first is not shown");
        assert_eq!(uniforms.marks[3], [5.5, 6.5, 0.4, 1.25]);
        assert_eq!(uniforms.marks[4..6], mark.colors);
        assert_eq!(uniforms.storm, [0.0; 4], "no storm unless asked");
        let view = SceneView {
            snowstorm: Some(Snowstorm {
                center: Vec2::new(8.5, 12.5),
                ground: 0.25,
                radius: 6.0,
                strength: 1.5,
                age: 7.0,
                flakes: 2000,
                zoom: 42.0,
            }),
            ..SceneView::default()
        };
        let uniforms = PropsUniforms::new(&view, &SceneLight::default());
        assert_eq!(uniforms.storm, [8.5, 12.5, 6.0, 1.0]);
        assert_eq!(uniforms.storm_flight, [0.25, 7.0, 42.0, 2000.0]);
    }

    #[test]
    fn at_most_two_figures_have_light_about_them() {
        let halo = |reach: f32| Halo {
            color: [0.2, 0.4, 1.0],
            reach,
            bounds: [100.0, 5.0, 180.0, 170.0],
        };
        let mut frame = SceneFrame::default();
        for look in [None, Some(12.0), Some(14.0), Some(16.0)] {
            let look = Look {
                halo: look.map(halo),
                ..Look::default()
            };
            frame.push(ModelId(0), Mat4::IDENTITY, Mat4::IDENTITY, &[], look);
        }
        let lit: Vec<(usize, f32)> = (frame.halos())
            .map(|(index, halo)| (index, halo.reach))
            .collect();
        assert_eq!(lit, [(1, 12.0), (2, 14.0)]);
        // The light's box is the figure's and as much more as it reaches, on the target.
        let light = HaloUniforms::new(&halo(12.0), 1, [185, 400], Vec2::ONE);
        assert_eq!(light.bounds, [88.0, 0.0, 185.0, 182.0]);
        assert_eq!(light.color, [0.2, 0.4, 1.0, 1.0]);
        assert_eq!(light.size, [185.0, 400.0, 12.0, 0.0]);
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
        // Locations 5..10 of the scenery: four matrix columns, the tint, the sway; and 12,
        // the snow.
        assert_eq!(std::mem::size_of::<PropInstance>(), 16 * 7);
        assert_eq!(std::mem::offset_of!(PropInstance, tint), 64);
        assert_eq!(std::mem::offset_of!(PropInstance, sway), 80);
        assert_eq!(std::mem::offset_of!(PropInstance, snow), 96);
        assert!(
            include_str!("../../../shaders/props.wgsl").contains("@location(12) snow: vec4<f32>,")
        );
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
        // A still one dug in the ground keeps how deep, and the inverted height above it; one
        // that sways, or stands on the ground, keeps nothing of it.
        assert_eq!(still.dug_in(0.5, 2.5).sway, [0.0, 0.5, 0.5, 0.0]);
        assert_eq!(still.dug_in(0.0, 2.5).sway, [0.0; 4]);
        assert_eq!(still.dug_in(2.5, 2.5).sway, [0.0; 4]);
        let bent = still.swaying(0.25, 1.0, 2.0);
        assert_eq!(bent.dug_in(0.5, 2.5).sway, bent.sway);
        // No snow unless some is laid.
        assert_eq!(still.snow, [0.0; 4]);
        assert_eq!(
            still.under_snow(1.5, [0.7, 0.8, 0.9]).snow,
            [0.7, 0.8, 0.9, 1.0]
        );
        // The uniform block fits the smallest binding size every adapter allows.
        assert!(std::mem::size_of::<DrawUniforms>() <= 16 * 1024);
    }

    #[test]
    fn draws_keep_their_own_joints_and_unused_ones_are_identity() {
        let mut frame = SceneFrame::default();
        let a = [Mat4::from_translation(Vec3::X); 2];
        let b = [Mat4::from_translation(Vec3::Y); 3];
        let half_gone = Crumbling {
            gone: 0.5,
            glow: [1.0, 0.5, 0.25],
            height: Vec4::Y,
        };
        let as_it_is = Mat4::IDENTITY;
        frame.push(ModelId(0), as_it_is, as_it_is, &a, Look::default());
        let look = Look {
            tint: [0.5, 1.0, 1.0],
            crumbling: Some(half_gone),
            halo: None,
        };
        frame.push(ModelId(1), as_it_is, as_it_is, &b, look);
        assert_eq!(frame.draws[0].joints, 0..2);
        assert_eq!(frame.draws[1].joints, 2..5);
        let second = &frame.draws[1];
        let uniforms =
            DrawUniforms::new(second, &frame.light, &frame.joints[second.joints.clone()]);
        assert_eq!(uniforms.joints[2], b[2].to_cols_array_2d());
        assert_eq!(uniforms.joints[3], Mat4::IDENTITY.to_cols_array_2d());
        let light = Vec3::from_slice(&uniforms.light[..3]);
        assert!((light.length() - 1.0).abs() < 1e-6);
        assert_eq!(uniforms.crumbling, [1.0, 0.5, 0.25, 0.5]);
        let first = DrawUniforms::new(&frame.draws[0], &frame.light, &a);
        assert_eq!(first.crumbling[3], 0.0, "whole");
        assert_eq!(uniforms.surface[0], 0.5 * first.surface[0]);
        assert_eq!(uniforms.surface[1..], first.surface[1..]);
        // More joints than the shader holds are cut off, not overrun.
        frame.push(
            ModelId(0),
            Mat4::IDENTITY,
            Mat4::IDENTITY,
            &[Mat4::IDENTITY; MAX_JOINTS + 5],
            Look::default(),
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
        validate(include_str!("../../../shaders/snowfall.wgsl"));
        validate(include_str!("../../../shaders/glow.wgsl"));
        validate(include_str!("../../../shaders/finish.wgsl"));
        let things = include_str!("../../../shaders/things.wgsl");
        validate(things);
        assert_eq!(
            things.matches("textureLoad(sampled, at, ").count(),
            crate::engine::render::scene_quality::EDGE_SAMPLES as usize
        );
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
            ground_marks: [Some(GroundMark {
                center: Vec2::new(2.5, 3.5),
                radius: 0.4,
                angle: 0.75,
                colors: [[1.0; 4]; 2],
            }); MAX_GROUND_MARKS],
            wind_time: 42.0,
            snowstorm: Some(Snowstorm {
                center: Vec2::new(4.0, 5.0),
                ground: 0.0,
                radius: 5.0,
                strength: 1.0,
                age: 3.0,
                flakes: 100,
                zoom: 42.0,
            }),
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
        let band = |anew| Redraw::Band { anew };
        let drawing = |ground: GroundKey| Some(Drawing { ground, band: 3 });
        // Nothing drawn yet: drawn whole; then its surroundings are made ready.
        let mut shown = Shown::default();
        assert_eq!(shown.plan(&key, size), Redraw::Full);
        shown.sharp = Some(key.clone());
        assert_eq!(shown.plan(&key, size), Redraw::Keep);
        assert_eq!(shown.plan_around(&key), Some(true));
        shown.next_around = drawing(key.widened(AROUND_SPAN));
        assert_eq!(shown.plan_around(&key), Some(false));
        shown.around = Some(key.widened(AROUND_SPAN));
        assert_eq!(shown.plan_around(&key), None);

        // A pan moves the picture; its surroundings follow on the way, once it went far.
        let panned = |right: f32| {
            let mut panned = camera;
            panned.pan_screen(Vec2::new(right, -7.0));
            ground_key(&panned, 1)
        };
        assert!(matches!(shown.plan(&panned(300.0), size), Redraw::Shift(_)));
        assert_eq!(shown.plan_around(&panned(20.0)), None);
        assert_eq!(shown.plan_around(&panned(300.0)), Some(true));
        // What is being drawn goes on until the view leaves its middle.
        shown.next_around = drawing(panned(280.0).widened(AROUND_SPAN));
        assert_eq!(shown.plan_around(&panned(300.0)), Some(false));
        assert_eq!(shown.plan_around(&panned(600.0)), Some(true));
        // Changed lands need new surroundings, too.
        assert_eq!(shown.plan_around(&ground_key(&camera, 2)), Some(true));

        // A zoom or a changed ground: the next picture is drawn band by band, whatever
        // else was being drawn, and goes on as the camera does.
        let zoomed = |zoom: f32| {
            let mut camera = camera;
            camera.zoom_at(Vec2::new(400.0, 300.0), zoom);
            ground_key(&camera, 1)
        };
        assert_eq!(shown.plan(&zoomed(60.0), size), band(true));
        assert_eq!(shown.plan(&ground_key(&camera, 2), size), band(true));
        shown.next_sharp = drawing(zoomed(60.0));
        assert_eq!(shown.plan(&zoomed(70.0), size), band(false));
        assert_eq!(shown.plan(&zoomed(24.0), size), band(true));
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
        // With nothing to show meanwhile it is drawn at once, and shows the way as well: all
        // of the view, and as much around it as a turn will need.
        assert_eq!(key.at_once(None), key);
        assert_eq!(key.at_once(Some(&zoomed(20.0))), zoomed(20.0));
        assert_eq!(key.at_once(Some(&zoomed(90.0))), key);
        let mut turned = camera;
        turned.set_yaw(1.2);
        let turned = ground_key(&turned, 1);
        assert!(!turned.covered_by(&key));
        let whole = key.at_once(Some(&turned));
        assert!(key.covered_by(&whole) && turned.covered_by(&whole));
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

    /// wgpu panics on a buffer over the device's limit, so a model that needs one is
    /// refused before, in words that say what to do; up to the limit it passes.
    #[test]
    fn a_model_over_the_buffer_limit_is_refused() {
        let most = wgpu::Limits::default().max_buffer_size;
        let vertices = (most / std::mem::size_of::<SkinnedVertex>() as u64) as usize;
        let indices = (most / 4) as usize;
        assert_eq!(check_model_size(vertices, indices, most), Ok(()));
        assert!(check_model_size(vertices + 1, 3, most).is_err());
        assert!(check_model_size(3, indices + 1, most).is_err());
        // 3.4 million triangles, each with corners of its own.
        let problem = check_model_size(10_200_000, 10_200_000, most).unwrap_err();
        assert_eq!(
            problem,
            "too large: 3400000 triangles, 10200000 vertices need a buffer of 662 MiB, the \
             graphics card takes 256 MiB at most; make the model lighter"
        );
    }

    #[test]
    fn ground_detail_packs_its_layers_and_refuses_what_cannot_be_drawn() {
        // WGSL: vec4, array<vec4, 8>, three of array<vec4, 2>.
        assert_eq!(
            std::mem::size_of::<DetailUniforms>(),
            16 * (1 + MAX_GROUND_LAYERS + 6)
        );
        assert_eq!(std::mem::offset_of!(DetailUniforms, drifts), 144);
        assert_eq!(std::mem::offset_of!(DetailUniforms, grains), 208);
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
            grain: size * 0.25,
        };
        let layers: Vec<GroundLayer<'_>> = (1..=6).map(|i| layer(i as f32)).collect();
        let detail = GroundDetail {
            layers: &layers,
            fine: Some(&big),
            weights: [&small, &small],
            shade: &small,
            brightness: 1.5,
            relief: 2.0,
        };
        assert_eq!(check_ground_detail(&detail), Ok(()));
        let uniforms = DetailUniforms::new(&detail);
        assert_eq!(uniforms.params, [6.0, 1.5, 2.0, 1.0]);
        assert_eq!(
            uniforms.grains,
            [[0.25, 0.5, 0.75, 1.0], [1.0, 1.0, 0.0, 0.0]]
        );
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
            fine: Some(&small),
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
