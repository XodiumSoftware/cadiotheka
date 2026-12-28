//! Cadiotheka's browser frontend, drawn with GPUI.
//!
//! The module tree lives here so `cargo test --lib` can build and run the
//! crate's tests on the host target; `main.rs` only starts the web app.
//!
//! A host build has no entry point (`run` is wasm-only) and the module tree is
//! private, so nothing is reachable from the crate root there. Silence
//! dead-code for that test-only configuration; the wasm clippy job still lints
//! the tree the app actually uses.

#![cfg_attr(not(target_family = "wasm"), allow(dead_code))]

/// Root view hosting the page.
mod app;

/// URL fragment routes that deep-link the modals.
mod route;

/// Small helpers shared across the UI.
mod utils;

/// The browser's native file picker.
mod file_picker;

/// Sizing and backdrop for the host page.
mod document;

/// Browser motion preferences.
mod motion;

/// Eased hover colours for interactive regions.
mod hover;

/// WebGL2 viewers for the project modal's Model and Cross section tiles.
mod three_d_viewer {
    /// The procedural sky drawn behind the scene.
    pub(crate) mod background;
    /// The shared converted-GLB cache both viewers load through.
    pub(crate) mod cache;
    /// A `PhysicalMaterial` wrapper that clips fragments at the section plane.
    pub(crate) mod clip;
    /// Procedural HDR environment for image-based lighting.
    pub(crate) mod environment;
    /// GPUI host entity for a viewer tile's WebGL2 canvas overlay.
    pub(crate) mod host;
    /// The `three-d` renderer for parsed GLB documents.
    pub(crate) mod renderer;
    /// Scene framing, bounds, and WebGL context helpers.
    pub(crate) mod scene;
    /// The Cross section tile's cutting plane.
    pub(crate) mod section;
    /// Saved viewer camera and theme state.
    pub(crate) mod state;
    /// Uploads parsed primitives into `three-d` GPU objects.
    pub(crate) mod upload;
}

/// Site-wide palette and shape tokens.
mod theme;

/// The project model exchanged with the backend.
mod data {
    /// Accounts, as returned by the API.
    pub(crate) mod account;
    /// Public account lookups by id.
    pub(crate) mod account_api;
    /// OAuth sign-in: the provider authorize URL handoff.
    pub(crate) mod auth_api;
    /// Shared request and error-formatting helpers.
    pub(crate) mod http;
    /// Build-time API origin resolution.
    pub(crate) mod origin;
    /// The signed-in account's passkeys.
    pub(crate) mod passkey_api;
    /// The project model, re-exported from `shared::projects`.
    pub(crate) mod project;
    /// Fetchers for the project endpoints.
    pub(crate) mod project_api;
    /// The tag wire type, re-exported from `shared::tags`.
    pub(crate) mod tag;
    /// Fetchers for the tag endpoints.
    pub(crate) mod tag_api;
}

/// App state, one entity per concern.
mod store;

/// Page sections and reusable primitives.
mod components {
    /// Keyboard shortcuts reported by buttons and dispatched from one listener.
    pub(crate) mod shortcuts;

    /// Page bands, in reading order.
    pub(crate) mod layout {
        /// Closing band: wordmark and site links.
        pub(crate) mod footer;
        /// Opening band: ASCII wordmark, tagline, and source link.
        pub(crate) mod header;
        /// Focal band: the main projects.
        pub(crate) mod hero;
    }

    /// UI primitives.
    pub(crate) mod ui {
        /// The signed-in account's avatar button and dropdown menu.
        pub(crate) mod account_menu;

        /// ASCII wordmark for the opening band.
        pub(crate) mod ascii_art;

        /// Square-shouldered buttons.
        pub(crate) mod button;

        /// Decorative box-drawing corner glyphs around content.
        pub(crate) mod corner_frame;

        /// Icons that tint on hover.
        pub(crate) mod icon;

        /// Keycap badges that name a keyboard shortcut.
        pub(crate) mod kbd;

