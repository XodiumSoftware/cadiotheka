//! Web entry point for the GPUI frontend.

use std::{borrow::Cow, cell::RefCell, rc::Rc};

use gpui::{
    App as GpuiApp, AppContext, ApplicationHandle, Bounds, WindowBounds, WindowOptions, px, size,
};
use gpui_platform::WebBackendPreference;
use gpui_web::WebPlatform;

use crate::app::App as RootView;

/// Root view hosting the page.
mod app;

/// Small helpers shared across the UI.
mod utils;

/// Display formatting for counts, ages, and timestamps.
mod format;

/// Site-wide palette and shape tokens.
mod theme;

/// The project model exchanged with the backend.
mod data {
    /// Accounts, as returned by the API.
    pub(crate) mod account;
    /// OAuth sign-in: the provider authorize URL handoff.
    pub(crate) mod auth_api;
    /// Wire types mirroring `shared::projects`.
    pub(crate) mod project;
    /// Fetchers for the project endpoints.
    pub(crate) mod project_api;
}

/// Search, filtering, and query parsing, independent of any UI framework.
mod engines {
    /// Fuzzy matching and card filtering.
    pub(crate) mod filter;
    /// Query parsing and sort directives.
    pub(crate) mod query;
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
            /// Create-project modal: the form for a new project.
            pub(crate) mod add_project;
            /// Sign-in modal: choose an identity provider or a passkey.
            pub(crate) mod login;
            /// Profile modal: another account's details.
            pub(crate) mod profile;
            /// Project modal: the detail view.
            pub(crate) mod project;
        }

        /// Page-number bar for the project grid.
        pub(crate) mod pagination;

        /// Badge rows whose extras collapse into a `+N` label.
        pub(crate) mod overflow_row;

        /// Grid card summarizing a project.
        pub(crate) mod project_card;

        /// Inline SVG icons.
        pub(crate) mod icons {
            /// Arrow icons.
            pub(crate) mod arrow;
            /// Buy Me a Coffee cup.
            pub(crate) mod buy_me_a_coffee;
            /// Cadiotheka logo mark.
            pub(crate) mod cadiotheka;
            /// Editor and formatting icons.
            pub(crate) mod format;
            /// GitHub Octocat.
            pub(crate) mod github;
            /// General-purpose UI icons.
            pub(crate) mod misc;
        }
    }
}

thread_local! {
    static APPLICATION: RefCell<Option<ApplicationHandle>> = const { RefCell::new(None) };
}

fn main() {
    console_error_panic_hook::set_once();
    gpui_platform::web_init();
    gpui_web::init_logging();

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
                    Cow::Borrowed(include_bytes!(
                        "../assets/fonts/ibm-plex-sans/IBMPlexSans-Regular.ttf"
                    )),
                    Cow::Borrowed(include_bytes!(
                        "../assets/fonts/ibm-plex-sans/IBMPlexSans-SemiBold.ttf"
                    )),
                    Cow::Borrowed(include_bytes!(
                        "../assets/fonts/ibm-plex-sans/IBMPlexSans-Italic.ttf"
                    )),
                    Cow::Borrowed(include_bytes!(
                        "../assets/fonts/ibm-plex-sans/IBMPlexSans-SemiBoldItalic.ttf"
                    )),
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
                    });
                    view
                },
            )
            .ok();

            cx.activate(true);
        });

    APPLICATION.with(|cell| *cell.borrow_mut() = Some(handle));
}
