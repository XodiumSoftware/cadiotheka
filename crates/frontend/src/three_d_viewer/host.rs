//! GPUI host entity for the Model tile's WebGL2 canvas overlay.
//!
//! The overlay is a DOM sibling of GPUI's canvas, positioned from the tile's
//! paint bounds and driven by its own animation frame. It renders the ported
//! `three-d` renderer, showing the loaded model over the procedural sky, and
//! translates DOM pointer input into the renderer's orbit-control events.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::three_d_viewer::renderer::{ModelStats, Renderer};
use crate::three_d_viewer::section::SectionPlane;
use crate::three_d_viewer::state::ViewState;
use gpui::{Bounds, Context, Pixels};
use three_d::renderer::control::{Event as ControlEvent, Modifiers, MouseButton, PhysicalPoint};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;
use web_sys::{HtmlCanvasElement, MouseEvent, WheelEvent};

/// A DOM event name paired with the closure that keeps its listener alive.
type EventListener = (String, Closure<dyn FnMut(web_sys::Event)>);

/// The Model tile's host entity, owning the DOM canvas while the tile renders.
///
/// GPUI drops keyed element state once an element is no longer rendered, so the
/// entity's [`Drop`] removes the canvas and its listeners when the project
/// modal closes.
pub(crate) struct ModelViewer {
    /// The DOM canvas, created on the first sync.
    canvas: Rc<RefCell<Option<HtmlCanvasElement>>>,
    /// Listeners kept alive for the canvas's lifetime.
    listeners: Vec<EventListener>,
    /// Shared renderer and animation frame, written once the canvas exists.
    renderer: Rc<RefCell<Option<Renderer>>>,
    /// The animation loop.
    animation: Rc<Animation>,
    /// Model the tile asked for, so repeated paints do not refetch it.
    target: Option<ViewerTarget>,
    /// Incremented for every fetch, so a late reply for an older request is
    /// dropped even when its target matches the current one again (A → B → A).
    request_generation: u64,
    /// What the viewer is currently showing.
    state: ViewerState,
    /// Camera state to restore once the model loads.
    saved_view: Option<ViewState>,
    /// The cross-section cut this viewer applies, or `None` for the whole model.
    ///
    /// The Model tile leaves this `None`; the Cross section tile sets it so the
    /// uploaded primitives discard the removed half. It persists across loads,
    /// so a version switch keeps the user's axis and offset. It is also the
    /// renderer's next job: a change while the renderer is mid-frame is applied
    /// by the animation loop before the next draw, rather than forcing a borrow
    /// from GPUI's thread underneath a running frame.
    section_plane: Option<SectionPlane>,
    /// A cut change queued for the animation loop, which owns the only borrow
    /// of the renderer that happens during drawing.
    pending_section: Rc<RefCell<Option<SectionRequest>>>,
    /// Bounds, opacity, and visibility the animation applies to the canvas.
    style: Rc<FrameStyle>,
    /// Set when canvas creation fails, so later syncs do not retry.
    failed: bool,
}

/// Style the overlay applies to its canvas on every animation frame.
struct FrameStyle {
    /// Tile bounds in CSS pixels, as of the last GPUI paint.
    bounds: Cell<Option<Bounds<Pixels>>>,
    /// Canvas opacity, following the modal's fade.
    opacity: Cell<f32>,
    /// Whether the canvas may be shown.
    visible: Cell<bool>,
    /// Values last written to the DOM, so unchanged frames skip the write.
    applied: Cell<Option<AppliedFrame>>,
}

impl Default for FrameStyle {
    fn default() -> Self {
        Self {
            bounds: Cell::new(None),
            opacity: Cell::new(1.0),
            visible: Cell::new(false),
            applied: Cell::new(None),
        }
    }
}

impl FrameStyle {
    /// Writes the frame's style to `canvas`, skipping unchanged values.
    fn apply(&self, canvas: &HtmlCanvasElement) {
        let Some(bounds) = self.bounds.get() else {
            return;
        };
        let width = f32::from(bounds.size.width);
        let height = f32::from(bounds.size.height);
        let frame = AppliedFrame {
            left: f32::from(bounds.origin.x),
            top: f32::from(bounds.origin.y),
            width,
            height,
            opacity: self.opacity.get(),
            visible: self.visible.get() && width > 0.0 && height > 0.0,
            backing_width: width.max(1.0).round() as u32,
            backing_height: height.max(1.0).round() as u32,
        };
        if self.applied.get() == Some(frame) {
            return;
        }
        self.applied.set(Some(frame));

        let style = canvas.style();
        let _ = style.set_property("display", if frame.visible { "block" } else { "none" });
        let _ = style.set_property("left", &format!("{}px", frame.left));
        let _ = style.set_property("top", &format!("{}px", frame.top));
        let _ = style.set_property("width", &format!("{}px", frame.width));
        let _ = style.set_property("height", &format!("{}px", frame.height));
        let _ = style.set_property("opacity", &format!("{}", frame.opacity));
        if canvas.width() != frame.backing_width {
            canvas.set_width(frame.backing_width);
        }
        if canvas.height() != frame.backing_height {
            canvas.set_height(frame.backing_height);
        }
    }
}

