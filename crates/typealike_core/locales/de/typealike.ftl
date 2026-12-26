## The tray menu on Windows, the menu bar menu on macOS and the first entry of the badge menu.

menu-pause = Vorschläge pausieren
menu-resume = Vorschläge fortsetzen
menu-settings = Einstellungen…
menu-quit = TypeAlike beenden

## The name of TypeAlike and its status, in the tooltip of the tray icon and for screen readers at the badge.

status-active = TypeAlike
status-paused = TypeAlike (pausiert)
status-off-here = TypeAlike (hier aus)
status-energy-saver = TypeAlike (aus, solange der Computer Energie spart)
status-game = TypeAlike (aus, während du spielst)
status-full-screen = TypeAlike (aus, solange eine App den ganzen Bildschirm füllt)
status-gpu-memory = TypeAlike (aus, solange die Grafikkarte voll ist)

## The menu of the badge at the caret. The page of an app in the Apps and websites pane uses the same texts for its rows, below a heading with the name of the app. $app is the name of an app, and $host is the host of a website, such as mail.example.com.

badge-app-suggestions = Vorschläge in { $app } anzeigen
badge-site-suggestions = Vorschläge auf { $host } anzeigen
badge-private-windows = Vorschläge in privaten Fenstern stoppen
badge-app-screen-text = Bildschirmtext in { $app } verwenden
badge-app-earlier-writing = Frühere Texte in { $app }

## The choices of the earlier writing of an app, on the page of the app in the Apps and websites pane and in the badge menu.

history-scope-off = Aus
history-scope-this-app = Nur diese App
history-scope-all-apps = Alle Apps

## The list of apps in the Apps and websites pane, and the page of one app that opens from the list. The page has a back button, the name of the app as its heading, and three rows with the texts of the badge menu. $app is the name of an app.

app-list-heading = Apps
app-list-empty = In einer App wurde noch kein Vorschlag angezeigt.
app-list-footer = Wenn in einer App zum ersten Mal ein Vorschlag erscheint, fügt TypeAlike die App dieser Liste hinzu.
# The name that screen readers say for the button at the end of each row of the list of apps. The button opens the page of the app. It is also the tooltip of the button.
app-list-open = Einstellungen für { $app } ändern
# A link on the Earlier writing pane and on the Copied and screen text pane. It opens the Apps and websites pane, where each app has its own page.
app-list-link = Einstellungen für jede App ändern
app-page-back = Zurück zu den Apps
# Shows on the page of an app while “Use screen text” is off on the Copied and screen text pane. The button turns it on for all apps.
app-page-screen-text-off = Bildschirmtext ist in allen Apps ausgeschaltet.
app-page-turn-on-screen-text = Bildschirmtext einschalten
# Shows on the page of an app while “Use earlier writing” is off on the Earlier writing pane. The button turns it on for all apps.
app-page-earlier-writing-off = Frühere Texte sind in allen Apps ausgeschaltet.
app-page-turn-on-earlier-writing = Frühere Texte einschalten
app-page-footer = TypeAlike bewahrt die früheren Texte verschlüsselt auf diesem Computer auf. Mit „Nur diese App“ helfen die früheren Texte dieser App nur in dieser App. Die Apps mit „Alle Apps“ teilen ihre früheren Texte. Wenn du „Aus“ wählst, löscht TypeAlike die früheren Texte dieser App.

## The General pane of the settings window.

general-title = Allgemein
general-autostart = Bei der Anmeldung öffnen
# The description of “Open at login” in the last step of the setup.
general-autostart-description = TypeAlike startet bei jeder Anmeldung, sodass du es nicht selbst starten musst.
general-language = Anzeigesprache
general-language-description = Vorschläge bleiben in der Sprache deines Textes.
# The first entry of the language menu. The other entries are the names of the languages, which stay the same in each language.
general-language-system = Systemsprache
general-reset = Alle Einstellungen zurücksetzen
general-reset-description = Alle Einstellungen erhalten wieder ihre Standardwerte, und die Einrichtung öffnet sich erneut. Deine heruntergeladenen Modelle und deine früheren Texte bleiben erhalten.
general-reset-confirm = Zum Zurücksetzen erneut drücken

