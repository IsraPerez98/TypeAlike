# Windows platform

What `typealike_windows` does. All FFI. The threads and the runtime rules are in `.claude/rules/windows.md`, and the look in `.claude/rules/windows-ui.md`.

## Main thread

- Hooks, overlay, badge at the caret, `SendInput`, tray (Win32, main thread).
- The tray icon is the robot of the logo, from the icon files in `assets/tray` (`docs/icons.md`).
- When the event loop ends (Quit in the tray menu, or the install of an update), the bin logs `TypeAlike quits` with the reason (`logging::log_quit`). At the end of the Windows session (`WM_ENDSESSION`), Windows ends the process without an end of the loop, so the runtime logs `TypeAlike quits` with that reason first.

### Overlay

- A fix shows a red line through the typed letters, as wide as the letters in the font of the overlay, and the fixed word in green (Fluent colors, or the colors of high contrast).
- Without the color of the field text (also in a terminal of xterm.js), the ghost text after the caret is a neutral gray (`NEUTRAL_GRAY`, the same in light and dark mode, so it shows on a light and on a dark background). In high contrast, it is `COLOR_GRAYTEXT`.
- The overlay draws in the face of the caret when it is installed, else in Segoe UI, always at the height of the caret.
- The overlay draws each wrapped line of a ghost text in a bitmap of its own, then puts the lines in one bitmap: the first line at the caret, and each wrapped line at the left edge that core gives, one caret height below the line above it.
- When the overlay cannot show a ghost text, it hides the old ghost text, so that Tab never types a suggestion that the user did not see.
- The taken part of a ghost text is a clear run at the caret, before the ghost text. Thus the ghost text keeps its place while the user types it.
- `redraw_ghost` draws at the caret where the overlay showed the ghost text last, not at the newest answer of the caret reader. The controller drops an answer that comes after a key, but the shell keeps its caret.
- The key hook never draws. Core draws the ghost text again after the key with a window timer (`Timer::AfterKey`), and Windows runs a timer after 10 ms at the earliest. For about one frame, the letter of the app and the old ghost letter can overlap.
- With `TYPEALIKE_LOG=typealike_windows=debug`, the log tells at each render at the caret whether core gave a ghost text, a badge and a caret ("rendered at the caret"). It also gives the placement of each ghost text that shows, its number of wrapped lines and the rectangle that the overlay covers. It also gives the frame of the foreground window without its invisible borders (`DWMWA_EXTENDED_FRAME_BOUNDS`) and the edges of that frame that the overlay goes past (`leaves_window`, `crossed_edges`). It never gives the text.

### Card below the caret

- When text follows the caret on its line, the overlay shows the typed word and the ghost text on a card below the line of the caret, with the ghost text under the caret, or above the line at the bottom of the work area.
- The card stays inside the frame of the window in front, in the work area (`display::part_inside`). Thus a card at a caret near the right edge or the bottom of its window moves left or above the line.
- The card has the fill and the border of the Fluent tooltip, as the badge.
- The typed word and the typo of a fix are in the Fluent primary text color and semibold.
- The ghost text is in the Fluent secondary text color in light mode and the tertiary one in dark mode (`CardText`).
- In high contrast, they are `COLOR_WINDOWTEXT` and `COLOR_GRAYTEXT`.

### Mirror

- In a field without a caret, core can give an anchor for the mirror (`GhostView::mirror_anchor`, `docs/core/ghost-text.md`, "Mirror and card below the caret"). The overlay then shows the typed word and the ghost text on the card of "Card below the caret" (`Overlay::show_mirror`).
- The card starts at the left edge of the anchor. It shows below the anchor when it fits in the work area, else above it. Thus at the bottom edge of a window that fills the work area, it covers the last rows of the window.
- The text is in Segoe UI at the size of the Fluent body text (a cell of 19 DIPs, `MIRROR_CELL_HEIGHT_DIPS`), because the field gives no caret and no font.
- Without a caret and without an anchor, the ghost text hides. Only a field that shows its text only on the screen gets an anchor ("Field reads").
- The badge needs a caret, so it does not show with the mirror.

### Badge

- The badge shows in the frame that core gives it, at the end of the line of the caret (`docs/core/ghost-text.md`, "Badge"). Without a frame, it hides.
- The shell gives core the side of the badge (`Shell::badge_side`): the height of the line of the caret, from 16 to 24 DIPs on the monitor of the caret (`badge::side_on_line`).
- The glyph is at most 16 DIPs and keeps 2 DIPs of room inside each edge. Thus a badge lower than 20 DIPs has a smaller glyph.
- The badge menu opens below the badge, with its right edge at the right edge of the badge (`TPM_RIGHTALIGN`), so it opens toward the field.
- With `TYPEALIKE_LOG=typealike_windows=debug`, the log at each render at the caret also gives the frame of the badge (`badge_frame`).

### Input and hooks

