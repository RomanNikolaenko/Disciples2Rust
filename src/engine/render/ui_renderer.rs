//! Screen-space UI renderer: textured sprites (stretched or 9-slice) with per-sprite
//! material parameters, GPU text, and offscreen groups with group opacity.
//!
//! Frame order:
//! 1. Group passes (offscreen, cleared to transparent), for the group, for the popup over
//!    it and for what has just closed: its sprites, then its labels.
//! 2. Surface pass: background sprites, then the group's texture blended with the group
//!    opacity; what dims it under the popup, then the popup's texture likewise; then what
//!    has just closed, fading out; then the overlay layer (sprites, then labels) on top of
//!    everything, what is dragged and the FPS counter, which must not fade or be covered by
//!    group text.
//!
//! A group in full (opacity 1) looks the same drawn straight onto the surface, so it is:
//! over the whole screen the detour costs the GPU about a millisecond a frame.
//!
//! Applying the opacity once, after the group's children are composed, keeps labels from
//! double-blending over their buttons and lets masked children fade smoothly with their
//! parent instead of popping in. Each offscreen target is made for the first fade, reused
//! across frames and only recreated when the surface size changes.
//!
//! Alpha convention: premultiplied everywhere (textures, offscreen target, output).
//!
//! Clipping: a run of group sprites and labels can be clipped to a rectangle (scrolling
//! lists). Sprites carry the rectangle per vertex and the fragment shader zeroes what
//! falls outside; labels use glyphon's text bounds.

use std::ops::Range;
use std::path::PathBuf;
use std::sync::Arc;

use bytemuck::{Pod, Zeroable};
use glyphon::cosmic_text::{Align, FeatureTag, FontFeatures};
use glyphon::{
    Attrs, Buffer, Cache, Color, ColorMode, Family, FontSystem, Metrics, Resolution, Shaping,
    SwashCache, TextArea, TextAtlas, TextBounds, TextRenderer, Viewport, Weight, fontdb,
};

use super::FrameTarget;
use super::texture::create_texture;
use crate::engine::assets::{MaskImage, RgbaImage};
use crate::engine::ui::geometry::{NineSliceLayout, Rect};

/// Behind the background; only visible if the background fails to cover the screen.
const SURFACE_CLEAR: wgpu::Color = wgpu::Color {
    r: 0.010,
    g: 0.008,
    b: 0.016,
    a: 1.0,
};
const LINE_HEIGHT_FACTOR: f32 = 1.25;
/// Sans-serif families to fall back on when no bundled font loads, first installed one
/// wins.
const SANS_CANDIDATES: [&str; 7] = [
    "Roboto",
    "Segoe UI",
    "Noto Sans",
    "Open Sans",
    "DejaVu Sans",
    "Liberation Sans",
    "Arial",
];

/// Handle to a base texture + glow mask pair registered with the renderer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextureSetId(usize);

/// Handle to a text label owned by the renderer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LabelId(usize);

impl LabelId {
    /// A handle for layout tests that never reach the renderer.
    #[cfg(test)]
    pub fn for_tests() -> Self {
        Self(0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

/// Which of the game's own fonts a label is set in; fixed per label.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextFont {
    /// The interface's.
    #[default]
    Sans,
    /// The one with serifs.
    Serif,
}

/// How a label is shaped; fixed per label.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextStyle {
    pub bold: bool,
    pub align: TextAlign,
}

impl TextStyle {
    pub const CENTERED: Self = Self {
        bold: false,
        align: TextAlign::Center,
    };
}

/// Per-sprite material instance values (the material definition is the sprite shader).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpriteMaterial {
    pub hover_amount: f32,
    pub press_amount: f32,
    pub disabled_amount: f32,
    pub opacity: f32,
    /// Linear RGB.
    pub glow_color: [f32; 3],
    pub glow_intensity: f32,
    /// Linear RGBA multiplier with straight alpha (applied before glow). White = unchanged;
    /// used for flat-colored sprites and darkened states.
    pub tint: [f32; 4],
    /// Gamma adjustment in linear light: color^(1 / gamma). 1 = unchanged; above 1
    /// brightens mid-tones. Used for the game image's calibration, not for the interface.
    pub gamma: f32,
}

impl SpriteMaterial {
    pub const PLAIN: Self = Self {
        hover_amount: 0.0,
        press_amount: 0.0,
        disabled_amount: 0.0,
        opacity: 1.0,
        glow_color: [0.0; 3],
        glow_intensity: 0.0,
        tint: [1.0; 4],
        gamma: 1.0,
    };

    /// A flat color (sRGB RGBA) for sprites drawn with a white texture.
    pub fn tinted(srgb: [u8; 4]) -> Self {
        Self {
            tint: [
                srgb_to_linear(srgb[0]),
                srgb_to_linear(srgb[1]),
                srgb_to_linear(srgb[2]),
                f32::from(srgb[3]) / 255.0,
            ],
            ..Self::PLAIN
        }
    }
}