## The Suggestions pane of the settings window. The step of the setup about suggestions also shows its settings.

suggestions-title = Vorschläge
general-length = Länge der Vorschläge
general-length-description = Ein kürzerer Vorschlag erscheint früher.
general-length-very-short = Sehr kurz
general-length-short = Kurz
general-length-medium = Mittel
general-length-long = Lang
general-length-very-long = Sehr lang
general-length-processor-note = Wenn das Modell auf dem Prozessor läuft, sind Vorschläge kurz oder sehr kurz, damit sie früher erscheinen.
general-sentence-end = Am Satzende stoppen
general-sentence-end-description = Ein Vorschlag endet nach dem ersten Satz, den er abschließt.
general-sentence-end-off-note = Nach dem ersten Satz sind Vorschläge oft falsch. Schalte diese Option ein, damit sie dort stoppen.
general-display = Wörter einzeln anzeigen
general-display-description = Jedes Wort eines Vorschlags erscheint, sobald das Modell es schreibt. Das erste Wort erscheint so früher, aber der Vorschlag wächst, während du ihn liest.
general-typo-fix = Tippfehler korrigieren
general-typo-fix-description = Wenn ein Wort, das du tippst, nach einem Tippfehler aussieht, zeigt der Vorschlag das richtige Wort. Drücke Tab, um es einzufügen. Auch ein seltener Name kann wie ein Tippfehler aussehen und dann falsch korrigiert werden oder keinen Vorschlag bekommen.

## The Writing languages pane of the settings window, only on Windows, and the step of the setup that shows its list. The menu “Add a language” lists the names of the languages, which stay the same in each language.

languages-title = Schreibsprachen
languages-footer = TypeAlike prüft die Rechtschreibung jedes Vorschlags in den Sprachen, in denen du schreibst.
languages-heading = Deine Sprachen
languages-add = Sprache hinzufügen
languages-add-description-download = Wenn dieser Computer kein Wörterbuch für eine Sprache hat, lädt TypeAlike eines herunter.
# The first entry of the menu "Add a language". It adds no language.
languages-add-choose = Sprache wählen
languages-remove = Entfernen
languages-no-dictionary = TypeAlike kann die Rechtschreibung dieser Sprache nicht prüfen.
languages-error-offline = TypeAlike kann das Wörterbuch nicht herunterladen. Prüfe deine Internetverbindung.
languages-error-server = TypeAlike kann das Wörterbuch gerade nicht abrufen. Versuche es später erneut.
languages-error-storage = TypeAlike kann das Wörterbuch nicht auf diesem Computer speichern. Prüfe, ob auf dem Datenträger genug Platz frei ist.

## The menu of the suggestion model and its status, in the Models pane. Before the first download, the note “model-needed” can also show on the General pane.