/// One set of canvas style values, comparable so unchanged frames skip writes.
#[derive(Clone, Copy, PartialEq)]
struct AppliedFrame {
    /// Distance from the viewport's left edge, in CSS pixels.
    left: f32,
    /// Distance from the viewport's top edge, in CSS pixels.
    top: f32,
    /// Canvas width, in CSS pixels.
    width: f32,
    /// Canvas height, in CSS pixels.
    height: f32,
    /// Canvas opacity.
    opacity: f32,
    /// Whether the canvas is displayed.
    visible: bool,
    /// Canvas backing-store width, in device pixels.
    backing_width: u32,
    /// Canvas backing-store height, in device pixels.
    backing_height: u32,
}

/// A model the tile asked the viewer to display.
use crate::three_d_viewer::cache::{self, ViewerTarget};

/// A section-plane change the animation frame applies before drawing.
#[derive(Clone, Copy)]
struct SectionRequest {
    /// The cut to apply.
    plane: SectionPlane,
    /// Whether the camera should turn to face the new cut.
    refocus: bool,
}

/// What the Model tile's viewer is currently showing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum ViewerState {
    /// No model has been requested yet.
    #[default]
    Idle,
    /// The GLB is downloading or being converted on the backend.
    Loading,
    /// The model is loaded and drawn on the DOM canvas.
    Ready,
    /// The project has no IFC version to show.
    Empty,
    /// The IFC model contains no renderable geometry.
    NoGeometry,
    /// The model could not be downloaded or parsed; the message is user-facing.
    Error(String),
}

impl ModelViewer {
    /// Creates a viewer with no canvas until the tile first paints.
    pub(crate) fn new() -> Self {
        let renderer = Rc::new(RefCell::new(None));
        let canvas = Rc::new(RefCell::new(None));
        let style = Rc::new(FrameStyle::default());
        Self {
            canvas: canvas.clone(),
            listeners: Vec::new(),
            renderer: renderer.clone(),
            animation: Rc::new(Animation::new(renderer, canvas, style.clone())),
            target: None,
            request_generation: 0,
            state: ViewerState::Idle,
            saved_view: None,
            section_plane: None,
            pending_section: Rc::new(RefCell::new(None)),
            style,
            failed: false,
        }
    }

    /// What the viewer is currently showing.
    #[must_use]
    pub(crate) fn state(&self) -> &ViewerState {
        &self.state
    }

    /// Summary counts of the loaded model, or `None` before it is ready.
    #[must_use]
    pub(crate) fn stats(&self) -> Option<ModelStats> {
        if self.state != ViewerState::Ready {
            return None;
        }
        self.renderer
            .try_borrow()
            .ok()
            .and_then(|renderer| renderer.as_ref().map(Renderer::stats))
    }

    /// Whether the viewer still needs to load `project_id` at `version_id`.
    ///
    /// `None` targets the newest version. A changed version on the same
    /// project is a new target, while an unchanged target is left alone.
    #[must_use]
    pub(crate) fn needs_load(&self, project_id: &str, version_id: Option<&str>) -> bool {
        self.target.as_ref().is_none_or(|target| {
            target.project_id != project_id || target.version_id.as_deref() != version_id
        })
    }

    /// Asks the viewer to display a project's model.
    ///
    /// With no `version_id` the backend serves the newest version. `saved_view`
    /// is restored once the model loads, but only when the project changes:
    /// switching versions keeps the camera where the user left it. Repeated
    /// calls for the same target are ignored. The tile calls this from a
    /// deferred effect once the canvas has been painted, so starting a load can
    /// repaint the tile with its loading state.
    pub(crate) fn show(
        &mut self,
        project_id: &str,
        version_id: Option<&str>,
        saved_view: Option<ViewState>,
        cx: &mut Context<Self>,
    ) {
        if self.failed {
            if !matches!(self.state, ViewerState::Error(_)) {
                self.state =
                    ViewerState::Error("WebGL2 is unavailable in this browser.".to_owned());
                cx.notify();
            }
            return;
        }
        if self.renderer.borrow().is_none() {
            return;
        }

        let project_changed = self
            .target
            .as_ref()
            .is_none_or(|target| target.project_id() != project_id);
        let target = ViewerTarget::new(project_id, version_id);
        if self.target.as_ref() == Some(&target) {
            return;
        }
        self.target = Some(target.clone());
        if project_changed {
            self.saved_view = saved_view;
        } else if let Some(live) = self.live_view_state() {
            self.saved_view = Some(live);
        }
        self.state = ViewerState::Loading;
        self.request_generation = self.request_generation.wrapping_add(1);
        cx.notify();
        Self::request_model(&target, self.request_generation, cx);
    }

