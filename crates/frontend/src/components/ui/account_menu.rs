//! The signed-in account's button and dropdown menu.
//!
//! Shown in the header in place of the sign-in button once a session is loaded.
//! The button shows the account's avatar — a letter placeholder, since remote
//! avatar images are not wired yet — and toggles a dropdown with the profile,
//! the two saved filters, and sign-out. Each item routes through the root view,
//! which owns the menu's open state and closes it on selection.

use std::hash::{Hash, Hasher};

use gpui::prelude::FluentBuilder;
use gpui::{
    BoxShadow, CursorStyle, Div, ElementId, Entity, FontWeight, Hsla, InteractiveElement,
    IntoElement, ObjectFit, ParentElement, RetainAllImageCache, Stateful,
    StatefulInteractiveElement, Styled, StyledImage, deferred, div, hsla, img, px, rgb,
};

use crate::components::shortcuts;
use crate::components::ui::kbd::{Kbd, KeyCombo};
use crate::components::ui::tooltip::Position;
use crate::data::account::Account;
use crate::hover::{Hover, eased_hover_color};
use crate::theme;
use crate::utils::placeholder_letter;

/// Size of the square avatar button.
///
/// Matches a [`Button`](super::button::Button) without a label or shortcut: its
/// 20px icon row plus 8px vertical padding, so the header's search, sign-in,
/// and avatar controls share one height.
const AVATAR_SIZE: f32 = 36.0;

/// Font size of the avatar's placeholder letter.
const AVATAR_LETTER_SIZE: f32 = 15.0;

/// Width the dropdown grows to.
const MENU_WIDTH: f32 = 208.0;

/// Gap between the avatar button and the dropdown.
const MENU_GAP: f32 = 8.0;

/// Offset of the hard drop shadow shared with [`Button`](super::button::Button),
/// in pixels.
const SHADOW_OFFSET: f32 = 4.0;

/// Padding inside a menu item.
const ITEM_PADDING_X: f32 = 16.0;
const ITEM_PADDING_Y: f32 = 8.0;

/// Font size of the menu item labels.
const ITEM_TEXT_SIZE: f32 = 12.0;

/// Colours used for avatar placeholder backgrounds, chosen deterministically
/// from the username so each account keeps the same colour.
///
/// Public so the project modal's author avatars pick the same colour the
/// account menu shows for that owner.
pub(crate) const PLACEHOLDER_COLORS: [u32; 8] = [
    0x00ef_4444,
    0x00f9_7316,
    0x00ea_b308,
    0x0022_c55e,
    0x0006_b6d4,
    0x003b_82f6,
    0x00a8_55f7,
    0x00ec_4899,
];

/// One row in the dropdown: its label and the action it runs.
struct MenuItem {
    /// Text shown on the left.
    label: &'static str,
    /// Shortcut drawn as a keycap on the right, and its tokens.
    combo: KeyCombo,
    /// Whether the row is styled as a destructive action.
    danger: bool,
    /// Runs the row's action.
    action: MenuAction,
}

/// The actions a dropdown row can run.
#[derive(Clone, Copy)]
enum MenuAction {
    /// Open the signed-in account's profile.
    Profile,
    /// Open the create-project modal.
    NewProject,
    /// Filter to the account's own projects.
    MyProjects,
    /// Filter to the account's favorites.
    MyFavorites,
    /// Clear the session and reload signed out.
    Logout,
}

/// Builds the account button and, when `open`, its dropdown.
///
/// The dropdown is deferred so it paints after the grid behind it instead of
/// being clipped under the hero, which sits later in the tree. It stops the
/// page's click-away on mouse-down so selecting a row does not dismiss the menu
/// before the row's click fires. The avatar shows the account's image when it
/// has one, falling back to a letter placeholder.
///
/// Every row's shortcut is reported here rather than with the rows, so the keys
/// keep working once the menu closes.
pub(crate) fn account_menu(
    account: &Account,
    open: bool,
    image_cache: &Entity<RetainAllImageCache>,
    window: &mut gpui::Window,
    cx: &mut gpui::App,
) -> impl IntoElement {
    report_shortcuts();

    div()
        .relative()
        .child(avatar_button(account, open, image_cache, window, cx))
        .children(open.then(|| deferred(dropdown(window, cx))))
}

