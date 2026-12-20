//! Pure Rust virtualized list state model for the Win32 GUI prototype.

/// Total number of synthetic items in the prototype list.
pub const ITEM_COUNT: usize = 10_000;

/// Navigation actions supported by the virtualized list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavAction {
    Up,
    Down,
    Home,
    End,
    PageUp { page_rows: usize },
    PageDown { page_rows: usize },
}

/// Formats item `index` (0-based) as `"Item 00001"` through `"Item 10000"`.
#[must_use]
pub fn item_name(index: usize) -> String {
    format!("Item {:05}", index + 1)
}

/// Computes the next selection index given `current`, `len`, and `action`.
#[must_use]
pub fn move_selection(current: usize, len: usize, action: NavAction) -> usize {
    if len == 0 {
        return 0;
    }
    let last = len - 1;
    let cur = current.min(last);
    match action {
        NavAction::Up => cur.saturating_sub(1),
        NavAction::Down => (cur + 1).min(last),
        NavAction::Home => 0,
        NavAction::End => last,
        NavAction::PageUp { page_rows } => cur.saturating_sub(page_rows.max(1)),
        NavAction::PageDown { page_rows } => (cur + page_rows.max(1)).min(last),
    }
}

/// Finds the first item index whose name starts with `ch` (case-insensitive).
#[must_use]
pub fn find_type_ahead(len: usize, ch: char) -> Option<usize> {
    let needle = ch.to_ascii_lowercase();
    (0..len).find(|&i| {
        item_name(i)
            .chars()
            .next()
            .is_some_and(|c| c.to_ascii_lowercase() == needle)
    })
}

/// Adjusts `scroll_top` (first visible item index) so `selected` remains visible
/// within `visible_rows`.
#[must_use]
pub fn ensure_visible(selected: usize, scroll_top: usize, visible_rows: usize) -> usize {
    let rows = visible_rows.max(1);
    if selected < scroll_top {
        selected
    } else if selected >= scroll_top + rows {
        selected + 1 - rows
    } else {
        scroll_top
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn item_name_generates_expected_range() {
        assert_eq!(item_name(0), "Item 00001");
        assert_eq!(item_name(41), "Item 00042");
        assert_eq!(item_name(9_999), "Item 10000");

        let all: Vec<String> = (0..ITEM_COUNT).map(item_name).collect();
        assert_eq!(all.len(), 10_000);
        assert_eq!(all.first().map(String::as_str), Some("Item 00001"));
        assert_eq!(all.last().map(String::as_str), Some("Item 10000"));
        assert!(all.iter().all(|s| s.starts_with("Item ") && s.len() == 10));
    }

    #[test]
    fn selection_movement_respects_bounds() {
        let len = 10_000;
        assert_eq!(move_selection(0, len, NavAction::Up), 0);
        assert_eq!(move_selection(0, len, NavAction::Down), 1);
        assert_eq!(move_selection(9_999, len, NavAction::Down), 9_999);
        assert_eq!(move_selection(500, len, NavAction::Home), 0);
        assert_eq!(move_selection(500, len, NavAction::End), 9_999);
        assert_eq!(
            move_selection(10, len, NavAction::PageUp { page_rows: 25 }),
            0
        );
        assert_eq!(
            move_selection(50, len, NavAction::PageUp { page_rows: 25 }),
            25
        );
        assert_eq!(
            move_selection(9_990, len, NavAction::PageDown { page_rows: 25 }),
            9_999
        );
        assert_eq!(ensure_visible(30, 0, 20), 11);
        assert_eq!(ensure_visible(5, 10, 20), 5);
        assert_eq!(find_type_ahead(len, 'i'), Some(0));
        assert_eq!(find_type_ahead(len, 'z'), None);
    }
}