model-menu = Vorschlagsmodell
model-menu-select = Modell auswählen
model-menu-none = Keine heruntergeladenen Modelle
model-needed = TypeAlike braucht ein Modell, um Vorschläge zu schreiben. Lade unten das empfohlene Modell herunter.
model-recommended = Empfohlen für diesen Computer
model-recommendation-unknown-gpu = TypeAlike kann den Speicher der Grafikkarte nicht lesen und empfiehlt daher ein Modell, das für die meisten Grafikkarten geeignet ist.
model-starting = Modell wird gestartet…
model-paused = Vorschläge sind pausiert. Um sie fortzusetzen, wähle „Vorschläge fortsetzen“ im Menü von TypeAlike.
model-energy-saver = Vorschläge sind aus, solange der Computer Energie spart. Um sie jetzt zu verwenden, schalte „Beim Energiesparen stoppen“ aus.
model-game = Vorschläge wurden gestoppt, um Speicher für ein Spiel freizugeben. Sie starten wieder, wenn du in ein Textfeld tippst.
model-full-screen = Vorschläge wurden gestoppt, um Speicher für eine App im Vollbild freizugeben. Sie starten wieder, wenn du in ein Textfeld tippst.
model-gpu-memory = Vorschläge wurden gestoppt, um Speicher der Grafikkarte für andere Apps freizugeben. Sie starten wieder, wenn die Apps weniger Speicher belegen und du in ein Textfeld tippst.
model-idle = Vorschläge wurden gestoppt, um Speicher freizugeben, weil du eine Zeit lang weder getippt noch geklickt hast. Sie starten wieder, wenn du in ein Textfeld tippst.
model-error-missing = TypeAlike findet die Modelldatei nicht. Lade das Modell erneut herunter.
model-error-invalid = TypeAlike kann dieses Modell nicht verwenden. Die Datei ist vielleicht beschädigt oder hat ein Format, das TypeAlike nicht unterstützt. Lade sie erneut herunter oder wähle ein anderes Modell.
model-error-too-large = Das Modell passt nicht in den freien Speicher der Grafikkarte. Wähle ein kleineres Modell.
model-error-hardware = TypeAlike kann das Modell auf dieser Grafikkarte nicht ausführen. Wähle unter „Modell ausführen auf“ eine andere Option.
model-error-no-model = Wähle zuerst ein Modell.
model-error-text-too-long = Der Text ist für dieses Modell zu lang. Verwende einen kürzeren Text.
model-error-failed = TypeAlike konnte keinen Vorschlag schreiben. Versuche es erneut.
model-error-superseded = TypeAlike hat diesen Vorschlag gestoppt, um einen neueren zu schreiben.

## The Models pane of the settings window. $developer is the company that made a model, such as Google. $owner is the account on Hugging Face that shares a model. $query is the text that the user searched for.

models-title = Modelle
models-footer = Ein Modell auf diesem Computer schreibt die Vorschläge. Der Text, den du in anderen Apps tippst, verlässt diesen Computer nie.
models-model-description = Ein kleineres Modell ist schneller und braucht weniger Speicher, aber seine Vorschläge sind öfter falsch.
models-hardware = Modell ausführen auf
models-hardware-description = Eine Grafikkarte führt das Modell schneller aus als der Prozessor, aber das ganze Modell muss in ihren Speicher passen.
models-hardware-processor = Prozessor (CPU)
models-hardware-graphics-card = Grafikkarte (Vulkan)
models-hardware-nvidia = NVIDIA-Grafikkarte (CUDA)
# The link below the lists of models, and in the model step of the setup. It opens the search of Hugging Face.
models-search-other = Nach anderen Modellen suchen
# The back button of the search of Hugging Face. It shows the Models pane again.
models-back-to-models = Zurück zu den Modellen
models-search = Auf Hugging Face suchen
models-search-placeholder = Name eines Modells
models-search-button = Suchen
models-recommended-heading = Empfohlene Modelle
models-developer = Von { $developer }
models-developer-recommended = Von { $developer } · Empfohlen für diesen Computer
models-searching = Suche auf Hugging Face…
models-results-heading = Ergebnisse für „{ $query }“
models-results-footer = Die Liste zeigt nur die Modelle, die TypeAlike verwenden kann. Die Modelle mit den meisten Downloads stehen oben.
models-no-results = Kein Modell auf Hugging Face passt zu „{ $query }“. Versuche es mit anderen Wörtern.
models-owner = Von { $owner }
models-owner-gated = Von { $owner } · TypeAlike kann dieses Modell nicht herunterladen
models-show-files = Dateien anzeigen
models-back-to-results = Zurück zu den Ergebnissen
models-files-loading = Liste der Dateien wird abgerufen…
models-files-footer = Jede Datei ist dasselbe Modell in einer anderen Größe. Eine kleinere Datei läuft schneller, aber ihre Vorschläge sind öfter falsch. Wenn du unsicher bist, wähle eine Q4_K_M-Datei.
models-no-files = Dieses Modell hat keine Dateien, die TypeAlike verwenden kann.
models-downloaded-heading = Heruntergeladene Modelle
models-download = Herunterladen
models-cancel-download = Download abbrechen
models-canceling = Download wird abgebrochen…
models-delete = Löschen
models-try-again = Erneut versuchen
models-error-offline = TypeAlike kann keine Verbindung zu Hugging Face herstellen. Prüfe deine Internetverbindung.
models-error-account = TypeAlike kann dieses Modell nicht herunterladen, weil es ein Hugging-Face-Konto braucht. Wähle ein anderes Modell.
models-error-not-found = Hugging Face findet dieses Modell nicht. Suche erneut nach dem Modell.
models-error-server = Hugging Face ist nicht erreichbar. Versuche es später erneut.
models-error-response = Hugging Face hat eine fehlerhafte Antwort gesendet. Versuche es später erneut.
models-error-storage = TypeAlike kann das Modell nicht speichern. Prüfe, ob auf dem Datenträger genug Platz frei ist.
models-error-canceled = Der Download wurde vor dem Ende gestoppt.

