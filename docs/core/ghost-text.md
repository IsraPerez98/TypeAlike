# Ghost text and caret

When and where `typealike_core` shows the ghost text and the badge (`controller`, `GhostView`). The drawing of each platform is in `docs/windows.md` and `docs/macos.md`.

## Caret looks

- After a key, the ghost text shows only at a caret that moved, because a terminal moves its caret only after the program in it writes the text back.
- A shell that reads the caret off its thread (`CaretLook::Later`, Windows) gives each read (`CaretRead`: the caret and the frame of the focused field) to `Controller::on_caret_read`.
- A shell that reads the caret at once (`CaretLook::Now`, macOS) gives the read as its answer.
- Core compares the caret with the caret of the last look that found a caret that moved, and a caret that did not move gets only the badge.
- Some fields keep the caret at their right side while the user types. Examples are classic Notepad without word wrap, which scrolls the line sideways, and a field that aligns its text to the right.
- Thus a caret near the right side of its field counts as a caret that moved when it stayed at that place over a whole key (`RightSideCaret::Stays`). Near means at most 2 caret heights before the right side (`RIGHT_SIDE_IN_CARET_HEIGHTS`).
- The first key there still waits, because a terminal also gives the old caret at its right side until the program in it writes the key back.
- Without this rule, in classic Notepad, the ghost text showed after 2 percent of the looks at the right side, against 95 percent inside the line, because each key started the looks again. With it, 92 percent of the looks at the right side showed the ghost text.
- A focus change, a click and a screen change forget that caret (`Controller::on_context_lost`), so the first look in another field shows the ghost text also at the same place on the screen.
- A move of the focus to another window hides the ghost text and the badge at once, also without a key or a click (`Controller::on_focus_moved`). Examples are a window that closes, and an app that opens a window in front.
- A caret more than 4 caret heights outside the frame of its field counts as no caret, and core hides the ghost text and the badge.

## Timing

- The ghost text and the badge show 40 ms after a key (`CARET_SETTLE_DELAY`), at the caret that the key moved.
- Letters of the suggestion and the parts that Tab takes keep the ghost text of the last look while the caret moves. Thus the suggestion does not blink at each key.
- A ghost text right after the caret shows again after the key (`Timer::AfterKey`), with the typed text clear in its place (`GhostView::taken_part`). The app writes that text there, so the rest of the ghost text does not move.
- A ghost text below the caret or in the mirror stays as it shows, because the keys do not reach it.
- The ghost text stays only while the keys and Tab typed the exact start of the ghost text of the last look, and the line of the caret still shows a next part.
- Each other key hides the ghost text that shows at once, also a key that keeps a suggestion. Examples are a dead key, a Backspace to an earlier suggestion, a space that keeps a fix and the last part that Tab takes. The app writes such a key over the old ghost text.
- When the app draws in another font than the overlay, the clear text is not as wide as the typed text. Until the next look, the rest is then a little off its place.
- The rest also counts as shown for Tab while it waits (`docs/core/typing.md`, "Tab").
- After Enter, core also reads the field at the end of this wait, so that the suggestion for the new line does not wait for the input to settle (`docs/core/typing.md`, "Enter").
- A suggestion that comes after this wait shows at once (`GhostTiming::Now`).
- A completion does not move the caret, so it does not change this wait. A suggestion that comes during the wait shows when the wait ends.
- A completion that hides the ghost text or asks again also keeps the wait. Thus the badge still shows at the caret that the key moved, and the next suggestion does not wait 40 ms again. Examples:
  - The completion of a request that the next key replaced.
  - A completion that ends before the text that the user typed while it ran. Core asks again (`docs/core/typing.md`, "Keys while a completion runs").
  - A completion that stops for a typo in letters that the dictionary knows. Core asks again without the typo rule (`docs/core/suggestions.md`).
