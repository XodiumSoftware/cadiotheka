//! Pagination controls for the project grid.
//!
//! The page list is a pure function so it can be tested without a window; the
//! bar that draws it is [`pagination_bar`].

use std::{collections::BTreeSet, rc::Rc};

use gpui::{
    AnyElement, App, BoxShadow, CursorStyle, Div, ElementId, FontWeight, InteractiveElement,
    IntoElement, ParentElement, Pixels, StatefulInteractiveElement, Styled, Window, div, hsla, px,
};

use crate::components::ui::icons::navigation::{chevron_left, chevron_right};
use crate::hover::Hover;
use crate::theme;

/// Number of page buttons shown on each side of the current page.
const DEFAULT_SIBLING_COUNT: usize = 1;

/// Height of the page buttons.
const BUTTON_HEIGHT: f32 = 30.0;

/// Smallest width of a page button, so single and double digits line up.
const BUTTON_MIN_WIDTH: f32 = 32.0;

/// Horizontal padding inside a page button.
const BUTTON_PADDING_X: f32 = 8.0;

/// Distance between the two groups of page buttons.
const BUTTON_GAP: f32 = 4.0;

/// Font size of the page numbers and chevrons.
const BUTTON_SIZE: f32 = 12.0;

/// Size of the chevron glyphs at each end of the bar.
const CHEVRON_SIZE: f32 = 14.0;

/// Distance between the grid and the pagination bar.
const BAR_TOP_MARGIN: f32 = 32.0;

/// Width of the shadow under each page button.
const SHADOW: f32 = 3.0;

/// Called with the zero-based page index a button selects.
pub(crate) type PageHandler = Rc<dyn Fn(usize, &mut Window, &mut App)>;

/// Builds the clickable pagination bar.
///
/// The bar hides itself when there is at most one page, matching the Leptos
/// grid, so an empty or single-page listing needs no separate check.
pub(crate) fn pagination_bar(
    page: usize,
    total_pages: usize,
    on_page: &PageHandler,
    window: &mut Window,
    cx: &mut App,
) -> Option<impl IntoElement> {
    if total_pages <= 1 {
        return None;
    }

    let current = page.min(total_pages.saturating_sub(1));
    let items = pagination_pages(current, total_pages, DEFAULT_SIBLING_COUNT);
    let bar_id: ElementId = "project-pagination".into();

    let previous = if current == 0 {
        page_button(
            ElementId::NamedChild(bar_id.clone().into(), "previous".into()),
            chevron_left().size(px(CHEVRON_SIZE)).into_any_element(),
            false,
            true,
            window,
            cx,
        )
        .into_any_element()
    } else {
        let on_page = on_page.clone();
        let target = current.saturating_sub(1);
        page_button(
            ElementId::NamedChild(bar_id.clone().into(), "previous".into()),
            chevron_left().size(px(CHEVRON_SIZE)).into_any_element(),
            false,
            false,
            window,
            cx,
        )
        .on_click(move |_, window, cx| on_page(target, window, cx))
        .into_any_element()
    };

    let next = if current + 1 >= total_pages {
        page_button(
            ElementId::NamedChild(bar_id.clone().into(), "next".into()),
            chevron_right().size(px(CHEVRON_SIZE)).into_any_element(),
            false,
            true,
            window,
            cx,
        )
        .into_any_element()
    } else {
        let on_page = on_page.clone();
        let target = (current + 1).min(total_pages.saturating_sub(1));
        page_button(
            ElementId::NamedChild(bar_id.clone().into(), "next".into()),
            chevron_right().size(px(CHEVRON_SIZE)).into_any_element(),
            false,
            false,
            window,
            cx,
        )
        .on_click(move |_, window, cx| on_page(target, window, cx))
        .into_any_element()
    };

    let numbers: Vec<AnyElement> = items
        .iter()
        .map(|item| match *item {
            PageItem::Page(index) => {
                let selected = index == current;
                let label = (index + 1).to_string();
                let button = page_button(
                    ElementId::NamedChild(bar_id.clone().into(), format!("page-{index}").into()),
                    text(label),
                    selected,
                    false,
                    window,
                    cx,
                );

                if selected {
                    button.into_any_element()
                } else {
                    let on_page = on_page.clone();
                    button
                        .on_click(move |_, window, cx| on_page(index, window, cx))
                        .into_any_element()
                }
            }
            PageItem::Ellipsis(index) => page_button(
                ElementId::NamedChild(bar_id.clone().into(), format!("gap-{index}").into()),
                text("...".to_owned()),
                false,
                true,
                window,
                cx,
            )
            .into_any_element(),
        })
        .collect();

    Some(
        div()
            .w_full()
            .flex()
            .justify_center()
            .pt(px(BAR_TOP_MARGIN))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(BUTTON_GAP))
                    .child(previous)
                    .children(numbers)
                    .child(next),
            ),
    )
}