## The numbers of the Models pane. $count is a count of downloads: a whole number below one thousand, else a number of thousands, millions or billions, with one digit after the decimal separator when it is not zero, such as 1.2 or 15. $percent is a whole number from 0 to 100. $size is a file size: a whole number of bytes, kilobytes or megabytes, or a number of gigabytes with one digit after the decimal separator, such as 2.5.

models-downloads =
    { $count ->
        [one] { $count } Download
       *[other] { $count } Downloads
    }
models-downloads-thousands = { $count } Tsd. Downloads
models-downloads-millions =
    { $count ->
        [one] { $count } Million Downloads
       *[other] { $count } Millionen Downloads
    }
models-downloads-billions =
    { $count ->
        [one] { $count } Milliarde Downloads
       *[other] { $count } Milliarden Downloads
    }
models-download-progress = { $percent } % heruntergeladen
models-size-bytes = { $size } Byte
models-size-kilobytes = { $size } KB
models-size-megabytes = { $size } MB
models-size-gigabytes = { $size } GB

## The Apps and websites pane of the settings window.

suggestion-places-title = Apps und Websites
suggestion-places-websites = Websites
suggestion-places-no-websites = Auf einer Website wurde noch kein Vorschlag angezeigt.
suggestion-places-websites-footer = Wenn auf einer Website zum ersten Mal ein Vorschlag erscheint, fügt TypeAlike die Website dieser Liste hinzu.
suggestion-places-private-windows = In privaten Fenstern stoppen
suggestion-places-private-windows-description = In einem privaten Fenster oder Inkognito-Fenster eines Webbrowsers zeigt TypeAlike keine Vorschläge, liest keinen Bildschirmtext und speichert nichts, was du tippst.

## The Copied and screen text pane of the settings window. The setup step “Choose what suggestions can use” also shows the two screen text switches with their descriptions.

