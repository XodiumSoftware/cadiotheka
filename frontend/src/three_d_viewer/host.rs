//! Temporary WebGL2 canvas overlay for the Model tile.
//!
//! The spike proves the integration before the model pipeline lands: the canvas
//! is a DOM sibling of GPUI's canvas, positioned from the tile's paint bounds
//! and driven by its own animation frame. It renders the ported `three-d`
//! renderer, currently showing the procedural sky, and logs pointer input.

#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::three_d_viewer::renderer::Renderer;
use gpui::{Bounds, Pixels};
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
    /// Set while a nested dialog covers the tile, keeping the canvas hidden.
    suspended: bool,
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
            suspended: false,
            failed: false,
        }
    }

    /// Shows or hides the canvas, pausing rendering while it is hidden.
    ///
    /// The DOM canvas sits above GPUI's canvas, so it must yield whenever a
    /// nested dialog (author picker, tag picker, delete confirmation) opens;
    /// otherwise it covers the dialog and receives its pointer input.
    pub(crate) fn set_visible(&mut self, visible: bool) {
        if self.suspended != visible {
            return;
        }
        self.suspended = !visible;

        let Some(canvas) = &self.canvas else {
            return;
        };
        let _ = canvas
            .style()
            .set_property("display", if visible { "block" } else { "none" });
        if visible {
            self.animation.resume();
        } else {
            self.animation.pause();
        }
    }

    /// Positions the canvas over `bounds` and keeps rendering.
    ///
    /// While [`Self::set_visible`] has hidden the overlay for a nested dialog,
    /// syncs keep the canvas hidden and leave its bounds untouched.
    pub(crate) fn sync(&mut self, bounds: Bounds<Pixels>) {
        if self.failed {
            return;
        }

        if self.suspended {
            if let Some(canvas) = &self.canvas {
                let _ = canvas.style().set_property("display", "none");
            }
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
    /// The frame callback, created once and released by [`Self::stop`].
    ///
    /// Keeping an owned closure, rather than a `once_into_js` callback per
    /// frame, means a cancellation releases the callback and its captured
    /// state instead of leaking them. The closure holds only a weak reference
    /// to the loop so the loop does not keep itself alive.
    callback: RefCell<Option<Closure<dyn FnMut()>>>,
}

impl Animation {
    /// Creates a running loop for `renderer`.
    fn new(renderer: Rc<RefCell<Option<Renderer>>>) -> Self {
        Self {
            renderer,
            frame: Cell::new(None),
            running: Cell::new(true),
            callback: RefCell::new(None),
        }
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
                if let Some(renderer) = this.renderer.borrow_mut().as_mut() {
                    renderer.render();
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
