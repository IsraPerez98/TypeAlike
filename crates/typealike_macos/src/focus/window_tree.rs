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
    FOCUSED_ATTRIBUTE, ROLE_ATTRIBUTE, SUBROLE_ATTRIBUTE, WINDOW_ROLE, children, copy_bool, copy_string,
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
pub(super) const MAX_SEARCH_TIME: Duration = Duration::from_millis(20);
/// The longest time of one search for a field in a read of the screen, which delays no key. The
/// read gives no pixels when its search runs out of time.
pub(super) const MAX_READ_SEARCH_TIME: Duration = Duration::from_millis(100);
/// The roles of the fields that take typed text.
const TEXT_FIELD_ROLES: [&str; 3] = ["AXTextArea", "AXTextField", "AXComboBox"];
/// The subrole of a normal window, which is no dialog and no panel.
const STANDARD_WINDOW_SUBROLE: &str = "AXStandardWindow";
/// A popover can close when an assistive app reads its tree, as the event popover of Calendar does.
const POPOVER_ROLE: &str = "AXPopover";

/// An element of an accessibility tree, as the walks read it. Each call is a query to the app.
pub(super) trait TreeElement: Clone + PartialEq {
    fn role(&self) -> Option<String>;
    fn subrole(&self) -> Option<String>;
    /// Whether the element says that it has the focus.
    fn has_focus(&self) -> bool;
    fn has_text_range(&self) -> bool;
    fn children(&self) -> Vec<Self>;
}

impl TreeElement for CFRetained<AXUIElement> {
    fn role(&self) -> Option<String> {
        copy_string(self, ROLE_ATTRIBUTE)
    }

    fn subrole(&self) -> Option<String> {
        copy_string(self, SUBROLE_ATTRIBUTE)
    }

    fn has_focus(&self) -> bool {
        copy_bool(self, FOCUSED_ATTRIBUTE) == Some(true)
    }

    fn has_text_range(&self) -> bool {
        selected_range(self).is_some()
    }

    fn children(&self) -> Vec<Self> {
        children(self)
    }
}

/// The element that has the focus of an app: the element that the app reports, or the text field
/// that has the focus below the window that the app reports ([`FocusedElement::find`]).
#[derive(Debug, Clone)]
pub(super) struct FocusedElement<T = CFRetained<AXUIElement>> {
    pub(super) element: T,
    /// The element that the app reports as focused.
    reported: T,
    /// Whether a password field is below `element`, when the search of the window told it.
    has_password_field_below: Option<bool>,
    /// The search of the window, when the app reports a window.
    #[cfg(feature = "suggestion-log")]
    pub(super) window_search: Option<WindowSearchFacts>,
}

/// What the search of a focused window gave, for the suggestion log.
#[cfg(feature = "suggestion-log")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct WindowSearchFacts {
    pub(crate) outcome: WindowSearchOutcome,
    /// The elements that the search read, at most [`MAX_SEARCHED_ELEMENTS`].
    pub(crate) read_elements: usize,
}

/// How the search of a focused window ended.
#[cfg(feature = "suggestion-log")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WindowSearchOutcome {
    /// It found the text field that has the focus.
    FieldFound,
    /// It found a password field, and no text field that has the focus.
    PasswordField,
    /// It read the window, or as many elements as it reads, and found none of the two.
    NoField,
    /// It ran out of time before it found one of the two.
    OutOfTime,
}

#[cfg(feature = "suggestion-log")]
impl WindowSearchOutcome {
    fn of<T>(search: &WindowSearch<T>) -> Self {
        match search {
            WindowSearch::Focused(_) => Self::FieldFound,
            WindowSearch::NotFocused { has_password_field } => match has_password_field {
                Some(true) => Self::PasswordField,
                Some(false) => Self::NoField,
                None => Self::OutOfTime,
            },
        }
    }
}

impl<T: TreeElement> FocusedElement<T> {
    /// The element `reported` itself, without a search.
    pub(super) fn reported(reported: T) -> Self {
        Self {
            element: reported.clone(),
            reported,
            has_password_field_below: None,
            #[cfg(feature = "suggestion-log")]
            window_search: None,
        }
    }

