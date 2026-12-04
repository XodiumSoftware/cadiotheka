//! Focal band: the main projects.

use gpui::{Context, Div, ParentElement, Styled, Window, div};

use crate::{app::App as RootView, components::layout::projects::projects, store::Store};

/// Blueprint hero: the main project showcase.
pub(crate) fn hero(store: &Store, window: &mut Window, cx: &mut Context<RootView>) -> Div {
    div().w_full().child(projects(store, window, cx))
}