fn srgb_to_linear(value: u8) -> f32 {
    let c = f32::from(value) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SpriteShape {
    /// Stretches the normalized `uv` sub-rectangle of the texture over `rect`.
    Stretched {
        rect: Rect,
        uv: Rect,
    },
    NineSlice(NineSliceLayout),
    /// Lays the normalized `uv` sub-rectangle of the texture over any four corners: its
    /// top left, top right, bottom left and bottom right (a slanted line, a turned
    /// picture). The edges are not smoothed: the texture should fade out by itself.
    Quad {
        corners: [[f32; 2]; 4],
        uv: Rect,
    },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sprite {
    pub textures: TextureSetId,
    pub shape: SpriteShape,
    pub material: SpriteMaterial,
}

/// A label drawn in `rect`: aligned horizontally by its [`TextStyle`], centered
/// vertically.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LabelDraw {
    pub label: LabelId,
    pub rect: Rect,
    /// Physical pixels.
    pub font_size: f32,
    /// sRGB RGBA.
    pub color: [u8; 4],
}

/// Everything the UI draws in one frame, in physical pixels. Reused between frames.
#[derive(Debug, Default)]
pub struct UiFrame {
    pub background: Vec<Sprite>,
    pub group_sprites: Vec<Sprite>,
    pub group_labels: Vec<LabelDraw>,
    pub group_opacity: f32,
    /// The group shows something else than in the frame before: what it showed fades out
    /// (see [`Self::fade_closed`]).
    pub group_replaced: bool,
    /// What dims the group under the popup.
    pub popup_under: Vec<Sprite>,
    /// What opens over the group (a dialog, a window over a screen): composed as one, with
    /// its own `popup_opacity`, as the group is.
    pub popup_sprites: Vec<Sprite>,
    pub popup_labels: Vec<LabelDraw>,
    pub popup_opacity: f32,
    /// Drawn last, unaffected by the opacities.
    pub overlay_sprites: Vec<Sprite>,
    pub overlay_labels: Vec<LabelDraw>,
    /// Runs of group sprites/labels clipped to a rectangle.
    group_clips: Vec<ClipSpan>,
    /// The group and the popup as the frame before showed them, and what of it has closed
    /// since and is fading out.
    before: [Layer; 2],
    leaving: Layer,
}

/// What a group is made of, kept beyond its frame.
#[derive(Debug, Default)]
struct Layer {
    sprites: Vec<Sprite>,
    labels: Vec<LabelDraw>,
    clips: Vec<ClipSpan>,
    opacity: f32,
}

/// A position in the group lists, taken before drawing content that will be clipped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GroupMark {
    sprites: usize,
    labels: usize,
}

#[derive(Debug, Clone, PartialEq)]
struct ClipSpan {
    sprites: Range<usize>,
    labels: Range<usize>,
    rect: Rect,
}

impl UiFrame {
    /// Empties it for the next frame, which may still let what this one shows fade out.
    pub fn clear(&mut self) {
        let [group, popup] = &mut self.before;
        std::mem::swap(&mut group.sprites, &mut self.group_sprites);
        std::mem::swap(&mut group.labels, &mut self.group_labels);
        std::mem::swap(&mut group.clips, &mut self.group_clips);
        group.opacity = std::mem::take(&mut self.group_opacity);
        // (What dims the group goes with the popup.)
        std::mem::swap(&mut popup.sprites, &mut self.popup_under);
        popup.sprites.append(&mut self.popup_sprites);
        std::mem::swap(&mut popup.labels, &mut self.popup_labels);
        popup.clips.clear();
        popup.opacity = std::mem::take(&mut self.popup_opacity);
        self.group_replaced = false;
        self.background.clear();
        self.group_sprites.clear();
        self.group_labels.clear();
        self.group_clips.clear();
        self.popup_under.clear();
        self.popup_labels.clear();
        self.overlay_sprites.clear();
        self.overlay_labels.clear();
    }

    /// Lets what has closed since the frame before go on showing, fading out: the group if
    /// it was replaced, and the popup if it is gone or another opens in its place (one
    /// that is open only ever grows clearer). `share` of the fade passes with this frame.
    /// Called once all of the frame is there.
    pub fn fade_closed(&mut self, share: f32) {
        let popup_gone = self.popup_opacity < self.before[POPUP].opacity;
        for (group, closed) in [(GROUP, self.group_replaced), (POPUP, popup_gone)] {
            if closed {
                std::mem::swap(&mut self.leaving, &mut self.before[group]);
            }
        }
        let left = self.leaving.opacity - share.max(0.0);
        self.leaving.opacity = if left > 0.0 { left } else { 0.0 };
    }

    /// Lets what draws into the group draw into the popup, until it is called again.
    pub fn swap_group_and_popup(&mut self) {
        std::mem::swap(&mut self.group_sprites, &mut self.popup_sprites);
        std::mem::swap(&mut self.group_labels, &mut self.popup_labels);
    }

    pub fn group_mark(&self) -> GroupMark {
        GroupMark {
            sprites: self.group_sprites.len(),
            labels: self.group_labels.len(),
        }
    }

    /// Clips the group sprites and labels added since `mark` to `rect` (physical pixels).
    /// Nested clips intersect.
    pub fn clip_group_since(&mut self, mark: GroupMark, rect: Rect) {
        self.group_clips.push(ClipSpan {
            sprites: mark.sprites..self.group_sprites.len(),
            labels: mark.labels..self.group_labels.len(),
            rect,
        });
    }

    /// What each group is made of: its sprites, its labels, their clips and its opacity.
    fn groups(&self) -> [GroupContent<'_>; GROUPS] {
        [
            GroupContent {
                sprites: &self.group_sprites,
                labels: &self.group_labels,
                clips: &self.group_clips,
                opacity: self.group_opacity,
            },
            GroupContent {
                sprites: &self.popup_sprites,
                labels: &self.popup_labels,
                clips: &[],
                opacity: self.popup_opacity,
            },
            GroupContent {
                sprites: &self.leaving.sprites,
                labels: &self.leaving.labels,
                clips: &self.leaving.clips,
                opacity: self.leaving.opacity,
            },
        ]
    }
}

#[derive(Debug, Clone, Copy)]
struct GroupContent<'a> {
    sprites: &'a [Sprite],
    labels: &'a [LabelDraw],
    clips: &'a [ClipSpan],
    opacity: f32,
}

/// The intersection of all spans that contain an item; `None` when none does.
fn clip_for(spans: &[ClipSpan], contains: impl Fn(&ClipSpan) -> bool) -> Option<Rect> {
    spans
        .iter()
        .filter(|span| contains(span))
        .map(|span| span.rect)
        .reduce(|a, b| a.intersect(&b))
}

