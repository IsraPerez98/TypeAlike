## The tray menu on Windows, the menu bar menu on macOS and the first entry of the badge menu.

menu-pause = Suspendre les suggestions
menu-resume = Reprendre les suggestions
menu-settings = Réglages…
menu-quit = Quitter TypeAlike

## The name of TypeAlike and its status, in the tooltip of the tray icon and for screen readers at the badge.

status-active = TypeAlike
status-paused = TypeAlike (en pause)
status-off-here = TypeAlike (désactivé ici)
status-energy-saver = TypeAlike (désactivé pendant que l’ordinateur économise l’énergie)
status-game = TypeAlike (désactivé pendant que vous jouez)
status-full-screen = TypeAlike (désactivé pendant qu’une app occupe tout l’écran)
status-gpu-memory = TypeAlike (désactivé pendant que la carte graphique est pleine)

## The menu of the badge at the caret. The page of an app in the Apps and websites pane uses the same texts for its rows, below a heading with the name of the app. $app is the name of an app, and $host is the host of a website, such as mail.example.com.

badge-app-suggestions = Afficher les suggestions dans { $app }
badge-site-suggestions = Afficher les suggestions sur { $host }
badge-private-windows = Arrêter les suggestions dans les fenêtres de navigation privée
badge-app-screen-text = Utiliser le texte de l’écran dans { $app }
badge-app-earlier-writing = Textes précédents dans { $app }

## The choices of the earlier writing of an app, on the page of the app in the Apps and websites pane and in the badge menu.

history-scope-off = Désactivé
history-scope-this-app = Cette app uniquement
history-scope-all-apps = Toutes les apps

## The list of apps in the Apps and websites pane, and the page of one app that opens from the list. The page has a back button, the name of the app as its heading, and three rows with the texts of the badge menu. $app is the name of an app.

app-list-heading = Apps
app-list-empty = Aucune suggestion ne s’est encore affichée dans une app.
app-list-footer = Quand une suggestion s’affiche pour la première fois dans une app, TypeAlike ajoute l’app à cette liste.
# The name that screen readers say for the button at the end of each row of the list of apps. The button opens the page of the app. It is also the tooltip of the button.
app-list-open = Modifier les réglages de { $app }
# A link on the Earlier writing pane and on the Copied and screen text pane. It opens the Apps and websites pane, where each app has its own page.
app-list-link = Modifier les réglages de chaque app
app-page-back = Retour aux apps
# Shows on the page of an app while “Use screen text” is off on the Copied and screen text pane. The button turns it on for all apps.
app-page-screen-text-off = Le texte de l’écran est désactivé dans toutes les apps.
app-page-turn-on-screen-text = Activer le texte de l’écran
# Shows on the page of an app while “Use earlier writing” is off on the Earlier writing pane. The button turns it on for all apps.
app-page-earlier-writing-off = Les textes précédents sont désactivés dans toutes les apps.
app-page-turn-on-earlier-writing = Activer les textes précédents
app-page-footer = TypeAlike conserve vos textes précédents chiffrés sur cet ordinateur. Avec « Cette app uniquement », les textes précédents de cette app servent seulement dans cette app. Les apps réglées sur « Toutes les apps » partagent leurs textes précédents. Quand vous choisissez « Désactivé », TypeAlike supprime les textes précédents de cette app.

## The General pane of the settings window.

general-title = Général
general-autostart = Ouvrir avec la session
# The description of “Open at login” in the last step of the setup.
general-autostart-description = TypeAlike s’ouvre à chaque ouverture de session. Vous n’avez donc pas besoin de l’ouvrir vous-même.
general-language = Langue d’affichage
general-language-description = Les suggestions restent dans la langue de votre texte.
# The first entry of the language menu. The other entries are the names of the languages, which stay the same in each language.
general-language-system = Langue du système
general-reset = Réinitialiser tous les réglages
general-reset-description = Tous les réglages reprennent leurs valeurs par défaut, et la configuration s’ouvre à nouveau. Vos modèles téléchargés et vos textes précédents sont conservés.
general-reset-confirm = Appuyez à nouveau pour réinitialiser

## The Suggestions pane of the settings window. The step of the setup about suggestions also shows its settings.