    /// The renderer's current camera, kept when switching versions so the new
    /// model opens at the same view instead of the default framing.
    fn live_view_state(&self) -> Option<ViewState> {
        self.renderer
            .try_borrow()
            .ok()
            .and_then(|renderer| renderer.as_ref().map(Renderer::save_view_state))
    }

    /// Retries the last failed load.
    pub(crate) fn retry(&mut self, cx: &mut Context<Self>) {
        let Some(target) = self.target.clone() else {
            return;
        };
        self.target = None;
        self.state = ViewerState::Loading;
        cx.notify();
        let saved_view = self.saved_view.clone();
        self.show(
            &target.project_id,
            target.version_id.as_deref(),
            saved_view,
            cx,
        );
    }

    /// Fetches the target model and hands the bytes to the renderer.
    ///
    /// Both viewers load through [`cache`], so when the Model and Cross section
    /// tiles show the same target the second one reuses the first one's
    /// download. The first viewer to ask starts the download; every viewer for
    /// that target then polls the cache and applies the one result, so a stale
    /// reply is still dropped by [`Self::finish_load`]'s generation check.
    fn request_model(target: &ViewerTarget, generation: u64, cx: &mut Context<Self>) {
        let expected = target.clone();

        if !cache::in_flight(target) && cache::ready(target).is_none() {
            let project_id = target.project_id().to_owned();
            let version_id = target.version_id().map(str::to_owned);
            cache::begin(target.clone());
            cx.spawn(async move |_, _| {
                let outcome =
                    crate::data::project_api::fetch_glb(&project_id, version_id.as_deref()).await;
                cache::publish(outcome);
            })
            .detach();
        }

        // Wait for the shared download, then re-read the cache. Polling keeps
        // the cache the single source of truth, so two viewers racing the same
        // target both apply the one result without messaging each other.
        cx.spawn(async move |this, cx| {
            loop {
                if cache::ready(&expected).is_some() {
                    let _ = this.update(cx, |viewer, cx| {
                        if let Some(outcome) = cache::ready(&expected) {
                            viewer.finish_load(&expected, generation, outcome, cx);
                        }
                    });
                    return;
                }
                if !cache::in_flight(&expected) {
                    return;
                }
                cx.background_executor()
                    .timer(std::time::Duration::from_millis(16))
                    .await;
            }
        })
        .detach();
    }

    /// Applies a finished fetch, ignoring a reply for a replaced request.
    ///
    /// Both the target and the request generation must still match, so a slow
    /// reply for an earlier request (A → B → A) is dropped even when its target
    /// equals the current one.
    fn finish_load(
        &mut self,
        expected: &ViewerTarget,
        generation: u64,
        outcome: Result<Vec<u8>, crate::data::project_api::GlbError>,
        cx: &mut Context<Self>,
    ) {
        if self.request_generation != generation || self.target.as_ref() != Some(expected) {
            return;
        }
        match outcome {
            Ok(bytes) => self.state = self.load_model(&bytes),
            Err(crate::data::project_api::GlbError::Empty) => self.state = ViewerState::Empty,
            Err(crate::data::project_api::GlbError::NoGeometry) => {
                self.state = ViewerState::NoGeometry;
            }
            Err(crate::data::project_api::GlbError::Failed(message)) => {
                self.state = ViewerState::Error(message);
            }
        }
        cx.notify();
    }