- While the ghost text does not show, or the ghost text of the last look stays after keys, core looks at the caret again every 20 ms, at most 20 times. Then it shows the ghost text at the caret where it is.
- A look that finds no caret and no field frame leaves at most 2 of these looks (`MAX_CHECKS_WITHOUT_CARET_OR_FIELD`). A window that draws its text itself gives neither at each look, so the looks found nothing there. The 2 looks stay, because one read that failed in a field also gives neither.
- A look that finds the caret that the keys did not move yet keeps the ghost text that stays. A look that finds the caret that the keys moved shows the rest there.
- When the user types fast, an app can show only some of the keys at a look. Thus a look after more than one key can find a caret that moved only a part of the way. Core counts the keys since the last look that found a caret that moved.
- After such a look shows the ghost text, core looks at the caret again 20 ms later. When the caret moved, the ghost text moves to it, and core looks again.
- These looks end at a caret that did not move since the look before. They count in the 20 looks after a key.
- Without them, the ghost text stays at the first caret until the next key, and the app writes the other keys over it.
- The fix of a typo of the same length does not move the caret, so the rest after it shows at once.
- After a dead key, the ghost text stays hidden until the next key (`docs/core/typing.md`, "Dead key"). One look at the caret shows the badge, and learns if the dead key moved the caret. No more looks follow.
- Some apps show the accent of a dead key as marked text, so the caret moves after the dead key (`DeadKeyAccent::Marked`). The letter after it takes the place of the accent and does not move the caret. Thus the ghost text after that letter shows at once at the same caret.
- After a dead key that did not move the caret, the next letter moves the caret, so its ghost text waits for a caret that moved.

## Scroll

- While the badge shows, a scroll (`Controller::on_scroll`) hides the ghost text and the badge, and keeps the suggestion.
- They show again at the caret 40 ms after the last scroll event (`CARET_SETTLE_DELAY`).
- The look at the caret that waits ends, because its caret can be stale.
- A scroll does not change the text, so the ghost text also shows again at a caret that did not move.
- A scroll does not end the session and starts no input settle. The next key of the session reads the screen again, and in a chat or an email app the stop of the scroll also reads it (`docs/core/prompt.md`, "Screen reads"). While a read of the screen waits because the user clicks around, a scroll starts that wait again.

## View

- Each ghost text goes to the platform with its placement (`GhostView`).
- The session keeps the whole suggestion, so each Tab shows the next parts at the new caret.

### Colors

- The ghost text after the caret has the color of the field text (`TextColor`) at the opacity `GHOST_TEXT_ALPHA` (half), as a placeholder.
- Light text (`TextColor::is_light`: more contrast with black than with white) gets the colors of a fix for a dark background.

### Mirror and card below the caret

- When the platform finds no caret, it can show the ghost text in the mirror next to the focused field.
- A field that shows its text only on the screen (`FieldTextAccess::OnlyOnScreen`), as a terminal of Ghostty or the window of Herdr, gives its mirror an anchor (`GhostView::mirror_anchor`, `MirrorAnchor`). The mirror shows below the anchor when it fits on the screen, else above it.
  - The anchor is the block cursor of the terminal when a look at the pixels of the field finds it (`MirrorAnchorKind::Cursor`). The mirror then shows below the input line, from the left edge of the cursor.
  - Else it is the bottom edge of the field (`MirrorAnchorKind::FieldBottom`). The input line of a coding agent or of a shell at the end of its output is near that edge. A mirror that does not fit below that edge shows inside the bottom of the field, so it covers the last rows of a terminal that fills the screen.
  - Other fields without a caret, as the editor of VS Code, keep the mirror next to the field.
