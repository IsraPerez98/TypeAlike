## The tray menu on Windows, the menu bar menu on macOS and the first entry of the badge menu.

menu-pause = Pausar las sugerencias
menu-resume = Reanudar las sugerencias
menu-settings = Ajustes…
menu-quit = Salir de TypeAlike

## The name of TypeAlike and its status, in the tooltip of the tray icon and for screen readers at the badge.

status-active = TypeAlike
status-paused = TypeAlike (en pausa)
status-off-here = TypeAlike (desactivado aquí)
status-energy-saver = TypeAlike (desactivado mientras el equipo ahorra energía)
status-game = TypeAlike (desactivado mientras juegas)
status-full-screen = TypeAlike (desactivado mientras una app ocupa toda la pantalla)
status-gpu-memory = TypeAlike (desactivado mientras la tarjeta gráfica está llena)

## The menu of the badge at the caret. The page of an app in the Apps and websites pane uses the same texts for its rows, below a heading with the name of the app. $app is the name of an app, and $host is the host of a website, such as mail.example.com.

badge-app-suggestions = Mostrar sugerencias en { $app }
badge-site-suggestions = Mostrar sugerencias en { $host }
badge-private-windows = Detener las sugerencias en ventanas privadas
badge-app-screen-text = Usar el texto de la pantalla en { $app }
badge-app-earlier-writing = Escritura anterior en { $app }

## The choices of the earlier writing of an app, on the page of the app in the Apps and websites pane and in the badge menu.

history-scope-off = Desactivada
history-scope-this-app = Solo esta app
history-scope-all-apps = Todas las apps

## The list of apps in the Apps and websites pane, and the page of one app that opens from the list. The page has a back button, the name of the app as its heading, and three rows with the texts of the badge menu. $app is the name of an app.

app-list-heading = Apps
app-list-empty = Todavía no apareció ninguna sugerencia en ninguna app.
app-list-footer = Cuando una sugerencia aparece por primera vez en una app, TypeAlike agrega la app a esta lista.
# The name that screen readers say for the button at the end of each row of the list of apps. The button opens the page of the app. It is also the tooltip of the button.
app-list-open = Cambiar los ajustes de { $app }
# A link on the Earlier writing pane and on the Copied and screen text pane. It opens the Apps and websites pane, where each app has its own page.
app-list-link = Cambiar los ajustes de cada app
app-page-back = Volver a las apps
# Shows on the page of an app while “Use screen text” is off on the Copied and screen text pane. The button turns it on for all apps.
app-page-screen-text-off = El texto de la pantalla está desactivado en todas las apps.
app-page-turn-on-screen-text = Activar el texto de la pantalla
# Shows on the page of an app while “Use earlier writing” is off on the Earlier writing pane. The button turns it on for all apps.
app-page-earlier-writing-off = La escritura anterior está desactivada en todas las apps.
app-page-turn-on-earlier-writing = Activar la escritura anterior
app-page-footer = TypeAlike guarda la escritura anterior cifrada en este equipo. Con «Solo esta app», la escritura anterior de esta app ayuda solo en esta app. Las apps con «Todas las apps» comparten su escritura anterior. Si eliges «Desactivada», TypeAlike elimina la escritura anterior de esta app.

## The General pane of the settings window.

general-title = General
general-autostart = Abrir al iniciar sesión
# The description of “Open at login” in the last step of the setup.
general-autostart-description = TypeAlike se abre cada vez que inicias sesión, así que no tienes que abrirlo tú.
general-language = Idioma de la interfaz
general-language-description = Las sugerencias siguen en el idioma de tu texto.
# The first entry of the language menu. The other entries are the names of the languages, which stay the same in each language.
general-language-system = Idioma del sistema
general-reset = Restablecer todos los ajustes
general-reset-description = Todos los ajustes vuelven a sus valores predeterminados y la configuración inicial se abre otra vez. Tus modelos descargados y tu escritura anterior se mantienen.
general-reset-confirm = Presiona otra vez para restablecer

## The Suggestions pane of the settings window. The step of the setup about suggestions also shows its settings.

