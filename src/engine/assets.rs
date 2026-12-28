//! Loading of image assets from the `assets` directory.
//!
//! Color conventions: color images are sRGB-encoded RGBA8. [`load_rgba`] returns straight
//! (non-premultiplied) alpha; [`premultiply_srgb`] converts to premultiplied alpha for
//! upload, doing the multiplication in linear space. Masks (e.g. glow masks) are linear
//! single-channel data and are loaded with [`load_mask`].

use std::path::{Path, PathBuf};

use thiserror::Error;

#[derive(Debug, Error)]
pub enum AssetError {
    #[error("failed to read `{path}`: {source}")]
    Read {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("failed to decode `{path}`: {source}")]
    Decode {
        path: PathBuf,
        #[source]
        source: image::ImageError,
    },
}

/// RGBA8 pixels, row-major, sRGB-encoded color.
#[derive(Debug, Clone, PartialEq)]
pub struct RgbaImage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl RgbaImage {
    /// A single-color image (used as a fallback for missing assets).
    pub fn solid(width: u32, height: u32, rgba: [u8; 4]) -> Self {
        let pixels = rgba.repeat((width * height) as usize);
        Self {
            width,
            height,
            pixels,
        }
    }
}

/// Heights 0..1, row-major. Stored as lossless WebP with 16 bits per height: red the
/// high byte, green the low one (a plain gray image reads the same as 8-bit heights);
/// 16-bit grayscale images also load.
#[derive(Debug, Clone, PartialEq)]
pub struct HeightImage {
    pub width: u32,
    pub height: u32,
    pub values: Vec<f32>,
}

impl HeightImage {
    /// The height at (`u`, `v`) (0..1 across, pixel centers at (i + 0.5) / side),
    /// bilinear, clamped at the borders.
    pub fn sample(&self, u: f32, v: f32) -> f32 {
        if self.values.is_empty() {
            return 0.0;
        }
        let (w, h) = (self.width as usize, self.height as usize);
        let x = (u * self.width as f32 - 0.5).clamp(0.0, (w - 1) as f32);
        let y = (v * self.height as f32 - 0.5).clamp(0.0, (h - 1) as f32);
        let (x0, y0) = (x.floor() as usize, y.floor() as usize);
        let (x1, y1) = ((x0 + 1).min(w - 1), (y0 + 1).min(h - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let at = |x: usize, y: usize| self.values[y * w + x];
        let top = at(x0, y0) + (at(x1, y0) - at(x0, y0)) * fx;
        let bottom = at(x0, y1) + (at(x1, y1) - at(x0, y1)) * fx;
        top + (bottom - top) * fy
    }
}

/// Loads a height map (see [`HeightImage`]): 0 at the lowest, 1 at the highest.
pub fn load_height(path: &Path) -> Result<HeightImage, AssetError> {
    let image = decode(path)?;
    let (width, height) = (image.width(), image.height());
    let values = if image.color().bytes_per_pixel() / image.color().channel_count() > 1 {
        // 16-bit gray (or color, read as gray).
        image
            .into_luma16()
            .into_raw()
            .into_iter()
            .map(|value| f32::from(value) / 65535.0)
            .collect()
    } else {
        image
            .into_rgb8()
            .as_raw()
            .as_chunks::<3>()
            .0
            .iter()
            .map(|&[high, low, _]| f32::from(u16::from(high) << 8 | u16::from(low)) / 65535.0)
            .collect()
    };
    Ok(HeightImage {
        width,
        height,
        values,
    })
}

/// Single-channel (linear) image, row-major.
#[derive(Debug, Clone)]
pub struct MaskImage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// The `assets` directory: next to the executable for shipped builds, otherwise the
/// current directory (`cargo run` from the repository root).
pub fn assets_dir() -> PathBuf {
    let beside_exe = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|dir| dir.join("assets")));
    match beside_exe {
        Some(dir) if dir.is_dir() => dir,
        _ => PathBuf::from("assets"),
    }
}

/// Loads a color image with straight alpha.
pub fn load_rgba(path: &Path) -> Result<RgbaImage, AssetError> {
    let image = decode(path)?.into_rgba8();
    Ok(RgbaImage {
        width: image.width(),
        height: image.height(),
        pixels: image.into_raw(),
    })
}

/// Loads a mask (white = full effect). Color is reduced to luma and multiplied by alpha,
/// so "white on opaque black" and "white with an alpha falloff" mean the same thing.
pub fn load_mask(path: &Path) -> Result<MaskImage, AssetError> {
    let image = decode(path)?.into_luma_alpha8();
    let (width, height) = image.dimensions();
    Ok(MaskImage {
        width,
        height,
        pixels: luma_alpha_to_mask(&image.into_raw()),
    })
}