- The cursor of the looks (`engine/cursor_anchor.rs`) is not a line of the screen text. It tells which lines are in the pane of the terminal, and it is the caret of the screen text (`docs/core/prompt.md`, "Field that hides its text" and "Pane of a terminal").
  - The OCR read of the session also looks at the cursor, in the same capture. The cursor shows on the input line also before the terminal writes the typed key back, so the read at the first key finds the row.
  - The platform can give that look before the text of the read (`Delivery::CursorLook`), as macOS does. The look then moves the mirror to the cursor at once, and the read still runs. The answer of the read gives the same look with the text, and the session counts the look of one read once (`CursorLooks::keep`). The text before the cursor on the input line comes from that answer.
    - Windows gives the look only with the text.
  - A look finds the cursor when it finds exactly one block (`ScreenPixels::cursor_blocks`). A look with no block or with more blocks keeps the cursor of an earlier look of the session (`MirrorAnchorKind::Kept`). Thus the mirror does not move back to the bottom edge when the cursor blinks off.
  - A look with more blocks also finds the cursor when exactly one of its blocks has the size of the cell of the app (`cursor_in_look`). The rule of the moved block below applies only when this rule finds no cursor. The cell is the size of the only block of the newest look in the app that found exactly one block (`CursorCells`).
    - Each cell of a terminal has the same size, and the marks that Herdr draws beside the cursor are smaller. Thus the first look of a session finds the cursor among those marks.
    - The cell outlives the sessions. It also comes from a read at the focus before a session. The app is the app of the session, else the app that had the focus at the last settle of the input. A cell of one app never applies to another app.
    - Width and height can differ from the cell by 1 point (`CELL_SIZE_TOLERANCE`). A frame in points rounds the same cell to 1 point more or less on another row: the cursor of Herdr is 9 x 20 or 9 x 21 points.
    - A look with more blocks never changes the cell. After a change of the font size, the cell changes at the next look with one block. Until then, the blocks have another size, and the rule of the moved block still applies.
    - A look with only blocks smaller than the cell, or with two blocks of the cell size, such as the cursors of two panes, gives no cursor by this rule.
    - Not chosen: blocks that kept their frames in an earlier session as marks. That rule can pick a mark of 4 x 10 points, because Herdr sometimes draws one more mark while its cursor does not show.
    - On `terminal_agent.jsonl` with `--session-start first-key --replay word` (Gemma 4 E4B on Metal, 2026-12-15), the 17 prompts of the 11 `cell-` cases and their replays changed. Each one became the prompt of its case with only the cursor. No other prompt changed, also on `terminal_shell.jsonl` and `terminal_history.jsonl`. The next word matched in 63 of 74 against 60 (3 helped, 0 harmed, sign test p = 0.250), the words went from 81 right and 49 wrong to 84 right and 45 wrong, and the log probability of the next word changed by +0.207 (95% interval −0.001 to +0.415).
  - A look with more blocks also finds the cursor when exactly one of its blocks moved since the newest look of the session (`CursorLooks::cursor_of`). A block with the same frame as in the newest look is not the cursor, for example a small mark that Herdr draws in its sidebar, or the cursor of another pane.
    - The newest look must have the same field frame. Thus a split of Ghostty, where the focused pane is the field, never compares the blocks of two panes.
    - The user must type between the two looks, because the cursor moves after a key. A block that moves while the user types nothing, such as a spinner, is not the cursor.
    - Two moved blocks, such as a spinner and the cursor, give no cursor. The first look of a session has no newest look, so only the cell of the app can give the cursor of a first look with more blocks.
  - A look that finds the cursor on the row of the anchor keeps the anchor. Thus the mirror does not move sideways while the user types, and it moves only when the input line goes to another row.
  - After 20 typed characters since the last look (`MAX_CHARS_AFTER_LOOK`), a session whose looks found the cursor starts a new look: a capture of the field without OCR (`ScreenSource::Cursor`), because the typed line can wrap onto the next row. A look starts only while no read of the screen runs, because the platform answers only the newest of the reads that wait together. The read of the screen looks at the cursor itself.
  - While no look of the session found the cursor, the session starts a new look at the next typed character (`CursorLooks::chars_between_looks`). The ghost text of that key shows at the bottom edge, and it moves to the cursor when the look finds it. Then the ghost text of the key after it shows at the cursor, not 20 keys later.
    - The cursor of Herdr blinks, so a look can find no block. The next look then finds the cursor.
    - In Ghostty, a look can find more blocks of the cell size that stay in place, which a terminal program draws as marks. The rule of the moved block finds the cursor at the next look.
    - The rule applies only to the first 10 looks of a session, its read of the screen included (`MAX_LOOKS_WITHOUT_CURSOR`). Then the session waits for 20 characters again. Thus a field with a bar cursor, which no look finds, makes at most 9 extra captures in a session.
    - A terminal shows a cursor that blinked off again when new text comes. At a hidden prompt no text comes, so the cursor stays off for about 0.6 s, which is several keys ("Input that a terminal does not show"). With 2 looks, a hidden prompt in Ghostty got ghost texts until its end (2026-12-29, made-up text).
    - The first ghost after Enter still shows at the bottom edge until the read of the new session finds the cursor. The new session does not take the cursor of the session before, because that cursor can be on another row.
  - Enter ends the session in such a field, and the next session looks again from its own read of the screen.
  - A new session, or a field frame that differs from the frame of the look, drops the cursor. The cell of the app stays.
