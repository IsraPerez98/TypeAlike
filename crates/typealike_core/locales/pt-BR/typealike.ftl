## The tray menu on Windows, the menu bar menu on macOS and the first entry of the badge menu.

menu-pause = Pausar sugestões
menu-resume = Retomar sugestões
menu-settings = Ajustes…
menu-quit = Sair do TypeAlike

## The name of TypeAlike and its status, in the tooltip of the tray icon and for screen readers at the badge.

status-active = TypeAlike
status-paused = TypeAlike (pausado)
status-off-here = TypeAlike (desativado aqui)
status-energy-saver = TypeAlike (desativado enquanto o computador economiza energia)
status-game = TypeAlike (desativado enquanto você joga)
status-full-screen = TypeAlike (desativado enquanto um app ocupa a tela inteira)
status-gpu-memory = TypeAlike (desativado enquanto a placa de vídeo está cheia)

## The menu of the badge at the caret. The page of an app in the Apps and websites pane uses the same texts for its rows, below a heading with the name of the app. $app is the name of an app, and $host is the host of a website, such as mail.example.com.

badge-app-suggestions = Mostrar sugestões em { $app }
badge-site-suggestions = Mostrar sugestões em { $host }
badge-private-windows = Parar as sugestões em janelas privativas
badge-app-screen-text = Usar o texto da tela em { $app }
badge-app-earlier-writing = Textos anteriores em { $app }

## The choices of the earlier writing of an app, on the page of the app in the Apps and websites pane and in the badge menu.

history-scope-off = Desativado
history-scope-this-app = Apenas este app
history-scope-all-apps = Todos os apps

## The list of apps in the Apps and websites pane, and the page of one app that opens from the list. The page has a back button, the name of the app as its heading, and three rows with the texts of the badge menu. $app is the name of an app.

app-list-heading = Apps
app-list-empty = Ainda não apareceu nenhuma sugestão em um app.
app-list-footer = Quando uma sugestão aparece em um app pela primeira vez, o TypeAlike adiciona o app a esta lista.
# The name that screen readers say for the button at the end of each row of the list of apps. The button opens the page of the app. It is also the tooltip of the button.
app-list-open = Alterar os ajustes de { $app }
# A link on the Earlier writing pane and on the Copied and screen text pane. It opens the Apps and websites pane, where each app has its own page.
app-list-link = Alterar os ajustes de cada app
app-page-back = Voltar aos apps
# Shows on the page of an app while “Use screen text” is off on the Copied and screen text pane. The button turns it on for all apps.
app-page-screen-text-off = O texto da tela está desativado em todos os apps.
app-page-turn-on-screen-text = Ativar o texto da tela
# Shows on the page of an app while “Use earlier writing” is off on the Earlier writing pane. The button turns it on for all apps.
app-page-earlier-writing-off = Os textos anteriores estão desativados em todos os apps.
app-page-turn-on-earlier-writing = Ativar os textos anteriores
app-page-footer = O TypeAlike guarda os textos anteriores criptografados neste computador. Com “Apenas este app”, os textos anteriores deste app ajudam só neste app. Os apps com “Todos os apps” compartilham os textos anteriores. Quando você seleciona “Desativado”, o TypeAlike exclui os textos anteriores deste app.

## The General pane of the settings window.

general-title = Geral
general-autostart = Abrir no início da sessão
# The description of “Open at login” in the last step of the setup.
general-autostart-description = O TypeAlike abre sempre que você inicia a sessão, sem que você precise abri-lo.
general-language = Idioma de exibição
general-language-description = As sugestões continuam no idioma do seu texto.
# The first entry of the language menu. The other entries are the names of the languages, which stay the same in each language.
general-language-system = Idioma do sistema
general-reset = Redefinir todos os ajustes
general-reset-description = Todos os ajustes voltam ao padrão, e a configuração inicial abre de novo. Seus modelos baixados e seus textos anteriores são mantidos.
general-reset-confirm = Pressione de novo para redefinir

## The Suggestions pane of the settings window. The step of the setup about suggestions also shows its settings.