    /// The text field that has the focus below `reported` when `reported` is a window, else
    /// `reported`. One search of the window also tells whether it holds a password field. It takes at
    /// most `max_time`.
    pub(super) fn find(reported: T, max_time: Duration) -> Self {
        if reported.role().as_deref() != Some(WINDOW_ROLE) {
            return Self::reported(reported);
        }
        let mut read_elements = 0;
        let search = search_window(&reported, search_clock(max_time), &mut read_elements);
        #[cfg(feature = "suggestion-log")]
        let window_search = Some(WindowSearchFacts {
            outcome: WindowSearchOutcome::of(&search),
            read_elements,
        });
        match search {
            WindowSearch::Focused(field) => Self {
                element: field,
                reported,
                has_password_field_below: None,
                #[cfg(feature = "suggestion-log")]
                window_search,
            },
            WindowSearch::NotFocused { has_password_field } => Self {
                has_password_field_below: has_password_field,
                #[cfg(feature = "suggestion-log")]
                window_search,
                ..Self::reported(reported)
            },
        }
    }

    /// Whether a password field is below the element. It searches only when the search of the
    /// window did not tell it.
    pub(super) fn holds_password_field(&self) -> bool {
        self.has_password_field_below
            .unwrap_or_else(|| holds_password_field(&self.element))
    }

    /// Whether the element is a standard window without a text range, and the search of that window
    /// found neither a text field that has the focus nor a password field. A search that ran out of
    /// time does not tell it.
    pub(super) fn is_window_without_field(&self) -> bool {
        self.has_password_field_below == Some(false)
            && self.element.subrole().as_deref() == Some(STANDARD_WINDOW_SUBROLE)
            && !self.element.has_text_range()
    }

    /// The element for a look at the caret in a later event, in which the app reports
    /// `reported_now`, without a search. `None` when the app reports another element, or when the
    /// found field does not have the focus any more.
    pub(super) fn element_for_look(&self, reported_now: &T) -> Option<&T> {
        let is_same_report = *reported_now == self.reported;
        let is_still_focused = is_same_report && (self.element == self.reported || self.element.has_focus());
        is_still_focused.then_some(&self.element)
    }
}

/// What a search of a focused window found.
#[derive(Debug, PartialEq, Eq)]
enum WindowSearch<T> {
    /// The text field that has the focus ([`Visited::is_focused_text_field`]).
    Focused(T),
    /// No text field has the focus.
    NotFocused {
        /// Whether a password field is in the window. `None` when the search ran out of time
        /// before it found one.
        has_password_field: Option<bool>,
    },
}

/// An element that a walk read, with its role.
struct Visited<T> {
    element: T,
    role: Option<String>,
}

impl<T: TreeElement> Visited<T> {
    fn is_password_field(&self) -> bool {
        is_password_field(self.role.as_deref(), || self.element.subrole())
    }

    /// Whether the element is a text field that has the focus and gives a text range. The reads of
    /// the focus and the range run only for a role of [`TEXT_FIELD_ROLES`]. A window also says that
    /// it has the focus.
    fn is_focused_text_field(&self) -> bool {
        self.role
            .as_deref()
            .is_some_and(|role| TEXT_FIELD_ROLES.contains(&role))
            && self.element.has_focus()
            && self.element.has_text_range()
    }
}