suggestions-title = Sugerencias
general-length = Longitud de las sugerencias
general-length-description = Una sugerencia más corta aparece antes.
general-length-very-short = Muy corta
general-length-short = Corta
general-length-medium = Media
general-length-long = Larga
general-length-very-long = Muy larga
general-length-processor-note = Cuando el modelo se ejecuta en el procesador, las sugerencias son cortas o muy cortas, para que aparezcan antes.
general-sentence-end = Detener al final de una oración
general-sentence-end-description = Una sugerencia termina después de la primera oración que completa.
general-sentence-end-off-note = Las sugerencias suelen ser incorrectas después de la primera oración. Activa este interruptor para detenerlas ahí.
general-display = Mostrar las palabras una a una
general-display-description = Cada palabra de una sugerencia aparece en cuanto el modelo la escribe. La primera palabra aparece antes, pero la sugerencia crece mientras la lees.
general-typo-fix = Corregir erratas
general-typo-fix-description = Cuando una palabra que escribes parece una errata, la sugerencia muestra la palabra correcta. Presiona Tab para escribirla. Un nombre poco común también puede parecer una errata y recibir una corrección incorrecta o ninguna sugerencia.

## The Writing languages pane of the settings window, only on Windows, and the step of the setup that shows its list. The menu “Add a language” lists the names of the languages, which stay the same in each language.

languages-title = Idiomas de escritura
languages-footer = TypeAlike revisa la ortografía de cada sugerencia en los idiomas en los que escribes.
languages-heading = Tus idiomas
languages-add = Añadir un idioma
languages-add-description-download = Si este equipo no tiene un diccionario para un idioma, TypeAlike descarga uno.
# The first entry of the menu "Add a language". It adds no language.
languages-add-choose = Elige un idioma
languages-remove = Quitar
languages-no-dictionary = TypeAlike no puede revisar la ortografía de este idioma.
languages-error-offline = TypeAlike no puede descargar el diccionario. Revisa tu conexión a internet.
languages-error-server = TypeAlike no puede obtener el diccionario ahora. Inténtalo de nuevo más tarde.
languages-error-storage = TypeAlike no puede guardar el diccionario en este equipo. Asegúrate de que el disco tenga espacio libre.

## The menu of the suggestion model and its status, in the Models pane. Before the first download, the note “model-needed” can also show on the General pane.

model-menu = Modelo de sugerencias
model-menu-select = Selecciona un modelo
model-menu-none = No hay modelos descargados
model-needed = TypeAlike necesita un modelo para escribir sugerencias. Descarga el modelo recomendado aquí abajo.
model-recommended = Recomendado para este equipo
model-recommendation-unknown-gpu = TypeAlike no puede leer la memoria de la tarjeta gráfica, así que recomienda un modelo que cabe en la mayoría de las tarjetas gráficas.
model-starting = Iniciando el modelo…
model-paused = Las sugerencias están en pausa. Para reanudarlas, selecciona «Reanudar las sugerencias» en el menú de TypeAlike.
model-energy-saver = Las sugerencias están desactivadas mientras el equipo ahorra energía. Para usarlas ahora, desactiva «Detener con ahorro de energía».
model-game = Las sugerencias se detuvieron para dejar memoria libre a un juego. Vuelven cuando escribes en un campo de texto.
model-full-screen = Las sugerencias se detuvieron para dejar memoria libre a una app en pantalla completa. Vuelven cuando escribes en un campo de texto.
model-gpu-memory = Las sugerencias se detuvieron para liberar memoria de la tarjeta gráfica para otras apps. Vuelven cuando las apps usan menos memoria y escribes en un campo de texto.
model-idle = Las sugerencias se detuvieron para liberar memoria, porque no escribiste ni hiciste clic durante un tiempo. Vuelven cuando escribes en un campo de texto.
model-error-missing = TypeAlike no encuentra el archivo del modelo. Vuelve a descargar el modelo.
model-error-invalid = TypeAlike no puede usar este modelo. El archivo puede estar dañado o ser de un tipo que TypeAlike no admite. Vuelve a descargarlo o selecciona otro modelo.
model-error-too-large = El modelo no cabe en la memoria libre de la tarjeta gráfica. Selecciona un modelo más pequeño.
model-error-hardware = TypeAlike no puede ejecutar el modelo en esta tarjeta gráfica. En «Ejecutar el modelo en», selecciona otra opción.
model-error-no-model = Primero selecciona un modelo.
model-error-text-too-long = El texto es demasiado largo para este modelo. Usa un texto más corto.
model-error-failed = TypeAlike no pudo escribir una sugerencia. Inténtalo de nuevo.
model-error-superseded = TypeAlike detuvo esta sugerencia para escribir una más reciente.