- A block cursor is a rectangle of one color that is as wide as a cell and as high as a line: 4 to 20 pt wide, 10 to 40 pt high, and 30 to 75 percent as wide as it is high. Each side of each of its rows has another color.
  - Its contrast to the background, the color of the most pixels, is at least 3:1 (`MIN_CURSOR_CONTRAST`, the least that the Web Content Accessibility Guidelines ask for a part of a user interface). In the replay, the cursors had 7.7:1 to 11.9:1, and the synthetic highlights of a diff and some boxes of Herdr had 1.1:1 to 1.5:1. No real word highlight of a coding agent was in the replay.
  - A block cursor on a letter shows the letter in the color of the background, so the letter divides it into a block above the letter and a block below it (`ScreenPixels::cursor_at_letter`). The two blocks count as one block when:
    - in each row of the letter, both sides of the cell have the color of the cursor, and the pixels beside the cell do not,
    - at least 40 percent of the pixels of those rows have the color of the cursor (`MIN_CURSOR_PERCENT_AROUND_LETTER`),
    - the block above the letter has at least 2 rows, and the block below it at least 1.
  - A letter beside the cell can touch it, because a capture has one pixel for each point and the letter has the color of the cursor. That letter also divides the cursor into blocks. A row between two blocks also shows the cell when the whole cell has the color of the cursor and a letter touches it at one side only (`ScreenPixels::is_cell_row`). A cross touches both sides, so it is no cursor.
    - Checked on 2026-12-26 with 42 captures of a terminal of RSCode, one after each typed letter of a made-up line, all in a dark theme. Each capture gave the cursor. Before, 9 of them did not, each time because the letter before the cursor touched the cell. No capture gave a new wrong block.
  - Claude Code puts its cursor on the first letter of its placeholder while its input is empty. Thus the read at the first key finds that cursor too.
  - A bar cursor and a hollow cursor are not blocks, and neither is a cursor on a letter that touches a side of its cell. The mirror then keeps the bottom edge, or the cursor of an earlier look. Ghostty draws a bar at the prompt of a shell with its shell integration, and a hollow cursor in a window that does not have the focus. A hollow cursor has a top edge of 1 row and the color of the cursor only on its sides.
- Checked on 2026-11-28 with 88 captures of Ghostty with its default configuration and 60 captures of Herdr, at one pixel for each point. No found block was on a wrong row.
  - Ghostty: 25 of the 49 captures with a block cursor gave it, 23 at the end of a line and 2 of 4 on a letter. The other captures gave no block. The 15 captures with the bar cursor of a shell prompt gave none.
  - Ghostty: zsh marks output without a last line break with a % in reverse video. In 24 captures with 2 such marks, no mark gave a block. The block cursor of the prompt of `zsh -f` gave 1 block on the prompt row in 4 captures, and no block in the others.
  - Herdr: 7 of the 7 captures with the input focused gave the cursor, 6 of them on the first letter of the placeholder of Claude Code, which the rule without letters missed. The 53 captures of the list of agents gave none.
  - The hollow cursor of the pane without the focus in a split of Ghostty gave no block, also when the field of the replay was the whole window.
