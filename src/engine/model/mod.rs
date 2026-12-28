//! Skinned 3D models on the CPU: an indexed triangle mesh bound to a skeleton, split
//! into parts that each sample one texture (or none), animation clips, and an animator
//! that turns a playing clip into joint matrices for the GPU. Rigid (unskinned) meshes
//! are bound to their node as one joint with full weight, so every model is drawn the
//! same way; a model that never moves can be baked into its rest pose
//! ([`SkinnedModel::rest_pose_vertices`]) and drawn as static scenery.
//!
//! Spaces:
//! - **mesh space**: vertex positions as stored in the file (the mesh's geometry space);
//! - **model space**: the file's scene after the loader's conversion: right-handed,
//!   +Y up, the model's front towards +Z (see [`fbx`]). Units are whatever the file
//!   uses; [`SkinnedModel::bounds`] tells the size, so the game scales the model itself.
//!
//! Skinning: node transforms compose as `parent * local` (normal inheritance), or as
//! `parent * T * inverse(parent's local scale) * R * S` for nodes that ignore their
//! parent's scale (Maya's segment scale compensation, on every Mixamo bone). Each
//! joint has an inverse bind matrix (mesh space → the joint node's space at bind time),
//! so for a pose `joint matrix = node_to_model(pose) * inverse_bind`, and a vertex is the
//! weighted sum of its (up to [`JOINTS_PER_VERTEX`]) joint matrices applied to it.

pub mod fbx;

use std::collections::HashMap;
use std::ops::Range;
use std::path::PathBuf;

use glam::{Mat4, Quat, Vec3};

use crate::engine::assets::RgbaImage;

/// Most joints a model may have: the size of the skinning shader's joint array. Keeps
/// one draw's uniforms (8 KiB) well inside the 16 KiB every adapter allows.
pub const MAX_JOINTS: usize = 128;
/// Joints influencing one vertex: the strongest are kept and renormalized.
pub const JOINTS_PER_VERTEX: usize = 4;

/// One vertex of the indexed triangle list.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, bytemuck::Pod, bytemuck::Zeroable)]
pub struct SkinnedVertex {
    /// Mesh space.
    pub position: [f32; 3],
    /// Mesh space, unit length.
    pub normal: [f32; 3],
    /// Linear RGB of the vertex's material (a multiplier where it is textured).
    pub color: [f32; 3],
    /// Into the model's base color texture: origin top-left, v down.
    pub uv: [f32; 2],
    /// 0: `color` alone; 1: `color` × its part's texture (whose alpha below a quarter
    /// cuts the surface away: leaves).
    pub texture_weight: f32,
    /// Indices into [`SkinnedModel::joints`].
    pub joints: [u8; JOINTS_PER_VERTEX],
    /// Sum to 1.
    pub weights: [f32; JOINTS_PER_VERTEX],
}

/// A node's transform relative to its parent.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NodeTransform {
    pub translation: Vec3,
    pub rotation: Quat,
    pub scale: Vec3,
}

impl NodeTransform {
    #[cfg(test)]
    pub const IDENTITY: Self = Self {
        translation: Vec3::ZERO,
        rotation: Quat::IDENTITY,
        scale: Vec3::ONE,
    };

    pub fn matrix(&self) -> Mat4 {
        Mat4::from_scale_rotation_translation(self.scale, self.rotation, self.translation)
    }

    /// Interpolates towards `other`; rotations take the shorter arc.
    pub fn lerp(&self, other: &Self, t: f32) -> Self {
        Self {
            translation: self.translation.lerp(other.translation, t),
            rotation: self.rotation.slerp(other.rotation, t),
            scale: self.scale.lerp(other.scale, t),
        }
    }

