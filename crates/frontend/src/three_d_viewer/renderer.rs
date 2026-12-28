//! `three-d` renderer for a parsed GLB document.
//!
//! Persistence and camera-focus entry points gain callers as the GPUI host is
//! wired up, so dead-code analysis stays quiet until then.

#![allow(clippy::cast_possible_truncation, clippy::cast_precision_loss)]
#![allow(dead_code)]

use crate::three_d_viewer::background::SkyBackground;
use crate::three_d_viewer::environment::{build_sky_texture, supports_float_targets};
use crate::three_d_viewer::scene::{
    build_axes, build_framing_camera, build_section_camera, canvas_size, framing_distance,
};
use crate::three_d_viewer::section::SectionPlane;
use crate::three_d_viewer::state::{ViewDirection, ViewState, ViewerTheme};
use crate::three_d_viewer::upload::{ModelPrimitive, triangle_count, upload_primitive};
use std::cell::RefCell;
use std::rc::Rc;
#[cfg(target_arch = "wasm32")]
use std::sync::Arc;
use three_d::InnerSpace;
use three_d::MetricSpace;
use three_d::SquareMatrix;
use three_d::core::{ClearState, Context as ThreeDContext, RenderTarget};
use three_d::renderer::AmbientLight;
use three_d::renderer::Camera as ThreeDCamera;
use three_d::renderer::ColorMaterial;
use three_d::renderer::DirectionalLight;
use three_d::renderer::Mesh;
use three_d::renderer::Object;
use three_d::renderer::Viewer;
use three_d::renderer::control::{Event, OrbitControl};
use three_d::renderer::geometry::CpuMesh;
use three_d_asset::Mat4;
use three_d_asset::Model;
use three_d_asset::Scene;
use three_d_asset::Srgba;
use three_d_asset::vec3;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::JsCast;
use web_sys::HtmlCanvasElement;
#[cfg(target_arch = "wasm32")]
use web_sys::WebGl2RenderingContext;

/// Builds the `three-d` rendering context from a canvas's WebGL2 context.
///
/// WebGL2 context construction only exists on the browser target: the `glow`
/// dependency exposes `from_webgl2_context` solely in its wasm build. The host
/// target compiles this function only so the crate's host-runnable tests build;
/// it is never called there.
#[cfg(target_arch = "wasm32")]
fn create_context(canvas: &HtmlCanvasElement) -> Option<ThreeDContext> {
    use crate::three_d_viewer::scene::suppress_webgl_debug_renderer_info;

    let gl_context = canvas
        .get_context("webgl2")
        .ok()??
        .dyn_into::<WebGl2RenderingContext>()
        .ok()?;

    suppress_webgl_debug_renderer_info(&gl_context);
    let glow_context = three_d::context::Context::from_webgl2_context(gl_context);
    #[allow(clippy::arc_with_non_send_sync)]
    ThreeDContext::from_gl_context(Arc::new(glow_context)).ok()
}

/// Host-target stub: WebGL2 contexts cannot be created outside the browser.
#[cfg(not(target_arch = "wasm32"))]
fn create_context(_canvas: &HtmlCanvasElement) -> Option<ThreeDContext> {
    None
}

/// Tint multiplied into the procedural sky map; white keeps it neutral.
const SKY_TINT: [f32; 3] = [1.0, 1.0, 1.0];

/// The translucent quad drawn across the section plane.
///
/// `Gm` already implements `Object`, so wrapping the mesh and its blended
/// material is all the overlay needs.
pub(crate) type SectionOverlay = three_d::Gm<Mesh, ColorMaterial>;

