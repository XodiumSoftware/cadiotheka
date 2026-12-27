//! The procedural sky drawn behind the scene.
//!
//! `three-d` renders a [`Skybox`](three_d::renderer::Skybox) from a cube map,
//! and building one from an equirectangular map renders into floating-point
//! colour targets, which a WebGL2 context without `EXT_color_buffer_float`
//! cannot allocate. This background samples the same equirectangular map in the
//! fragment shader instead, so it needs no cube map and no extra target.

#![allow(dead_code)]

use three_d::core::Program;
use three_d::core::Texture2D;
use three_d::core::render_states::DepthTest;
use three_d::core::render_states::RenderStates;
use three_d::core::render_states::WriteMask;
use three_d::renderer::ColorMapping;
use three_d::renderer::Light;
use three_d::renderer::Material;
use three_d::renderer::ToneMapping;
use three_d::renderer::material::MaterialType;
use three_d::{EffectMaterialId, SquareMatrix, Viewer};
use three_d_asset::Mat4;

/// Base id for every [`SkyBackground`] program.
///
/// `three-d` reserves `0x0000..=0x4FFF` for materials implemented outside the
/// crate. The low bit records whether the map is HDR, because that decides
/// whether the shader applies the viewer's tone mapping, and `three-d` caches
/// programs by this id alone. The other materials this crate defines allocate
/// distinct custom bases, so the two never share a cached program.
const SKY_BACKGROUND_BASE: u16 = 0x0300;

/// Bit set on [`SKY_BACKGROUND_BASE`] while the map holds HDR values.
const SKY_HDR_ID_BIT: u16 = 1 << 0;

/// GLSL for the sky background.
///
/// The vertex stage is a screen-space triangle whose `uvs` runs over the
/// viewport. `inverseProjection` turns a point on the near plane into a
/// view-space ray, and the camera's rotation (`viewRotation`) turns that ray
/// into the sky direction, which becomes equirectangular coordinates
/// `(atan2(z, x), asin(y))` exactly as `TextureCubeMap::new_from_equirectangular`
/// maps them. `toneMapped` is 0 for the tone-mapped LDR fallback map.
const SKY_BACKGROUND_SHADER: &str = r"
uniform sampler2D skyMap;
uniform mat4 inverseProjection;
uniform mat4 viewRotation;
uniform int toneMapped;

in vec2 uvs;

layout (location = 0) out vec4 outColor;

vec2 sky_uv(vec3 direction)
{
    return vec2(
        0.1591 * atan(direction.z, direction.x) + 0.5,
        0.3183 * asin(clamp(direction.y, -1.0, 1.0)) + 0.5
    );
}

void main()
{
    vec4 ray = inverseProjection * vec4(uvs * 2.0 - 1.0, 1.0, 1.0);
    vec3 direction = normalize((viewRotation * vec4(ray.xyz / ray.w, 0.0)).xyz);
    vec3 color = texture(skyMap, sky_uv(direction)).rgb;
    if (toneMapped == 0) {
        color = tone_mapping(color);
    }
    color = color_mapping(color);
    outColor = vec4(color, 1.0);
}
";

/// The equirectangular sky drawn behind the scene.
pub(crate) struct SkyBackground {
    /// The sky map, sampled in the fragment shader.
    pub(crate) map: Texture2D,
    /// Whether `map` is HDR, so the viewer's tone mapping applies.
    pub(crate) hdr: bool,
    /// The camera's viewport, refreshed every frame.
    pub(crate) inverse_projection: Mat4,
    /// The camera's orientation without translation, refreshed every frame.
    pub(crate) view_rotation: Mat4,
}

impl SkyBackground {
    /// Creates a background for `map`; `hdr` selects the tone-mapped output.
    pub(crate) fn new(map: Texture2D, hdr: bool) -> Self {
        Self {
            map,
            hdr,
            inverse_projection: Mat4::identity(),
            view_rotation: Mat4::identity(),
        }
    }

    /// Records the camera this frame renders the sky through.
    pub(crate) fn track_camera(&mut self, inverse_projection: Mat4, view_rotation: Mat4) {
        self.inverse_projection = inverse_projection;
        self.view_rotation = view_rotation;
    }
}

impl Material for SkyBackground {
    fn id(&self) -> EffectMaterialId {
        EffectMaterialId(SKY_BACKGROUND_BASE | if self.hdr { SKY_HDR_ID_BIT } else { 0 })
    }

    fn fragment_shader_source(&self, _lights: &[&dyn Light]) -> String {
        let mut source = String::new();
        source.push_str(ToneMapping::fragment_shader_source());
        source.push_str(ColorMapping::fragment_shader_source());
        source.push_str(SKY_BACKGROUND_SHADER);
        source
    }

    fn use_uniforms(&self, program: &Program, viewer: &dyn Viewer, _lights: &[&dyn Light]) {
        viewer.tone_mapping().use_uniforms(program);
        viewer.color_mapping().use_uniforms(program);
        program.use_texture("skyMap", &self.map);
        program.use_uniform("inverseProjection", self.inverse_projection);
        program.use_uniform("viewRotation", self.view_rotation);
        program.use_uniform("toneMapped", i32::from(self.hdr));
    }

    fn render_states(&self) -> RenderStates {
        // The screen-space triangle puts every fragment at window depth 0.5.
        // Writing that depth would occlude the model, which sits behind it, so
        // the sky writes colour only and skips the depth test entirely.
        RenderStates {
            write_mask: WriteMask::COLOR,
            depth_test: DepthTest::Always,
            ..RenderStates::default()
        }
    }

    fn material_type(&self) -> MaterialType {
        MaterialType::Opaque
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shader_draws_a_full_screen_triangle_and_samples_the_map() {
        assert!(SKY_BACKGROUND_SHADER.contains("uniform sampler2D skyMap;"));
        assert!(SKY_BACKGROUND_SHADER.contains("sky_uv(direction)"));
        assert!(SKY_BACKGROUND_SHADER.contains("outColor = vec4(color, 1.0);"));
    }

    #[test]
    fn the_sky_sample_matches_the_cube_map_projection() {
        assert!(
            SKY_BACKGROUND_SHADER.contains("0.1591 * atan(direction.z, direction.x)"),
            "the azimuth must use the same atan2(1 / 2π) factor as the cube-map conversion"
        );
        assert!(
            SKY_BACKGROUND_SHADER.contains("0.3183 * asin(clamp(direction.y, -1.0, 1.0))"),
            "the elevation must use the same asin(1 / π) factor and stay inside asin's domain"
        );
    }

    #[test]
    fn the_sky_ids_stay_inside_the_public_range() {
        let id = EffectMaterialId(SKY_BACKGROUND_BASE | SKY_HDR_ID_BIT);
        assert!(
            id.0 <= 0x4FFF,
            "sky id {:#06x} leaves the custom range",
            id.0
        );
    }
}