screen-text-title = Kopierter Text und Bildschirmtext
screen-text-clipboard = Kopierten Text verwenden
screen-text-clipboard-description = Vorschläge können den Text verwenden, den du kopierst. TypeAlike liest ihn nur, während du ein Textfeld verwendest, und speichert ihn nicht.
screen-text-switch = Bildschirmtext verwenden
screen-text-switch-description = Vorschläge können den Text in der Nähe des Felds verwenden, in dem du tippst, etwa die letzten Nachrichten eines Chats. Mit deinen früheren Texten speichert TypeAlike auch einige Wörter der Nachrichten, auf die du antwortest.
# A switch below “Use screen text”. It shows only while “Use screen text” is on. “Recent apps” are the apps that the user used in the last few minutes, before the app where they type now.
screen-text-previous-app = Bildschirmtext zuletzt benutzter Apps verwenden
screen-text-previous-app-description = Vorschläge können den Text der Apps verwenden, die du in den letzten Minuten benutzt hast. Das funktioniert zwischen Apps, in denen die früheren Texte auf „Alle Apps“ stehen. TypeAlike speichert diesen Bildschirmtext nicht und liest nie Passwort-Manager, private Fenster oder Anmeldefenster.
# A switch below “Use screen text from recent apps”. It shows only while that switch is on. A “terminal” is a window or a panel for typed commands, such as the Terminal app or the terminal of a code editor.
screen-text-recent-terminals = Terminaltext in anderen Apps verwenden
screen-text-recent-terminals-description = Vorschläge in anderen Apps können den Text verwenden, den ein Terminal in den letzten Minuten angezeigt hat, etwa Testergebnisse. Das gilt auch für das Terminal eines Code-Editors und für Terminal-Apps, deren frühere Texte ausgeschaltet sind. Ein Terminal kann Passwörter und geheime Schlüssel anzeigen, und Vorschläge können sie dann enthalten.
screen-text-permission = Manche Apps geben ihren Text nicht an TypeAlike weiter. Um ihren Text aus einem Bild des Fensters zu lesen, braucht TypeAlike die Berechtigung „Aufnahme von Bildschirm & Systemaudio“.
screen-text-open-system-settings = Systemeinstellungen öffnen
screen-text-footer = TypeAlike liest den kopierten Text und den Bildschirmtext nur auf diesem Computer.

## The About you pane of the settings window, and the step of the setup about the user.

about-you-title = Über dich
personalization-name = Dein Name
personalization-name-description = Vorschläge können deinen Namen verwenden, zum Beispiel, um eine E-Mail zu unterschreiben.
personalization-notes-example = Mit einem Beispiel beginnen
# The description of “Start from an example” in the step of the setup about the user.
personalization-notes-example-description = Wähle das Beispiel, das deiner Art zu schreiben am nächsten kommt. Ändere danach die Notizen unten.
personalization-notes = Notizen über dich
personalization-notes-description = Schreibe ein paar kurze Sätze über dich, die den Vorschlägen helfen, etwa über deinen Beruf und deine Sprachen. Beginne jeden Satz mit „Ich“, zum Beispiel „Ich halte meine E-Mails kurz.“

## The Earlier writing pane of the settings window. The setup step “Choose what suggestions can use” also shows “Use earlier writing”.

earlier-writing-title = Frühere Texte
earlier-writing-footer = TypeAlike speichert den Text von Passwortfeldern nicht.
personalization-history = Frühere Texte verwenden
personalization-history-description = TypeAlike speichert den Text, den du schreibst, in einer verschlüsselten Datei auf diesem Computer. Vorschläge verwenden dann deine Wörter und deinen Stil. Wenn du diese Option ausschaltest, bleibt der gespeicherte Text erhalten, bis du ihn unten auf dieser Seite löschst.
personalization-kept-texts = Zu speichernder Text
personalization-kept-texts-description = TypeAlike speichert deinen Text, wenn du ihn abschließt, zum Beispiel wenn du eine Nachricht sendest.
personalization-kept-texts-accepted = Nur Texte, in denen du einen Vorschlag verwendet hast
personalization-kept-texts-all = Alle Texte
personalization-reply-words = Aus den Nachrichten lernen, auf die du antwortest
personalization-reply-words-description = In einem Chat oder einer E-Mail speichert TypeAlike auch einige Wörter der Nachricht, auf die du antwortest. Vorschläge verwenden dann deine früheren Antworten auf ähnliche Nachrichten. Wenn du diese Option ausschaltest, löscht TypeAlike diese Wörter.
personalization-word-choice = Wortwahl
personalization-word-choice-description = Vorschläge verwenden öfter die Wörter, die du häufig schreibst. Eine stärkere Stufe übernimmt mehr deiner Wörter, aber Vorschläge sind dann öfter falsch.
personalization-word-choice-off = Aus
personalization-word-choice-light = Gering
personalization-word-choice-medium = Mittel
personalization-word-choice-strong = Stark
personalization-word-choice-needs-history = Um diese Einstellung zu verwenden, schalte „Frühere Texte verwenden“ ein.
personalization-delete-description = TypeAlike löscht den gesamten gespeicherten Text. Du kannst das nicht rückgängig machen.
personalization-delete = Alle früheren Texte löschen
personalization-delete-confirm = Zum Löschen erneut drücken