suggestions-title = Suggestions
general-length = Longueur des suggestions
general-length-description = Une suggestion plus courte s’affiche plus tôt.
general-length-very-short = Très courte
general-length-short = Courte
general-length-medium = Moyenne
general-length-long = Longue
general-length-very-long = Très longue
general-length-processor-note = Quand le modèle s’exécute sur le processeur, les suggestions sont courtes ou très courtes, pour s’afficher plus tôt.
general-sentence-end = Arrêter à la fin d’une phrase
general-sentence-end-description = Une suggestion se termine après la première phrase qu’elle complète.
general-sentence-end-off-note = Les suggestions sont souvent fausses après la première phrase. Activez cette option pour les arrêter là.
general-display = Afficher les mots un par un
general-display-description = Chaque mot d’une suggestion s’affiche dès que le modèle l’écrit. Le premier mot s’affiche plus tôt, mais la suggestion s’allonge pendant que vous la lisez.
general-typo-fix = Corriger les fautes de frappe
general-typo-fix-description = Quand un mot que vous tapez semble contenir une faute de frappe, la suggestion affiche le mot correct. Appuyez sur Tab pour l’insérer. Un nom rare peut aussi ressembler à une faute de frappe et recevoir une mauvaise correction ou aucune suggestion.

## The Writing languages pane of the settings window, only on Windows, and the step of the setup that shows its list. The menu “Add a language” lists the names of the languages, which stay the same in each language.

languages-title = Langues d’écriture
languages-footer = TypeAlike vérifie l’orthographe de chaque suggestion dans les langues dans lesquelles vous écrivez.
languages-heading = Vos langues
languages-add = Ajouter une langue
languages-add-description-download = Si cet ordinateur n’a pas de dictionnaire pour une langue, TypeAlike en télécharge un.
# The first entry of the menu "Add a language". It adds no language.
languages-add-choose = Choisissez une langue
languages-remove = Retirer
languages-no-dictionary = TypeAlike ne peut pas vérifier l’orthographe de cette langue.
languages-error-offline = TypeAlike ne peut pas télécharger le dictionnaire. Vérifiez votre connexion Internet.
languages-error-server = TypeAlike ne peut pas obtenir le dictionnaire pour le moment. Réessayez plus tard.
languages-error-storage = TypeAlike ne peut pas enregistrer le dictionnaire sur cet ordinateur. Vérifiez qu’il reste de l’espace libre sur le disque.

## The menu of the suggestion model and its status, in the Models pane. Before the first download, the note “model-needed” can also show on the General pane.

model-menu = Modèle de suggestions
model-menu-select = Choisir un modèle
model-menu-none = Aucun modèle téléchargé
model-needed = TypeAlike a besoin d’un modèle pour écrire des suggestions. Téléchargez le modèle recommandé ci-dessous.
model-recommended = Recommandé pour cet ordinateur
model-recommendation-unknown-gpu = TypeAlike ne peut pas lire la mémoire de la carte graphique. Il recommande donc un modèle adapté à la plupart des cartes graphiques.
model-starting = Démarrage du modèle…
model-paused = Les suggestions sont en pause. Pour les reprendre, choisissez « Reprendre les suggestions » dans le menu de TypeAlike.
model-energy-saver = Les suggestions sont désactivées pendant que l’ordinateur économise l’énergie. Pour les utiliser maintenant, désactivez « Arrêter en mode économie d’énergie ».
model-game = Les suggestions se sont arrêtées pour laisser de la mémoire à un jeu. Elles reprennent quand vous tapez dans un champ de texte.
model-full-screen = Les suggestions se sont arrêtées pour laisser de la mémoire à une app en plein écran. Elles reprennent quand vous tapez dans un champ de texte.
model-gpu-memory = Les suggestions se sont arrêtées pour laisser la mémoire de la carte graphique à d’autres apps. Elles reprennent quand les apps utilisent moins de mémoire et que vous tapez dans un champ de texte.
model-idle = Les suggestions se sont arrêtées pour libérer de la mémoire, car vous n’avez ni tapé ni cliqué depuis un moment. Elles reprennent quand vous tapez dans un champ de texte.
model-error-missing = TypeAlike ne trouve pas le fichier du modèle. Téléchargez à nouveau le modèle.
model-error-invalid = TypeAlike ne peut pas utiliser ce modèle. Le fichier est peut-être endommagé, ou d’un type que TypeAlike ne prend pas en charge. Téléchargez-le à nouveau ou choisissez un autre modèle.
model-error-too-large = Le modèle ne tient pas dans la mémoire libre de la carte graphique. Choisissez un modèle plus petit.
model-error-hardware = TypeAlike ne peut pas exécuter le modèle sur cette carte graphique. Dans « Exécuter le modèle sur », choisissez une autre option.
model-error-no-model = Choisissez d’abord un modèle.
model-error-text-too-long = Le texte est trop long pour ce modèle. Utilisez un texte plus court.
model-error-failed = TypeAlike n’a pas pu écrire de suggestion. Réessayez.
model-error-superseded = TypeAlike a arrêté cette suggestion pour en écrire une plus récente.