/// The key that toggles the account menu.
fn toggle_combo() -> KeyCombo {
    KeyCombo::from_tokens(&["alt", "m"])
}

/// Reports each row's shortcut for the frame being built.
///
/// [`shortcuts`] empties its registry every frame, so this must run on each
/// render of the menu — which is what keeps the keys live while it is shut.
fn report_shortcuts() {
    shortcuts::report(
        toggle_combo(),
        std::rc::Rc::new(|window, cx| {
            let Some(Some(root)) = window.root::<crate::app::App>() else {
                return;
            };
            root.update(cx, crate::app::App::toggle_account_menu);
        }),
    );

    for item in items() {
        let action = item.action;
        shortcuts::report(
            item.combo.clone(),
            std::rc::Rc::new(move |window, cx| run_action(action, window, cx)),
        );
    }
}

/// The avatar button that toggles the dropdown.
///
/// Shows the account's avatar image when `avatar_url` is set, otherwise a
/// hashed-colour letter placeholder, mirroring the Leptos fallback.
fn avatar_button(
    account: &Account,
    open: bool,
    image_cache: &Entity<RetainAllImageCache>,
    window: &mut gpui::Window,
    cx: &mut gpui::App,
) -> Stateful<Div> {
    /// Size of the placeholder disc inside the button, leaving room for the
    /// idle border the button gains when opened or hovered.
    const DISC: f32 = AVATAR_SIZE - 4.0;

    let body = match &account.avatar_url {
        Some(url) => img(url.clone())
            .image_cache(image_cache)
            .w(px(DISC))
            .h(px(DISC))
            .object_fit(ObjectFit::Cover)
            .into_any_element(),
        None => div()
            .w(px(DISC))
            .h(px(DISC))
            .flex()
            .items_center()
            .justify_center()
            .bg(placeholder_color(&account.username))
            .text_color(theme::BLACK)
            .text_size(px(AVATAR_LETTER_SIZE))
            .font_weight(FontWeight::BOLD)
            .child(placeholder_letter(&account.username))
            .into_any_element(),
    };

    let button = div()
        .id("account-avatar")
        .flex()
        .items_center()
        .justify_center()
        .w(px(AVATAR_SIZE))
        .h(px(AVATAR_SIZE))
        .overflow_hidden()
        .shadow(vec![BoxShadow::new(
            px(SHADOW_OFFSET),
            px(SHADOW_OFFSET),
            hsla(0.0, 0.0, 0.0, 0.8),
        )])
        .cursor(CursorStyle::PointingHand)
        .hover(Styled::border_1)
        .on_mouse_down(gpui::MouseButton::Left, |_, window, cx| {
            cx.stop_propagation();
            let Some(Some(root)) = window.root::<crate::app::App>() else {
                return;
            };
            root.update(cx, crate::app::App::toggle_account_menu);
        });

    let hovered = window.use_keyed_state(
        ElementId::NamedChild(ElementId::from("account-avatar").into(), "hovered".into()),
        cx,
        |_, _| false,
    );
    let is_hovered = *hovered.read(cx);
    let border = eased_hover_color(
        ElementId::NamedChild(ElementId::from("account-avatar").into(), "border".into()),
        is_hovered,
        gpui::transparent_black(),
        theme::PRIMARY.into(),
        window,
        cx,
    );

    let button = button
        .border_color(border)
        .when(open, |this| this.border_1().border_color(theme::PRIMARY))
        .child(body);

    crate::components::ui::tooltip::with_tooltip(
        button,
        "Profile",
        Position::Bottom,
        Some(hovered),
        cx,
    )
}

/// The dropdown rows, in display order.
fn items() -> [MenuItem; 5] {
    [
        MenuItem {
            label: "Profile",
            combo: KeyCombo::from_tokens(&["alt", "1"]),
            danger: false,
            action: MenuAction::Profile,
        },
        MenuItem {
            label: "New project",
            combo: KeyCombo::from_tokens(&["alt", "n"]),
            danger: false,
            action: MenuAction::NewProject,
        },
        MenuItem {
            label: "My projects",
            combo: KeyCombo::from_tokens(&["alt", "2"]),
            danger: false,
            action: MenuAction::MyProjects,
        },
        MenuItem {
            label: "My favorites",
            combo: KeyCombo::from_tokens(&["alt", "3"]),
            danger: false,
            action: MenuAction::MyFavorites,
        },
        MenuItem {
            label: "Log out",
            combo: KeyCombo::from_tokens(&["alt", "l"]),
            danger: true,
            action: MenuAction::Logout,
        },
    ]
}