/// Reads the elements of `window` breadth first, without the elements in a popover.
pub(super) fn walk_window(window: &AXUIElement) {
    let started = Instant::now();
    let visited = walk_breadth_first(
        window.retain(),
        MAX_WALKED_ELEMENTS,
        ChildReads::OfEachElement,
        || started.elapsed() > MAX_WALK_TIME,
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
fn holds_password_field<T: TreeElement>(root: &T) -> bool {
    searched_elements(root, search_clock(MAX_SEARCH_TIME)).any(|visited| visited.is_password_field())
}

/// Searches `window`, which an app reports as the focused element, for the text field that has the
/// focus, and for a password field, in one walk until `is_out_of_time` is true. Counts the elements
/// that it reads in `read_elements`.
fn search_window<T: TreeElement>(
    window: &T,
    is_out_of_time: impl Fn() -> bool,
    read_elements: &mut usize,
) -> WindowSearch<T> {
    let mut has_password_field = false;
    for visited in searched_elements(window, &is_out_of_time) {
        *read_elements += 1;
        if visited.is_focused_text_field() {
            return WindowSearch::Focused(visited.element);
        }
        has_password_field = has_password_field || visited.is_password_field();
    }
    WindowSearch::NotFocused {
        has_password_field: (has_password_field || !is_out_of_time()).then_some(has_password_field),
    }
}

/// Tells when a search that starts now took longer than `max_time`.
fn search_clock(max_time: Duration) -> impl Fn() -> bool {
    let started = Instant::now();
    move || started.elapsed() > max_time
}

/// The elements that a search for a field reads: `root` and the elements below it, at most
/// [`MAX_SEARCHED_ELEMENTS`] elements until `is_out_of_time` is true, without the elements in a
/// popover.
fn searched_elements<T: TreeElement>(
    root: &T,
    is_out_of_time: impl Fn() -> bool,
) -> impl Iterator<Item = Visited<T>> {
    walk_breadth_first(
        root.clone(),
        MAX_SEARCHED_ELEMENTS,
        ChildReads::UntilEnoughElements,
        is_out_of_time,
    )
}

/// The elements whose children a walk reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ChildReads {
    /// Each element, also when the walk does not get to its children. Word builds its text only for
    /// these reads.
    OfEachElement,
    /// The elements until the walk knows as many elements as it reads.
    UntilEnoughElements,
}

/// The elements of a tree breadth first from `root`, at most `max_elements`, each with one read of
/// its role. It reads the children of each element above [`MAX_WALK_DEPTH`] that is no popover, as
/// `child_reads` tells, when it gives the element. It ends when `is_out_of_time` is true.
fn walk_breadth_first<T: TreeElement>(
    root: T,
    max_elements: usize,
    child_reads: ChildReads,
    is_out_of_time: impl Fn() -> bool,
) -> impl Iterator<Item = Visited<T>> {
    let mut pending = VecDeque::from([(root, 0)]);
    let mut known_elements = 1;
    iter::from_fn(move || {
        if is_out_of_time() {
            return None;
        }
        let (element, depth) = pending.pop_front()?;
        let role = element.role();
        let needs_children = child_reads == ChildReads::OfEachElement || known_elements < max_elements;
        if needs_children && depth < MAX_WALK_DEPTH && role.as_deref() != Some(POPOVER_ROLE) {
            let children = element.children();
            known_elements += children.len();
            pending.extend(children.into_iter().map(|child| (child, depth + 1)));
        }
        Some(Visited { element, role })
    })
    .take(max_elements)
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use super::*;

    /// An attribute that a walk can read of an element.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Attribute {
        Role,
        Subrole,
        Focus,
        TextRange,
        Children,
    }

    /// An element of a made-up tree, which notes each read of its attributes.
    #[derive(Debug, Clone, Default)]
    struct FakeElement {
        name: &'static str,
        role: &'static str,
        subrole: Option<&'static str>,
        has_focus: Rc<Cell<bool>>,
        has_text_range: bool,
        children: Vec<Self>,
        reads: Reads,
    }

    type Reads = Rc<RefCell<Vec<(&'static str, Attribute)>>>;

    impl PartialEq for FakeElement {
        fn eq(&self, other: &Self) -> bool {
            self.name == other.name
        }
    }

    impl FakeElement {
        fn new(name: &'static str, role: &'static str) -> Self {
            Self {
                name,
                role,
                ..Self::default()
            }
        }

        fn password_field(name: &'static str) -> Self {
            Self {
                subrole: Some("AXSecureTextField"),
                ..Self::new(name, "AXTextField")
            }
        }

        /// A text area that has the focus and gives a text range.
        fn focused_text_area(name: &'static str) -> Self {
            Self {
                has_focus: Rc::new(Cell::new(true)),
                has_text_range: true,
                ..Self::new(name, "AXTextArea")
            }
        }

        fn with(mut self, children: Vec<Self>) -> Self {
            self.children = children;
            self
        }

        /// The element as the root of a tree whose elements note their reads together.
        fn noting_reads(mut self) -> Self {
            let reads = Rc::clone(&self.reads);
            self.note_reads_in(&reads);
            self
        }

        fn note_reads_in(&mut self, reads: &Reads) {
            self.reads = Rc::clone(reads);
            for child in &mut self.children {
                child.note_reads_in(reads);
            }
        }

        fn note(&self, attribute: Attribute) {
            self.reads.borrow_mut().push((self.name, attribute));
        }

        /// The names of the elements whose `attribute` was read, in the order of the reads.
        fn elements_read(&self, attribute: Attribute) -> Vec<&'static str> {
            self.reads
                .borrow()
                .iter()
                .filter(|(_, read)| *read == attribute)
                .map(|(name, _)| *name)
                .collect()
        }
    }

    impl TreeElement for FakeElement {
        fn role(&self) -> Option<String> {
            self.note(Attribute::Role);
            Some(self.role.to_owned())
        }

        fn subrole(&self) -> Option<String> {
            self.note(Attribute::Subrole);
            self.subrole.map(str::to_owned)
        }

        fn has_focus(&self) -> bool {
            self.note(Attribute::Focus);
            self.has_focus.get()
        }

        fn has_text_range(&self) -> bool {
            self.note(Attribute::TextRange);
            self.has_text_range
        }

        fn children(&self) -> Vec<Self> {
            self.note(Attribute::Children);
            self.children.clone()
        }
    }

    /// A window with a tool bar, a panel that draws its text itself, and a `field`.
    fn window_with(field: FakeElement) -> FakeElement {
        FakeElement::new("window", "AXWindow")
            .with(vec![
                FakeElement::new("tool bar", "AXToolbar").with(vec![FakeElement::new("button", "AXButton")]),
                FakeElement::new("panel", "AXGroup").with(vec![field]),
            ])
            .noting_reads()
    }

    /// A chain of `levels` groups below a group.
    fn chain(levels: usize) -> FakeElement {
        (0..levels).fold(FakeElement::new("group", "AXGroup"), |child, _| {
            FakeElement::new("group", "AXGroup").with(vec![child])
        })
    }

    fn found_in(reported: FakeElement) -> FocusedElement<FakeElement> {
        FocusedElement::find(reported, MAX_SEARCH_TIME)
    }

    #[test]
    fn walk_reads_the_children_of_each_level_above_the_deepest_level() {
        let root = chain(MAX_WALK_DEPTH + 3).noting_reads();

        let visited = walk_breadth_first(
            root.clone(),
            MAX_WALKED_ELEMENTS,
            ChildReads::OfEachElement,
            || false,
        )
        .count();

        assert_eq!(
            (visited, root.elements_read(Attribute::Children).len()),
            (MAX_WALK_DEPTH + 1, MAX_WALK_DEPTH)
        );
    }

    #[test]
    fn walk_reads_the_elements_of_one_level_before_the_next_level() {
        let root = window_with(FakeElement::new("text", "AXStaticText"));

        walk_breadth_first(
            root.clone(),
            MAX_WALKED_ELEMENTS,
            ChildReads::OfEachElement,
            || false,
        )
        .for_each(drop);

        assert_eq!(
            root.elements_read(Attribute::Role),
            ["window", "tool bar", "panel", "button", "text"]
        );
    }

    #[test]
    fn walk_stops_after_the_most_elements() {
        let root = FakeElement::new("window", "AXWindow").with(vec![chain(0); MAX_WALKED_ELEMENTS + 50]);

        let visited =
            walk_breadth_first(root, MAX_WALKED_ELEMENTS, ChildReads::OfEachElement, || false).count();

        assert_eq!(visited, MAX_WALKED_ELEMENTS);
    }

    #[test]
    fn walk_stops_when_out_of_time() {
        let visited =
            walk_breadth_first(chain(3), MAX_WALKED_ELEMENTS, ChildReads::OfEachElement, || true).count();

        assert_eq!(visited, 0);
    }

    #[test]
    fn walk_never_reads_the_children_of_a_popover() {
        let popover =
            FakeElement::new("popover", "AXPopover").with(vec![FakeElement::password_field("password")]);
        let root = window_with(popover);

        walk_breadth_first(
            root.clone(),
            MAX_WALKED_ELEMENTS,
            ChildReads::OfEachElement,
            || false,
        )
        .for_each(drop);

        assert_eq!(
            root.elements_read(Attribute::Children),
            ["window", "tool bar", "panel", "button"]
        );
    }

    #[test]
    fn walk_of_each_element_reads_children_that_it_does_not_get_to_and_a_search_does_not() {
        let root = FakeElement::new("window", "AXWindow")
            .with(vec![chain(0); MAX_SEARCHED_ELEMENTS])
            .noting_reads();
        let child_reads = [ChildReads::OfEachElement, ChildReads::UntilEnoughElements];

        let reads = child_reads.map(|child_reads| {
            root.reads.borrow_mut().clear();
            let visited =
                walk_breadth_first(root.clone(), MAX_SEARCHED_ELEMENTS, child_reads, || false).count();
            (visited, root.elements_read(Attribute::Children).len())
        });

        assert_eq!(
            reads,
            [
                (MAX_SEARCHED_ELEMENTS, MAX_SEARCHED_ELEMENTS),
                (MAX_SEARCHED_ELEMENTS, 1)
            ]
        );
    }

    #[test]
    fn focused_text_field_and_password_field_need_one_read_of_the_role_of_each_element() {
        let window = window_with(FakeElement::new("text", "AXStaticText"));

        let focused = found_in(window.clone());
        let holds_password_field = focused.holds_password_field();

        assert_eq!(
            (
                focused.element.name,
                holds_password_field,
                window.elements_read(Attribute::Role)
            ),
            (
                "window",
                false,
                vec!["window", "window", "tool bar", "panel", "button", "text"]
            ),
            "the first read finds that the app reports a window"
        );
    }

    #[test]
    fn window_without_a_focused_text_field_tells_its_password_field() {
        let window = window_with(FakeElement::password_field("password"));

        let focused = found_in(window);

        assert_eq!(
            (focused.element.name, focused.holds_password_field()),
            ("window", true)
        );
    }

    /// A standard window as an app that draws its content gives it: only the buttons of its title.
    fn drawn_window() -> FakeElement {
        FakeElement {
            subrole: Some("AXStandardWindow"),
            ..FakeElement::new("window", "AXWindow")
        }
        .with(vec![FakeElement::new("close", "AXButton")])
    }

    #[test]
    fn standard_window_without_a_field_is_a_window_without_a_field() {
        assert!(found_in(drawn_window()).is_window_without_field());
    }

    #[test]
    fn window_with_a_field_dialog_and_element_in_a_window_are_no_window_without_a_field() {
        let dialog = FakeElement {
            subrole: Some("AXDialog"),
            ..drawn_window()
        };
        let window_with_a_text_range = FakeElement {
            has_text_range: true,
            ..drawn_window()
        };
        let elements = [
            drawn_window().with(vec![FakeElement::password_field("password")]),
            drawn_window().with(vec![FakeElement::focused_text_area("text area")]),
            dialog,
            window_with_a_text_range,
            FakeElement::new("sheet", "AXSheet"),
            FakeElement::new("group", "AXGroup"),
        ];

        let answers = elements.map(|element| found_in(element).is_window_without_field());

        assert_eq!(answers, [false; 6]);
    }

    #[test]
    fn focused_text_field_after_a_password_field_is_the_focused_element() {
        let window = FakeElement::new("window", "AXWindow")
            .with(vec![
                FakeElement::password_field("password"),
                FakeElement::focused_text_area("notes"),
            ])
            .noting_reads();

        let focused = found_in(window);

        assert_eq!(
            (focused.element.name, focused.holds_password_field()),
            ("notes", false)
        );
    }

    #[test]
    fn text_area_text_field_and_combo_box_with_the_focus_and_a_text_range_are_the_focused_element() {
        let roles = ["AXTextArea", "AXTextField", "AXComboBox"];

        let found = roles.map(|role| {
            let field = FakeElement {
                role,
                ..FakeElement::focused_text_area("field")
            };
            found_in(window_with(field)).element.name
        });

        assert_eq!(found, ["field"; 3]);
    }

    #[test]
    fn field_without_the_focus_or_without_a_text_range_is_not_the_focused_element() {
        let without_focus = FakeElement {
            has_focus: Rc::default(),
            ..FakeElement::focused_text_area("field")
        };
        let without_text_range = FakeElement {
            has_text_range: false,
            ..FakeElement::focused_text_area("field")
        };

        let found =
            [without_focus, without_text_range].map(|field| found_in(window_with(field)).element.name);

        assert_eq!(found, ["window"; 2]);
    }

    #[test]
    fn search_reads_the_focus_only_of_text_fields_and_the_subrole_only_of_an_unknown_text_field() {
        let window = window_with(FakeElement::password_field("password"));

        found_in(window.clone());

        assert_eq!(
            [Attribute::Focus, Attribute::TextRange, Attribute::Subrole]
                .map(|attribute| window.elements_read(attribute)),
            [vec!["password"], vec![], vec!["password"]]
        );
    }

    #[test]
    fn element_that_is_no_window_stays_the_focused_element_without_a_search() {
        let group = FakeElement::new("group", "AXGroup")
            .with(vec![FakeElement::focused_text_area("field")])
            .noting_reads();

        let focused = found_in(group.clone());

        assert_eq!(
            (focused.element.name, group.elements_read(Attribute::Role)),
            ("group", vec!["group"])
        );
    }

    #[test]
    fn element_without_a_search_of_its_window_searches_its_password_field() {
        let window = window_with(FakeElement::password_field("password"));

        let focused = FocusedElement::reported(window);

        assert!(focused.holds_password_field());
    }

    #[test]
    fn search_that_runs_out_of_time_does_not_tell_that_a_window_has_no_password_field() {
        let window = window_with(FakeElement::password_field("password"));
        let checks_left = Cell::new(3_usize);
        let is_out_of_time = || {
            checks_left.set(checks_left.get().saturating_sub(1));
            checks_left.get() == 0
        };

        let search = search_window(&window, is_out_of_time, &mut 0);

        assert_eq!(
            search,
            WindowSearch::NotFocused {
                has_password_field: None
            }
        );
    }

    #[test]
    fn password_field_found_before_the_search_runs_out_of_time_counts() {
        let window = window_with(FakeElement::password_field("password"));
        let checks_left = Cell::new(6_usize);
        let is_out_of_time = || {
            checks_left.set(checks_left.get().saturating_sub(1));
            checks_left.get() == 0
        };

        let search = search_window(&window, is_out_of_time, &mut 0);

        assert_eq!(
            search,
            WindowSearch::NotFocused {
                has_password_field: Some(true)
            }
        );
    }

    #[test]
    fn look_after_a_search_that_found_no_field_reads_nothing() {
        let window = window_with(FakeElement::new("text", "AXStaticText"));
        let focused = found_in(window.clone());
        window.reads.borrow_mut().clear();

        let element = focused.element_for_look(&window).map(|element| element.name);

        assert_eq!((element, window.reads.borrow().len()), (Some("window"), 0));
    }

    #[test]
    fn look_after_a_search_that_found_a_field_reads_only_whether_it_still_has_the_focus() {
        let field = FakeElement::focused_text_area("notes");
        let has_focus = Rc::clone(&field.has_focus);
        let window = window_with(field);
        let focused = found_in(window.clone());
        window.reads.borrow_mut().clear();

        let elements = [true, false].map(|is_focused| {
            has_focus.set(is_focused);
            focused.element_for_look(&window).map(|element| element.name)
        });

        assert_eq!(elements, [Some("notes"), None]);
        assert_eq!(*window.reads.borrow(), [("notes", Attribute::Focus); 2]);
    }

    #[test]
    fn look_at_another_reported_element_needs_a_new_search() {
        let focused = found_in(window_with(FakeElement::new("text", "AXStaticText")));
        let other_window = FakeElement::new("other window", "AXWindow");

        let element = focused.element_for_look(&other_window);

        assert_eq!(element, None);
    }

    #[cfg(feature = "suggestion-log")]
    #[test]
    fn search_of_a_window_tells_its_outcome_and_the_elements_that_it_read() {
        let window = |field| found_in(window_with(field)).window_search;
        let group = FakeElement::new("group", "AXGroup");
        let crowded_window = FakeElement::new("window", "AXWindow").with(vec![chain(0); 100]);

        let searches = [
            window(FakeElement::focused_text_area("notes")),
            window(FakeElement::password_field("password")),
            window(FakeElement::new("text", "AXStaticText")),
            found_in(crowded_window).window_search,
            found_in(group).window_search,
        ];

        let facts = |outcome, read_elements| {
            Some(WindowSearchFacts {
                outcome,
                read_elements,
            })
        };
        assert_eq!(
            searches,
            [
                facts(WindowSearchOutcome::FieldFound, 5),
                facts(WindowSearchOutcome::PasswordField, 5),
                facts(WindowSearchOutcome::NoField, 5),
                facts(WindowSearchOutcome::NoField, MAX_SEARCHED_ELEMENTS),
                None,
            ]
        );
    }

    #[cfg(feature = "suggestion-log")]
    #[test]
    fn search_without_an_answer_about_a_password_field_ran_out_of_time() {
        let mut read_elements = 0;

        let search = search_window(&drawn_window(), || true, &mut read_elements);

        assert_eq!(
            (WindowSearchOutcome::of(&search), read_elements),
            (WindowSearchOutcome::OutOfTime, 0)
        );
    }
}