## The Models pane of the settings window. $developer is the company that made a model, such as Google. $owner is the account on Hugging Face that shares a model. $query is the text that the user searched for.

models-title = Modèles
models-footer = Un modèle sur cet ordinateur écrit les suggestions. Le texte que vous tapez dans d’autres apps ne quitte jamais cet ordinateur.
models-model-description = Un modèle plus petit est plus rapide et utilise moins de mémoire, mais ses suggestions sont plus souvent fausses.
models-hardware = Exécuter le modèle sur
models-hardware-description = Une carte graphique exécute le modèle plus vite que le processeur, mais le modèle entier doit tenir dans sa mémoire.
models-hardware-processor = Processeur (CPU)
models-hardware-graphics-card = Carte graphique (Vulkan)
models-hardware-nvidia = Carte graphique NVIDIA (CUDA)
# The link below the lists of models, and in the model step of the setup. It opens the search of Hugging Face.
models-search-other = Rechercher d’autres modèles
# The back button of the search of Hugging Face. It shows the Models pane again.
models-back-to-models = Retour aux modèles
models-search = Rechercher sur Hugging Face
models-search-placeholder = Nom d’un modèle
models-search-button = Rechercher
models-recommended-heading = Modèles recommandés
models-developer = Par { $developer }
models-developer-recommended = Par { $developer } · Recommandé pour cet ordinateur
models-searching = Recherche sur Hugging Face…
models-results-heading = Résultats pour « { $query } »
models-results-footer = La liste affiche seulement les modèles que TypeAlike peut utiliser. Les modèles les plus téléchargés sont en haut.
models-no-results = Aucun modèle sur Hugging Face ne correspond à « { $query } ». Essayez d’autres mots.
models-owner = Par { $owner }
models-owner-gated = Par { $owner } · TypeAlike ne peut pas télécharger ce modèle
models-show-files = Afficher les fichiers
models-back-to-results = Retour aux résultats
models-files-loading = Récupération de la liste des fichiers…
models-files-footer = Chaque fichier est le même modèle dans une autre taille. Un fichier plus petit est plus rapide, mais ses suggestions sont plus souvent fausses. En cas de doute, choisissez un fichier Q4_K_M.
models-no-files = Ce modèle n’a aucun fichier que TypeAlike puisse utiliser.
models-downloaded-heading = Modèles téléchargés
models-download = Télécharger
models-cancel-download = Annuler le téléchargement
models-canceling = Annulation du téléchargement…
models-delete = Supprimer
models-try-again = Réessayer
models-error-offline = TypeAlike ne peut pas se connecter à Hugging Face. Vérifiez votre connexion Internet.
models-error-account = TypeAlike ne peut pas télécharger ce modèle, car il nécessite un compte Hugging Face. Choisissez un autre modèle.
models-error-not-found = Hugging Face ne trouve pas ce modèle. Recherchez à nouveau le modèle.
models-error-server = Hugging Face n’est pas disponible. Réessayez plus tard.
models-error-response = Hugging Face a envoyé une réponse incorrecte. Réessayez plus tard.
models-error-storage = TypeAlike ne peut pas enregistrer le modèle. Vérifiez qu’il reste de l’espace libre sur le disque.
models-error-canceled = Le téléchargement s’est arrêté avant la fin.

## The numbers of the Models pane. $count is a count of downloads: a whole number below one thousand, else a number of thousands, millions or billions, with one digit after the decimal separator when it is not zero, such as 1.2 or 15. $percent is a whole number from 0 to 100. $size is a file size: a whole number of bytes, kilobytes or megabytes, or a number of gigabytes with one digit after the decimal separator, such as 2.5.

models-downloads =
    { $count ->
        [one] { $count } téléchargement
       *[other] { $count } téléchargements
    }