- Checked on 2026-11-25, before the rule for a cursor on a letter, with a replay of local captures at one pixel for each point (`ocr.rs`, `captures_give_their_cursor_blocks`). No found block was on a wrong row.
  - Herdr: each found cursor was at the input line of a coding agent. The other captures showed no cursor, for example while the list of agents had the focus.
  - Ghostty, 300 captures of 17 kinds of content in a window with and without the focus: 75 found the cursor or the cell that an app draws as its cursor. A bar, a hollow cursor, a cursor on a letter in vim, and an orange cursor on a light background (1.8:1) gave none.
  - A split of 2 panes with a cursor only in the pane without the focus gave no block, because the field of the replay was the focused half of the window. The AX frame of a split of Ghostty is the frame of the focused pane (`docs/macos.md`, "Fields"). The window of Herdr is one field, so a cursor in another pane of Herdr can count. Herdr splits were not checked.
- Before, the mirror of the Herdr window showed above the window, at the top of the screen, about 34 rows from the input line. TypeAlike also does not move the mirror to a row that an OCR line shows, because the OCR lines can match wrong rows. The mirror then moved between those rows and the edge of the window.
- The mirror (also the card below the caret) shows the end of the typed word before the ghost text (`GhostView::typed_word`: the text after the last space, at most 24 characters, without the typo of a fix).
- The typed word has the primary text color and a semibold font.
- The ghost text has a lighter color with a contrast of at least 4.5:1.

### Input that a terminal does not show

- A terminal does not show the characters that the user types at the prompt for a password. In a field that shows its text only on the screen, core knows only the typed keys, and the platform cannot tell such a prompt. Thus core compares the block cursor of the looks of the session (`engine/echo.rs`). The cursor moves with each character that shows, and it stays in place at a hidden prompt.
- The search has three states:
  - Unknown: no look tells it yet. The session works as in any other field.
  - Hidden: the cursor has the same frame in the same field after the user typed at least 2 more characters. A look starts at a key that the app did not handle yet, so its capture can lack that key. Thus one more character proves nothing. Deleted characters do not count.
  - Shown: the cursor moved to the right on its row, by at most the cells of the typed characters. A wide character, such as a Chinese one, takes 2 cells. The line of a read that ends with at least 2 typed characters before the cursor also proves it. Shown stays until the end of the session.
- A cursor that moved to another row, or a field with another frame, tells nothing, because a program can write its prompt while the user types. The search then starts again from that cursor.
- While the state is Hidden, the session sends no request and shows no ghost text (`Session::withholds_suggestions`). The completion that runs ends. No text of the session goes to the earlier writing (`docs/core/earlier-writing.md`, "Texts").
- A slow program, such as a remote shell, can show the characters late. Thus the looks go on, and a cursor that moved with the characters gives Shown. Core then asks for a suggestion at once.
- The line before the cursor can end with a colon (":" or "：", also with an icon after it), as a prompt for a password does. Then the session sends no request after the answer of its read, until a look gives Shown. This rule reads the shape of the line and no words, so it works in each language. The keys before that answer still make their requests, most often one or two.
- Text right after the block shows that the block is a mark, or a cursor on a placeholder. Such a block never gives Hidden.
- Captures:
  - The search needs one more look in a session that shows its characters: 2 characters after the read, or 1 character after it at a line that ends with a colon.
  - Without a found cursor, the looks come at each character, at most 10 (`MAX_LOOKS_WITHOUT_CURSOR`), because the cursor can blink.
  - After the look that found the cursor, it makes at most 4 looks that find the cursor and give no proof (`MAX_ECHO_LOOKS`). A look at which the cursor blinked off is not one of them. After such a look, the next one comes at the next character, and the search ends after 10 of them. Then the next look comes after 20 characters, as in each session.
