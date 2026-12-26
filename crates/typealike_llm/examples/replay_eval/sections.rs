//! Makes the variants of a prompt: the whole prompt, and a copy without each section of its
//! preface.

use crate::rows::split_prompt;

const NOTES_LABEL: &str = "Notes about me:";
const PLACE_LABEL: &str = "Where I am typing:";
const PREVIOUS_APP_LABEL: &str = "The screen of the app that I used just before:";
const EARLIER_APP_LABEL: &str = "The screen of the app that I used before that:";
const EARLIER_WRITING_LABEL: &str = "My earlier writing:";
const CLIPBOARD_LABEL: &str = "Text on my clipboard:";
const BELOW_FIELD_LABEL: &str = "Below the field on my screen:";
const ABOVE_FIELD_LABEL: &str = "Above the field on my screen:";
const LAST_LINE_LABEL: &str = "The last line above the field on my screen:";
const AFTER_CARET_LABEL: &str = "The text that comes right after the part that I am typing now:";
/// The labels of the sections of the preface, in the order of the prompt, as `prompt` of
/// `typealike_core` writes them. The prompt module of core is private, so this copy must follow
/// it. Each label starts a line, and its section goes up to the next label or to the end of the
/// preface. [`EARLIER_APP_LABEL`] can start several lines, and one section holds them all.
const LABELS: [&str; 10] = [
    NOTES_LABEL,
    PLACE_LABEL,
    PREVIOUS_APP_LABEL,
    EARLIER_APP_LABEL,
    EARLIER_WRITING_LABEL,
    CLIPBOARD_LABEL,
    BELOW_FIELD_LABEL,
    ABOVE_FIELD_LABEL,
    LAST_LINE_LABEL,
    AFTER_CARET_LABEL,
];

/// A prompt that the replay scores.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Variant {
    /// The prompt of the log.
    Full,
    /// Without the screen text: the lines below and above the field and the last line above it.
    Screen,
    /// Without the screens of the other apps.
    PreviousApp,
    /// Without the earlier writing.
    Examples,
    /// Without the clipboard.
    Clipboard,
    /// Without the second copy of the last line above the field.
    LastLine,
    /// Without the text after the caret.
    AfterCaret,
}

impl Variant {
    /// The variants that remove a section, in the order of the report.
    pub const REMOVALS: [Self; 6] = [
        Self::Screen,
        Self::PreviousApp,
        Self::Examples,
        Self::Clipboard,
        Self::LastLine,
        Self::AfterCaret,
    ];

    /// Returns the name of the variant in the report and in the scores.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Screen => "screen",
            Self::PreviousApp => "previous_app",
            Self::Examples => "examples",
            Self::Clipboard => "clipboard",
            Self::LastLine => "last_line",
            Self::AfterCaret => "after_caret",
        }
    }

    /// Returns the labels of the sections that the variant removes.
    const fn removed_labels(self) -> &'static [&'static str] {
        match self {
            Self::Full => &[],
            Self::Screen => &[BELOW_FIELD_LABEL, ABOVE_FIELD_LABEL, LAST_LINE_LABEL],
            Self::PreviousApp => &[PREVIOUS_APP_LABEL, EARLIER_APP_LABEL],
            Self::Examples => &[EARLIER_WRITING_LABEL],
            Self::Clipboard => &[CLIPBOARD_LABEL],
            Self::LastLine => &[LAST_LINE_LABEL],
            Self::AfterCaret => &[AFTER_CARET_LABEL],
        }
    }
}

/// Returns the whole `prompt` and each variant that removes a section of it. A variant that
/// equals the whole prompt, because the prompt has no such section, is left out.
pub fn variants(prompt: &str) -> Vec<(Variant, String)> {
    let Some((preface, _)) = split_prompt(prompt) else {
        return vec![(Variant::Full, prompt.to_owned())];
    };
    let sections = sections(preface);
    let removals = Variant::REMOVALS.into_iter().filter_map(|variant| {
        let removed = sections
            .iter()
            .filter(|section| variant.removed_labels().contains(&section.label))
            .collect::<Vec<_>>();
        (!removed.is_empty()).then(|| {
            let mut kept = prompt.to_owned();
            for section in removed.into_iter().rev() {
                kept.replace_range(section.start..section.end, "");
            }
            (variant, kept)
        })
    });
    [(Variant::Full, prompt.to_owned())]
        .into_iter()
        .chain(removals)
        .collect()
}

/// A section of the preface: the line break before its label, up to the line break before the
/// next label or the end of the preface, in bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Section {
    label: &'static str,
    start: usize,
    end: usize,
}

