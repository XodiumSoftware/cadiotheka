//! Profile modal: another account's details.
//!
//! Initial scaffolding on the shared [`Modal`](super::super::modal::Modal)
//! shell. The account fields land with 3.8; this is opened from an author name
//! on a card.

use gpui::prelude::FluentBuilder;
use gpui::{
    App, Context, CursorStyle, Div, ElementId, Entity, FontWeight, InteractiveElement, IntoElement,
    ObjectFit, ParentElement, RetainAllImageCache, Rgba, SharedString, Stateful,
    StatefulInteractiveElement, Styled, StyledImage, Window, div, img, px,
};
use gpui_base::input::{Input, InputState, Textarea, TextareaState};

use crate::{
    app::App as RootView,
    components::ui::{
        corner_frame::CornerFrame,
        icon::Icon,
        icons::{
            action::{minus, pencil, plus, trash},
            brand::{github_mark, google_mark},
            detail::{clock, mail, passkey},
        },
        kbd::Kbd,
        modal::{CloseHandler, Modal},
    },
    data::account::Role,
    data::auth_api::Provider,
    hover::Hover,
    theme,
    utils::{format_time_full, parse_rfc3339},
};

/// Width the profile box grows to, in pixels.
const WIDTH: f32 = 480.0;

/// Size of the avatar beside the details, in pixels.
const AVATAR_SIZE: f32 = 96.0;

/// Font size of the display name.
const NAME_SIZE: f32 = 20.0;

/// Font size of the lines under the name.
const DETAIL_SIZE: f32 = 12.0;

/// Size of the glyphs beside the email and the join date.
const DETAIL_ICON: f32 = 14.0;

/// Gap between the avatar and the details column.
const COLUMN_GAP: f32 = 16.0;

/// Width of the vertical label spine, in pixels.
const SPINE_WIDTH: f32 = 40.0;

/// Distance the spine's corner glyphs sit inside its fill, in pixels.
///
/// The default hangs them outside the box, where the opaque fill hides them.
const SPINE_INSET: f32 = 2.0;

/// Gap between a row's spine and its content box.
const SECTION_GAP: f32 = 8.0;

/// Opacity the bio text and passkey lines fade to while their row is hovered.
const HOVER_VEIL: f32 = 0.6;

/// How the BIO row behaves for the profile being shown.
#[derive(Clone, Copy)]
pub(crate) struct BioEditor<'a> {
    /// Whether the shown profile belongs to the signed-in account.
    pub(crate) editable: bool,
    /// The textarea while an edit is in progress.
    pub(crate) input: Option<&'a Entity<TextareaState>>,
}

/// Builds the profile modal, calling `on_close` when the backdrop is clicked.
///
/// `self_account` is the signed-in account, used instead of the cache whenever
/// the profile shows its owner: the public payloads omit the email, so only the
/// session copy carries it.
#[allow(clippy::too_many_arguments)]
pub(crate) fn profile(
    shown: Option<&crate::data::account_api::PublicAccount>,
    self_account: Option<&crate::data::account::Account>,
    passkeys: &[crate::data::passkey_api::PasskeyInfo],
    image_cache: &Entity<RetainAllImageCache>,
    linked_providers: &[String],
    passkey_name_edit: Option<&Entity<InputState>>,
    bio_editor: BioEditor<'_>,
    on_close: CloseHandler,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let mine = self_account.filter(|_| bio_editor.editable);
    let public = shown;

    let avatar_url = mine
        .and_then(|account| account.avatar_url.clone())
        .or_else(|| public.and_then(|account| account.avatar_url.clone()));
    let name = mine
        .map(|account| account.display_name.clone())
        .or_else(|| public.map(|account| account.display_name.clone()))
        .unwrap_or_default();
    let role = mine
        .map(|account| account.role)
        .or_else(|| public.map(|account| account.role));
    let email = mine.map_or_else(String::new, |account| account.email.clone());
    let bio = mine
        .map(|account| account.bio.clone())
        .or_else(|| public.map(|account| account.bio.clone()))
        .unwrap_or_default();
    let joined = mine
        .map(|account| format_time_full(account.created_at))
        .or_else(|| public.map(|account| format_time_full(parse_rfc3339(&account.created_at))))
        .unwrap_or_default();

    let avatar = match avatar_url {
        Some(url) => img(url)
            .image_cache(image_cache)
            .size(px(AVATAR_SIZE))
            .object_fit(ObjectFit::Cover)
            .into_any_element(),
        None => div()
            .size(px(AVATAR_SIZE))
            .bg(theme::RULE.opacity(0.15))
            .into_any_element(),
    };

    Modal::new("profile-modal")
        .max_width(WIDTH)
        .on_close(on_close)
        .content(
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_start()
                        .justify_between()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(COLUMN_GAP))
                                .child(avatar)
                                .child(
                                    div()
                                        .flex()
                                        .flex_col()
                                        .gap(px(6.0))
                                        .child(
                                            div()
                                                .flex()
                                                .items_center()
                                                .gap(px(8.0))
                                                .child(
                                                    div()
                                                        .text_size(px(NAME_SIZE))
                                                        .font_weight(FontWeight::BOLD)
                                                        .text_color(theme::PRIMARY)
                                                        .child(name),
                                                )
                                                .children(role.map(role_badge)),
                                        )
                                        .children((!email.is_empty()).then(|| {
                                            detail_line(
                                                mail()
                                                    .size(px(DETAIL_ICON))
                                                    .text_color(theme::SECONDARY),
                                                email,
                                            )
                                        }))
                                        .child(detail_line(
                                            clock()
                                                .size(px(DETAIL_ICON))
                                                .text_color(theme::SECONDARY),
                                            joined,
                                        )),
                                ),
                        )
                        .child(Kbd::new("profile-esc", "esc")),
                )
                .child(div().w_full().h(px(1.0)).bg(theme::RULE.opacity(0.3)))
                .child(bio_section(&bio, bio_editor, window, cx))
                .children(bio_editor.editable.then(|| {
                    section_inner(
                        "LINK",
                        false,
                        link_content(linked_providers, window, cx),
                        window,
                        cx,
                    )
                }))
                .children(bio_editor.editable.then(|| {
                    section_inner(
                        "PASS",
                        false,
                        passkey_content(passkeys, passkey_name_edit, window, cx),
                        window,
                        cx,
                    )
                })),
        )
}