## The Energy saving pane of the settings window.

energy-saving-title = Energiesparen
# The footer below the four stops. “Stop in energy saver” is not a stop to free memory, and its own description tells when suggestions start again.
energy-saving-footer = Wenn Vorschläge stoppen, um Speicher freizugeben, starten sie wieder, sobald du in ein Textfeld tippst.
energy-saving-idle-timeout = Nach einer Zeit ohne Nutzung stoppen
energy-saving-idle-timeout-description = Wenn du in dieser Zeit weder tippst noch klickst, stoppen Vorschläge, um Speicher freizugeben.
energy-saving-idle-timeout-off = Nie
energy-saving-idle-timeout-15 = 15 Minuten
energy-saving-idle-timeout-30 = 30 Minuten
energy-saving-idle-timeout-60 = 60 Minuten
energy-saving-energy-saver = Beim Energiesparen stoppen
energy-saving-energy-saver-description = Solange der Energiesparmodus oder der Stromsparmodus an ist, stoppen Vorschläge, um Strom zu sparen. Sie starten wieder, wenn er ausgeschaltet wird.
energy-saving-energy-saver-stopped = Vorschläge sind aus, solange der Computer Energie spart.
energy-saving-game = Während Spielen stoppen
energy-saving-game-description = Während du spielst, stoppen Vorschläge, um Speicher für das Spiel freizugeben.
energy-saving-full-screen = Im Vollbild stoppen
energy-saving-full-screen-description = Solange eine App den ganzen Bildschirm füllt, etwa ein Video oder ein Spiel, stoppen Vorschläge, um Speicher freizugeben.
energy-saving-gpu-memory = Bei voller Grafikkarte stoppen
energy-saving-gpu-memory-description = Solange andere Apps, etwa ein Spiel, fast den ganzen Speicher der Grafikkarte belegen, stoppen Vorschläge, um Speicher für sie freizugeben. Sie starten wieder, wenn die Apps weniger Speicher belegen.
energy-saving-preparation = Vorschläge früh vorbereiten
energy-saving-preparation-description = Wenn du in ein Textfeld wechselst, liest das Modell den Text darin sofort. Der erste Vorschlag erscheint dann früher, aber das braucht mehr Strom.

## The Permissions pane of the settings window. It shows only on an OS that asks the user for permissions (macOS). The labels are the names of the permissions in System Settings.

permissions-title = Berechtigungen
permissions-accessibility = Bedienungshilfen
permissions-accessibility-description = TypeAlike braucht diese Berechtigung, um den Text dort zu lesen, wo du tippst, und um einen Vorschlag einzufügen, wenn du Tab drückst. Ohne sie erscheint kein Vorschlag.
permissions-screen-recording = Aufnahme von Bildschirm & Systemaudio
permissions-screen-recording-description = Manche Apps geben ihren Text nicht an TypeAlike weiter. Mit dieser Berechtigung liest TypeAlike ihren Text aus einem Bild des Fensters. Vorschläge funktionieren auch ohne sie.
permissions-granted = Erlaubt
permissions-give-access = Zugriff erlauben
permissions-footer = Wenn die Systemeinstellungen dich bitten, TypeAlike zu beenden und erneut zu öffnen, tu das, damit TypeAlike die neue Berechtigung verwenden kann.

## The About pane of the settings window: the version of TypeAlike, the check for a newer version, its install and the licenses of the third-party software. $version is a version number, such as 0.4.0.

