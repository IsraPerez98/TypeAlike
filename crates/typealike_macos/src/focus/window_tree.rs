//! Reads the tree of a window for an app that builds the text of its fields only after an assistive
//! app reads that tree. Word shows its document as an empty layout area until then. Also searches
//! the tree below the focused element for text and for a password field.

use std::collections::VecDeque;
use std::iter;
use std::time::{Duration, Instant};

use objc2_application_services::AXUIElement;
use objc2_core_foundation::{CFRetained, Type};

use crate::accessibility::{ROLE_ATTRIBUTE, SUBROLE_ATTRIBUTE, children, copy_string, is_password_field};

/// The most elements that one walk reads. Word builds the text of a document after a walk of about
/// 120 elements.
const MAX_WALKED_ELEMENTS: usize = 200;
/// The deepest level below the root whose elements a walk or a search reads. Word needs 6 levels.
const MAX_WALK_DEPTH: usize = 8;
/// The longest time of one walk on the main thread, for an app that answers slowly.
const MAX_WALK_TIME: Duration = Duration::from_millis(100);
/// The most elements that one search for text reads. The search runs in the event tap at each
/// key, and a sign-in dialog holds far fewer elements.
const MAX_SEARCHED_ELEMENTS: usize = 64;
/// The longest time of one search for text, which delays the key. The first search of a small
/// window of an app took up to 16 ms.
const MAX_SEARCH_TIME: Duration = Duration::from_millis(20);
/// The roles of the elements that show or take text: a static text, a field, a combo box and a
/// web page.
const TEXT_ROLES: [&str; 5] = [
    "AXStaticText",
    "AXTextField",
    "AXTextArea",
    "AXComboBox",
    "AXWebArea",
];
/// A popover can close when an assistive app reads its tree, as the event popover of Calendar does.
const POPOVER_ROLE: &str = "AXPopover";

/// Reads the elements of `window` breadth first, without the elements in a popover.
pub(super) fn walk_window(window: &AXUIElement) {
    let started = Instant::now();
    let visited = walk_breadth_first(
        window.retain(),
        MAX_WALKED_ELEMENTS,
        || started.elapsed() > MAX_WALK_TIME,
        children_outside_popovers,
    )
    .count();
    tracing::debug!(
        visited,
        elapsed_ms = started.elapsed().as_millis(),
        "read the tree of the focused window"
    );
}

/// What a search of the tree below an element finds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TextBelow {
    /// A password field ([`is_password_field`]), as in the window of a sign-in dialog.
    PasswordField,
    /// An element that shows or takes text ([`TEXT_ROLES`]), and no password field before the
    /// search stopped.
    Text,
    /// No such element in the whole tree, as in a window that draws its text itself.
    NoText,
    /// No such element before a limit stopped the search.
    Unknown,
}

/// Searches `root` and the elements below it for text ([`TextBelow`]): at most
/// [`MAX_SEARCHED_ELEMENTS`] elements for at most [`MAX_SEARCH_TIME`], without the elements in a
/// popover.
pub(super) fn search_text(root: &AXUIElement) -> TextBelow {
    let started = Instant::now();
    search_breadth_first(
        root.retain(),
        || started.elapsed() > MAX_SEARCH_TIME,
        children_outside_popovers,
        |element| {
            let role = copy_string(element, ROLE_ATTRIBUTE);
            if is_password_field(role.as_deref(), || copy_string(element, SUBROLE_ATTRIBUTE)) {
                TextBelow::PasswordField
            } else if role.is_some_and(|role| TEXT_ROLES.contains(&role.as_str())) {
                TextBelow::Text
            } else {
                TextBelow::NoText
            }
        },
    )
}

/// Searches a tree breadth first from `root` ([`walk_breadth_first`], at most
/// [`MAX_SEARCHED_ELEMENTS`] elements). `text_of` tells whether each element is a password field,
/// text or neither. The search stops at the first password field. A search that gets to the
/// deepest level does not read the children there, so it does not know the whole tree.
fn search_breadth_first<T>(
    root: T,
    is_out_of_time: impl Fn() -> bool,
    children: impl FnMut(&T) -> Vec<T>,
    mut text_of: impl FnMut(&T) -> TextBelow,
) -> TextBelow {
    let mut searched = 0;
    let mut is_at_deepest_level = false;
    let mut found = TextBelow::NoText;
    for (element, level) in walk_breadth_first(root, MAX_SEARCHED_ELEMENTS, &is_out_of_time, children) {
        searched += 1;
        is_at_deepest_level |= level == MAX_WALK_DEPTH;
        match text_of(&element) {
            TextBelow::PasswordField => return TextBelow::PasswordField,
            TextBelow::Text => found = TextBelow::Text,
            TextBelow::NoText | TextBelow::Unknown => {}
        }
    }
    let is_cut = searched == MAX_SEARCHED_ELEMENTS || is_at_deepest_level || is_out_of_time();
    if found == TextBelow::NoText && is_cut {
        TextBelow::Unknown
    } else {
        found
    }
}

