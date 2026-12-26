//! What the settings window shows, as a tree of pages, sections and rows, and what the user does
//! in it. Each platform renders each kind of row with its own controls, so a new setting needs no
//! platform code.

use std::borrow::Cow;
use std::fmt;

use crate::key::{Key, Press};
use crate::localization::UiLanguage;

/// Names a control of the settings window. A control keeps its id from one render to the next,
/// and the platform gives the id back with each input of the control. Two buttons can share an id
/// when they do the same thing, such as the buttons of a model that shows in two lists.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ControlId(Cow<'static, str>);

impl ControlId {
    /// Names a control `name`.
    #[must_use]
    pub const fn new(name: &'static str) -> Self {
        Self(Cow::Borrowed(name))
    }

    /// The name of the control.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<String> for ControlId {
    fn from(name: String) -> Self {
        Self(Cow::Owned(name))
    }
}

/// Everything that the settings window shows. The default view has no pages.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SettingsView {
    /// The pages, in the order of the navigation. The first page shows when the window opens.
    pub pages: Vec<Page>,
    /// The language of the texts.
    pub language: UiLanguage,
}

/// One page of the settings window, top to bottom.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    /// The title, in sentence case.
    pub title: String,
    /// The picture that stands for the page in the navigation.
    pub icon: PageIcon,
    /// The sections, top to bottom.
    pub sections: Vec<Section>,
}

impl Page {
    /// Puts `section` above the other sections of the page.
    #[must_use]
    pub(crate) fn with_first_section(mut self, section: Section) -> Self {
        self.sections.insert(0, section);
        self
    }

    /// Puts `section` below the other sections of the page.
    #[must_use]
    pub(crate) fn with_last_section(mut self, section: Section) -> Self {
        self.sections.push(section);
        self
    }
}

/// The picture that stands for a page in the navigation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PageIcon {
    /// A gear, for settings.
    Gear,
    /// Letters of two scripts, for the languages that the user writes.
    Languages,
    /// A cube, for things that the user downloads.
    Cube,
    /// A text cursor, for the suggestions at the caret where the user types.
    TextCursor,
    /// Text in a viewfinder, for text that TypeAlike reads on the screen.
    TextViewfinder,
    /// A person and text, for the facts about the user that suggestions use.
    PersonText,
    /// A clock with an arrow around it, for the earlier writing of the user.
    ClockArrow,
    /// A grid of apps, for the apps and the websites where suggestions show.
    AppGrid,
    /// A light bulb, for the energy that TypeAlike uses.
    Lightbulb,
    /// A raised hand, for the permissions that the OS gives TypeAlike.
    Hand,
    /// The letter i in a circle, for the version of TypeAlike and its licenses.
    Info,
}

/// The picture before the label of a setting, such as the icon at the leading edge of a card of
/// the Settings app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowIcon {
    /// A power button, for what happens when the computer starts.
    Power,
    /// A clipboard, for the text that the user copies.
    Clipboard,
    /// A lightning bolt, for work that TypeAlike does early, so that it is faster later.
    LightningBolt,
    /// A stopwatch, for when the text of a suggestion shows.
    Stopwatch,
    /// A warning sign, for typos.
    WarningSign,
    /// A spelling check, for the fixes of typos.
    SpellCheck,
    /// A ruler, for a length.
    Ruler,
    /// A stop button, for where a suggestion stops.
    StopButton,
    /// A robot, for a model that writes text.
    Robot,
    /// A chip, for the hardware that runs a model.
    Chip,
    /// A person, for the name of the user.
    Person,
    /// A note, for the notes of the user.
    Note,
    /// A monitor, for the text on the screen.
    Monitor,
    /// A person in a circle, for the access of TypeAlike to the text fields of other apps.
    Accessibility,
    /// A clock with an arrow around it, for the earlier writing of the user.
    ClockArrow,
    /// A floppy disk, for what TypeAlike saves.
    FloppyDisk,
    /// Two letters, for the choice of words.
    Letters,
    /// A pencil, for the text that the user writes.
    Pencil,
    /// A moon, for a time when the user does not type or click.
    Moon,
    /// A battery, for the energy saver of the computer.
    Battery,
    /// A game controller, for games.
    Game,
    /// Four corners that point out, for full screen.
    FullScreen,
    /// A magnifying glass, for a search.
    MagnifyingGlass,
    /// A globe, for the language of the UI.
    Globe,
    /// Two speech bubbles, for the messages that the user answers.
    ChatBubbles,
    /// Two arrows in a circle, for the new versions of TypeAlike.
    CircleArrows,
    /// A closed lock, for the private windows of a web browser.
    Lock,
    /// Two windows, one behind the other, for the window of the app that the user used before.
    TwoWindows,
    /// A command prompt, for terminals.
    CommandPrompt,
}

