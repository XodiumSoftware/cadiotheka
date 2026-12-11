//! The page's opening band.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, Bounds, Div, Entity, InteractiveElement, IntoElement, ParentElement, Pixels, Styled,
    Window, div, px,
};
use gpui_base::ElementExt;

use crate::components::ui::account_menu::account_menu;
use crate::components::ui::ascii_art::ascii_art;
use crate::components::ui::button::Button;
use crate::components::ui::icons::action::{search, sign_in};
use crate::components::ui::icons::brand::cadiotheka;
use crate::components::ui::kbd::Key;
use crate::components::ui::overflow_row::tag_text_color;
use crate::components::ui::tooltip::Position;

use crate::data::account::Account;
use crate::data::tag::Tag;
use crate::theme;

/// Height of the header band.
const HEADER_HEIGHT: f32 = 72.0;

/// Width of the expanded search field.
const SEARCH_WIDTH: f32 = 400.0;

/// The account-related header inputs, bundled to keep [`header`]'s signature
/// within the argument limit.
#[derive(Clone, Copy)]
pub(crate) struct AccountSlot<'a> {
    /// The signed-in account, or `None` for an anonymous visitor.
    pub(crate) account: Option<&'a Account>,
    /// Whether the signed-in account's dropdown is open.
    pub(crate) menu_open: bool,
    /// Cache backing the avatar image.
    pub(crate) image_cache: &'a Entity<gpui::RetainAllImageCache>,
}

/// The page's opening band: the brand on the left, the source link on the right.
///
/// The search control on the right is a button until `search_open` flips, at
/// which point the same spot becomes the search field, and back again.
pub(crate) fn header(
    search_open: bool,
    search_input: Option<&Entity<gpui_base::input::InputState>>,
    search_bounds: &Rc<Cell<Option<Bounds<Pixels>>>>,
    suggestions: &[Tag],
    account: AccountSlot<'_>,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let control = if search_open {
        search_field(search_input, search_bounds, suggestions, window, cx).into_any_element()
    } else {
        search_button().into_any_element()
    };

    let account_control = match account.account {
        Some(current) => account_menu(current, account.menu_open, account.image_cache, window, cx)
            .into_any_element(),
        None => login_button().into_any_element(),
    };

    div()
        .flex()
        .w_full()
        .items_center()
        .justify_between()
        .gap(px(32.0))
        .h(px(HEADER_HEIGHT))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(
                    cadiotheka()
                        .size(px(48.0))
                        .text_color(theme::PRIMARY)
                        .flex_shrink_0(),
                )
                .child(
                    ascii_art()
                        .text_size(px(10.0))
                        .line_height(px(11.5))
                        .text_color(theme::PRIMARY),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(12.0))
                .child(control)
                .child(account_control),
        )
}

/// The collapsed control: a filled search button that expands the field.
fn search_button() -> Div {
    div().child(
        Button::new("header-search")
            .icon(search().size(px(16.0)).text_color(theme::BASE))
            .tooltip("Search", Position::Bottom)
            .on_action(&[Key::ALT, Key::char('k')], |window, cx| {
                open_search_from_root(window, cx);
            })
            .on_click(|_, window, cx| open_search_from_root(window, cx)),
    )
}

/// A filled button that opens the sign-in modal.
fn login_button() -> Div {
    div().child(
        Button::new("header-login")
            .icon(sign_in().size(px(16.0)).text_color(theme::BASE))
            .tooltip("Login", Position::Bottom)
            .on_action(&[Key::ALT, Key::char('l')], |window, cx| {
                open_login_from_root(window, cx);
            })
            .on_click(|_, window, cx| open_login_from_root(window, cx)),
    )
}

/// Height of the expanded search field.
const SEARCH_HEIGHT: f32 = 30.0;

/// The expanded control: a text field that filters the grid as it is typed.
///
/// When `suggestions` is non-empty it renders a `#tag` completion menu below
/// the field; clicking an entry asks the root view to insert it.
fn search_field(
    input: Option<&Entity<gpui_base::input::InputState>>,
    search_bounds: &Rc<Cell<Option<Bounds<Pixels>>>>,
    suggestions: &[Tag],
    _window: &mut Window,
    _cx: &mut App,
) -> gpui::Stateful<Div> {
    let field = match input {
        Some(input) => gpui_base::Input::new(input),
        None => {
            return div()
                .id("header-search-field-empty")
                .w(px(SEARCH_WIDTH))
                .h(px(SEARCH_HEIGHT));
        }
    };

    let bounds_writer = search_bounds.clone();

    div()
        .id("header-search-field")
        .relative()
        .w(px(SEARCH_WIDTH))
        .h(px(SEARCH_HEIGHT))
        .flex()
        .items_center()
        .gap(px(8.0))
        .px(px(10.0))
        .border_1()
        .border_color(theme::PRIMARY)
        .bg(theme::BASE)
        .text_size(px(12.0))
        .text_color(theme::SECONDARY)
        .on_prepaint(move |bounds, _, _| bounds_writer.set(Some(bounds)))
        .child(search().size(px(16.0)).text_color(theme::PRIMARY))
        .child(div().flex_1().min_w(px(0.0)).h_full().child(field))
        .children((!suggestions.is_empty()).then(|| suggestion_menu(suggestions)))
}

/// The `#tag` completion list, anchored under the search field.
///
/// Each row shows the tag as the same coloured badge the cards use, so a
/// suggestion reads as the tag it would insert rather than raw text.
fn suggestion_menu(suggestions: &[Tag]) -> gpui::Stateful<Div> {
    let mut menu = div()
        .id("header-search-suggestions")
        .absolute()
        .top(px(SEARCH_HEIGHT + 4.0))
        .left(px(0.0))
        .w_full()
        .flex()
        .flex_col()
        .border_1()
        .border_color(theme::RULE.opacity(0.5))
        .bg(theme::BASE);

    for tag in suggestions {
        let id = tag.id.clone();
        let background = gpui::rgb(tag.color);
        let foreground = tag_text_color(tag.color);
        let chip = div()
            .px(px(5.0))
            .py(px(1.0))
            .border_1()
            .border_color(theme::RULE.opacity(0.3))
            .bg(background)
            .text_color(foreground)
            .text_size(px(9.0))
            .font_weight(gpui::FontWeight::BOLD)
            .whitespace_nowrap()
            .child(tag.label.clone());

        menu = menu.child(
            div()
                .id(gpui::ElementId::Name(id.clone().into()))
                .px(px(8.0))
                .py(px(5.0))
                .cursor(gpui::CursorStyle::PointingHand)
                .hover(|style| style.bg(theme::RULE.opacity(0.12)))
                .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                    let Some(Some(root)) = window.root::<crate::app::App>() else {
                        return;
                    };
                    let id = id.clone();
                    root.update(cx, |root, cx| root.accept_tag_suggestion(&id, window, cx));
                    cx.stop_propagation();
                })
                .child(chip),
        );
    }

    menu
}

/// Focuses the search field through the root view.
fn open_search_from_root(window: &mut Window, cx: &mut App) {
    let Some(Some(root)) = window.root::<crate::app::App>() else {
        return;
    };
    root.update(cx, |root, cx| root.open_search(window, cx));
}

/// Opens the sign-in modal through the root view.
fn open_login_from_root(window: &mut Window, cx: &mut App) {
    let Some(Some(root)) = window.root::<crate::app::App>() else {
        return;
    };
    root.update(cx, crate::app::App::open_login);
}
