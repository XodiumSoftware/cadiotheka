//! Scene framing, bounds, and WebGL context helpers.

#![allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]

use js_sys::{Function, Reflect};
use three_d::core::Context as ThreeDContext;
use three_d::renderer::Camera as ThreeDCamera;
use three_d::renderer::Object;
use three_d::renderer::control::OrbitControl;
use three_d_asset::{Viewport, radians, vec3};
use web_sys::{HtmlCanvasElement, WebGl2RenderingContext};

/// Returns the canvas backing store size in physical pixels.
pub(crate) fn canvas_size(canvas: &HtmlCanvasElement) -> (u32, u32) {
    let width = u32::try_from(canvas.client_width()).unwrap_or(0);
    let height = u32::try_from(canvas.client_height()).unwrap_or(0);
    (width.max(1), height.max(1))
}

/// Patches `getExtension` on a WebGL2 context so that Firefox does not emit a
/// deprecation warning for `WEBGL_debug_renderer_info`.
///
/// `glow` 0.17 eagerly queries this extension during context creation, but it
/// is deprecated in Firefox. Returning `null` for it is safe because neither
/// `glow` nor `three-d` consume the extension object.
pub(crate) fn suppress_webgl_debug_renderer_info(context: &WebGl2RenderingContext) {
    let Ok(original) = Reflect::get(context, &"getExtension".into())
        .and_then(wasm_bindgen::JsCast::dyn_into::<Function>)
    else {
        return;
    };
    let Ok(true) = Reflect::set(context, &"getExtensionOriginal".into(), &original) else {
        return;
    };
    let wrapper = Function::new_with_args(
        "name",
        r#"
            if (name === "WEBGL_debug_renderer_info") {
                return null;
            }
            return this.getExtensionOriginal(name);
        "#,
    );
    let Ok(true) = Reflect::set(context, &"getExtension".into(), &wrapper) else {
        web_sys::console::warn_1(&"failed to install getExtension wrapper".into());
        return;
    };
}

/// Returns the eye distance that fits the bounds in a perspective view.
///
/// The bounds are treated as a sphere around their centre. A perspective
/// frustum contains every point of a sphere centred on the view axis once the
/// sphere's angular radius, `asin(radius / distance)`, is at most half the
/// field of view, so the required distance is `radius / sin(half_fov)`.
///
/// Using the box's half-diagonal as the radius makes the fit independent of
/// the view orientation; a distance derived from one world-axis extent lets
/// oblique views clip the corners. A small padding keeps the silhouette off
/// the viewport edge.
pub(crate) fn framing_distance(min: [f32; 3], max: [f32; 3], aspect: f32, fov_y: f32) -> f32 {
    let size = [
        (max[0] - min[0]).abs(),
        (max[1] - min[1]).abs(),
        (max[2] - min[2]).abs(),
    ];
    let radius = 0.5 * size[0].hypot(size[1]).hypot(size[2]).max(1.0);

    let half_fov_y = fov_y * 0.5;
    let fov_x = 2.0 * (aspect * half_fov_y.tan()).atan();
    let limiting_fov = fov_y.min(fov_x);
    let padding = 1.1;

    radius / (limiting_fov * 0.5).sin().max(f32::EPSILON) * padding
}

