# macOS platform

What `typealike_macos` does. All FFI. The look is in `.claude/rules/macos-ui.md`.

## Parts

- Event tap.
- Accessibility (AX) for the caret, the text around it, the field labels (`AXTitle`, else the text of `AXTitleUIElement`, `AXDescription`, `AXPlaceholderValue`, `AXHelp`) and the host of the web page.
- The window title is the `AXTitle` of the AX window of the field. Chromium browsers give their accessible title there, with the private window mark ("Google Chrome (Incognito)"). Safari gives ", Private Browsing".
- When that window gives no title or an empty title, the window title comes from the `AXTitle` of the field when its role is `AXWindow`. Else it is the `AXTitle` of the focused window of the app in front (`AXFocusedWindow`). Zed and Mac Catalyst apps, such as Home Assistant, focus an element without a window. The in-cell editor of Excel has a window without a title. The OCR uses the same window title.
- The static text of the focused window, else the OCR of a band of the window around the field (`ScreenCaptureKit` and Vision, only with the Screen & System Audio Recording permission).
- Overlay panel.
- The mirror, for a field that gives no caret through AX (the editor of VS Code while its screen reader mode is off: an empty EditContext element, the editor of RSCode, the terminal of Ghostty, and Herdr).
- CGEvent injection.
- Menu bar extra: the robot of the logo as a template image, and a yellow image while a stop of the Energy saving pane applies (`docs/icons.md`).
- Settings window: a sidebar of the panes, each with its symbol on a colored tile, as in System Settings. The Earlier writing pane has `clock.arrow.circlepath` on a teal tile (`systemTealColor`). A page shows only its sections, with no summary and no pinned search field: the search of Hugging Face is a text field with a "Search" button on the page of the search of the Models pane. A row of the list of apps has the icon and the name of the app, its `NSSwitch` with the name "Show suggestions in <app>" for VoiceOver, and a borderless `chevron.right` button with the name and the tooltip "Change settings for <app>".
- Setup window.
- Spelling dictionary.
- Web pages of the About pane: `NSWorkspace` opens them in the default browser.
- Quit: `NSApplication::terminate` ends the process, so the event loop never returns to `main`. Thus the runtime logs `TypeAlike quits` with its reason just before it.

## Permissions

- TypeAlike needs Accessibility access (`cargo run` from a terminal: grant it to the terminal app).
- Without it, TypeAlike starts without the event tap, shows no prompt of macOS, opens the permission step of the setup (`Controller::on_missing_permission`), and reads the permission every second (`AXIsProcessTrusted`). It starts the tap when the user gives the permission, with no restart.
- "Give access" first runs `tccutil reset Accessibility|ScreenCapture <bundle id>` (`permissions::ask`), because a build with an ad-hoc signature (a release before 0.7.0, a build from the source code) changes its signature, and macOS refuses the grant of an older build while System Settings shows it on. Then the prompt of macOS adds TypeAlike to the list again.
- A program without a bundle (`cargo run`) skips the reset.
- Each activation of TypeAlike reads the permissions again.
- Each activation of an app also reads the Accessibility permission while the event tap runs. When the user removed the permission while TypeAlike runs, TypeAlike removes the tap and waits for the permission as at a start without it.
- The OCR also needs Screen & System Audio Recording, which `cargo run` also takes from the terminal app.
- The runtime calls `Controller::on_launch` in the first pass of the run loop, before it waits for the Accessibility permission.

## Screen reads and watches

- The screen reads run one at a time on a dispatch queue with a low priority.
- The read of the front window of an app without the focus runs on the same queue ("Window of the previous app").
- The block of that queue never returns, so each read drains its own autorelease pool.
- An observer of Low Power Mode (`EnergySaverObserver`: `NSProcessInfoPowerStateDidChangeNotification` on the main queue) gives each change to the runtime.
- At the start, at each activation of an app and at each change of the space, the runtime reads whether the app in front shows in full screen (`full_screen`): the presentation options of the active app (`currentSystemPresentationOptions`) have `FullScreen` or `HideMenuBar`.
- At the start and at each activation of an app, the runtime reads whether the app in front is a game (`game`): its `Info.plist` has `public.app-category.games` or a genre that ends with `-games` in `LSApplicationCategoryType`, the key that Game Mode uses.
  - An app without `LSApplicationCategoryType` is a game when its bundle path has `/steamapps/common/`, the games folder of a Steam library. Some games do not set the key.
  - The category decides when the app has one, also in a Steam library. Thus a game engine editor from Steam with the developer tools category keeps the suggestions.
  - A Steam shortcut app (a script that opens `steam://run/<id>`) is never in front. The game that Steam starts is in front, from its own bundle in the Steam library.
- The runtime gives both reads of the start to the controller in `Startup`, before the controller starts. Thus the model does not load at the start while a game or an app in full screen is in front.

## Screen text

- The read of the AX tree looks at the siblings of the focused field first, then at the siblings of each parent, up to the window. It looks at 2000 elements at most (`MAX_ELEMENTS`).
- The read skips each secure text field (`AXSecureTextField`) and its children.
- The window is the window of the field, else the focused window of its app (`FocusedField::window`). The text view of some apps, as Telegram, gives no window. Without the focused window of the app, the read of the tree gave no text there, so each session needed an OCR of the whole window.
  - When the parents of the field end before the read gets to the window, the read then looks at the rest of that window. It skips the part of the tree that it read before.
  - The OCR uses the same window for the visible part of the field.
- An element that does not overlap the window does not show. An element without area can hold elements that show, so the read looks at its children.
- A static text with a frame less than 2 pt high does not show (`MIN_TEXT_HEIGHT`). Chrome gives a static text that scrolled out of the view a frame 1 pt high at the top edge of the view.
- Chromium gives each run of a paragraph as its own static text, for example a bold word. The runs carry their own spaces. A run that wraps has a frame from the top of its first row to the bottom of its last row, with the left edge of the block.
- Two static texts of one paragraph that follow each other join into one line when the second continues the first (`continues`):
  - The second overlaps the row of the first.
  - The left edge of the second is at most 2 pt right of the right edge of the first (`MAX_RUN_GAP`). A run that wraps starts left of that edge, so it continues too.
- A paragraph is an element with the elements that it holds, such as a link, a mention or a styled word. Thus a chat message stays one line around a mention or a link, and the text after them does not start a line with a comma.
- An image of the paragraph that continues the line in the same way, such as an emoji, joins it without text (`add_image`). Thus the text after the image continues the line too.
- A line of joined texts has the texts as they are, with no added space, and the smallest frame that holds them.
- Checked on 2026-11-28 in Chrome with a made-up chat page of 7 messages, a sidebar and a row of two columns: the read gave 35 lines before and 29 after. A link, an emoji image and a word with `tabindex` no longer started a line. The row, the sidebar and each author and time stayed apart. Chrome already joins a plain `<span>`, `<b>` and `<i>`.
- An element with the button role, such as a mention with `role="button"` or a `<button>`, gives no static text. Thus its text is not on the line, and the line breaks at its place.
- A static text that does not show never joins. The static texts of two elements where neither holds the other never join, such as two cells of a row or a sidebar beside a chat.
- A static text with the frame of the static text before it is a copy and does not join, because the tree of an Electron app gives each text twice.
- The OCR uses the visible part of the field: the part of the field frame in the frame of its window (`FocusedField::window`). A text view that scrolled can have a frame taller than its window, for example in TextEdit.
- The OCR captures the window of the app that holds the middle of the visible part. It reads a band from 600 pt above the visible part to 600 pt below it (`BAND_POINTS`).
- Two windows of one app can have the same frame. Of the windows that hold that point, the OCR captures the window with the longest title that starts the window title, else the first one (`picked_window`). Chrome gives its name after the title of the page only in the AX title.
- When the frame of the AX window is unknown, or the field has no part in it, the OCR uses the full frame of the field.
- An OCR of the field (`ReadArea::Field`) reads only the visible part of the field: the focused pane of a split of Ghostty, or the whole window of Herdr.
- An OCR of the pane around a cell (`ReadArea::PaneAround`) captures the window, finds the pane in its pixels and reads only the part of the image with that pane (`Capture::pane_around`, `docs/core/prompt.md`, "Pane of a terminal"). When the pixels show no pane, the OCR does not run and the read gives no text.
- An OCR of the content (`ReadArea::Content`) reads only the part of the window that holds the content of the field (`content_frame`, `content_position`). The read looks at 64 elements at most on the way up from the field to its window (`MAX_CONTENT_DEPTH`).
  - A read of the tree keeps the same part (`area_frame`, `capture_area`). An element outside of that part gives no lines, and the read skips its children.
  - The content is the outermost web area above the field: the page of a browser tab, without the tabs, the address bar and the bookmarks bar. A field in a frame of the page gets the whole page.
  - An editor that is one web page, as VS Code or Notion, has a web area that fills its window, with its sidebar inside. Then the content is the outermost element between the field and the web area that is at least 40 pt narrower than the web area and at least half as tall (`pane_in_web_area`, `MIN_PANE_MARGIN`, `MIN_PANE_HEIGHT_SHARE`), such as the page beside the sidebar.
    - The web area fills the window when its left edge and its width are within 2 pt of the window, and only the title bar (32 pt at most) is above it.
    - The field itself is never the pane, and a short box around the field, such as the row of a composer, is not a pane. A field in a page without a sidebar keeps the whole web area.
    - The editor and the panel below it are one pane beside the sidebar of VS Code, because the panel alone is less than half as tall as the web area.
    - A column in the middle of a page without a sidebar also counts as a pane.
    - The rule uses only frames, so it applies to any app with such a web area. A browser page below the bars of the browser does not fill its window, so it stays the content.
  - Else it is the nearest pane of a split group above the field, such as the editor of Notes without its toolbar, its sidebar and its list of notes.
  - A field that is itself a web area, such as the body of an email in Mail, gets no content. A field without such an element above it, such as the in-cell editor of Excel, which has no parent in the tree, also gets none. The OCR then reads the window.
  - The band is then from 600 pt above the field to 600 pt below it in that part, and as wide as that part.