suggestions-title = Sugestões
general-length = Tamanho das sugestões
general-length-description = Uma sugestão mais curta aparece mais rápido.
general-length-very-short = Muito curto
general-length-short = Curto
general-length-medium = Médio
general-length-long = Longo
general-length-very-long = Muito longo
general-length-processor-note = Quando o modelo é executado no processador, as sugestões são curtas ou muito curtas, para que apareçam mais rápido.
general-sentence-end = Parar no fim de uma frase
general-sentence-end-description = Uma sugestão termina depois da primeira frase que ela completa.
general-sentence-end-off-note = As sugestões costumam errar depois da primeira frase. Ative esta opção para que elas parem ali.
general-display = Mostrar palavra por palavra
general-display-description = Cada palavra de uma sugestão aparece assim que o modelo a escreve. A primeira palavra aparece mais rápido, mas a sugestão cresce enquanto você a lê.
general-typo-fix = Corrigir erros de digitação
general-typo-fix-description = Quando uma palavra que você digita parece ter um erro de digitação, a sugestão mostra a palavra correta. Pressione Tab para inseri-la. Um nome raro também pode parecer um erro de digitação e receber uma correção errada ou nenhuma sugestão.

## The Writing languages pane of the settings window, only on Windows, and the step of the setup that shows its list. The menu “Add a language” lists the names of the languages, which stay the same in each language.

languages-title = Idiomas de escrita
languages-footer = O TypeAlike verifica a ortografia de cada sugestão nos idiomas em que você escreve.
languages-heading = Seus idiomas
languages-add = Adicionar um idioma
languages-add-description-download = Quando este computador não tem um dicionário para um idioma, o TypeAlike baixa um.
# The first entry of the menu "Add a language". It adds no language.
languages-add-choose = Escolha um idioma
languages-remove = Remover
languages-no-dictionary = O TypeAlike não consegue verificar a ortografia deste idioma.
languages-error-offline = O TypeAlike não consegue baixar o dicionário. Verifique sua conexão com a internet.
languages-error-server = O TypeAlike não consegue obter o dicionário agora. Tente de novo mais tarde.
languages-error-storage = O TypeAlike não consegue salvar o dicionário neste computador. Verifique se há espaço livre no disco.

## The menu of the suggestion model and its status, in the Models pane. Before the first download, the note “model-needed” can also show on the General pane.

model-menu = Modelo de sugestões
model-menu-select = Selecione um modelo
model-menu-none = Nenhum modelo baixado
model-needed = O TypeAlike precisa de um modelo para escrever sugestões. Baixe o modelo recomendado abaixo.
model-recommended = Recomendado para este computador
model-recommendation-unknown-gpu = O TypeAlike não consegue ler a memória da placa de vídeo, então recomenda um modelo que cabe na maioria das placas de vídeo.
model-starting = Iniciando o modelo…
model-paused = As sugestões estão pausadas. Para retomá-las, selecione “Retomar sugestões” no menu do TypeAlike.
model-energy-saver = As sugestões ficam desativadas enquanto o computador economiza energia. Para usá-las agora, desative “Parar na economia de energia”.
model-game = As sugestões pararam para liberar memória para um jogo. Elas voltam quando você digitar em um campo de texto.
model-full-screen = As sugestões pararam para liberar memória para um app em tela cheia. Elas voltam quando você digitar em um campo de texto.
model-gpu-memory = As sugestões pararam para liberar memória da placa de vídeo para outros apps. Elas voltam quando os apps usarem menos memória e você digitar em um campo de texto.
model-idle = As sugestões pararam para liberar memória, porque você não digitou nem clicou por algum tempo. Elas voltam quando você digitar em um campo de texto.
model-error-missing = O TypeAlike não encontra o arquivo do modelo. Baixe o modelo de novo.
model-error-invalid = O TypeAlike não consegue usar este modelo. O arquivo pode estar danificado ou ser de um tipo que o TypeAlike não aceita. Baixe-o de novo ou selecione outro modelo.
model-error-too-large = O modelo não cabe na memória livre da placa de vídeo. Selecione um modelo menor.
model-error-hardware = O TypeAlike não consegue executar o modelo nesta placa de vídeo. Em “Executar o modelo em”, selecione outra opção.
model-error-no-model = Selecione um modelo primeiro.
model-error-text-too-long = O texto é longo demais para este modelo. Use um texto mais curto.
model-error-failed = O TypeAlike não conseguiu escrever uma sugestão. Tente de novo.
model-error-superseded = O TypeAlike parou esta sugestão para escrever uma mais recente.