    /// Hands GLB bytes to the renderer and reports the resulting state.
    fn load_model(&mut self, bytes: &[u8]) -> ViewerState {
        let mut slot = self.renderer.borrow_mut();
        let Some(renderer) = slot.as_mut() else {
            return ViewerState::Error("The viewer is not ready.".to_owned());
        };
        // Hand the plane to the renderer before the load so every uploaded
        // primitive is clipped as it is built. A viewer without one (the Model
        // tile) leaves the renderer unclipped and frames the whole model.
        if let Some(plane) = self.section_plane {
            renderer.section_plane = Some(plane);
        }
        if renderer.load_model(bytes) {
            // The cross-section camera is derived from the cut, so a saved Model
            // tile view must not overwrite it.
            if self.section_plane.is_none()
                && let Some(state) = self.saved_view.take()
            {
                let show_axes = renderer.show_axes;
                renderer.restore_view_state(&state, show_axes);
            }
            self.saved_view = None;
            self.animation.request();
            ViewerState::Ready
        } else {
            ViewerState::Error("The model could not be read.".to_owned())
        }
    }

    /// The camera and theme to persist when the modal closes.
    ///
    /// Returns `None` until a model has loaded into the renderer.
    #[must_use]
    pub(crate) fn view_state(&self) -> Option<ViewState> {
        if self.state != ViewerState::Ready {
            return None;
        }
        // A frame in flight borrows the renderer; losing one close-time save is
        // better than panicking on a borrowed `RefCell`.
        self.renderer
            .try_borrow()
            .ok()
            .and_then(|renderer| renderer.as_ref().map(Renderer::save_view_state))
    }

    /// Tears down the canvas and renderer, leaving the viewer ready to reload.
    ///
    /// Called once the modal has finished fading out. [`Drop`] runs the same
    /// teardown, so the canvas never outlives the app.
    pub(crate) fn shutdown(&mut self) {
        self.animation.stop();

        if let Some(canvas) = self.canvas.borrow().as_ref() {
            for (event, closure) in &self.listeners {
                let _ = canvas
                    .remove_event_listener_with_callback(event, closure.as_ref().unchecked_ref());
            }
            if let Some(parent) = canvas.parent_node() {
                let _ = parent.remove_child(canvas);
            }
        }
        self.canvas.borrow_mut().take();
        self.listeners.clear();

        *self.renderer.borrow_mut() = None;
        self.target = None;
        self.state = ViewerState::Idle;
        self.saved_view = None;
        self.pending_section.borrow_mut().take();
        self.failed = false;
        self.style.bounds.set(None);
        self.style.applied.set(None);
    }

    /// Enables the cross-section cut, creating the renderer if it does not exist.
    ///
    /// The Cross section tile calls this before its first paint, so the viewer
    /// knows to upload each primitive with a clip plane. An already-loaded model
    /// is left as is; the next [`Self::set_section_plane`] or reload applies it.
    pub(crate) fn enable_cross_section(&mut self) {
        if self.section_plane.is_none() {
            self.section_plane = Some(SectionPlane::default());
        }
    }

    /// The cut this viewer currently shows, or `None` for an unclipped model.
    #[must_use]
    pub(crate) fn section_plane(&self) -> Option<SectionPlane> {
        self.section_plane
    }

    /// Applies a new cut, reusing the cached GLB bytes rather than refetching.
    ///
    /// `refocus` rebuilds the camera along the new normal, which the tile asks
    /// for when the axis changes but not while the offset slides. A viewer that
    /// has no model yet just records the plane.
    ///
    /// The change is recorded, not applied: the animation loop is the only
    /// place that borrows the renderer for drawing, so a click that lands while
    /// a frame is in flight queues the update behind it instead of borrowing
    /// the renderer twice.
    pub(crate) fn set_section_plane(
        &mut self,
        plane: SectionPlane,
        refocus: bool,
        cx: &mut Context<Self>,
    ) {
        self.section_plane = Some(plane);
        *self.pending_section.borrow_mut() = Some(SectionRequest { plane, refocus });
        self.animation.request();
        cx.notify();
    }

    /// Applies a queued section-plane change to `renderer`.
    ///
    /// Moving the offset only re-clips the uploaded primitives, while changing
    /// the axis or side also reframes the camera so the cut faces the viewer.
    fn apply_section_request(renderer: &mut Renderer, request: SectionRequest) {
        if request.refocus {
            renderer.focus_section(request.plane);
        }
        renderer.set_section_plane(request.plane);
    }

    /// Resets the camera to frame the loaded model.
    pub(crate) fn reset_view(&mut self) {
        if self.state != ViewerState::Ready {
            return;
        }
        let Ok(mut slot) = self.renderer.try_borrow_mut() else {
            return;
        };
        if let Some(renderer) = slot.as_mut() {
            let show_axes = renderer.show_axes;
            renderer.reset_view(show_axes);
        }
    }