/// Builds the overlay quad for `plane` over `bounds`.
///
/// The quad is a blended white rectangle so the cut face reads through the
/// model without hiding the remaining half.
fn section_overlay(
    context: &ThreeDContext,
    bounds: ([f32; 3], [f32; 3]),
    plane: SectionPlane,
) -> SectionOverlay {
    use crate::three_d_viewer::scene::section_plane_corners;
    use three_d_asset::{Indices, Positions, vec3};

    let corners = section_plane_corners(bounds, plane);
    let positions = Positions::F32(
        corners
            .iter()
            .map(|corner| vec3(corner[0], corner[1], corner[2]))
            .collect(),
    );
    let cpu_mesh = CpuMesh {
        positions,
        indices: Indices::U32(vec![0, 1, 2, 0, 2, 3]),
        ..Default::default()
    };
    let mesh = Mesh::new(context, &cpu_mesh);

    let cpu_material = three_d_asset::PbrMaterial {
        albedo: Srgba::new(255, 255, 255, 40),
        ..Default::default()
    };
    let material = ColorMaterial::new_transparent(context, &cpu_material);

    three_d::Gm::new(mesh, material)
}

/// Summary counts of the model currently uploaded to a renderer.
///
/// These describe what is drawn, not the source IFC: a primitive dropped as
/// unrenderable is not counted.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct ModelStats {
    /// Distinct renderable primitives, the objects the viewer draws.
    pub(crate) objects: usize,
    /// Vertices across every primitive.
    pub(crate) vertices: usize,
    /// Triangles across every primitive.
    pub(crate) triangles: usize,
    /// Axis-aligned world-space extent `(x, y, z)` of the scene bounds.
    pub(crate) size: [f32; 3],
}

/// A `three-d` renderer for a parsed GLB document.
pub(crate) struct Renderer {
    /// `three-d` rendering context wrapping the canvas's WebGL2 context.
    pub(crate) context: ThreeDContext,
    /// Active camera, shared with the orbit controller in `control`.
    pub(crate) camera: ThreeDCamera,
    /// Orbit/pan/zoom controller driven by the queued input events.
    pub(crate) control: OrbitControl,
    /// Canvas the renderer draws into.
    pub(crate) canvas: HtmlCanvasElement,
    /// Axis-aligned world-space bounds of the loaded document as
    /// `(min, max)`, in scene units.
    pub(crate) scene_bounds: ([f32; 3], [f32; 3]),
    /// Renderable objects uploaded from the source model, one per primitive.
    ///
    /// Kept as the concrete `Gm` type so the section plane can be updated on
    /// each primitive's material in place, rather than re-parsing and
    /// re-uploading the whole model every time the cut moves.
    pub(crate) models: Vec<ModelPrimitive>,
    /// The translucent rectangle drawn across the section plane, when clipping.
    pub(crate) section_overlay: Option<SectionOverlay>,
    /// Axes gizmo rendered at the world origin, `None` before a model is loaded.
    pub(crate) axes: Option<Box<dyn Object>>,
    /// Background sky drawn behind the scene, `None` if its map cannot be built.
    pub(crate) sky: Option<SkyBackground>,
    /// Whether the axes gizmo is rendered.
    pub(crate) show_axes: bool,
    /// Total number of vertices uploaded across all rendered primitives.
    pub(crate) total_vertices: usize,
    /// Total number of triangles uploaded across all rendered primitives.
    pub(crate) total_triangles: usize,
    /// Key directional light providing the primary shading.
    pub(crate) light: DirectionalLight,
    /// Image-based ambient light generated from the HDR sky.
    pub(crate) ambient: AmbientLight,
    /// Input events queued by the canvas handlers and consumed on each render.
    pub(crate) pending_events: Rc<RefCell<Vec<Event>>>,
    /// Active viewer theme, saved with the view state.
    pub(crate) theme: ViewerTheme,
    /// The cross-section cut, or `None` to render the whole model.
    ///
    /// The Model tile leaves this `None`; the Cross section tile sets it so the
    /// uploaded primitives discard the removed half.
    pub(crate) section_plane: Option<SectionPlane>,
}

