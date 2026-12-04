//! Pagination controls for the project grid.

use std::collections::BTreeSet;

/// Number of page buttons shown on each side of the current page.
const DEFAULT_SIBLING_COUNT: usize = 1;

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