about-title = Info
about-version = TypeAlike { $version }
about-check-for-updates = Nach Updates suchen
about-checking = Suche nach Updates…
about-up-to-date = Das ist die neueste Version.
about-update-available = Version { $version } ist verfügbar.
about-download = Herunterladen
about-check-failed = TypeAlike kann nicht nach Updates suchen. Prüfe deine Internetverbindung.
about-try-again = Erneut versuchen
about-keep-up-to-date = TypeAlike aktuell halten
about-keep-up-to-date-description = TypeAlike sucht einmal am Tag nach einer neuen Version. Es installiert sie und startet neu.
about-downloading = Version { $version } wird heruntergeladen…
about-install-waiting = Version { $version } wird installiert, wenn der Download des Modells fertig ist.
about-installing = Version { $version } wird installiert…
about-install-failed = TypeAlike kann Version { $version } nicht installieren.
about-source-code = Quellcode anzeigen
about-footer = TypeAlike ist freie Software unter der GNU General Public License, Version 3 oder neuer.
about-libraries-heading = Software von Drittanbietern
about-libraries-footer = TypeAlike enthält diese Open-Source-Software. Jede Bibliothek hat ihre eigene Lizenz.
about-show-license = Lizenz anzeigen
about-back-to-libraries = Zurück zur Liste

## The examples of the notes about the writer, in the menu “Start from an example” of the About you pane and of the setup. The text of each example goes into the notes, in the first person, and the model reads it.

notes-example-own = Eigene Notizen
notes-example-general = Alltägliches Schreiben
notes-example-general-text = Ich schreibe klare und freundliche Nachrichten. Ich behalte den Ton des Gesprächs bei.
notes-example-work = Geschäftliche E-Mails
notes-example-work-text = Ich schreibe E-Mails und Nachrichten bei der Arbeit. Ich verwende einen höflichen und professionellen Ton und halte meine Nachrichten kurz und klar.
notes-example-support = Kundensupport
notes-example-support-text = Ich beantworte Fragen von Kunden. Ich bin freundlich und geduldig und erkläre klar die Schritte, die das Problem lösen.
notes-example-chats = Chats mit Freunden und Familie
notes-example-chats-text = Ich chatte mit Freunden und Familie. Ich schreibe kurze und lockere Nachrichten.
notes-example-study = Schule und Studium
notes-example-study-text = Ich lerne an einer Schule oder Hochschule. Ich schreibe Aufsätze, Notizen und E-Mails an meine Lehrkräfte in einem klaren und korrekten Stil.
notes-example-software = Softwareentwicklung
notes-example-software-text = Ich arbeite in der Softwareentwicklung. Ich schreibe Code-Reviews, Fehlerberichte und technische Dokumente. Ich verwende die genauen Namen von Code und Tools.

## The setup, which shows when TypeAlike starts for the first time and after a reset of the settings. After the welcome, the steps are in four chapters, and then the last step shows. “Privacy” has what suggestions can use and the permission on macOS. “Model” has the model download. “About you” has the writing languages on Windows, and the name and the notes. “Suggestions” has how suggestions work. Each step of a chapter shows the chapter name in small text above its title. After the setup, it shows only the permission step when TypeAlike lacks a permission. $number is the number of the step, and $count is the number of steps between the welcome and the last step. $percent is a whole number from 0 to 100. The welcome step has a practice field: the start text, then the suggestion after it in gray, and a key cap. The user presses Tab to type the suggestion one word at a time, and a hint below the field tells what to do next.