impl Renderer {
    /// Creates a renderer for the given canvas without loading a model.
    ///
    /// The WebGL2 context, lights, and environment are created once. Use
    /// [`Self::load_model`] to load GLB data into the renderer afterwards.
    /// Returns `None` if WebGL2 is unavailable.
    pub(crate) fn new(canvas: &HtmlCanvasElement) -> Option<Self> {
        use crate::three_d_viewer::environment::build_ibl_ambient;

        let context = create_context(canvas)?;

        let light = DirectionalLight::new(&context, 1.0, Srgba::WHITE, vec3(0.3_f32, -0.8, -0.5));
        let ambient = build_ibl_ambient(&context);
        let sky = Some(SkyBackground::new(
            build_sky_texture(&context, SKY_TINT),
            supports_float_targets(&context),
        ));

        let (camera, control) = build_framing_camera(
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
            canvas,
            Self::DEFAULT_FOV_Y,
        );

        Some(Self {
            context,
            camera,
            control,
            canvas: canvas.clone(),
            scene_bounds: ([0.0, 0.0, 0.0], [1.0, 1.0, 1.0]),
            models: Vec::new(),
            axes: None,
            sky,
            show_axes: true,
            total_vertices: 0,
            total_triangles: 0,
            light,
            ambient,
            pending_events: Rc::new(RefCell::new(Vec::new())),
            theme: ViewerTheme::default(),
            section_plane: None,
            section_overlay: None,
        })
    }

    /// Loads a GLB model into the existing renderer.
    ///
    /// Replaces any previously loaded model, rebuilds the camera and axes to
    /// match the new scene bounds, and returns `true` on success.
    pub(crate) fn load_model(&mut self, glb_bytes: &[u8]) -> bool {
        use crate::three_d_viewer::scene::scene_bounds_from_model;
        let mut raw_assets = three_d_asset::io::RawAssets::new();
        raw_assets.insert("model.glb", glb_bytes.to_vec());
        let scene: Scene = match raw_assets.deserialize("model.glb") {
            Ok(scene) => scene,
            Err(_) => return false,
        };
        let model = Model::from(scene);

        self.scene_bounds = scene_bounds_from_model(&model);
        if let Some(plane) = self.section_plane {
            let plane = plane.fitted_to(self.scene_bounds);
            self.section_plane = Some(plane);
            let (camera, control) = build_section_camera(
                self.scene_bounds.0,
                self.scene_bounds.1,
                plane.normal(),
                &self.canvas,
                Self::DEFAULT_FOV_Y,
            );
            self.camera = camera;
            self.control = control;
        } else {
            let (camera, control) = build_framing_camera(
                self.scene_bounds.0,
                self.scene_bounds.1,
                &self.canvas,
                Self::DEFAULT_FOV_Y,
            );
            self.camera = camera;
            self.control = control;
        }

        self.models.clear();
        self.total_vertices = 0;
        self.total_triangles = 0;

        let clip_plane = self.section_plane.map(|plane| {
            plane
                .fitted_to(self.scene_bounds)
                .clip_plane(self.scene_bounds)
        });
        for primitive in &model.geometries {
            let position_count = match &primitive.geometry {
                three_d_asset::Geometry::Triangles(mesh) => mesh.positions.len(),
                three_d_asset::Geometry::Points(_) => 0,
            };
            let index_count = match &primitive.geometry {
                three_d_asset::Geometry::Triangles(mesh) => mesh.indices.len().unwrap_or(0),
                three_d_asset::Geometry::Points(_) => 0,
            };
            if let Some(uploaded) =
                upload_primitive(&self.context, primitive, &model.materials, clip_plane)
            {
                self.models.push(uploaded);
                self.total_vertices += position_count;
                self.total_triangles += triangle_count(index_count, position_count);
            }
        }

        self.rebuild_axes(self.show_axes);
        self.section_overlay = self
            .section_plane
            .map(|plane| section_overlay(&self.context, self.scene_bounds, plane));
        // A model whose primitives were all points, or whose triangles held no
        // positions, draws nothing; report it so the tile says so instead of
        // showing an empty sky as if the model had loaded.
        !self.models.is_empty()
    }