/// The dropdown list of account actions.
///
/// The root occludes the mouse so the page behind stays inert while the menu is
/// up, including over the hint that has no handlers of its own.
fn dropdown(window: &mut gpui::Window, cx: &mut gpui::App) -> Div {
    div()
        .absolute()
        .top(px(AVATAR_SIZE + MENU_GAP))
        .right(px(0.0))
        .w(px(MENU_WIDTH))
        .flex()
        .flex_col()
        .border_2()
        .border_color(theme::SECONDARY)
        .bg(theme::BASE)
        .shadow(vec![BoxShadow::new(
            px(SHADOW_OFFSET),
            px(SHADOW_OFFSET),
            hsla(0.0, 0.0, 0.0, 0.8),
        )])
        .occlude()
        .on_mouse_down(gpui::MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .children(
            items()
                .into_iter()
                .enumerate()
                .map(|(index, item)| menu_row((index, item), window, cx)),
        )
        .child(toggle_hint())
}

/// The rule and hint under the last row, naming the menu's toggle key.
fn toggle_hint() -> Div {
    div()
        .w_full()
        .flex()
        .flex_col()
        .child(div().w_full().h(px(1.0)).bg(theme::RULE.opacity(0.3)))
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .justify_center()
                .gap(px(6.0))
                .px(px(ITEM_PADDING_X))
                .py(px(ITEM_PADDING_Y))
                .text_size(px(11.0))
                .text_color(theme::TERTIARY)
                .child("Use")
                .child(Kbd::combo(
                    ElementId::from("account-menu-toggle-combo"),
                    &toggle_combo(),
                ))
                .child("to toggle this menu"),
        )
}

/// Builds one dropdown row: label on the left, keycap on the right.
fn menu_row(
    (index, item): (usize, MenuItem),
    window: &mut gpui::Window,
    cx: &mut gpui::App,
) -> Stateful<Div> {
    let label_color = if item.danger {
        theme::ERROR
    } else {
        theme::SECONDARY
    };
    let combo_id = ElementId::NamedChild(
        ElementId::from("account-menu").into(),
        index.to_string().into(),
    );

    let row = div()
        .id(("account-menu-item", index))
        .flex()
        .w_full()
        .items_center()
        .justify_between()
        .gap(px(12.0))
        .px(px(ITEM_PADDING_X))
        .py(px(ITEM_PADDING_Y))
        .text_size(px(ITEM_TEXT_SIZE))
        .text_color(label_color)
        .cursor(CursorStyle::PointingHand)
        .on_click(move |_, window, cx| run_action(item.action, window, cx))
        .child(div().font_weight(FontWeight::BOLD).child(item.label))
        .child(Kbd::combo(combo_id, &item.combo));

    Hover::new(("account-menu-item", index))
        .background(gpui::transparent_black(), theme::RULE.opacity(0.18))
        .apply(row, window, cx)
}

/// Routes a dropdown action through the root view, which owns the menu state.
fn run_action(action: MenuAction, window: &mut gpui::Window, cx: &mut gpui::App) {
    let Some(Some(root)) = window.root::<crate::app::App>() else {
        return;
    };
    root.update(cx, |root, cx| {
        root.close_account_menu(cx);
        match action {
            MenuAction::Profile => root.open_self_profile(cx),
            MenuAction::NewProject => root.open_add_project(cx),
            MenuAction::MyProjects => root.show_my_projects(cx),
            MenuAction::MyFavorites => root.show_my_favorites(cx),
            MenuAction::Logout => root.logout(cx),
        }
    });
}

/// Picks a stable placeholder colour for `username`.
pub(crate) fn placeholder_color(username: &str) -> Hsla {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    username.hash(&mut hasher);
    let index = usize::try_from(hasher.finish() % 8).unwrap_or(0);
    rgb(PLACEHOLDER_COLORS[index]).into()
}