- Measured on 2026-11-08 at the fast level, in Chrome with a test page that draws its text on a canvas, in a test note and in a new Excel workbook:
  - Chrome: 19 lines in a normal window and 18 in an Incognito window, 5 of them in the page. The other lines were the tab, the address bar, the Incognito mark and the 10 items of the bookmarks bar, and 11 of them went into "Above the field". With the crop, the OCR read the 5 lines of the page, and the prompt kept the 4 test lines.
  - Notes: 19 lines, 4 of them in the note, which the prompt does not show. The prompt showed 13 lines of the toolbar, the sidebar and the list of notes, and the last line above the field was the preview of the same note in the list. With the crop, the OCR read only the 4 lines of the note, and the prompt showed no screen line.
  - Excel: 70 lines, about 36 of them of the ribbon and the toolbar. The crop does not change it.
- The OCR keeps the lines of its last read, and reads again only when the pixels of the band change (`pixels_hash`). The pixels of the field do not count, so that typing does not start a new OCR.
- In a field that shows its text only on the screen, the OCR reads the text of the field, so its pixels count. Thus a new answer in a terminal starts a new OCR.
- In a field that shows its text only on the screen and gives no caret, the OCR read also looks for the block cursor in its capture (`cursor_look`, `docs/core/ghost-text.md`). A look without OCR (`look_at_cursor`) captures only the band around the field.
  - A window without a field gets the same looks, in a capture of the whole window ("Fields").
  - The OCR read gives that look to core right after the capture, before Vision reads the text (`Delivery::CursorLook`). Then the answer of the read gives the same look with the text.
  - The look takes one pixel for each point of the field: the top left pixel of the point (`field_pixels`). It reads the order of the color bytes from the alpha and the byte order of the image (`ChannelOffsets`).
  - The pixels and the search for the blocks took about 14 ms for each capture of a Herdr window of 1512 x 882 pt in a release build, on the queue of the screen reads.
- Solid block cursor in the OCR:
  - Vision takes a solid block cursor for a part of the text beside it. The frame of the line then holds the block, and sometimes the text gets a "|", a "_" or a "1" for it.
  - Thus the OCR read paints each solid block of the look over with the color at its right, before Vision reads the capture (`Capture::with_covered_cursors`, `ocr/cursor_cover.rs`).
  - A block with a letter in it stays, because Vision reads that letter. A placeholder and a cursor inside the text thus give the same lines as without this step.
  - The look takes one pixel for each point, so it can miss one column or row of pixels at each side of the block. The paint also covers up to one point more on each side, but only columns and rows of one color. A letter that touches the block stays.
  - The hash of the pixels comes after this step, so a cursor that blinks after the text starts no new OCR.
  - Measured on 2026-12-29 with 1152 made-up terminal images (Menlo, SF Mono and Monaco, 1 and 2 pixels for each point, dark and light) through the code of the read and Vision:
    - Cursor right after the text: the session gets the right text in 175 of 192 images, against 51 without the paint.
    - Cursor one space after the text: 175 of 192, against 89. This count also holds the new limit of the space at the end (`docs/core/prompt.md`, "Field that hides its text").
    - Most of the other images give no text, because Vision reads the prompt mark and a text of one letter as one word (">a"). In 3 images of each group, Vision reads the last sign wrong, as "l" for "|".
    - Cursor on a letter, on a space in the text or on a placeholder (768 images): no image gives text, against 3 without the paint.
  - The paint took 2 to 4 ms for a capture of 1512 x 882 pt with 2 pixels for each point.
- The OCR reads at the accurate level of Vision, because the fast level reads only 6 languages (`recognize`, `docs/core/prompt.md`, "Level of the OCR").
- Vision loads the model of the accurate level at its first recognition in a process. In a new program, such as a new build, the first load took 24 to 53 s. Each later process of that program took about 75 ms. A screen read waits for the load only in the first second after the start of the helper.
- Vision has no time limit for a recognition, and no call that stops a recognition or resets the state of Vision. Thus Vision runs in a helper process (`ocr/helper.rs`): TypeAlike starts its own program with `--ocr-helper` (`OCR_HELPER_FLAG`). The `main` of the bin looks for the flag first, before the log and the lock of the single instance.
- TypeAlike captures the band and hashes its pixels. Then it sends the pixels and their layout to the standard input of the helper, and gets the lines or the error of Vision from its standard output (`ocr/frame.rs`). Each message is a frame: a length of 4 bytes, then the payload.
  - The helper makes an image in the device color space from the pixels. Its standard output carries only frames.
  - The helper runs at the utility priority, as the queue of the screen reads does.
  - When its standard input ends, the helper ends at once, also while a recognition hangs. Thus no helper stays after TypeAlike quits.
- The recognitions run one at a time (`Recognizer`, `ocr/recognizer.rs`), and the read waits at most 4 s for each (`RECOGNITION_DEADLINE`). The deadline is shorter than the deadline of a screen read in core (5 s, `docs/core/prompt.md`, "Screen reads"). Thus the read answers without lines, and core keeps the lines of the tree.
- A read waits for the warm-up of a new helper at most until 1 s after the start of that helper (`READY_WAIT`). This wait counts in the 4 s. Then each read answers without lines at once (`Busy`), until the helper is ready.
  - All screen reads use one queue, so a longer wait also stops the reads that need only the tree.
  - A start with the models on the disk takes 0.1 to 0.9 s, so the read after an unload still gets its lines.
- At its start, each helper recognizes the letters "HI", drawn as black bars in a small image, so that Vision loads the model of the accurate level. A blank image does not load the model that reads the letters. Then the helper tells that it is ready.
  - When this recognition takes 5 s or longer (`COMPILE_TIME`), macOS compiled the models. Then the helper tells that it is ready and starts one more process of TypeAlike (`--ocr-helper --other-scripts`). That process recognizes one Arabic and one Devanagari word, so that macOS compiles the models of these scripts now, and then it ends ("Models of the scripts" below). The helper answers reads during this compile.
  - That process also ends when the helper ends, because its standard input closes, and at the latest after 2 min (`HUNG_LIMIT`). TypeAlike tells core nothing about it, and no record of the suggestion log holds its CPU time.
  - Until that compile ends, a read with a line that Vision takes for one of these scripts can run past its deadline.
  - A start with the models on the disk starts no such process.
  - The first helper starts when the controller asks for the warm-up (`Shell::warm_up_ocr`, `docs/core/prompt.md`, "Level of the OCR").
  - TypeAlike tells core the end of the warm-up (`Delivery::OcrWaitEnded`) when the helper is ready or stops, and at the latest after 2 min (`HUNG_LIMIT`), also when the helper hangs. Each later helper also tells it. Then the session reads the screen again at its next key when its last read got no answer of Vision (`docs/core/prompt.md`, "Level of the OCR").
- When a recognition runs past its deadline, the read answers without lines (`PastDeadline`), and `Recovery` (`ocr/recovery.rs`) decides what happens next:
  - The helper keeps the recognition, because it can wait for a load of a model. The first load of a new program took up to 53 s, and a second load after the warm-up took 31 to 42 s.
  - Until the late recognition ends, each read answers without lines at once (`Busy`). A capture and a look at the block cursor still run, and the look still goes to core before the answer. When the late recognition gives lines, its answer ends the wait between two starts.
  - When the late recognition ends, also with a failure or a stop of the helper, TypeAlike tells core with the same delivery as for a warm-up (`Delivery::OcrWaitEnded`). Its lines go away, because the screen can show something else by then.
  - When the late recognition runs for 2 min (`HUNG_LIMIT`), TypeAlike kills the helper at the next read. The same limit applies to the warm-up of a helper.
- TypeAlike starts a new helper at the next read after a kill, and after the helper stopped by itself.
- After a failed recognition, TypeAlike starts a new helper at once, so that it warms up before the next read. The read that failed answers without lines.
  - macOS keeps the compiled models of Vision for an app in `~/Library/Caches/<bundle id>/com.apple.e5rt.e5bundlecache`. When that folder goes away while the helper runs, each later recognition in that helper fails (`TextRecognition.CRImageReaderError`, code 1). Checked on 2026-12-29 with a cache folder of its own: 6 of 6 reads failed, in 30 to 220 ms, also reads of images that the helper read before. Only a new helper compiles the models again.
  - An image can also fail in a helper that works. Thus TypeAlike starts at most one helper in 1 min after failures, also when Vision answers between them. A start with the models on the disk takes 0.1 to 0.9 s.
  - While that wait runs, each read still tries Vision. A failure takes little time, and an answer shows that Vision works again.
- Between two starts without an answer of Vision, TypeAlike waits at least 1 min. The wait doubles with each start, up to 30 min. Without a helper, each read answers without lines at once (`WorkerStopped`). An answer of Vision ends this wait.
- The helper gives the domain and the code of the error of a failed recognition, and the domain and the code of the first error under it (`VisionError`). TypeAlike writes them to the log with a warning. The error under it often tells the cause.
- Before the helper, Vision ran in the process of TypeAlike. In 4 days of use, the OCR stopped for the rest of a run on 3 days. Once, a recognition past its deadline did not end in 6 hours, so each read was `Busy`. On other days, each recognition failed in about 12 ms for hours. A kill ends a recognition that hangs, and a new process has a new state of Vision.
- Measured on 2026-12-15 on an Apple M5 with a debug build and made-up frames:
  - The first helper of a new build was ready after about 32 s, the first load of the model. A later helper was ready after 0.10 s.
  - A request of 21.3 MB (3024 x 1764 pixels, BGRA) got its answer in 0.09 to 0.24 s.
  - The footprint of the helper was 51 MB after the warm-up and 109 MB after the first large request. The process of TypeAlike no longer loads the model of Vision.