/// Clip rectangle for unclipped sprites: far larger than any surface.
const NO_CLIP: [f32; 4] = [-1.0e9, -1.0e9, 1.0e9, 1.0e9];

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct SpriteVertex {
    position: [f32; 2],
    uv: [f32; 2],
    glow: [f32; 4],
    params: [f32; 4],
    tint: [f32; 4],
    /// min x, min y, max x, max y in physical pixels.
    clip: [f32; 4],
    gamma: f32,
}

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct Globals {
    screen_size: [f32; 2],
    padding: [f32; 2],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Binding {
    Set(usize),
    /// The picture of a group composed offscreen: one of [`GROUPS`].
    Composed(usize),
}

/// The groups that are composed offscreen while they fade: the frame's group, the popup
/// over it, and what has just closed.
const GROUP: usize = 0;
const POPUP: usize = 1;
#[cfg(test)]
const LEAVING: usize = 2;
const GROUPS: usize = 3;

#[derive(Debug, Clone)]
struct DrawCommand {
    binding: Binding,
    indices: Range<u32>,
}

struct GroupTarget {
    size: [u32; 2],
    view: wgpu::TextureView,
    bind_group: wgpu::BindGroup,
}

pub struct UiRenderer {
    format: wgpu::TextureFormat,
    pipeline: wgpu::RenderPipeline,
    globals_buffer: wgpu::Buffer,
    globals_bind_group: wgpu::BindGroup,
    texture_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    no_glow: wgpu::TextureView,
    /// `None` marks a released slot, reused by the next texture set.
    texture_sets: Vec<Option<wgpu::BindGroup>>,
    /// Where each group is composed, once it has faded.
    composed: [Option<GroupTarget>; GROUPS],
    vertex_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    vertices: Vec<SpriteVertex>,
    indices: Vec<u32>,
    /// What each group is made of.
    group_commands: [Vec<DrawCommand>; GROUPS],
    /// What stands under each, and its picture when it fades.
    under_commands: [Vec<DrawCommand>; GROUPS],
    overlay_commands: Vec<DrawCommand>,
    text: TextLayer,
}

impl UiRenderer {
    /// `format` is the surface format; the offscreen group target uses the same format so
    /// one pipeline and one glyph atlas serve both passes. `fonts` are the game's bundled
    /// font files: the first family that loads becomes [`TextFont::Sans`] and the second
    /// [`TextFont::Serif`] (installed fonts remain as fallback for characters they lack).
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        fonts: &[PathBuf],
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ui sprite shader"),
            source: wgpu::ShaderSource::Wgsl(
                include_str!("../../../shaders/ui_sprite.wgsl").into(),
            ),
        });

        let globals_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ui globals layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let texture_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ui texture set layout"),
            entries: &[
                texture_entry(0),
                texture_entry(1),
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ui sprite pipeline layout"),
            bind_group_layouts: &[Some(&globals_layout), Some(&texture_layout)],
            immediate_size: 0,
        });
        let vertex_attributes = wgpu::vertex_attr_array![
            0 => Float32x2,
            1 => Float32x2,
            2 => Float32x4,
            3 => Float32x4,
            4 => Float32x4,
            5 => Float32x4,
            6 => Float32,
        ];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ui sprite pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<SpriteVertex>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &vertex_attributes,
                })],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });

        let globals_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("ui globals"),
            size: std::mem::size_of::<Globals>() as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let globals_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ui globals"),
            layout: &globals_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: globals_buffer.as_entire_binding(),
            }],
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("ui linear sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let no_glow = create_texture(
            device,
            queue,
            "no glow mask",
            [1, 1],
            wgpu::TextureFormat::R8Unorm,
            1,
            &[0],
        )
        .create_view(&wgpu::TextureViewDescriptor::default());

        Self {
            format,
            pipeline,
            globals_buffer,
            globals_bind_group,
            texture_layout,
            sampler,
            no_glow,
            texture_sets: Vec::new(),
            composed: Default::default(),
            vertex_buffer: create_dynamic_buffer(
                device,
                "ui vertices",
                wgpu::BufferUsages::VERTEX,
                0,
            ),
            index_buffer: create_dynamic_buffer(device, "ui indices", wgpu::BufferUsages::INDEX, 0),
            vertices: Vec::new(),
            indices: Vec::new(),
            group_commands: Default::default(),
            under_commands: Default::default(),
            overlay_commands: Vec::new(),
            text: TextLayer::new(device, queue, format, fonts),
        }
    }

    /// Uploads a color texture (straight alpha, premultiplied here) and an optional glow
    /// mask as one texture set.
    pub fn create_texture_set(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        label: &str,
        base: &RgbaImage,
        glow: Option<&MaskImage>,
    ) -> TextureSetId {
        let mut pixels = base.pixels.clone();
        crate::engine::assets::premultiply_srgb(&mut pixels);
        let base_view = create_texture(
            device,
            queue,
            label,
            [base.width, base.height],
            wgpu::TextureFormat::Rgba8UnormSrgb,
            4,
            &pixels,
        )
        .create_view(&wgpu::TextureViewDescriptor::default());
        let glow_view = glow.map(|mask| {
            create_texture(
                device,
                queue,
                label,
                [mask.width, mask.height],
                wgpu::TextureFormat::R8Unorm,
                1,
                &mask.pixels,
            )
            .create_view(&wgpu::TextureViewDescriptor::default())
        });
        let bind_group = self.texture_bind_group(
            device,
            label,
            &base_view,
            glow_view.as_ref().unwrap_or(&self.no_glow),
        );
        self.insert_texture_set(bind_group)
    }

    /// Registers a texture rendered elsewhere (premultiplied alpha, filterable, in a
    /// format whose views read linear values), without a glow mask.
    pub fn create_view_texture(
        &mut self,
        device: &wgpu::Device,
        label: &str,
        view: &wgpu::TextureView,
    ) -> TextureSetId {
        let bind_group = self.texture_bind_group(device, label, view, &self.no_glow);
        self.insert_texture_set(bind_group)
    }

    /// Points a texture set at a new view (the old texture was recreated, e.g. resized).
    pub fn replace_view_texture(
        &mut self,
        device: &wgpu::Device,
        id: TextureSetId,
        label: &str,
        view: &wgpu::TextureView,
    ) {
        let bind_group = self.texture_bind_group(device, label, view, &self.no_glow);
        if let Some(slot) = self.texture_sets.get_mut(id.0) {
            *slot = Some(bind_group);
        }
    }

    fn insert_texture_set(&mut self, bind_group: wgpu::BindGroup) -> TextureSetId {
        match self.texture_sets.iter().position(Option::is_none) {
            Some(slot) => {
                self.texture_sets[slot] = Some(bind_group);
                TextureSetId(slot)
            }
            None => {
                self.texture_sets.push(Some(bind_group));
                TextureSetId(self.texture_sets.len() - 1)
            }
        }
    }

    /// Registers a text label; it is shaped lazily at the size it is drawn with.
    pub fn create_label(&mut self, text: &str, style: TextStyle) -> LabelId {
        self.create_label_in(TextFont::Sans, text, style)
    }

    /// Like [`Self::create_label`], in a font of its own.
    pub fn create_label_in(&mut self, font: TextFont, text: &str, style: TextStyle) -> LabelId {
        self.text.create_label(font, text, style)
    }

    /// Replaces a label's text; it is re-shaped on next use only if the text changed.
    pub fn set_label_text(&mut self, label: LabelId, text: &str) {
        self.text.set_label_text(label, text);
    }

    /// How wide `text` is, drawn on one line at `font_size` (physical pixels).
    pub fn text_width(&mut self, font: TextFont, text: &str, bold: bool, font_size: f32) -> f32 {
        self.text.width(font, text, bold, font_size)
    }

    /// Encodes the UI passes for one frame into `encoder`.
    pub fn render(
        &mut self,
        target: &FrameTarget<'_>,
        encoder: &mut wgpu::CommandEncoder,
        frame: &UiFrame,
    ) {
        let size = [target.width, target.height];
        let groups = frame.groups();
        let apart = groups.map(|group| composed_apart(group.opacity));
        for (group, apart) in apart.into_iter().enumerate() {
            if apart {
                self.ensure_group_target(target.device, group, size);
            }
        }

        target.queue.write_buffer(
            &self.globals_buffer,
            0,
            bytemuck::bytes_of(&Globals {
                screen_size: [size[0] as f32, size[1] as f32],
                padding: [0.0; 2],
            }),
        );

        self.build_geometry(frame, size);
        self.upload_geometry(target.device, target.queue);
        for (index, group) in groups.iter().enumerate() {
            if group.opacity > 0.0 {
                let (pass, labels) = (TextPass::Group(index), group.labels);
                (self.text).prepare(target.device, target.queue, size, pass, labels, group.clips);
            }
        }
        (self.text).prepare(
            target.device,
            target.queue,
            size,
            TextPass::Overlay,
            &frame.overlay_labels,
            &[],
        );

        for (group, apart) in apart.into_iter().enumerate() {
            if apart && let Some(composed) = &self.composed[group] {
                let mut pass = begin_pass(
                    encoder,
                    "ui group pass",
                    &composed.view,
                    wgpu::Color::TRANSPARENT,
                );
                self.draw_commands(&mut pass, &self.group_commands[group]);
                self.text.render(TextPass::Group(group), &mut pass);
            }
        }

        {
            let mut pass = begin_pass(encoder, "ui surface pass", target.view, SURFACE_CLEAR);
            for (index, group) in groups.iter().enumerate() {
                self.draw_commands(&mut pass, &self.under_commands[index]);
                if group.opacity > 0.0 && !apart[index] {
                    self.draw_commands(&mut pass, &self.group_commands[index]);
                    self.text.render(TextPass::Group(index), &mut pass);
                }
            }
            self.draw_commands(&mut pass, &self.overlay_commands);
            self.text.render(TextPass::Overlay, &mut pass);
        }

        self.text.trim();
    }

    fn texture_bind_group(
        &self,
        device: &wgpu::Device,
        label: &str,
        base: &wgpu::TextureView,
        glow: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: &self.texture_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(base),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(glow),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        })
    }

    /// Makes the target that `group` is composed in, of `size`.
    fn ensure_group_target(&mut self, device: &wgpu::Device, group: usize, size: [u32; 2]) {
        if (self.composed[group].as_ref()).is_some_and(|target| target.size == size) {
            return;
        }
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ui group target"),
            size: wgpu::Extent3d {
                width: size[0].max(1),
                height: size[1].max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = self.texture_bind_group(device, "ui group", &view, &self.no_glow);
        self.composed[group] = Some(GroupTarget {
            size,
            view,
            bind_group,
        });
    }

    fn build_geometry(&mut self, frame: &UiFrame, size: [u32; 2]) {
        self.vertices.clear();
        self.indices.clear();
        for commands in self
            .group_commands
            .iter_mut()
            .chain(&mut self.under_commands)
        {
            commands.clear();
        }
        self.overlay_commands.clear();

        let unders: [&[Sprite]; GROUPS] = [&frame.background, &frame.popup_under, &[]];
        for (index, (group, under)) in frame.groups().into_iter().zip(unders).enumerate() {
            if group.opacity > 0.0 {
                for (at, sprite) in group.sprites.iter().enumerate() {
                    let clip = clip_for(group.clips, |span| span.sprites.contains(&at));
                    let range = push_sprite(&mut self.vertices, &mut self.indices, sprite, clip);
                    push_command(
                        &mut self.group_commands[index],
                        Binding::Set(sprite.textures.0),
                        range,
                    );
                }
            }
            let commands = &mut self.under_commands[index];
            for sprite in under {
                let range = push_sprite(&mut self.vertices, &mut self.indices, sprite, None);
                push_command(commands, Binding::Set(sprite.textures.0), range);
            }
            if composed_apart(group.opacity) {
                let [width, height] = size.map(|side| side as f32);
                let composite = Sprite {
                    textures: TextureSetId(usize::MAX), // Unused: see `Binding::Composed`.
                    shape: SpriteShape::Stretched {
                        rect: Rect::new(0.0, 0.0, width, height),
                        uv: Rect::new(0.0, 0.0, 1.0, 1.0),
                    },
                    material: SpriteMaterial {
                        opacity: group.opacity,
                        ..SpriteMaterial::PLAIN
                    },
                };
                let range = push_sprite(&mut self.vertices, &mut self.indices, &composite, None);
                push_command(commands, Binding::Composed(index), range);
            }
        }
        for sprite in &frame.overlay_sprites {
            let range = push_sprite(&mut self.vertices, &mut self.indices, sprite, None);
            push_command(
                &mut self.overlay_commands,
                Binding::Set(sprite.textures.0),
                range,
            );
        }
    }

    fn upload_geometry(&mut self, device: &wgpu::Device, queue: &wgpu::Queue) {
        let vertex_bytes: &[u8] = bytemuck::cast_slice(&self.vertices);
        let index_bytes: &[u8] = bytemuck::cast_slice(&self.indices);
        if vertex_bytes.len() as u64 > self.vertex_buffer.size() {
            self.vertex_buffer = create_dynamic_buffer(
                device,
                "ui vertices",
                wgpu::BufferUsages::VERTEX,
                vertex_bytes.len() as u64,
            );
        }
        if index_bytes.len() as u64 > self.index_buffer.size() {
            self.index_buffer = create_dynamic_buffer(
                device,
                "ui indices",
                wgpu::BufferUsages::INDEX,
                index_bytes.len() as u64,
            );
        }
        if !vertex_bytes.is_empty() {
            queue.write_buffer(&self.vertex_buffer, 0, vertex_bytes);
            queue.write_buffer(&self.index_buffer, 0, index_bytes);
        }
    }

    fn draw_commands(&self, pass: &mut wgpu::RenderPass<'_>, commands: &[DrawCommand]) {
        if commands.is_empty() {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.globals_bind_group, &[]);
        pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
        pass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
        for command in commands {
            let bind_group = match command.binding {
                Binding::Set(index) => self.texture_sets.get(index).and_then(Option::as_ref),
                Binding::Composed(group) => {
                    (self.composed[group].as_ref()).map(|target| &target.bind_group)
                }
            };
            let Some(bind_group) = bind_group else {
                continue;
            };
            pass.set_bind_group(1, bind_group, &[]);
            pass.draw_indexed(command.indices.clone(), 0, 0..1);
        }
    }
}