- A replacement sends a Backspace key for each deleted character before the text.
- The shell queues each replacement, and each inject message types the oldest one.
- The mouse hook gives `WM_MOUSEWHEEL` and `WM_MOUSEHWHEEL` to `Controller::on_scroll`.
- The keyboard hook does not mark the keys that Windows repeats, so a key-down of the key that went down last, without its key-up, is a repeat (`HeldKey`).
- A WinEvent hook (`EVENT_OBJECT_FOCUS`, out of context, not for the own process) gives each focus move in another app to `Controller::on_focus_moved`. Thus the ghost text and the badge hide when another window comes to the front without a key, for example when the window in front closes.

## Caret reader

The caret reader runs on its own thread. When it cannot connect to UIA, it tries again at each later read.

### Sources of the caret

- The system caret, else the caret object of the focused window (`OBJID_CARET` of Microsoft Active Accessibility: Chromium browsers and Electron apps such as VS Code), else UI Automation (UIA) for apps that draw their own caret (WinUI).
- Each read of the caret also gives the frame of the focused field: the UIA `CurrentBoundingRectangle` of the focused element when it has an area, else the client area of the focused window (`GetClientRect`, `ClientToScreen`).
- In a terminal of xterm.js, the frame of the field is the frame of the screen of the terminal (the class `xterm-screen`), because the hidden input box is only one cell.
- In Windows Terminal (the UIA class `TermControl`), the frame of the field ends at the right edge of the box around the caret (`CaretBox`). Thus the ghost text, its wrapped lines and the badge stay inside that box.
  - A terminal app such as opencode draws its input box as cells with a background of their own. The box often has no border character on the right, so the text of the row cannot show its edge.
  - The box is the run of cells on the row of the caret, from the caret, with the background of the cell before the caret (UIA `BackgroundColor`). The cell at the caret is always in the box, because an app can draw its own cursor there in other colors.
  - Windows Terminal has no `FindAttribute`, so a binary search with `GetAttributeValue` finds the end of the box. For a range of several cells, Windows Terminal gives the background without the last cell. Thus the read also checks the last cell of the box alone.
  - When the box goes to the end of the row, as in a shell, the frame stays the frame of the terminal.
- A UIA frame covers the whole element, also the part that the edge of the window or a scrolled page hides. Thus the frame of the field is only the part of the UIA frame inside the client area of the focused window (`display::visible_field_frame`), and the wrapped ghost text stays inside the window. A scroll container inside the window can still hide a part of the frame.
- When the client area shows no part of the UIA frame (a hidden focus window without a size), the frame stays the whole UIA frame. A mirrored window (right to left) maps the corners of its client area in the opposite order (`display::rect_between`).
- The runtime gives the answer to the newest read to the controller, and the shell draws at the caret of that answer (`NewestCaret`).
- With `TYPEALIKE_LOG=typealike_windows=debug`, the log gives the time, the caret, the UIA frame, the client area, the frame of the field and what follows the caret of each read of the caret, and the area of its pixels after the caret.

### Fields without a caret

- The log tells the first read without a caret of each program in a run at the info level ("the focused field gives no caret", `MissingCarets`). The program is the program of the foreground window at the start of the read.
- Only for that first read, the caret reader reads the kind of the focused element of the read in one request: the UIA framework id and the UIA control type id (`Uia::kind_of`). A later read without a caret in the same program sends no request.
- It reads the kind after it sends the answer, so that the ghost text does not wait for the log.
  - The record gives the file name of the program (`program`), `framework`, `control_type` and the class name of the focused window (`class`). It holds no text.
  - The kind and the class are those of the first read in the program. Another field of the same program gives no other record.
  - Without UIA, without a focused element, or when the request fails, the kind is unknown. The record then has no `framework` and no `control_type`.
  - The class is the Win32 class of the focused window. In a web page, the UIA class name is the class of the HTML element, which the page writes. Thus the record does not use it.
  - Core reads the caret after each key in a field that it watches, after a scroll, and when a ghost text waits. Thus the record can also name a control that is not a text field, such as a list.
- One record tells that one read found no caret. It does not tell that the app never gives a caret: an empty field or a read during a move of the focus can also give no caret.

### What follows the caret

- Each read of the caret also tells what follows the caret now (`AfterCaret`, from the UIA `TextPattern` of the focused element): selected text, else text after the caret on its line, else text on the lines below, else nothing.
- The read takes one character of the selection and at most 400 characters after it (`CHARS_TO_FIND_LINE_TEXT`), so that a slow app does not hold the read. A line with only spaces in these characters has no text, because a terminal pads its lines with spaces. 400 characters hold the padding of a line of a terminal on a wide monitor and the start of the line below.
- In Windows Terminal, the line of the caret ends at the end of the box around the caret, and the text after the box counts as the lines below (`AfterCaret::seen_on_line`).
- An app that fills each row up to its last column, as opencode does in a narrow window, makes Windows Terminal join the rows without line breaks. Thus the read ends the line at the end of the box, and not at a line break. Else the left border of the next row counts as text after the caret, and the ghost text goes below the caret, over the lower border of the box.
- Claude Code in Windows Terminal shows a rule and status lines below its input line, so its reads give text on the lines below, and a long ghost text does not wrap over them.
- The address bar of Chromium browsers gives its inline completion as the selection, so the ghost text hides while it shows.
- Claude Code in Windows Terminal gives its placeholder as text after the caret in an empty field. The look sees that the placeholder is gone after the first key.
- The answer is `Unknown` for a password field, for an element without a `TextPattern`, and for a read that fails. Core then uses the text that the session read at its start (`docs/core/ghost-text.md`, "Placement").

