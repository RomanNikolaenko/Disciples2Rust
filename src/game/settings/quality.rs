//! What the graphics options ([`GraphicsSettings`]) come to in the picture, in numbers. This
//! is the one place that tells what each option changes; the 3D layer, the scenery and the
//! battlefield take the numbers from here when a game opens.
//!
//! Ultra is the picture in full, as the game is made to look. The lower levels take work
//! away, and the options of the finishing (sharpening, bloom, film looks…) add to it only
//! what the player switched on.

use super::graphics::{
    AntiAliasing, EffectLevel, GraphicsSettings, OptionalQuality, Quality, ShadowDistance,
    TextureFiltering, by_level,
};
use crate::engine::render::finish::Finish;
use crate::engine::render::scene_quality::{Edges, SceneQuality};
use crate::game::settings::OptionValue as _;

/// Texels a tile of the contact shadows by the level of Shadow Quality, from Low up.
const SHADE_TEXELS: [usize; 4] = [8, 16, 24, 32];
/// How strongly fire and magic glow by the level of Bloom.
const BLOOM: [f32; 4] = [0.0, 0.4, 0.8, 1.3];

/// How much grows and lies on the map.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SceneryDetail {
    /// The shares of the plants, and of the stones, leaves, branches and bones, that the
    /// lands' rules place (0..=1). What a map places by hand is always there.
    pub vegetation: f32,
    pub objects: f32,
    /// How many times nearer than in full the simple models of what sways in the wind, and
    /// of what stands still, take the place of the whole ones (1: as in full).
    pub plants_nearer: f32,
    pub things_nearer: f32,
    /// Texels a tile of the soft shadows under things; `None`: there are none.
    pub shade_texels: Option<usize>,
    /// The share of a snowstorm's flakes that fly (0..=1).
    pub flakes: f32,
}

/// What moves and shines on the battlefield and about the hero in its window.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EffectsDetail {
    /// The banks of mist over the battlefield, and whether its fires dance.
    pub mist_banks: u32,
    pub fires_dance: bool,
    /// The share of the embers and of what leaves the dying (0..=1), and of its smoke.
    pub particles: f32,
    pub smoke: f32,
    /// Whether each of them has its glow.
    pub glows: bool,
}

impl EffectsDetail {
    /// How many of `count` embers or motes there are, and of `count` puffs of smoke.
    pub fn particles_of(&self, count: u32) -> u32 {
        (count as f32 * self.particles).round() as u32
    }

    pub fn smoke_of(&self, count: u32) -> u32 {
        (count as f32 * self.smoke).round() as u32
    }
}

impl GraphicsSettings {
    /// What the 3D layer is made with; `multisampling`: whether the graphics card can draw
    /// with several samples a pixel (else the edges are smoothed afterwards).
    pub fn scene_quality(&self, multisampling: bool) -> SceneQuality {
        let (blended_sizes, anisotropy) = match self.texture_filtering {
            TextureFiltering::Bilinear => (false, 1),
            TextureFiltering::Trilinear => (true, 1),
            TextureFiltering::Anisotropic2x => (true, 2),
            TextureFiltering::Anisotropic4x => (true, 4),
            TextureFiltering::Anisotropic8x => (true, 8),
            TextureFiltering::Anisotropic16x => (true, 16),
        };
        SceneQuality {
            edges: match self.anti_aliasing {
                AntiAliasing::Off => Edges::Rough,
                AntiAliasing::Msaa if multisampling => Edges::Sampled,
                AntiAliasing::Fxaa | AntiAliasing::Msaa => Edges::Smoothed,
            },
            // (The game's own pictures are 1024 at most.)
            largest_texture: by_level(self.texture_quality, [256, 512, 1024, u32::MAX]),
            blended_sizes,
            anisotropy,
            ground_step: by_level(
                self.terrain_quality,
                [None, Some(6.0), Some(4.0), Some(3.0)],
            ),
            shadow_steps: match self.shadow_quality {
                OptionalQuality::Off => 0,
                OptionalQuality::Low => 3,
                OptionalQuality::Medium => 4,
                OptionalQuality::High => 6,
                OptionalQuality::Ultra => 7,
            },
            shadows_from: match self.shadow_distance {
                ShadowDistance::Near => 320.0,
                ShadowDistance::Medium => 180.0,
                ShadowDistance::Far => 0.0,
            },
            grain: by_level(self.material_quality, [0.0, 0.0, 0.6, 1.0]),
            crumbs: by_level(self.material_quality, [false, true, true, true]),
            lava: by_level(self.effects_quality, [0, 1, 2, 3]),
            powder: by_level(self.weather_effects_quality, [0, 1, 2, 2]),
            veils: by_level(self.weather_effects_quality, [0, 14, 22, 28]),
            mist: self.fog_quality.index() as u32,
            finish: self.finish(),
        }
    }