- The suggestion log (`docs/llm.md`) masks the text of the session until core knows that the field shows it (`Session::logged_text`). Each masked character shows as "•".
  - In a field that shows its text only on the screen, the mask ends only when a look or a read gives Shown. No found cursor is no proof, because a cursor that blinked off and a bar cursor look the same. Thus a session with a bar cursor, or without an answer of its read, stays masked until its end.
  - In a window without a field, the mask ends when a look proves a terminal ("Terminal that an app draws in its window").
  - A masked request has the length of the text at the end of its prompt (`MaskedChars`), and the ghost text has its mask (`GhostView::logged_text`). `Shell::record_tab` gets the text of a Tab with the mask.
  - A record never names a typed character, in any field: the key of `SuggestionEnd` shows as `Key(Char('•'))`.
  - The mask changes only the log. The model gets the same prompt.
- Not covered:
  - A session without a block cursor stays Unknown: a bar cursor, a cursor that blinked off at each look, or more than one block. The log masks its text, but the model gets it, and the earlier writing can keep it.
  - A prompt that shows a sign for each character, such as "*", moves its cursor. Thus it counts as Shown.
  - The terminal panel of an editor with xterm.js gives a caret through Accessibility, so it gets no looks at a block cursor, and the log holds its text. The earlier writing keeps no text of it.
  - On Windows, a terminal that gives its text through UIA, such as Windows Terminal, gets no looks at a block cursor. The rules apply there only in an app that gives no caret (`docs/windows.md`).
- A program that draws a block that never moves, and shows the typed text with another cursor, gets no suggestions while only that block shows.

### Terminal that an app draws in its window

- Some apps draw a terminal in a window without a field, as RSCode does (`Surroundings::is_window_without_field`, `engine/drawn_terminal.rs`). The platform cannot tell such a window from a list of files or a remote desktop. Thus the mirror needs a proof: a block cursor that moved with the typed characters.
- The proof compares each look with the last 4 looks of the session (`DrawnCursor::cursor_in`). It needs exactly one new block, and an earlier look must have a block that is gone now. The two blocks have the same size and the same row, and the new block is as many cells to the right as the user typed characters.
  - A look starts at a key that the app did not handle yet. Thus the block can be one cell behind the typed characters, or ahead by the keys that came before the answer.
  - One block alone is no proof, and its size does not become the cell of the app. An icon of the title bar can have the shape of a cell.
  - A look that misses the cursor does not end the proof, because the next look still finds the earlier block.
- The looks start at the typed keys, without a ghost text on the screen: one at each of the first 4 characters (`MAX_PROOF_LOOKS`). When these looks give no proof, the session looks no more, because the window can be a game or a list of files. After the proof, one look comes after each 20 characters, as in a terminal app. A look is a capture of the window without OCR. It needs an OCR that is ready, an app whose screen text is on, and a place that gets suggestions.
  - A look without pixels, for example after a failed capture, is not one of these 4 looks, because it cannot tell whether the window shows a terminal. After 4 looks without pixels (`MAX_LOOKS_WITHOUT_PIXELS`), the session also looks no more. Thus a session makes at most 7 looks before a proof.
  - After the last look, the session sends no request, because no ghost text can show there (`Session::withholds_suggestions`). The next session starts new looks and sends requests again.
  - While the suggestion log is on, core gives one fact for each session in such a window (`log_facts::TerminalSearch`): `Proven` at the look with the proof, else at the end of the session `LooksUsedUp` or `SessionEnded` (the session ended before its last look). It has the number of the looks with pixels and of the typed characters. A field that gets no suggestions gives none.
  - A click, Enter or a shortcut starts a new session, so it also starts new looks. In a canvas where the user presses a letter after each click, each letter can cost one look.
