//! Hash routes that deep-link the modals.
//!
//! The URL fragment mirrors the open modal: `#/projects/<id>` for a project,
//! `#/accounts/<id>` for a profile, and `#/login` for the sign-in modal. The
//! grid has no fragment. Parsing and formatting are pure so they run in the
//! host test build; the History API wrappers are wasm-only and are no-ops
//! elsewhere.
//!
//! The mouse's back and forward buttons drive the same traversal as the
//! browser's own controls, even though the web platform cancels their default
//! pointer actions.
//!
//! Ids are written verbatim. Project and account ids are server-assigned
//! UUIDs, so they never need percent-encoding.

/// The app's location, as encoded by the URL fragment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Route {
    /// The project grid, with no modal open.
    Home,
    /// The sign-in modal.
    Login,
    /// A project's modal.
    Project(String),
    /// An account's profile modal.
    Account(String),
}

/// Exact fragment of the sign-in route.
const LOGIN: &str = "login";

/// Fragment prefix of a project route, including its separating slash.
const PROJECT_PREFIX: &str = "projects/";

/// Fragment prefix of an account route, including its separating slash.
const ACCOUNT_PREFIX: &str = "accounts/";

impl Route {
    /// Parses a `location.hash()` value.
    ///
    /// Anything unrecognised is [`Route::Home`], so a stale or hand-edited
    /// fragment opens the grid instead of breaking the app.
    pub(crate) fn parse(fragment: &str) -> Self {
        let path = fragment.strip_prefix('#').unwrap_or(fragment);
        let path = path.trim_matches('/');
        if path.is_empty() {
            return Self::Home;
        }
        if path == LOGIN {
            return Self::Login;
        }
        if let Some(id) = path.strip_prefix(PROJECT_PREFIX) {
            return id_route(id, Self::Project);
        }
        if let Some(id) = path.strip_prefix(ACCOUNT_PREFIX) {
            return id_route(id, Self::Account);
        }
        Self::Home
    }

    /// The fragment that encodes this route.
    ///
    /// [`Route::Home`] has none; a history write resolves it to the document
    /// URL without a fragment.
    pub(crate) fn to_hash(&self) -> String {
        match self {
            Self::Home => String::new(),
            Self::Login => format!("#/{LOGIN}"),
            Self::Project(id) => format!("#/{PROJECT_PREFIX}{id}"),
            Self::Account(id) => format!("#/{ACCOUNT_PREFIX}{id}"),
        }
    }
}

/// Builds a modal route for an id, falling back to [`Route::Home`] when the
/// remainder is not a single id.
fn id_route(id: &str, make: fn(String) -> Route) -> Route {
    let id = id.trim_end_matches('/');
    if id.is_empty() || id.contains('/') {
        Route::Home
    } else {
        make(id.to_owned())
    }
}

/// Whether `fragment` spells the grid exactly, so seeding leaves it alone.
fn is_home_hash(fragment: &str) -> bool {
    matches!(fragment, "" | "#" | "#/")
}

#[cfg(target_family = "wasm")]
mod history {
    //! Browser History API access for the wasm build.

    use wasm_bindgen::{JsCast, JsValue, closure::Closure};

    use super::{Route, is_home_hash};
    use crate::app::App;

    /// DOM `MouseEvent.button` value of the mouse's back button.
    const BACK_BUTTON: i16 = 3;

    /// DOM `MouseEvent.button` value of the mouse's forward button.
    const FORWARD_BUTTON: i16 = 4;

    /// Seeds the history, applies the route the page loaded with, and follows
    /// later back and forward navigation.
    ///
    /// A deep link's entry is replaced with the grid and the linked route is
    /// pushed on top of it, so closing the modal goes back to the grid instead
    /// of leaving the site. Every routed modal push therefore has an in-app
    /// predecessor, which is the invariant [`back`] relies on.
    pub(crate) fn install(view: &gpui::WeakEntity<App>, cx: &mut gpui::App) {
        let Some(window) = web_sys::window() else {
            return;
        };
        let fragment = hash(&window);
        let initial = Route::parse(&fragment);
        if !is_home_hash(&fragment) {
            replace(&Route::Home);
            if !matches!(initial, Route::Home) {
                push(&initial);
            }
        }

        listen(view, cx, "popstate");
        listen(view, cx, "hashchange");
        listen_navigation_buttons();

        if let Some(view) = view.upgrade() {
            view.update(cx, |root, cx| root.apply_route(initial, cx));
        }
    }

    /// Applies the route named by the address bar whenever `event` fires.
    ///
    /// `popstate` follows history traversal, while `hashchange` catches a
    /// fragment typed into the address bar, which is a same-document
    /// navigation that never fires `popstate`. Applying twice for one traversal
    /// is harmless: a route that already matches the open modal is ignored.
    fn listen(view: &gpui::WeakEntity<App>, cx: &mut gpui::App, event: &str) {
        let app = cx.to_async();
        let weak = view.clone();
        let closure = Closure::<dyn FnMut(web_sys::Event)>::new(move |_: web_sys::Event| {
            let route = current();
            let app = app.clone();
            let view = weak.clone();
            app.update(move |cx| {
                if let Some(view) = view.upgrade() {
                    view.update(cx, |root, cx| root.apply_route(route, cx));
                }
            });
        });
        if let Some(window) = web_sys::window() {
            let _ =
                window.add_event_listener_with_callback(event, closure.as_ref().unchecked_ref());
        }
        closure.forget();
    }

