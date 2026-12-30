//! What is done to the 3D layer's picture once it is drawn (`shaders/finish.wgsl`):
//! sharpening, glow, blurs and the looks of a film, as [`Finish`] asks for.

use bytemuck::{Pod, Zeroable};
use glam::Affine2;

use super::scene_quality::Constants;

/// The glow is worked out in this format: more shades than a screen's, and lights can add up.
const GLOW_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// The smallest picture of the glow is at least this many pixels a side.
const LEAST_GLOW: u32 = 4;

/// What is done to the finished picture. By default nothing, which also costs nothing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Finish {
    /// 0..1.
    pub sharpening: f32,
    /// How strongly what shines (fire, magic) glows; 0: not at all.
    pub bloom: f32,
    /// How many times the picture is halved for the glow: the more, the wider it reaches.
    pub bloom_sizes: u32,
    /// Blurred towards the top and the bottom of the screen, and along the camera's way; each
    /// with this many samples.
    pub depth_of_field: bool,
    pub motion_blur: bool,
    pub blur_samples: u32,
    pub color_grading: bool,
    pub vignette: bool,
    pub film_grain: bool,
    pub chromatic_aberration: bool,
}

impl Default for Finish {
    fn default() -> Self {
        Self {
            sharpening: 0.0,
            bloom: 0.0,
            bloom_sizes: 5,
            depth_of_field: false,
            motion_blur: false,
            blur_samples: 12,
            color_grading: false,
            vignette: false,
            film_grain: false,
            chromatic_aberration: false,
        }
    }
}

impl Finish {
    /// Whether it leaves the picture as it is.
    pub fn is_nothing(&self) -> bool {
        self.sharpening <= 0.0
            && self.bloom <= 0.0
            && !self.depth_of_field
            && !self.motion_blur
            && !self.color_grading
            && !self.vignette
            && !self.film_grain
            && !self.chromatic_aberration
    }