## The Models pane of the settings window. $developer is the company that made a model, such as Google. $owner is the account on Hugging Face that shares a model. $query is the text that the user searched for.

models-title = Modelos
models-footer = Un modelo en este equipo escribe las sugerencias. El texto que escribes en otras apps nunca sale de este equipo.
models-model-description = Un modelo más pequeño es más rápido y necesita menos memoria, pero sus sugerencias son incorrectas más a menudo.
models-hardware = Ejecutar el modelo en
models-hardware-description = Una tarjeta gráfica ejecuta el modelo más rápido que el procesador, pero todo el modelo debe caber en su memoria.
models-hardware-processor = Procesador (CPU)
models-hardware-graphics-card = Tarjeta gráfica (Vulkan)
models-hardware-nvidia = Tarjeta gráfica NVIDIA (CUDA)
# The link below the lists of models, and in the model step of the setup. It opens the search of Hugging Face.
models-search-other = Buscar otros modelos
# The back button of the search of Hugging Face. It shows the Models pane again.
models-back-to-models = Volver a los modelos
models-search = Buscar en Hugging Face
models-search-placeholder = Nombre de un modelo
models-search-button = Buscar
models-recommended-heading = Modelos recomendados
models-developer = De { $developer }
models-developer-recommended = De { $developer } · Recomendado para este equipo
models-searching = Buscando en Hugging Face…
models-results-heading = Resultados de «{ $query }»
models-results-footer = La lista muestra solo los modelos que TypeAlike puede usar. Los modelos con más descargas están arriba.
models-no-results = Ningún modelo de Hugging Face coincide con «{ $query }». Prueba con otras palabras.
models-owner = De { $owner }
models-owner-gated = De { $owner } · TypeAlike no puede descargar este modelo
models-show-files = Mostrar archivos
models-back-to-results = Volver a los resultados
models-files-loading = Obteniendo la lista de archivos…
models-files-footer = Cada archivo es el mismo modelo en otro tamaño. Un archivo más pequeño funciona más rápido, pero sus sugerencias son incorrectas más a menudo. Si no estás seguro, selecciona un archivo Q4_K_M.
models-no-files = Este modelo no tiene archivos que TypeAlike pueda usar.
models-downloaded-heading = Modelos descargados
models-download = Descargar
models-cancel-download = Cancelar la descarga
models-canceling = Cancelando la descarga…
models-delete = Eliminar
models-try-again = Reintentar
models-error-offline = TypeAlike no puede conectarse a Hugging Face. Revisa tu conexión a internet.
models-error-account = TypeAlike no puede descargar este modelo, porque necesita una cuenta de Hugging Face. Selecciona otro modelo.
models-error-not-found = Hugging Face no encuentra este modelo. Vuelve a buscar el modelo.
models-error-server = Hugging Face no está disponible. Inténtalo de nuevo más tarde.
models-error-response = Hugging Face envió una respuesta incorrecta. Inténtalo de nuevo más tarde.
models-error-storage = TypeAlike no puede guardar el modelo. Asegúrate de que el disco tenga espacio libre.
models-error-canceled = La descarga se detuvo antes de terminar.

## The numbers of the Models pane. $count is a count of downloads: a whole number below one thousand, else a number of thousands, millions or billions, with one digit after the decimal separator when it is not zero, such as 1.2 or 15. $percent is a whole number from 0 to 100. $size is a file size: a whole number of bytes, kilobytes or megabytes, or a number of gigabytes with one digit after the decimal separator, such as 2.5.

models-downloads =
    { $count ->
        [one] { $count } descarga
       *[other] { $count } descargas
    }