    fn finish(&self) -> Finish {
        let level = self.post_processing_quality;
        let finish = Finish {
            sharpening: f32::from(self.image_sharpening) / 100.0,
            bloom: BLOOM[self.bloom.index()],
            bloom_sizes: by_level(level, [3, 4, 5, 6]),
            depth_of_field: self.depth_of_field,
            motion_blur: self.motion_blur,
            blur_samples: by_level(level, [6, 9, 14, 22]),
            color_grading: self.color_grading,
            vignette: self.vignette,
            film_grain: self.film_grain,
            chromatic_aberration: self.chromatic_aberration,
        };
        // How well nothing is done makes no difference.
        if finish.is_nothing() {
            Finish::default()
        } else {
            finish
        }
    }

    pub fn scenery_detail(&self) -> SceneryDetail {
        let distance = by_level(self.view_distance, [2.0, 1.5, 1.2, 1.0]);
        let shades = match self.shadow_quality {
            OptionalQuality::Off => None,
            OptionalQuality::Low => Some(SHADE_TEXELS[0]),
            OptionalQuality::Medium => Some(SHADE_TEXELS[1]),
            OptionalQuality::High => Some(SHADE_TEXELS[2]),
            OptionalQuality::Ultra => Some(SHADE_TEXELS[3]),
        };
        SceneryDetail {
            vegetation: by_level(self.vegetation_density, [0.35, 0.6, 0.85, 1.0]),
            objects: by_level(self.object_detail, [0.35, 0.6, 0.85, 1.0]),
            plants_nearer: distance * by_level(self.foliage_quality, [2.0, 1.5, 1.2, 1.0]),
            things_nearer: distance * by_level(self.geometry_quality, [3.0, 2.0, 1.4, 1.0]),
            shade_texels: shades.filter(|_| self.contact_shadows),
            flakes: self.particles(),
        }
    }

    pub fn effects_detail(&self) -> EffectsDetail {
        EffectsDetail {
            mist_banks: by_level(self.effects_quality, [0, 3, 5, 5]),
            fires_dance: self.effects_quality != Quality::Low,
            particles: self.particles(),
            glows: self.particle_quality != Quality::Low,
            smoke: by_level(self.particle_quality, [0.0, 0.0, 0.6, 1.0]),
        }
    }

    fn particles(&self) -> f32 {
        by_level(self.particle_density, [0.3, 0.55, 0.8, 1.0])
    }

    /// Whether anything the finishing does is worked out with samples or sizes that
    /// Post Processing Quality sets.
    pub fn blurs_anything(&self) -> bool {
        self.bloom != EffectLevel::Off || self.depth_of_field || self.motion_blur
    }
}

impl Default for SceneryDetail {
    /// All of it.
    fn default() -> Self {
        GraphicsSettings::preset(Quality::Ultra).scenery_detail()
    }
}

impl Default for EffectsDetail {
    /// All of it.
    fn default() -> Self {
        GraphicsSettings::preset(Quality::Ultra).effects_detail()
    }
}

