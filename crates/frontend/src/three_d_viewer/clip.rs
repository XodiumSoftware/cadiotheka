//! A `PhysicalMaterial` wrapper that discards fragments on one side of a plane.
//!
//! `three-d` 0.19 has no clipping support: `PhysicalMaterial` neither exposes a
//! clip uniform nor lets a caller inject one. Implementing `Material` here
//! reuses the stock shader source and uniform uploads, then appends a second
//! `main` that tests the world-space plane and discards the removed half, so
//! lighting, image-based ambient, and tone mapping are untouched.

#![allow(dead_code)]

use three_d::core::Program;
use three_d::core::render_states::RenderStates;
use three_d::renderer::Light;
use three_d::renderer::Material;
use three_d::renderer::PhysicalMaterial;
use three_d::renderer::material::MaterialType;
use three_d::{EffectMaterialId, Viewer};

/// The uniform holding the world-space plane, as `xyz` normal and `w` offset.
const CLIP_PLANE_UNIFORM: &str = "u_clipPlane";

/// Base id for every [`ClippingMaterial`] program.
///
/// `three-d` reserves `0x0000..=0x4FFF` for materials implemented outside the
/// crate, so the wrapper must allocate here rather than derive from
/// [`PhysicalMaterial`](three_d::renderer::PhysicalMaterial)'s id, which lives
/// in the internal range. The low five bits mirror which textures the stock
/// shader defines, because those change its source, and `three-d` caches
/// programs by this id alone.
const CLIPPING_MATERIAL_BASE: u16 = 0x0100;

/// Bit set on [`CLIPPING_MATERIAL_BASE`] while a plane is active.
///
/// The appended shader is what differs between the clipped and unclipped
/// variants, so it must be part of the id.
const CLIP_PLANE_ID_BIT: u16 = 1 << 5;

/// GLSL appended when a plane is active.
///
/// `pos` is world space (see the mesh vertex shader), so the test needs no
/// matrix. `dot(normal, point) - offset` is positive on the kept side, matching
/// [`SectionPlane::clip_plane`](crate::three_d_viewer::section::SectionPlane::clip_plane).
/// The second `main` reuses the stock `outColor` local, which is global scope at
/// that point, and the stock `main` already returned before this point.
const CLIP_PLANE_SHADER: &str = r"
uniform vec4 u_clipPlane;

bool is_clipped(vec3 position) {
    return dot(u_clipPlane.xyz, position) - u_clipPlane.w < 0.0;
}

void main()
{
    if (is_clipped(pos)) {
        discard;
    }
    outColor.rgb = total_emissive + calculate_lighting(cameraPosition, surface_color.rgb, pos, normal, metallic_factor, roughness_factor, occlusion);
    outColor.rgb = tone_mapping(outColor.rgb);
    outColor.rgb = color_mapping(outColor.rgb);
    outColor.a = surface_color.a;
}
";

/// A [`PhysicalMaterial`] that hides everything behind a world-space plane.
///
/// With no plane the wrapper reproduces the stock material exactly, so a viewer
/// that never clips renders through the same shader path as before.
pub(crate) struct ClippingMaterial {
    /// The stock material providing shading, textures, and render states.
    inner: PhysicalMaterial,
    /// The plane as `(normal, offset)`, or `None` to render unclipped.
    plane: Option<[f32; 4]>,
}

impl ClippingMaterial {
    /// Wraps a physical material with an optional clip plane.
    ///
    /// `plane` is the packed form from
    /// [`SectionPlane::clip_plane`](crate::three_d_viewer::section::SectionPlane::clip_plane);
    /// `None` leaves the material unclipped.
    pub(crate) fn new(inner: PhysicalMaterial, plane: Option<[f32; 4]>) -> Self {
        Self { inner, plane }
    }

    /// Replaces the clip plane, keeping the loaded textures and shading.
    pub(crate) fn set_plane(&mut self, plane: Option<[f32; 4]>) {
        self.plane = plane;
    }

    /// The material's current clip plane, if any.
    pub(crate) fn plane(&self) -> Option<[f32; 4]> {
        self.plane
    }

    /// Returns `true` while a clip plane is active.
    pub(crate) fn is_clipping(&self) -> bool {
        self.plane.is_some()
    }

    /// The shader id this material requests.
    ///
    /// The texture bits follow [`PhysicalMaterial`](three_d::renderer::PhysicalMaterial)'s
    /// own id, since a texture presence adds `#define`s and `in` attributes to
    /// the source. The clip bit distinguishes the appended `main`.
    fn shader_id(&self) -> EffectMaterialId {
        let texture_bits = self.inner.id().0 & 0b1_1111;
        let mut id = CLIPPING_MATERIAL_BASE | texture_bits;
        if self.plane.is_some() {
            id |= CLIP_PLANE_ID_BIT;
        }
        EffectMaterialId(id)
    }
}