    /// Sets the tile bounds and keeps rendering.
    ///
    /// The animation loop re-applies the bounds and backing-store size before
    /// every frame, so the canvas tracks tile drags and pane resizes even when
    /// GPUI does not repaint between two frames. When the canvas cannot be
    /// created because WebGL2 is unavailable, the viewer reports the error to the
    /// tile instead of staying on "Loading model".
    pub(crate) fn sync(&mut self, bounds: Bounds<Pixels>, cx: &mut Context<Self>) {
        if self.failed {
            self.report_webgl_failure(cx);
            return;
        }

        if self.canvas.borrow().is_none() && !self.create_canvas() {
            self.report_webgl_failure(cx);
            return;
        }
        // The frame applies a queued section-plane change itself, so a click
        // during a running frame never borrows the renderer a second time.
        self.install_section_hook();
        self.style.bounds.set(Some(bounds));
        self.apply_frame();
        self.animation.request();
    }

    /// Lets the animation loop apply section-plane changes before it draws.
    fn install_section_hook(&self) {
        if self.animation.has_before_render() {
            return;
        }
        let renderer = Rc::clone(&self.renderer);
        let pending = Rc::clone(&self.pending_section);
        self.animation.set_before_render(Rc::new(move || {
            let Ok(mut slot) = renderer.try_borrow_mut() else {
                return;
            };
            let Some(renderer) = slot.as_mut() else {
                return;
            };
            let request = pending.borrow_mut().take();
            if let Some(request) = request {
                Self::apply_section_request(renderer, request);
            }
        }));
    }

    /// Moves the tile to [`ViewerState::Error`] when WebGL2 initialization fails.
    fn report_webgl_failure(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.state, ViewerState::Error(_)) {
            self.state = ViewerState::Error("WebGL2 is unavailable in this browser.".to_owned());
            cx.notify();
        }
    }

    /// Sets the canvas opacity, following the modal's fade.
    pub(crate) fn set_opacity(&mut self, opacity: f32) {
        let opacity = opacity.clamp(0.0, 1.0);
        if (self.style.opacity.get() - opacity).abs() < f32::EPSILON {
            return;
        }
        self.style.opacity.set(opacity);
        self.apply_frame();
    }

    /// Shows or hides the canvas, pausing rendering while it is hidden.
    ///
    /// The DOM canvas sits above GPUI's canvas, so it must yield whenever a
    /// nested dialog (author picker, tag picker, delete confirmation) opens;
    /// otherwise it covers the dialog and receives its pointer input. The
    /// animation state is reconciled on every call: the viewer starts hidden, so
    /// the first `set_visible(false)` still pauses a running loop instead of
    /// letting `sync` keep it rendering for a non-`Ready` model.
    pub(crate) fn set_visible(&mut self, visible: bool) {
        if self.style.visible.get() != visible {
            self.style.visible.set(visible);
            self.apply_frame();
        }
        if visible {
            self.animation.resume();
        } else {
            self.animation.pause();
        }
    }

    /// Writes the current frame style to the canvas, if it exists.
    fn apply_frame(&self) {
        if let Some(canvas) = self.canvas.borrow().as_ref() {
            self.style.apply(canvas);
        }
    }

    /// Creates the DOM canvas, its listeners, and the WebGL2 renderer.
    ///
    /// Returns `false` when WebGL2 is unavailable, so the caller can report the
    /// failure to the tile instead of leaving it on "Loading model".
    fn create_canvas(&mut self) -> bool {
        let Some(canvas) = create_canvas() else {
            self.failed = true;
            web_sys::console::error_1(&"3D overlay: could not create the canvas".into());
            return false;
        };

        *self.renderer.borrow_mut() = Renderer::new(&canvas);
        let initialized = self.renderer.borrow().is_some();
        let events = self.renderer.borrow().as_ref().map_or_else(
            || Rc::new(RefCell::new(Vec::new())),
            Renderer::pending_events,
        );

        self.listeners = attach_listeners(&canvas, events);
        *self.canvas.borrow_mut() = Some(canvas);
        self.style.applied.set(None);

        if !initialized {
            self.failed = true;
            web_sys::console::error_1(&"3D overlay: WebGL2 is unavailable".into());
        }
        initialized
    }
}

impl Drop for ModelViewer {
    fn drop(&mut self) {
        self.shutdown();
    }
}

