//! Procedural HDR environment (skybox) for image-based lighting.
//!
//! An equirectangular HDR map is generated in code and converted into an IBL
//! environment used by [`AmbientLight`](three_d::renderer::AmbientLight). A
//! matching [`Skybox`](three_d::renderer::Skybox) object can be rendered as the
//! background.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]

use three_d::InnerSpace;
use three_d::core::{Context as ThreeDContext, HasContext, TextureCubeMap};
use three_d::renderer::AmbientLight;
use three_d::renderer::Skybox;
use three_d_asset::{Srgba, Texture2D, TextureData, vec3};

/// Width of the generated equirectangular sky map in pixels.
///
/// Kept small because the map is regenerated on the CPU whenever the skybox
/// tint changes; the cube map derived from it is a quarter of this width.
const SKY_WIDTH: u32 = 256;
/// Height of the generated equirectangular sky map in pixels.
const SKY_HEIGHT: u32 = 128;
/// HDR intensity of the horizon/sun region, above white so PBR materials pick
/// up strong specular highlights.
const HORIZON_INTENSITY: f32 = 2.2;

/// Generates an equirectangular HDR sky map with a soft zenith-to-horizon
/// gradient and a subtle horizontal tint.
///
/// Returns a CPU-side [`Texture2D`] holding `RgbF32` data suitable for building
/// a cube map via [`TextureCubeMap::new_from_equirectangular`].
pub(crate) fn equirectangular_sky(width: u32, height: u32) -> Texture2D {
    let data = sky_pixels(width, height, sky_color);
    Texture2D {
        name: "procedural-sky.hdr".to_owned(),
        data: TextureData::RgbF32(data),
        width,
        height,
        ..Default::default()
    }
}

/// Evaluates `pixel` for every cell of an equirectangular map.
fn sky_pixels<T>(width: u32, height: u32, mut pixel: impl FnMut(f32, f32) -> T) -> Vec<T> {
    let mut data = Vec::with_capacity((width * height) as usize);
    for y in 0..height {
        let v = (y as f32 + 0.5) / height as f32;
        let elevation = v * std::f32::consts::PI - std::f32::consts::FRAC_PI_2;
        for x in 0..width {
            let u = (x as f32 + 0.5) / width as f32;
            let azimuth = u * std::f32::consts::TAU;
            data.push(pixel(elevation, azimuth));
        }
    }
    data
}

/// Computes an HDR RGB color for a sky direction given by equirectangular
/// angles (elevation in `[-π/2, π/2]`, azimuth in `[0, 2π]`).
fn sky_color(elevation: f32, azimuth: f32) -> [f32; 3] {
    let zenith = elevation.sin().clamp(0.0, 1.0);
    let horizon = (1.0 - zenith * zenith).sqrt();

    let sky = vec3(0.25, 0.55, 1.0).normalize();
    let horizon_tint = vec3(1.0, 0.85, 0.6);
    let base = sky * (0.25 + 0.55 * horizon) + horizon_tint * (0.18 * horizon);

    let sun_direction = vec3(azimuth.cos() * 0.6, 0.25, -azimuth.sin() * 0.6);
    let intensity = sun_direction.dot(sky).max(0.0).powi(24) * HORIZON_INTENSITY;
    let color = base * (0.35 + 0.65 * zenith) + vec3(1.0, 0.9, 0.7) * intensity;

    [
        color.x.clamp(0.0, 4.0),
        color.y.clamp(0.0, 4.0),
        color.z.clamp(0.0, 4.0),
    ]
}

/// Builds a background skybox object from the generated HDR sky.
///
/// The sky is multiplied by `tint`, an `[r, g, b]` triple of channels in
/// `[0, 1]`, while keeping the existing sun highlight so the background stays
/// visually interesting.
///
/// The equirectangular-to-cube-map conversion renders into floating-point
/// colour targets, which WebGL2 only provides with `EXT_color_buffer_float`.
/// Without it the sky is tone-mapped to an sRGB byte map, which needs no
/// extension, so the background degrades instead of failing to build.
pub(crate) fn build_skybox(context: &ThreeDContext, tint: [f32; 3]) -> Skybox {
    let map = if supports_float_targets(context) {
        tinted_equirectangular_sky(SKY_WIDTH, SKY_HEIGHT, tint)
    } else {
        tinted_equirectangular_sky_ldr(SKY_WIDTH, SKY_HEIGHT, tint)
    };
    Skybox::new_from_equirectangular(context, &map)
}

/// Returns whether the context can render into floating-point colour targets.
///
/// WebGL2 only allows rendering to `RGBA16F` and `RGBA32F` textures when the
/// `EXT_color_buffer_float` extension is enabled. glow enables it while
/// creating the context and records it in the supported-extension list.
pub(crate) fn supports_float_targets(context: &ThreeDContext) -> bool {
    context
        .supported_extensions()
        .contains("EXT_color_buffer_float")
}

/// Generates an equirectangular HDR sky map tinted by `tint`.
///
/// Unlike [`equirectangular_sky`], this keeps the ambient IBL default untouched;
/// it is used only for the rendered background.
fn tinted_equirectangular_sky(width: u32, height: u32, tint: [f32; 3]) -> Texture2D {
    let data = sky_pixels(width, height, |elevation, azimuth| {
        tinted_sky_color(elevation, azimuth, tint)
    });
    Texture2D {
        name: "procedural-sky-tinted.hdr".to_owned(),
        data: TextureData::RgbF32(data),
        width,
        height,
        ..Default::default()
    }
}

