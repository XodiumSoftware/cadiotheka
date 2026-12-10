//! Temporary WebGL2 canvas overlay for the Model tile.
//!
//! The spike proves the integration before the real renderer lands: the canvas
//! is a DOM sibling of GPUI's canvas, positioned from the tile's paint bounds
//! and driven by its own animation frame. For now it only clears to a shifting
//! colour and logs pointer input.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gpui::{Bounds, Pixels};
use three_d::core::{ClearState, Context as ThreeDContext, RenderTarget};
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;
use web_sys::HtmlCanvasElement;

/// A DOM event name paired with the closure that keeps its listener alive.
type EventListener = (String, Closure<dyn FnMut(web_sys::Event)>);

/// The overlay owned by the Model tile while the modal is open.
pub(crate) struct OverlaySpike {
    /// The DOM canvas, created on the first sync.
    canvas: Option<HtmlCanvasElement>,
    /// Listeners kept alive for the canvas's lifetime.
    listeners: Vec<EventListener>,
    /// Shared renderer, written once the canvas has a WebGL2 context.
    renderer: Rc<RefCell<Option<Renderer>>>,
    /// The animation loop.
    animation: Rc<Animation>,
    /// Set when canvas creation fails, so later syncs do not retry.
    failed: bool,
}

impl OverlaySpike {
    /// Creates an inactive overlay.
    pub(crate) fn new() -> Self {
        let renderer = Rc::new(RefCell::new(None));
        Self {
            canvas: None,
            listeners: Vec::new(),
            renderer: renderer.clone(),
            animation: Rc::new(Animation::new(renderer)),
            failed: false,
        }
    }

    /// Positions the canvas over `bounds` and keeps rendering.
    pub(crate) fn sync(&mut self, bounds: Bounds<Pixels>) {
        if self.failed {
            return;
        }

        let width = f32::from(bounds.size.width);
        let height = f32::from(bounds.size.height);
        if width <= 0.0 || height <= 0.0 {
            if let Some(canvas) = &self.canvas {
                let _ = canvas.style().set_property("display", "none");
            }
            return;
        }

        if self.canvas.is_none() {
            self.create_canvas();
        }
        let Some(canvas) = &self.canvas else {
            return;
        };

        let left = f32::from(bounds.origin.x);
        let top = f32::from(bounds.origin.y);
        let style = canvas.style();
        let _ = style.set_property("display", "block");
        let _ = style.set_property("left", &format!("{left}px"));
        let _ = style.set_property("top", &format!("{top}px"));
        let _ = style.set_property("width", &format!("{width}px"));
        let _ = style.set_property("height", &format!("{height}px"));

        let backing_width = width.max(1.0).round() as u32;
        let backing_height = height.max(1.0).round() as u32;
        if canvas.width() != backing_width || canvas.height() != backing_height {
            canvas.set_width(backing_width);
            canvas.set_height(backing_height);
        }

        self.animation.request();
    }

    /// Creates the DOM canvas, its listeners, and the WebGL2 renderer.
    fn create_canvas(&mut self) {
        let Some(canvas) = create_canvas() else {
            self.failed = true;
            web_sys::console::error_1(&"3D overlay: could not create the canvas".into());
            return;
        };

        self.listeners = attach_listeners(&canvas);
        *self.renderer.borrow_mut() = Renderer::new(&canvas);
        if self.renderer.borrow().is_none() {
            web_sys::console::error_1(&"3D overlay: WebGL2 is unavailable".into());
        }

        self.canvas = Some(canvas);
    }
}

impl Drop for OverlaySpike {
    fn drop(&mut self) {
        self.animation.stop();

        if let Some(canvas) = &self.canvas {
            for (event, closure) in &self.listeners {
                let _ = canvas
                    .remove_event_listener_with_callback(event, closure.as_ref().unchecked_ref());
            }
            if let Some(parent) = canvas.parent_node() {
                let _ = parent.remove_child(canvas);
            }
        }

        *self.renderer.borrow_mut() = None;
    }
}

/// The render loop shared between the overlay and its animation callback.
struct Animation {
    /// The renderer the callback draws with.
    renderer: Rc<RefCell<Option<Renderer>>>,
    /// Handle of the pending animation frame.
    frame: Cell<Option<i32>>,
    /// Whether the loop still wants to run.
    running: Cell<bool>,
}

impl Animation {
    /// Creates a running loop for `renderer`.
    fn new(renderer: Rc<RefCell<Option<Renderer>>>) -> Self {
        Self {
            renderer,
            frame: Cell::new(None),
            running: Cell::new(true),
        }
    }