/// Builds a camera and orbit controller that frame the given bounds.
pub(crate) fn build_framing_camera(
    min: [f32; 3],
    max: [f32; 3],
    canvas: &HtmlCanvasElement,
    fov_y: f32,
) -> (ThreeDCamera, OrbitControl) {
    let center = [
        f32::midpoint(min[0], max[0]),
        f32::midpoint(min[1], max[1]),
        f32::midpoint(min[2], max[2]),
    ];
    let size = [
        (max[0] - min[0]).abs(),
        (max[1] - min[1]).abs(),
        (max[2] - min[2]).abs(),
    ];
    let max_size = size[0].max(size[1]).max(size[2]).max(1.0);

    let (width, height) = canvas_size(canvas);
    let aspect = if height == 0 {
        1.0
    } else {
        width as f32 / height as f32
    };
    let distance = framing_distance(min, max, aspect, fov_y);

    let yaw = std::f32::consts::PI * 0.25;
    let pitch = std::f32::consts::PI * 0.15;
    let cos_pitch = pitch.cos();
    let eye = [
        center[0] + distance * cos_pitch * yaw.sin(),
        center[1] + distance * pitch.sin(),
        center[2] + distance * cos_pitch * yaw.cos(),
    ];
    let near = max_size * 0.001;
    let far = max_size * 1_000.0;

    let viewport = Viewport::new_at_origo(width, height);

    let camera = ThreeDCamera::new_perspective(
        viewport,
        vec3(eye[0], eye[1], eye[2]),
        vec3(center[0], center[1], center[2]),
        vec3(0.0_f32, 1.0, 0.0),
        radians(fov_y),
        near,
        far,
    );
    let control = OrbitControl::new(
        vec3(center[0], center[1], center[2]),
        max_size * 0.001,
        max_size * 1_000.0,
    );
    (camera, control)
}

/// Returns the corner coordinates of the section rectangle in scene units.
///
/// The rectangle spans the model bounds on the plane's two in-plane axes, at
/// the cut on the third, so it reads as the outline of the removed half. It is
/// nudged slightly past the bounds on those axes to stay visible against the
/// silhouette.
#[must_use]
pub(crate) fn section_plane_corners(
    bounds: ([f32; 3], [f32; 3]),
    plane: crate::three_d_viewer::section::SectionPlane,
) -> [[f32; 3]; 4] {
    use crate::three_d_viewer::section::SectionAxis;

    let (min, max) = bounds;
    let cut = match plane.axis {
        SectionAxis::X => 0,
        SectionAxis::Y => 1,
        SectionAxis::Z => 2,
    };
    let across: Vec<usize> = (0..3).filter(|index| *index != cut).collect();
    let margin = 0.02;
    let span = |index: usize| {
        let size = (max[index] - min[index]).abs().max(1.0);
        (min[index] - size * margin, max[index] + size * margin)
    };

    let position = plane.world_position(bounds);
    let (a0, a1) = span(across[0]);
    let (b0, b1) = span(across[1]);
    let corner = |a: f32, b: f32| {
        let mut point = [0.0_f32; 3];
        point[cut] = position;
        point[across[0]] = a;
        point[across[1]] = b;
        point
    };
    [
        corner(a0, b0),
        corner(a1, b0),
        corner(a1, b1),
        corner(a0, b1),
    ]
}

/// Builds a camera and orbit controller that look down the plane's normal.
///
/// The Cross section tile frames the *cut* rather than the model's diagonal: the
/// eye sits on the removed side looking back along the normal, so the kept half
/// faces the viewer. The default horizontal (`Y`) plane therefore opens as a top
/// view. `up` follows the plane so the scene never rolls when the axis changes:
/// a vertical cut keeps world-up, while the horizontal cut uses `-Z` (matching
/// [`ViewDirection::Top`](crate::three_d_viewer::state::ViewDirection::Top)).
///
/// `normal` points towards the kept side, as returned by
/// [`SectionPlane::normal`](crate::three_d_viewer::section::SectionPlane::normal).
pub(crate) fn build_section_camera(
    min: [f32; 3],
    max: [f32; 3],
    normal: [f32; 3],
    canvas: &HtmlCanvasElement,
    fov_y: f32,
) -> (ThreeDCamera, OrbitControl) {
    let center = [
        f32::midpoint(min[0], max[0]),
        f32::midpoint(min[1], max[1]),
        f32::midpoint(min[2], max[2]),
    ];
    let size = [
        (max[0] - min[0]).abs(),
        (max[1] - min[1]).abs(),
        (max[2] - min[2]).abs(),
    ];
    let max_size = size[0].max(size[1]).max(size[2]).max(1.0);

    let (width, height) = canvas_size(canvas);
    let aspect = if height == 0 {
        1.0
    } else {
        width as f32 / height as f32
    };
    let distance = framing_distance(min, max, aspect, fov_y);

    // A horizontal cut is viewed from above with `-Z` up; any vertical cut keeps
    // world-up so the model stands the way the user expects.
    let up = section_up(normal);

    let eye = [
        center[0] + normal[0] * distance,
        center[1] + normal[1] * distance,
        center[2] + normal[2] * distance,
    ];

    let viewport = Viewport::new_at_origo(width, height);
    let camera = ThreeDCamera::new_perspective(
        viewport,
        vec3(eye[0], eye[1], eye[2]),
        vec3(center[0], center[1], center[2]),
        up,
        radians(fov_y),
        max_size * 0.001,
        max_size * 1_000.0,
    );
    let control = OrbitControl::new(
        vec3(center[0], center[1], center[2]),
        max_size * 0.001,
        max_size * 1_000.0,
    );
    (camera, control)
}