- When a stop unloads the suggestion model, TypeAlike also ends the helper to free its memory (`Shell::unload_ocr`): the idle timeout, a pause, the energy saver, a game or an app in full screen after its delay, and a full graphics card (`docs/core/settings-window.md`).
  - The reads that core asked for before the stop come first. When a later read already waits, the helper stays.
  - The next read that needs Vision starts a new helper at once, without the wait after a failure. This read takes longer by the start of the helper. Core starts no new warm-up.
  - macOS sometimes loads the accurate model again for a later start of the same build, which takes about 25 s. Then the reads get no lines of Vision until the load ends (`Busy`), and none of them waits longer than 1 s. After the load, the session reads the screen again at its next key.
  - Measured on 2026-12-26 on an Apple M5 with a release build and made-up captures of 3024 x 1764 pixels with 40 drawn lines, while other programs ran:
    - The footprint was 126 to 150 MB during 36 reads in two runs. After the last read of one run, it fell to 106 MB in the first minute, 83 MB after 80 s and 59 MB after 160 s, and it stayed there up to 16 min. In the other run, it was 117 MB after 2 min and 49 MB after 4 min. The shortest idle timeout is 15 min.
    - 20 starts took 0.23 to 0.34 s up to the first answer. The first read after 16 min without a read took 0.50 s in the same helper.
- Vision makes each other recognition of the process wait for the load of the accurate model. Measured on 2026-11-28 on an Apple M5 with a test program and made-up captures:
  - The first accurate load of a new program took 23.7 to 27.9 s. A rebuilt test program at the same path paid it again in one run, but not in a run on 2026-12-03. Thus each new build and each update of TypeAlike likely pays it once. During it, a fast read on another queue waited 27.5 s. `ANECompilerService` used 20 to 24 s of CPU for that load, and the program 3.2 s.
  - In a later process, the warm-up image took 77 to 80 ms (median of 5 processes, quiet computer), and 247 ms with `taskpolicy -b`. This is the time without OCR after the first answer that needs one, also for a capture of a Herdr window of 1512 x 882 pt.
  - The footprint of a test process with 5 captures was 132 MB after 50 fast reads and 181 MB after 50 more accurate reads. Thus the accurate model adds about 50 MB.
- Models of the scripts: Vision has a model for each group of scripts (`cr_tr_model_*` in `TextRecognition.framework`), besides the models for the detection (`cr_td_model`) and the orientation (`cr_orientation_model`) of the lines. Checked on 2026-12-29 on an Apple M5 with made-up images and a cache folder of its own:
  - The letters "HI" compile 3 models: detection, orientation, and Latin with Cyrillic. That took 30 to 36 s.
  - An image of 56 lines of code compiled the models of Arabic and Devanagari, which took 37 s. Vision can take a part of a capture for another script. Images of 6 to 211 lines of plain English text compiled none.
  - An image of 120 x 60 points with one Arabic and one Devanagari word starts the same two compiles. After them, the image of code took 0.3 to 0.5 s. With the models on the disk, the image takes 35 to 160 ms and adds about 5 MB to the footprint.
  - The models of Korean, Thai and Chinese with Japanese need no long compile: the first images that used them took 0.1 to 0.5 s.
  - The compiled models belong to one program file. Another build of TypeAlike compiles all of them again, also when the cache folder has models.
  - In 2 runs without compiled models, the helper was ready after 30 s, and the process for the two words ended 34 to 45 s later. In that time, 45 reads of images of 6 and 30 lines gave all their lines, in 0.09 to 0.35 s. Thus the compile in another process does not delay the text in the Latin script.
  - When the helper ends during the compile of the Arabic and the Devanagari model, the next start finds the other models on the disk. Then it starts no process for the two words, and a later read can still wait for these models.
  - One of the 2 compiles after the cache folder went away while a helper ran gave models that lost lines. An image of 6 lines gave none, and one of 211 lines gave 67, also in each later helper. The next compile, for another build, was right again. The cause is not known, and TypeAlike does not see it.
- Some captures load a second model after the warm-up. Measured on 2026-12-03 on an Apple M5, one run of each, each run in a new program at a new path, with made-up images of 3024 x 1750 pixels in the format of a capture (BGRA):
  - A warm-up with an image of the size and the format of a capture gave no gain. After the small warm-up and after the large one, the first read of 6 drawn lines took 0.09 s. Thus the warm-up keeps its small image.
  - The same was true for 76 drawn lines in two columns (0.23 s and 0.21 s) and for 30 lines across the whole width (0.58 s and 0.32 s). Spanish lines also took 0.09 s after the small warm-up.
  - An image of 2400 "HI" glyphs in a grid loaded a second model after each warm-up: 31.6 s in the Rust test, and 42.5 s and 34.0 s in Swift. The next read of it took 0.6 s.
  - Thus the content of a capture, not its size, can start a second load. Drawn English and Spanish text started none.
  - A read that waits for a second load ends at the deadline (`PastDeadline`). The helper keeps the load, so the reads are `Busy` until it ends. It is not known whether a kill stops the load. If it does, a kill at the deadline lets each next helper start the same load and get the same kill.
  - The cause is a line that Vision takes for another script ("Models of the scripts").

## Fields

- One event reads the focused field at most once (`AppKitShell::surroundings`). Core asks for the field up to 8 times in one event, and each read is many AX queries on the main thread. The next event reads the field again, and so does a call after `Shell::refresh_focus` or `Shell::wake_field_text` in the same event.
  - The class of the focused field (`Desktop::field`) follows the same rule (`AppKitShell::field_class`). Core asks for it more than once in some events, as the first key of a session and the settle of the input.
  - Without this rule, most reads of the field came some milliseconds after a read of the same field.
- Another window of the same app is another place, as another app is (`FocusTracker::refresh`, `FocusedPlace`). Each key and each settled input compares the focused window of the app (`AXFocusedWindow`) with the window of the look before. Each tab of a macOS tab bar is a window, so Ghostty has a window for each of its tabs.
  - In an app that gives no caret (`gives_no_caret`), another focused element is also another place, because each pane of a split window of Ghostty has its own element.
  - Then core ends the session and drops the screen text (`FocusChange::Changed`), so the first prompt in the new tab has no text of the tab before.
  - The titles do not count, because a program in a terminal changes the title of its tab. The frames do not count, because two tabs have the same frame.
  - A read that gives no window or no element tells nothing, so the look before stays.
  - In other apps, the focused element does not count. A web page can build its field again while the user types, and that is no other place.
  - An app that draws its tabs or its panes in one window and one element looks the same in each of them, as Herdr does. There a shortcut that changes the tab keeps the old screen text until the next read. A click drops the screen text in each app.
- Chromium browsers and Electron apps build the AX tree of their web content only after an assistive app asks for it. When an app comes to the front, the focus tracker sets `AXEnhancedUserInterface` on a Chromium browser and `AXManualAccessibility` on any other app (`wake_web_accessibility`).
- An Electron app that still starts answers that request with `CannotComplete`, and then it builds no tree. Thus the tracker asks again at each key and each settled input until the app answers (`FrontmostApp::is_web_content_asleep`). The request waits at most as long as the other AX queries (`bound_queries`).
- Word builds the text area of a document only after an assistive app reads the tree of its window. Until then, the focused element is an `AXSplitGroup` and the page is an empty `AXLayoutArea`. Word refuses `AXManualAccessibility` and `AXEnhancedUserInterface` (`AttributeUnsupported`, `NotImplemented`), and they do not help.
  - About 2 s after a read of about 120 elements, 6 levels deep, the focused element becomes an `AXTextArea` with its text, its selection and the bounds of its caret. Each new document window needs its own read.
  - Thus `Shell::wake_field_text` reads the tree of the focused window once for each window (`FocusTracker::wake_field_text`, `window_tree`): breadth first, at most 200 elements, 8 levels and 100 ms on the main thread. It reads the role and the children of each element. A walk of Word took 17 to 24 ms.
  - The walk skips the elements in a popover (`AXPopover`), because a popover can close when an assistive app reads its tree, as the event popover of Calendar does.
  - The walk runs at the settled input, not in the event tap, so it never delays a key.