## The Models pane of the settings window. $developer is the company that made a model, such as Google. $owner is the account on Hugging Face that shares a model. $query is the text that the user searched for.

models-title = Modelos
models-footer = Um modelo neste computador escreve as sugestões. O texto que você digita em outros apps nunca sai deste computador.
models-model-description = Um modelo menor é mais rápido e precisa de menos memória, mas suas sugestões erram com mais frequência.
models-hardware = Executar o modelo em
models-hardware-description = Uma placa de vídeo executa o modelo mais rápido que o processador, mas o modelo inteiro precisa caber na memória dela.
models-hardware-processor = Processador (CPU)
models-hardware-graphics-card = Placa de vídeo (Vulkan)
models-hardware-nvidia = Placa de vídeo NVIDIA (CUDA)
# The link below the lists of models, and in the model step of the setup. It opens the search of Hugging Face.
models-search-other = Pesquisar outros modelos
# The back button of the search of Hugging Face. It shows the Models pane again.
models-back-to-models = Voltar aos modelos
models-search = Pesquisar no Hugging Face
models-search-placeholder = Nome de um modelo
models-search-button = Pesquisar
models-recommended-heading = Modelos recomendados
models-developer = Por { $developer }
models-developer-recommended = Por { $developer } · Recomendado para este computador
models-searching = Pesquisando no Hugging Face…
models-results-heading = Resultados para “{ $query }”
models-results-footer = A lista mostra só os modelos que o TypeAlike pode usar. Os modelos com mais downloads aparecem primeiro.
models-no-results = Nenhum modelo do Hugging Face corresponde a “{ $query }”. Tente outras palavras.
models-owner = Por { $owner }
models-owner-gated = Por { $owner } · O TypeAlike não pode baixar este modelo
models-show-files = Mostrar arquivos
models-back-to-results = Voltar aos resultados
models-files-loading = Obtendo a lista de arquivos…
models-files-footer = Cada arquivo é o mesmo modelo em outro tamanho. Um arquivo menor é mais rápido, mas suas sugestões erram com mais frequência. Se estiver em dúvida, selecione um arquivo Q4_K_M.
models-no-files = Este modelo não tem arquivos que o TypeAlike possa usar.
models-downloaded-heading = Modelos baixados
models-download = Baixar
models-cancel-download = Cancelar download
models-canceling = Cancelando o download…
models-delete = Excluir
models-try-again = Tentar de novo
models-error-offline = O TypeAlike não consegue se conectar ao Hugging Face. Verifique sua conexão com a internet.
models-error-account = O TypeAlike não pode baixar este modelo, porque ele exige uma conta do Hugging Face. Selecione outro modelo.
models-error-not-found = O Hugging Face não encontra este modelo. Pesquise o modelo de novo.
models-error-server = O Hugging Face não está disponível. Tente de novo mais tarde.
models-error-response = O Hugging Face enviou uma resposta inválida. Tente de novo mais tarde.
models-error-storage = O TypeAlike não consegue salvar o modelo. Verifique se há espaço livre no disco.
models-error-canceled = O download parou antes de terminar.

## The numbers of the Models pane. $count is a count of downloads: a whole number below one thousand, else a number of thousands, millions or billions, with one digit after the decimal separator when it is not zero, such as 1.2 or 15. $percent is a whole number from 0 to 100. $size is a file size: a whole number of bytes, kilobytes or megabytes, or a number of gigabytes with one digit after the decimal separator, such as 2.5.

models-downloads =
    { $count ->
        [0] { $count } downloads
        [one] { $count } download
       *[other] { $count } downloads
    }