    fn approx_eq(&self, other: &Self, epsilon: f32) -> bool {
        self.translation.abs_diff_eq(other.translation, epsilon)
            && self.scale.abs_diff_eq(other.scale, epsilon)
            // q and -q are the same rotation.
            && self.rotation.dot(other.rotation).abs() >= 1.0 - epsilon
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SkeletonNode {
    pub name: String,
    /// Always an earlier node: parents come before their children.
    pub parent: Option<usize>,
    /// The transform when no clip moves the node.
    pub rest: NodeTransform,
    /// The parent's own local scale does not reach this node (its parent's parents'
    /// scales still do).
    pub ignore_parent_scale: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Joint {
    /// Index into [`SkinnedModel::nodes`].
    pub node: usize,
    /// Mesh space → the node's space at bind time.
    pub inverse_bind: Mat4,
}

/// The local transforms of the nodes a clip moves, sampled at a fixed rate.
#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    pub node: usize,
    /// One per clip frame.
    pub samples: Vec<NodeTransform>,
}

/// An animation: sample `i` is at `i / sample_rate` seconds, except the last one, which
/// is at `duration` exactly.
#[derive(Debug, Clone, PartialEq)]
pub struct Clip {
    pub name: String,
    /// Seconds.
    pub duration: f32,
    pub sample_rate: f32,
    pub tracks: Vec<Track>,
}

impl Clip {
    /// Frames needed to cover `duration` at `sample_rate` (both ends included).
    pub fn frame_count(duration: f32, sample_rate: f32) -> usize {
        (duration * sample_rate).ceil().max(0.0) as usize + 1
    }

    /// Overwrites the nodes this clip moves with their transforms at `time` (seconds,
    /// clamped to the clip); other nodes keep what `pose` had.
    pub fn sample_into(&self, time: f32, pose: &mut [NodeTransform]) {
        let frames = Self::frame_count(self.duration, self.sample_rate);
        let (index, t) = if frames < 2 || !time.is_finite() {
            (0, 0.0)
        } else {
            let time = time.clamp(0.0, self.duration);
            let index = ((time * self.sample_rate) as usize).min(frames - 2);
            let start = index as f32 / self.sample_rate;
            let end = ((index + 1) as f32 / self.sample_rate).min(self.duration);
            let span = end - start;
            let t = if span > 0.0 {
                ((time - start) / span).clamp(0.0, 1.0)
            } else {
                0.0
            };
            (index, t)
        };
        for track in &self.tracks {
            let (Some(a), Some(target)) = (track.samples.get(index), pose.get_mut(track.node))
            else {
                continue;
            };
            *target = match track.samples.get(index + 1) {
                Some(b) if t > 0.0 => a.lerp(b, t),
                _ => *a,
            };
        }
    }
}

/// Axis-aligned bounds in model space.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub min: Vec3,
    pub max: Vec3,
}

impl Bounds {
    pub fn size(&self) -> Vec3 {
        self.max - self.min
    }
}

#[derive(Debug, thiserror::Error)]
pub enum ModelError {
    #[error("cannot read model {path}: {source}")]
    Read {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("model {path} cannot be parsed: {message}")]
    Parse { path: PathBuf, message: String },
    #[error("model {path}: {problem}")]
    Invalid { path: PathBuf, problem: String },
}

/// A texture a model samples: where it came from (renderers share one GPU copy per key)
/// and its pixels (sRGB, straight alpha).
#[derive(Debug, Clone, PartialEq)]
pub struct ModelTexture {
    pub key: String,
    pub image: RgbaImage,
}

/// A run of triangles drawn with one texture.
#[derive(Debug, Clone, PartialEq)]
pub struct MeshPart {
    /// Into [`SkinnedModel::indices`]; whole triangles.
    pub indices: Range<u32>,
    /// Into [`SkinnedModel::textures`]; `None` draws with plain white.
    pub texture: Option<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SkinnedModel {
    vertices: Vec<SkinnedVertex>,
    /// Triangles: three indices into `vertices` each.
    indices: Vec<u32>,
    textures: Vec<ModelTexture>,
    /// Cover `indices` in order, without gaps.
    parts: Vec<MeshPart>,
    nodes: Vec<SkeletonNode>,
    joints: Vec<Joint>,
    clips: Vec<Clip>,
    /// Rest pose, model space.
    bounds: Bounds,
}

impl SkinnedModel {
    /// Checks the parts against each other (indices, ordering, sizes) and measures the
    /// rest pose. The error describes the first problem found.
    pub fn new(
        vertices: Vec<SkinnedVertex>,
        indices: Vec<u32>,
        nodes: Vec<SkeletonNode>,
        joints: Vec<Joint>,
        clips: Vec<Clip>,
    ) -> Result<Self, String> {
        if indices.is_empty() || !indices.len().is_multiple_of(3) {
            return Err(format!("{} indices do not form triangles", indices.len()));
        }
        if indices
            .iter()
            .any(|&index| index as usize >= vertices.len())
        {
            return Err("an index refers to a missing vertex".into());
        }
        for (index, node) in nodes.iter().enumerate() {
            if node.parent.is_some_and(|parent| parent >= index) {
                return Err(format!("node {:?} comes before its parent", node.name));
            }
        }
        if joints.is_empty() || joints.len() > MAX_JOINTS {
            return Err(format!(
                "{} joints (1 to {MAX_JOINTS} are supported)",
                joints.len()
            ));
        }
        if let Some(joint) = joints.iter().find(|joint| joint.node >= nodes.len()) {
            return Err(format!("a joint refers to missing node {}", joint.node));
        }
        if vertices.iter().any(|vertex| {
            vertex
                .joints
                .iter()
                .any(|&j| usize::from(j) >= joints.len())
        }) {
            return Err("a vertex refers to a missing joint".into());
        }
        for clip in &clips {
            if !(clip.duration.is_finite() && clip.duration >= 0.0 && clip.sample_rate > 0.0) {
                return Err(format!("clip {:?} has no valid timing", clip.name));
            }
            let frames = Clip::frame_count(clip.duration, clip.sample_rate);
            if let Some(track) = clip
                .tracks
                .iter()
                .find(|track| track.node >= nodes.len() || track.samples.len() != frames)
            {
                return Err(format!(
                    "clip {:?} has a broken track for node {}",
                    clip.name, track.node
                ));
            }
        }

        let parts = vec![MeshPart {
            indices: 0..indices.len() as u32,
            texture: None,
        }];
        let mut model = Self {
            vertices,
            indices,
            textures: Vec::new(),
            parts,
            nodes,
            joints,
            clips,
            bounds: Bounds {
                min: Vec3::ZERO,
                max: Vec3::ZERO,
            },
        };
        let mut animator = Animator::new(&model);
        let joints = animator.joint_matrices(&model).to_vec();
        let mut positions = model.skinned_positions(&joints);
        let first = positions.next().unwrap_or(Vec3::ZERO);
        let (min, max) = positions.fold((first, first), |(min, max), p| (min.min(p), max.max(p)));
        if !(min.is_finite() && max.is_finite()) {
            return Err("the rest pose is not finite".into());
        }
        model.bounds = Bounds { min, max };
        Ok(model)
    }