### Pixels after the caret

- UIA cannot tell what follows the caret in the editor of VS Code (class `native-edit-context`) and in the input box of a terminal of xterm.js. The editor gives a message in place of its text, and the input box has none of the text of the terminal.
- In these two fields, each read of the caret also captures the pixels after the caret (`caret_pixels.rs`), in the area that core asks for (`ScreenPixels::area_after_caret`). Core decides what they show (`docs/core/ghost-text.md`, "Pixels after the caret").
- `Windows.Graphics.Capture` captures only the foreground window (`CreateForWindow`), so the ghost text, the card and the badge of TypeAlike are never in the pixels.
- The capture uses a WARP device, as the OCR does, because a device of the graphics card keeps GPU memory after each capture ("Screen text reader").
- Other ways that did not fit:
  - A copy of the screen also holds the ghost text of the last look, because the ghost text stays at the old caret while the user types its letters.
  - `SetWindowDisplayAffinity` with `WDA_EXCLUDEFROMCAPTURE` on the overlay would also hide the ghost text from screen sharing, recordings and screenshots.
  - A GDI read of the window of VS Code gives no pixels, because Chromium draws with the GPU.
- The start of a capture took 40 to 100 ms for VS Code on 2026-11-11, too long for each read. Thus the capture of the window stays open while the reads need its pixels.
- The handler of the frames keeps only the newest frame, because a frame keeps its buffer, and a capture without a free buffer gives no new frames. Each read copies only the area after the caret from that frame: 0.5 to 4 ms in a release build.
- The stop of a capture removes the handler from the pool. The pool keeps the handler, the handler keeps the newest frame, and the frame keeps the pool. Without the removal, each stop kept the pool, its two buffers and the device in memory.
- A field read that finds one of these fields starts the capture, so that the first read of the caret does not wait for it.
- A read of the caret in another window or another field stops the capture, and so do 60 s without a read (`IDLE_CAPTURE_TIMEOUT`).
- When the window changes its size, the next read starts the capture again.
- Windows 10 draws a border around the window at each capture, so there the reads give no pixels, and the ghost text stays below the caret.
- The pixels go only to core, which does not keep them. With `TYPEALIKE_LOG=typealike_windows=debug`, the log gives the area of the pixels and the time of their capture at each read of the caret ("read the caret"), and the time of each start of a capture. It never gives the pixels.

### UIA caret

- A UIA caret with a value that is not finite counts as no caret.
- The UIA caret is the right edge of the character before it.
- At the start of the field or after a line break, it is the left edge of the character after it, else the left edge of its line (`ExpandToEnclosingUnit` with `TextUnit_Line`), else no caret.
- A line that starts before the caret is the line above, and the caret is one line lower.
- A caret shorter than a line of text does not count, because Qt apps such as Telegram keep a transparent 2 x 2 px system caret for input methods.
- In a terminal of xterm.js (the class `xterm-helper-textarea` in UIA), the caret moves up to the row of the terminal screen that holds the hidden input box, because VS Code draws that box below the top of its row.

### Color and font of the caret

- Each caret has the color and the font face of the text before it (UIA `ForegroundColor` and `FontName`), but not in a terminal of xterm.js, and not when that color is the `BackgroundColor`: Chromium drops the alpha of the transparent text of a hidden input box.
- A system caret keeps the face of `WM_GETFONT` and takes the UIA face only when the window gives none.

### Field reads

- The caret reader also reads the text around the caret (UIA `TextPattern`, else a classic edit control), the field labels (UIA `LabeledBy`, `Name`, then `HelpText`, else `FullDescription`) and the host of the web page (the URL in the value of the nearest Chromium or Gecko document) 40 ms after each key, click and focus move.
- The shell keeps that read for the hook, because the hook must not wait for UIA.
- A field that UIA marks as a password field (`IsPassword`) gets no suggestions.
- The window title is the title of the foreground window (`GetWindowTextW`). Chrome, Brave, Opera and Vivaldi write their private window mark only in the accessible title, not in this title.
- Thus in a Chromium window (class `Chrome_WidgetWin_1`), the field read also reads the name of the `BrowserRootView` child of the window in UIA, and that name replaces the window title (`ShownField::window_title`). Core then finds the private windows of these browsers too (`docs/core/settings-window.md`, "Private windows").
- Checked on 2026-11-10: Chrome 2026-11 gives "Page - Google Chrome (Incognito)" there, and the window title "Page - Google Chrome". A Firefox private window has its mark in the window title. An app of Electron has no such view and keeps its window title.
- A field with the ARIA role `searchbox` (UIA `AriaRole`: a web search box or an HTML `<input type="search">`) is a search field. A native search box gives no ARIA role.
- A field without a Chromium or Gecko document above it is outside each web page (`ShownField::is_outside_web_pages`), as the address bar of a browser. A request about the document that fails tells nothing.
- A field with the class `native-edit-context` in UIA (the editor of VS Code) has unreadable text (`Surroundings::has_unreadable_text`): UIA gives its text only while the screen reader mode of VS Code is on.
- Some programs give no caret and no text through UIA (`focus::gives_no_caret`, `NO_CARET_PROGRAMS`). They match by the file name of their program, never by the shape of their tree, because a game can also give only its window.
  - Herdr (`herdr-app.exe`, an app for coding agents with gpui and libghostty) draws its whole window itself. Its focused UIA element is the window (class `Zed::Window`, framework `AccessKit`) without children, `TextPattern` or value, and it has no system caret (checked with Herdr 0.1.18 on 2026-11-26).
  - When the read of such a field gives no text, the field shows its text only on the screen (`Surroundings::shows_text_only_on_screen`) and has unreadable text. Core then reads its text from the screen and shows the mirror (`docs/core/prompt.md`, "Field that hides its text").
  - When such an app gives the text of its field, that text counts again.
  - Its field frame is the UIA frame of the window inside its client area, as for each field.