models-downloads-thousands = { $count } mil descargas
models-downloads-millions =
    { $count ->
        [one] { $count } millón de descargas
       *[other] { $count } millones de descargas
    }
models-downloads-billions = { $count } mil millones de descargas
models-download-progress = { $percent } % descargado
models-size-bytes =
    { $size ->
        [one] { $size } byte
       *[other] { $size } bytes
    }
models-size-kilobytes = { $size } KB
models-size-megabytes = { $size } MB
models-size-gigabytes = { $size } GB

## The Apps and websites pane of the settings window.

suggestion-places-title = Apps y sitios web
suggestion-places-websites = Sitios web
suggestion-places-no-websites = Todavía no apareció ninguna sugerencia en ningún sitio web.
suggestion-places-websites-footer = Cuando una sugerencia aparece por primera vez en un sitio web, TypeAlike agrega el sitio web a esta lista.
suggestion-places-private-windows = Detener en ventanas privadas
suggestion-places-private-windows-description = En una ventana privada o de incógnito de un navegador web, TypeAlike no muestra sugerencias, no lee el texto de la pantalla y no guarda nada de lo que escribes.

## The Copied and screen text pane of the settings window. The setup step “Choose what suggestions can use” also shows the two screen text switches with their descriptions.

screen-text-title = Texto copiado y de la pantalla
screen-text-clipboard = Usar el texto copiado
screen-text-clipboard-description = Las sugerencias pueden usar el texto que copias. TypeAlike lo lee solo mientras usas un campo de texto y no lo guarda.
screen-text-switch = Usar el texto de la pantalla
screen-text-switch-description = Las sugerencias pueden usar el texto cerca del campo donde escribes, como los últimos mensajes de un chat. Junto con tu escritura anterior, TypeAlike también guarda algunas palabras de los mensajes que respondes.
# A switch below “Use screen text”. It shows only while “Use screen text” is on. “Recent apps” are the apps that the user used in the last few minutes, before the app where they type now.
screen-text-previous-app = Usar el texto de la pantalla de las apps recientes
screen-text-previous-app-description = Las sugerencias pueden usar el texto de las apps que usaste en los últimos minutos. Funciona entre apps que tienen la escritura anterior en «Todas las apps». TypeAlike no guarda este texto de la pantalla y nunca lee gestores de contraseñas, ventanas privadas ni ventanas de inicio de sesión.
# A switch below “Use screen text from recent apps”. It shows only while that switch is on. A “terminal” is a window or a panel for typed commands, such as the Terminal app or the terminal of a code editor.
screen-text-recent-terminals = Usar el texto del terminal en otras apps
screen-text-recent-terminals-description = Las sugerencias en otras apps pueden usar el texto que un terminal mostró en los últimos minutos, como los resultados de unas pruebas. Esto incluye el terminal de un editor de código y las apps de terminal con la escritura anterior desactivada. Un terminal puede mostrar contraseñas y claves secretas, y las sugerencias pueden entonces contenerlas.
screen-text-permission = Algunas apps no dan su texto a TypeAlike. Para leerlo de una imagen de la ventana, TypeAlike necesita el permiso de Grabación de pantalla y del audio del sistema.
screen-text-open-system-settings = Abrir Ajustes del Sistema
screen-text-footer = TypeAlike lee el texto copiado y el texto de la pantalla solo en este equipo.

## The About you pane of the settings window, and the step of the setup about the user.

about-you-title = Sobre ti
personalization-name = Tu nombre
personalization-name-description = Las sugerencias pueden usar tu nombre, por ejemplo para firmar un correo.
personalization-notes-example = Empezar con un ejemplo
# The description of “Start from an example” in the step of the setup about the user.
personalization-notes-example-description = Elige el ejemplo más parecido a tu forma de escribir. Después cambia las notas de abajo.
personalization-notes = Notas sobre ti
personalization-notes-description = Escribe algunos datos breves que ayuden a las sugerencias, como tu trabajo y tus idiomas. Escríbelos en primera persona, por ejemplo: «Escribo correos breves».

## The Earlier writing pane of the settings window. The setup step “Choose what suggestions can use” also shows “Use earlier writing”.