models-downloads-thousands = { $count } k téléchargements
models-downloads-millions =
    { $count ->
        [one] { $count } million de téléchargements
       *[other] { $count } millions de téléchargements
    }
models-downloads-billions =
    { $count ->
        [one] { $count } milliard de téléchargements
       *[other] { $count } milliards de téléchargements
    }
models-download-progress = { $percent } % téléchargé
models-size-bytes =
    { $size ->
        [one] { $size } octet
       *[other] { $size } octets
    }
models-size-kilobytes = { $size } Ko
models-size-megabytes = { $size } Mo
models-size-gigabytes = { $size } Go

## The Apps and websites pane of the settings window.

suggestion-places-title = Apps et sites web
suggestion-places-websites = Sites web
suggestion-places-no-websites = Aucune suggestion ne s’est encore affichée sur un site web.
suggestion-places-websites-footer = Quand une suggestion s’affiche pour la première fois sur un site web, TypeAlike ajoute le site web à cette liste.
suggestion-places-private-windows = Arrêter dans les fenêtres privées
suggestion-places-private-windows-description = Dans une fenêtre de navigation privée d’un navigateur web, TypeAlike n’affiche aucune suggestion, ne lit pas le texte de l’écran et n’enregistre rien de ce que vous tapez.

## The Copied and screen text pane of the settings window. The setup step “Choose what suggestions can use” also shows the two screen text switches with their descriptions.

screen-text-title = Texte copié et texte de l’écran
screen-text-clipboard = Utiliser le texte copié
screen-text-clipboard-description = Les suggestions peuvent utiliser le texte que vous copiez. TypeAlike le lit seulement pendant que vous utilisez un champ de texte, et ne l’enregistre pas.
screen-text-switch = Utiliser le texte de l’écran
screen-text-switch-description = Les suggestions peuvent utiliser le texte près du champ où vous tapez, comme les derniers messages d’une discussion. Avec vos textes précédents, TypeAlike enregistre aussi quelques mots des messages auxquels vous répondez.
# A switch below “Use screen text”. It shows only while “Use screen text” is on. “Recent apps” are the apps that the user used in the last few minutes, before the app where they type now.
screen-text-previous-app = Utiliser le texte de l’écran des apps récentes
screen-text-previous-app-description = Les suggestions peuvent utiliser le texte des apps que vous avez utilisées ces dernières minutes. Cela fonctionne entre les apps réglées sur « Toutes les apps » pour les textes précédents. TypeAlike n’enregistre pas ce texte et ne lit jamais les fenêtres de navigation privée, de connexion ni de gestionnaire de mots de passe.
# A switch below “Use screen text from recent apps”. It shows only while that switch is on. A “terminal” is a window or a panel for typed commands, such as the Terminal app or the terminal of a code editor.
screen-text-recent-terminals = Utiliser le texte du terminal dans d’autres apps
screen-text-recent-terminals-description = Les suggestions dans d’autres apps peuvent utiliser le texte qu’un terminal a affiché ces dernières minutes, comme des résultats de tests. Cela inclut le terminal d’un éditeur de code et les apps de terminal où les textes précédents sont désactivés. Un terminal peut afficher des mots de passe et des clés secrètes, et les suggestions peuvent alors les contenir.
screen-text-permission = Certaines apps ne donnent pas leur texte à TypeAlike. Pour lire leur texte dans une image de la fenêtre, TypeAlike a besoin de l’autorisation Enregistrement de l’écran et des sons du système.
screen-text-open-system-settings = Ouvrir Réglages Système
screen-text-footer = TypeAlike lit le texte copié et le texte de l’écran uniquement sur cet ordinateur.

## The About you pane of the settings window, and the step of the setup about the user.

about-you-title = À propos de vous
personalization-name = Votre nom
personalization-name-description = Les suggestions peuvent utiliser votre nom, par exemple pour signer un e-mail.
personalization-notes-example = Partir d’un exemple
# The description of “Start from an example” in the step of the setup about the user.
personalization-notes-example-description = Choisissez l’exemple le plus proche de votre façon d’écrire. Modifiez ensuite les notes ci-dessous.
personalization-notes = Notes sur vous
personalization-notes-description = Écrivez quelques phrases courtes sur vous qui aident les suggestions, comme votre métier et vos langues. Commencez chaque phrase par « Je », par exemple « J’écris des e-mails courts. »

## The Earlier writing pane of the settings window. The setup step “Choose what suggestions can use” also shows “Use earlier writing”.