- Before the proof, no ghost text shows, and the prompt has no text of the window. The model answers the keys before the last look, so the ghost text shows at the cursor as soon as a look proves it. With slow typing, this is at the second or third character.
- After the proof, the field counts as a field that shows its text only on the screen (`Engine::as_session_sees`). The cursor needs the size of the proven cell, or a new move. A look without it keeps the last cursor. The mirror never uses the bottom edge of the window.
- The proof counts only for its session. Enter, a click, a shortcut and Tab end the session, so the list of commands that a shortcut opens over the terminal gets no ghost text. Neither does a password prompt, whose cursor does not move ("Input that a terminal does not show").
- Escape also ends a session without a proof, because the keys before it can belong to a list that Escape closes.
- Checked live on 2026-12-26 with a second RSCode, an empty profile and made-up text, in a dark and in a light theme:
  - The ghost text showed at the cursor in a terminal tab of the editor area, in a screen that a coding agent could draw, and in the insert mode of vim. The first one came at the second or third character.
  - No ghost text showed at the password prompt of `sudo`, in the command palette and in the list of files. After the palette closed, the ghost text came back.
  - A key took 3.9 ms on average in the event tap, with the editor and then the terminal in front. The build before took 8.0 ms with the same keys.

### Placement

- When text follows the caret on its line, the ghost text goes below the caret (`GhostPlacement::BelowCaret`), because at the caret it would cover that text.
- A field that hides the text of that line (`Surroundings::is_caret_line_hidden`: the input box of a terminal of xterm.js) gets no phrases. It gets the ghost text below the caret, except where the pixels after the caret show no text (see "Pixels after the caret").
- Each look at the caret also tells what follows the caret now (`CaretRead::after`, `AfterCaret`: nothing, text on the line, text only on the lines below, selected text, or unknown).
- The look decides the placement, because the text that the session read at its start can be stale. An empty field can show a placeholder that goes away at the first key, as Claude Code does.
- Thus a look that sees no text after the caret puts the ghost text after the caret, also when the session read a placeholder there. A look that sees text puts it below the caret.
- When the platform cannot tell (`AfterCaret::Unknown`), the text that the session read at its start counts.
- A look with pixels after the caret decides with them, and not with `CaretRead::after` or the text of the session (see "Pixels after the caret").
- While the app selects text after the caret, the ghost text hides. An example is the inline completion of the address bar of Chrome. The ghost text then never covers the suggestion of the app.
- The ghost text waits, and core looks at the caret again as for each ghost text that does not show. It shows when the selection goes away.

### Fit in the field

- Tab types only text that the user saw. Thus the words that do not fit in the field wait for the next Tab, and show after it.
- When the ghost text after the caret does not fit before the right edge of the frame of its field, less 4 px (`FIELD_EDGE_GAP`), the rest wraps onto the lines below the line of the caret (`GhostView::fit_to`, `WrappedLines`), as the field wraps the text when the user types it.
- When the badge shows at the end of the line of the caret, the ghost text on that line ends 4 px before the badge (`FieldRoom::before`). The wrapped lines keep the whole width of the field. Thus a first word that fits only behind the badge goes below the caret.
- Each wrapped line starts 4 px inside the left edge of the frame, one caret height below the line above it.
- A line breaks only after the whitespace between two words, so the closing punctuation stays with its word. The whitespace at the end of a line does not count in its width.
- A first word that does not fit after the caret goes to the next line. The word of a fix always stays at the caret.
- The platform measures each line in the font of its overlay (`Shell::ghost_width`).
- The ghost text does not wrap when a line after the line of the caret has text, so that the wrapped lines do not cover that text (`LinesBelow::WithText`).
- Core finds this text in the look at the caret (`AfterCaret::TextBelow`), or in the text after the caret that the session read.
- Any text after the caret that the session read counts, because some apps give the lines below without line breaks. Firefox gives the blocks of an editable web page so.
- A line with only whitespace counts as empty, because a terminal pads its lines with spaces.
- When the rest cannot wrap, only the words that fit on the line of the caret show after the caret, and the next Tab shows the rest after them. The ghost text then covers no text of the app and no edge of its field.
- Examples are the end of a line in the middle of a document, a field of one line, and the input line above the status line of a terminal app.
- The whole ghost text goes below the caret (`GhostPlacement::BelowCaret`) only when not even its first word, or the word of a fix, fits after the caret.
- Without a frame with an area, the ghost text stays whole on the line of the caret.
- After each Tab, core wraps the rest again at the new caret.