    /// Sets the cross-section cut and updates the uploaded primitives in place.
    ///
    /// The parsed model is retained, so this only rewrites each primitive's
    /// clip-plane uniform instead of re-parsing the GLB. A model that has not
    /// loaded yet keeps the plane and applies it on its next [`Self::load_model`].
    /// The camera is left where the user put it, so sliding the offset does not
    /// jump the view.
    pub(crate) fn set_section_plane(&mut self, plane: SectionPlane) {
        let plane = plane.fitted_to(self.scene_bounds);
        self.section_plane = Some(plane);
        let clip_plane = plane.clip_plane(self.scene_bounds);
        for primitive in &mut self.models {
            primitive.material.set_plane(Some(clip_plane));
        }
        self.section_overlay = Some(section_overlay(&self.context, self.scene_bounds, plane));
    }

    /// The section plane currently applied, if any.
    #[must_use]
    pub(crate) fn section_plane(&self) -> Option<SectionPlane> {
        self.section_plane
    }

    /// Builds a camera that looks down the given cut's normal.
    ///
    /// Unlike [`Self::set_section_plane`], this reframes the view; the tile uses
    /// it when the axis changes so the cut turns to face the viewer.
    pub(crate) fn focus_section(&mut self, plane: SectionPlane) {
        let plane = plane.fitted_to(self.scene_bounds);
        let (camera, control) = build_section_camera(
            self.scene_bounds.0,
            self.scene_bounds.1,
            plane.normal(),
            &self.canvas,
            Self::DEFAULT_FOV_Y,
        );
        self.camera = camera;
        self.control = control;
    }

    /// Creates a renderer for the given canvas and GLB bytes.
    ///
    /// This convenience method combines [`Self::new`] and [`Self::load_model`].
    /// Returns `None` if WebGL2 is unavailable or the model cannot be loaded.
    pub(crate) fn new_with_model(canvas: &HtmlCanvasElement, glb_bytes: &[u8]) -> Option<Self> {
        let mut renderer = Self::new(canvas)?;
        if renderer.load_model(glb_bytes) {
            Some(renderer)
        } else {
            None
        }
    }

    /// Summary counts of the model currently drawn.
    #[must_use]
    pub(crate) fn stats(&self) -> ModelStats {
        let (min, max) = self.scene_bounds;
        ModelStats {
            objects: self.models.len(),
            vertices: self.total_vertices,
            triangles: self.total_triangles,
            size: [
                (max[0] - min[0]).abs(),
                (max[1] - min[1]).abs(),
                (max[2] - min[2]).abs(),
            ],
        }
    }

    /// Serializes the current camera and theme state.
    pub(crate) fn save_view_state(&self) -> ViewState {
        let eye = self.camera.position();
        let target = self.camera.target();
        let up = self.camera.up_orthogonal();
        ViewState {
            eye: [eye.x, eye.y, eye.z],
            target: [target.x, target.y, target.z],
            up: [up.x, up.y, up.z],
            theme: self.theme,
        }
    }

    /// Restores the camera, theme, and axes visibility from a saved state.
    pub(crate) fn restore_view_state(&mut self, state: &ViewState, show_axes: bool) {
        let viewport =
            three_d_asset::Viewport::new_at_origo(self.canvas.width(), self.canvas.height());
        self.camera = ThreeDCamera::new_perspective(
            viewport,
            vec3(state.eye[0], state.eye[1], state.eye[2]),
            vec3(state.target[0], state.target[1], state.target[2]),
            vec3(state.up[0], state.up[1], state.up[2]),
            three_d_asset::radians(Self::DEFAULT_FOV_Y),
            self.camera.z_near(),
            self.camera.z_far(),
        );
        self.control = OrbitControl::new(
            vec3(state.target[0], state.target[1], state.target[2]),
            self.camera.z_near(),
            self.camera.z_far(),
        );
        self.set_theme(state.theme);
        self.set_show_axes(show_axes);
    }

    /// Resets the camera and orbit target to frame the loaded model.
    pub(crate) fn reset_view(&mut self, show_axes: bool) {
        let (camera, control) = build_framing_camera(
            self.scene_bounds.0,
            self.scene_bounds.1,
            &self.canvas,
            Self::DEFAULT_FOV_Y,
        );
        self.camera = camera;
        self.control = control;
        self.rebuild_axes(show_axes);
    }