- Some apps report their window as the focused element while a text field in it has the focus, as RSCode, which uses the AccessKit library. Then the focused element is the text field below that window that says it has the focus (`field_in_focused_window`, `FocusedElement::find`).
  - Such a field has the role `AXTextArea`, `AXTextField` or `AXComboBox`, a true `AXFocused` and a text range. The search is breadth first, at most 64 elements, 8 levels and 20 ms, without the elements in a popover.
  - The same walk also tells whether the window holds a password field ("A focused element without text" below), so that a key needs one walk and not two. A text field with the focus wins, also when a password field comes before it in the tree.
  - The walk costs two AX queries for most elements: the role, then the children. The subrole, the focus and the text range are read only for the roles of a text field. When the walk knows 64 elements, it reads no more children.
  - One query for all attributes of an element (`AXUIElementCopyMultipleAttributeValues`) would also read the children of a popover, because the role comes with the same answer. Thus the walk does not use it.
  - When no field below the window says it has the focus, the window stays the focused element. It then gives no field text and no field frame, and TypeAlike does not read the whole window as if it were a field.
  - Such a window counts as a window without a field (`Surroundings::is_window_without_field`, `FocusedElement::is_window_without_field`). Core then looks in its pixels for a terminal that the app draws there (`docs/core/ghost-text.md`, "Terminal that an app draws in its window"). All of these conditions apply:
    - It is a standard window (`AXStandardWindow`), so no sheet and no dialog.
    - It gives no text range and no caret. The window of an app that gives its caret, as Telegram, keeps the ghost text at that caret.
    - The search ended in time and found no password field.
    - The app is a regular app (`NSApplicationActivationPolicy`). The sign-in windows of macOS belong to apps that are not.
  - The window of an app that gives no caret (`gives_no_caret`, as Herdr) needs no search and stays the focused element.
  - One event searches once (`FocusTracker::focused`). The class, the text, the caret and the frame of the field share the answer. The read of the screen searches again on its own queue (`focused_field`). That search delays no key, so it has 100 ms (`MAX_READ_SEARCH_TIME`). A search that ran out of time does not tell that the window has no field, so the look at the cursor would give no pixels.
  - A look at the caret after a key uses the answer of the newest event that searched, without a search of its own (`FocusTracker::look`, `FocusedElement::element_for_look`). The app must still report the same window, and a found field must still say that it has the focus. Else the look searches.
  - This is safe because a look decides only where the ghost text shows. Each key and each settle of the input search again before they decide whether the field takes text, and no answer about a password field stays between events. When a field gets the focus between a key and its look, the ghost text shows at the next search.
  - The rules for a password field and for a control also apply to the field that the search finds.
  - RSCode (`com.rokartur.rscode`, a code editor) is such an app. It builds its tree about 2 s after the first read, so its first keys can still go to the window. Its editor gives its text and its selection, but empty bounds for each range. Thus its ghost text shows in the mirror next to the editor.
  - In a test of RSCode 1.151.0 on 2026-12-23 with made-up files, the editor was element 23 to 26 of the tree. A search took 1 to 2 ms, and the first search of each test process took 31 to 65 ms. The text before the caret was right after arrow keys, after typed text and in a file of 4,000 lines.
  - In RSCode 1.151.0.6 on 2026-12-26, the editor said that it has no focus, also after a second click and after typed text. Thus the search found no field there, and the editor got no ghost text.
  - The find box, the search panel, the command palette and the terminal of RSCode give no field with the focus. The terminal gets its ghost text at its block cursor, and the other places get none.
- Each look at the caret also gives the frame of the focused field.
- A look does not tell what follows the caret yet (`AfterCaret::Unknown`), so core uses the text that the session read at its start.
- A field whose app does not answer the read of its subrole in time (0.1 s, `AXError::CannotComplete`) counts as a password field.
- A focused element without text that holds a password field below it is an excluded field (`hides_password_field`, `Field::Excluded`). Without text means no text range and no `AXValue`.
  - A sign-in dialog of macOS (`com.apple.SecurityAgent`) gives the focus to its `AXWindow` for some seconds before its `AXSecureTextField` gets it. Until then, the typed keys of a password could go into prompts.
  - The password field can come into the tree after the window gets the focus. Thus the search runs at each classification of the field, not once for each window. A key before the password field comes into the tree still counts as a key in an open field.
  - The search (`FocusedElement::holds_password_field`, `window_tree`) uses the password rule of the screen text (`is_password_field`): breadth first, at most 64 elements, 8 levels and 20 ms, without the elements in a popover. It runs in the event tap, so it has a lower limit than the walk of `wake_field_text`.
  - For a window, the search for the text field with the focus already gives this answer. Only when that walk ran out of time before it found a password field, a second walk with its own 20 ms looks for one. The first walk of a window is often the slow one.
  - A search that stops at a limit finds no password field, so the element stays an open field. A password field below the 8 levels is not found either. The window of Herdr holds no password field, so it stays an open field.
  - In a test on 2026-12-21, the first search of a window took 2 to 16 ms, and a later search of the same window took 0.2 to 7 ms. A search of 64 elements in the window of Chrome took 3 to 12 ms. A search of the window of Herdr read 6 elements in 0.2 to 2 ms.
  - A field with a text range or a value needs no search, so the check adds no AX query there.
- A focused control that takes no typed text gets no suggestions and no prompt (`is_control_element`, `Field::Control`): a button, a check box, a link, a menu button, a menu item, an outline (a tree or a list of files), a pop-up button, a progress bar (`AXProgressIndicator`), a radio button, a row or a slider. Chromium gives some of them a text, as if they were fields.
  - A number field or a stepper (`AXIncrementor`) is also such a control, with or without a text range. Chromium gives a text range to an `<input type="number">`, but words do not go there.
  - A control holds no password, so a character typed there keeps the kept read of the app (`docs/core/prompt.md`, "Screen of the previous app"). The check for a password field comes first.
  - A cell is not such a control, because it can be the cell of a spreadsheet.
  - A list or a heading (`AXList`, `AXHeading`) without a text range is also such a control (`TEXT_RANGE_CONTROL_ROLES`), as the list of the icons of Finder during a type-select.
  - Such an element with a text range takes typed text, as a list in a web editor of Chrome. But a heading with a text range takes typed text only when an assistive app may set its `AXValue` (the next rule).
  - A focus without an element is not a control. A chat app can give its field text without a focused element, as Telegram does.
- Chromium gives a text range also to a web area, a group, static text and a heading that the user cannot edit, as a video player, a page body or the body of a chat page. Such an element (`AXWebArea`, `AXGroup`, `AXStaticText` or `AXHeading`) gives field text only when an assistive app may set its `AXValue` (`is_editable`).
  - Else it is an excluded field (`has_read_only_text_range`, `Field::Excluded`). Its keys get no suggestion and no ghost text, as the shortcut keys of a video player. It also gets no prepared prompt, no screen read and no wake of the field text.
  - A heading with a settable `AXValue`, as the editable heading of a web editor, stays a field. A live check of an editable heading in Chrome is not done yet.
  - An element without a text range never counts, so the focus on a window (Herdr) and the text-marker path stay as they are. A text area and a text field never count either (the terminal of Ghostty is an `AXTextArea`).
  - The text markers of a web area already need a settable `AXValue` ("Text markers").
  - Checked in Chrome on 2026-11-28 with a DOM focus: a textarea, an input, a contenteditable element with any role, a contenteditable body and CodeMirror 6 give a settable `AXTextArea` or `AXTextField`. A designMode page gives a settable `AXGroup`. A page body, a focusable paragraph, a video and a focusable div give an `AXWebArea` or `AXGroup` that is not settable.
- A field with the subrole `AXSearchField` (a native search field or an HTML search box) is a search field. The address bar of Chrome gives no subrole.
- The walk up from the field to its web area (`web_place`, at most 64 elements) gives the host of the page. When it gets to the window first, the field is outside each web page (`Surroundings::is_outside_web_pages`), as the address bar and the find bar of Chrome (`AXTextField` without a subrole). A walk that stops earlier tells nothing.
- A field with the DOM class `native-edit-context` (the editor of VS Code) has unreadable text (`Surroundings::has_unreadable_text`): its tree holds the text only while the screen reader mode of VS Code is on.
- Some apps give no caret through AX (`gives_no_caret`, `NO_CARET_BUNDLE_PREFIXES`). They match by the start of their bundle identifier, never by the shape of their tree, because a game can also give only its window.
  - The terminal of Ghostty gives its mouse selection as its selection, never its cursor. Its text then does not tell where the caret is. The value would put the whole screen after the caret.
  - Herdr (`dev.herdr.`, an app for coding agents with gpui and libghostty) draws its whole window itself. Its focused element is the `AXWindow`, whose content is one `AXGroup` without children, value or selection. `AXManualAccessibility` and `AXEnhancedUserInterface` change nothing (checked with Herdr 0.1.16 on 2026-11-21).
  - Thus a field of these apps without a caret gives no field text and has unreadable text, and core reads its text from the OCR of the screen (`docs/core/prompt.md`, "Field that hides its text").
  - A sheet (`AXSheet`) or a dialog window (subrole `AXDialog` or `AXSystemDialog`) of these apps is not their surface (`is_surface_without_caret`, `is_dialog`). It shows no terminal, so it does not show its text only on the screen. Without field text, it then gets no screen read and no prepared prompt, and its frame is a field frame only with a text selection.
  - The block cursor that the OCR read finds in its capture is the caret of that read in core, so the status bar under the input line is below the caret (`docs/core/prompt.md`, "Field that hides its text").
  - Its field frame is the frame of the focused element, also without a text selection. In Herdr, that is the frame of the window. The OCR, the mirror and the badge use it.
  - In a split of Ghostty, the focused element is the `AXTextArea` of the focused pane, with the frame of that pane. No `AXSplitGroup` is above it (checked with Ghostty 1.4.1 on 2026-11-28).
  - When such an app gives a caret, its field text counts again.
  - When a session starts, the text left of that cursor on its row starts the typed text of the session, so the words on the input line before the first key count (`docs/core/prompt.md`, "Field that hides its text").
  - Herdr is in the terminals of the settings (`known_apps`), so its earlier writing is Off by default (`docs/core/earlier-writing.md`).
- The hidden input box of a terminal of xterm.js (the terminal of VS Code) never holds the text of the terminal. Thus it also gives no field text and has unreadable text, and core reads the terminal from the OCR.
  - For a screen read, its field frame is the frame of the terminal screen (`xterm-screen`), so that the lines of the terminal are the lines of the field.
  - The tree of VS Code holds the text of the terminal only while its screen reader mode is on. Without the OCR, the prompt got only the side bar and the status bar.