/// The children of `element`, or none when `element` is a popover.
fn children_outside_popovers(element: &CFRetained<AXUIElement>) -> Vec<CFRetained<AXUIElement>> {
    if copy_string(element, ROLE_ATTRIBUTE).as_deref() == Some(POPOVER_ROLE) {
        return Vec::new();
    }
    children(element)
}

/// The elements of a tree breadth first from `root`, at most `max_elements`, each with its level
/// below `root`. It gets the children of each element above [`MAX_WALK_DEPTH`] from `children`
/// when it gives the element. It ends when `is_out_of_time` is true.
fn walk_breadth_first<T>(
    root: T,
    max_elements: usize,
    is_out_of_time: impl Fn() -> bool,
    mut children: impl FnMut(&T) -> Vec<T>,
) -> impl Iterator<Item = (T, usize)> {
    let mut pending = VecDeque::from([(root, 0)]);
    iter::from_fn(move || {
        if is_out_of_time() {
            return None;
        }
        let (element, depth) = pending.pop_front()?;
        if depth < MAX_WALK_DEPTH {
            pending.extend(children(&element).into_iter().map(|child| (child, depth + 1)));
        }
        Some((element, depth))
    })
    .take(max_elements)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walk_reads_the_children_of_each_level_above_the_deepest_level() {
        let mut levels_read = Vec::new();

        let visited = walk_breadth_first(
            0,
            MAX_WALKED_ELEMENTS,
            || false,
            |&level| {
                levels_read.push(level);
                vec![level + 1]
            },
        )
        .count();

        assert_eq!(
            (visited, levels_read),
            (MAX_WALK_DEPTH + 1, (0..MAX_WALK_DEPTH).collect())
        );
    }

    #[test]
    fn walk_reads_the_elements_of_one_level_before_the_next_level() {
        let mut elements_read = Vec::new();

        walk_breadth_first(
            1,
            MAX_WALKED_ELEMENTS,
            || false,
            |&element| {
                elements_read.push(element);
                if element < 4 {
                    vec![element * 2, element * 2 + 1]
                } else {
                    Vec::new()
                }
            },
        )
        .for_each(drop);

        assert_eq!(elements_read, [1, 2, 3, 4, 5, 6, 7]);
    }

    /// The text of the elements of a tree of numbers: 7 is a password field, and each number from
    /// 3 to 6 is text.
    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "the search gives each element by reference"
    )]
    fn text_of(&element: &usize) -> TextBelow {
        match element {
            7 => TextBelow::PasswordField,
            3..=6 => TextBelow::Text,
            _ => TextBelow::NoText,
        }
    }

    /// The children of each number of a small tree: 1 holds 2 and 3, 2 holds 4, and 3 holds 5.
    #[expect(
        clippy::trivially_copy_pass_by_ref,
        reason = "the search gives each element by reference"
    )]
    fn children_of(&element: &usize) -> Vec<usize> {
        match element {
            1 => vec![2, 3],
            2 => vec![4],
            3 => vec![5],
            _ => Vec::new(),
        }
    }

    #[test]
    fn search_stops_at_a_password_field() {
        let mut searched = Vec::new();

        let found = search_breadth_first(
            1,
            || false,
            |&element| {
                searched.push(element);
                vec![element + 1, 7, element + 2]
            },
            text_of,
        );

        assert_eq!((found, searched), (TextBelow::PasswordField, vec![1, 2, 7]));
    }

    #[test]
    fn search_of_a_whole_tree_with_text_finds_text() {
        assert_eq!(
            search_breadth_first(1, || false, children_of, text_of),
            TextBelow::Text
        );
    }

    #[test]
    fn search_of_a_whole_tree_without_text_finds_no_text() {
        let found = search_breadth_first(1, || false, children_of, |_| TextBelow::NoText);

        assert_eq!(found, TextBelow::NoText);
    }

    #[test]
    fn search_that_a_limit_stops_without_text_finds_nothing_known() {
        let searches = [
            search_breadth_first(0, || false, |_| vec![0; 50], |_| TextBelow::NoText),
            search_breadth_first(1, || true, children_of, |_| TextBelow::NoText),
            search_breadth_first(0, || false, |&level| vec![level + 1], |_| TextBelow::NoText),
        ];

        assert_eq!(searches, [TextBelow::Unknown; 3]);
    }

    #[test]
    fn walk_stops_after_the_most_elements() {
        let visited = walk_breadth_first(0, MAX_WALKED_ELEMENTS, || false, |_| vec![0; 50]).count();

        assert_eq!(visited, MAX_WALKED_ELEMENTS);
    }

    #[test]
    fn walk_stops_when_out_of_time() {
        let visited = walk_breadth_first(0, MAX_WALKED_ELEMENTS, || true, |_| vec![0; 50]).count();

        assert_eq!(visited, 0);
    }
}