earlier-writing-title = Textes précédents
earlier-writing-footer = TypeAlike n’enregistre pas le texte des champs de mot de passe.
personalization-history = Utiliser les textes précédents
personalization-history-description = TypeAlike enregistre le texte que vous écrivez dans un fichier chiffré sur cet ordinateur. Les suggestions utilisent alors vos mots et votre style. Si vous désactivez cette option, le texte enregistré reste jusqu’à ce que vous le supprimiez en bas de cette page.
personalization-kept-texts = Texte à enregistrer
personalization-kept-texts-description = TypeAlike enregistre votre texte quand vous le terminez, par exemple quand vous envoyez un message.
personalization-kept-texts-accepted = Seulement le texte où vous avez utilisé une suggestion
personalization-kept-texts-all = Tout le texte
personalization-reply-words = Apprendre des messages auxquels vous répondez
personalization-reply-words-description = Dans une discussion ou un e-mail, TypeAlike enregistre aussi quelques mots du message auquel vous répondez. Les suggestions utilisent alors vos réponses précédentes à des messages semblables. Si vous désactivez cette option, TypeAlike supprime ces mots.
personalization-word-choice = Choix des mots
personalization-word-choice-description = Les suggestions utilisent davantage les mots que vous écrivez souvent. Un réglage plus fort reprend davantage vos mots, mais les suggestions sont alors plus souvent fausses.
personalization-word-choice-off = Désactivé
personalization-word-choice-light = Léger
personalization-word-choice-medium = Moyen
personalization-word-choice-strong = Fort
personalization-word-choice-needs-history = Pour utiliser ce réglage, activez « Utiliser les textes précédents ».
personalization-delete-description = TypeAlike supprime tout le texte qu’il a enregistré. Vous ne pouvez pas annuler cette action.
personalization-delete = Supprimer tous les textes précédents
personalization-delete-confirm = Appuyez à nouveau pour supprimer

## The Energy saving pane of the settings window.

energy-saving-title = Économie d’énergie
# The footer below the four stops. “Stop in energy saver” is not a stop to free memory, and its own description tells when suggestions start again.
energy-saving-footer = Quand les suggestions s’arrêtent pour libérer de la mémoire, elles reprennent quand vous tapez dans un champ de texte.
energy-saving-idle-timeout = Arrêter après une période sans activité
energy-saving-idle-timeout-description = Si vous ne tapez rien et ne cliquez pas pendant cette durée, les suggestions s’arrêtent pour libérer de la mémoire.
energy-saving-idle-timeout-off = Jamais
energy-saving-idle-timeout-15 = 15 minutes
energy-saving-idle-timeout-30 = 30 minutes
energy-saving-idle-timeout-60 = 60 minutes
energy-saving-energy-saver = Arrêter en mode économie d’énergie
energy-saving-energy-saver-description = Quand l’économiseur d’énergie ou le mode Économie d’énergie est activé, les suggestions s’arrêtent pour économiser l’énergie. Elles reprennent quand il se désactive.
energy-saving-energy-saver-stopped = Les suggestions sont désactivées pendant que l’ordinateur économise l’énergie.
energy-saving-game = Arrêter pendant les jeux
energy-saving-game-description = Pendant que vous jouez, les suggestions s’arrêtent pour laisser de la mémoire au jeu.
energy-saving-full-screen = Arrêter en plein écran
energy-saving-full-screen-description = Quand une app occupe tout l’écran, comme une vidéo ou un jeu, les suggestions s’arrêtent pour libérer de la mémoire.
energy-saving-gpu-memory = Arrêter quand la carte graphique est pleine
energy-saving-gpu-memory-description = Quand d’autres apps, comme un jeu, utilisent presque toute la mémoire de la carte graphique, les suggestions s’arrêtent pour leur laisser de la mémoire. Elles reprennent quand les apps utilisent moins de mémoire.
energy-saving-preparation = Préparer les suggestions à l’avance
energy-saving-preparation-description = Quand vous arrivez dans un champ de texte, le modèle lit tout de suite son texte. La première suggestion s’affiche alors plus tôt, mais cela consomme plus d’énergie.

## The Permissions pane of the settings window. It shows only on an OS that asks the user for permissions (macOS). The labels are the names of the permissions in System Settings.