/// The render loop shared between the viewer and its animation callback.
struct Animation {
    /// The renderer the callback draws with.
    renderer: Rc<RefCell<Option<Renderer>>>,
    /// The canvas whose frame style the callback applies.
    canvas: Rc<RefCell<Option<HtmlCanvasElement>>>,
    /// Bounds, opacity, and visibility re-applied before every frame.
    style: Rc<FrameStyle>,
    /// Work the viewer records outside a frame (a pending section plane) that
    /// the frame applies before drawing, so the renderer is borrowed in one
    /// place only.
    #[allow(clippy::type_complexity)]
    before_render: RefCell<Option<Rc<dyn Fn()>>>,
    /// Handle of the pending animation frame.
    frame: Cell<Option<i32>>,
    /// Whether the loop still wants to run.
    running: Cell<bool>,
    /// The frame callback, created once and released by [`Self::stop`].
    ///
    /// Keeping an owned closure, rather than a `once_into_js` callback per
    /// frame, means a cancellation releases the callback and its captured
    /// state instead of leaking them. The closure holds only a weak reference
    /// to the loop so the loop does not keep itself alive.
    callback: RefCell<Option<Closure<dyn FnMut()>>>,
}

impl Animation {
    /// Creates a loop for `renderer` and its `canvas`, paused until the tile
    /// shows it so a hidden viewer does not render.
    fn new(
        renderer: Rc<RefCell<Option<Renderer>>>,
        canvas: Rc<RefCell<Option<HtmlCanvasElement>>>,
        style: Rc<FrameStyle>,
    ) -> Self {
        Self {
            renderer,
            canvas,
            style,
            before_render: RefCell::new(None),
            frame: Cell::new(None),
            running: Cell::new(false),
            callback: RefCell::new(None),
        }
    }

    /// Installs the hook the frame runs before drawing.
    fn set_before_render(&self, hook: Rc<dyn Fn()>) {
        *self.before_render.borrow_mut() = Some(hook);
    }

    /// Whether the frame already has work to run before drawing.
    fn has_before_render(&self) -> bool {
        self.before_render.borrow().is_some()
    }

    /// Schedules one frame unless one is already pending.
    fn request(self: &Rc<Self>) {
        if self.frame.get().is_some() || !self.running.get() {
            return;
        }

        let mut slot = self.callback.borrow_mut();
        let callback = slot.get_or_insert_with(|| {
            let weak = Rc::downgrade(self);
            Closure::<dyn FnMut()>::new(move || {
                let Some(this) = weak.upgrade() else {
                    return;
                };
                this.frame.set(None);
                if !this.running.get() {
                    return;
                }
                // A frame can never borrow twice: the viewer's hook and the
                // draw both take the renderer, and a second borrow that came
                // from underneath them would panic the whole app. Skipping the
                // frame is safe because the loop re-requests itself below.
                if let Ok(hook) = this.before_render.try_borrow()
                    && let Some(hook) = hook.as_ref()
                {
                    hook();
                }
                if let Ok(mut slot) = this.renderer.try_borrow_mut()
                    && let Some(renderer) = slot.as_mut()
                {
                    renderer.render();
                }
                if let Ok(canvas) = this.canvas.try_borrow()
                    && let Some(canvas) = canvas.as_ref()
                {
                    this.style.apply(canvas);
                }
                this.request();
            })
        });

        if let Some(window) = web_sys::window()
            && let Ok(handle) = window.request_animation_frame(callback.as_ref().unchecked_ref())
        {
            self.frame.set(Some(handle));
        }
    }

    /// Pauses the loop, cancelling any pending frame but keeping the callback.
    fn pause(&self) {
        self.running.set(false);
        if let Some(handle) = self.frame.take()
            && let Some(window) = web_sys::window()
        {
            let _ = window.cancel_animation_frame(handle);
        }
    }

    /// Resumes a paused loop.
    fn resume(self: &Rc<Self>) {
        if self.running.get() {
            return;
        }
        self.running.set(true);
        self.request();
    }

    /// Stops the loop, cancelling any pending frame and releasing the callback.
    fn stop(&self) {
        self.pause();
        self.callback.borrow_mut().take();
        self.before_render.borrow_mut().take();
    }
}

/// Creates the fixed-position canvas and appends it to the document.
fn create_canvas() -> Option<HtmlCanvasElement> {
    let document = web_sys::window()?.document()?;
    let canvas = document
        .create_element("canvas")
        .ok()?
        .dyn_into::<HtmlCanvasElement>()
        .ok()?;
    let _ = canvas.set_attribute("aria-label", "IFC 3D viewer");

    let style = canvas.style();
    for (property, value) in [
        ("position", "fixed"),
        ("z-index", "10"),
        ("display", "block"),
        ("pointer-events", "auto"),
        ("touch-action", "none"),
        ("outline", "none"),
        ("cursor", "grab"),
        ("background", "#20242a"),
    ] {
        style.set_property(property, value).ok()?;
    }

    document.body()?.append_child(&canvas).ok()?;
    Some(canvas)
}