- The platform reports no window without a field (`Surroundings::is_window_without_field`). Thus a terminal that another app draws in its window gets no ghost text on Windows (`docs/core/ghost-text.md`, "Terminal that an app draws in its window").
- After a click or a focus move, the field also counts as a password field until a read of the new field tells that it shows its text.
- A read that gives no focused element (`FieldAnswer::Unknown`: the request failed or did not finish in time) does not change whether the field counts as a password field.
- The caret reader waits at most 500 ms for an element and 3 s for each request about an element (`Uia::limit_waits`), so that one app that does not answer cannot stop the reads in all apps. Only the UIA object of Windows 8 and later (`CUIAutomation8`) can set these limits, so `Uia::connect` makes that object.

## Screen text reader

- The screen text reader runs on its own thread with a low priority: the UIA text elements of the foreground window, else the OCR of a band of the window around the field (`Windows.Graphics.Capture` and `Windows.Media.Ocr`).
- Each OCR starts a new capture of the window. The captures of the OCR and of the pixels after the caret use a WARP device, the software rasterizer of Direct3D, and not the graphics card (`window_capture.rs`).
  - On a device of the graphics card, Windows kept one surface of the window's size in the GPU memory of TypeAlike for each capture. Each OCR of a window of 900 x 520 pixels added 2.2 MB, and the memory never went back.
  - The close of the frame, the session and the pool did not free that memory. A flush, the removal of the handler of the frames and the drop of the device did not free it either (RTX 5070 Ti, Windows 11 24H2, 2026-11-13).
  - With WARP, a capture keeps no GPU memory and takes as long: 30 to 60 ms for the capture of an OCR. Each WARP device also uses about 15 MB less RAM.
- The OCR needs Windows 11, because Windows 10 draws a border around the window at each capture.
- The OCR reads the band of the whole window, also when core asks for the content of the field (`ReadArea::Content`). The read of the UIA tree also reads the whole window, whatever area core asks for (`TreeRead`).
- Before the capture, the OCR compares the UIA frame of the focused field with the frame of the window (`DWMWA_EXTENDED_FRAME_BOUNDS`, the area of a capture). The focus can be in a popup or in another window, and the frame can be empty or old.
  - The band of the window cannot hold the field (`field_miss`, the rule of the band after a capture in `band_in_frame`) when:
    - no row of the field is in the window, or
    - the middle of the field is not between the left and right edges of the window.
  - When the frame has no area, or the band cannot hold the field, the read skips the capture and gives no screen text. A frame without an area tells no place of the field, also inside the window.
  - Thus a field outside the window costs no capture of 30 to 60 ms at each read.
  - The log tells the first skip of each program in a run at the info level ("skipped the capture of the OCR"). The record gives the file name of the program, the reason, the field frame and the window frame. The log tells each later skip at the debug level. It never gives the text.
  - When Windows gives no frame of the window, the capture goes on. A failed capture then gives a warning.
- The OCR leaves out the pixels of the focused field (`Band::hide_field`), so that the typed text and the caret do not change the OCR. A field that shows its text only on the screen keeps its pixels (`FieldPixels::Read`), because they hold its text. The shell gives the reader this choice with each read.
- In a field that shows its text only on the screen and gives no caret, the OCR read also looks for the block cursor in the pixels of the field, in the same capture (`ocr::cursor_look`, `docs/core/ghost-text.md`, "Mirror and card below the caret"). A look without OCR (`ScreenSource::Cursor`, `Ocr::look_at_cursor`) captures the same band.
  - The look uses the field frame that the caret reader gives to core: the UIA frame inside the client area of the focused window (`FocusedField::visible_frame`). Core keeps a found cursor only for the frame of its look.
  - The pixels are physical pixels, one for each unit of `ScreenRect`. The sizes of a block cursor in core fit a terminal font from about 8 to 30 points at a scale of 100 %. At 200 %, only a font up to about 15 points gives a block.
  - Checked on 2026-11-26 with Herdr 0.1.18 at a scale of 100 %, in a window of 2560 x 1392 pixels (`window_of_herdr_in_front_gives_one_cursor_block`): 9 of 9 looks found one block, the cursor of the input line of Claude Code (9 x 20 pixels). A screenshot showed the cursor at that place. In a release build, a look took about 35 ms after the capture: 11 ms for the colors of the field and 24 ms for the search of the blocks.