/// Generates a tone-mapped LDR sky for contexts without float targets.
///
/// The HDR sky is tone-mapped and sRGB-encoded so the u8 cube-map path, which
/// needs no floating-point colour buffers, approximates the HDR background.
fn tinted_equirectangular_sky_ldr(width: u32, height: u32, tint: [f32; 3]) -> Texture2D {
    let data = sky_pixels(width, height, |elevation, azimuth| {
        let [r, g, b] = tinted_sky_color(elevation, azimuth, tint);
        [
            tone_mapped_byte(r),
            tone_mapped_byte(g),
            tone_mapped_byte(b),
        ]
    });
    Texture2D {
        name: "procedural-sky-tinted-ldr.png".to_owned(),
        data: TextureData::RgbU8(data),
        width,
        height,
        ..Default::default()
    }
}

/// Tone-maps one HDR channel with Reinhard's curve and sRGB-encodes it into a
/// byte, so the LDR fallback keeps the sky's brightness relationship.
fn tone_mapped_byte(channel: f32) -> u8 {
    let linear = channel.max(0.0);
    let tone_mapped = linear / (1.0 + linear);
    let encoded = if tone_mapped <= 0.003_130_8 {
        tone_mapped * 12.92
    } else {
        1.055 * tone_mapped.powf(1.0 / 2.4) - 0.055
    };
    (encoded * 255.0).round().clamp(0.0, 255.0) as u8
}

/// Computes a tinted HDR sky color.
fn tinted_sky_color(elevation: f32, azimuth: f32, tint: [f32; 3]) -> [f32; 3] {
    let [r, g, b] = sky_color(elevation, azimuth);
    let [tr, tg, tb] = tint;
    let color = vec3(r * tr, g * tg, b * tb);

    [
        color.x.clamp(0.0, 4.0),
        color.y.clamp(0.0, 4.0),
        color.z.clamp(0.0, 4.0),
    ]
}

/// Builds an ambient light driven by the generated HDR environment.
///
/// The environment maps are rendered into floating-point targets, so contexts
/// without `EXT_color_buffer_float` fall back to a uniform ambient light
/// instead of building texture data they cannot render.
pub(crate) fn build_ibl_ambient(context: &ThreeDContext) -> AmbientLight {
    if !supports_float_targets(context) {
        return AmbientLight::new(context, 1.0, Srgba::WHITE);
    }
    let map = equirectangular_sky(SKY_WIDTH, SKY_HEIGHT);
    let cube_map = build_environment(context, &map);
    AmbientLight::new_with_environment(context, 1.0, Srgba::WHITE, &cube_map)
}

/// Converts an equirectangular HDR map into a cube map.
fn build_environment(context: &ThreeDContext, cpu_texture: &Texture2D) -> TextureCubeMap {
    TextureCubeMap::new_from_equirectangular::<f32>(context, cpu_texture)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sky_map_has_expected_dimensions_and_data() {
        let map = equirectangular_sky(64, 32);
        assert_eq!(map.width, 64);
        assert_eq!(map.height, 32);
        if let TextureData::RgbF32(data) = &map.data {
            assert_eq!(data.len(), 64 * 32);
        } else {
            panic!("expected RgbF32 sky data");
        }
    }

    #[test]
    fn sky_color_is_hdr_and_clamped() {
        for elevation in [
            -std::f32::consts::FRAC_PI_2,
            0.0,
            std::f32::consts::FRAC_PI_2,
        ] {
            for azimuth in [0.0_f32, std::f32::consts::FRAC_PI_2, std::f32::consts::PI] {
                let [r, g, b] = sky_color(elevation, azimuth);
                assert!((0.0..=4.0).contains(&r));
                assert!((0.0..=4.0).contains(&g));
                assert!((0.0..=4.0).contains(&b));
            }
        }
    }

    #[test]
    fn horizon_is_brighter_than_zenith() {
        let top = sky_color(std::f32::consts::FRAC_PI_2, 0.0);
        let horizon = sky_color(0.0, 0.0);
        let top_luma = top[0] + top[1] + top[2];
        let horizon_luma = horizon[0] + horizon[1] + horizon[2];
        assert!(horizon_luma > top_luma);
    }

    #[test]
    fn ldr_sky_has_expected_dimensions_and_bytes() {
        let map = tinted_equirectangular_sky_ldr(64, 32, [1.0, 1.0, 1.0]);
        assert_eq!(map.width, 64);
        assert_eq!(map.height, 32);
        if let TextureData::RgbU8(data) = &map.data {
            assert_eq!(data.len(), 64 * 32);
        } else {
            panic!("expected RgbU8 sky data");
        }
    }

    #[test]
    fn tone_mapping_compresses_hdr_into_bytes() {
        assert_eq!(tone_mapped_byte(0.0), 0);
        assert_eq!(tone_mapped_byte(-1.0), 0);
        assert_eq!(tone_mapped_byte(f32::MAX), 255);
        assert!(tone_mapped_byte(4.0) < 255);
    }
}