/// Chooses the up vector for a camera looking along `normal`.
///
/// A roughly vertical normal (a horizontal cut) uses `-Z` up so the plan reads
/// like a floor plan; every other normal keeps world-up so the model stands
/// upright.
#[must_use]
pub(crate) fn section_up(normal: [f32; 3]) -> three_d_asset::Vec3 {
    if normal[1].abs() > 0.5 {
        vec3(0.0_f32, 0.0, -1.0)
    } else {
        vec3(0.0_f32, 1.0, 0.0)
    }
}

/// Creates an axes gizmo at the world origin with arrow dimensions scaled to
/// the model size.
pub(crate) fn build_axes(
    context: &ThreeDContext,
    bounds_min: [f32; 3],
    bounds_max: [f32; 3],
) -> Box<dyn Object> {
    let size = [
        (bounds_max[0] - bounds_min[0]).abs(),
        (bounds_max[1] - bounds_min[1]).abs(),
        (bounds_max[2] - bounds_min[2]).abs(),
    ];
    let max_size = size[0].max(size[1]).max(size[2]).max(1.0);
    let length = max_size * 0.08;
    let radius = length * 0.04;
    Box::new(three_d::renderer::Axes::new(context, radius, length))
}

/// Converts a `three-d` vector into its `[x, y, z]` components.
pub(crate) fn vec3_to_array(vector: three_d_asset::Vec3) -> [f32; 3] {
    [vector.x, vector.y, vector.z]
}