    /// Schedules one frame unless one is already pending.
    fn request(self: &Rc<Self>) {
        if self.frame.get().is_some() || !self.running.get() {
            return;
        }

        let this = Rc::clone(self);
        let callback: js_sys::Function = Closure::once_into_js(move || {
            this.frame.set(None);
            if !this.running.get() {
                return;
            }
            if let Some(renderer) = this.renderer.borrow().as_ref() {
                renderer.render();
            }
            this.request();
        })
        .unchecked_into();

        if let Some(window) = web_sys::window()
            && let Ok(handle) = window.request_animation_frame(&callback)
        {
            self.frame.set(Some(handle));
        }
    }

    /// Stops the loop and cancels any pending frame.
    fn stop(&self) {
        self.running.set(false);
        if let Some(handle) = self.frame.take()
            && let Some(window) = web_sys::window()
        {
            let _ = window.cancel_animation_frame(handle);
        }
    }
}

/// The WebGL2 renderer behind the overlay.
struct Renderer {
    /// The canvas whose backing store is drawn to.
    canvas: HtmlCanvasElement,
    /// The `three-d` context wrapping the WebGL2 context.
    context: ThreeDContext,
    /// Performance timestamp the colour animation started at.
    start: f64,
}

impl Renderer {
    /// Builds a renderer for `canvas`, or `None` when WebGL2 is unavailable.
    fn new(canvas: &HtmlCanvasElement) -> Option<Self> {
        Some(Self {
            canvas: canvas.clone(),
            context: create_context(canvas)?,
            start: now(),
        })
    }

    /// Clears the whole canvas to a slowly shifting colour.
    fn render(&self) {
        let width = self.canvas.width().max(1);
        let height = self.canvas.height().max(1);
        let hue = ((now() - self.start) / 8000.0).rem_euclid(1.0) as f32;
        let (red, green, blue) = hsv_to_rgb(hue, 0.55, 0.35);
        let target = RenderTarget::screen(&self.context, width, height);
        target.clear(ClearState::color_and_depth(red, green, blue, 1.0, 1.0));
    }
}

/// Builds a `three-d` context from the canvas's WebGL2 context.
#[cfg(target_arch = "wasm32")]
fn create_context(canvas: &HtmlCanvasElement) -> Option<ThreeDContext> {
    let gl_context = canvas
        .get_context("webgl2")
        .ok()??
        .dyn_into::<web_sys::WebGl2RenderingContext>()
        .ok()?;

    #[allow(clippy::arc_with_non_send_sync)]
    let glow_context =
        std::sync::Arc::new(three_d::context::Context::from_webgl2_context(gl_context));
    ThreeDContext::from_gl_context(glow_context).ok()
}

/// Host-target stub: WebGL2 contexts do not exist outside the browser.
#[cfg(not(target_arch = "wasm32"))]
fn create_context(_canvas: &HtmlCanvasElement) -> Option<ThreeDContext> {
    None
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

/// Attaches pointer listeners that prove the canvas receives input.
fn attach_listeners(canvas: &HtmlCanvasElement) -> Vec<EventListener> {
    let mut listeners: Vec<EventListener> = Vec::new();

    for name in ["mousedown", "mouseup", "wheel", "contextmenu"] {
        let event_name = name.to_owned();
        let closure = Closure::<dyn FnMut(web_sys::Event)>::new(move |event: web_sys::Event| {
            let coords = event
                .dyn_ref::<web_sys::MouseEvent>()
                .map_or_else(String::default, |mouse| {
                    format!(" at ({}, {})", mouse.client_x(), mouse.client_y())
                });
            web_sys::console::log_1(&format!("3D overlay: {event_name}{coords}").into());
            if event_name != "mouseup" {
                event.prevent_default();
            }
        });

        if canvas
            .add_event_listener_with_callback(name, closure.as_ref().unchecked_ref())
            .is_ok()
        {
            listeners.push((name.to_owned(), closure));
        }
    }

    listeners
}

/// Returns the current performance timestamp in milliseconds.
fn now() -> f64 {
    web_sys::window()
        .and_then(|window| window.performance())
        .map_or(0.0, |performance| performance.now())
}

/// Converts an HSV colour to RGB, all channels staying in `[0, 1]`.
fn hsv_to_rgb(hue: f32, saturation: f32, value: f32) -> (f32, f32, f32) {
    let section = (hue.rem_euclid(1.0) * 6.0).floor();
    let fraction = hue.rem_euclid(1.0) * 6.0 - section;
    let chroma = value * saturation;
    let second = chroma * (1.0 - (fraction * 2.0 - 1.0).abs());
    let offset = value - chroma;

    let (red, green, blue) = match section as u32 {
        0 => (chroma, second, 0.0),
        1 => (second, chroma, 0.0),
        2 => (0.0, chroma, second),
        3 => (0.0, second, chroma),
        4 => (second, 0.0, chroma),
        _ => (chroma, 0.0, second),
    };

    (red + offset, green + offset, blue + offset)
}