permissions-title = Autorisations
permissions-accessibility = Accessibilité
permissions-accessibility-description = TypeAlike a besoin de cette autorisation pour lire le texte où vous tapez et pour insérer une suggestion quand vous appuyez sur Tab. Sans elle, aucune suggestion ne s’affiche.
permissions-screen-recording = Enregistrement de l’écran et des sons du système
permissions-screen-recording-description = Certaines apps ne donnent pas leur texte à TypeAlike. Avec cette autorisation, TypeAlike lit leur texte dans une image de la fenêtre. Les suggestions fonctionnent aussi sans elle.
permissions-granted = Autorisé
permissions-give-access = Autoriser l’accès
permissions-footer = Quand Réglages Système vous demande de quitter et de rouvrir TypeAlike, faites-le pour que TypeAlike puisse utiliser la nouvelle autorisation.

## The About pane of the settings window: the version of TypeAlike, the check for a newer version, its install and the licenses of the third-party software. $version is a version number, such as 0.4.0.

about-title = À propos
about-version = TypeAlike { $version }
about-check-for-updates = Rechercher des mises à jour
about-checking = Recherche de mises à jour…
about-up-to-date = Vous avez la version la plus récente.
about-update-available = La version { $version } est disponible.
about-download = Télécharger
about-check-failed = TypeAlike ne peut pas rechercher de mises à jour. Vérifiez votre connexion Internet.
about-try-again = Réessayer
about-keep-up-to-date = Garder TypeAlike à jour
about-keep-up-to-date-description = TypeAlike recherche une nouvelle version une fois par jour. Il l’installe puis redémarre.
about-downloading = Téléchargement de la version { $version }…
about-install-waiting = La version { $version } s’installera à la fin du téléchargement du modèle.
about-installing = Installation de la version { $version }…
about-install-failed = TypeAlike ne peut pas installer la version { $version }.
about-source-code = Voir le code source
about-footer = TypeAlike est un logiciel libre sous la licence publique générale GNU, version 3 ou ultérieure.
about-libraries-heading = Logiciels tiers
about-libraries-footer = TypeAlike contient ces logiciels libres. Chaque bibliothèque a sa propre licence.
about-show-license = Afficher la licence
about-back-to-libraries = Retour à la liste

## The examples of the notes about the writer, in the menu “Start from an example” of the About you pane and of the setup. The text of each example goes into the notes, in the first person, and the model reads it.

notes-example-own = Vos propres notes
notes-example-general = Écriture de tous les jours
notes-example-general-text = J’écris des messages clairs et chaleureux. Je garde le ton de la conversation.
notes-example-work = E-mails professionnels
notes-example-work-text = J’écris des e-mails et des messages au travail. J’utilise un ton poli et professionnel, et mes messages sont courts et clairs.
notes-example-support = Service client
notes-example-support-text = Je réponds aux questions des clients. Je reste aimable et calme, et j’explique clairement les étapes pour résoudre le problème.
notes-example-chats = Discussions avec les amis et la famille
notes-example-chats-text = Je discute avec mes amis et ma famille. J’écris des messages courts et décontractés.
notes-example-study = École et études
notes-example-study-text = Je fais des études. J’écris des dissertations, des notes et des e-mails à mes professeurs dans un style clair et correct.
notes-example-software = Développement logiciel
notes-example-software-text = Je travaille dans le développement logiciel. J’écris des revues de code, des rapports de bugs et des documents techniques. J’utilise les noms exacts du code et des outils.

## The setup, which shows when TypeAlike starts for the first time and after a reset of the settings. After the welcome, the steps are in four chapters, and then the last step shows. “Privacy” has what suggestions can use and the permission on macOS. “Model” has the model download. “About you” has the writing languages on Windows, and the name and the notes. “Suggestions” has how suggestions work. Each step of a chapter shows the chapter name in small text above its title. After the setup, it shows only the permission step when TypeAlike lacks a permission. $number is the number of the step, and $count is the number of steps between the welcome and the last step. $percent is a whole number from 0 to 100. The welcome step has a practice field: the start text, then the suggestion after it in gray, and a key cap. The user presses Tab to type the suggestion one word at a time, and a hint below the field tells what to do next.

