//! Create-project modal: the form for publishing a new project.
//!
//! Mirrors the Leptos form: a title field, a description area, and a tag picker,
//! with the same required-field rules and the same `Ctrl+Enter` submit. The
//! editing state lives in `InputState` entities owned by the root view, so the
//! modal is rebuilt each frame from borrowed handles rather than holding any
//! state of its own.
//!
//! Signed-out and still-loading sessions get the same placeholders the Leptos
//! build shows instead of the form.

use std::collections::HashMap;

use gpui::{
    App, Div, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement, Stateful,
    StatefulInteractiveElement, Styled, Window, div, px,
};
use gpui_base::input::{Input, InputState, Textarea, TextareaState};

use crate::{
    app::App as RootView,
    components::ui::{
        button::Button,
        icons::misc::plus,
        kbd::{Kbd, Key},
        modal::{CloseHandler, Modal},
    },
    data::account::Account,
    store::draft::{FormErrors, ProjectDraft, SelectedTag},
    theme,
};

/// Width the create-project box grows to, in pixels.
const WIDTH: f32 = 560.0;

/// Height the description area grows to, in pixels.
const DESCRIPTION_HEIGHT: f32 = 160.0;

/// Font size of the heading row.
const HEADING_SIZE: f32 = 16.0;

/// Font size of field labels.
const LABEL_SIZE: f32 = 13.0;

/// Font size of body copy and inputs.
const BODY_SIZE: f32 = 13.0;

/// Vertical gap between the modal's rows.
const ROW_GAP: f32 = 16.0;

/// Gap between the label and its control.
const FIELD_GAP: f32 = 6.0;

/// Gap between tag chips.
const TAG_GAP: f32 = 8.0;

/// Padding inside a tag chip.
const TAG_PADDING_X: f32 = 8.0;
const TAG_PADDING_Y: f32 = 3.0;

/// Everything the form needs that lives outside the draft itself.
pub(crate) struct FormContext<'a> {
    /// Title field state, owned by the root view.
    pub(crate) title: &'a Entity<InputState>,
    /// Description area state, owned by the root view.
    pub(crate) description: &'a Entity<TextareaState>,
    /// Draft values, errors, and the in-flight flag.
    pub(crate) draft: &'a ProjectDraft,
    /// Account to test for the signed-out placeholder.
    pub(crate) account: Option<&'a Account>,
    /// Whether the session lookup has not resolved yet.
    pub(crate) loading: bool,
    /// The tag set, as wire id and label, in display order.
    pub(crate) tags: &'a [SelectedTag],
}

/// Builds the create-project modal, calling `on_close` on a backdrop click.
pub(crate) fn add_project(
    form: &FormContext<'_>,
    on_close: CloseHandler,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let body = if form.loading {
        placeholder("Loading your session…")
    } else if form.account.is_none() {
        signed_out(window, cx)
    } else {
        form_body(form, window, cx)
    };

    Modal::new("add-project-modal")
        .max_width(WIDTH)
        .on_close(on_close)
        .content(
            div()
                .flex()
                .flex_col()
                .gap(px(ROW_GAP))
                .child(heading())
                .child(body),
        )
}

/// The title row: the heading on the left, an `esc` hint on the right.
fn heading() -> Div {
    div()
        .flex()
        .w_full()
        .items_center()
        .justify_between()
        .child(
            div()
                .text_size(px(HEADING_SIZE))
                .font_weight(FontWeight::BOLD)
                .text_color(theme::PRIMARY)
                .child("Add project"),
        )
        .child(Kbd::new("add-project-esc", "esc"))
}

/// A single muted line, used for the loading and signed-out states.
fn placeholder(text: &'static str) -> Div {
    div()
        .text_size(px(BODY_SIZE))
        .text_color(theme::TERTIARY)
        .child(text)
}

/// The signed-out placeholder: a line of copy and a button into the login modal.
fn signed_out(window: &mut Window, cx: &mut App) -> Div {
    let _ = (window, cx);
    div()
        .flex()
        .flex_col()
        .gap(px(ROW_GAP))
        .child(
            div()
                .text_size(px(BODY_SIZE))
                .text_color(theme::SECONDARY)
                .child("Sign in to publish a new project."),
        )
        .child(
            Button::new("add-project-login")
                .label("Log in")
                .on_click(|_, window, cx| {
                    let Some(Some(root)) = window.root::<RootView>() else {
                        return;
                    };
                    root.update(cx, |root, cx| {
                        root.close_modal(cx);
                        root.open_login(cx);
                    });
                }),
        )
}

/// The signed-in form: fields on top, the action row underneath.
fn form_body(form: &FormContext<'_>, window: &mut Window, cx: &mut App) -> Div {
    let errors = &form.draft.errors;
    let title_value = form.title.read(cx).value().to_string();
    div()
        .flex()
        .flex_col()
        .gap(px(ROW_GAP))
        .opacity(if form.draft.submitting { 0.7 } else { 1.0 })
        .child(field(
            "add-project-title",
            "Title",
            title_value.as_str(),
            crate::store::draft::MAX_TITLE_LENGTH,
            errors.title.as_deref(),
        ))
        .child(title_input(form.title, window, cx))
        .child(description_field(form, window, cx))
        .child(tag_picker(form.tags, &form.draft.selected_tags))
        .children(form.draft.submit_error.as_ref().map(|message| {
            div()
                .text_size(px(BODY_SIZE))
                .text_color(theme::ERROR)
                .child(message.clone())
        }))
        .child(div().w_full().h(px(1.0)).bg(theme::RULE.opacity(0.3)))
        .child(action_row(form))
}

