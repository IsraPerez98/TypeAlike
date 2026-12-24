//! Reads the tree of a window for an app that builds the text of its fields only after an assistive
//! app reads that tree. Word shows its document as an empty layout area until then. Also searches
//! the tree below the focused element for a password field, and the tree of a focused window for
//! the text field that has the focus.

use std::collections::VecDeque;
use std::iter;
use std::time::{Duration, Instant};

use objc2_application_services::AXUIElement;
use objc2_core_foundation::{CFRetained, Type};

use crate::accessibility::{
    FOCUSED_ATTRIBUTE, ROLE_ATTRIBUTE, SUBROLE_ATTRIBUTE, children, copy_bool, copy_string,
    is_password_field, selected_range,
};

/// The most elements that one walk reads. Word builds the text of a document after a walk of about
/// 120 elements.
const MAX_WALKED_ELEMENTS: usize = 200;
/// The deepest level below the root whose elements a walk or a search reads. Word needs 6 levels.
const MAX_WALK_DEPTH: usize = 8;
/// The longest time of one walk on the main thread, for an app that answers slowly.
const MAX_WALK_TIME: Duration = Duration::from_millis(100);
/// The most elements that one search for a field reads. The search runs in the event tap at each
/// key, and a sign-in dialog holds far fewer elements.
const MAX_SEARCHED_ELEMENTS: usize = 64;
/// The longest time of one search for a field, which delays the key. The first search of a small
/// window of an app took up to 16 ms.
const MAX_SEARCH_TIME: Duration = Duration::from_millis(20);
/// The roles of the fields that take typed text.
const TEXT_FIELD_ROLES: [&str; 3] = ["AXTextArea", "AXTextField", "AXComboBox"];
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

/// Whether `root` or an element below it is a password field ([`is_password_field`]), as in the
/// window of a sign-in dialog. A search that stops at a limit ([`searched_elements`]) finds no
/// password field.
pub(super) fn holds_password_field(root: &AXUIElement) -> bool {
    searched_elements(root).any(|element| {
        is_password_field(copy_string(&element, ROLE_ATTRIBUTE).as_deref(), || {
            copy_string(&element, SUBROLE_ATTRIBUTE)
        })
    })
}

/// The text field below `window` that has the focus ([`is_focused_text_field`]), for an app that
/// reports its window as the focused element. A search that stops at a limit
/// ([`searched_elements`]) finds no field.
pub(super) fn focused_text_field(window: &AXUIElement) -> Option<CFRetained<AXUIElement>> {
    searched_elements(window).find(|element| {
        is_focused_text_field(
            copy_string(element, ROLE_ATTRIBUTE).as_deref(),
            || copy_bool(element, FOCUSED_ATTRIBUTE) == Some(true),
            || selected_range(element).is_some(),
        )
    })
}

/// Whether an element with `role` is a text field that has the focus (`has_focus`) and gives a text
/// range (`has_text_range`). The reads run only for a role of [`TEXT_FIELD_ROLES`]. A window also
/// says that it has the focus.
fn is_focused_text_field(
    role: Option<&str>,
    has_focus: impl FnOnce() -> bool,
    has_text_range: impl FnOnce() -> bool,
) -> bool {
    role.is_some_and(|role| TEXT_FIELD_ROLES.contains(&role)) && has_focus() && has_text_range()
}

/// The elements that a search for a field reads: `root` and the elements below it, at most
/// [`MAX_SEARCHED_ELEMENTS`] elements for at most [`MAX_SEARCH_TIME`], without the elements in a
/// popover.
fn searched_elements(root: &AXUIElement) -> impl Iterator<Item = CFRetained<AXUIElement>> {
    let started = Instant::now();
    walk_breadth_first(
        root.retain(),
        MAX_SEARCHED_ELEMENTS,
        move || started.elapsed() > MAX_SEARCH_TIME,
        children_outside_popovers,
    )
}

/// The children of `element`, or none when `element` is a popover.
fn children_outside_popovers(element: &CFRetained<AXUIElement>) -> Vec<CFRetained<AXUIElement>> {
    if copy_string(element, ROLE_ATTRIBUTE).as_deref() == Some(POPOVER_ROLE) {
        return Vec::new();
    }
    children(element)
}

/// The elements of a tree breadth first from `root`, at most `max_elements`. It gets the children
/// of each element above [`MAX_WALK_DEPTH`] from `children` when it gives the element. It ends
/// when `is_out_of_time` is true.
fn walk_breadth_first<T>(
    root: T,
    max_elements: usize,
    is_out_of_time: impl Fn() -> bool,
    mut children: impl FnMut(&T) -> Vec<T>,
) -> impl Iterator<Item = T> {
    let mut pending = VecDeque::from([(root, 0)]);
    iter::from_fn(move || {
        if is_out_of_time() {
            return None;
        }
        let (element, depth) = pending.pop_front()?;
        if depth < MAX_WALK_DEPTH {
            pending.extend(children(&element).into_iter().map(|child| (child, depth + 1)));
        }
        Some(element)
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

    #[test]
    fn field_with_the_focus_and_a_text_range_is_the_focused_text_field() {
        let roles = [Some("AXTextArea"), Some("AXTextField"), Some("AXComboBox")];

        let answers = roles.map(|role| is_focused_text_field(role, || true, || true));

        assert_eq!(answers, [true; 3]);
    }

    #[test]
    fn field_without_the_focus_or_without_a_text_range_is_not_the_focused_text_field() {
        let fields = [(false, true), (true, false)];

        let answers = fields.map(|(has_focus, has_text_range)| {
            is_focused_text_field(Some("AXTextArea"), || has_focus, || has_text_range)
        });

        assert_eq!(answers, [false; 2]);
    }

    #[test]
    fn window_and_other_elements_with_the_focus_are_no_text_field_and_need_no_read() {
        let roles = [Some("AXWindow"), Some("AXOutline"), Some("AXButton"), None];

        let answers = roles.map(|role| {
            is_focused_text_field(
                role,
                || unreachable!("no read of the focus"),
                || unreachable!("no read of the range"),
            )
        });

        assert_eq!(answers, [false; 4]);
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
