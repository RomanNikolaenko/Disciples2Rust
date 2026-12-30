//! How much work goes into the 3D layer's picture (see [`SceneRenderer`]).
//!
//! In full, as [`SceneQuality::default`] has it, the picture is what the game is made to
//! look like; everything here but the [`Finish`] only takes from that, so that weaker
//! graphics cards keep up.
//!
//! What the shaders leave out they are told when their pipelines are made (their
//! `override` values), so it costs nothing at all; that is why the quality is chosen when the
//! renderer is made and stays.
//!
//! [`SceneRenderer`]: super::scene_renderer::SceneRenderer

use super::finish::Finish;
use crate::engine::assets::RgbaImage;

/// Samples per pixel of [`Edges::Sampled`]; `shaders/things.wgsl` puts as many together.
pub const EDGE_SAMPLES: u32 = 4;

/// How the edges of what stands on the ground are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edges {
    /// In steps, as the pixels lie.
    Rough,
    /// Smoothed in the finished picture (`fs_smoothed` in `shaders/things.wgsl`).
    Smoothed,
    /// Drawn with [`EDGE_SAMPLES`] samples a pixel. Only where the graphics card can.
    Sampled,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SceneQuality {
    pub edges: Edges,
    /// The most texels along a side of a model's or a surface's picture: larger ones are
    /// uploaded smaller.
    pub largest_texture: u32,
    /// Whether a picture's sizes blend into each other, or change along a line.
    pub blended_sizes: bool,
    /// The most samples taken of a picture seen at a slant (1: one).
    pub anisotropy: u16,
    /// How finely the ground is followed into its depth: the pixels a step spans, the fewer
    /// the finer; `None`: it is flat as a picture.
    pub ground_step: Option<f32>,
    /// The most steps from the ground towards the sun, which tell its own shadows (0: it has
    /// none), and from how many pixels a tile on there are any.
    pub shadow_steps: u32,
    pub shadows_from: f32,
    /// How much of the fine grain the ground shows from close by (0..1).
    pub grain: f32,
    /// Whether the edges of snow on things, and of the ground about their feet, crumble.
    pub crumbs: bool,
    /// How much of what moves on the ground there is (see `alive` in `shaders/ground.wgsl`):
    /// of the lava's motions (0..=3), of the snow on the wind (0..=2), of the mist (0..=3).
    pub lava: u32,
    pub powder: u32,
    pub mist: u32,
    /// The veils of powder in a snowstorm.
    pub veils: u32,
    /// What is done to the picture once it is drawn.
    pub finish: Finish,
}

impl Default for SceneQuality {
    /// The picture in full.
    fn default() -> Self {
        Self {
            edges: Edges::Sampled,
            largest_texture: u32::MAX,
            blended_sizes: true,
            anisotropy: 4,
            ground_step: Some(3.0),
            shadow_steps: 7,
            shadows_from: 0.0,
            grain: 1.0,
            crumbs: true,
            lava: 3,
            powder: 2,
            mist: 3,
            veils: 28,
            finish: Finish::default(),
        }
    }
}

/// Values for a shader's `override`s, by their names.
pub(super) type Constants<'a> = &'a [(&'a str, f64)];

impl SceneQuality {
    /// Samples per pixel of what stands on the ground.
    pub(super) fn samples(&self) -> u32 {
        match self.edges {
            Edges::Sampled => EDGE_SAMPLES,
            Edges::Rough | Edges::Smoothed => 1,
        }
    }

    /// For `shaders/ground.wgsl`.
    pub(super) fn ground_constants(&self) -> [(&'static str, f64); 7] {
        [
            (
                "STEP_PIXELS",
                f64::from(self.ground_step.map_or(0.0, |step| step.max(1.0))),
            ),
            ("SHADOW_STEPS", f64::from(self.shadow_steps)),
            ("SHADOWS_FROM", f64::from(self.shadows_from.max(0.0))),
            ("FINE", f64::from(self.grain.clamp(0.0, 1.0))),
            ("LAVA", f64::from(self.lava)),
            ("POWDER", f64::from(self.powder)),
            ("MIST", f64::from(self.mist)),
        ]
    }

    /// For `shaders/props.wgsl`.
    pub(super) fn props_constants(&self) -> [(&'static str, f64); 1] {
        [("CRUMBS", f64::from(u8::from(self.crumbs)))]
    }

    /// For `shaders/snowfall.wgsl`.
    pub(super) fn snowfall_constants(&self) -> [(&'static str, f64); 1] {
        [("VEILS", f64::from(self.veils))]
    }

    /// A picture's sizes, `chain` from the largest down, without those too large.
    pub(super) fn sized(&self, mut chain: Vec<RgbaImage>) -> Vec<RgbaImage> {
        let fits = |image: &RgbaImage| image.width.max(image.height) <= self.largest_texture;
        let first = (chain.iter().position(fits)).unwrap_or(chain.len().saturating_sub(1));
        chain.drain(..first);
        chain
    }

    /// The sampler of the models' and the ground's pictures, which repeat.
    pub(super) fn sampler(&self, device: &wgpu::Device, label: &str) -> wgpu::Sampler {
        let sizes = if self.blended_sizes {
            wgpu::MipmapFilterMode::Linear
        } else {
            wgpu::MipmapFilterMode::Nearest
        };
        device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some(label),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: sizes,
            // (Only where the sizes blend too, or the sampler is refused; adapters
            // without it ignore it.)
            anisotropy_clamp: if self.blended_sizes {
                self.anisotropy.clamp(1, 16)
            } else {
                1
            },
            ..Default::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_too_large_begin_with_a_smaller_size() {
        let chain = |sides: &[u32]| -> Vec<RgbaImage> {
            (sides.iter())
                .map(|&side| RgbaImage::solid(side, (side / 2).max(1), [9; 4]))
                .collect()
        };
        let sides = |largest_texture, chain| -> Vec<u32> {
            let quality = SceneQuality {
                largest_texture,
                ..SceneQuality::default()
            };
            let kept = quality.sized(chain);
            kept.iter().map(|image| image.width).collect()
        };
        let whole = [1024, 512, 256, 128];
        assert_eq!(sides(u32::MAX, chain(&whole)), whole);
        assert_eq!(sides(1024, chain(&whole)), whole);
        assert_eq!(sides(300, chain(&whole)), [256, 128]);
        assert_eq!(sides(1, chain(&whole)), [128], "one is always left");
        assert!(sides(1, Vec::new()).is_empty());
    }

    #[test]
    fn the_shaders_by_themselves_draw_the_picture_in_full() {
        // What a shader takes without being told anything is the full look, and every value
        // it is told is one it has.
        let quality = SceneQuality::default();
        let shaders = [
            (
                include_str!("../../../shaders/ground.wgsl"),
                &quality.ground_constants()[..],
            ),
            (
                include_str!("../../../shaders/props.wgsl"),
                &quality.props_constants()[..],
            ),
            (
                include_str!("../../../shaders/snowfall.wgsl"),
                &quality.snowfall_constants()[..],
            ),
        ];
        for (source, constants) in shaders {
            assert_eq!(source.matches("\noverride ").count(), constants.len());
            for (name, value) in constants {
                let start = source.find(&format!("\noverride {name}: ")).unwrap();
                let line = source[start + 1..].lines().next().unwrap();
                let (_, told) = line.trim_end_matches(';').split_once(" = ").unwrap();
                let told = match told {
                    "true" => 1.0,
                    number => number.trim_end_matches('u').parse::<f64>().unwrap(),
                };
                assert_eq!(told, *value, "{name}");
            }
        }
    }
}