/// The label above a text control, with the `required` mark and a counter.
fn field(
    id: &'static str,
    label: &str,
    value: &str,
    max: usize,
    error: Option<&str>,
) -> Stateful<Div> {
    let used = value.encode_utf16().count();
    let colour = if error.is_some() {
        theme::ERROR
    } else if used >= max {
        theme::PRIMARY
    } else {
        theme::SECONDARY
    };
    div()
        .id(id)
        .flex()
        .flex_col()
        .gap(px(FIELD_GAP))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(4.0))
                .text_size(px(LABEL_SIZE))
                .font_weight(FontWeight::BOLD)
                .text_color(colour)
                .child(div().text_color(theme::ERROR).child("*"))
                .child(format!("{label} ({used}/{max})")),
        )
        .children(error.map(|message| {
            div()
                .text_size(px(12.0))
                .text_color(theme::ERROR)
                .child(message.to_owned())
        }))
}

/// The single-line title control, framed in the highlight colour while focused.
fn title_input(state: &Entity<InputState>, window: &Window, cx: &App) -> Div {
    let focused = state
        .read(cx)
        .presentation()
        .focus_handle()
        .is_focused(window);
    div()
        .flex()
        .w_full()
        .h(px(34.0))
        .px(px(10.0))
        .items_center()
        .border_1()
        .border_color(if focused {
            theme::PRIMARY
        } else {
            theme::SECONDARY
        })
        .bg(theme::BASE)
        .child(Input::new(state))
}

/// The description label plus the multi-line control behind it.
fn description_field(form: &FormContext<'_>, window: &Window, cx: &App) -> Div {
    let value = form.description.read(cx).value();
    let focused = form
        .description
        .read(cx)
        .presentation()
        .focus_handle()
        .is_focused(window);
    div()
        .flex()
        .flex_col()
        .gap(px(FIELD_GAP))
        .child(field(
            "add-project-description",
            "Description",
            value.as_ref(),
            crate::store::draft::MAX_DESCRIPTION_LENGTH,
            form.draft.errors.description.as_deref(),
        ))
        .child(
            div()
                .h(px(DESCRIPTION_HEIGHT))
                .p(px(8.0))
                .border_1()
                .border_color(if focused {
                    theme::PRIMARY
                } else {
                    theme::SECONDARY
                })
                .bg(theme::BASE)
                .text_size(px(BODY_SIZE))
                .child(Textarea::new(form.description)),
        )
}

/// The tag chips: clicking one toggles it into the draft.
fn tag_picker(tags: &[SelectedTag], selected: &[String]) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(FIELD_GAP))
        .child(
            div()
                .text_size(px(LABEL_SIZE))
                .font_weight(FontWeight::BOLD)
                .text_color(theme::SECONDARY)
                .child("Tags"),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .gap(px(TAG_GAP))
                .children(tags.iter().map(|tag| {
                    let chosen = selected.iter().any(|id| id == &tag.id);
                    chip(tag, chosen)
                })),
        )
}

/// One tag chip, tinted when it is part of the draft.
fn chip(tag: &SelectedTag, chosen: bool) -> Stateful<Div> {
    let id = format!("add-project-tag-{}", tag.id);
    let label = tag.label.clone();
    let wire_id = tag.id.clone();
    div()
        .id(id)
        .flex()
        .items_center()
        .px(px(TAG_PADDING_X))
        .py(px(TAG_PADDING_Y))
        .border_1()
        .border_color(if chosen {
            theme::PRIMARY
        } else {
            theme::SECONDARY
        })
        .bg(if chosen {
            theme::PRIMARY.opacity(0.2)
        } else {
            theme::BASE
        })
        .text_color(if chosen {
            theme::PRIMARY
        } else {
            theme::SECONDARY
        })
        .text_size(px(12.0))
        .cursor(gpui::CursorStyle::PointingHand)
        .hover(|style| style.border_color(theme::PRIMARY))
        .on_click(move |_, window, cx| {
            let Some(Some(root)) = window.root::<RootView>() else {
                return;
            };
            let wire_id = wire_id.clone();
            root.update(cx, |root, cx| root.toggle_draft_tag(wire_id, cx));
        })
        .child(label)
}

/// The cancel and submit buttons, with the submit shortcut on the right.
fn action_row(form: &FormContext<'_>) -> Div {
    let can_submit = !form.draft.submitting && form.draft.is_submittable();
    div()
        .flex()
        .w_full()
        .items_center()
        .justify_end()
        .gap(px(8.0))
        .child(
            Button::new("add-project-cancel")
                .label("Cancel")
                .on_click(|_, window, cx| close_via_root(window, cx)),
        )
        .children(can_submit.then(|| {
            Button::new("add-project-submit")
                .icon(plus().size(px(16.0)).text_color(theme::BASE))
                .on_action(&[Key::CTRL, Key::named("enter")], |window, cx| {
                    submit_via_root(window, cx);
                })
                .on_click(|_, window, cx| submit_via_root(window, cx))
        }))
}

/// Closes the modal through the root view.
fn close_via_root(window: &mut Window, cx: &mut App) {
    let Some(Some(root)) = window.root::<RootView>() else {
        return;
    };
    root.update(cx, crate::app::App::close_modal);
}

/// Submits the draft through the root view.
fn submit_via_root(window: &mut Window, cx: &mut App) {
    let Some(Some(root)) = window.root::<RootView>() else {
        return;
    };
    root.update(cx, crate::app::App::submit_draft);
}

/// Turns a backend validation map into the draft's error slots.
pub(crate) fn errors_from_backend(field_errors: HashMap<String, String>) -> FormErrors {
    let mut errors = FormErrors::default();
    for (field, message) in field_errors {
        match field.as_str() {
            "title" => errors.title = Some(message),
            "description" => errors.description = Some(message),
            "tags" => errors.tags = Some(message),
            _ => {}
        }
    }
    errors
}