    /// For `fs_finish` in `shaders/finish.wgsl`.
    fn constants(&self) -> [(&'static str, f64); 9] {
        let flag = |on: bool| f64::from(u8::from(on));
        [
            ("SHARPENING", f64::from(self.sharpening.clamp(0.0, 1.0))),
            // (Its pictures add up: as bright however many there are.)
            (
                "BLOOM",
                f64::from(self.bloom.max(0.0) / self.bloom_sizes.max(1) as f32),
            ),
            ("DEPTH_OF_FIELD", flag(self.depth_of_field)),
            ("MOTION_BLUR", flag(self.motion_blur)),
            ("GRADING", flag(self.color_grading)),
            ("VIGNETTE", flag(self.vignette)),
            ("FILM_GRAIN", flag(self.film_grain)),
            ("ABERRATION", flag(self.chromatic_aberration)),
            ("SAMPLES", f64::from(self.blur_samples.max(1))),
        ]
    }
}

/// Mirrors `Frame` in `shaders/finish.wgsl`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
struct FrameUniforms {
    size: [f32; 4],
    since: [f32; 4],
    moved: [f32; 4],
}

impl FrameUniforms {
    fn new(size: [u32; 2], frame: &FinishedFrame) -> Self {
        let [width, height] = size.map(|side| side.max(1) as f32);
        let since = frame.ground_since.unwrap_or(Affine2::IDENTITY);
        let (x, y, moved) = (
            since.matrix2.x_axis,
            since.matrix2.y_axis,
            since.translation,
        );
        Self {
            size: [width, height, 1.0 / width, 1.0 / height],
            since: [x.x, x.y, y.x, y.y],
            moved: [
                moved.x,
                moved.y,
                frame.time,
                f32::from(u8::from(frame.whole)),
            ],
        }
    }
}

/// What a frame tells about its picture.
#[derive(Debug, Clone, Copy)]
pub(super) struct FinishedFrame {
    /// Whether it fills the layer, or is figures on a stage.
    pub whole: bool,
    /// See `SceneView::ground_since`.
    pub ground_since: Option<Affine2>,
    pub time: f32,
}

/// A picture that is drawn and then read.
struct Page {
    view: wgpu::TextureView,
    read: wgpu::BindGroup,
}

/// The pictures of one size of the layer.
struct Pages {
    size: [u32; 2],
    /// The layer's own, to read.
    layer: wgpu::BindGroup,
    finished: wgpu::TextureView,
    /// The glow, each picture half as large as the one before.
    glow: Vec<Page>,
}

pub(super) struct Finisher {
    finish: Finish,
    color_format: wgpu::TextureFormat,
    frame_uniforms: wgpu::Buffer,
    frame_bind_group: wgpu::BindGroup,
    picture_layout: wgpu::BindGroupLayout,
    glow_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    finish_pipeline: wgpu::RenderPipeline,
    /// Of the glow: what shines, ever smaller, and back up.
    bright_pipeline: wgpu::RenderPipeline,
    smaller_pipeline: wgpu::RenderPipeline,
    larger_pipeline: wgpu::RenderPipeline,
    pages: Pages,
    glow_bind_group: wgpu::BindGroup,
}

impl Finisher {
    /// For a layer of `color_format`, whose picture is `layer` now.
    pub fn new(
        device: &wgpu::Device,
        color_format: wgpu::TextureFormat,
        finish: Finish,
        layer: &wgpu::TextureView,
    ) -> Self {
        let source = include_str!("../../../shaders/finish.wgsl");
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("finish"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        let texture = wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let layout = |label, entries: &[wgpu::BindGroupLayoutEntry]| {
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some(label),
                entries,
            })
        };
        let frame_layout = layout(
            "finish frame layout",
            &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(size_of::<FrameUniforms>() as u64),
                },
                count: None,
            }],
        );
        let sampler_entry = wgpu::BindGroupLayoutEntry {
            binding: 1,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        };
        let picture_layout = layout("finish picture layout", &[texture, sampler_entry]);
        let glow_layout = layout("finish glow layout", &[texture]);

        let groups = [
            Some(&frame_layout),
            Some(&picture_layout),
            Some(&glow_layout),
        ];
        let pipeline = |entry: &str, format, blend, constants| {
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some("finish"),
                bind_group_layouts: &groups[..if entry == "fs_finish" { 3 } else { 2 }],
                immediate_size: 0,
            });
            create_pipeline(device, &shader, &layout, entry, format, blend, constants)
        };
        let constants = finish.constants();
        let finish_pipeline = pipeline("fs_finish", color_format, None, &constants[..]);
        let bright_pipeline = pipeline("fs_bright", GLOW_FORMAT, None, &[]);
        let smaller_pipeline = pipeline("fs_smaller", GLOW_FORMAT, None, &[]);
        let added = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        };
        let add = Some(wgpu::BlendState {
            color: added,
            alpha: added,
        });
        let larger_pipeline = pipeline("fs_larger", GLOW_FORMAT, add, &[]);

        let frame_uniforms = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("finish frame"),
            size: size_of::<FrameUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let frame_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("finish frame"),
            layout: &frame_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: frame_uniforms.as_entire_binding(),
            }],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("finish sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let layouts = Layouts {
            picture: &picture_layout,
            glow: &glow_layout,
            sampler: &sampler,
        };
        let (pages, glow_bind_group) = layouts.pages(device, color_format, &finish, layer);
        Self {
            finish,
            color_format,
            frame_uniforms,
            frame_bind_group,
            picture_layout,
            glow_layout,
            sampler,
            finish_pipeline,
            bright_pipeline,
            smaller_pipeline,
            larger_pipeline,
            pages,
            glow_bind_group,
        }
    }

    /// Follows the layer's picture, which is `layer` from now on.
    pub fn follow(&mut self, device: &wgpu::Device, layer: &wgpu::TextureView) {
        let layouts = Layouts {
            picture: &self.picture_layout,
            glow: &self.glow_layout,
            sampler: &self.sampler,
        };
        (self.pages, self.glow_bind_group) =
            layouts.pages(device, self.color_format, &self.finish, layer);
    }

    /// The finished picture, as large as the layer's.
    pub fn view(&self) -> &wgpu::TextureView {
        &self.pages.finished
    }

    pub fn run(
        &self,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        frame: &FinishedFrame,
    ) {
        let uniforms = FrameUniforms::new(self.pages.size, frame);
        queue.write_buffer(&self.frame_uniforms, 0, bytemuck::bytes_of(&uniforms));
        let clear = wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT);
        let mut draw = |view, load, pipeline, groups: &[&wgpu::BindGroup]| {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("finish pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(pipeline);
            for (index, group) in groups.iter().enumerate() {
                pass.set_bind_group(index as u32, *group, &[]);
            }
            pass.draw(0..3, 0..1);
        };
        let (pages, by) = (&self.pages, &self.frame_bind_group);
        if self.finish.bloom > 0.0 && frame.whole {
            let mut from = &pages.layer;
            let mut pipeline = &self.bright_pipeline;
            for page in &pages.glow {
                draw(&page.view, clear, pipeline, &[by, from]);
                from = &page.read;
                pipeline = &self.smaller_pipeline;
            }
            for pair in pages.glow.windows(2).rev() {
                let (larger, smaller) = (&pair[0].view, &pair[1].read);
                draw(
                    larger,
                    wgpu::LoadOp::Load,
                    &self.larger_pipeline,
                    &[by, smaller],
                );
            }
        }
        let groups = [by, &pages.layer, &self.glow_bind_group];
        draw(&pages.finished, clear, &self.finish_pipeline, &groups);
    }
}