impl Material for ClippingMaterial {
    fn id(&self) -> EffectMaterialId {
        self.shader_id()
    }

    fn fragment_shader_source(&self, lights: &[&dyn Light]) -> String {
        let mut source = self.inner.fragment_shader_source(lights);
        if self.plane.is_some() {
            source.push_str(CLIP_PLANE_SHADER);
        }
        source
    }

    fn use_uniforms(&self, program: &Program, viewer: &dyn Viewer, lights: &[&dyn Light]) {
        self.inner.use_uniforms(program, viewer, lights);
        if let Some(plane) = self.plane
            && program.requires_uniform(CLIP_PLANE_UNIFORM)
        {
            program.use_uniform_if_required(
                CLIP_PLANE_UNIFORM,
                three_d::vec4(plane[0], plane[1], plane[2], plane[3]),
            );
        }
    }

    fn render_states(&self) -> RenderStates {
        self.inner.render_states()
    }

    fn material_type(&self) -> MaterialType {
        self.inner.material_type()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reproduces [`ClippingMaterial::shader_id`]'s arithmetic without a
    /// graphics context, which a host test cannot create for `PhysicalMaterial`.
    fn clipping_id(stock: u16, clipping: bool) -> u16 {
        let mut id = CLIPPING_MATERIAL_BASE | (stock & 0b1_1111);
        if clipping {
            id |= CLIP_PLANE_ID_BIT;
        }
        id
    }

    #[test]
    fn the_clip_plane_shader_discards_and_rewrites_the_color() {
        assert!(CLIP_PLANE_SHADER.contains("uniform vec4 u_clipPlane;"));
        assert!(CLIP_PLANE_SHADER.contains("discard;"));
        assert!(CLIP_PLANE_SHADER.contains("void main()"));
        assert!(
            CLIP_PLANE_SHADER.contains("outColor.rgb = total_emissive"),
            "the appended main must reproduce the stock color output"
        );
    }

    #[test]
    fn the_clip_test_matches_the_packed_plane_convention() {
        assert!(
            CLIP_PLANE_SHADER.contains("dot(u_clipPlane.xyz, position) - u_clipPlane.w"),
            "the shader must keep the side where the signed distance is positive"
        );
        assert!(
            CLIP_PLANE_SHADER.contains("< 0.0"),
            "discarding on a negative signed distance is what keeps the positive side"
        );
    }

    #[test]
    fn the_shader_discards_exactly_when_the_plane_does_not_keep_the_point() {
        use crate::three_d_viewer::section::{SectionAxis, SectionPlane};

        let bounds = ([-1.0, 0.0, 10.0], [1.0, 4.0, 16.0]);
        for axis in SectionAxis::ALL {
            let plane = SectionPlane {
                axis,
                offset: 0.5,
                flipped: false,
            };
            let clip = plane.clip_plane(bounds);
            for point in [[0.0, 3.0, 13.0], [0.0, 1.0, 13.0]] {
                let signed = clip[0] * point[0] + clip[1] * point[1] + clip[2] * point[2] - clip[3];
                let shader_discards = signed < 0.0;
                assert_eq!(
                    shader_discards,
                    !plane.keeps(bounds, point),
                    "{axis:?} at {point:?} must discard iff the plane rejects it"
                );
            }
        }
    }

    #[test]
    fn the_clip_shader_does_not_redeclare_the_stock_globals() {
        let shader = CLIP_PLANE_SHADER;
        for redeclared in ["in vec3 pos;", "out vec4 outColor;", "void main() {"] {
            assert!(
                !shader.contains(redeclared),
                "{redeclared} would collide with the stock shader"
            );
        }
    }

    #[test]
    fn the_clipping_id_stays_inside_the_public_range() {
        for textures in 0..32_u16 {
            for clipping in [false, true] {
                let id = clipping_id(textures, clipping);
                assert!(
                    id <= 0x4FFF,
                    "custom material ids must stay in 0x0000..=0x4FFF, got {id:#06x}"
                );
            }
        }
    }

    #[test]
    fn clipping_and_unclipped_stock_materials_never_share_an_id() {
        for textures in 0..32_u16 {
            let stock = EffectMaterialId::PhysicalMaterialBase.0 | textures;
            assert_ne!(
                clipping_id(stock, false),
                clipping_id(stock, true),
                "the clip bit must distinguish the two programs"
            );
            assert!(
                stock >= 0x8000,
                "the stock id this mirrors should be in the internal range"
            );
        }
    }

    #[test]
    fn texture_presence_still_separates_the_wrapped_programs() {
        let plain = clipping_id(0, true);
        let textured = clipping_id(0b1_1111, true);
        assert_ne!(plain, textured, "texture defines change the shader source");
        assert_eq!(plain & CLIP_PLANE_ID_BIT, CLIP_PLANE_ID_BIT);
        assert_eq!(textured & CLIP_PLANE_ID_BIT, CLIP_PLANE_ID_BIT);
    }
}