models-downloads-thousands = { $count } mil downloads
models-downloads-millions =
    { $count ->
        [one] { $count } milhão de downloads
       *[other] { $count } milhões de downloads
    }
models-downloads-billions =
    { $count ->
        [one] { $count } bilhão de downloads
       *[other] { $count } bilhões de downloads
    }
models-download-progress = { $percent }% baixado
models-size-bytes =
    { $size ->
        [0] { $size } bytes
        [one] { $size } byte
       *[other] { $size } bytes
    }
models-size-kilobytes = { $size } KB
models-size-megabytes = { $size } MB
models-size-gigabytes = { $size } GB

## The Apps and websites pane of the settings window.

suggestion-places-title = Apps e sites
suggestion-places-websites = Sites
suggestion-places-no-websites = Ainda não apareceu nenhuma sugestão em um site.
suggestion-places-websites-footer = Quando uma sugestão aparece em um site pela primeira vez, o TypeAlike adiciona o site a esta lista.
suggestion-places-private-windows = Parar em janelas privativas
suggestion-places-private-windows-description = Em uma janela privativa ou anônima de um navegador, o TypeAlike não mostra sugestões, não lê o texto da tela e não salva nada do que você digita.

## The Copied and screen text pane of the settings window. The setup step “Choose what suggestions can use” also shows the two screen text switches with their descriptions.

screen-text-title = Texto copiado e da tela
screen-text-clipboard = Usar o texto copiado
screen-text-clipboard-description = As sugestões podem usar o texto que você copia. O TypeAlike o lê só enquanto você usa um campo de texto e não o salva.
screen-text-switch = Usar o texto da tela
screen-text-switch-description = As sugestões podem usar o texto perto do campo onde você digita, como as últimas mensagens de um chat. Junto com seus textos anteriores, o TypeAlike também salva algumas palavras das mensagens que você responde.
# A switch below “Use screen text”. It shows only while “Use screen text” is on. “Recent apps” are the apps that the user used in the last few minutes, before the app where they type now.
screen-text-previous-app = Usar o texto da tela dos apps recentes
screen-text-previous-app-description = As sugestões podem usar o texto dos apps que você usou nos últimos minutos. Funciona entre apps com os textos anteriores em “Todos os apps”. O TypeAlike não salva esse texto da tela e nunca lê gerenciadores de senhas, janelas privativas nem janelas de login.
# A switch below “Use screen text from recent apps”. It shows only while that switch is on. A “terminal” is a window or a panel for typed commands, such as the Terminal app or the terminal of a code editor.
screen-text-recent-terminals = Usar o texto do terminal em outros apps
screen-text-recent-terminals-description = As sugestões em outros apps podem usar o texto que um terminal mostrou nos últimos minutos, como resultados de testes. Isso inclui o terminal de um editor de código e os apps de terminal com os textos anteriores desativados. Um terminal pode mostrar senhas e chaves secretas, e as sugestões podem então contê-las.
screen-text-permission = Alguns apps não dão o texto deles ao TypeAlike. Para ler esse texto em uma imagem da janela, o TypeAlike precisa da permissão Gravação do Áudio do Sistema e da Tela.
screen-text-open-system-settings = Abrir Ajustes do Sistema
screen-text-footer = O TypeAlike lê o texto copiado e o texto da tela só neste computador.

## The About you pane of the settings window, and the step of the setup about the user.

about-you-title = Sobre você
personalization-name = Seu nome
personalization-name-description = As sugestões podem usar seu nome, por exemplo, para assinar um e-mail.
personalization-notes-example = Começar com um exemplo
# The description of “Start from an example” in the step of the setup about the user.
personalization-notes-example-description = Selecione o exemplo mais parecido com seu jeito de escrever. Depois, altere as notas abaixo.
personalization-notes = Notas sobre você
personalization-notes-description = Escreva alguns fatos curtos que ajudem as sugestões, como sua profissão e seus idiomas. Escreva em primeira pessoa, por exemplo: “Escrevo e-mails curtos.”

## The Earlier writing pane of the settings window. The setup step “Choose what suggestions can use” also shows “Use earlier writing”.