/// Rows that belong together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    /// Text above the rows, in sentence case. It can hold text that the user typed.
    pub heading: Option<String>,
    /// A button before the heading that goes back to the section that this one came from.
    pub back: Option<Button>,
    /// The rows, top to bottom.
    pub rows: Vec<Row>,
    /// A line of help below the rows.
    pub footer: Option<String>,
}

impl Section {
    /// A section of `rows` with no heading.
    pub(crate) fn new(rows: Vec<Row>) -> Self {
        Self {
            heading: None,
            back: None,
            rows,
            footer: None,
        }
    }
}

/// One row of a section.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    /// A setting that is on or off.
    Switch(Switch),
    /// A setting that is on or off for one app.
    AppSwitch(AppSwitch),
    /// A setting that is on or off for one website.
    SiteSwitch(SiteSwitch),
    /// A setting that takes one value of a list.
    Picker(Picker),
    /// A setting that takes one value of a list for one app.
    AppPicker(AppPicker),
    /// Text of several lines that the user writes.
    TextArea(TextArea),
    /// A line of text that the user writes.
    TextLine(TextLine),
    /// A line of text that the user submits.
    TextField(TextField),
    /// A line of status.
    Note(Note),
    /// Text that a model wrote.
    Output(Output),
    /// One thing of a list, such as a model or a file.
    Item(Item),
    /// A permission of the OS, and whether TypeAlike has it.
    Permission(PermissionRow),
    /// The rows of the section are on their way. The text tells what happens.
    Loading(String),
    /// The section has no rows to show, and this tells why.
    Message(Message),
    /// A quiet button that looks like a link, with no card, for an option that most users do not
    /// need.
    Link(Button),
}

impl Row {
    /// The id of the control that the row holds, if it holds one.
    #[must_use]
    pub fn id(&self) -> Option<&ControlId> {
        match self {
            Self::Switch(switch) => Some(&switch.id),
            Self::AppSwitch(switch) => Some(&switch.id),
            Self::SiteSwitch(switch) => Some(&switch.id),
            Self::Picker(picker) => Some(&picker.id),
            Self::AppPicker(picker) => Some(&picker.id),
            Self::TextArea(text_area) => Some(&text_area.id),
            Self::TextLine(text_line) => Some(&text_line.id),
            Self::TextField(text_field) => Some(&text_field.id),
            Self::Link(button) => Some(&button.id),
            Self::Note(_)
            | Self::Output(_)
            | Self::Item(_)
            | Self::Permission(_)
            | Self::Loading(_)
            | Self::Message(_) => None,
        }
    }
}

/// A switch that turns a setting on and off.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Switch {
    /// The switch. Turning it gives [`SettingsInput::Toggled`].
    pub id: ControlId,
    /// The picture before the label.
    pub icon: RowIcon,
    /// Text before the switch, in sentence case.
    pub label: String,
    /// A sentence below the label about what the setting changes.
    pub description: String,
    /// Whether the switch shows on.
    pub is_on: bool,
    /// The status of the setting, or a hint, below the description.
    pub note: Option<Note>,
}

/// A switch that turns a setting on and off for one app, after the icon of the app and a label,
/// with an optional button after the switch that opens the page of the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppSwitch {
    /// The switch. Turning it gives [`SettingsInput::Toggled`].
    pub id: ControlId,
    /// The id of the app, from which the platform finds the app and its icon on macOS.
    pub app_id: String,
    /// The full path of the program of the app, from which the platform loads its icon on
    /// Windows.
    pub app_path: Option<String>,
    /// The text after the icon: the name of the app as the user knows it in a list of apps, or
    /// the setting of the app on the page of the app.
    pub label: String,
    /// The name that a screen reader says for the switch.
    pub switch_name: String,
    /// Whether the switch shows on.
    pub is_on: bool,
    /// Whether the user can turn the switch. A switch that the user cannot turn shows dimmed.
    pub is_enabled: bool,
    /// A button after the switch that opens the page of the app. Each platform shows it as a
    /// chevron, and its label is the name that a screen reader says and the tooltip.
    pub open: Option<Button>,
}

/// A switch that turns a setting on and off for one website, after a globe and the host of the
/// website.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteSwitch {
    /// The switch. Turning it gives [`SettingsInput::Toggled`].
    pub id: ControlId,
    /// The host of the website, for example "mail.example.com", which each platform shows as it
    /// is.
    pub host: String,
    /// The name that a screen reader says for the switch.
    pub switch_name: String,
    /// Whether the switch shows on.
    pub is_on: bool,
}