- It stops while energy saver is on.
- When it cannot connect to UIA, it tries again at each later read.

### Window of the previous app

- Core can ask for one read of the front window of the app that the user left (`Shell::read_app_window`, `docs/core/prompt.md`, "Screen of the previous app"). The shell gives the read to the screen text reader and answers later, because the search for the window must not run on the main thread.
- The window is the first top-level window in the Z order (`EnumWindows`) whose program has the file name of the app id, in any case (`front_window_of_app`). The window must be visible and not minimized. It must not be cloaked (`DWMWA_CLOAKED`, as a window on another virtual desktop), and it must not be a tool window (`WS_EX_TOOLWINDOW`).
- TypeAlike never reads its own windows, and it reads the window of an elevated program only when it runs elevated too. Without such a window, the read gives no text.
- UIA gives no focused element in a window without the focus. Thus the field of the answer is the frame of the window (`DWMWA_EXTENDED_FRAME_BOUNDS`), and core keeps the lines of the whole window up to its budget.
- Before the read takes any text, it looks for a password field (`IsPassword`) in the UIA tree of that window (`Uia::can_hold_password_field`). When the search finds one, or the search fails, the read gives no text and does no OCR. Thus a sign-in window gives no text, also when the user left it without a key. Without UIA, the read also gives no text.
- The read gives no text when core finds that the title of the window marks a private window (`AppWindow::may_read`).
- The read then takes the visible text elements of the UIA tree of that window (`Uia::window_text`), as the read of the foreground window does. These are labels, never the values of fields.
- When core allows an OCR (`AppWindow::ocr`) and the lines of the tree hold too few words (`AppWindow::ocr_after`), the read then does an OCR of the window:
  - `Windows.Graphics.Capture` captures the window, also the parts that other windows cover.
  - It reads the band of the window around its frame, at most as large as the OCR engine takes (`OcrEngine::MaxImageDimension`), with the pixels of the field (`FieldPixels::Read`).
  - When the OCR gives no text, the lines of the tree stay.
- Of the reads that wait together, the newest read of the focused field and the newest read of a window of another app get an answer, the read of the field first (`newest_of_each_target`).
- The log gets the record `app window read answered` at the debug level: the source, the counts of the lines and the words, and the times. It never gets the text.
- Not checked on Windows yet. The checks that remain are in the pull request.

## Clipboard reader

- The clipboard reader reads the copied text on its own thread, so that the thread of the hooks never waits for it. A read can wait for the app that copied the text (delayed rendering, `WM_RENDERFORMAT`). Windows removes a keyboard hook that does not answer in time, and gives no notice.
- The main window gets `WM_CLIPBOARDUPDATE` after each copy and asks the reader for a read. The main thread keeps only the answer to the newest read (`ClipboardWatch`).
- A copy or a change of the clipboard access after a read makes its answer stale. From a copy until its answer, the controller gets no copied text.

## Watches

### Graphics card memory

- A watch on its own thread (`GpuMemoryWatch`) reads the memory of the graphics card every 5 seconds and sends each read to the main thread (`Controller::on_gpu_memory`). Core decides whether the card is full (`docs/core/settings-window.md`, "Graphics card memory").
- The budget comes from DXGI (`IDXGIAdapter3::QueryVideoMemoryInfo`, the local segment). Windows makes the budget of a background app smaller while the apps need more memory than the card has. Measured on an RTX 5070 Ti (16 GB): the budget went from 15,227 MiB to about 2.8 GB while other apps filled the card.
- The memory of all apps and the memory of TypeAlike come from the performance counters of the GPU: `\GPU Adapter Memory(luid_..._phys_0)\Dedicated Usage` and `\GPU Process Memory(pid_<id>_luid_..._phys_0)\Dedicated Usage`. The watch adds them with their English names (`PdhAddEnglishCounterW`), so that they work in each language of Windows. One read of the counters takes about 2 µs.
- The counter of all apps follows another app within half a second, and it matches `nvidia-smi`. The free memory of llama.cpp does not see other apps (`docs/llm.md`, "GPU memory").
- The card is the hardware adapter with the most memory of its own that has the counter of all apps. DXGI can list a second adapter for one card, and that adapter has no counter. When no adapter has the counter, the watch logs a warning, sends nothing and stops.
- Windows makes the counter of TypeAlike only after TypeAlike first uses the card. Until then, the memory of TypeAlike is zero, and the watch adds the counter again at each read.
- When the budget or the counter of all apps has no value, the watch sends no read.
- The log tells each read at the debug level ("read the memory of the graphics card"), and each change of the state at the info level ("the memory of the graphics card changed"). Both lines give the budget, the memory of all apps and the memory of TypeAlike in MiB.

### Energy saver

- A watch of the energy saver (`EnergySaverWatch`: `PowerManager::EnergySaverStatusChanged`) sends each change to the main thread.

### App in front