/// Whether a group with this opacity has to be composed offscreen first: only one that is
/// partly seen.
fn composed_apart(opacity: f32) -> bool {
    opacity > 0.0 && opacity < 1.0
}

/// A pass over all of `view`, cleared to `clear`.
fn begin_pass<'encoder>(
    encoder: &'encoder mut wgpu::CommandEncoder,
    label: &str,
    view: &wgpu::TextureView,
    clear: wgpu::Color,
) -> wgpu::RenderPass<'encoder> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(clear),
                store: wgpu::StoreOp::Store,
            },
        })],
        ..Default::default()
    })
}

/// Buffers grow to the next power of two (min 4 KiB) and are reused afterwards.
fn create_dynamic_buffer(
    device: &wgpu::Device,
    label: &str,
    usage: wgpu::BufferUsages,
    min_size: u64,
) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: min_size.max(4096).next_power_of_two(),
        usage: usage | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

/// Appends a sprite's vertices/indices and returns its index range.
fn push_sprite(
    vertices: &mut Vec<SpriteVertex>,
    indices: &mut Vec<u32>,
    sprite: &Sprite,
    clip: Option<Rect>,
) -> Range<u32> {
    let clip = clip.map_or(NO_CLIP, |r| [r.x, r.y, r.x + r.w, r.y + r.h]);
    let m = sprite.material;
    let glow = [
        m.glow_color[0],
        m.glow_color[1],
        m.glow_color[2],
        m.glow_intensity,
    ];
    let params = [m.hover_amount, m.opacity, m.press_amount, m.disabled_amount];
    let first_index = indices.len() as u32;
    let base = vertices.len() as u32;
    let vertex = |position: [f32; 2], uv: [f32; 2]| SpriteVertex {
        position,
        uv,
        glow,
        params,
        tint: m.tint,
        clip,
        gamma: m.gamma,
    };

    match sprite.shape {
        SpriteShape::Stretched { rect, uv } => {
            for (column, row) in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                vertices.push(vertex(
                    [rect.x + rect.w * column, rect.y + rect.h * row],
                    [uv.x + uv.w * column, uv.y + uv.h * row],
                ));
            }
            indices.extend_from_slice(&[base, base + 1, base + 2, base + 2, base + 1, base + 3]);
        }
        SpriteShape::Quad { corners, uv } => {
            let across = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)];
            for (corner, (column, row)) in corners.into_iter().zip(across) {
                vertices.push(vertex(corner, [uv.x + uv.w * column, uv.y + uv.h * row]));
            }
            indices.extend_from_slice(&[base, base + 1, base + 2, base + 2, base + 1, base + 3]);
        }
        SpriteShape::NineSlice(layout) => {
            for row in 0..4 {
                for column in 0..4 {
                    let (position, uv) = layout.grid_vertex(column, row);
                    vertices.push(vertex(position, uv));
                }
            }
            for row in 0..3u32 {
                for column in 0..3u32 {
                    let top_left = base + row * 4 + column;
                    let bottom_left = top_left + 4;
                    indices.extend_from_slice(&[
                        top_left,
                        top_left + 1,
                        bottom_left,
                        bottom_left,
                        top_left + 1,
                        bottom_left + 1,
                    ]);
                }
            }
        }
    }
    first_index..indices.len() as u32
}