/// Attaches the pointer listeners that feed the renderer's orbit control.
///
/// DOM mouse and wheel events are translated into `three-d` control events and
/// queued on `events`; the animation loop applies them when it renders.
fn attach_listeners(
    canvas: &HtmlCanvasElement,
    events: Rc<RefCell<Vec<ControlEvent>>>,
) -> Vec<EventListener> {
    let state = Rc::new(PointerState::default());
    let mut listeners: Vec<EventListener> = Vec::new();

    {
        let state = Rc::clone(&state);
        let events = Rc::clone(&events);
        let target = canvas.clone();
        add_listener(
            canvas,
            &mut listeners,
            "mousedown",
            Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
                let Some(mouse) = event.dyn_ref::<MouseEvent>() else {
                    return;
                };
                let Some(button) = mouse_button(mouse.button()) else {
                    return;
                };
                let cursor = (mouse.client_x(), mouse.client_y());
                state.pressed.set(Some(button));
                state.last.set(Some(cursor));
                events.borrow_mut().push(ControlEvent::MousePress {
                    button,
                    position: pointer_position(&target, cursor),
                    modifiers: modifiers(mouse),
                    handled: false,
                });
                event.prevent_default();
            }),
        );
    }

    {
        let state = Rc::clone(&state);
        let events = Rc::clone(&events);
        let target = canvas.clone();
        add_listener(
            canvas,
            &mut listeners,
            "mouseup",
            Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
                let Some(mouse) = event.dyn_ref::<MouseEvent>() else {
                    return;
                };
                let Some(button) = mouse_button(mouse.button()) else {
                    return;
                };
                let cursor = (mouse.client_x(), mouse.client_y());
                state.pressed.set(None);
                state.last.set(Some(cursor));
                events.borrow_mut().push(ControlEvent::MouseRelease {
                    button,
                    position: pointer_position(&target, cursor),
                    modifiers: modifiers(mouse),
                    handled: false,
                });
            }),
        );
    }

    {
        let state = Rc::clone(&state);
        let events = Rc::clone(&events);
        let target = canvas.clone();
        add_listener(
            canvas,
            &mut listeners,
            "mousemove",
            Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
                let Some(mouse) = event.dyn_ref::<MouseEvent>() else {
                    return;
                };
                let cursor = (mouse.client_x(), mouse.client_y());
                let delta = state.last.get().map_or((0.0, 0.0), |last| {
                    ((cursor.0 - last.0) as f32, (cursor.1 - last.1) as f32)
                });
                state.last.set(Some(cursor));
                events.borrow_mut().push(ControlEvent::MouseMotion {
                    button: state.pressed.get(),
                    delta,
                    position: pointer_position(&target, cursor),
                    modifiers: modifiers(mouse),
                    handled: false,
                });
            }),
        );
    }

    {
        let events = Rc::clone(&events);
        let target = canvas.clone();
        add_listener(
            canvas,
            &mut listeners,
            "wheel",
            Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
                let Some(wheel) = event.dyn_ref::<WheelEvent>() else {
                    return;
                };
                let mouse = wheel.unchecked_ref::<MouseEvent>();
                let cursor = (mouse.client_x(), mouse.client_y());
                events.borrow_mut().push(ControlEvent::MouseWheel {
                    delta: wheel_delta(wheel.delta_x(), wheel.delta_y(), wheel.delta_mode()),
                    position: pointer_position(&target, cursor),
                    modifiers: modifiers(mouse),
                    handled: false,
                });
                event.prevent_default();
            }),
        );
    }

    {
        let state = Rc::clone(&state);
        add_listener(
            canvas,
            &mut listeners,
            "mouseleave",
            Closure::<dyn FnMut(web_sys::Event)>::new(move |_event: web_sys::Event| {
                state.pressed.set(None);
                state.last.set(None);
                events.borrow_mut().push(ControlEvent::MouseLeave);
            }),
        );
    }

    add_listener(
        canvas,
        &mut listeners,
        "contextmenu",
        Closure::<dyn FnMut(web_sys::Event)>::new(|event: web_sys::Event| {
            event.prevent_default();
        }),
    );

    listeners
}

/// Registers `closure` for `name` on `canvas`, keeping it alive in `listeners`.
fn add_listener(
    canvas: &HtmlCanvasElement,
    listeners: &mut Vec<EventListener>,
    name: &str,
    closure: Closure<dyn FnMut(web_sys::Event)>,
) {
    if canvas
        .add_event_listener_with_callback(name, closure.as_ref().unchecked_ref())
        .is_ok()
    {
        listeners.push((name.to_owned(), closure));
    }
}