## Caret

- The caret is the right edge of the character before it (`AXBoundsForRange`).
- At the start of the text or after a line break, the caret is the left edge of its line, with the top and the height of that line (`AXLineForIndex`, `AXRangeForLine`, then `AXBoundsForRange` of the line).
- A line that starts before the caret is the line above, and the caret is one line lower.
- When the line of the caret is empty, as after the last line break in TextEdit, the line of the character before the caret gives the box.
- When that read gives no box, as in a contenteditable field of Chromium, the caret is the box of the selection as a text marker range (`AXSelectedTextMarkerRange`, `AXBoundsForTextMarkerRange`).
- A selection box that is the frame of the field gives no caret, because Chromium gives that frame for a field without laid-out text (the editor of VS Code).
- A caret box needs a height above 0 and finite edges, and the frame of a field needs finite edges.

### Terminal of xterm.js

- In a terminal of xterm.js (the class `xterm-helper-textarea` in `AXDOMClassList`), the caret is the left edge of that hidden input box, moved up to the row of the terminal screen that holds it.
- The text in the box does not give the caret, because xterm.js keeps the text that TypeAlike types there until Enter.
- The text in the box is not the field text either (see "Fields").

## Text after the caret

- When the read of the text after the caret fails, macOS cuts the text from `AXValue`.
- A Chromium contenteditable puts a line break between blocks in `AXValue`, but its range text joins the blocks. Thus the cut first moves the selection past the line breaks that the range text leaves out (`value_offset_after`).
- When the two texts differ in more than these line breaks, the cut keeps the offsets of the range text.
- A cut never splits a character. When a limit of the text around the caret falls in an emoji, the half of the emoji goes.

## CodeMirror

- In a CodeMirror editor (the DOM class `cm-content`, as in Obsidian), the range text of Chromium has each line after the other with no line break, and one line break for each empty line.
- macOS then reads the text of each child of the editor, which is one line (`AXStringForTextMarkerRange` of `AXTextMarkerRangeForUIElement`), and puts a line break between the lines (`focus/surroundings/code_mirror.rs`). A read of 37 lines takes about 5 ms.
- A line gives U+FFFC for a widget and a line break for the `<br>` of an empty line. Both go.
- At the start of a line after a line with text, the range text has the same offset for the end of the line before. The caret is on the line when the middle of the caret box is not above the top of the line.
- When the lines do not give the range text before the caret, the range text stays.
- CodeMirror holds only the lines that it draws, so the text before the caret starts at the first line that it draws.
- The text of the lines also loses the half of a character at each end of its cut.

## Text markers

- The body of a message in Mail is an editable web area (`AXWebArea`, description "message body"). It has an empty `AXValue` and no `AXSelectedTextRange`, but it has text markers.
- When the reads by range give no field text, macOS reads the text around the caret through text markers (`focus/surroundings/text_markers.rs`):
  - The markers at the ends of the selection (`AXSelectedTextMarkerRange`) and of the field (`AXTextMarkerRangeForUIElement`) give their indices (`AXIndexForTextMarker`).
  - The limits of the text around the caret (`MAX_CHARS_BEFORE_CARET`, `MAX_CHARS_AFTER_CARET`) are indices, and `AXTextMarkerForIndex` gives their markers. Thus a long quoted thread costs no long read.
  - `AXTextMarkerRangeForUnorderedTextMarkers` and `AXStringForTextMarkerRange` give the text before the selection and the text after it.
- Mail does not support `AXStartTextMarkerForTextMarkerRange` and `AXEndTextMarkerForTextMarkerRange`. Thus the ends of a marker range come from `AXTextMarkerRangeCopyStartMarker` and `AXTextMarkerRangeCopyEndMarker` of HIServices.
- Only a field that the user can edit gives its text this way. Mail and Safari let an assistive app set `AXValue` of a web area only when the user can edit its page. Thus a web page that the user only reads gives no field text.
- With field text, the body of a message in Mail is a field that holds text. Thus the earlier writing keeps its text, and a screen read runs there.
- A read of the body of a short message in Mail took 0.2 to 0.7 ms. Mail gives a space at the end of the text as U+00A0 until the next character.

## Event tap

- The event tap also watches the scroll-wheel event and gives it only to `Controller::on_scroll`, with no AX read and no read of the pasteboard.
- A key-down event with the field `CGEventField::KeyboardEventAutorepeat` is a repeat.
- macOS turns the tap off after a slow callback (`TapDisabledByTimeout`) or for user input (`TapDisabledByUserInput`). The tap then turns itself on again at once, without the state of the runtime.
- When the tap cannot join the main run loop, TypeAlike invalidates its port.

### Dead keys

- A key event gives no text for a dead key, such as ´ on the Latin American layout. The event of the next key can give the letter without its accent ("o", while the app types "ó"). This occurs with the keys of System Events and of a `CGEvent` HID source.
- Thus the runtime keeps the dead key (`DeadKeyState`) and translates the dead key and the next key press with `UCKeyTranslate` on the current keyboard layout (`KeyboardLayout`, from `TISCopyCurrentKeyboardLayoutInputSource`). Core then gets "ó".
- A key that does not compose gives what the layout types: the space key gives "´", and a consonant gives two characters ("´n"), which core gets as `Key::Other`.
- The translation starts from the key code, never from the text of the event. Thus an event that already gives "ó" also gives "ó", and nothing composes twice.
- All other keys use the text of the event.
- A click ends the wait for the next key, as it ends the waiting accent in the app.
- The input source functions trap when two threads call them at once. The runtime calls them only on the main thread.

## Overlay

- A fix: an attributed string with a red line through clear letters, then the fixed word in `systemGreen`.
- A ghost text after the caret: an attributed string with the taken part in clear letters, then the ghost text. Thus the ghost text keeps its place while the user types it.
- `redraw_ghost` draws at the caret of the last look. The looks come at once, so that caret is also the caret of the shown ghost text.
- The overlay reads the color and the font face of the character before the caret (`AXForegroundColor` and `AXFont` of `AXAttributedStringForRange`, not in a terminal of xterm.js, and not for text with an alpha below 0.5) and draws in `DarkAqua` behind light text, else in `Aqua`.
- It draws in that face when it is installed, else in the system font, at the size whose line fits the caret.
- A face name that does not belong to its family (Word gives "Helvetica" for each face) gives the family.
- The shell reads the style at its first use after each look at the caret, so the measure and the drawing use the same font.
- The wrapped lines of a ghost text are in a second panel, one line each, at the left edge that core gives, with the first one a caret height below the line of the caret.
- One label with a paragraph indent for the first line does not work, because the label does not count the indent in its size and cuts the first line.
- With Increase Contrast, the ghost text is `secondaryLabelColor`.
- Without that color (also in a terminal of xterm.js), it is `systemGrayColor`, which is the same gray in the light and the dark appearance, so it shows on a light and on a dark background.

## Mirror

- The mirror is a panel below the frame of the field, or above it, with the typed word in `labelColor` and the semibold system font, and the ghost text in `labelColor` at 60% opacity (`secondaryLabelColor` with Increase Contrast).
  - The background and both text colors follow a switch between the light and the dark appearance while the mirror shows. `colorWithAlphaComponent` gives a color of only one appearance, so the ghost text color comes from a provider that AppKit calls at each draw (`color::dynamic_color`).
- The mirror shows on the screen that holds the bottom row of points of its anchor, else on the nearest screen (`visible_frame_of`). The anchor at the bottom edge of a field has no height, so its row is the row above that edge, inside the field.
  - A field at the bottom of a display has its bottom edge on the bottom edge of the display, and no screen holds that edge. The left edge and the top edge of a screen are in the screen, the right edge and the bottom edge are not.
  - When the lookup used the top left corner of the anchor, the mirror did not show there, for example at the field bottom on a display left of the main display.
- A control without a text selection gets no mirror, except in an app that gives no caret and in a window where core found a terminal ("Fields"). That window gives no field frame, so its mirror shows only at the cursor, and the badge does not show there.
- When text follows the caret on its line, the mirror shows the typed word and the ghost text below the line of the caret, with the first letter of the ghost text under the caret, or above the line.

## Injection

- A replacement posts a delete key for each deleted character first.
- TypeAlike creates all the key events of a replacement before it posts the first. When it cannot create one, it posts none.
- A space that starts a key event goes alone, as a press of the space key. Herdr reads an event whose text starts with a space as the space key, and drops the rest of its text.
- The shell queues the replacements, and each inject pass types the oldest one.

## Spelling dictionary

- The spelling dictionaries (`MacDictionaries`, `SpellingDictionary`): the languages of the user are `NSLocale.preferredLanguages` (Language & Region), and the languages with a dictionary are `NSSpellChecker.availableLanguages`. The controller opens `NSSpellChecker` for the languages that it picks, on the main thread.
- macOS has a dictionary for many languages, also for a language that the user did not add in Language & Region. Thus TypeAlike downloads no dictionary on macOS.
- Each language that macOS 27 can check has an entry of `WRITING_LANGUAGES`, or uses the main entry of its language (`en_NZ` uses English (United States)). Thus the user can pick it, and it is in the list of the user's languages when it is a language of Language & Region. Only Najdi Arabic (`ars`) has no entry.
- A start of a word (`is_word_start`) is a known word, else a word that `completionsForPartialWordRange` gives in a language (it also gives "después" for "despues").
- The guesses of a word (`guesses`) are the words that `guessesForWordRange` gives in each language.
  - Core asks for the guesses of a typed word after the key, on the main queue (`Delivery::GuessTurn`). Thus the space reaches the app before `guessesForWordRange` runs (`docs/core/suggestions.md`).
  - Core also asks for a new start of a word in that turn, never in the key. With English and Spanish, `completionsForPartialWordRange` took 2.6 ms (median), 4.0 ms (95th percentile) and at most 16 ms for 192 new starts (macOS 27).