#[cfg(test)]
impl GraphicsSettings {
    /// The options told by the environment variable `name`, for pictures drawn by tests:
    /// a preset's name (Ultra without one) and options as in a settings file, parted by
    /// semicolons.
    pub fn from_env(name: &str) -> Self {
        let told = std::env::var(name).unwrap_or_default();
        let (options, level): (Vec<&str>, Vec<&str>) =
            (told.split(';').filter(|item| !item.trim().is_empty()))
                .partition(|item| item.contains('='));
        let level = level.first().map_or("Ultra", |level| level.trim());
        let level = (Quality::ALL.iter()).find(|known| known.label() == level);
        let mut all = toml::Table::try_from(Self::preset(*level.unwrap())).unwrap();
        all.extend(options.join("\n").parse::<toml::Table>().unwrap());
        all.try_into().unwrap()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::settings::graphics::GraphicsOption;

    #[test]
    fn ultra_is_the_picture_in_full() {
        let ultra = GraphicsSettings::preset(Quality::Ultra);
        let quality = ultra.scene_quality(true);
        let full = SceneQuality {
            // The player's own choice, up to the most there is.
            anisotropy: 16,
            ..SceneQuality::default()
        };
        assert_eq!(quality, full);
        assert!(quality.finish.is_nothing(), "nothing is added unasked");
        let whole = SceneryDetail {
            vegetation: 1.0,
            objects: 1.0,
            plants_nearer: 1.0,
            things_nearer: 1.0,
            shade_texels: Some(32),
            flakes: 1.0,
        };
        assert_eq!(ultra.scenery_detail(), whole);
    }

    /// All the numbers one set of options comes to.
    fn numbers(g: &GraphicsSettings) -> (SceneQuality, SceneryDetail, EffectsDetail) {
        (
            g.scene_quality(true),
            g.scenery_detail(),
            g.effects_detail(),
        )
    }

    #[test]
    fn every_option_changes_something_at_every_step() {
        // The scale and its target are followed by the application while a game runs, and
        // the pictures the game has now are no larger than what High already allows.
        let elsewhere = [
            GraphicsOption::ResolutionScale,
            GraphicsOption::DynamicResolution,
            GraphicsOption::DynamicResolutionTarget,
            GraphicsOption::UpscalingMethod,
            GraphicsOption::UpscalingQuality,
        ];
        let mut all_on = GraphicsSettings::preset(Quality::Ultra);
        all_on.bloom = EffectLevel::High;
        for option in GraphicsOption::ALL {
            if elsewhere.contains(&option) {
                continue;
            }
            let mut before = None;
            for index in 0..option.count() {
                let mut g = all_on;
                option.select(&mut g, index);
                let now = numbers(&g);
                assert_ne!(before, Some(now), "{option:?} at {index}");
                before = Some(now);
            }
        }
    }

    #[test]
    fn lower_presets_never_ask_for_more() {
        let levels = [Quality::Low, Quality::Medium, Quality::High, Quality::Ultra];
        for pair in levels.windows(2) {
            let [low, high] = [pair[0], pair[1]].map(|level| {
                let g = GraphicsSettings::preset(level);
                (g.scene_quality(true), g.scenery_detail())
            });
            assert!(low.0.largest_texture <= high.0.largest_texture);
            assert!(low.0.shadow_steps <= high.0.shadow_steps);
            assert!(low.0.shadows_from >= high.0.shadows_from);
            assert!(low.0.grain <= high.0.grain && low.0.lava <= high.0.lava);
            let step = |q: &SceneQuality| q.ground_step.unwrap_or(f32::INFINITY);
            assert!(step(&low.0) >= step(&high.0));
            assert!(low.1.vegetation <= high.1.vegetation && low.1.objects <= high.1.objects);
            assert!(low.1.plants_nearer >= high.1.plants_nearer);
            assert!(low.1.shade_texels <= high.1.shade_texels);
        }
    }

    #[test]
    fn a_card_without_multisampling_smooths_the_edges_afterwards() {
        let ultra = GraphicsSettings::preset(Quality::Ultra);
        assert_eq!(ultra.scene_quality(false).edges, Edges::Smoothed);
        let off = GraphicsSettings {
            anti_aliasing: AntiAliasing::Off,
            ..ultra
        };
        assert_eq!(off.scene_quality(true).edges, Edges::Rough);
    }

    #[test]
    fn without_shadows_nothing_is_shaded() {
        let g = GraphicsSettings {
            shadow_quality: OptionalQuality::Off,
            ..GraphicsSettings::preset(Quality::Ultra)
        };
        assert_eq!(g.scene_quality(true).shadow_steps, 0);
        assert_eq!(g.scenery_detail().shade_texels, None);
    }
}