    /// Gives the model its textures and the parts that use them. The parts must cover
    /// the indices in order, in whole triangles, and name existing textures.
    pub fn with_textures(
        mut self,
        textures: Vec<ModelTexture>,
        parts: Vec<MeshPart>,
    ) -> Result<Self, String> {
        let mut next = 0;
        for part in &parts {
            let range = &part.indices;
            if range.start != next
                || range.end < range.start
                || !(range.end - range.start).is_multiple_of(3)
            {
                return Err(format!("mesh part {range:?} does not follow on at {next}"));
            }
            if part
                .texture
                .is_some_and(|texture| texture >= textures.len())
            {
                return Err(format!("mesh part {range:?} names a missing texture"));
            }
            next = range.end;
        }
        if next as usize != self.indices.len() {
            return Err(format!(
                "mesh parts cover {next} of {} indices",
                self.indices.len()
            ));
        }
        self.textures = textures;
        self.parts = parts;
        Ok(self)
    }

    pub fn vertices(&self) -> &[SkinnedVertex] {
        &self.vertices
    }

    pub fn indices(&self) -> &[u32] {
        &self.indices
    }

    pub fn textures(&self) -> &[ModelTexture] {
        &self.textures
    }

    pub fn parts(&self) -> &[MeshPart] {
        &self.parts
    }

    /// The vertices posed at rest in model space, each following joint 0 fully: for
    /// drawing a model that never moves without its skeleton.
    pub fn rest_pose_vertices(&self) -> Vec<SkinnedVertex> {
        let joints = Animator::new(self).joint_matrices(self).to_vec();
        self.vertices
            .iter()
            .map(|vertex| {
                let skin: Mat4 = vertex
                    .joints
                    .iter()
                    .zip(vertex.weights)
                    .filter(|(_, weight)| *weight > 0.0)
                    .map(|(&joint, weight)| joints[usize::from(joint)] * weight)
                    .fold(Mat4::ZERO, |sum, matrix| sum + matrix);
                let position = skin.transform_point3(Vec3::from(vertex.position));
                let normal = skin
                    .transform_vector3(Vec3::from(vertex.normal))
                    .normalize_or(Vec3::Y);
                SkinnedVertex {
                    position: position.to_array(),
                    normal: normal.to_array(),
                    joints: [0; JOINTS_PER_VERTEX],
                    weights: [1.0, 0.0, 0.0, 0.0],
                    ..*vertex
                }
            })
            .collect()
    }

    /// How the wind may bend each of `vertices` (the rest pose's): the root of the strand
    /// it belongs to (a blade, a stem: a piece of the mesh connected by its triangles), on
    /// the ground under its lowest vertex, and that strand's length, from the root to its
    /// farthest vertex. What hangs in the air, a flower's head or a leaf, belongs to the
    /// strand it touches, so it moves along with it; a wide mound of blades (a tuft's
    /// heart) is a strand at each of its vertices.
    pub fn strands(&self, vertices: &[SkinnedVertex]) -> Vec<[f32; 4]> {
        strands(vertices, &self.indices)
    }

    #[cfg(test)]
    pub fn nodes(&self) -> &[SkeletonNode] {
        &self.nodes
    }

    pub fn joints(&self) -> &[Joint] {
        &self.joints
    }

    pub fn clips(&self) -> &[Clip] {
        &self.clips
    }

    /// The rest pose's extent in model space.
    pub fn bounds(&self) -> Bounds {
        self.bounds
    }

    /// The first clip called `name`.
    pub fn find_clip(&self, name: &str) -> Option<usize> {
        self.clips.iter().position(|clip| clip.name == name)
    }

    /// Model-space vertex positions for the given joint matrices (CPU skinning, used to
    /// measure poses).
    pub fn skinned_positions<'a>(&'a self, joints: &'a [Mat4]) -> impl Iterator<Item = Vec3> + 'a {
        self.vertices.iter().map(move |vertex| {
            let position = Vec3::from(vertex.position);
            vertex
                .joints
                .iter()
                .zip(vertex.weights)
                .filter(|(_, weight)| *weight > 0.0)
                .map(|(&joint, weight)| {
                    joints[usize::from(joint)].transform_point3(position) * weight
                })
                .sum()
        })
    }
}

/// Plays one clip of a model in a loop and computes the resulting joint matrices; a
/// new clip can take over gradually from the pose on screen ([`Self::cross_fade`]).
/// Owns its scratch buffers, so a frame allocates nothing.
#[derive(Debug, Clone)]
pub struct Animator {
    clip: Option<usize>,
    /// Seconds into the clip.
    time: f32,
    /// The clip being faded out (`None`: the rest pose), its time, and the fade's
    /// progress and length in seconds; no fade when `fade_length` is 0.
    previous: Option<usize>,
    previous_time: f32,
    fade_elapsed: f32,
    fade_length: f32,
    /// The playing clip stops on its last frame instead of looping.
    hold: bool,
    pose: Vec<NodeTransform>,
    previous_pose: Vec<NodeTransform>,
    node_matrices: Vec<Mat4>,
    joint_matrices: Vec<Mat4>,
}

impl Animator {
    /// Shows the rest pose until a clip is played.
    pub fn new(model: &SkinnedModel) -> Self {
        let rest: Vec<NodeTransform> = model.nodes.iter().map(|node| node.rest).collect();
        Self {
            clip: None,
            time: 0.0,
            previous: None,
            previous_time: 0.0,
            fade_elapsed: 0.0,
            fade_length: 0.0,
            hold: false,
            previous_pose: rest.clone(),
            pose: rest,
            node_matrices: vec![Mat4::IDENTITY; model.nodes.len()],
            joint_matrices: vec![Mat4::IDENTITY; model.joints.len()],
        }
    }