/// Adds an index range, merging it into the previous command when the binding matches.
fn push_command(commands: &mut Vec<DrawCommand>, binding: Binding, indices: Range<u32>) {
    if let Some(last) = commands.last_mut()
        && last.binding == binding
        && last.indices.end == indices.start
    {
        last.indices.end = indices.end;
        return;
    }
    commands.push(DrawCommand { binding, indices });
}

struct Label {
    buffer: Buffer,
    text: String,
    font: TextFont,
    style: TextStyle,
    /// Font size and width the buffer was last shaped for; `None` = needs shaping.
    shaped_size: Option<[f32; 2]>,
}

/// Which text renderer a label list goes through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TextPass {
    /// Those of one of the [`GROUPS`].
    Group(usize),
    Overlay,
}

/// glyphon-based text. Labels are shaped once per size and cached. The groups and the
/// overlay are drawn in different passes, so each has its own renderer; they share one
/// glyph atlas.
struct TextLayer {
    font_system: FontSystem,
    swash_cache: SwashCache,
    viewport: Viewport,
    atlas: TextAtlas,
    group_renderers: [TextRenderer; GROUPS],
    overlay_renderer: TextRenderer,
    labels: Vec<Label>,
}

impl TextLayer {
    fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        fonts: &[PathBuf],
    ) -> Self {
        let started = std::time::Instant::now();
        // Installed fonts first: they cover characters the bundled font lacks.
        let mut font_system = FontSystem::new();
        let bundled = load_bundled_fonts(font_system.db_mut(), fonts);
        let family = bundled.first().map(String::as_str).or_else(|| {
            SANS_CANDIDATES.into_iter().find(|candidate| {
                font_system
                    .db()
                    .faces()
                    .any(|face| face.families.iter().any(|(name, _)| name == candidate))
            })
        });
        match family {
            Some(family) => font_system.db_mut().set_sans_serif_family(family),
            None => tracing::warn!("no preferred sans-serif font installed; using the default"),
        }
        // Without a serif font of the game's, its labels look as the others do.
        if let Some(serif) = bundled.get(1).map(String::as_str).or(family) {
            font_system.db_mut().set_serif_family(serif);
        }
        tracing::info!(
            sans_serif = family.unwrap_or("default"),
            bundled = !bundled.is_empty(),
            faces = font_system.db().len(),
            elapsed_ms = started.elapsed().as_millis(),
            "fonts loaded"
        );

        let cache = Cache::new(device);
        let viewport = Viewport::new(device, &cache);
        let color_mode = if format.is_srgb() {
            ColorMode::Accurate
        } else {
            ColorMode::Web
        };
        let mut atlas = TextAtlas::with_color_mode(device, queue, &cache, format, color_mode);
        let mut renderer = || TextRenderer::new(&mut atlas, device, Default::default(), None);
        let group_renderers = [(); GROUPS].map(|_| renderer());
        let overlay_renderer = renderer();
        Self {
            font_system,
            swash_cache: SwashCache::new(),
            viewport,
            atlas,
            group_renderers,
            overlay_renderer,
            labels: Vec::new(),
        }
    }

    fn create_label(&mut self, font: TextFont, text: &str, style: TextStyle) -> LabelId {
        let buffer = Buffer::new(&mut self.font_system, Metrics::new(16.0, 20.0));
        self.labels.push(Label {
            buffer,
            text: text.to_owned(),
            font,
            style,
            shaped_size: None,
        });
        LabelId(self.labels.len() - 1)
    }

    fn set_label_text(&mut self, label: LabelId, text: &str) {
        if let Some(label) = self.labels.get_mut(label.0)
            && label.text != text
        {
            text.clone_into(&mut label.text);
            label.shaped_size = None;
        }
    }

    fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        size: [u32; 2],
        pass: TextPass,
        draws: &[LabelDraw],
        clips: &[ClipSpan],
    ) {
        for draw in draws {
            let Some(label) = self.labels.get_mut(draw.label.0) else {
                continue;
            };
            let font_size = draw.font_size.max(1.0);
            if label.shaped_size == Some([font_size, draw.rect.w]) {
                continue;
            }
            let line_height = (font_size * LINE_HEIGHT_FACTOR).ceil();
            label.buffer.set_metrics_and_size(
                Metrics::new(font_size, line_height),
                Some(draw.rect.w),
                Some(line_height),
            );
            let align = match label.style.align {
                TextAlign::Left => Align::Left,
                TextAlign::Center => Align::Center,
                TextAlign::Right => Align::Right,
            };
            label.buffer.set_text(
                &label.text,
                &letters(label.font, label.style.bold),
                Shaping::Advanced,
                Some(align),
            );
            label
                .buffer
                .shape_until_scroll(&mut self.font_system, false);
            label.shaped_size = Some([font_size, draw.rect.w]);
        }

        self.viewport.update(
            queue,
            Resolution {
                width: size[0],
                height: size[1],
            },
        );
        let labels = &self.labels;
        let areas = draws.iter().enumerate().filter_map(|(index, draw)| {
            let label = labels.get(draw.label.0)?;
            let line_height = label.buffer.metrics().line_height;
            let [r, g, b, a] = draw.color;
            let bounds = match clip_for(clips, |span| span.labels.contains(&index)) {
                Some(clip) => draw.rect.intersect(&clip),
                None => draw.rect,
            };
            if bounds.w <= 0.0 || bounds.h <= 0.0 {
                return None;
            }
            Some(TextArea {
                buffer: &label.buffer,
                left: draw.rect.x,
                top: draw.rect.y + ((draw.rect.h - line_height) / 2.0).round(),
                scale: 1.0,
                bounds: TextBounds {
                    left: bounds.x.floor() as i32,
                    top: bounds.y.floor() as i32,
                    right: (bounds.x + bounds.w).ceil() as i32,
                    bottom: (bounds.y + bounds.h).ceil() as i32,
                },
                default_color: Color::rgba(r, g, b, a),
                custom_glyphs: &[],
            })
        });
        let renderer = match pass {
            TextPass::Group(group) => &mut self.group_renderers[group],
            TextPass::Overlay => &mut self.overlay_renderer,
        };
        if let Err(error) = renderer.prepare(
            device,
            queue,
            &mut self.font_system,
            &mut self.atlas,
            &self.viewport,
            areas,
            &mut self.swash_cache,
        ) {
            tracing::error!("failed to prepare text: {error}");
        }
    }

    fn width(&mut self, font: TextFont, text: &str, bold: bool, font_size: f32) -> f32 {
        let size = font_size.max(1.0);
        let mut buffer = Buffer::new(&mut self.font_system, Metrics::new(size, size));
        buffer.set_text(text, &letters(font, bold), Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.font_system, false);
        buffer
            .layout_runs()
            .map(|run| run.line_w)
            .fold(0.0, f32::max)
    }

    fn render(&self, which: TextPass, pass: &mut wgpu::RenderPass<'_>) {
        let renderer = match which {
            TextPass::Group(group) => &self.group_renderers[group],
            TextPass::Overlay => &self.overlay_renderer,
        };
        if let Err(error) = renderer.render(&self.atlas, &self.viewport, pass) {
            tracing::error!("failed to render text: {error}");
        }
    }

    fn trim(&mut self) {
        self.atlas.trim();
    }
}