    /// Moves the camera so it looks at the model center from the given axis direction.
    ///
    /// The camera maintains its current distance from the target (or falls back to the
    /// framing distance when the current camera is too close to the target), and the
    /// up vector is chosen so the model stays upright along the world Y axis whenever
    /// possible.
    pub(crate) fn set_focus(&mut self, direction: ViewDirection) {
        let (min, max) = self.scene_bounds;
        let center = vec3(
            f32::midpoint(min[0], max[0]),
            f32::midpoint(min[1], max[1]),
            f32::midpoint(min[2], max[2]),
        );

        let size = [
            (max[0] - min[0]).abs(),
            (max[1] - min[1]).abs(),
            (max[2] - min[2]).abs(),
        ];
        let max_size = size[0].max(size[1]).max(size[2]).max(1.0);

        let fov_y = Self::DEFAULT_FOV_Y;
        let (width, height) = canvas_size(&self.canvas);
        let aspect = if height == 0 {
            1.0
        } else {
            width as f32 / height as f32
        };
        let fit_distance = framing_distance(min, max, aspect, fov_y);

        let current_distance = self.camera.position().distance(center);
        let distance = current_distance.max(fit_distance);

        let (eye, up) = direction.eye_and_up(distance);
        let eye = center + eye;

        let viewport = three_d_asset::Viewport::new_at_origo(width, height);
        self.camera = ThreeDCamera::new_perspective(
            viewport,
            eye,
            center,
            up,
            three_d_asset::radians(Self::DEFAULT_FOV_Y),
            self.camera.z_near(),
            self.camera.z_far(),
        );
        self.control = OrbitControl::new(center, max_size * 0.001, max_size * 1_000.0);
    }

    fn rebuild_axes(&mut self, show: bool) {
        self.axes = Some(build_axes(
            &self.context,
            self.scene_bounds.0,
            self.scene_bounds.1,
        ));
        self.show_axes = show;
    }

    /// Renders the scene once.
    pub(crate) fn render(&mut self) {
        let (width, height) = canvas_size(&self.canvas);
        if width == 0 || height == 0 {
            return;
        }
        self.resize();

        let mut events = self
            .pending_events
            .borrow_mut()
            .drain(..)
            .collect::<Vec<_>>();
        self.handle_pan_events(&mut events);
        self.control.handle_events(&mut self.camera, &mut events);

        let viewport = three_d_asset::Viewport::new_at_origo(width, height);
        self.camera.set_viewport(viewport);

        let eye = self.camera.position();
        let target = self.camera.target();
        let forward = eye - target;
        let right = self.camera.right_direction();
        let up = self.camera.up_orthogonal();
        let light_dir = (forward + right * 0.2 + up * 0.3).normalize();
        if light_dir.magnitude2() > 0.0 {
            self.light.direction = light_dir;
        }
        let (background, light_intensity) = match self.theme {
            ViewerTheme::Dark => ((0.05, 0.05, 0.05, 1.0, 1.0), 1.0),
            ViewerTheme::Light => ((0.95, 0.95, 0.95, 1.0, 1.0), 1.3),
        };
        self.light.intensity = light_intensity;

        let target = RenderTarget::screen(&self.context, width, height);
        target.clear(ClearState::color_and_depth(
            background.0,
            background.1,
            background.2,
            background.3,
            background.4,
        ));
        self.draw_sky(&target);

        let scene = &*self;
        let objects: Vec<&dyn Object> = scene
            .models
            .iter()
            .map(|primitive| {
                let object: &dyn Object = primitive;
                object
            })
            .chain(
                scene
                    .axes
                    .iter()
                    .filter(|_| scene.show_axes)
                    .map(AsRef::as_ref),
            )
            .chain(scene.section_overlay.iter().map(|overlay| {
                let object: &dyn Object = overlay;
                object
            }))
            .collect();
        target.render(&self.camera, objects, &[&self.light, &self.ambient]);
    }

