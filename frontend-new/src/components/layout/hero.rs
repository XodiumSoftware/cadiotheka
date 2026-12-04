//! Focal band: the main projects.

use gpui::{App, Div, ParentElement, Styled, Window, div};

use crate::components::layout::projects::projects;

/// Blueprint hero: the main project showcase.
pub(crate) fn hero(window: &mut Window, cx: &mut App) -> Div {
    div().w_full().child(projects(window, cx))
}