setup-window-title = Configuration de TypeAlike
setup-progress = Étape { $number } sur { $count }
setup-chapter-privacy = Confidentialité
setup-chapter-model = Modèle
setup-chapter-you = À propos de vous
setup-chapter-suggestions = Suggestions
setup-back = Retour
setup-continue = Continuer
setup-start = Commencer
setup-finish = Terminer
# The default button of the setup that shows only the permission step. It closes the window after the user gave the permission.
setup-done = Terminé
setup-welcome-title = Bienvenue dans TypeAlike
setup-welcome-body = Quand vous écrivez dans une app, TypeAlike suggère les mots suivants.
setup-practice-start = Merci pour votre réponse rapide. Je vous envoie le
# The suggestion after the start text. It has no final period, and it has exactly three words, so that three presses of Tab type it.
setup-practice-suggestion = rapport d’ici vendredi
setup-practice-key = Tab
# The name of the practice field for screen readers.
setup-practice-label = Champ d’essai
setup-practice-hint-start = Essayez : appuyez sur Tab pour insérer le mot suivant.
# While the user typed a part of the suggestion, and the rest of it shows.
setup-practice-hint-partway = Appuyez de nouveau sur Tab pour chaque mot.
# After a letter that is not in the suggestion, which hides the suggestion. It names no key, because the key that deletes a letter has another name on each OS.
setup-practice-hint-off = Les autres touches fonctionnent comme d’habitude. Effacez les lettres en trop pour revoir la suggestion.
# After the user typed the whole suggestion.
setup-practice-hint-done = C’est ainsi que cela fonctionne dans toutes les apps. Vous ne gardez que les mots que vous voulez.
# The button that starts the practice again, after the user typed the whole suggestion.
setup-practice-again = Réessayer
# What a screen reader says when the suggestion shows. $suggestion is the part of the suggestion that shows, in the language of the UI.
setup-practice-spoken = Suggestion : { $suggestion }
setup-model-title = Téléchargez le modèle
setup-model-select-title = Choisissez le modèle
# Below the recommended model on the model step. The user can press “Continue” while the model downloads.
setup-model-footer = TypeAlike a besoin de ce modèle pour écrire des suggestions. Vous le téléchargez une seule fois, et vous pouvez continuer pendant le téléchargement.
# The status line in the footer of the setup while the model downloads. The model step does not show it, because its row shows the progress.
setup-download-running = Téléchargement du modèle : { $percent } %
setup-download-finished = Le modèle est prêt.
# The status line after the model download failed. The last step then shows the model again with its button.
setup-download-failed = Le téléchargement du modèle a échoué. Réessayez à la fin de la configuration.
setup-model-checking = Vérification de la carte graphique…
setup-permission-title = Donnez à TypeAlike l’accès aux champs de texte
setup-permission-body = Cliquez sur « Autoriser l’accès ». Activez ensuite TypeAlike dans Réglages Système, puis revenez à cette fenêtre.
setup-languages-title = Choisissez vos langues d’écriture
setup-about-title = Présentez-vous à TypeAlike
setup-sources-title = Choisissez ce que les suggestions utilisent
setup-history-description = TypeAlike enregistre ce que vous écrivez dans un fichier chiffré sur cet ordinateur. Les suggestions utilisent alors vos mots et votre style. Vous pouvez supprimer ce texte dans la page Textes précédents.
setup-sources-footer = TypeAlike utilise Internet seulement pour trouver et télécharger des modèles, pour télécharger des dictionnaires et pour obtenir ses nouvelles versions. Il n’enregistre pas le texte des champs de mot de passe.
setup-suggestions-title = Choisissez le fonctionnement des suggestions
setup-ready-title = TypeAlike est prêt
setup-ready-body = Essayez-le maintenant dans n’importe quelle app, comme votre messagerie ou une discussion.
setup-almost-ready-title = TypeAlike est presque prêt
# The last step while the model downloads. The footer line shows the progress.
setup-almost-ready-body = Les suggestions démarrent à la fin du téléchargement du modèle. Essayez-les ensuite dans n’importe quelle app, comme votre messagerie ou une discussion.
# The last step when no model is on the computer and no download runs. The recommended model shows below this text, with its button.
setup-model-missing-body = TypeAlike a besoin d’un modèle pour écrire des suggestions. Téléchargez le modèle ci-dessous pour terminer la configuration.
setup-tray-notification-area = TypeAlike reste dans la zone de notification de la barre des tâches. Utilisez son icône pour suspendre les suggestions ou ouvrir les réglages.
setup-tray-menu-bar = TypeAlike reste dans la barre des menus. Utilisez son icône pour suspendre les suggestions ou ouvrir les réglages.