fn luma_alpha_to_mask(luma_alpha: &[u8]) -> Vec<u8> {
    luma_alpha
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&[luma, alpha]| ((u16::from(luma) * u16::from(alpha) + 127) / 255) as u8)
        .collect()
}

fn decode(path: &Path) -> Result<image::DynamicImage, AssetError> {
    let bytes = std::fs::read(path).map_err(|source| AssetError::Read {
        path: path.to_owned(),
        source,
    })?;
    image::load_from_memory(&bytes).map_err(|source| AssetError::Decode {
        path: path.to_owned(),
        source,
    })
}

/// Converts sRGB-encoded straight-alpha RGBA8 pixels to premultiplied alpha in place.
///
/// The color is decoded to linear, multiplied by alpha and re-encoded, so the result is
/// correct when sampled from an `*Srgb` texture (which decodes back to linear). Doing the
/// multiplication on encoded values instead would darken semi-transparent edges.
pub fn premultiply_srgb(pixels: &mut [u8]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        match pixel[3] {
            255 => {}
            0 => pixel[..3].fill(0),
            alpha => {
                let alpha = f32::from(alpha) / 255.0;
                for channel in &mut pixel[..3] {
                    let linear = srgb_to_linear(f32::from(*channel) / 255.0) * alpha;
                    *channel = (linear_to_srgb(linear) * 255.0).round() as u8;
                }
            }
        }
    }
}

pub fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

pub fn linear_to_srgb(c: f32) -> f32 {
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Packs heights 0..1 into RGB8 pixels as [`load_height`] reads them, as
    /// `examples/import_ground_textures.rs` writes them (blue repeats red,
    /// so the image looks like the heights in gray-red).
    fn pack_heights(values: &[f32]) -> Vec<u8> {
        values
            .iter()
            .flat_map(|&value| {
                let [high, low] = ((value.clamp(0.0, 1.0) * 65535.0).round() as u16).to_be_bytes();
                [high, low, high]
            })
            .collect()
    }

    #[test]
    fn heights_survive_webp_packing_and_gray_reads_as_eight_bits() {
        let dir = std::env::temp_dir().join(format!("d2r-heights-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let values = [0.0, 0.25, 0.123_456, 1.0];
        let packed = pack_heights(&values);
        let path = dir.join("packed.webp");
        let file = std::io::BufWriter::new(std::fs::File::create(&path).unwrap());
        image::codecs::webp::WebPEncoder::new_lossless(file)
            .encode(&packed, 2, 2, image::ExtendedColorType::Rgb8)
            .unwrap();
        let loaded = load_height(&path).unwrap();
        assert_eq!((loaded.width, loaded.height), (2, 2));
        for (got, want) in loaded.values.iter().zip(values) {
            assert!((got - want).abs() <= 0.5 / 65535.0, "{got} vs {want}");
        }
        let gray = dir.join("gray.png");
        image::GrayImage::from_raw(1, 1, vec![51])
            .unwrap()
            .save(&gray)
            .unwrap();
        assert!((load_height(&gray).unwrap().values[0] - 0.2).abs() < 1e-6);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn opaque_and_transparent_pixels() {
        let mut pixels = [200, 100, 50, 255, 200, 100, 50, 0];
        premultiply_srgb(&mut pixels);
        assert_eq!(pixels, [200, 100, 50, 255, 0, 0, 0, 0]);
    }

    #[test]
    fn half_alpha_halves_linear_light() {
        let mut pixels = [255, 255, 255, 128];
        premultiply_srgb(&mut pixels);
        // Linear 1.0 * (128/255) ≈ 0.502 encodes to ≈ 0.736 → 188, not 128.
        assert_eq!(&pixels[..3], &[188, 188, 188]);
        assert_eq!(pixels[3], 128);
    }

    #[test]
    fn transfer_functions_round_trip() {
        for value in [0.0, 0.002, 0.2, 0.5, 0.9, 1.0] {
            let back = linear_to_srgb(srgb_to_linear(value));
            assert!((back - value).abs() < 1e-5, "{value} -> {back}");
        }
    }

    #[test]
    fn mask_strength_is_luma_times_alpha() {
        // Opaque white, opaque black, white at half alpha, transparent white.
        let mask = luma_alpha_to_mask(&[255, 255, 0, 255, 255, 128, 255, 0]);
        assert_eq!(mask, [255, 0, 128, 0]);
    }

    #[test]
    fn missing_file_is_a_read_error() {
        let error = load_rgba(Path::new("does/not/exist.webp")).unwrap_err();
        assert!(matches!(error, AssetError::Read { .. }), "{error}");
    }

    #[test]
    fn solid_image_has_expected_size() {
        let image = RgbaImage::solid(2, 3, [1, 2, 3, 4]);
        assert_eq!(image.pixels.len(), 2 * 3 * 4);
        assert_eq!(&image.pixels[4..8], &[1, 2, 3, 4]);
    }
}