earlier-writing-title = Escritura anterior
earlier-writing-footer = TypeAlike no guarda el texto de los campos de contraseña.
personalization-history = Usar la escritura anterior
personalization-history-description = TypeAlike guarda el texto que escribes en un archivo cifrado en este equipo. Las sugerencias usan entonces tus palabras y tu estilo. Si desactivas esto, el texto guardado se queda hasta que lo eliminas al final de esta página.
personalization-kept-texts = Texto que se guarda
personalization-kept-texts-description = TypeAlike guarda tu texto cuando lo terminas, por ejemplo cuando envías un mensaje.
personalization-kept-texts-accepted = Solo el texto donde usaste una sugerencia
personalization-kept-texts-all = Todo el texto
personalization-reply-words = Aprender de los mensajes que respondes
personalization-reply-words-description = En un chat o un correo, TypeAlike también guarda algunas palabras del mensaje que respondes. Las sugerencias usan entonces tus respuestas anteriores a mensajes parecidos. Si desactivas esto, TypeAlike elimina estas palabras.
personalization-word-choice = Elección de palabras
personalization-word-choice-description = Las sugerencias usan más las palabras que escribes a menudo. Con un nivel más alto aparecen más de tus palabras, pero las sugerencias son incorrectas más a menudo.
personalization-word-choice-off = Desactivada
personalization-word-choice-light = Leve
personalization-word-choice-medium = Media
personalization-word-choice-strong = Fuerte
personalization-word-choice-needs-history = Para usar este ajuste, activa «Usar la escritura anterior».
personalization-delete-description = TypeAlike elimina todo el texto que guardó. No puedes deshacer esta acción.
personalization-delete = Eliminar toda la escritura anterior
personalization-delete-confirm = Presiona otra vez para eliminar

## The Energy saving pane of the settings window.

energy-saving-title = Ahorro de energía
# The footer below the four stops. “Stop in energy saver” is not a stop to free memory, and its own description tells when suggestions start again.
energy-saving-footer = Cuando las sugerencias se detienen para liberar memoria, vuelven cuando escribes en un campo de texto.
energy-saving-idle-timeout = Detener tras un tiempo sin uso
energy-saving-idle-timeout-description = Si no escribes ni haces clic durante este tiempo, las sugerencias se detienen para liberar memoria.
energy-saving-idle-timeout-off = Nunca
energy-saving-idle-timeout-15 = 15 minutos
energy-saving-idle-timeout-30 = 30 minutos
energy-saving-idle-timeout-60 = 60 minutos
energy-saving-energy-saver = Detener con ahorro de energía
energy-saving-energy-saver-description = Mientras el ahorro de energía o el modo de bajo consumo está activado, las sugerencias se detienen para ahorrar energía. Vuelven cuando se desactiva.
energy-saving-energy-saver-stopped = Las sugerencias están desactivadas mientras el equipo ahorra energía.
energy-saving-game = Detener durante juegos
energy-saving-game-description = Mientras juegas, las sugerencias se detienen para dejar memoria libre al juego.
energy-saving-full-screen = Detener en pantalla completa
energy-saving-full-screen-description = Mientras una app ocupa toda la pantalla, como un video o un juego, las sugerencias se detienen para liberar memoria.
energy-saving-gpu-memory = Detener con la tarjeta gráfica llena
energy-saving-gpu-memory-description = Mientras otras apps, como un juego, usan casi toda la memoria de la tarjeta gráfica, las sugerencias se detienen para dejarles memoria libre. Vuelven cuando las apps usan menos memoria.
energy-saving-preparation = Preparar las sugerencias antes
energy-saving-preparation-description = Cuando entras en un campo de texto, el modelo lee su texto de inmediato. La primera sugerencia aparece antes, pero esto usa más energía.

## The Permissions pane of the settings window. It shows only on an OS that asks the user for permissions (macOS). The labels are the names of the permissions in System Settings.

