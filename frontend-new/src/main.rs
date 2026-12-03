//! Web entry point for the GPUI frontend.

use std::{borrow::Cow, cell::RefCell};

use gpui::{
    App as GpuiApp, AppContext, ApplicationHandle, Bounds, WindowBounds, WindowOptions, px, size,
};
use gpui_platform::WebBackendPreference;

use crate::app::App as RootView;

/// Root view hosting the page.
mod app;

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
        /// Fixed square sizing for an icon.
        pub(crate) mod icon;
        /// Clickable regions that open a URL.
        pub(crate) mod navigation;

        /// Motion effects shared by the bands.
        pub(crate) mod effects {
            /// Duration and curve tokens the effects share.
            pub(crate) mod easing;
            /// Eased hover tint on a region.
            pub(crate) mod hover_color;
            /// Eased tint an icon takes from its region's hover state.
            pub(crate) mod tint_transition;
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
            let fonts_loaded = cx
                .text_system()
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
                .is_ok();

            if !fonts_loaded {
                log::error!("failed to load embedded fonts");
                return;
            }

            let opened = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                        None,
                        size(px(1200.0), px(800.0)),
                        cx,
                    ))),
                    ..Default::default()
                },
                |_, cx| cx.new(|_| RootView::new()),
            );

            if opened.is_err() {
                log::error!("failed to open window");
                return;
            }

            cx.activate(true);
        });

    APPLICATION.with(|cell| *cell.borrow_mut() = Some(handle));
}
