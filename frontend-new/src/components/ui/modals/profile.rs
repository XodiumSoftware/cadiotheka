//! Profile modal: another account's details.
//!
//! Initial scaffolding on the shared [`Modal`](super::super::modal::Modal)
//! shell. The account fields land with 3.8; this is opened from an author name
//! on a card.

use gpui::{
    CursorStyle, Div, ElementId, Entity, FontWeight, InteractiveElement, IntoElement, ObjectFit,
    ParentElement, RetainAllImageCache, SharedString, Stateful, StatefulInteractiveElement, Styled,
    StyledImage, div, img, px,
};

use crate::{
    app::App as RootView,
    components::ui::{
        corner_frame::{CornerFrame, Corners},
        icon::Icon,
        icons::{
            action::{pencil, trash},
            brand::{github_mark, google_mark},
            detail::{clock, mail, passkey},
        },
        kbd::Kbd,
        modal::{CloseHandler, Modal},
    },
    data::account::Role,
    format::{format_time_full, parse_rfc3339},
    theme,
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

/// Builds the profile modal, calling `on_close` when the backdrop is clicked.
///
/// `self_account` is the signed-in account, used instead of the cache whenever
/// the profile shows its owner: the public payloads omit the email, so only the
/// session copy carries it.
pub(crate) fn profile(
    shown: Option<&crate::data::account_api::PublicAccount>,
    self_account: Option<&crate::data::account::Account>,
    passkeys: &[crate::data::passkey_api::PasskeyInfo],
    image_cache: &Entity<RetainAllImageCache>,
    on_close: CloseHandler,
) -> impl IntoElement {
    let mine = self_account.filter(|account| shown.is_some_and(|public| public.id == account.id));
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
                .child(bio_section(bio))
                .child(section_inner("LINK", false, link_content()))
                .child(section_inner("PASS", false, passkey_content(passkeys))),
        )
}

/// The BIO row: a bordered box whose border and pencil react to hovering
/// anywhere in the row, not just over the text.
///
/// The row carries a hover group so the pencil overlay can light up from the
/// whole box's hover, and the pointing-hand cursor sits on the box, whose hitbox
/// covers the padding as well as the text.
fn bio_section(text: String) -> Stateful<Div> {
    let group: SharedString = "profile-BIO-section".into();

    div()
        .id(ElementId::Name("profile-BIO-row".into()))
        .group(group.clone())
        .flex()
        .w_full()
        .items_stretch()
        .gap(px(SECTION_GAP))
        .child(
            CornerFrame::new(ElementId::Name("profile-BIO-spine".into()))
                .corners(Corners::Square)
                .black()
                .inset(SPINE_INSET)
                .content(label_spine("BIO")),
        )
        .child(
            div()
                .id(ElementId::Name("profile-BIO-box".into()))
                .flex()
                .flex_1()
                .min_w(px(0.0))
                .px(px(12.0))
                .py(px(10.0))
                .text_size(px(DETAIL_SIZE))
                .text_color(theme::SECONDARY)
                .border_1()
                .border_color(theme::RULE.opacity(0.3))
                .cursor(CursorStyle::PointingHand)
                .hover(|style| style.border_color(theme::PRIMARY))
                .child(bio_content(text, group)),
        )
}

/// Builds a labelled row: a vertical spine of letters on the left, content on
/// the right.
///
/// The spine stacks the label's characters, matching the framed sections in the
/// Leptos profile modal.
///
/// Rows that draw their own bordered lines — the passkey block — pass `false`,
/// so the outer box sits flush against them instead of adding a second margin.
fn section_inner(label: &'static str, bordered: bool, content: impl IntoElement) -> Stateful<Div> {
    let (px_x, px_y) = if bordered { (12.0, 10.0) } else { (0.0, 0.0) };

    let mut box_ = div()
        .id(ElementId::Name(format!("profile-{label}-box").into()))
        .flex()
        .flex_1()
        .min_w(px(0.0))
        .px(px(px_x))
        .py(px(px_y))
        .text_size(px(DETAIL_SIZE))
        .text_color(theme::SECONDARY)
        .child(content);
    if bordered {
        box_ = box_
            .border_1()
            .border_color(theme::RULE.opacity(0.3))
            .hover(|style| style.border_color(theme::PRIMARY));
    }

    div()
        .id(ElementId::Name(format!("profile-{label}-row").into()))
        .flex()
        .w_full()
        .items_stretch()
        .gap(px(SECTION_GAP))
        .child(
            CornerFrame::new(ElementId::Name(format!("profile-{label}-spine").into()))
                .corners(Corners::Square)
                .black()
                .inset(SPINE_INSET)
                .content(label_spine(label)),
        )
        .child(box_)
}

/// The vertical spine of letters that labels a section.
fn label_spine(label: &'static str) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .w(px(SPINE_WIDTH))
        .h_full()
        .py(px(8.0))
        .bg(theme::SECONDARY)
        .text_size(px(11.0))
        .font_weight(FontWeight::BOLD)
        .text_color(theme::BLACK)
        .children(
            label
                .chars()
                .map(|ch| div().font_family("Lilex").child(ch.to_string())),
        )
}