- When the controller opens the dictionaries, `SpellingDictionary::with_languages` also puts a warm-up on the main queue: one check of a text that no dictionary knows (`WARM_UP_TEXT`) in each language. It runs on the first free pass of the run loop after the start, never inside a key. The first check after a start can take almost a second while macOS starts its spelling service and loads the dictionaries, and without the warm-up a key waited for it.
  - `NSSpellChecker` stays on the main thread.
  - With the spelling service already running, the first check of a word took 0.6 ms and the next one 0.2 ms (English and Spanish, macOS 27).

## Setup window

- The setup window (`settings/setup.rs`) is a window with a full-size content view and a transparent title bar.
- The welcome step is a hero screen in the middle of the content area: the app icon (`assets/logo.png`, 256 px) at 96 pt, the title in the bold system font at 34 pt, the body at 15 pt 6 pt below it, and the practice of Tab 24 pt below the body. On Welcome only, two constraints put the parts in the middle (`StepView::centering`): the content is as tall as the visible area, and the room above the icon equals the room below the practice, inside the insets. The footer then keeps its height (vertical hugging priority high), and the empty dots get no width, so the layout is not ambiguous. The other steps start at the top. The ready step shows `checkmark.circle` in teal at 56 pt when the model is ready (`ReadyState::Ready`), and the model symbol `arrow.down.circle` in indigo at 56 pt while the model downloads or is missing. Each step of a chapter shows its SF Symbol at 36 pt, and the chapter name in the small secondary font below it (8 pt below the symbol, 4 pt above the title). The rows of a step without a body start 16 pt below the title, and the content ends 16 pt above the footer. With these sizes, the four switches of the sources step fit in the window without a scroll bar in each language of the UI (French is the tallest: 487 pt of 495 pt). A step without a chapter hides the chapter name, so it takes no place and no beat of the entrance. The steps of one chapter share a system color: purple (Privacy), indigo (Model), green (About you), pink (Suggestions).
- It has the rows of the settings window (`SectionList`, shared with the settings page), the practice and a footer with the dots, the download line, Back and the default Next button.
- On Welcome, the language menu (`SetupView::language_menu`) is a large pop-up button at the leading edge of the footer, before the empty dots. VoiceOver reads its label, "Display language", and its tooltip is its description.
- The dot of the step that shows is as wide as a pill, under an accent pill, so the gaps between the dots stay the same. Welcome and the ready step show no dots.
- The pill slides to the next dot while that dot grows and the old dot shrinks (`NSAnimationContext` with an implicit animation of the layout), and moves at once with Reduce Motion.
- The download line is in the center gravity area of the footer: a decorative symbol (`arrow.down.circle` in the secondary label color, `checkmark.circle.fill` in green, `exclamationmark.triangle.fill` in the warning color) and at most two lines of small secondary text, 260 pt wide at most. The text keeps its width and moves off the center when the buttons need the room. When its state changes, the line fades in again over 0.25 s, also with Reduce Motion.
- VoiceOver skips the picture of the step, the symbol of the download line and the key column of the practice. AppKit still shows the cell of a control that is hidden from assistive technology, so `hide_from_accessibility` hides the cell too.
- A new step slides in by 24 pt from the side of the pressed button (`CABasicAnimation` of `objc2-quartz-core`), and the step before goes at once. Its parts (picture, chapter name, title, body, practice, sections, footnote) fade in and rise 8 pt in 0.25 s, 40 ms apart, at most 200 ms after the first (`motion::reveal`). Each part stays hidden until its start (`kCAFillModeBackwards`). The check of the ready step lands like the icon of the intro, only when the model is ready. When the model becomes ready while the ready step shows, the model symbol changes to the check, and the check lands (`SetupWindow::land_hero`).
- A press of a button in the 350 ms of a change of the step does not count (`TURN_TIME`), so a double click goes one step, as on Windows. Core has no clock, and the double click is a quirk of the input, so the platform keeps this guard.
- The intro plays on the first render after the window opens when `SetupView::opening` is `Opening::Intro`. `SetupWindow::show` starts it after `makeKeyAndOrderFront`, so it follows the open animation of macOS. It ends 1.4 s after the window shows. The ease-out curve of the welcome step is (0.2, 0.8, 0.2, 1). The times are from the window show (`motion::play_intro`):
  - 120 ms: the app icon fades in (220 ms), grows from 0.7 and rises from 16 pt below its place on a spring (perceptual duration 0.55 s, bounce 0.22). The layer of a view scales from a corner, so two springs move it back to its center.
  - 220 ms and 290 ms: the title and the body fade in and rise 12 pt in 360 ms.
  - 360 ms: the practice card fades in (300 ms), and rises 12 pt while it grows from 0.98 (420 ms).
  - 520 ms: the last word of the start text types itself, 60 ms a letter, and the caret follows it.
  - 200 ms after the last letter (900 ms in English): the suggestion arrives letter by letter from the left, each letter 14 ms after the one before, over 140 ms. 60 ms later the key cap pops in on a spring (perceptual duration 0.35 s, bounce 0.3), and 120 ms later the hint fades in and rises 6 pt. 480 ms later a bright band passes once over the suggestion (700 ms).
  - 1100 ms: the footer, with Start setup and the language menu, fades in over 300 ms.
- The check of the ready step keeps a shorter landing: it grows from 0.8 (perceptual duration 0.6 s) and does not rise.
- A key press or a click in the setup window ends each entrance animation at once, also the typing and the arrival of the suggestion (`PracticeInput`). The event still does its normal action, so a Tab at 300 ms shows the whole screen and types the first word. A local event monitor (`NSEvent`) does this for the life of the window, so it also ends the entrance of a step. Each control works from the first frame, also in the hidden footer, because the animations change only the drawn layers.
- With Reduce Motion, a new step only fades in, with no part animation and no intro. The practice has fades only (see below).
- The practice of Tab (`settings/setup/practice.rs`):
  - A card 480 pt wide and 98 pt high (three lines of text), radius 12, in the text background color with a separator border. While the field has the focus, the border is 2.5 pt in `keyboardFocusIndicatorColor`.
  - The field is an `NSTextView` subclass (`TypeAlikePracticeTextView`, `practice/field.rs`) with the system font at 18 pt, in a scroll view without scroll bars, so the line of the caret stays in view when the added letters take a fourth line. The caret is the system caret, with its blink and the accent color.
  - The field takes each key in `keyDown:` and never calls `super` or `interpretKeyEvents:`, so no input method, spelling, completion or inline prediction engages. It reads the key with `keys.rs` and a dead key state of its own.
  - The routing (`key_route`): Tab while a suggestion shows, Backspace and the typed keys go to core (`SettingsInput::KeyPressed`, through the action `pressSetupPracticeKey:`). Tab without a suggestion and Escape move the focus to the next control, Shift+Tab to the control before. Without Full Keyboard Access the field can be the only control in the key loop, so the window then takes the focus. Return and shortcuts go up the responder chain, so the window presses its default button.
  - The field refuses each edit that does not come through `keyDown:` (`shouldChangeTextInRange:replacementString:`), such as a paste, a drop or the emoji picker. A click only gives it the focus, and it has no context menu.
  - The typed text is `labelColor`, and the suggestion is `labelColor` at the alpha of the overlay (`GHOST_TEXT_ALPHA`).
  - The key cap (`practice/key_column.rs`): 30 pt high, at least 48 pt wide, radius 7, in `controlColor` with a separator border, over a lip 1.5 pt lower. It shows `arrow.right.to.line` at 11 pt and the key name at 12 pt medium. It goes down at once on the key down of Tab, before core answers: smaller (0.92), 1.5 pt lower, the lip hidden, in the accent color. It springs back on the key up (perceptual duration 0.3 s, bounce 0.35), at least 90 ms after the key down, or 400 ms after it without a key up. The colors fade back in 150 ms.
  - A render picks its effects from the change between the practice before and the new one (`practice_change`). A render that changes nothing starts no effect and stops none, because the controller renders the setup at any time.
  - Each Tab: the letters of the new word go from the gray to the text color, 20 ms apart, 120 ms each, and the caret moves after the word. A typed letter fades in over 80 ms.
  - A letter that hides the suggestion: the suggestion fades out in 120 ms, and the key cap fades out while it shrinks to 0.9. Backspace that brings it back: the suggestion fades in over 160 ms, and the key cap pops in.
  - The success: the key cap shrinks to 0.6 and fades out (140 ms). An accent disc (`CAShapeLayer`) grows from 0.3 on a spring at 60 ms, and a white check mark draws itself (`strokeEnd`, 280 ms) at 180 ms. A wave of the accent color passes over the letters of the suggestion from 80 ms. The app icon nods (1.05) at 120 ms, the hint changes at 300 ms, "Try again" fades in, and "Start setup" nods (1.04) at 450 ms.
  - "Try again": the check and the added letters fade out in 160 ms, the suggestion arrives letter by letter at 200 ms, the key cap pops in at 260 ms, and the field takes the focus.
  - The idle hint: after 4 s without a key or a click while a suggestion shows, the key cap breathes twice (1.06, with a glow in the accent color, 1.2 s each), and the bright band passes over the suggestion in the second breath. It plays once more after 14 s, then not again in this showing.
  - Each change of the hint cross-fades over 200 ms. The hint is 13 pt secondary text, at most two lines, in a block of a fixed height with "Try again" below it, so the card stays in place.
  - The letter effects change the color of each letter with `setTextColor:range:` from a frame timer (`advanceSetupPractice:`, 16 ms), which stops when no effect runs. The idle hint has a timer of its own (`setupPracticeIdle:`).
  - A letter color that is lighter than the text color or blended into the accent color comes from `color::dynamic_color`. Thus the letters follow a switch between the light and the dark appearance, also after the effects stop.
  - With Reduce Motion: no intro, and the suggestion and the key cap fade in over 200 ms. The key cap changes only its color, a new word fades in with all its letters together, the success cross-fades the key cap to the check in 200 ms with no spring, no draw-on, no wave and no nod, and the idle hint turns the border of the key cap to the accent color until the next change.
  - VoiceOver reads the label "Practice field", the typed text without the suggestion as the value, and the hint as the help. When the announcement of the practice changes, the field asks VoiceOver to read it at a high priority.
  - The field takes the focus each time the welcome step shows, and after "Try again".