earlier-writing-title = Textos anteriores
earlier-writing-footer = O TypeAlike não salva o texto de campos de senha.
personalization-history = Usar textos anteriores
personalization-history-description = O TypeAlike salva o texto que você escreve em um arquivo criptografado neste computador. As sugestões passam a usar suas palavras e seu estilo. Se você desativar esta opção, o texto salvo fica guardado até você excluí-lo no fim desta página.
personalization-kept-texts = Texto a salvar
personalization-kept-texts-description = O TypeAlike salva seu texto quando você o termina, por exemplo, quando envia uma mensagem.
personalization-kept-texts-accepted = Só o texto em que você usou uma sugestão
personalization-kept-texts-all = Todo o texto
personalization-reply-words = Aprender com as mensagens que você responde
personalization-reply-words-description = Em um chat ou e-mail, o TypeAlike também salva algumas palavras da mensagem que você responde. As sugestões passam a usar suas respostas anteriores a mensagens parecidas. Se você desativar esta opção, o TypeAlike exclui essas palavras.
personalization-word-choice = Escolha de palavras
personalization-word-choice-description = As sugestões usam mais as palavras que você escreve com frequência. Um nível mais forte usa mais palavras suas, mas as sugestões erram com mais frequência.
personalization-word-choice-off = Desativada
personalization-word-choice-light = Leve
personalization-word-choice-medium = Média
personalization-word-choice-strong = Forte
personalization-word-choice-needs-history = Para usar este ajuste, ative “Usar textos anteriores”.
personalization-delete-description = O TypeAlike exclui todo o texto que salvou. Não é possível desfazer esta ação.
personalization-delete = Excluir todos os textos anteriores
personalization-delete-confirm = Pressione de novo para excluir

## The Energy saving pane of the settings window.

energy-saving-title = Economia de energia
# The footer below the four stops. “Stop in energy saver” is not a stop to free memory, and its own description tells when suggestions start again.
energy-saving-footer = Quando as sugestões param para liberar memória, elas voltam quando você digitar em um campo de texto.
energy-saving-idle-timeout = Parar após um tempo sem uso
energy-saving-idle-timeout-description = Se você não digitar nem clicar durante esse tempo, as sugestões param para liberar memória.
energy-saving-idle-timeout-off = Nunca
energy-saving-idle-timeout-15 = 15 minutos
energy-saving-idle-timeout-30 = 30 minutos
energy-saving-idle-timeout-60 = 60 minutos
energy-saving-energy-saver = Parar na economia de energia
energy-saving-energy-saver-description = Enquanto a economia de energia ou o Modo Pouca Energia estiver ativado, as sugestões param para economizar energia. Elas voltam quando ele é desativado.
energy-saving-energy-saver-stopped = As sugestões ficam desativadas enquanto o computador economiza energia.
energy-saving-game = Parar durante jogos
energy-saving-game-description = Enquanto você joga, as sugestões param para liberar memória para o jogo.
energy-saving-full-screen = Parar em tela cheia
energy-saving-full-screen-description = Enquanto um app ocupa a tela inteira, como um vídeo ou um jogo, as sugestões param para liberar memória.
energy-saving-gpu-memory = Parar com a placa de vídeo cheia
energy-saving-gpu-memory-description = Enquanto outros apps, como um jogo, usam quase toda a memória da placa de vídeo, as sugestões param para liberar memória para eles. Elas voltam quando os apps usarem menos memória.
energy-saving-preparation = Preparar sugestões com antecedência
energy-saving-preparation-description = Quando você entra em um campo de texto, o modelo lê o texto dele na hora. A primeira sugestão aparece mais rápido, mas isso usa mais energia.

## The Permissions pane of the settings window. It shows only on an OS that asks the user for permissions (macOS). The labels are the names of the permissions in System Settings.