/// What the pictures are read through.
struct Layouts<'a> {
    picture: &'a wgpu::BindGroupLayout,
    glow: &'a wgpu::BindGroupLayout,
    sampler: &'a wgpu::Sampler,
}

impl Layouts<'_> {
    /// The pictures for `layer`, and the glow as the finishing pass reads it.
    fn pages(
        &self,
        device: &wgpu::Device,
        color_format: wgpu::TextureFormat,
        finish: &Finish,
        layer: &wgpu::TextureView,
    ) -> (Pages, wgpu::BindGroup) {
        let size = [layer.texture().width(), layer.texture().height()];
        let read = |view: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("finish picture"),
                layout: self.picture,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(self.sampler),
                    },
                ],
            })
        };
        let glow: Vec<Page> = glow_sizes(size, finish)
            .into_iter()
            .map(|size| {
                let view = create_view(device, "glow", GLOW_FORMAT, size);
                Page {
                    read: read(&view),
                    view,
                }
            })
            .collect();
        // Without glow something has to stand in its place; it is not read.
        let shown = glow.first().map_or(layer, |page| &page.view);
        let glow_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("finish glow"),
            layout: self.glow,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(shown),
            }],
        });
        let pages = Pages {
            size,
            layer: read(layer),
            finished: create_view(device, "finished 3D layer", color_format, size),
            glow,
        };
        (pages, glow_bind_group)
    }
}

/// The sizes of the glow's pictures for a layer of `size`.
fn glow_sizes(size: [u32; 2], finish: &Finish) -> Vec<[u32; 2]> {
    if finish.bloom <= 0.0 {
        return Vec::new();
    }
    let halved = |size: &[u32; 2]| Some(size.map(|side| (side / 2).max(1)));
    std::iter::successors(halved(&size), halved)
        .take(finish.bloom_sizes.max(1) as usize)
        .enumerate()
        .take_while(|(index, size)| *index == 0 || size.iter().all(|side| *side >= LEAST_GLOW))
        .map(|(_, size)| size)
        .collect()
}

fn create_view(
    device: &wgpu::Device,
    label: &str,
    format: wgpu::TextureFormat,
    [width, height]: [u32; 2],
) -> wgpu::TextureView {
    let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
    // Tests read the pictures back.
    #[cfg(test)]
    let usage = usage | wgpu::TextureUsages::COPY_SRC;
    device
        .create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage,
            view_formats: &[],
        })
        .create_view(&wgpu::TextureViewDescriptor::default())
}

fn create_pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    layout: &wgpu::PipelineLayout,
    entry: &str,
    format: wgpu::TextureFormat,
    blend: Option<wgpu::BlendState>,
    constants: Constants<'_>,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("finish"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_screen"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(entry),
            compilation_options: wgpu::PipelineCompilationOptions {
                constants,
                ..Default::default()
            },
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_glow_halves_until_it_is_too_small() {
        let finish = Finish {
            bloom: 0.5,
            bloom_sizes: 4,
            ..Finish::default()
        };
        assert_eq!(
            glow_sizes([1920, 1080], &finish),
            [[960, 540], [480, 270], [240, 135], [120, 67]]
        );
        assert_eq!(glow_sizes([40, 20], &finish), [[20, 10], [10, 5]]);
        assert_eq!(glow_sizes([1, 1], &finish), [[1, 1]], "there is always one");
        assert!(glow_sizes([1920, 1080], &Finish::default()).is_empty());
    }

    #[test]
    fn nothing_wanted_is_nothing_done() {
        assert!(Finish::default().is_nothing());
        let each = [
            Finish {
                sharpening: 0.1,
                ..Finish::default()
            },
            Finish {
                bloom: 0.1,
                ..Finish::default()
            },
            Finish {
                depth_of_field: true,
                ..Finish::default()
            },
            Finish {
                motion_blur: true,
                ..Finish::default()
            },
            Finish {
                color_grading: true,
                ..Finish::default()
            },
            Finish {
                vignette: true,
                ..Finish::default()
            },
            Finish {
                film_grain: true,
                ..Finish::default()
            },
            Finish {
                chromatic_aberration: true,
                ..Finish::default()
            },
        ];
        assert!(each.iter().all(|finish| !finish.is_nothing()));
    }

    #[test]
    fn the_shader_knows_every_value_it_is_told() {
        let source = include_str!("../../../shaders/finish.wgsl");
        let constants = Finish::default().constants();
        assert_eq!(source.matches("\noverride ").count(), constants.len());
        for (name, _) in constants {
            assert!(source.contains(&format!("\noverride {name}: ")), "{name}");
        }
    }
}