permissions-title = Permisos
permissions-accessibility = Accesibilidad
permissions-accessibility-description = TypeAlike necesita este permiso para leer el texto donde escribes y para escribir una sugerencia cuando pulsas Tab. Sin él, no aparece ninguna sugerencia.
permissions-screen-recording = Grabación de pantalla y del audio del sistema
permissions-screen-recording-description = Algunas apps no dan su texto a TypeAlike. Con este permiso, TypeAlike lee su texto de una imagen de la ventana. Las sugerencias también funcionan sin él.
permissions-granted = Permitido
permissions-give-access = Dar acceso
permissions-footer = Cuando Ajustes del Sistema te pida que cierres y vuelvas a abrir TypeAlike, hazlo para que TypeAlike pueda usar el nuevo permiso.

## The About pane of the settings window: the version of TypeAlike, the check for a newer version, its install and the licenses of the third-party software. $version is a version number, such as 0.4.0.

about-title = Acerca de
about-version = TypeAlike { $version }
about-check-for-updates = Buscar actualizaciones
about-checking = Buscando actualizaciones…
about-up-to-date = Esta es la versión más reciente.
about-update-available = La versión { $version } está disponible.
about-download = Descargar
about-check-failed = TypeAlike no puede buscar actualizaciones. Revisa tu conexión a internet.
about-try-again = Reintentar
about-keep-up-to-date = Mantener TypeAlike actualizado
about-keep-up-to-date-description = TypeAlike busca una nueva versión una vez al día. La instala y se reinicia.
about-downloading = Descargando la versión { $version }…
about-install-waiting = La versión { $version } se instalará cuando termine la descarga del modelo.
about-installing = Instalando la versión { $version }…
about-install-failed = TypeAlike no puede instalar la versión { $version }.
about-source-code = Ver el código fuente
about-footer = TypeAlike es software libre bajo la Licencia Pública General de GNU, versión 3 o posterior.
about-libraries-heading = Software de terceros
about-libraries-footer = TypeAlike contiene este software de código abierto. Cada biblioteca tiene su propia licencia.
about-show-license = Ver licencia
about-back-to-libraries = Volver a la lista

## The examples of the notes about the writer, in the menu “Start from an example” of the About you pane and of the setup. The text of each example goes into the notes, in the first person, and the model reads it.

notes-example-own = Tus propias notas
notes-example-general = Escritura cotidiana
notes-example-general-text = Escribo mensajes claros y amables. Mantengo el tono de la conversación.
notes-example-work = Correos de trabajo
notes-example-work-text = Escribo correos y mensajes de trabajo. Uso un tono amable y profesional, y mis mensajes son breves y claros.
notes-example-support = Atención al cliente
notes-example-support-text = Respondo las preguntas de los clientes. Soy amable y paciente, y doy pasos claros que resuelven el problema.
notes-example-chats = Chats con familia y amigos
notes-example-chats-text = Chateo con mi familia y mis amigos. Escribo mensajes breves e informales.
notes-example-study = Estudios
notes-example-study-text = Estudio. Escribo ensayos, apuntes y correos a mis profesores con un estilo claro y correcto.
notes-example-software = Desarrollo de software
notes-example-software-text = Trabajo en desarrollo de software. Escribo revisiones de código, informes de errores y documentos técnicos. Uso los nombres exactos del código y de las herramientas.

## The setup, which shows when TypeAlike starts for the first time and after a reset of the settings. After the welcome, the steps are in four chapters, and then the last step shows. “Privacy” has what suggestions can use and the permission on macOS. “Model” has the model download. “About you” has the writing languages on Windows, and the name and the notes. “Suggestions” has how suggestions work. Each step of a chapter shows the chapter name in small text above its title. After the setup, it shows only the permission step when TypeAlike lacks a permission. $number is the number of the step, and $count is the number of steps between the welcome and the last step. $percent is a whole number from 0 to 100. The welcome step has a practice field: the start text, then the suggestion after it in gray, and a key cap. The user presses Tab to type the suggestion one word at a time, and a hint below the field tells what to do next.