permissions-title = Permissões
permissions-accessibility = Acessibilidade
permissions-accessibility-description = O TypeAlike precisa desta permissão para ler o texto onde você digita e para inserir uma sugestão quando você pressiona Tab. Sem ela, nenhuma sugestão aparece.
permissions-screen-recording = Gravação do Áudio do Sistema e da Tela
permissions-screen-recording-description = Alguns apps não dão o texto deles ao TypeAlike. Com esta permissão, o TypeAlike lê esse texto em uma imagem da janela. As sugestões também funcionam sem ela.
permissions-granted = Permitido
permissions-give-access = Dar acesso
permissions-footer = Quando os Ajustes do Sistema pedirem para você sair do TypeAlike e abri-lo de novo, faça isso para que o TypeAlike possa usar a nova permissão.

## The About pane of the settings window: the version of TypeAlike, the check for a newer version, its install and the licenses of the third-party software. $version is a version number, such as 0.4.0.

about-title = Sobre
about-version = TypeAlike { $version }
about-check-for-updates = Verificar atualizações
about-checking = Verificando atualizações…
about-up-to-date = Esta é a versão mais recente.
about-update-available = A versão { $version } está disponível.
about-download = Baixar
about-check-failed = O TypeAlike não consegue verificar atualizações. Verifique sua conexão com a internet.
about-try-again = Tentar de novo
about-keep-up-to-date = Manter o TypeAlike atualizado
about-keep-up-to-date-description = O TypeAlike procura uma nova versão uma vez por dia. Ele instala a nova versão e reinicia.
about-downloading = Baixando a versão { $version }…
about-install-waiting = A versão { $version } será instalada quando o download do modelo terminar.
about-installing = Instalando a versão { $version }…
about-install-failed = O TypeAlike não consegue instalar a versão { $version }.
about-source-code = Ver o código-fonte
about-footer = O TypeAlike é software livre sob a Licença Pública Geral GNU, versão 3 ou posterior.
about-libraries-heading = Software de terceiros
about-libraries-footer = O TypeAlike contém este software de código aberto. Cada biblioteca tem a própria licença.
about-show-license = Ver licença
about-back-to-libraries = Voltar à lista

## The examples of the notes about the writer, in the menu “Start from an example” of the About you pane and of the setup. The text of each example goes into the notes, in the first person, and the model reads it.

notes-example-own = Suas próprias notas
notes-example-general = Escrita do dia a dia
notes-example-general-text = Escrevo mensagens claras e cordiais. Mantenho o tom da conversa.
notes-example-work = E-mails de trabalho
notes-example-work-text = Escrevo e-mails e mensagens no trabalho. Uso um tom educado e profissional, e minhas mensagens são curtas e claras.
notes-example-support = Atendimento ao cliente
notes-example-support-text = Respondo perguntas de clientes. Sou gentil e paciente, e explico com clareza os passos para resolver o problema.
notes-example-chats = Conversas com amigos e família
notes-example-chats-text = Converso com amigos e família. Escrevo mensagens curtas e informais.
notes-example-study = Escola e estudos
notes-example-study-text = Sou estudante. Escrevo redações, anotações e e-mails para meus professores com um estilo claro e correto.
notes-example-software = Desenvolvimento de software
notes-example-software-text = Trabalho com desenvolvimento de software. Escrevo revisões de código, relatórios de bugs e documentos técnicos. Uso os nomes exatos do código e das ferramentas.

## The setup, which shows when TypeAlike starts for the first time and after a reset of the settings. After the welcome, the steps are in four chapters, and then the last step shows. “Privacy” has what suggestions can use and the permission on macOS. “Model” has the model download. “About you” has the writing languages on Windows, and the name and the notes. “Suggestions” has how suggestions work. Each step of a chapter shows the chapter name in small text above its title. After the setup, it shows only the permission step when TypeAlike lacks a permission. $number is the number of the step, and $count is the number of steps between the welcome and the last step. $percent is a whole number from 0 to 100. The welcome step has a practice field: the start text, then the suggestion after it in gray, and a key cap. The user presses Tab to type the suggestion one word at a time, and a hint below the field tells what to do next.