/// Draws one page button.
///
/// A button that is not interactive binds no click handler at the call site.
/// `selected` fills it with the highlight colour and `disabled` dims it,
/// which are the two reasons a button stops being clickable here.
fn page_button(
    id: ElementId,
    content: AnyElement,
    selected: bool,
    disabled: bool,
    window: &mut Window,
    cx: &mut App,
) -> gpui::Stateful<Div> {
    let (border, background, text_color, shadow) = if selected {
        (theme::PRIMARY, theme::PRIMARY, theme::BASE, Pixels::ZERO)
    } else if disabled {
        (theme::RULE, theme::BASE, theme::TERTIARY, Pixels::ZERO)
    } else {
        (theme::RULE, theme::BASE, theme::SECONDARY, px(SHADOW))
    };

    let hover_id = id.clone();
    let mut button = div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(BUTTON_HEIGHT))
        .min_w(px(BUTTON_MIN_WIDTH))
        .px(px(BUTTON_PADDING_X))
        .rounded_none()
        .border_1()
        .border_color(border)
        .bg(background)
        .text_color(text_color)
        .text_size(px(BUTTON_SIZE))
        .font_weight(FontWeight::SEMIBOLD)
        .shadow(vec![BoxShadow::new(
            shadow,
            shadow,
            hsla(0.0, 0.0, 0.0, 0.8),
        )])
        .child(content);

    if !selected && !disabled {
        button = button
            .cursor(CursorStyle::PointingHand)
            .focusable()
            .tab_stop(true)
            .focus_visible(|style| style.border_color(theme::SECONDARY));
        button = Hover::new(hover_id)
            .border(theme::RULE, theme::PRIMARY)
            .text(theme::SECONDARY, theme::PRIMARY)
            .apply(button, window, cx);
    }

    button
}

/// A page number as text, without its own colour so the button decides it.
fn text(label: String) -> AnyElement {
    div().child(label).into_any_element()
}

/// A single page number or an ellipsis gap in a pagination bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PageItem {
    /// A clickable page index, zero-based.
    Page(usize),
    /// A truncation gap.
    ///
    /// Carries the index of the page it precedes, so each gap has a stable and
    /// unique key when the list is rendered.
    Ellipsis(usize),
}

/// Builds the ordered list of page numbers and ellipsis markers to display.
///
/// The first and last pages are always shown, with a window of neighbours
/// around `current`. A single-page gap collapses into the page itself rather
/// than printing an ellipsis for one hidden number.
fn pagination_pages(current: usize, total: usize, sibling_count: usize) -> Vec<PageItem> {
    if total == 0 {
        return Vec::new();
    }

    let window_size = (sibling_count * 2 + 1).min(total);
    let start = if current + sibling_count >= total {
        total.saturating_sub(window_size)
    } else {
        current.saturating_sub(sibling_count)
    };
    let end = (start + window_size - 1).min(total - 1);

    let mut pages = BTreeSet::new();
    pages.insert(0);
    pages.insert(total - 1);
    for page in start..=end {
        pages.insert(page);
    }

    let mut items = Vec::new();
    let mut last: Option<usize> = None;
    for page in pages {
        if let Some(prev) = last
            && page > prev + 1
        {
            if page == prev + 2 {
                items.push(PageItem::Page(prev + 1));
            } else {
                items.push(PageItem::Ellipsis(page));
            }
        }
        items.push(PageItem::Page(page));
        last = Some(page);
    }
    items
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page_numbers(items: &[PageItem]) -> Vec<usize> {
        items
            .iter()
            .filter_map(|item| match item {
                PageItem::Page(n) => Some(*n),
                PageItem::Ellipsis(_) => None,
            })
            .collect()
    }

    fn ellipsis_count(items: &[PageItem]) -> usize {
        items
            .iter()
            .filter(|item| matches!(item, PageItem::Ellipsis(_)))
            .count()
    }

    #[test]
    fn empty_pagination_when_total_is_zero() {
        assert_eq!(pagination_pages(0, 0, 1), Vec::<PageItem>::new());
    }

    #[test]
    fn single_page_has_no_ellipsis() {
        let items = pagination_pages(0, 1, DEFAULT_SIBLING_COUNT);
        assert_eq!(page_numbers(&items), vec![0]);
        assert_eq!(ellipsis_count(&items), 0);
    }

    #[test]
    fn all_pages_visible_when_total_is_small() {
        let items = pagination_pages(1, 5, DEFAULT_SIBLING_COUNT);
        assert_eq!(page_numbers(&items), vec![0, 1, 2, 3, 4]);
        assert_eq!(ellipsis_count(&items), 0);
    }

    #[test]
    fn first_page_shows_head_and_truncated_tail() {
        let items = pagination_pages(0, 20, DEFAULT_SIBLING_COUNT);
        assert_eq!(page_numbers(&items), vec![0, 1, 2, 19]);
        assert_eq!(ellipsis_count(&items), 1);
    }

    #[test]
    fn middle_page_shows_both_ellipsis_gaps() {
        let items = pagination_pages(9, 20, DEFAULT_SIBLING_COUNT);
        assert_eq!(page_numbers(&items), vec![0, 8, 9, 10, 19]);
        assert_eq!(ellipsis_count(&items), 2);
    }

    #[test]
    fn last_page_shows_truncated_head() {
        let items = pagination_pages(19, 20, DEFAULT_SIBLING_COUNT);
        assert_eq!(page_numbers(&items), vec![0, 17, 18, 19]);
        assert_eq!(ellipsis_count(&items), 1);
    }

    #[test]
    fn ellipsis_items_carry_unique_keys() {
        let items = pagination_pages(9, 20, DEFAULT_SIBLING_COUNT);
        let keys: Vec<usize> = items
            .iter()
            .filter_map(|item| match item {
                PageItem::Ellipsis(n) => Some(*n),
                PageItem::Page(_) => None,
            })
            .collect();
        let unique: BTreeSet<_> = keys.iter().collect();
        assert_eq!(unique.len(), keys.len());
        assert!(keys.len() >= 2);
    }

    #[test]
    fn larger_sibling_window_includes_more_neighbors() {
        let items = pagination_pages(9, 20, 2);
        assert_eq!(page_numbers(&items), vec![0, 7, 8, 9, 10, 11, 19]);
        assert_eq!(ellipsis_count(&items), 2);
    }
}