/// Returns the sections of `preface` in order. Each label must start a line after the label of
/// the section before it.
fn sections(preface: &str) -> Vec<Section> {
    let mut starts = Vec::new();
    let mut searched = 0;
    for label in LABELS {
        let line_start = format!("\n{label}");
        if let Some(offset) = preface[searched..].find(&line_start) {
            starts.push((label, searched + offset));
            searched += offset + line_start.len();
        }
    }
    let ends = starts
        .iter()
        .skip(1)
        .map(|&(_, start)| start)
        .chain([preface.len()]);
    starts
        .iter()
        .zip(ends)
        .map(|(&(label, start), end)| Section { label, start, end })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: &str = "I type the text below on my computer.";
    const NOTES: &str = "\nNotes about me: “I fix boats.”\nMy name is Ines Qadir.";
    const PLACE: &str = "\nWhere I am typing: App: Chatter; Title: Dock crew";
    const PREVIOUS_APP: &str = "\nThe screen of the app that I used just before: Tidesheet\n“Slip 14: free\n”\
        \nThe screen of the app that I used before that: Gullmap\n“Wind: 12 knots\n”\
        \nThe screen of the app that I used before that: Terminal\n“3 passed\n”";
    const EXAMPLES: &str = "\nMy earlier writing:\n(today) “Boat is ready.\n”\n“See you at the slip.\n”";
    const CLIPBOARD: &str = "\nText on my clipboard: “Slip 14”";
    const BELOW: &str = "\nBelow the field on my screen:\nSend";
    const ABOVE: &str = "\nAbove the field on my screen:\nOrla: Where do I park?";
    const LAST_LINE: &str = "\nThe last line above the field on my screen:\nOrla: Where do I park?";
    const AFTER_CARET: &str = "\nThe text that comes right after the part that I am typing now: “Thanks”";
    const TYPED: &str = "\n\nThe part of my writing that I am typing now:\nPark at ";

    fn prompt(parts: &[&str]) -> String {
        [FRAME].iter().chain(parts).chain(&[TYPED]).copied().collect()
    }

    fn all_parts() -> Vec<&'static str> {
        vec![
            NOTES,
            PLACE,
            PREVIOUS_APP,
            EXAMPLES,
            CLIPBOARD,
            BELOW,
            ABOVE,
            LAST_LINE,
            AFTER_CARET,
        ]
    }

    fn without(removed: &[&str]) -> String {
        let kept = all_parts()
            .into_iter()
            .filter(|part| !removed.contains(part))
            .collect::<Vec<_>>();
        prompt(&kept)
    }

    #[test]
    fn labels_are_the_labels_of_the_prompt_of_core() {
        let core_prompt = include_str!("../../../typealike_core/src/prompt.rs");

        let has_labels = LABELS.map(|label| core_prompt.contains(&format!("\"{label}\"")));

        assert_eq!(has_labels, [true; LABELS.len()]);
    }

    #[test]
    fn each_variant_equals_the_prompt_built_without_its_sections() {
        let full = prompt(&all_parts());

        let variants = variants(&full);

        assert_eq!(
            variants,
            [
                (Variant::Full, full.clone()),
                (Variant::Screen, without(&[BELOW, ABOVE, LAST_LINE])),
                (Variant::PreviousApp, without(&[PREVIOUS_APP])),
                (Variant::Examples, without(&[EXAMPLES])),
                (Variant::Clipboard, without(&[CLIPBOARD])),
                (Variant::LastLine, without(&[LAST_LINE])),
                (Variant::AfterCaret, without(&[AFTER_CARET])),
            ]
        );
    }

    #[test]
    fn prompt_without_a_section_has_no_variant_for_it() {
        let full = prompt(&[PLACE, CLIPBOARD]);

        let variants = variants(&full);

        assert_eq!(
            variants,
            [
                (Variant::Full, full.clone()),
                (Variant::Clipboard, prompt(&[PLACE])),
            ]
        );
    }

    #[test]
    fn screen_variant_removes_the_screen_parts_that_the_prompt_has() {
        let full = prompt(&[ABOVE, LAST_LINE]);

        let variants = variants(&full);

        assert_eq!(
            variants,
            [
                (Variant::Full, full.clone()),
                (Variant::Screen, prompt(&[])),
                (Variant::LastLine, prompt(&[ABOVE])),
            ]
        );
    }

    #[test]
    fn label_inside_a_line_starts_no_section() {
        let full = prompt(&["\nText on my clipboard: “Below the field on my screen: Send”"]);

        let variants = variants(&full);

        assert_eq!(
            variants,
            [(Variant::Full, full.clone()), (Variant::Clipboard, prompt(&[]))]
        );
    }

    #[test]
    fn label_in_the_typed_text_starts_no_section() {
        let full = format!("{}\nText on my clipboard: “x”", prompt(&[]));

        let variants = variants(&full);

        assert_eq!(variants, [(Variant::Full, full.clone())]);
    }
}