/// Pointer state shared between the canvas listeners.
#[derive(Default)]
struct PointerState {
    /// The mouse button currently held down, mirrored into motion events.
    pressed: Cell<Option<MouseButton>>,
    /// The last cursor position in logical pixels, used for motion deltas.
    last: Cell<Option<(i32, i32)>>,
}

/// Wheel delta of one line ("one tick"), matching `three-d`'s winit adapter.
const WHEEL_LINE_DELTA: f64 = 24.0;
/// Pixel delta a browser reports for one wheel tick in pixel mode.
const WHEEL_TICK_PIXELS: f64 = 100.0;
/// Lines a page-mode wheel event reports, approximated.
const WHEEL_PAGE_LINES: f64 = 8.0;

/// Maps a DOM `MouseEvent.button` value to a `three-d` mouse button.
fn mouse_button(button: i16) -> Option<MouseButton> {
    match button {
        0 => Some(MouseButton::Left),
        1 => Some(MouseButton::Middle),
        2 => Some(MouseButton::Right),
        _ => None,
    }
}

/// Reads the modifier state from a DOM mouse event.
fn modifiers(event: &MouseEvent) -> Modifiers {
    Modifiers {
        alt: event.alt_key(),
        ctrl: event.ctrl_key(),
        shift: event.shift_key(),
        command: event.meta_key(),
    }
}

/// Converts DOM client coordinates into `three-d`'s physical, bottom-left
/// pixel coordinates for `canvas`.
fn pointer_position(canvas: &HtmlCanvasElement, cursor: (i32, i32)) -> PhysicalPoint {
    let rect = canvas.get_bounding_client_rect();
    let scale_x = if rect.width() > 0.0 {
        f64::from(canvas.width()) / rect.width()
    } else {
        1.0
    };
    let scale_y = if rect.height() > 0.0 {
        f64::from(canvas.height()) / rect.height()
    } else {
        1.0
    };
    let x = (f64::from(cursor.0) - rect.left()) * scale_x;
    let y = f64::from(canvas.height()) - (f64::from(cursor.1) - rect.top()) * scale_y;
    PhysicalPoint::from((x as f32, y as f32))
}

/// Scales a DOM wheel delta into `three-d`'s wheel units.
///
/// `three-d`'s winit adapter normalizes one line ("tick") to
/// [`WHEEL_LINE_DELTA`]; browsers report one tick as [`WHEEL_TICK_PIXELS`] in
/// pixel mode.
fn wheel_scale(delta_mode: u32) -> f64 {
    match delta_mode {
        WheelEvent::DOM_DELTA_LINE => WHEEL_LINE_DELTA,
        WheelEvent::DOM_DELTA_PAGE => WHEEL_LINE_DELTA * WHEEL_PAGE_LINES,
        _ => WHEEL_LINE_DELTA / WHEEL_TICK_PIXELS,
    }
}

/// Converts DOM wheel deltas into `three-d`'s wheel convention.
///
/// DOM scroll deltas are positive when scrolling down, while `three-d` treats
/// a positive delta as scrolling up and zooms in, so the vertical component is
/// negated to keep wheel-up zooming in.
fn wheel_delta(delta_x: f64, delta_y: f64, delta_mode: u32) -> (f32, f32) {
    let scale = wheel_scale(delta_mode);
    ((delta_x * scale) as f32, (-(delta_y * scale)) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dom_buttons_map_to_control_buttons() {
        assert!(matches!(mouse_button(0), Some(MouseButton::Left)));
        assert!(matches!(mouse_button(1), Some(MouseButton::Middle)));
        assert!(matches!(mouse_button(2), Some(MouseButton::Right)));
        assert!(mouse_button(3).is_none());
        assert!(mouse_button(-1).is_none());
    }

    #[test]
    fn wheel_deltas_normalize_to_lines() {
        assert!((wheel_scale(WheelEvent::DOM_DELTA_LINE) - 24.0).abs() < f64::EPSILON);
        assert!((wheel_scale(WheelEvent::DOM_DELTA_PAGE) - 192.0).abs() < f64::EPSILON);
        assert!((wheel_scale(WheelEvent::DOM_DELTA_PIXEL) - 0.24).abs() < 1e-12);
    }

    #[test]
    fn scrolling_up_zooms_in() {
        let (_, up) = wheel_delta(0.0, -100.0, WheelEvent::DOM_DELTA_PIXEL);
        let (_, down) = wheel_delta(0.0, 100.0, WheelEvent::DOM_DELTA_PIXEL);
        assert!(up > 0.0);
        assert!(down < 0.0);
    }
}