- A watch of the app in front on its own thread with a message loop (`FrontAppWatch`) sends whether the app in front is a game, and whether it shows in full screen.
- A game is a program in the game list of Windows (`HKCU\System\GameConfigStore\Children`, each entry of the kind 1 with its `MatchedExeFullPath`). Game Bar and Game Mode keep this list, which is not a documented API.
- A WinEvent hook (`EVENT_SYSTEM_FOREGROUND`) tells the thread each change of the foreground window, and a registry notification each change of the list.
- A window in full screen (`full_screen`) fills its whole monitor (`rcMonitor`) and has no title bar (`WS_CAPTION`).
- A maximized window keeps its title bar, also when the taskbar hides itself.
- The windows of the shell (the process of `GetShellWindow`: the desktop, Alt+Tab and Task View) also fill the monitor, so they do not count.
- Windows sends no event when a window goes into or out of full screen, so the thread also reads the window in front every second.
- At the start, the runtime also reads the app in front once on the main thread (`FrontApp::read`). It gives the result to the controller in `Startup`. Thus the model does not load at the start while a game or an app in full screen is in front.
- When the watch does not start, the start has no game and no full screen in front. No later change could end a stop.
- The log tells each change of the game or the full-screen state at the info level ("the app in front changed").
  - `program` is the full path of the program in front at that moment. This program is often the task switcher.
  - `previous_program` is the program at the change before that the log told, in the same form. Thus it shows the app before the task switcher.
  - When TypeAlike knows no program, the line gives `program="<none>"` and the reason (`program_missing`): no window in front, or Windows gives no path of the program.
  - `previous_program` is `"<none>"` at the first change of a run, and after a change without a program.

## Settings window

- The settings window uses WinUI 3 through windows-reactor, on its own UI thread, as the Settings app.
- It has a color icon of the Fluent UI System Icons for each page in the navigation (`assets/fluent`, the page symbol in high contrast), and a glyph of the icon font at the leading edge of each card of a setting. The About page has the question mark in a circle, because the Fluent icons have no color icon with the letter i. The Earlier writing page has the history icon (`history.png`), and the history glyph (E81C) in high contrast.
- A page shows its title and its sections. It has no summary and no search field above the sections: the search of Hugging Face is a text field with a "Search" button on the page of the search of the Models pane.
- A row of the list of apps has the icon and the name of the app, its `ToggleSwitch` and a subtle `Button` with the chevron glyph (E76C, in both icon fonts) at the trailing edge. The switch has the name "Show suggestions in <app>", and the chevron has the name and the tooltip "Change settings for <app>". A website switch has the name "Show suggestions on <host>".
- The settings and setup windows show the app icon of `TypeAlike.exe` in the title bar and on the taskbar button (`settings/window_icon.rs`).
- Each window keeps the edits that went to the controller (`TypedTexts`). A view text that is no such edit, while no edit waits, is a change of the controller, and the field shows it.
- The installers put a copy of the Windows App Runtime next to `TypeAlike.exe` (the `self-contained` feature). windows-reactor then does not use the dynamic dependency API (`AddPackageDependency`), which only Windows 11 has. The program loads this API only at its first call, so it starts on Windows 10.

## Setup window

- The setup window (`settings/setup_page.rs`) is a second WinUI window on the same thread, 720 x 720 DIPs (lower when the work area is too small), in the center of the work area of the main monitor.
- It has no resize frame and no maximize button (`settings/fixed_window.rs`), so that each step of the longest language fits without a scroll bar.
- It has Mica, the picture of each step, the chapter name, the cards of the settings window, a footnote and a footer with a gray dot for each step, the download line, Back and the accent Next button.
- The welcome step is a hero screen in the middle of the content area (the content `Border` is centered in the scroll viewer): the app logo (`assets/logo.png`, 512 px) at 96 DIPs in the center, the title at 40 DIPs semibold (title large of Fluent) and the body at 18 DIPs (body large), both centered, and the practice of Tab. The logo keeps its colors in high contrast, as the app icons of Windows do.
- The practice field is a `Border` that takes the focus (`is_tab_stop`), 520 x 124 DIPs (three lines of 20 DIP text), `CardBackground` with `CardStroke`, radius 8, padding 24 x 20. While it has the focus, its stroke is `Accent` at 2 DIPs. No WinUI control shows two text colors and refuses edits, so the field draws its text in two `TextBlock`s: the whole text at 0.5 opacity under the typed text in `PrimaryText`. It shows no caret.
  - The routing (`practice_route`, `on_preview_key_down`): Tab while a suggestion shows and Backspace go to core, and the field handles them, so the focus stays. Enter presses the default button, and Escape moves the focus to it. Shift+Tab and Tab without a suggestion pass, so WinUI moves the focus. A typed character comes from `on_character_received`, and core drops the control characters.
  - The key cap: `CardBackground`, `CardStroke` 1 DIP, radius 4, 14 DIPs semibold text. On the key down of Tab, before core answers, its stroke turns `Accent` at 2 DIPs, its text `AccentText`, and it shrinks to 0.92 (83 ms). It goes up on the key up (167 ms), at least 90 ms after the key down, or 400 ms after it without a key up.
  - The success: the key cap fades out (83 ms), and the check glyph E930 (in both icon fonts) in `Accent` at 28 DIPs grows from 0.5 and fades in one `ENTER_DELAY` later. The logo nods to 1.05 for 167 ms. The hint is keyed by its text, so the old hint fades out in 167 ms. "Try again" is the `HyperlinkButton` of `Renderer::link`.
  - The idle hint: after 4 s and after 14 s without a key while a suggestion shows, the key cap stroke turns `Accent` and it grows to 1.06, twice for 600 ms.
  - The field takes the focus one `ENTER_DELAY` after a render that shows Welcome, and after "Try again" (`ElementRef::request_focus`).
  - Narrator reads the label of the field as its name. Reactor has no announcement API, so Narrator does not hear the suggestion or the success. The hint is a plain `TextBlock`, which Narrator reads in its scan mode.
  - The Windows version is simpler than the macOS one: no caret, no letter-by-letter arrival, no bright band, no wave, no check that draws itself and no nod of the button.