        /// Inline links that ease toward a highlight while hovered.
        pub(crate) mod link;

        /// Small labels that sit above their target.
        pub(crate) mod tooltip;

        /// Transient toast banner near the top of the viewport.
        pub(crate) mod toast;

        /// Base modal dialog: a dimmed backdrop and a centred, framed box.
        pub(crate) mod modal;

        /// Concrete modals built on the base shell.
        pub(crate) mod modals {
            /// People picker for crediting project collaborators.
            pub(crate) mod author_picker;
            /// Sign-in modal: choose an identity provider or a passkey.
            pub(crate) mod login;
            /// Profile modal: another account's details.
            pub(crate) mod profile;
            /// Project modal: the detail view.
            pub(crate) mod project;
            /// Typed-name confirmation for deleting a project.
            pub(crate) mod project_delete;
            /// Versions card laid out inside the project modal.
            pub(crate) mod project_versions;
            /// Tiled viewer pane laid out inside the project modal.
            pub(crate) mod project_viewer;
            /// Tag picker laid over the project modal.
            pub(crate) mod tag_picker;
        }

        /// Page-number bar for the project grid.
        pub(crate) mod pagination;

        /// Badge rows whose extras collapse into a `+N` label.
        pub(crate) mod overflow_row;

        /// Grid card summarizing a project.
        pub(crate) mod project_card;

        /// Sliding switches for binary settings.
        pub(crate) mod switch;

        /// Inline SVG icons.
        pub(crate) mod icons {
            /// Action icons: search, sign-in, downloads, and edits.
            pub(crate) mod action;
            /// Brand and provider marks.
            pub(crate) mod brand;
            /// Detail icons shown beside text.
            pub(crate) mod detail;
            /// Navigation chevrons.
            pub(crate) mod navigation;
            /// Status icons for transient states.
            pub(crate) mod status;
        }
    }
}

#[cfg(target_family = "wasm")]
thread_local! {
    static APPLICATION: std::cell::RefCell<Option<gpui::ApplicationHandle>> =
        const { std::cell::RefCell::new(None) };
}

/// Installs the fonts and starts the GPUI application on the web platform.
///
/// Only the wasm build has a platform to run on; a native build exists solely
/// to run the crate's tests.
#[cfg(target_family = "wasm")]
pub fn run() {
    use std::{borrow::Cow, rc::Rc};

    use gpui::{App as GpuiApp, AppContext, Bounds, WindowBounds, WindowOptions, px, size};
    use gpui_web::{WebBackendPreference, WebPlatform};

    use crate::app::App as RootView;

    console_error_panic_hook::set_once();
    gpui_web::init_logging();
    document::style();

    let platform = Rc::new(WebPlatform::new_with_backend(
        true,
        WebBackendPreference::Auto,
    ));
    let http_client: std::sync::Arc<dyn gpui::http_client::HttpClient> =
        std::sync::Arc::new(platform.fetch_http_client());

    let handle =
        gpui::Application::with_platform(platform).run_embedded(move |cx: &mut GpuiApp| {
            cx.set_http_client(http_client.clone());
            gpui_base::init(cx);

            cx.text_system()
                .add_fonts(vec![
                    Cow::Borrowed(include_bytes!("../assets/fonts/lilex/Lilex-Regular.ttf")),
                    Cow::Borrowed(include_bytes!("../assets/fonts/lilex/Lilex-Bold.ttf")),
                ])
                .ok();

            cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                        None,
                        size(px(1200.0), px(800.0)),
                        cx,
                    ))),
                    ..Default::default()
                },
                |_, cx| {
                    let view = cx.new(|cx| RootView::new(cx));
                    view.update(cx, |root, cx| {
                        root.observe_tooltip(cx);
                        root.load_current_user(cx);
                        root.load_projects(cx);
                        root.load_tags(cx);
                    });
                    route::install(&view.downgrade(), cx);
                    view
                },
            )
            .detach();

            cx.activate(true);
        });

    APPLICATION.with(|cell| *cell.borrow_mut() = Some(handle));
}