/// The BIO row: a bordered box whose border and pencil react to hovering
/// anywhere in the row, not just over the text.
///
/// The whole box is the edit target: clicks anywhere inside the padding start
/// editing, and the pointing-hand cursor is shown only while the box is
/// interactive. The row carries a hover group so the pencil overlay can light
/// up from the box's hover rather than from the text's own hitbox.
fn bio_section(
    text: &str,
    editor: BioEditor<'_>,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let group: SharedString = "profile-BIO-section".into();
    let editing = editor.input.is_some();
    let at_limit = editor.input.is_some_and(|input| bio_at_limit(input, cx));
    let border = if at_limit {
        theme::ERROR
    } else if editing {
        theme::PRIMARY
    } else {
        theme::RULE.opacity(0.3)
    };
    let box_id = ElementId::Name("profile-BIO-box".into());

    let mut box_ = div()
        .id(box_id.clone())
        .flex()
        .flex_1()
        .min_w(px(0.0))
        .px(px(12.0))
        .py(px(10.0))
        .text_size(px(DETAIL_SIZE))
        .text_color(theme::SECONDARY)
        .border_1()
        .border_color(border)
        .when(editor.editable && !editing, |box_| {
            box_.cursor(CursorStyle::PointingHand)
                .on_click(|_, window, cx| {
                    cx.stop_propagation();
                    let Some(Some(root)) = window.root::<RootView>() else {
                        return;
                    };
                    root.update(cx, |root, cx| root.start_bio_edit(window, cx));
                })
        })
        .child(bio_content(text, group.clone(), editor, window, cx));

    if editor.editable && !editing {
        box_ = Hover::new(box_id)
            .border(theme::RULE.opacity(0.3), theme::PRIMARY)
            .apply(box_, window, cx);
    }

    div()
        .id(ElementId::Name("profile-BIO-row".into()))
        .group(group)
        .flex()
        .w_full()
        .items_stretch()
        .gap(px(SECTION_GAP))
        .child(label_frame(
            ElementId::Name("profile-BIO-spine".into()),
            "BIO",
        ))
        .child(box_)
}