/// How the letters of `font` are drawn: digits as high as capitals, for a serif font's own
/// may stand up and hang down.
fn letters(font: TextFont, bold: bool) -> Attrs<'static> {
    let mut figures = FontFeatures::new();
    figures.enable(FeatureTag::new(b"lnum"));
    let family = match font {
        TextFont::Sans => Family::SansSerif,
        TextFont::Serif => Family::Serif,
    };
    let weight = if bold { Weight::BOLD } else { Weight::NORMAL };
    Attrs::new()
        .family(family)
        .weight(weight)
        .font_features(figures)
}

/// Loads font files into `db` and returns the families they add, in file order. A file
/// that cannot be read or parsed is logged and skipped, leaving installed fonts in use.
pub fn load_bundled_fonts(db: &mut fontdb::Database, paths: &[PathBuf]) -> Vec<String> {
    let mut families: Vec<String> = Vec::new();
    for path in paths {
        let bytes = match std::fs::read(path) {
            Ok(bytes) => bytes,
            Err(error) => {
                tracing::error!(path = %path.display(), %error, "cannot read bundled font");
                continue;
            }
        };
        let ids = db.load_font_source(fontdb::Source::Binary(Arc::new(bytes)));
        if ids.is_empty() {
            tracing::error!(path = %path.display(), "bundled font has no usable faces");
        }
        for id in ids {
            // The first name is the face's (typographic) family, e.g. "Inter".
            let family = db.face(id).and_then(|face| face.families.first());
            if let Some((name, _)) = family
                && !families.contains(name)
            {
                families.push(name.clone());
            }
        }
    }
    families
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::ui::geometry::NineSlice;

    #[test]
    fn unreadable_fonts_are_skipped() {
        let mut db = fontdb::Database::new();
        let missing = PathBuf::from("no/such/font.ttf");
        let not_a_font = PathBuf::from(file!());
        assert!(load_bundled_fonts(&mut db, &[missing, not_a_font]).is_empty());
        assert_eq!(db.len(), 0);
    }

    fn sprite(textures: usize, shape: SpriteShape) -> Sprite {
        Sprite {
            textures: TextureSetId(textures),
            shape,
            material: SpriteMaterial::PLAIN,
        }
    }

    #[test]
    fn only_a_group_partly_seen_is_composed_offscreen() {
        assert!(!composed_apart(0.0) && !composed_apart(1.0));
        assert!(composed_apart(0.001) && composed_apart(0.999));
    }

    /// A frame after `frame` whose group and popup show the sprites of these numbers.
    fn next_frame(frame: &mut UiFrame, group: usize, popup: Option<(usize, f32)>) {
        frame.clear();
        let rect = Rect::new(0.0, 0.0, 9.0, 9.0);
        let uv = Rect::new(0.0, 0.0, 1.0, 1.0);
        let shown = |number| sprite(number, SpriteShape::Stretched { rect, uv });
        let mark = frame.group_mark();
        frame.group_sprites.push(shown(group));
        frame.clip_group_since(mark, rect);
        frame.group_opacity = 1.0;
        if let Some((number, opacity)) = popup {
            frame.popup_under.push(shown(0));
            frame.popup_sprites.push(shown(number));
            frame.popup_opacity = opacity;
        }
    }

    /// The numbers of the sprites fading out, and how much of them still shows.
    fn leaving(frame: &UiFrame) -> (Vec<usize>, f32) {
        let group = frame.groups()[LEAVING];
        let numbers = group.sprites.iter().map(|sprite| sprite.textures.0);
        (numbers.collect(), group.opacity)
    }

    #[test]
    fn a_popup_that_closes_fades_out_with_what_dims_the_rest() {
        let mut frame = UiFrame::default();
        for opacity in [0.5, 1.0, 1.0] {
            next_frame(&mut frame, 1, Some((7, opacity)));
            frame.fade_closed(0.25);
            assert_eq!(leaving(&frame).1, 0.0, "it is open");
        }
        for left in [0.75, 0.5, 0.25, 0.0, 0.0] {
            next_frame(&mut frame, 1, None);
            frame.fade_closed(0.25);
            assert_eq!(leaving(&frame), (vec![0, 7], left));
        }
    }

    #[test]
    fn what_opens_in_its_place_lets_the_closed_one_fade() {
        let mut frame = UiFrame::default();
        next_frame(&mut frame, 1, Some((7, 1.0)));
        frame.fade_closed(0.25);
        next_frame(&mut frame, 1, Some((8, 0.25)));
        frame.fade_closed(0.25);
        assert_eq!(leaving(&frame), (vec![0, 7], 0.75));
        next_frame(&mut frame, 1, Some((8, 0.5)));
        frame.fade_closed(0.25);
        assert_eq!(leaving(&frame), (vec![0, 7], 0.5));
    }

    #[test]
    fn a_group_fades_out_only_when_it_is_said_to_be_replaced() {
        let mut frame = UiFrame::default();
        next_frame(&mut frame, 1, None);
        frame.fade_closed(0.25);
        next_frame(&mut frame, 2, None);
        frame.fade_closed(0.25);
        assert_eq!(leaving(&frame).1, 0.0);
        next_frame(&mut frame, 3, None);
        frame.group_replaced = true;
        frame.fade_closed(0.25);
        assert_eq!(leaving(&frame), (vec![2], 0.75));
        // As it was: clipped where it was.
        assert_eq!(frame.groups()[LEAVING].clips.len(), 1);
    }

    #[test]
    fn stretched_sprite_is_one_quad() {
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        let shape = SpriteShape::Stretched {
            rect: Rect::new(10.0, 20.0, 30.0, 40.0),
            uv: Rect::new(0.0, 0.0, 1.0, 1.0),
        };
        let range = push_sprite(&mut vertices, &mut indices, &sprite(0, shape), None);
        assert_eq!(range, 0..6);
        assert_eq!(vertices[0].clip, NO_CLIP);
        assert_eq!(vertices[0].gamma, 1.0);
        assert_eq!(vertices.len(), 4);
        assert_eq!(vertices[3].position, [40.0, 60.0]);
        assert_eq!(vertices[3].uv, [1.0, 1.0]);
    }

    #[test]
    fn a_quad_sprite_keeps_its_corners() {
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        let corners = [[5.0, 0.0], [10.0, 5.0], [0.0, 5.0], [5.0, 10.0]];
        let shape = SpriteShape::Quad {
            corners,
            uv: Rect::new(0.0, 0.0, 1.0, 0.5),
        };
        let range = push_sprite(&mut vertices, &mut indices, &sprite(0, shape), None);
        assert_eq!(range, 0..6);
        assert_eq!(vertices.len(), 4);
        for (vertex, corner) in vertices.iter().zip(corners) {
            assert_eq!(vertex.position, corner);
        }
        assert_eq!(vertices[1].uv, [1.0, 0.0]);
        assert_eq!(vertices[2].uv, [0.0, 0.5]);
    }

    #[test]
    fn nine_slice_sprite_is_nine_quads() {
        let (mut vertices, mut indices) = (Vec::new(), Vec::new());
        let borders = NineSlice {
            left: 8.0,
            right: 8.0,
            top: 8.0,
            bottom: 8.0,
        };
        let layout = NineSliceLayout::new(Rect::new(0.0, 0.0, 100.0, 32.0), [64.0, 32.0], borders);
        let range = push_sprite(
            &mut vertices,
            &mut indices,
            &sprite(0, SpriteShape::NineSlice(layout)),
            Some(Rect::new(5.0, 6.0, 10.0, 20.0)),
        );
        assert_eq!(vertices[0].clip, [5.0, 6.0, 15.0, 26.0]);
        assert_eq!(range, 0..54);
        assert_eq!(vertices.len(), 16);
        assert!(indices.iter().all(|&index| index < 16));
    }

    #[test]
    fn sprite_shader_parses_and_validates() {
        let source = include_str!("../../../shaders/ui_sprite.wgsl");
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
    fn clips_cover_the_marked_run_and_nest() {
        let mut frame = UiFrame::default();
        let plain = sprite(
            0,
            SpriteShape::Stretched {
                rect: Rect::new(0.0, 0.0, 1.0, 1.0),
                uv: Rect::new(0.0, 0.0, 1.0, 1.0),
            },
        );
        frame.group_sprites.push(plain);
        let outer = frame.group_mark();
        frame.group_sprites.push(plain);
        let inner = frame.group_mark();
        frame.group_sprites.push(plain);
        frame.clip_group_since(inner, Rect::new(50.0, 0.0, 100.0, 100.0));
        frame.clip_group_since(outer, Rect::new(0.0, 0.0, 100.0, 100.0));
        frame.group_sprites.push(plain);
        let clip_of = |frame: &UiFrame, sprite: usize| {
            clip_for(&frame.group_clips, |span| span.sprites.contains(&sprite))
        };
        assert_eq!(clip_of(&frame, 0), None, "before the mark");
        assert_eq!(clip_of(&frame, 1), Some(Rect::new(0.0, 0.0, 100.0, 100.0)));
        assert_eq!(clip_of(&frame, 2), Some(Rect::new(50.0, 0.0, 50.0, 100.0)));
        assert_eq!(clip_of(&frame, 3), None, "after the span");
        frame.clear();
        assert!(frame.group_clips.is_empty());
    }

    #[test]
    fn adjacent_commands_with_same_binding_merge() {
        let mut commands = Vec::new();
        push_command(&mut commands, Binding::Set(1), 0..6);
        push_command(&mut commands, Binding::Set(1), 6..12);
        push_command(&mut commands, Binding::Set(2), 12..18);
        push_command(&mut commands, Binding::Composed(GROUP), 18..24);
        assert_eq!(commands.len(), 3);
        assert_eq!(commands[0].indices, 0..12);
    }
}