- On Welcome, the language menu (`SetupView::language_menu`) is a `ComboBox` (`Renderer::picker_menu`) in the first column of the footer, where the other steps show the dots. Its automation name is its label, "Display language", and its tooltip is its description.
- Each other step shows a Fluent color picture (`assets/fluent/setup`), and the symbol of the step in high contrast (`settings/icons.rs`). The ready step shows it at 56 DIPs (glyph 48). While the model downloads or is missing (`ReadyState`), the ready step shows the picture of the model step in place of the check (`picture_step`). A step of a chapter shows it at 40 DIPs (glyph 34), with the chapter name in secondary text below it (12 DIPs above it, 4 DIPs to the title).
- The download line is in the middle column of the footer: a `FontIcon` without a name for screen readers (E896 running, E73E finished, E7BA failed, in both icon fonts) and the secondary text. A failure shows the icon and the text in `ThemeBrush::SystemCritical` at full opacity. The line is keyed by its state, so the old line fades out in 167 ms (`exit_fade`) and the new one shows at once.

### Step dots and motion

- An accent pill covers the dot of the step that shows, and the dots after it move away by the width that the pill adds, so the gaps between the dots stay the same. Welcome and the ready step show no dots.
- When the step changes, the pill and the dots slide to their new places (translation transitions).
- The content of each step has the key of its step (`step_key`), so a new step gets a new scroll viewer. It slides in by 40 DIPs, and the step before fades out.
- The parts of the step (picture, chapter name, title, body, practice, sections, footnote) are each in a `Border` with opacity and translation transitions of 250 ms. The page keeps how many parts show (`Reveal`). WinUI animates only a change of a shown element, so the first render shows each part hidden, 8 DIPs low. Then a chain of `set_timeout` ticks shows one more part 40 ms after the step shows, then each 40 ms. The check of the ready step grows from 0.8 (`scale_transition`, 333 ms) in place of the rise, only when the model is ready. When the model becomes ready while the ready step shows, the check is small and hidden for one render (`CheckLanding::Waiting`), then lands 40 ms later (`SetupMessage::CheckLands`).
- The intro plays on the first render of a `SetupPage` when `SetupView::opening` is `Opening::Intro`. It ends 1.4 s after the window opens. The times are from the window open, and the transitions use the default easing of WinUI:
  - 150 ms: the logo fades in (300 ms), grows from 0.7 (`scale_transition`, 550 ms) and rises from 16 DIPs below its place (550 ms).
  - 260 ms, 330 ms and 400 ms: the title, the body and the practice fade in and rise 12 DIPs in 300 ms.
  - 560 ms: the last word of the start text types itself, 60 ms a letter (`PracticeArrival`). 200 ms after the last letter, the suggestion fades from 0 to 0.5 (250 ms), and the key cap grows from 0.85.
  - 1100 ms: the footer, with Start setup and the language menu, fades in over 300 ms (`INTRO_FOOTER_WAIT`). Its controls work while it is hidden, because an element at opacity 0 still takes input.
  - A later arrival of the practice, such as after a pick in the language menu or after "Try again", only fades in the suggestion.
- The check of the ready step keeps its landing: it grows from 0.8 in 333 ms and does not rise.
- A key press (`on_preview_key_down`) or a click (`on_pointer_pressed`) on the root of the window shows all the parts and the whole practice at once (`SetupMessage::SkipIntro`), and does not mark the event as handled, so the key then goes to the practice field. Each key or click also starts the wait of the idle hint again. The parts then finish their last transition.
- With the animation effects of Windows off (`SPI_GETCLIENTAREAANIMATION`), the step and all its parts show in their place, there is no intro, and the practice changes at once.
- A press of a button in the 350 ms of a change of the step does not count, so a double click goes one step.

## Other services