    /// Pushes a history entry for `route`, so Back returns to whatever was
    /// showing before it.
    pub(crate) fn push(route: &Route) {
        if let Some(history) = window_history() {
            let _ = history.push_state_with_url(&JsValue::NULL, "", Some(&url(route)));
        }
    }

    /// Follows the mouse's back and forward buttons.
    ///
    /// The web platform cancels the default of every pointer press and release,
    /// which also disables the browser's built-in side-button history
    /// navigation. Translate those buttons into the same traversal the
    /// browser's Back and Forward controls perform. `pointerup` is used because
    /// that is where browsers decide to navigate.
    fn listen_navigation_buttons() {
        let closure =
            Closure::<dyn FnMut(web_sys::PointerEvent)>::new(|event: web_sys::PointerEvent| {
                match event.button() {
                    BACK_BUTTON => {
                        event.prevent_default();
                        back();
                    }
                    FORWARD_BUTTON => {
                        event.prevent_default();
                        forward();
                    }
                    _ => {}
                }
            });
        if let Some(window) = web_sys::window() {
            let _ = window.add_event_listener_with_callback_and_bool(
                "pointerup",
                closure.as_ref().unchecked_ref(),
                true,
            );
        }
        closure.forget();
    }

    /// Steps back to the entry the last [`push`] came from.
    pub(crate) fn back() {
        if let Some(history) = window_history() {
            let _ = history.back();
        }
    }

    /// Steps forward to the entry a previous Back left behind.
    fn forward() {
        if let Some(history) = window_history() {
            let _ = history.forward();
        }
    }

    /// Rewrites the current entry in place, without adding one.
    pub(crate) fn replace(route: &Route) {
        if let Some(history) = window_history() {
            let _ = history.replace_state_with_url(&JsValue::NULL, "", Some(&url(route)));
        }
    }

    /// The route the address bar currently encodes.
    fn current() -> Route {
        web_sys::window().map_or(Route::Home, |window| Route::parse(&hash(&window)))
    }

    /// The current fragment, including the leading `#`.
    fn hash(window: &web_sys::Window) -> String {
        window.location().hash().unwrap_or_default()
    }

    /// The browsing history, when there is a window to ask.
    fn window_history() -> Option<web_sys::History> {
        web_sys::window()?.history().ok()
    }

    /// The URL to write for `route`.
    ///
    /// [`Route::Home`] resolves to the document's path without its fragment,
    /// since an empty fragment would keep the old one.
    fn url(route: &Route) -> String {
        if !matches!(route, Route::Home) {
            return route.to_hash();
        }
        let Some(window) = web_sys::window() else {
            return "/".to_owned();
        };
        let location = window.location();
        let path = location.pathname().unwrap_or_else(|_| "/".to_owned());
        let search = location.search().unwrap_or_default();
        format!("{path}{search}")
    }
}

#[cfg(target_family = "wasm")]
pub(crate) use self::history::{back, install, push, replace};

/// Does nothing: host builds have no browser history.
#[cfg(not(target_family = "wasm"))]
pub(crate) fn push(_route: &Route) {}

/// Does nothing: host builds have no browser history.
#[cfg(not(target_family = "wasm"))]
pub(crate) fn back() {}

/// Does nothing: host builds have no browser history.
#[cfg(not(target_family = "wasm"))]
pub(crate) fn replace(_route: &Route) {}

#[cfg(test)]
mod tests {
    use super::Route;

    #[test]
    fn home_fragments_parse_to_home() {
        for fragment in ["", "#", "#/", "/", "#//"] {
            assert_eq!(Route::parse(fragment), Route::Home, "{fragment:?}");
        }
    }

    #[test]
    fn login_fragments_parse_to_login() {
        assert_eq!(Route::parse("#/login"), Route::Login);
        assert_eq!(Route::parse("#/login/"), Route::Login);
    }

    #[test]
    fn project_fragments_carry_the_id() {
        assert_eq!(
            Route::parse("#/projects/a1"),
            Route::Project("a1".to_owned())
        );
        assert_eq!(
            Route::parse("#/projects/a1/"),
            Route::Project("a1".to_owned())
        );
    }

    #[test]
    fn account_fragments_carry_the_id() {
        assert_eq!(
            Route::parse("#/accounts/u2"),
            Route::Account("u2".to_owned())
        );
    }

    #[test]
    fn unknown_fragments_fall_back_to_home() {
        for fragment in ["#/nope", "#/projects", "#/projects/", "#/projects/a/b"] {
            assert_eq!(Route::parse(fragment), Route::Home, "{fragment:?}");
        }
    }

    #[test]
    fn fragments_round_trip() {
        for route in [
            Route::Home,
            Route::Login,
            Route::Project("a1".to_owned()),
            Route::Account("u2".to_owned()),
        ] {
            assert_eq!(Route::parse(&route.to_hash()), route);
        }
    }
}