/// Builds a labelled row: a vertical spine of letters on the left, content on
/// the right.
///
/// The spine stacks the label's characters, matching the framed sections in the
/// Leptos profile modal.
///
/// Rows that draw their own bordered lines — the passkey block — pass `false`,
/// so the outer box sits flush against them instead of adding a second margin.
fn section_inner(
    label: &'static str,
    bordered: bool,
    content: impl IntoElement,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let (px_x, px_y) = if bordered { (12.0, 10.0) } else { (0.0, 0.0) };
    let box_id = ElementId::Name(format!("profile-{label}-box").into());

    let mut box_ = div()
        .id(box_id.clone())
        .flex()
        .flex_1()
        .min_w(px(0.0))
        .px(px(px_x))
        .py(px(px_y))
        .text_size(px(DETAIL_SIZE))
        .text_color(theme::SECONDARY)
        .child(content);
    if bordered {
        box_ = box_.border_1().border_color(theme::RULE.opacity(0.3));
        box_ = Hover::new(box_id)
            .border(theme::RULE.opacity(0.3), theme::PRIMARY)
            .apply(box_, window, cx);
    }

    div()
        .id(ElementId::Name(format!("profile-{label}-row").into()))
        .flex()
        .w_full()
        .items_stretch()
        .gap(px(SECTION_GAP))
        .child(label_frame(
            ElementId::Name(format!("profile-{label}-spine").into()),
            label,
        ))
        .child(box_)
}

/// The labelled spine: the light surface, its black corner glyphs, and the
/// vertical letters.
///
/// The background sits on this wrapper rather than on the letters, because the
/// frame paints its content after its glyphs: an opaque spine would cover them.
fn label_frame(id: ElementId, label: &'static str) -> Div {
    div().flex().w(px(SPINE_WIDTH)).bg(theme::SECONDARY).child(
        CornerFrame::new(id)
            .black()
            .fill()
            .inset(SPINE_INSET)
            .content(label_spine(label)),
    )
}

/// The vertical spine of letters that labels a section.
fn label_spine(label: &'static str) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .w_full()
        .h_full()
        .py(px(8.0))
        .text_size(px(11.0))
        .font_weight(FontWeight::BOLD)
        .text_color(theme::BLACK)
        .children(
            label
                .chars()
                .map(|ch| div().font_family("Lilex").child(ch.to_string())),
        )
}

/// The bio body: the display text with its hover pencil, or the inline editor.
///
/// The display keeps the pencil overlay on the section's hover group, since a
/// hover hitbox on this element would only cover the text. Editing swaps the
/// text for a wrapping textarea with a character counter and plain Save/Cancel
/// actions; Enter and Escape work without being advertised.
fn bio_content(
    text: &str,
    group: SharedString,
    editor: BioEditor<'_>,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    match editor.input {
        Some(input) => bio_edit(input, window, cx),
        None => bio_text(text, group, editor.editable),
    }
}

/// The read-only bio: the text or a placeholder, with the hover pencil.
fn bio_text(text: &str, group: SharedString, editable: bool) -> Div {
    let (label, color) = if text.is_empty() {
        let placeholder = if editable { "Add a bio" } else { "No bio yet" };
        (placeholder, theme::TERTIARY)
    } else {
        (text, theme::SECONDARY)
    };

    div()
        .relative()
        .w_full()
        .min_w(px(0.0))
        .text_size(px(13.0))
        .text_color(color)
        .whitespace_normal()
        .child(
            div()
                .w_full()
                .min_w(px(0.0))
                .whitespace_normal()
                .when(editable, |text| {
                    text.group_hover(group.clone(), |style| style.opacity(HOVER_VEIL))
                })
                .child(label.to_owned()),
        )
        .when(editable, |content| {
            content.child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .opacity(0.0)
                    .group_hover(group, |style| style.opacity(1.0))
                    .child(pencil().size(px(20.0)).text_color(theme::PRIMARY)),
            )
        })
}

/// The inline bio editor: a wrapping textarea, a character counter, and plain
/// Save/Cancel actions.
fn bio_edit(input: &Entity<TextareaState>, window: &mut Window, cx: &mut App) -> Div {
    let count = input.read(cx).value().chars().count();
    let counter_color = if bio_at_limit(input, cx) {
        theme::ERROR
    } else {
        theme::TERTIARY
    };

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(8.0))
        .text_size(px(13.0))
        .text_color(theme::SECONDARY)
        .child(div().w_full().min_w(px(0.0)).child(Textarea::new(input)))
        .child(
            div()
                .w_full()
                .flex()
                .items_center()
                .justify_between()
                .text_size(px(11.0))
                .child(
                    div()
                        .text_color(counter_color)
                        .child(format!("({count}/{})", shared::validation::MAX_BIO_LENGTH)),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(12.0))
                        .child(text_action(
                            "profile-bio-cancel",
                            "Cancel",
                            theme::TERTIARY,
                            theme::ERROR,
                            RootView::cancel_bio_edit,
                            window,
                            cx,
                        ))
                        .child(text_action(
                            "profile-bio-save",
                            "Save",
                            theme::PRIMARY,
                            theme::SUCCESS,
                            RootView::save_bio,
                            window,
                            cx,
                        )),
                ),
        )
}