/// Computes an axis-aligned world-space bounding box from a parsed model.
pub(crate) fn scene_bounds_from_model(model: &three_d_asset::Model) -> ([f32; 3], [f32; 3]) {
    use three_d_asset::Geometry;

    let mut aabb = three_d_asset::AxisAlignedBoundingBox::EMPTY;
    for primitive in &model.geometries {
        let local_aabb = match &primitive.geometry {
            Geometry::Triangles(mesh) => mesh.compute_aabb(),
            Geometry::Points(_) => three_d_asset::AxisAlignedBoundingBox::EMPTY,
        }
        .transformed(primitive.transformation);
        aabb.expand_with_aabb(local_aabb);
    }

    if aabb.is_empty() {
        ([0.0; 3], [1.0; 3])
    } else {
        (vec3_to_array(aabb.min()), vec3_to_array(aabb.max()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Returns the largest normalized-device-coordinate magnitude among the
    /// eight corners of a unit cube seen from the framing camera.
    fn max_ndc(aspect: f32) -> f32 {
        let fov_y = std::f32::consts::FRAC_PI_4;
        let distance = framing_distance([-0.5; 3], [0.5; 3], aspect, fov_y);

        let yaw = std::f32::consts::FRAC_PI_4;
        let pitch = std::f32::consts::PI * 0.15;
        let (cos_pitch, sin_pitch) = (pitch.cos(), pitch.sin());
        let direction = [cos_pitch * yaw.sin(), sin_pitch, cos_pitch * yaw.cos()];
        let eye = [
            distance * direction[0],
            distance * direction[1],
            distance * direction[2],
        ];

        let forward = [-direction[0], -direction[1], -direction[2]];
        let right = normalize(cross(forward, [0.0, 1.0, 0.0]));
        let up = cross(right, forward);

        let half_fov_y = fov_y * 0.5;
        let fov_x = 2.0 * (aspect * half_fov_y.tan()).atan();
        let tan_y = half_fov_y.tan();
        let tan_x = (fov_x * 0.5).tan();

        let mut largest = 0.0_f32;
        for x in [-0.5_f32, 0.5] {
            for y in [-0.5_f32, 0.5] {
                for z in [-0.5_f32, 0.5] {
                    let to_corner = [x - eye[0], y - eye[1], z - eye[2]];
                    let depth = dot(to_corner, forward);
                    let ndc_x = dot(to_corner, right) / depth / tan_x;
                    let ndc_y = dot(to_corner, up) / depth / tan_y;
                    largest = largest.max(ndc_x.abs()).max(ndc_y.abs());
                }
            }
        }
        largest
    }

    fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
        a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
    }

    fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    }

    fn normalize(vector: [f32; 3]) -> [f32; 3] {
        let length = dot(vector, vector).sqrt();
        [vector[0] / length, vector[1] / length, vector[2] / length]
    }

    #[test]
    fn framing_distance_keeps_every_corner_in_view() {
        for aspect in [0.5_f32, 1.0, 2.0] {
            let largest = max_ndc(aspect);
            assert!(
                largest <= 1.0,
                "aspect {aspect} projects a cube corner at {largest}"
            );
        }
    }

    #[test]
    fn a_horizontal_cut_uses_a_plan_view_up_vector() {
        let up = section_up([0.0, 1.0, 0.0]);
        assert_eq!((up.x, up.y, up.z), (0.0, 0.0, -1.0));
        let down = section_up([0.0, -1.0, 0.0]);
        assert_eq!((down.x, down.y, down.z), (0.0, 0.0, -1.0));
    }

    #[test]
    fn a_vertical_cut_keeps_world_up() {
        for normal in [[1.0, 0.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]] {
            let up = section_up(normal);
            assert_eq!((up.x, up.y, up.z), (0.0, 1.0, 0.0), "normal {normal:?}");
        }
    }

    /// The bounds the section rectangle tests run against.
    fn bounds() -> ([f32; 3], [f32; 3]) {
        ([-1.0, 0.0, 10.0], [1.0, 4.0, 16.0])
    }

    #[test]
    fn the_section_rectangle_sits_on_the_cut() {
        use crate::three_d_viewer::section::{SectionAxis, SectionPlane};

        let plane = SectionPlane {
            axis: SectionAxis::Y,
            offset: 0.5,
            flipped: false,
        };
        let corners = section_plane_corners(bounds(), plane);
        for corner in corners {
            assert!((corner[1] - 2.0).abs() < f32::EPSILON, "cut height");
        }
    }

    #[test]
    fn the_section_rectangle_spans_the_in_plane_extent() {
        use crate::three_d_viewer::section::{SectionAxis, SectionPlane};

        let plane = SectionPlane {
            axis: SectionAxis::Y,
            offset: 0.5,
            flipped: false,
        };
        let corners = section_plane_corners(bounds(), plane);
        let xs: Vec<f32> = corners.iter().map(|corner| corner[0]).collect();
        let zs: Vec<f32> = corners.iter().map(|corner| corner[2]).collect();
        let min_x = xs.iter().copied().fold(f32::INFINITY, f32::min);
        let max_x = xs.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let min_z = zs.iter().copied().fold(f32::INFINITY, f32::min);
        let max_z = zs.iter().copied().fold(f32::NEG_INFINITY, f32::max);

        assert!(min_x <= -1.0 && max_x >= 1.0, "x spans the bounds");
        assert!(min_z <= 10.0 && max_z >= 16.0, "z spans the bounds");
    }

    #[test]
    fn changing_the_axis_moves_the_rectangle_onto_that_axis() {
        use crate::three_d_viewer::section::{SectionAxis, SectionPlane};

        let plane = SectionPlane {
            axis: SectionAxis::X,
            offset: 0.5,
            flipped: false,
        };
        let corners = section_plane_corners(bounds(), plane);
        for corner in corners {
            assert!(corner[0].abs() < f32::EPSILON, "cut on x=0");
        }
    }
}