setup-window-title = Configuración de TypeAlike
setup-progress = Paso { $number } de { $count }
setup-chapter-privacy = Privacidad
setup-chapter-model = Modelo
setup-chapter-you = Sobre ti
setup-chapter-suggestions = Sugerencias
setup-back = Atrás
setup-continue = Continuar
setup-start = Empezar
setup-finish = Terminar
# The default button of the setup that shows only the permission step. It closes the window after the user gave the permission.
setup-done = Listo
setup-welcome-title = Te damos la bienvenida a TypeAlike
setup-welcome-body = Mientras escribes en cualquier app, TypeAlike sugiere las palabras siguientes.
setup-practice-start = Gracias por la respuesta. Te envío el
# The suggestion after the start text. It has no final period, and it has exactly three words, so that three presses of Tab type it.
setup-practice-suggestion = informe el viernes
setup-practice-key = Tab
# The name of the practice field for screen readers.
setup-practice-label = Campo de práctica
setup-practice-hint-start = Pruébalo: presiona Tab para escribir la palabra siguiente.
# While the user typed a part of the suggestion, and the rest of it shows.
setup-practice-hint-partway = Presiona Tab otra vez para cada palabra.
# After a letter that is not in the suggestion, which hides the suggestion. It names no key, because the key that deletes a letter has another name on each OS.
setup-practice-hint-off = Las demás teclas funcionan como siempre. Borra las letras de más para ver la sugerencia otra vez.
# After the user typed the whole suggestion.
setup-practice-hint-done = Así funciona en todas las apps. Solo conservas las palabras que quieres.
# The button that starts the practice again, after the user typed the whole suggestion.
setup-practice-again = Probar otra vez
# What a screen reader says when the suggestion shows. $suggestion is the part of the suggestion that shows, in the language of the UI.
setup-practice-spoken = Sugerencia: { $suggestion }
setup-model-title = Descarga el modelo
setup-model-select-title = Elige el modelo
# Below the recommended model on the model step. The user can press “Continue” while the model downloads.
setup-model-footer = TypeAlike necesita este modelo para escribir sugerencias. Lo descargas una sola vez y puedes continuar durante la descarga.
# The status line in the footer of the setup while the model downloads. The model step does not show it, because its row shows the progress.
setup-download-running = Descargando el modelo: { $percent } %
setup-download-finished = El modelo está listo.
# The status line after the model download failed. The last step then shows the model again with its button.
setup-download-failed = La descarga del modelo falló. Inténtalo de nuevo al final de la configuración.
setup-model-checking = Revisando la tarjeta gráfica…
setup-permission-title = Da a TypeAlike acceso a los campos de texto
setup-permission-body = Haz clic en «Dar acceso». Después activa TypeAlike en Ajustes del Sistema y vuelve a esta ventana.
setup-languages-title = Elige tus idiomas de escritura
setup-about-title = Cuéntale a TypeAlike sobre ti
setup-sources-title = Elige qué pueden usar las sugerencias
setup-history-description = TypeAlike guarda lo que escribes en un archivo cifrado en este equipo. Así las sugerencias usan tus palabras y tu estilo. Puedes eliminar este texto en la página Escritura anterior.
setup-sources-footer = TypeAlike usa internet solo para buscar y descargar modelos, para descargar diccionarios y para obtener sus nuevas versiones. No guarda el texto de los campos de contraseña.
setup-suggestions-title = Elige cómo funcionan las sugerencias
setup-ready-title = TypeAlike está listo
setup-ready-body = Pruébalo ahora en cualquier app, como tu correo o un chat.
setup-almost-ready-title = TypeAlike está casi listo
# The last step while the model downloads. The footer line shows the progress.
setup-almost-ready-body = Las sugerencias empiezan a funcionar cuando termine la descarga del modelo. Luego pruébalas en cualquier app, como tu correo o un chat.
# The last step when no model is on the computer and no download runs. The recommended model shows below this text, with its button.
setup-model-missing-body = TypeAlike necesita un modelo para escribir sugerencias. Descarga el modelo aquí abajo para terminar la configuración.
setup-tray-notification-area = TypeAlike está en el área de notificaciones de la barra de tareas. Usa su icono para pausar las sugerencias o para abrir los ajustes.
setup-tray-menu-bar = TypeAlike está en la barra de menús. Usa su icono para pausar las sugerencias o para abrir los ajustes.