/// A menu that picks the value of a setting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picker {
    /// The menu. Picking an entry gives [`SettingsInput::Picked`].
    pub id: ControlId,
    /// The picture before the label.
    pub icon: RowIcon,
    /// Text before the menu, in sentence case.
    pub label: String,
    /// A sentence below the label about what the setting changes. It is empty when there is none.
    pub description: String,
    /// Menu entries, top to bottom. Never empty.
    pub choices: Vec<String>,
    /// What the text of the entries is.
    pub choice_text: ChoiceText,
    /// Index of the entry the menu shows.
    pub selected: usize,
    /// Whether the user can open the menu.
    pub is_enabled: bool,
    /// The status of the setting, or a hint, below the description.
    pub note: Option<Note>,
}

/// A menu that picks the value of a setting for one app, after the icon of the app and a label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppPicker {
    /// The menu. Picking an entry gives [`SettingsInput::Picked`].
    pub id: ControlId,
    /// The id of the app, from which the platform finds the app and its icon on macOS.
    pub app_id: String,
    /// The full path of the program of the app, from which the platform loads its icon on
    /// Windows.
    pub app_path: Option<String>,
    /// The text after the icon, which also names the menu for a screen reader.
    pub label: String,
    /// Menu entries, top to bottom, as labels in sentence case, which each platform shows in its
    /// own case. Never empty.
    pub choices: Vec<String>,
    /// Index of the entry the menu shows.
    pub selected: usize,
    /// Whether the user can open the menu. A menu that the user cannot open shows dimmed.
    pub is_enabled: bool,
}

/// What the text of the entries of a menu is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChoiceText {
    /// Labels in sentence case, which each platform shows in its own case.
    Label,
    /// Names, such as the names of models, which each platform shows as they are.
    Name,
}

/// A field that edits text of several lines.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextArea {
    /// The field. Each change of its text gives [`SettingsInput::Edited`].
    pub id: ControlId,
    /// The picture before the label.
    pub icon: RowIcon,
    /// Text before the field, in sentence case.
    pub label: String,
    /// A sentence below the label about what the text changes.
    pub description: String,
    /// The text in the field. Change the field only when it shows other text, so that the caret
    /// and the undo history of the user stay. Never change a field that the user edits, because
    /// a view can come after newer keys.
    pub text: String,
    /// A button below the field, such as one that resets the text.
    pub button: Option<Button>,
}

/// A field that edits one line of text, after its label and its description.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextLine {
    /// The field. Each change of its text gives [`SettingsInput::Edited`].
    pub id: ControlId,
    /// The picture before the label.
    pub icon: RowIcon,
    /// Text before the field, in sentence case.
    pub label: String,
    /// A sentence below the label about what the text changes.
    pub description: String,
    /// The text in the field. Change the field only when it shows other text, so that the caret
    /// and the undo history of the user stay. Never change a field that the user edits, because
    /// a view can come after newer keys.
    pub text: String,
}

/// A field that edits one line of text, and a button that submits the text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextField {
    /// The field. The return key in the field and a click of its button give
    /// [`SettingsInput::Submitted`].
    pub id: ControlId,
    /// The picture before the label.
    pub icon: RowIcon,
    /// Text above the field, in sentence case.
    pub label: String,
    /// The hint that the field shows while it is empty.
    pub placeholder: String,
    /// What the button does, in sentence case.
    pub submit_label: String,
    /// Whether the button and the return key submit the text.
    pub is_submit_enabled: bool,
}

/// Text that a model wrote, and facts about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Output {
    /// The text.
    pub text: String,
    /// Facts about the text, such as how long the model took.
    pub detail: String,
}

/// One thing of a list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    /// Main text.
    pub title: String,
    /// Secondary text below the title. It is empty when there is none.
    pub subtitle: String,
    /// Short facts at the trailing edge, such as the file size. It is empty when there are none.
    pub detail: String,
    /// What the user can do with the thing.
    pub accessory: Accessory,
}

/// The control at the trailing edge of an item, which tells what the user can do with it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Accessory {
    /// A button that does something with the thing, such as a check for a newer version.
    Action(Button),
    /// The thing can be downloaded.
    Download(Button),
    /// The item leads to a list of its own, such as the files of a repository.
    Open(Button),
    /// The thing downloads.
    Downloading {
        /// How much of the thing arrived.
        progress: Permille,
        /// Stops the download.
        cancel: Button,
    },
    /// The download stops.
    Canceling,
    /// The thing is downloaded.
    Installed {
        /// Deletes the thing.
        delete: Button,
    },
    /// The download failed. The subtitle of the item tells why.
    Failed {
        /// Starts the download again.
        retry: Button,
    },
    /// The item cannot be used. The subtitle of the item tells why.
    Unavailable,
}