    /// Loops `clip` from its start at once; a clip already playing keeps its time.
    pub fn play(&mut self, clip: usize) {
        if self.clip != Some(clip) {
            self.clip = Some(clip);
            self.time = 0.0;
            self.fade_length = 0.0;
            self.hold = false;
        }
    }

    /// Like [`Self::cross_fade`] from the clip's start, but the clip plays once and
    /// stays on its last frame (a fall that ends lying down).
    pub fn cross_fade_and_hold(&mut self, clip: usize, seconds: f32) {
        self.cross_fade(clip, seconds, true);
        self.hold = true;
    }

    /// Starts `clip` from its start, blending over `seconds` from the pose shown now
    /// (the clip that was playing keeps moving meanwhile, held at its last frame rather
    /// than wrapping). `restart` plays a clip that is already playing from its start
    /// again; otherwise it keeps going.
    pub fn cross_fade(&mut self, clip: usize, seconds: f32, restart: bool) {
        if self.clip == Some(clip) && !restart {
            return;
        }
        // A fade interrupted by another hands over from the clip that was taking over;
        // the pose on screen jumps by at most what the unfinished blend still owed.
        self.previous = self.clip;
        self.previous_time = self.time;
        self.clip = Some(clip);
        self.time = 0.0;
        self.hold = false;
        self.fade_elapsed = 0.0;
        self.fade_length = if seconds.is_finite() {
            seconds.max(0.0)
        } else {
            0.0
        };
    }

    /// The playing clip, if any.
    #[cfg(test)]
    pub fn clip(&self) -> Option<usize> {
        self.clip
    }

    #[cfg(test)]
    pub fn time(&self) -> f32 {
        self.time
    }

    /// Moves the playing clip on by `dt` seconds, wrapping at its end (or stopping
    /// there, see [`Self::cross_fade_and_hold`]), and any fade.
    pub fn advance(&mut self, model: &SkinnedModel, dt: f32) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        if self.fade_length > 0.0 {
            self.fade_elapsed += dt;
            if self.fade_elapsed >= self.fade_length {
                self.fade_length = 0.0;
            } else if let Some(previous) = self.previous.and_then(|clip| model.clips.get(clip)) {
                self.previous_time = (self.previous_time + dt).min(previous.duration);
            }
        }
        let Some(clip) = self.clip.and_then(|clip| model.clips.get(clip)) else {
            return;
        };
        self.time = if clip.duration <= 0.0 {
            0.0
        } else if self.hold {
            (self.time + dt).min(clip.duration)
        } else {
            (self.time + dt).rem_euclid(clip.duration)
        };
    }

    /// How much of the pose the playing clip owns: 0 as a fade starts, 1 once it is over
    /// (smoothstep, so the blend eases in and out).
    fn blend_weight(&self) -> f32 {
        if self.fade_length <= 0.0 {
            return 1.0;
        }
        let t = (self.fade_elapsed / self.fade_length).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }

    /// Joint matrices (model space, see the module docs) of the current pose.
    pub fn joint_matrices(&mut self, model: &SkinnedModel) -> &[Mat4] {
        for (pose, node) in self.pose.iter_mut().zip(&model.nodes) {
            *pose = node.rest;
        }
        if let Some(clip) = self.clip.and_then(|clip| model.clips.get(clip)) {
            clip.sample_into(self.time, &mut self.pose);
        }
        let weight = self.blend_weight();
        if weight < 1.0 {
            for (pose, node) in self.previous_pose.iter_mut().zip(&model.nodes) {
                *pose = node.rest;
            }
            if let Some(clip) = self.previous.and_then(|clip| model.clips.get(clip)) {
                clip.sample_into(self.previous_time, &mut self.previous_pose);
            }
            for (pose, previous) in self.pose.iter_mut().zip(&self.previous_pose) {
                *pose = previous.lerp(pose, weight);
            }
        }
        for (index, node) in model.nodes.iter().enumerate() {
            let pose = &self.pose[index];
            self.node_matrices[index] = match node.parent {
                Some(parent) if node.ignore_parent_scale => {
                    // Maya's joint order (ufbx agrees): the translation lives in the
                    // parent's scaled space, the rotation and scale do not.
                    let undo_scale = Mat4::from_scale(inverse_scale(self.pose[parent].scale));
                    self.node_matrices[parent]
                        * Mat4::from_translation(pose.translation)
                        * undo_scale
                        * Mat4::from_scale_rotation_translation(
                            pose.scale,
                            pose.rotation,
                            Vec3::ZERO,
                        )
                }
                Some(parent) => self.node_matrices[parent] * pose.matrix(),
                None => pose.matrix(),
            };
        }
        for (matrix, joint) in self.joint_matrices.iter_mut().zip(&model.joints) {
            *matrix = self.node_matrices[joint.node] * joint.inverse_bind;
        }
        &self.joint_matrices
    }
}

/// Per-axis 1/scale; a zero axis stays collapsed (0) instead of becoming infinite.
fn inverse_scale(scale: Vec3) -> Vec3 {
    let invert = |s: f32| if s != 0.0 { 1.0 / s } else { 0.0 };
    Vec3::new(invert(scale.x), invert(scale.y), invert(scale.z))
}

/// Keeps the [`JOINTS_PER_VERTEX`] strongest `(joint, weight)` influences and scales
/// them to sum to 1. `None` when no influence has a positive weight.
pub fn strongest_influences(
    influences: &mut [(usize, f32)],
) -> Option<[(usize, f32); JOINTS_PER_VERTEX]> {
    influences.sort_by(|a, b| b.1.total_cmp(&a.1));
    let kept = &influences[..influences.len().min(JOINTS_PER_VERTEX)];
    let total: f32 = kept
        .iter()
        .map(|&(_, weight)| weight)
        .filter(|weight| *weight > 0.0)
        .sum();
    if !(total > 0.0 && total.is_finite()) {
        return None;
    }
    let mut result = [(0, 0.0); JOINTS_PER_VERTEX];
    for (slot, &(joint, weight)) in result.iter_mut().zip(kept) {
        *slot = (joint, weight.max(0.0) / total);
    }
    Some(result)
}

/// Strands whose lowest vertex is within this share of the model's height from its base
/// grow from the ground; the others hang on what they touch, up to [`STRAND_REACH`] (the
/// same measure) away. A piece whose foot is wider than this share is a mound.
const STRAND_GROUND: f32 = 0.15;
const STRAND_REACH: f32 = 0.08;
const STRAND_MOUND: f32 = 0.4;

/// See [`SkinnedModel::strands`].
fn strands(vertices: &[SkinnedVertex], indices: &[u32]) -> Vec<[f32; 4]> {
    let at = |vertex: usize| Vec3::from(vertices[vertex].position);
    let (mut low, mut high) = (f32::INFINITY, f32::NEG_INFINITY);
    for vertex in vertices {
        low = low.min(vertex.position[1]);
        high = high.max(vertex.position[1]);
    }
    let height = (high - low).max(1e-6);

    // The pieces: vertices joined by triangles, and those at one place (split where
    // their texture is).
    let mut parent: Vec<usize> = (0..vertices.len()).collect();
    fn find(parent: &mut [usize], mut vertex: usize) -> usize {
        while parent[vertex] != vertex {
            parent[vertex] = parent[parent[vertex]];
            vertex = parent[vertex];
        }
        vertex
    }
    let mut places: HashMap<[i32; 3], usize> = HashMap::new();
    for vertex in 0..vertices.len() {
        let place = (at(vertex) / height * 2e4).round().as_ivec3().to_array();
        let first = *places.entry(place).or_insert(vertex);
        let (a, b) = (find(&mut parent, first), find(&mut parent, vertex));
        parent[a] = b;
    }
    for triangle in indices.as_chunks::<3>().0 {
        let [a, b, c] = triangle.map(|index| find(&mut parent, index as usize));
        parent[a] = c;
        let b = find(&mut parent, b);
        parent[b] = c;
    }
    let mut pieces: HashMap<usize, Vec<usize>> = HashMap::new();
    for vertex in 0..vertices.len() {
        let piece = find(&mut parent, vertex);
        pieces.entry(piece).or_default().push(vertex);
    }
    // From the lowest up, so what a piece hangs on has its root already.
    let mut pieces: Vec<(usize, Vec<usize>)> = pieces
        .into_values()
        .map(|piece| {
            let lowest = piece
                .iter()
                .copied()
                .min_by(|&a, &b| at(a).y.total_cmp(&at(b).y).then(a.cmp(&b)))
                .unwrap_or_default();
            (lowest, piece)
        })
        .collect();
    pieces.sort_by(|(a, _), (b, _)| at(*a).y.total_cmp(&at(*b).y).then(a.cmp(b)));

    let mut out = vec![[0.0; 4]; vertices.len()];
    let mut rooted: Vec<usize> = Vec::with_capacity(vertices.len());
    for (lowest, piece) in pieces {
        let foot = at(lowest);
        let on_ground = |place: Vec3| Vec3::new(place.x, low, place.z);
        let root = on_ground(foot);
        let hangs = foot.y - low > height * STRAND_GROUND;
        let wide = piece
            .iter()
            .map(|&vertex| at(vertex))
            .filter(|place| place.y - foot.y <= height * STRAND_GROUND)
            .any(|place| on_ground(place).distance(root) > height * STRAND_MOUND);
        if wide && !hangs {
            for &vertex in &piece {
                out[vertex] = on_ground(at(vertex)).extend(height).to_array();
            }
            rooted.extend(piece);
            continue;
        }
        let held = rooted
            .iter()
            .filter(|_| hangs)
            .map(|&other| (at(other).distance_squared(foot), other))
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .filter(|(distance, _)| distance.sqrt() <= height * STRAND_REACH)
            .map(|(_, other)| out[other]);
        let strand = held.unwrap_or_else(|| {
            let length = piece
                .iter()
                .map(|&vertex| at(vertex).distance(root))
                .fold(0.0, f32::max);
            root.extend(length.max(height * 1e-3)).to_array()
        });
        for &vertex in &piece {
            out[vertex] = strand;
        }
        rooted.extend(piece);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vertex(position: [f32; 3], joint: u8) -> SkinnedVertex {
        SkinnedVertex {
            position,
            normal: [0.0, 1.0, 0.0],
            color: [1.0; 3],
            uv: [0.0; 2],
            texture_weight: 0.0,
            joints: [joint, 0, 0, 0],
            weights: [1.0, 0.0, 0.0, 0.0],
        }
    }

    fn at(translation: Vec3) -> NodeTransform {
        NodeTransform {
            translation,
            ..NodeTransform::IDENTITY
        }
    }

    /// A two-node chain: a root at the origin and a child one unit up; one triangle per
    /// joint, bound where the nodes rest. The clip turns the child a quarter turn about Z
    /// over one second.
    fn chain() -> SkinnedModel {
        let nodes = vec![
            SkeletonNode {
                name: "root".into(),
                parent: None,
                rest: NodeTransform::IDENTITY,
                ignore_parent_scale: false,
            },
            SkeletonNode {
                name: "child".into(),
                parent: Some(0),
                rest: at(Vec3::Y),
                ignore_parent_scale: false,
            },
        ];
        let joints = vec![
            Joint {
                node: 0,
                inverse_bind: Mat4::IDENTITY,
            },
            Joint {
                node: 1,
                inverse_bind: Mat4::from_translation(-Vec3::Y),
            },
        ];
        let vertices = vec![
            vertex([0.0, 0.0, 0.0], 0),
            vertex([0.1, 0.0, 0.0], 0),
            vertex([0.0, 0.1, 0.0], 0),
            vertex([0.0, 1.0, 0.0], 1),
            vertex([0.0, 2.0, 0.0], 1),
            vertex([0.1, 1.0, 0.0], 1),
        ];
        let turn = |angle: f32| NodeTransform {
            rotation: Quat::from_rotation_z(angle),
            ..at(Vec3::Y)
        };
        let frames = Clip::frame_count(1.0, 2.0);
        let samples = (0..frames)
            .map(|i| turn(std::f32::consts::FRAC_PI_2 * i as f32 / (frames - 1) as f32))
            .collect();
        let clips = vec![
            Clip {
                name: "Bend".into(),
                duration: 1.0,
                sample_rate: 2.0,
                tracks: vec![Track { node: 1, samples }],
            },
            // Held 90° the other way.
            Clip {
                name: "Lean".into(),
                duration: 0.5,
                sample_rate: 2.0,
                tracks: vec![Track {
                    node: 1,
                    samples: vec![turn(-std::f32::consts::FRAC_PI_2); 2],
                }],
            },
        ];
        SkinnedModel::new(vertices, (0..6).collect(), nodes, joints, clips).unwrap()
    }

    fn close(a: Vec3, b: Vec3) -> bool {
        a.abs_diff_eq(b, 1e-4)
    }

    #[test]
    fn the_rest_pose_reproduces_the_bind_pose() {
        let model = chain();
        let mut animator = Animator::new(&model);
        let joints = animator.joint_matrices(&model).to_vec();
        for (skinned, vertex) in model.skinned_positions(&joints).zip(model.vertices()) {
            assert!(close(skinned, Vec3::from(vertex.position)), "{skinned}");
        }
        assert_eq!(model.bounds().min, Vec3::ZERO);
        assert_eq!(model.bounds().max, Vec3::new(0.1, 2.0, 0.0));
    }

    #[test]
    fn a_clip_moves_the_child_and_what_hangs_on_it() {
        let model = chain();
        let mut animator = Animator::new(&model);
        animator.play(model.find_clip("Bend").unwrap());
        animator.advance(&model, 0.999_99);
        let joints = animator.joint_matrices(&model).to_vec();
        let tip = model.skinned_positions(&joints).nth(4).unwrap();
        // A quarter turn about Z at (0, 1): the tip one unit up now points along -X.
        assert!(close(tip, Vec3::new(-1.0, 1.0, 0.0)), "{tip}");
        let base = model.skinned_positions(&joints).next().unwrap();
        assert!(close(base, Vec3::ZERO), "the root's vertices stay");
    }

    /// A root turned a quarter about Z and scaled 2x, with a child one unit up: the
    /// child's position follows the scaled root either way, its own axes keep the root's
    /// scale only under normal inheritance.
    #[test]
    fn segment_scale_compensation_stops_the_parents_scale() {
        let posed = |ignore_parent_scale: bool| {
            let nodes = vec![
                SkeletonNode {
                    name: "root".into(),
                    parent: None,
                    rest: NodeTransform {
                        rotation: Quat::from_rotation_z(std::f32::consts::FRAC_PI_2),
                        scale: Vec3::splat(2.0),
                        ..NodeTransform::IDENTITY
                    },
                    ignore_parent_scale: false,
                },
                SkeletonNode {
                    name: "child".into(),
                    parent: Some(0),
                    rest: at(Vec3::Y),
                    ignore_parent_scale,
                },
            ];
            let joints = vec![Joint {
                node: 1,
                inverse_bind: Mat4::IDENTITY,
            }];
            let vertices = vec![
                vertex([0.0, 0.0, 0.0], 0),
                vertex([0.1, 0.0, 0.0], 0),
                vertex([0.0, 0.1, 0.0], 0),
            ];
            let model =
                SkinnedModel::new(vertices, vec![0, 1, 2], nodes, joints, Vec::new()).unwrap();
            Animator::new(&model).joint_matrices(&model)[0]
        };
        let compensated = posed(true);
        assert!(close(
            compensated.transform_point3(Vec3::ZERO),
            Vec3::new(-2.0, 0.0, 0.0)
        ));
        assert!(close(compensated.transform_vector3(Vec3::X), Vec3::Y));
        let normal = posed(false);
        assert!(close(
            normal.transform_point3(Vec3::ZERO),
            Vec3::new(-2.0, 0.0, 0.0)
        ));
        assert!(close(normal.transform_vector3(Vec3::X), Vec3::Y * 2.0));
    }

    #[test]
    fn sampling_interpolates_between_frames() {
        let model = chain();
        let clip = &model.clips()[0];
        let mut pose = vec![NodeTransform::IDENTITY; 2];
        // Frames at 0, 0.5 and 1 s; 0.25 s is halfway to the second (a 22.5° turn).
        clip.sample_into(0.25, &mut pose);
        let expected = Quat::from_rotation_z(std::f32::consts::FRAC_PI_8);
        assert!(pose[1].rotation.dot(expected).abs() > 0.999_99);
        assert_eq!(
            pose[0],
            NodeTransform::IDENTITY,
            "untracked nodes untouched"
        );
        // Out-of-range and broken times clamp instead of failing.
        clip.sample_into(5.0, &mut pose);
        let end = Quat::from_rotation_z(std::f32::consts::FRAC_PI_2);
        assert!(pose[1].rotation.dot(end).abs() > 0.999_99);
        clip.sample_into(f32::NAN, &mut pose);
        assert!(pose[1].rotation.dot(Quat::IDENTITY).abs() > 0.999_99);
    }

    #[test]
    fn the_last_frame_may_be_short() {
        // 0.7 s at 2 Hz: frames at 0, 0.5 and 0.7 s.
        assert_eq!(Clip::frame_count(0.7, 2.0), 3);
        assert_eq!(Clip::frame_count(1.0, 2.0), 3);
        assert_eq!(Clip::frame_count(0.0, 30.0), 1);
        let clip = Clip {
            name: "Short".into(),
            duration: 0.7,
            sample_rate: 2.0,
            tracks: vec![Track {
                node: 0,
                samples: vec![at(Vec3::ZERO), at(Vec3::X), at(Vec3::X * 3.0)],
            }],
        };
        let mut pose = vec![NodeTransform::IDENTITY];
        clip.sample_into(0.6, &mut pose);
        assert!(close(pose[0].translation, Vec3::X * 2.0));
    }

    #[test]
    fn playback_loops_and_restarts_only_for_a_new_clip() {
        let model = chain();
        let mut animator = Animator::new(&model);
        animator.advance(&model, 0.5);
        assert_eq!(animator.time(), 0.0, "nothing plays yet");
        animator.play(0);
        animator.advance(&model, 0.75);
        animator.advance(&model, 0.5);
        assert!((animator.time() - 0.25).abs() < 1e-5, "{}", animator.time());
        animator.play(0);
        assert!(
            (animator.time() - 0.25).abs() < 1e-5,
            "same clip keeps going"
        );
        animator.advance(&model, f32::NAN);
        animator.advance(&model, -1.0);
        assert!((animator.time() - 0.25).abs() < 1e-5);
    }

    /// The child's turn about Z in the pose `animator` shows now.
    fn child_angle(animator: &mut Animator, model: &SkinnedModel) -> f32 {
        let joints = animator.joint_matrices(model).to_vec();
        // Joint 1 maps the child's bind space; its x axis turns with the child.
        let x = joints[1].transform_vector3(Vec3::X);
        x.y.atan2(x.x)
    }

    /// Blades stand each on its own foot, a flower's head moves with its stem, and a
    /// mound stands on the ground under each of its vertices.
    #[test]
    fn strands_know_their_roots() {
        let at = |x: f32, y: f32| vertex([x, y, 0.0], 0);
        let vertices = [
            // A blade starting a little above the ground, split at its texture's seam.
            at(0.0, 0.1),
            at(0.1, 0.1),
            at(0.3, 0.6),
            at(0.3, 0.6),
            at(0.1, 0.1),
            at(0.4, 1.0),
            // A flower's head touching its tip, and something far from everything.
            at(0.4, 0.97),
            at(0.5, 0.98),
            at(0.45, 1.05),
            at(3.0, 0.9),
            at(3.1, 0.9),
            at(3.0, 1.0),
            // A mound.
            at(-2.0, 0.0),
            at(-1.0, 0.0),
            at(-1.5, 0.5),
        ];
        let strands = strands(&vertices, &(0..15).collect::<Vec<u32>>());
        let length = Vec3::new(0.4, 1.0, 0.0).length();
        for strand in &strands[..9] {
            assert_eq!(strand[..3], [0.0, 0.0, 0.0]);
            // To the blade's own tip, not the flower's.
            assert!((strand[3] - length).abs() < 1e-6, "{strand:?}");
        }
        assert_eq!(strands[9][..3], [3.0, 0.0, 0.0]);
        assert_eq!(strands[12], [-2.0, 0.0, 0.0, 1.05]);
        assert_eq!(strands[14], [-1.5, 0.0, 0.0, 1.05]);
    }

    #[test]
    fn a_cross_fade_blends_from_the_pose_on_screen() {
        use std::f32::consts::FRAC_PI_2;
        let model = chain();
        let mut animator = Animator::new(&model);
        animator.play(1);
        assert!((child_angle(&mut animator, &model) + FRAC_PI_2).abs() < 1e-4);
        // Nothing jumps as the fade starts.
        animator.cross_fade(0, 1.0, false);
        assert_eq!(animator.clip(), Some(0));
        assert!((child_angle(&mut animator, &model) + FRAC_PI_2).abs() < 1e-4);
        // Halfway (smoothstep 0.5): between the held lean (-90°) and the bend at 0.5 s
        // (45°).
        animator.advance(&model, 0.5);
        let halfway = child_angle(&mut animator, &model);
        assert!(
            (halfway - (-FRAC_PI_2).midpoint(FRAC_PI_2 / 2.0)).abs() < 1e-3,
            "{halfway}"
        );
        // Over: the bend alone, 0.1 s into its next loop (9°).
        animator.advance(&model, 0.6);
        let done = child_angle(&mut animator, &model);
        assert!((done - FRAC_PI_2 * 0.1).abs() < 1e-3, "{done}");
        // Fading to the clip already playing keeps it going unless asked to restart.
        animator.cross_fade(0, 0.2, false);
        assert!((animator.time() - 0.1).abs() < 1e-5);
        animator.cross_fade(0, 0.2, true);
        assert_eq!(animator.time(), 0.0);
        // Broken lengths switch at once.
        animator.cross_fade(1, f32::NAN, false);
        assert!((child_angle(&mut animator, &model) + FRAC_PI_2).abs() < 1e-4);
    }

    #[test]
    fn a_held_clip_stops_on_its_last_frame() {
        use std::f32::consts::FRAC_PI_2;
        let model = chain();
        let mut animator = Animator::new(&model);
        animator.play(1);
        animator.cross_fade_and_hold(0, 0.2);
        animator.advance(&model, 0.6);
        animator.advance(&model, 5.0);
        // The bend's end (90°), not wrapped round to its start.
        assert!((animator.time() - 1.0).abs() < 1e-5);
        assert!((child_angle(&mut animator, &model) - FRAC_PI_2).abs() < 1e-3);
        // Any other clip loops again.
        animator.cross_fade(1, 0.0, false);
        animator.advance(&model, 0.7);
        assert!((animator.time() - 0.2).abs() < 1e-5, "{}", animator.time());
    }

    #[test]
    fn influences_keep_the_strongest_four() {
        let mut influences = [(3, 0.1), (7, 0.4), (1, 0.05), (2, 0.2), (9, 0.25)];
        let kept = strongest_influences(&mut influences).unwrap();
        assert_eq!(kept.map(|(joint, _)| joint), [7, 9, 2, 3]);
        let total: f32 = kept.iter().map(|(_, weight)| weight).sum();
        assert!((total - 1.0).abs() < 1e-6);
        assert!((kept[0].1 - 0.4 / 0.95).abs() < 1e-6);
        assert_eq!(
            strongest_influences(&mut [(2, 1.0)]),
            Some([(2, 1.0), (0, 0.0), (0, 0.0), (0, 0.0)])
        );
        assert_eq!(strongest_influences(&mut []), None);
        assert_eq!(strongest_influences(&mut [(1, 0.0)]), None);
    }

    #[test]
    fn textured_parts_must_cover_the_triangles_in_order() {
        let texture = || ModelTexture {
            key: "t".into(),
            image: RgbaImage::solid(1, 1, [255; 4]),
        };
        let part = |range: Range<u32>, texture| MeshPart {
            indices: range,
            texture,
        };
        let ok =
            chain().with_textures(vec![texture()], vec![part(0..3, Some(0)), part(3..6, None)]);
        let model = ok.unwrap();
        assert_eq!(model.parts().len(), 2);
        assert_eq!(model.textures().len(), 1);
        for broken in [
            vec![part(0..3, Some(0))],
            vec![part(0..3, Some(1)), part(3..6, None)],
            vec![part(0..2, None), part(2..6, None)],
            vec![part(3..6, None), part(0..3, None)],
        ] {
            assert!(chain().with_textures(vec![texture()], broken).is_err());
        }
    }

    #[test]
    fn the_rest_pose_bakes_into_static_vertices() {
        let model = chain();
        let baked = model.rest_pose_vertices();
        assert_eq!(baked.len(), model.vertices().len());
        // At rest the joints are where the mesh was bound, so nothing moves.
        for (baked, vertex) in baked.iter().zip(model.vertices()) {
            assert!(close(
                Vec3::from(baked.position),
                Vec3::from(vertex.position)
            ));
            assert_eq!(baked.joints, [0; 4]);
            assert_eq!(baked.weights, [1.0, 0.0, 0.0, 0.0]);
        }
    }

    #[test]
    fn broken_parts_are_rejected() {
        let model = chain();
        let rebuild = |model: SkinnedModel| {
            SkinnedModel::new(
                model.vertices,
                model.indices,
                model.nodes,
                model.joints,
                model.clips,
            )
        };
        assert!(rebuild(model.clone()).is_ok());

        let mut broken = model.clone();
        broken.indices.truncate(4);
        assert!(rebuild(broken).is_err(), "not whole triangles");
        let mut broken = model.clone();
        broken.indices[5] = 6;
        assert!(rebuild(broken).is_err(), "missing vertex");
        let mut broken = model.clone();
        broken.nodes[0].parent = Some(1);
        assert!(rebuild(broken).is_err(), "child before parent");
        let mut broken = model.clone();
        broken.joints[1].node = 9;
        assert!(rebuild(broken).is_err(), "missing node");
        let mut broken = model.clone();
        broken.vertices[0].joints[0] = 5;
        assert!(rebuild(broken).is_err(), "missing joint");
        let mut broken = model.clone();
        broken.clips[0].tracks[0].samples.pop();
        assert!(rebuild(broken).is_err(), "short track");
        let mut broken = model.clone();
        broken.joints.resize(MAX_JOINTS + 1, broken.joints[0]);
        assert!(rebuild(broken).is_err(), "too many joints");
    }
}