- The setup controls send their own actions (`Runtime::on_setup_control`), because the control tags of the two windows overlap.
- A close of the window by the user (`NSWindowWillCloseNotification`) tells the controller, and `close_setup` only hides the window.

## Labels

- The title case of a menu keeps a word with a dot as it is, such as the host of a website.
- Labels get title case only in a language that has it (`UiLanguage::has_title_case`: English), and the other languages keep the sentence case of core.

## Autostart

- The General pane writes the launchd agent `~/Library/LaunchAgents/io.github.israperez98.typealike.plist` (`typealike_macos::LaunchAgent`). It starts the program that wrote it.
- The autostart switch is on only when the agent starts the program that runs now, and that program is still at its path. An agent from a moved copy or from `cargo run` counts as off.
- The agent sets `ProcessType` to `Interactive`. launchd throttles the timers of an agent without a process type, so the timers of the caret wait ran late.
  - Measured on 2026-12-03 on an Apple M5 on AC power, with a test program in a bundle that only runs a 20 ms `NSTimer`, idle in the background (median interval):
  - Started by LaunchServices (`open`), with or without a menu bar extra: 20.0 to 20.8 ms for more than 9 minutes.
  - Started by a launchd agent without `ProcessType`: 92 ms in the first minute, then 167 ms. Its scheduling priority was 20, against 46 for the start by LaunchServices.
  - Started by a launchd agent with `ProcessType` `Interactive`: 27 to 29 ms.
  - An activity of `NSProcessInfo` (`UserInitiatedAllowingIdleSystemSleep` with `LatencyCritical`) changed none of these intervals. A main thread with the user-interactive QoS, `setpriority` and a foreground task role did not help the launchd start either.
- When TypeAlike starts, it rewrites an agent of the program that runs now that an older TypeAlike wrote without the process type (`LaunchAgent::update_older_agent`). Such an agent also counts as on. launchd reads the file only when it loads the agent, so the change applies from the next login.

## Window of the previous app

- Core can ask for one read of the front window of the app that the user left (`Shell::read_app_window`, `docs/core/prompt.md`, "Screen of the previous app").
- The shell looks for the running app with that bundle identifier (`NSRunningApplication`, `process_of_app`) on the main thread. When the app does not run, or it is TypeAlike, the shell answers at once with no text. Else it answers later, from the queue of the screen reads.
- The read takes the focused window of the app element, else its main window (`front_window`). It gives no text when the window is minimized, when the focused element of the app is a password field, or when core finds that the title of the window marks a private window (`AppWindow::may_read`).
- The field of the answer is the part of the frame of the focused element of the app in that window, else the window frame. Thus core keeps the lines nearest to the place where the user looked.
- The read first walks the focused element and its children, then the tree outward from that element, as a read of the focused field does. The focused element can be a part of the window that holds fields, such as a web page, so the walk reads it first. Without a focused element in the window, the read walks the whole window.
- When the walk finds a password field (`AXSecureTextField`, `is_password_field`), the read gives no text and does no OCR. Thus a sign-in window gives no text, also when the user left it without a key. The walk finds only the password fields among the visible elements that it looks at (at most 2000).
- When core allows an OCR (`AppWindow::ocr`) and the lines of the tree hold too few words (`AppWindow::ocr_after`), the read then does an OCR of the window:
  - It reads a band from 600 pt above the field to 600 pt below it, in the window.
  - The filter of one window (`initWithDesktopIndependentWindow`) also captures the parts of the window that other windows cover.
  - ScreenCaptureKit lists only the windows on the screen. Thus a window on another space or of a hidden app gives no capture, and the read keeps the lines of the tree.
  - It reads the pixels of the field too, because the prompt keeps the lines of the field of that window.
  - It uses the recognizer of the other OCR reads, with the same deadline and busy state ("Screen text"). When the OCR gives no text, the lines of the tree stay.
- Of the reads that wait together, the newest read of the focused field and the newest read of a window of another app get an answer, the read of the field first (`newest_of_each_target`).
- The log gets the record `app window read answered` at the debug level: the source, the counts of the lines and the words, and the times. It never gets the text.
- Checked on 2026-12-03 from a test binary, with TextEdit in the background and a made-up document of 9 lines:
  - The tree gave 1 line of 1 word in 6 ms, because TextEdit gives its document as the value of a text area.
  - After the warm-up, the OCR gave 9 lines and 95 words in 1.4 s. The read of the same pixels again took 53 ms.

## Suggestion log