### Pixels after the caret

- In some fields, the platform cannot read what follows the caret. Examples are the editor of VS Code (`Surroundings::has_unreadable_text`) and the input box of a terminal of xterm.js.
- In these fields, each look also gives the pixels of the screen after the caret (`CaretRead::pixels`, `ScreenPixels`).
- The pixels show the field from the top of the line of the caret to at most 4 lines below it (`ScreenPixels::area_after_caret`). The ghost text wraps only onto these lines.
- Core reads them as the text after the caret (`ScreenPixels::after_caret`), only where a ghost text after the caret would show:
  - The line of the caret has no text after the caret when each row of its pixels has one color. The row goes from the caret to 4 px before the right edge of the field (`FIELD_EDGE_GAP`).
  - An empty line has one color in each row, and so does the highlight of the line of the caret, also with a border.
  - The cursor does not count as text. The cursor is the run of columns of one color from the caret, at most one caret height wide: the bar of an editor, or the block of a terminal. The top and the bottom eighth of the line do not count in a column, because the highlight of the line can end there.
  - When each row of the line changes its color at the same column, this column is the edge of a box of the app. It is not text. The line then has no text after the caret, and the field ends at the edge (`PixelsAfterCaret::field`).
  - An example is the input box of opencode in the integrated terminal of VS Code. The box has its own background and no border on the right.
  - Glyphs do not fill each row of the line, so text stays text. A vertical line of one color across the whole line also ends the field, for example a ruler of an editor.
  - The lines below have no text when all their pixels in the field have one color. They start one third of a caret height below the caret, because the caret of a terminal of xterm.js is shorter than its line.
  - One color can change by 12 of 255 in each channel (`SAME_COLOR_RANGE`). The highlight of the line in a dark theme can differ from the background by less. A rule line of a terminal differs by more.
- When the line of the caret has no text after the caret, the ghost text goes after the caret, with the rules of "Fit in the field". It wraps when the lines below have no text. Else only the words that fit on the line of the caret show.
- In a box of the app, the ghost text ends 4 px before the edge of the box. The wrapped lines also end there, and the badge shows 4 px inside the edge.
- When the line of the caret has text after the caret, the ghost text goes below the caret.
- A look without pixels, or with pixels that do not show the whole line of the caret, keeps the rules above. The ghost text of a field that hides its line then goes below the caret.
- Checked on 2026-11-11 with the screenshots of the app tests: the rule agreed with a visual check of 11 of 11 looks in VS Code and 25 of 25 test carets on the same screens. In Windows Terminal, a background with a pattern counted as text on the lines below, so these lines got no wrap.
- A real app test on 2026-11-13 found that the old rule read the edge of the input box of opencode as text. The ghost text then went below the caret and covered the status row of opencode.

## Badge

- A shell that gives the side of its badge (`Shell::badge_side`: Windows) gets the frame of the badge from core (`BadgeView::frame`). A shell without a side puts the badge at the caret by itself (macOS: above the caret, on its left).
- The badge shows at the end of the line of the caret, 4 px inside the right edge of the field (`FIELD_EDGE_GAP`), in the middle of the line and inside the field (`line_end_badge`).
- A line that ends at the caret has no text there, and the ghost text after the caret ends before the badge. Thus the badge covers no text of the field and no ghost text.
- The badge does not cover the lines above and below the caret, the menu bar above the first line, or the card below the caret.
- While the user types at the end of a line, the badge stays at the same place. It moves only when the caret goes to another line.
- The badge hides when it can cover text:
  - while text can follow the caret on its line (`App::is_caret_at_line_end`): text after the caret, a selection, or a field that hides the line of the caret. In a field with pixels after the caret, the pixels tell it ("Pixels after the caret"),
  - when the line has no room for the badge 4 px after the caret,
  - when the line of the caret is outside the field, or the field is lower than the badge,
  - without a field frame with an area.
- A real app test on 2026-11-10 found the old place above the caret on its left wrong. In Notepad, it covered a word of the line above, and on the first line it covered the menu bar.