/// Whether the bio in `input` has used all the characters the backend allows.
fn bio_at_limit(input: &Entity<TextareaState>, cx: &App) -> bool {
    input.read(cx).value().chars().count() >= shared::validation::MAX_BIO_LENGTH
}

/// A plain text action in an inline editor.
pub(crate) fn text_action(
    id: &'static str,
    label: &'static str,
    color: Rgba,
    hover_color: Rgba,
    action: fn(&mut RootView, &mut Context<RootView>),
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let action_el = div()
        .id(id)
        .cursor(CursorStyle::PointingHand)
        .text_size(px(11.0))
        .text_color(color)
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            let Some(Some(root)) = window.root::<RootView>() else {
                return;
            };
            root.update(cx, action);
        })
        .child(label);

    Hover::new(id)
        .text(color, hover_color)
        .apply(action_el, window, cx)
}

/// The OAuth provider pair, laid out as two equal columns.
///
/// Only the signed-in account's own profile shows it, since the backend only
/// reports the caller's linked providers.
fn link_content(linked: &[String], window: &mut Window, cx: &mut App) -> Div {
    div()
        .flex()
        .w_full()
        .gap(px(8.0))
        .children([Provider::GitHub, Provider::Google].map(|provider| {
            link_tile(
                provider,
                linked.iter().any(|id| id == provider.wire()),
                window,
                cx,
            )
        }))
}

/// One provider tile: its mark and connection state, plus a hover overlay
/// naming the action. Clicking connects an unlinked provider or unlinks a
/// linked one.
fn link_tile(
    provider: Provider,
    connected: bool,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let group: SharedString = format!("profile-link-group-{}", provider.wire()).into();
    let (hover_color, action_icon) = if connected {
        (theme::ERROR, minus())
    } else {
        (theme::SUCCESS, plus())
    };
    let label = if connected {
        format!("{} connected", provider_label(provider))
    } else {
        format!("Connect {}", provider_label(provider))
    };
    let link_id = ElementId::Name(format!("profile-link-{}", provider.wire()).into());

    let link = div()
        .id(link_id.clone())
        .group(group.clone())
        .relative()
        .flex()
        .flex_1()
        .items_center()
        .justify_center()
        .gap(px(8.0))
        .py(px(18.0))
        .border_1()
        .border_color(theme::RULE.opacity(0.3))
        .text_size(px(12.0))
        .font_weight(FontWeight::BOLD)
        .text_color(theme::SECONDARY)
        .cursor(CursorStyle::PointingHand)
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            let Some(Some(root)) = window.root::<RootView>() else {
                return;
            };
            root.update(cx, |_, cx| {
                if connected {
                    RootView::unlink_provider(provider, cx);
                } else {
                    RootView::start_provider_link(provider, cx);
                }
            });
        });
    let link = Hover::new(link_id)
        .border(theme::RULE.opacity(0.3), theme::PRIMARY)
        .apply(link, window, cx);

    link.child(
        provider_mark(provider)
            .size(px(16.0))
            .text_color(theme::SECONDARY),
    )
    .child(label)
    .child(
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(hover_color)
            .opacity(0.0)
            .group_hover(group, |style| style.opacity(1.0))
            .child(action_icon.size(px(20.0)).text_color(theme::BLACK)),
    )
}

/// The provider's brand mark.
fn provider_mark(provider: Provider) -> Icon {
    match provider {
        Provider::GitHub => github_mark(),
        Provider::Google => google_mark(),
    }
}

/// The provider's display name.
fn provider_label(provider: Provider) -> &'static str {
    match provider {
        Provider::GitHub => "GitHub",
        Provider::Google => "Google",
    }
}

/// The passkey block: one bordered row per credential, then the add action.
///
/// The rows come from the store, so removing one reloads the list rather than
/// mutating what is already on screen. Adding opens an inline name field
/// prefilled with the derived device label.
fn passkey_content(
    passkeys: &[crate::data::passkey_api::PasskeyInfo],
    name_edit: Option<&Entity<InputState>>,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let add = match name_edit {
        Some(input) => passkey_name_row(input, window, cx),
        None => add_passkey_button(passkeys.is_empty(), window, cx),
    };

    div()
        .flex()
        .flex_col()
        .w_full()
        .h_full()
        .gap(px(8.0))
        .children(
            passkeys
                .iter()
                .map(|passkey| passkey_row(passkey, window, cx)),
        )
        .child(add)
}

