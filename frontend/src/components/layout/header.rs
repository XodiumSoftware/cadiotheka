//! The page's opening band.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    App, Bounds, Div, Entity, Hsla, InteractiveElement, IntoElement, ParentElement, Pixels, Styled,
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
    suggestions: &[SearchSuggestion],
    account: AccountSlot<'_>,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let control = if search_open {
        search_field(
            search_input,
            search_bounds,
            suggestions,
            account.image_cache,
            window,
            cx,
        )
        .into_any_element()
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

/// Size of the avatar shown before an author suggestion, in pixels.
const SUGGESTION_AVATAR_SIZE: f32 = 16.0;

/// One row in the search suggestion menu.
///
/// Tags render as their coloured badge; authors render as a neutral badge and,
/// when `avatar` is set, a small avatar before the username. `insert` is the
/// text the row replaces the caret's fragment with.
pub(crate) struct SearchSuggestion {
    /// Label shown inside the badge.
    pub(crate) label: String,
    /// Tag colour as `0xRRGGBB`, or `None` for a neutral author badge.
    pub(crate) color: Option<u32>,
    /// Text to insert in place of the `#`/`@` fragment.
    pub(crate) insert: String,
    /// Avatar to draw before the label, for author rows.
    pub(crate) avatar: Option<Avatar>,
}

/// The avatar shown before an author suggestion.
pub(crate) struct Avatar {
    /// Remote image URL, when the account has one.
    pub(crate) url: Option<String>,
    /// Text whose first letter seeds the placeholder avatar.
    pub(crate) seed: String,
}

/// The expanded control: a text field that filters the grid as it is typed.
///
/// When `suggestions` is non-empty it renders a `#tag` completion menu below
/// the field; clicking an entry asks the root view to insert it.
fn search_field(
    input: Option<&Entity<gpui_base::input::InputState>>,
    search_bounds: &Rc<Cell<Option<Bounds<Pixels>>>>,
    suggestions: &[SearchSuggestion],
    image_cache: &Entity<gpui::RetainAllImageCache>,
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
        .children((!suggestions.is_empty()).then(|| suggestion_menu(suggestions, image_cache)))
}

/// The suggestion list, anchored under the search field.
///
/// Each row shows the value as a badge: tags in their own colour (the same
/// badge the cards use), authors in the neutral rule colour with a small
/// avatar before the username.
fn suggestion_menu(
    suggestions: &[SearchSuggestion],
    image_cache: &Entity<gpui::RetainAllImageCache>,
) -> gpui::Stateful<Div> {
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

    for suggestion in suggestions {
        let (background, foreground) = match suggestion.color {
            Some(color) => (gpui::rgb(color), tag_text_color(color)),
            None => (theme::RULE.opacity(0.12), Hsla::from(theme::SECONDARY)),
        };
        let insert = suggestion.insert.clone();

        let mut chip = div()
            .flex()
            .items_center()
            .gap(px(4.0))
            .px(px(5.0))
            .py(px(1.0))
            .border_1()
            .border_color(theme::RULE.opacity(0.3))
            .bg(background)
            .text_color(foreground)
            .text_size(px(9.0))
            .font_weight(gpui::FontWeight::BOLD)
            .whitespace_nowrap();
        if let Some(avatar) = &suggestion.avatar {
            chip = chip.child(crate::components::ui::modals::project::author_avatar(
                &avatar.seed,
                avatar.url.as_deref(),
                false,
                SUGGESTION_AVATAR_SIZE,
                image_cache,
            ));
        }
        chip = chip.child(suggestion.label.clone());

        let row = div()
            .id(gpui::ElementId::Name(suggestion.label.clone().into()))
            .flex()
            .items_center()
            .px(px(8.0))
            .py(px(4.0))
            .cursor(gpui::CursorStyle::PointingHand)
            .hover(|style| style.bg(theme::RULE.opacity(0.12)))
            .on_mouse_down(gpui::MouseButton::Left, move |_, window, cx| {
                let Some(Some(root)) = window.root::<crate::app::App>() else {
                    return;
                };
                let insert = insert.clone();
                root.update(cx, |root, cx| {
                    root.accept_search_suggestion(&insert, window, cx);
                });
                cx.stop_propagation();
            })
            .child(chip);
        menu = menu.child(row);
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