- The physical cores of the CPU and their efficiency classes (`cpu_cores`).
- The spelling dictionaries (`WindowsDictionaries`, `SpellingDictionary`): the languages of the user are `GlobalizationPreferences::Languages`, and the languages with a dictionary are `ISpellCheckerFactory::SupportedLanguages`. The controller opens an `ISpellChecker` for each language that it picks, on the main thread in the multithreaded COM apartment. `ISpellChecker` gives no completions, so only letters that are a whole word count as the start of a word. The guesses of a word (`guesses`) are the words that `ISpellChecker::Suggest` gives.
- Windows has a spell checker only for the languages that the user added in Time & language. It does not use Hunspell files in `%APPDATA%\Microsoft\Spelling` as a new language.
- The downloaded dictionaries (`typealike_dictionaries::HunspellDictionaries`, the `DictionaryHub` of core): Hunspell dictionaries from `wooorm/dictionaries` on GitHub at a pinned commit, in `%LOCALAPPDATA%\TypeAlike\Dictionaries\<language>`.
  - Each file must have the size and the SHA-256 digest of the catalog (`catalog/pinned.rs`, from `make_catalog.py`). The files go to `<language>.part` first, and the folder gets its name when each file is right.
  - A worker thread reads each dictionary with `spellbook` (8 ms and about 4 MB for Spanish), so a read never delays the hooks. A check takes about 2.5 µs.
  - Hunspell gives no completions either, so only a whole word counts as the start of a word.
  - The guesses of a word come from `spellbook` without its guesses of letter groups (n-grams), which take longer and differ from the word in more than one edit.
- A web page of the About pane opens in the default browser through `ShellExecuteW` (`web_page.rs`), on a thread of its own in the multithreaded COM apartment, so that the start of the browser never delays the hooks.

## Autostart

- The General pane writes the `TypeAlike` value in `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`. It starts the program that wrote it.
- To turn it on also removes the `TypeAlike` value in `...\Explorer\StartupApproved\Run`, so a stop from Task Manager does not stay (`typealike_windows::StartupEntry`).

## Suggestion log

- With the `suggestion-log` feature, `suggestion_log` writes these records:
  - `read the screen`: the id, the source and the lines of each screen read, with the time that it waited for the reader (`waited_ms`) and the time of the read (`duration_ms`). `cursor_blocks` is the count of the blocks that the look at the cursor of the read found, when the read looked.
  - `read the window of the previous app`: the id and the source of each read of the window of the app that the user left, with `waited_ms`, `duration_ms`, and the counts of its `lines` and `words`. It holds no text.
  - `showed the ghost text` and `showed a fix`: the text of each draw at the caret or in the mirror, with its wrapped lines, and the kind and the frame of the anchor of the mirror.
  - `redrew the ghost text` and `redrew a fix`: the text of each redraw of a ghost text that stays after the keys (`redraw_ghost`), with the part that the user typed or Tab took (`taken_part`), drawn clear.
  - `Tab inserted text`: the text that Tab types, and the number of characters that it deletes first.
  - While the field can hide the typed text, the records of the ghost text and of Tab hold "•" for each character (`GhostView::logged_text`, "Input that a terminal does not show" in `docs/core/ghost-text.md`).
  - `Tab went to the app`: a Tab that took no suggestion, with `ghost_at_key` (`Shown` or `Hidden`), whether a ghost text showed when the Tab came (`docs/core/typing.md`, "Tab"). It holds no text.
  - `hid the suggestion`: the rule of core that hid the suggestion of the newest completion (`rule`, `HidingRule` in `docs/core/suggestions.md`).
  - `drew no ghost text`: the reason of core why the answer of a completion with text shows no ghost text, when no rule hid it (`reason`, `NoGhostReason` in `docs/core/suggestions.md`). As the other ghost records of Windows, it names no completion. With `SuggestionEnded`, `ended_by` is the event that ended the suggestion, when core knows it (`SuggestionEnd`).
  - `suggestion ended`: what became of a suggestion that had a ghost text, with the fields of macOS (`docs/macos.md`, "Suggestion log"). As the other ghost records of Windows, it names no completion.
  - `copied from the prompt`: which parts of its prompt a completion copied, with the fields of macOS (`docs/macos.md`, "Suggestion log"). It names no completion.
  - `the read of the screen waits` and `the wait of the read ended`: the longer wait of a user who clicks around, with the fields of macOS (`docs/macos.md`, "Suggestion log").
  - `ended the search for a terminal`: the fields of macOS (`docs/macos.md`, "Suggestion log"). It never comes now, because the platform reports no window without a field.
  - `built a preface`: what a new preface of a session is made of, with the fields of macOS (`docs/macos.md`, "Suggestion log").
  - `resource usage`: the resources of the process when TypeAlike starts, then each minute (`RECORD_INTERVAL`, a window timer), and after each model load. It holds numbers only.
    - `private_mb` is the memory that only the process uses, which Task Manager shows. `working_set_mb` and `peak_working_set_mb` are the working set and its highest value since the start (`GetProcessMemoryInfo`). A megabyte has 1024 × 1024 bytes.
    - `user_cpu_s` and `system_cpu_s` are the CPU times since the start (`GetProcessTimes`). `cpu_percent` is the percent of one core since the record before, so it can be above 100. The first record of a run has none (`CpuWindow`).
    - `uptime_s` counts the seconds since the start. The record has no thread count and no GPU memory.
    - The other fields count the items that core keeps in memory, as on macOS (`docs/macos.md`).