/// The add action. `expanded` fills the label height when no rows exist yet.
fn add_passkey_button(expanded: bool, window: &mut Window, cx: &mut App) -> Stateful<Div> {
    let button = div()
        .id("profile-add-passkey")
        .flex()
        .w_full()
        .items_center()
        .when(expanded, |add| add.h_full().justify_center())
        .gap(px(8.0))
        .px(px(12.0))
        .py(px(10.0))
        .border_1()
        .border_color(theme::SECONDARY)
        .text_size(px(12.0))
        .font_weight(FontWeight::BOLD)
        .cursor(CursorStyle::PointingHand)
        .on_click(|_, window, cx| {
            cx.stop_propagation();
            let Some(Some(root)) = window.root::<RootView>() else {
                return;
            };
            root.update(cx, |root, cx| root.start_passkey_name(window, cx));
        })
        .child(passkey().size(px(DETAIL_ICON)).text_color(theme::SECONDARY))
        .child("Add passkey");

    Hover::new("profile-add-passkey")
        .border(theme::SECONDARY, theme::PRIMARY)
        .apply(button, window, cx)
}

/// The inline name field shown while a new passkey is being named.
fn passkey_name_row(
    input: &Entity<InputState>,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    div()
        .id("profile-passkey-name")
        .flex()
        .w_full()
        .items_center()
        .gap(px(8.0))
        .px(px(12.0))
        .py(px(10.0))
        .border_1()
        .border_color(theme::PRIMARY)
        .text_size(px(12.0))
        .child(div().flex_1().min_w(px(0.0)).child(Input::new(input)))
        .child(text_action(
            "profile-passkey-cancel",
            "Cancel",
            theme::TERTIARY,
            theme::ERROR,
            RootView::cancel_passkey_name,
            window,
            cx,
        ))
        .child(text_action(
            "profile-passkey-create",
            "Create",
            theme::PRIMARY,
            theme::SUCCESS,
            RootView::confirm_add_passkey,
            window,
            cx,
        ))
}

/// One registered passkey: its name and creation date, with a delete action.
///
/// The whole row is the target: hovering anywhere inside the border lights the
/// border in the error colour and centres the trashcan over the row, mirroring
/// the bio's pencil overlay. Clicking the row removes the credential.
fn passkey_row(
    passkey: &crate::data::passkey_api::PasskeyInfo,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let passkey_id = passkey.id.clone();
    let created = format_time_full(parse_rfc3339(&passkey.created_at));
    let last_used = passkey.last_used_at.as_deref().map_or_else(
        || "never used".to_owned(),
        |stamp| format_time_full(parse_rfc3339(stamp)),
    );
    let group: SharedString = format!("passkey-row-group-{passkey_id}").into();
    let row_id = ElementId::Name(format!("passkey-row-{passkey_id}").into());

    let row = div()
        .id(row_id.clone())
        .group(group.clone())
        .relative()
        .flex()
        .flex_col()
        .w_full()
        .gap(px(6.0))
        .px(px(12.0))
        .py(px(10.0))
        .border_1()
        .border_color(theme::RULE.opacity(0.3))
        .cursor(CursorStyle::PointingHand)
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            let Some(Some(root)) = window.root::<RootView>() else {
                return;
            };
            let passkey_id = passkey_id.clone();
            root.update(cx, |root, cx| root.remove_passkey(passkey_id, cx));
        })
        .child(
            div()
                .group_hover(group.clone(), |style| style.opacity(HOVER_VEIL))
                .child(format!("{} ({created})", passkey.name)),
        )
        .child(
            div()
                .w_full()
                .text_size(px(11.0))
                .text_color(theme::TERTIARY)
                .group_hover(group.clone(), |style| style.opacity(HOVER_VEIL))
                .child(format!("Last used {last_used}")),
        )
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .opacity(0.0)
                .group_hover(group, |style| style.opacity(1.0))
                .child(trash().size(px(20.0)).text_color(theme::ERROR)),
        );

    Hover::new(row_id)
        .border(theme::RULE.opacity(0.3), theme::ERROR)
        .apply(row, window, cx)
}

/// One line of secondary detail, led by an icon.
fn detail_line(icon: impl IntoElement, text: String) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.0))
        .text_size(px(DETAIL_SIZE))
        .text_color(theme::SECONDARY)
        .child(icon)
        .child(text)
}

/// The role pill drawn beside the display name.
fn role_badge(role: Role) -> Div {
    let label = match role {
        Role::Creator => "creator",
        Role::Admin => "admin",
    };
    div()
        .px(px(6.0))
        .py(px(1.0))
        .border_1()
        .border_color(theme::RULE.opacity(0.3))
        .text_size(px(10.0))
        .text_color(theme::TERTIARY)
        .child(label)
}
