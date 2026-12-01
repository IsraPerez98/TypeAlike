---
version: 1
slug: "crates-typealike-core-src-setup-rs"
primary_target: "crates/typealike_core/src/setup.rs"
related_targets: ["crates/typealike_core/src/settings_window/models.rs","crates/typealike_core/src/controller.rs","crates/typealike_macos/src/settings/setup.rs","crates/typealike_macos/src/settings/setup/step.rs","crates/typealike_macos/src/settings/setup/footer.rs","crates/typealike_macos/src/settings/setup/motion.rs","crates/typealike_macos/src/settings/setup/practice.rs","crates/typealike_core/src/setup/practice.rs","crates/typealike_windows/src/settings/setup_page.rs","crates/typealike_windows/src/settings/icons.rs"]
---

# Setup window

## Scope

The setup of TypeAlike on Windows and macOS: the window that shows when TypeAlike starts for the first time and after "Reset all settings", until the user finishes it. Also the setup with only the permission step, which shows after the setup when TypeAlike lacks a permission. Core gives each step as a `SetupView`. Each platform shows it with the row renderers of the settings window.

## Mode

Guide. A first-run flow that the user goes through once.

## Audience and task

A new user, who is not technical, learns what TypeAlike does, picks what suggestions can use, gives the permission on macOS, starts the model download, and tells TypeAlike about their writing. Then the user tries TypeAlike in any app.

## Constraints

- Fixed windows: 620 x 580 pt on macOS, 720 x 720 DIPs on Windows. Each step fits without a scroll bar in each of the six languages of the UI.
- Core owns each text and each state (`.claude/rules/architecture.md`). The platforms only render and report.
- `.claude/rules/ui-text.md`, `ste100.md`, `macos-ui.md` and `windows-ui.md`. The footer of the setup is an exception to "no info at the bottom edge" of `macos-ui.md`.
- Reduce Motion on macOS and the animation effects of Windows: no intro and no part animation, the final frame at once. The practice keeps fades only.

## Direction

Native and calm, with choreographed motion. The app icon on the welcome step is the only brand element. No brand color, no gradient, no custom font. The practice field of the welcome step is the one custom control, and its effects use only the accent color.

## Decisions

Closed on 2026-11-30, from `target/setup-redesign/02-plan.md`, `03-labels.md`, `06-welcome.md` and `07-interactive-welcome.md`.

1. The owner's request for a more polished setup wins over the "no logo, calm" rules only through motion, order, the app icon and OS symbols.
2. The order is Welcome, Sources, Permission (macOS), Model, Languages (Windows), About, Suggestions, Ready. The model download starts before the long steps and runs behind them.
3. Welcome and Ready are frame pages outside the progress. The dots count only the five steps between them.
4. Four named chapters show as a small caption above the title: Privacy, Model, About you, Suggestions. A step of a chapter shows a smaller picture, so the caption costs no height.
5. The download does not block the flow. Next on the model step and Finish on Ready work while a model is on the computer or downloads.
6. The state of the download shows in one place, the middle of the footer, on each step except the model step and a Ready step that shows the model row. The failed line shows only on the steps after the model step.
7. Ready has one message for each state: ready, almost ready while the model downloads, and almost ready with the recommended model when no model is there.
8. The intro plays once per run of TypeAlike, the first time a full setup opens.
9. The intro is a sequence of 1.4 s: the icon lands from 0.7 with a small rise, the title, the sentence and the practice card rise, the last word of the start text types itself, the suggestion arrives letter by letter, and the footer fades in last. The field takes keys from the first frame. A key press or a click ends only the entrance animations, and the key then counts in the practice.
10. Each step change gets a staggered entrance of its parts, 40 ms apart.
11. The check of Ready lands like the icon of the intro, only when the model is ready. While the model downloads or is missing, Ready shows the picture of the model, and the check lands when the download ends (`SetupView::ready`).
12. A practice field replaces the demo, after the owner asked for an interactive start. It runs without a model: core knows the one suggestion of each language, and TypeAlike skips its own process.
13. No SF Symbol effects, because they need a new dependency. Core Animation does each effect, and the check of the practice draws itself with a `CAShapeLayer`.
14. Features of existing dependencies go on: `CABase` of `objc2-quartz-core` and `NSEvent` of `objc2-app-kit`, then `CAShapeLayer` and `objc2-core-graphics` of `objc2-quartz-core` and `CGPath` of `objc2-core-graphics` for the check.
15. On macOS, the symbols of one chapter share a system color. Windows keeps its Fluent color pictures.
16. Kept as is: the permission-only setup, the Accessibility gate, the restart at Welcome after a close, the defaults, the start text of the practice, the live permission status. The suggestion of the practice loses its final period, so three presses of Tab type it in each language.
17. Not done: a looping demo, a helper window beside System Settings, a button that downloads and continues in one press, a menu bar picture on Ready, a visible chapter list.
18. Welcome is a hero screen, after the owner saw no redesign in the first build (references: the first-run screens of Raycast and CleanMyMac): a 96 pt or DIP app icon, a large title, one sentence and the practice field, centered in the window, with no row card. The field is the hero.
19. The language menu leaves the content of Welcome. It is a native pop-up menu at the leading edge of the footer, where the other steps show the dots (`SetupView::language_menu`). It keeps its name for screen readers ("Display language") and changes the language at once.
20. The welcome sentence tells what TypeAlike does ("As you type in any app, TypeAlike suggests the next words."). Tab moves to the hint of the practice, which screen readers read as the help of the field.
21. Three Tab presses in each language, one word each. A held Tab types nothing, the one place where the practice is stricter than the product.
22. Letters work as in a real app: a letter of the suggestion keeps the rest of it, any other letter hides it, and Backspace brings it back. Success needs the whole suggestion.
23. Tab goes to the field only while a suggestion shows. Shift+Tab and Escape leave it, and Return presses "Start setup". The practice is never a gate.
24. The practice keeps its state across Back and Next, and starts again on a close, on "Try again" and on a change of the UI language.
25. One success moment: the key cap turns into an accent check that draws itself, the accepted words light up in a wave, the app icon and "Start setup" nod, and the hint tells the result. The idle hint plays at most twice. Windows has the same states and texts, with simpler effects.

## Open decisions

None.