/// A permission of the OS, after its label and the reason that TypeAlike needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermissionRow {
    /// The picture before the label.
    pub icon: RowIcon,
    /// The name of the permission, as the settings of the OS name it.
    pub label: String,
    /// A sentence below the label about what TypeAlike does with the permission.
    pub description: String,
    /// Whether TypeAlike has the permission, at the trailing edge.
    pub access: Access,
}

/// Whether TypeAlike has a permission of the OS.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Access {
    /// TypeAlike has the permission. The text tells it, next to a check mark.
    Granted(String),
    /// TypeAlike does not have the permission. The button asks the user for it.
    Missing(Button),
}

/// How far a download got, in thousandths of the file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Permille(pub u16);

impl Permille {
    /// The whole file.
    pub const FULL: Self = Self(1000);
}

/// Why a section has no rows to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    /// The explanation.
    pub text: String,
    /// A button that helps, such as one that tries again.
    pub button: Option<Button>,
}

/// A push button.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Button {
    /// The button. A click gives [`SettingsInput::Pressed`].
    pub id: ControlId,
    /// What the button does, in sentence case.
    pub label: String,
    /// Whether the user can click the button.
    pub is_enabled: bool,
}

/// How a note reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoteTone {
    /// Plain information.
    Plain,
    /// Work is in progress.
    Busy,
    /// A setting makes something worse.
    Warning,
    /// Something failed.
    Error,
}

/// A short line of status text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// The text.
    pub text: String,
    /// How the text reads.
    pub tone: NoteTone,
}

/// Something that the user did with a control of the settings window.
#[derive(Clone, PartialEq, Eq)]
pub enum SettingsInput {
    /// Turned a switch on or off.
    Toggled {
        /// The switch.
        id: ControlId,
        /// Whether the switch is on now.
        is_on: bool,
    },
    /// Picked an entry of a menu.
    Picked {
        /// The menu.
        id: ControlId,
        /// The index of the entry in the last render.
        index: usize,
    },
    /// Changed the text of a field.
    Edited {
        /// The field.
        id: ControlId,
        /// The text in the field now.
        text: String,
    },
    /// Submitted the text of a field.
    Submitted {
        /// The field.
        id: ControlId,
        /// The text in the field.
        text: String,
    },
    /// Clicked a button.
    Pressed(ControlId),
    /// Pressed a key in a field that takes each key, such as the practice of Tab.
    KeyPressed {
        /// The field.
        id: ControlId,
        /// The key.
        key: Key,
        /// Whether the user pressed the key or holds it.
        press: Press,
    },
}

impl fmt::Debug for SettingsInput {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Toggled { id, is_on } => formatter
                .debug_struct("Toggled")
                .field("id", id)
                .field("is_on", is_on)
                .finish(),
            Self::Picked { id, index } => formatter
                .debug_struct("Picked")
                .field("id", id)
                .field("index", index)
                .finish(),
            Self::Edited { id, text } => formatter
                .debug_struct("Edited")
                .field("id", id)
                .field("chars", &text.chars().count())
                .finish(),
            Self::Submitted { id, text } => formatter
                .debug_struct("Submitted")
                .field("id", id)
                .field("chars", &text.chars().count())
                .finish(),
            Self::Pressed(id) => formatter.debug_tuple("Pressed").field(id).finish(),
            Self::KeyPressed { id, key, press } => formatter
                .debug_struct("KeyPressed")
                .field("id", id)
                .field("key", &key_name(*key))
                .field("press", press)
                .finish(),
        }
    }
}

/// The name of `key`, which hides the character that the key types.
fn key_name(key: Key) -> String {
    match key {
        Key::Char(_) => "Char".to_owned(),
        other => format!("{other:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_of_an_edit_hides_the_text() {
        let input = SettingsInput::Edited {
            id: ControlId::new("system-prompt"),
            text: "Formal".to_owned(),
        };

        let debug = format!("{input:?}");

        assert_eq!(debug, r#"Edited { id: ControlId("system-prompt"), chars: 6 }"#);
    }

    #[test]
    fn debug_of_a_pressed_key_hides_its_character() {
        let input = SettingsInput::KeyPressed {
            id: ControlId::new("setup-practice"),
            key: Key::Char('x'),
            press: Press::First,
        };

        let debug = format!("{input:?}");

        assert_eq!(
            debug,
            r#"KeyPressed { id: ControlId("setup-practice"), key: "Char", press: First }"#
        );
    }
}