setup-window-title = TypeAlike einrichten
setup-progress = Schritt { $number } von { $count }
setup-chapter-privacy = Datenschutz
setup-chapter-model = Modell
setup-chapter-you = Über dich
setup-chapter-suggestions = Vorschläge
setup-back = Zurück
setup-continue = Weiter
setup-start = Einrichtung starten
setup-finish = Einrichtung abschließen
# The default button of the setup that shows only the permission step. It closes the window after the user gave the permission.
setup-done = Fertig
setup-welcome-title = Willkommen bei TypeAlike
setup-welcome-body = Während du in einer App schreibst, schlägt TypeAlike die nächsten Wörter vor.
setup-practice-start = Danke für die schnelle Antwort. Ich schicke dir den
# The suggestion after the start text. It has no final period, and it has exactly three words, so that three presses of Tab type it.
setup-practice-suggestion = Bericht bis Freitag
setup-practice-key = Tab
# The name of the practice field for screen readers.
setup-practice-label = Übungsfeld
setup-practice-hint-start = Probier es aus: Drücke Tab, um das nächste Wort einzufügen.
# While the user typed a part of the suggestion, and the rest of it shows.
setup-practice-hint-partway = Drücke für jedes Wort erneut Tab.
# After a letter that is not in the suggestion, which hides the suggestion. It names no key, because the key that deletes a letter has another name on each OS.
setup-practice-hint-off = Alle anderen Tasten funktionieren wie gewohnt. Lösche die zusätzlichen Buchstaben, um den Vorschlag wieder zu sehen.
# After the user typed the whole suggestion.
setup-practice-hint-done = So funktioniert es in jeder App. Du behältst nur die Wörter, die du willst.
# The button that starts the practice again, after the user typed the whole suggestion.
setup-practice-again = Erneut versuchen
# What a screen reader says when the suggestion shows. $suggestion is the part of the suggestion that shows, in the language of the UI.
setup-practice-spoken = Vorschlag: { $suggestion }
setup-model-title = Modell herunterladen
setup-model-select-title = Modell auswählen
# Below the recommended model on the model step. The user can press “Continue” while the model downloads.
setup-model-footer = TypeAlike braucht dieses Modell, um Vorschläge zu schreiben. Du lädst es nur einmal herunter und kannst während des Downloads weitermachen.
# The status line in the footer of the setup while the model downloads. The model step does not show it, because its row shows the progress.
setup-download-running = Modell wird heruntergeladen: { $percent } %
setup-download-finished = Das Modell ist bereit.
# The status line after the model download failed. The last step then shows the model again with its button.
setup-download-failed = Modell-Download fehlgeschlagen. Versuche es am Ende der Einrichtung erneut.
setup-model-checking = Grafikkarte wird geprüft…
setup-permission-title = TypeAlike Zugriff auf Textfelder geben
setup-permission-body = Klicke auf „Zugriff erlauben“. Schalte dann TypeAlike in den Systemeinstellungen ein und kehre zu diesem Fenster zurück.
setup-languages-title = Wähle deine Schreibsprachen
setup-about-title = Erzähl TypeAlike von dir
setup-sources-title = Wähle, was Vorschläge verwenden können
setup-history-description = TypeAlike speichert, was du schreibst, in einer verschlüsselten Datei auf diesem Computer. So verwenden Vorschläge deine Wörter und deinen Stil. Du kannst diesen Text auf der Seite „Frühere Texte“ löschen.
setup-sources-footer = TypeAlike verwendet das Internet nur, um Modelle zu finden und herunterzuladen, um Wörterbücher herunterzuladen und um neue Versionen von TypeAlike zu laden. Den Text von Passwortfeldern speichert es nicht.
setup-suggestions-title = Wähle, wie Vorschläge funktionieren
setup-ready-title = TypeAlike ist bereit
setup-ready-body = Probier es jetzt in einer beliebigen App aus, etwa in deinem E-Mail-Programm oder einem Chat.
setup-almost-ready-title = TypeAlike ist fast bereit
# The last step while the model downloads. The footer line shows the progress.
setup-almost-ready-body = Vorschläge starten, wenn der Download des Modells fertig ist. Probier sie dann in einer beliebigen App aus, etwa in deinem E-Mail-Programm oder einem Chat.
# The last step when no model is on the computer and no download runs. The recommended model shows below this text, with its button.
setup-model-missing-body = TypeAlike braucht ein Modell, um Vorschläge zu schreiben. Lade das Modell unten herunter, um die Einrichtung abzuschließen.
setup-tray-notification-area = TypeAlike bleibt im Infobereich der Taskleiste. Über sein Symbol kannst du Vorschläge pausieren oder die Einstellungen öffnen.
setup-tray-menu-bar = TypeAlike bleibt in der Menüleiste. Über sein Symbol kannst du Vorschläge pausieren oder die Einstellungen öffnen.