/// The bio body, wrapped so long text stays inside the box.
///
/// The pencil overlay rides the section's hover group: a group covers the whole
/// padded box, whereas a hover hitbox of this element's own would only cover the
/// text.
///
/// Placeholder behaviour: clicking navigates to an empty URL. The hover
/// highlight lives on the section's border, so the text keeps its colour.
fn bio_content(text: String, group: SharedString) -> Stateful<Div> {
    div()
        .id("profile-bio")
        .relative()
        .w_full()
        .min_w(px(0.0))
        .text_size(px(13.0))
        .text_color(theme::SECONDARY)
        .whitespace_normal()
        .on_click(|_, _window, cx| {
            cx.stop_propagation();
            let Some(browser) = web_sys::window() else {
                return;
            };
            let _ = browser.location().set_href("");
        })
        .child(text)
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
                .child(pencil().size(px(20.0)).text_color(theme::PRIMARY)),
        )
}

/// The connected-provider pair, laid out as two equal columns.
///
/// Both tiles are placeholders: the links point nowhere yet and the state is
/// hardcoded rather than read from `/auth/linked-providers`.
fn link_content() -> impl IntoElement {
    div()
        .flex()
        .w_full()
        .gap(px(8.0))
        .child(provider_tile(
            "profile-link-github",
            github_mark(),
            "GitHub connected",
        ))
        .child(provider_tile(
            "profile-link-google",
            google_mark(),
            "Google connected",
        ))
}

/// One provider tile: its mark and name, centred, opening `url` on click.
fn provider_tile(id: &'static str, icon: Icon, label: &'static str) -> Stateful<Div> {
    div()
        .id(id)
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
        .hover(|style| style.border_color(theme::PRIMARY))
        .on_click(move |_, _window, cx| {
            cx.stop_propagation();
            let Some(browser) = web_sys::window() else {
                return;
            };
            let _ = browser.location().set_href("");
        })
        .child(icon.size(px(16.0)).text_color(theme::SECONDARY))
        .child(label)
}

/// The passkey block: one bordered row per credential, then the add action.
///
/// The rows come from the store, so removing one reloads the list rather than
/// mutating what is already on screen.
fn passkey_content(passkeys: &[crate::data::passkey_api::PasskeyInfo]) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .w_full()
        .gap(px(8.0))
        .children(passkeys.iter().map(passkey_row))
        .child(
            div()
                .id("profile-add-passkey")
                .flex()
                .w_full()
                .items_center()
                .gap(px(8.0))
                .px(px(12.0))
                .py(px(10.0))
                .border_1()
                .border_color(theme::SECONDARY)
                .text_size(px(12.0))
                .font_weight(FontWeight::BOLD)
                .cursor(CursorStyle::PointingHand)
                .hover(|style| style.border_color(theme::PRIMARY))
                .on_click(|_, window, cx| {
                    cx.stop_propagation();
                    let Some(Some(root)) = window.root::<RootView>() else {
                        return;
                    };
                    root.update(cx, |_, cx| crate::app::App::add_passkey(cx));
                })
                .child(passkey().size(px(DETAIL_ICON)).text_color(theme::SECONDARY))
                .child("Add passkey"),
        )
}

/// One registered passkey: its name and creation date, with a delete action.
///
/// Hovering the delete icon highlights the whole row's border, so the target
/// reads as the row rather than the small icon.
fn passkey_row(passkey: &crate::data::passkey_api::PasskeyInfo) -> Stateful<Div> {
    let passkey_id = passkey.id.clone();
    let created = format_time_full(parse_rfc3339(&passkey.created_at));
    let last_used = passkey.last_used_at.as_deref().map_or_else(
        || "never used".to_owned(),
        |stamp| format_time_full(parse_rfc3339(stamp)),
    );
    let delete_id = ElementId::Name(format!("passkey-delete-{passkey_id}").into());

    div()
        .id(ElementId::Name(format!("passkey-row-{passkey_id}").into()))
        .flex()
        .flex_col()
        .w_full()
        .gap(px(6.0))
        .px(px(12.0))
        .py(px(10.0))
        .border_1()
        .border_color(theme::RULE.opacity(0.3))
        .hover(move |style| style.border_color(theme::ERROR))
        .child(
            div()
                .flex()
                .w_full()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .h(px(DETAIL_ICON))
                        .child(format!("{} ({created})", passkey.name)),
                )
                .child(
                    div()
                        .id(delete_id)
                        .flex()
                        .items_center()
                        .justify_center()
                        .h(px(DETAIL_ICON))
                        .cursor(CursorStyle::PointingHand)
                        .on_click(move |_, window, cx| {
                            cx.stop_propagation();
                            let Some(Some(root)) = window.root::<RootView>() else {
                                return;
                            };
                            let passkey_id = passkey_id.clone();
                            root.update(cx, |root, cx| root.remove_passkey(passkey_id, cx));
                        })
                        .child(trash().size(px(DETAIL_ICON)).text_color(theme::ERROR)),
                ),
        )
        .child(
            div()
                .w_full()
                .text_size(px(11.0))
                .text_color(theme::TERTIARY)
                .child(format!("Last used {last_used}")),
        )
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