    /// Draws the procedural sky behind the scene.
    ///
    /// The sky is a full-screen material rather than a scene object, because a
    /// `three-d` skybox samples a cube map, and building one from the
    /// equirectangular sky renders into floating-point colour targets that a
    /// context without `EXT_color_buffer_float` cannot allocate. Drawing it
    /// first also means the camera's far plane never has to contain it.
    ///
    /// The Cross section tile draws no sky: its removed half would otherwise
    /// open onto the sky, so it shows the plain background instead.
    fn draw_sky(&mut self, target: &RenderTarget) {
        if self.section_plane.is_some() {
            return;
        }
        let Some(sky) = self.sky.as_mut() else {
            return;
        };
        // The camera's world-to-camera rotation is its view matrix without the
        // translation column, which leaves the sky direction free of the eye.
        let mut rotation = ThreeDCamera::view(&self.camera);
        rotation.w.x = 0.0;
        rotation.w.y = 0.0;
        rotation.w.z = 0.0;
        let inverse_projection = ThreeDCamera::projection(&self.camera)
            .invert()
            .unwrap_or_else(Mat4::identity);
        sky.track_camera(inverse_projection, rotation);
        target.apply_screen_material(sky, &self.camera, &[]);
    }

    /// Sets whether the axes gizmo is rendered.
    pub(crate) fn set_show_axes(&mut self, show: bool) {
        self.show_axes = show;
    }

    /// Resizes the canvas backing store to match its display size.
    pub(crate) fn resize(&self) {
        let (width, height) = canvas_size(&self.canvas);
        if self.canvas.width() != width || self.canvas.height() != height {
            self.canvas.set_width(width);
            self.canvas.set_height(height);
        }
    }

    /// Sets the viewer theme and re-renders on the next frame.
    pub(crate) fn set_theme(&mut self, theme: ViewerTheme) {
        if self.theme != theme {
            self.theme = theme;
        }
    }

    /// Returns the current viewer theme.
    pub(crate) fn theme(&self) -> ViewerTheme {
        self.theme
    }

    /// Handles shift-drag panning before delegating rotation/zoom to `OrbitControl`.
    ///
    /// Panning needs a held mouse button: a shift-hover queues motion events
    /// with `button: None`, and translating on those would move the camera
    /// without a drag.
    fn handle_pan_events(&mut self, events: &mut [Event]) {
        let viewport_height = self.canvas.client_height().max(1) as f32;
        let distance = self.camera.position().distance(self.camera.target());
        let scale = distance * (Self::DEFAULT_FOV_Y * 0.5).tan() * 2.0 / viewport_height;

        for event in events.iter_mut() {
            let Event::MouseMotion {
                delta,
                modifiers,
                button,
                handled,
                ..
            } = event
            else {
                continue;
            };
            if *handled || !modifiers.shift || button.is_none() {
                continue;
            }
            *handled = true;

            let right = self.camera.right_direction();
            let up = self.camera.up_orthogonal();
            let shift = right * (-delta.0 * scale) + up * (delta.1 * scale);
            self.camera.translate(shift);
            self.control.target += shift;
        }
    }

    /// Default vertical field of view in radians.
    pub(crate) const DEFAULT_FOV_Y: f32 = std::f32::consts::PI * 0.25;

    /// Returns a reference to the `three-d` camera.
    pub(crate) fn camera(&self) -> &ThreeDCamera {
        &self.camera
    }

    /// Returns a clone of the shared pending-events queue.
    pub(crate) fn pending_events(&self) -> Rc<RefCell<Vec<Event>>> {
        Rc::clone(&self.pending_events)
    }

    /// Returns the axis-aligned world-space bounds computed when the document was loaded.
    pub(crate) fn scene_bounds(&self) -> (&[f32; 3], &[f32; 3]) {
        (&self.scene_bounds.0, &self.scene_bounds.1)
    }

    /// Returns the number of uploaded primitives.
    pub(crate) fn primitive_count(&self) -> usize {
        self.models.len()
    }

    /// Returns the total number of uploaded vertices across all primitives.
    pub(crate) fn total_vertices(&self) -> usize {
        self.total_vertices
    }

    /// Returns the total number of triangles across all primitives.
    pub(crate) fn total_triangles(&self) -> usize {
        self.total_triangles
    }
}