- With the `suggestion-log` feature, `suggestion_log` writes these records:
  - `read the field`: the app, the window title, the domain, whether the field is outside each web page, the labels, the Accessibility role and subrole, the frame, the text length and whether it is a window without a field, for each field that the focus tracker reads: at most one record for each event ("Fields").
    - `window_search` is the outcome of the search for the focused field in the window, when the app reports its window as the focused element ("Fields"): `FieldFound`, `PasswordField`, `NoField` or `OutOfTime` (`WindowSearchOutcome`). Without it, no search ran.
    - `searched_elements` is the number of the elements that the search read. With `NoField` and 64 elements, the search stopped at its limit, so the window can still hold a field.
  - `read the screen`: the id, the source and the lines of each screen read, with the time that it waited for the reader (`waited_ms`) and the time of the read (`duration_ms`). The source tells whether the time is for the Accessibility tree, for the OCR, or for a look at the cursor without OCR (`Cursor`). `cursor_blocks` is the count of the blocks that the look at the cursor of the read found, when the read looked.
    - `line_frames` gives the frame of each line, in the order of `lines`. `field` and `caret` are the frames of the field and of the caret of the read. Thus a later log can tell the row and the pane of each line.
    - `cursor_block_frames` gives the frame of each block that the look found, and `cursor_field` the frame of the field of the look. Thus a later log can tell which block was the cursor.
  - `ran OCR`: the steps of each OCR, before the `read the screen` record of its read. Its `span` names that read: `"span":{"read":"ScreenReadId(N)","name":"screen read"}`. It holds numbers, names of steps and the error domains of Vision, never text of the screen.
    - `area` is the part of the window.
    - `capture_ms` is the time of the capture by ScreenCaptureKit, also when it failed. `width` and `height` give the size of the image in pixels. Without them, the capture failed, for example after its limit of 3 s.
    - `hash_ms` is the time of the hash of the pixels. `is_unchanged` tells that the last OCR had the same pixels, so that Vision did not run.
    - `vision_ms` is the time of the recognition by Vision, also when it failed. `lines` counts the lines that the OCR gives. Without it, the OCR gave no text.
    - `vision_stop` tells why the recognition gave no lines: `Failed`, `WorkerStopped` (no helper ran: it stopped, it failed to start, or the wait after its stop was not over), `PastDeadline` (Vision gave no answer within 4 s, and the helper keeps the recognition) or `Busy` (the helper still warmed up, or a recognition past its deadline still ran in it, so Vision did not run).
    - `vision_error_domain` and `vision_error_code` give the error of a `Failed` recognition, and `vision_underlying_domain` and `vision_underlying_code` the first error under it, when Vision gives one.
    - `helper_cpu_s` is the CPU time of the helper process since its start, its warm-up included, and `helper_footprint_mb` its memory. The `resource usage` record does not count the helper. A lower value than the record before comes from a new helper. An OCR of unchanged pixels has none, because Vision did not run. After a `Failed` recognition, the values can be those of the new helper.
  - `read the input line`: what the read of the screen gave a session in a field that shows its text only on the screen (`outcome`, `InputLineOutcome` in `docs/core/prompt.md`), with the id of that `screen_read`. It holds no text.
  - `read the window of the previous app`: the id and the source of each read of the window of the app that the user left, with `waited_ms`, `duration_ms`, and the counts of its `lines` and `words`. It holds no text. The `ran OCR` record of its OCR has the span `app window read`.
  - `screen read got no answer`: core ended a read of the screen at its deadline, with the `source` of the read (`docs/core/prompt.md`, "Screen reads").
  - `warmed up OCR`: the time from the start of a helper to its first answer (`duration_ms`), the lines of its warm-up of the accurate level, and `is_ready`, whether the helper told that it is ready. Each helper writes one.
  - `started the OCR helper`: TypeAlike started a helper, with the `reason` (`First`, `Hung`, `Failing`, `Stopped` or `Unloaded`, "Screen text") and `is_started`, which is false when the start failed.
  - `the OCR helper stopped`: the helper stopped by itself, with its `status` when TypeAlike knows it, as `exit status: 1` or `signal: 11`.
  - `showed the ghost text` and `showed a fix`: the text of each draw at the caret, with its wrapped lines and its placement. Each record comes after the draw:
    - `drawn` tells where the text shows: `Overlay`, `Mirror` (also the card below the caret), or `Nothing` when the field gave no caret and no frame.
    - `mirror_anchor` is where the anchor of the mirror of a field without a caret comes from (`MirrorAnchorKind`: `Cursor`, `Kept` or `FieldBottom`), and `mirror_anchor_frame` is its frame (`GhostView::mirror_anchor`). Without them, the mirror shows next to the field frame.
    - `span` names the completion of the newest suggestion event with text (`docs/llm.md`): a part of a completion, or a completion with text or a fix. The empty answer of a prompt that core only prepares can come while an earlier ghost text shows, so it does not count. The delivery to the main thread keeps the span of the worker thread that sent the event.
    - `key_to_ghost_ms` is the time from the last key down to the first draw after it that shows. A draw that shows nothing keeps the key for the next draw.
    - `screen_read` is the id of the newest screen read that macOS gave to core before the draw. Core drops a read that is not the newest that it started, and a session keeps the screen text that it got first. Thus the prompt can use an earlier read.
      - The look at the cursor that a read gives before its text also counts (`Delivery::CursorLook`). Thus a draw at the cursor of that look names its read, also before the `read the screen` record of the read.
  - `redrew the ghost text` and `redrew a fix`: the text of each redraw of a ghost text that stays after the keys (`redraw_ghost`), with the part that the user typed or Tab took (`taken_part`), drawn clear. Each record comes after the draw:
    - `drawn` and `span` are as in `showed the ghost text`.
    - `key_to_redraw_ms` is the time from the last key down to the redraw. A redraw does not end the wait of `key_to_ghost_ms`, so that value stays the time to the first draw of `showed the ghost text`.
  - `Tab inserted text`: the text that Tab types, the number of characters that it deletes first, and the `span` of the completion of the newest suggestion event with text.
  - While the field can hide the typed text, the records of the ghost text and of Tab hold "•" for each character (`GhostView::logged_text`, "Input that a terminal does not show" in `docs/core/ghost-text.md`).
  - `Tab went to the app`: a Tab that took no suggestion, with the `span` of the completion of the newest suggestion event with text. It holds no text.
    - `ghost_at_key` (`Shown` or `Hidden`) tells whether a ghost text showed when the Tab came, before the check of the focus (`docs/core/typing.md`, "Tab"). Core takes each Tab while a ghost text shows, so it is mostly `Hidden`. `Shown` comes after a move of the focus that hid the ghost text.
    - `since_ghost_hid_ms` is the time since the last ghost text that showed hid: at a hide, or at a draw or a redraw that shows nothing. Without it, no ghost text showed in the run. A short time tells that the user pressed Tab for a ghost text that hid just before.
  - `hid the suggestion`: the rule of core that hid the suggestion of the newest completion (`rule`, `HidingRule` in `docs/core/suggestions.md`), with the `span` of that completion.
  - `drew no ghost text`: the reason of core why the answer of a completion with text shows no ghost text, when no rule hid it (`reason`, `NoGhostReason` in `docs/core/suggestions.md`), with the `span` of that completion.
    - With `SuggestionEnded`, `ended_by` is the event that ended the suggestion, when core knows it (`SuggestionEnd`), such as `Key(Enter)` or `FocusChange`. A key that types a character shows as `Key(Char('•'))`.
    - Most records come at the answer. `HiddenBeforeDraw` and `NoPlaceAtCaret` come later, at the key, the click or the move of the focus that ends the wait for the caret. Their `span` still names the answer, because each request for a suggestion hides the waiting ghost text first. Only a request that prepares the prompt does not, and its answer has no text.
  - `suggestion ended`: what became of a suggestion that had a ghost text, one record for each completion, with the `span` of that completion. It holds no text. The fields are the ones of `SuggestionOutcome` (`docs/core/suggestions.md`, "Suggestions that do not show"): `kind` (`Text` or `Fix`), `first_word` (`Right`, `TypedOtherwise` or `NotFinished`), `suggested_chars`, `early_chars`, `typed_chars`, `accepted_chars`, `was_visible`, `is_answered` and `preface`, the number of its `built a preface` record.
    - `ended_by` is the event that ended the suggestion (`SuggestionEnd`). A key that types a character shows as `Key(Char('•'))`. Without it, another event ended the suggestion, such as a pause from the menu.
    - The record comes at the end of that event, so its `span` still names the completion of the suggestion: the text of the next completion can only come later.
  - `copied from the prompt`: which parts of its prompt a completion copied (`SuggestionCopy` in `docs/core/suggestions.md`, "Suggestions that do not show"), with the `span` of that completion. It holds no text, and it does not tell whether the copy is wrong.
    - `run_words`, `run_chars` and `run_parts` are the longest run of at least 3 words and the parts that have it. `whole_copies` names a whole writer name, window title or label of the place line.
    - `suggested_words` counts the words of the suggestion, and `preface` is the number of its `built a preface` record.
  - `ended the search for a terminal`: how a session in a window without a field ended its search for a terminal that the app draws there, one record for each session (`docs/core/ghost-text.md`, "Terminal that an app draws in its window"). `end` is `Proven`, `LooksUsedUp` or `SessionEnded`, `looks` counts the looks with pixels that core got, and `typed_chars` the characters that the user typed until then. `SessionEnded` with 0 looks tells that no look answered in time or with pixels, or that the settings or the permissions allow no look. `LooksUsedUp` with fewer than 4 looks tells that the looks gave no pixels.
  - `the read of the screen waits` and `the wait of the read ended`: the start and the end of the longer wait of a user who clicks around ("Wait of a user who clicks around" in `docs/core/prompt.md`). `ended_by` is the cause of the end (`ScreenWaitEnd`), and the times of the two records give the length of the wait.
  - `built a preface`: what a new preface of a session is made of (`NewPreface` in `docs/core/prompt.md`, "Sections of the prompt"). It holds no text, because the prompt is in the `completed` record of the completion.
    - `preface` is the number of the preface, `cause` tells why it is new, `state` whether the session uses it (`InUse`) or it waits (`WaitsForSettle`), and `during` the event that built it, as `ended_by` above.
    - The estimated tokens of each part, 0 without the part: `frame_tokens`, `notes_tokens`, `writer_name_tokens`, `place_tokens`, `earlier_writing_tokens`, `clipboard_tokens`, `below_field_tokens`, `above_field_tokens`, `last_line_above_tokens` and `after_caret_tokens`.
    - `other_apps` has the rank, the size, the age and the cut of the screen of each other app, without its name. `left_out_apps` has the rank of each used app whose screen the session did not get, and the reason (`NoScreenReason`).
    - `examples` has the age, the app, the rule and the rank of each earlier text.
    - `screen_read` is the id of the `read the screen` record whose text the preface has, and `screen_age_s` the seconds since its answer.
  - `resource usage`: the resources of the process when TypeAlike starts, then each minute (`RECORD_INTERVAL`), and after each model load. It holds numbers only.
    - `footprint_mb` is the memory that Activity Monitor shows (`phys_footprint`), and `peak_footprint_mb` its highest value since the start. `resident_mb` is the resident memory. A megabyte has 1024 × 1024 bytes.
    - `metal_mb` is the memory of all the buffers of the default Metal device (`currentAllocatedSize`). llama.cpp keeps the model and its context there.
    - `user_cpu_s` and `system_cpu_s` are the CPU times since the start. `cpu_percent` is the percent of one core since the record before, so it can be above 100. The first record of a run has none (`CpuWindow`).
    - `threads` counts the threads of the process, and `uptime_s` the seconds since the start.
    - The other fields count the items that core keeps in memory (`Controller::kept_items`): `history_entries`, `history_words`, `dictionary_answers`, `shown_suggestions` and `conversation_lines`. A count that grows without end shows a leak.
  - `operation times`: each minute, one record for each operation that ran in that minute, with `count`, `total_ms`, `max_ms` and `window_s`, the seconds since the records before. An operation that did not run gets no record. The clock (`OperationClock`) measures only while the suggestion log is on. The operations:
    - `KeyDown`: the whole time of a key down in the event tap, with all the work for the key, such as the reads, the draw and the checks of words. The app gets the key only after it. The guesses of a new typed word come after the key (`docs/core/suggestions.md`), so their `WordGuesses` is not in `KeyDown`.
    - `Scroll`: a scroll event in the event tap. One move of the wheel or the trackpad gives many events. When they settle, TypeAlike reads the screen again.
    - `OtherInput`: a key up or a click in the event tap.
    - `FieldRead`: the read of the focused field and its app through Accessibility.
    - `WindowWalk`: the read of the whole tree of the focused window, which wakes the text area of Word, once for each window. Each later call for the same window ends at once.
    - `CaretRead`: the read of the caret and the frame of the field.
    - `GhostDraw`: the draw of the ghost text and the badge, with the read of the font before the caret.
    - `ClipboardRead`: the read of the copied text.
    - `WordCheck` and `WordGuesses`: the questions to the spelling dictionary of macOS. Core keeps the answers, so only a new word asks macOS.
    - `HistorySave` and `SettingsSave`: the saves of the earlier writing and of the settings.
    - `ScreenRead`: each read of the screen text on the queue of the screen reads, from the Accessibility tree or by OCR.
    - An operation inside another operation counts for both. Thus the totals of a minute can add up to more than the minute.
  - `slow operation`: one run of an operation above its limit, at once, with `operation` and `duration_ms`. The limit is 20 ms for `KeyDown`, `Scroll` and `OtherInput`, 1 s for `ScreenRead`, and 200 ms for the others (`Operation::is_slow`). A screen read runs off the main thread, and an OCR often takes more than 200 ms.
