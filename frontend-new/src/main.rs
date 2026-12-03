//! Web entry point for the GPUI frontend.

use std::{borrow::Cow, cell::RefCell};

use gpui::{
    App as GpuiApp, AppContext, ApplicationHandle, Bounds, WindowBounds, WindowOptions, px, size,
};
use gpui_platform::WebBackendPreference;

use crate::app::App as RootView;

/// Root view hosting the page.
mod app;

/// Small helpers shared across the UI.
mod utils;

/// Site-wide palette and shape tokens.
mod theme;

/// Page sections and reusable primitives.
mod components {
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
        /// Square-shouldered buttons.
        pub(crate) mod button;

        /// Icons that tint on hover.
        pub(crate) mod icon;

        /// Inline links that ease toward a highlight while hovered.
        pub(crate) mod link;

        /// Small labels that sit above their target.
        pub(crate) mod tooltip;

        /// Motion effects shared by the bands.
        pub(crate) mod effects {
            /// Eased hover tint on a region.
            pub(crate) mod hover_color;
        }

        /// Inline SVG icons.
        pub(crate) mod icons {
            /// ASCII wordmark for the opening band.
            pub(crate) mod ascii_art;
            /// Buy Me a Coffee cup.
            pub(crate) mod buy_me_a_coffee;
            /// Cadiotheka logo mark.
            pub(crate) mod cadiotheka;
            /// GitHub Octocat.
            pub(crate) mod github;
            /// Search magnifier icon.
            pub(crate) mod search;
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

    let handle = gpui_platform::application_with_web_backend(WebBackendPreference::Auto)
        .run_embedded(|cx: &mut GpuiApp| {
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
                |_, cx| cx.new(|_| RootView::new()),
            )
            .ok();

            cx.activate(true);
        });

    APPLICATION.with(|cell| *cell.borrow_mut() = Some(handle));
}