setup-window-title = Configuração do TypeAlike
setup-progress = Etapa { $number } de { $count }
setup-chapter-privacy = Privacidade
setup-chapter-model = Modelo
setup-chapter-you = Sobre você
setup-chapter-suggestions = Sugestões
setup-back = Voltar
setup-continue = Continuar
setup-start = Começar
setup-finish = Concluir
# The default button of the setup that shows only the permission step. It closes the window after the user gave the permission.
setup-done = Concluído
setup-welcome-title = Boas-vindas ao TypeAlike
setup-welcome-body = Ao digitar em qualquer app, o TypeAlike sugere as próximas palavras.
setup-practice-start = Agradeço a resposta rápida. Vou enviar o
# The suggestion after the start text. It has no final period, and it has exactly three words, so that three presses of Tab type it.
setup-practice-suggestion = relatório até sexta
setup-practice-key = Tab
# The name of the practice field for screen readers.
setup-practice-label = Campo de prática
setup-practice-hint-start = Experimente: pressione Tab para inserir a próxima palavra.
# While the user typed a part of the suggestion, and the rest of it shows.
setup-practice-hint-partway = Pressione Tab de novo para cada palavra.
# After a letter that is not in the suggestion, which hides the suggestion. It names no key, because the key that deletes a letter has another name on each OS.
setup-practice-hint-off = As outras teclas funcionam como sempre. Apague as letras a mais para ver a sugestão de novo.
# After the user typed the whole suggestion.
setup-practice-hint-done = É assim que funciona em todos os apps. Você fica só com as palavras que quiser.
# The button that starts the practice again, after the user typed the whole suggestion.
setup-practice-again = Tentar de novo
# What a screen reader says when the suggestion shows. $suggestion is the part of the suggestion that shows, in the language of the UI.
setup-practice-spoken = Sugestão: { $suggestion }
setup-model-title = Baixe o modelo
setup-model-select-title = Selecione o modelo
# Below the recommended model on the model step. The user can press “Continue” while the model downloads.
setup-model-footer = O TypeAlike precisa deste modelo para escrever sugestões. Você baixa o modelo só uma vez e pode continuar durante o download.
# The status line in the footer of the setup while the model downloads. The model step does not show it, because its row shows the progress.
setup-download-running = Baixando o modelo: { $percent }%
setup-download-finished = O modelo está pronto.
# The status line after the model download failed. The last step then shows the model again with its button.
setup-download-failed = O download do modelo falhou. Tente de novo no fim da configuração.
setup-model-checking = Verificando a placa de vídeo…
setup-permission-title = Dê ao TypeAlike acesso aos campos de texto
setup-permission-body = Clique em “Dar acesso”. Depois, ative o TypeAlike nos Ajustes do Sistema e volte a esta janela.
setup-languages-title = Escolha seus idiomas de escrita
setup-about-title = Conte ao TypeAlike sobre você
setup-sources-title = Escolha o que as sugestões podem usar
setup-history-description = O TypeAlike salva o que você escreve em um arquivo criptografado neste computador. Assim, as sugestões usam suas palavras e seu estilo. Você pode excluir esse texto na página Textos anteriores.
setup-sources-footer = O TypeAlike usa a internet só para encontrar e baixar modelos, para baixar dicionários e para baixar as novas versões dele. Ele não salva o texto de campos de senha.
setup-suggestions-title = Escolha como as sugestões funcionam
setup-ready-title = O TypeAlike está pronto
setup-ready-body = Experimente agora em qualquer app, como seu e-mail ou um chat.
setup-almost-ready-title = O TypeAlike está quase pronto
# The last step while the model downloads. The footer line shows the progress.
setup-almost-ready-body = As sugestões começam a funcionar quando o download do modelo terminar. Depois, experimente em qualquer app, como seu e-mail ou um chat.
# The last step when no model is on the computer and no download runs. The recommended model shows below this text, with its button.
setup-model-missing-body = O TypeAlike precisa de um modelo para escrever sugestões. Baixe o modelo abaixo para concluir a configuração.
setup-tray-notification-area = O TypeAlike fica na área de notificação da barra de tarefas. Use o ícone dele para pausar as sugestões ou abrir os ajustes.
setup-tray-menu-bar = O TypeAlike fica na barra de menus. Use o ícone dele para pausar as sugestões ou abrir os ajustes.
