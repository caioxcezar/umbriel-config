# Words used throughout: scratchpad = gaveta, workspace = espaço de trabalho, overview = visão geral,
# tiled = lado a lado, pinned = fixada, tab = aba, sandboxed = isolado, layout of windows = organização.

# Window text and messages. Text in { } is filled in by the app and must stay.

# The name of this language in this language. People find theirs by it in the menu of languages.
language-name = Português (Brasil)

app-title = Configurações do Umbriel
# The app's entry in the menu of installed apps. After a change, also update
# packaging/umbriel-config.desktop. A test shows the expected text.
desktop-comment = Mude a aparência e o funcionamento do Umbriel
# Words people may search for, each followed by a semicolon.
desktop-keywords = aparência;atalhos;compositor;janelas;monitor;teclado;tela;wayland;
# Placed between the items of a list.
list-separator = { ", " }

search = Buscar nas configurações
save = Salvar
discard = Descartar
unsaved = Alterações não salvas
nothing-found = Nada a mostrar.

set = Definir
reset = Redefinir
not-set = Não definido
set-elsewhere = Definido por outro arquivo
# Read out by screen readers. { $setting } is a name such as "Top left corner action" and { $control }
# the text of a button or field that belongs to it, such as "Reset".
control-name = { $setting }: { $control }
# In the row of a screen corner.
corner-action = Ação
corner-delay = Atraso em milissegundos
set-separately = Definido abaixo para cada direção
automatic = Automático
custom = Personalizado…
none = Nenhum
add = Adicionar
remove = Remover
move-earlier = Mover para cima
system-default = Padrão do sistema
menu-filter = Buscar nesta lista

font-sans = Fonte do sistema
font-serif = Fonte do sistema com serifa
font-monospace = Fonte do sistema para código
font-size = Tamanho
# Read out by screen readers. { $setting } is a name such as "Tab font".
font-size-name = { $setting }, tamanho

# The color picker.
color-area = Saturação e brilho
color-hue = Matiz
color-saturation = Saturação
color-brightness = Brilho
color-opacity = Opacidade
# Shown after the number in a small box.
color-degrees = °
color-percent = %

keyboard-choose = Escolha um layout…
keyboard-add-name = Adicionar um layout do teclado
keyboard-full = { $count ->
    [one] Não é possível usar mais de { $count } layout.
   *[other] Não é possível usar mais de { $count } layouts.
}
# Read out by screen readers. { $setting } is "Keyboard layout", { $number } its place in the list.
keyboard-layout-name = { $setting } { $number }
keyboard-variant-name = Variante de { $layout }
keyboard-variant-standard = Padrão
keyboard-variant-no-layout = Escolha primeiro um layout do teclado.

# $address tells equal cards apart, such as 0000:03:00.0.
graphics-card = { $name } ({ $address })
graphics-card-unknown = Placa de vídeo desconhecida ({ $address })
graphics-card-choose = Escolha uma placa de vídeo…
# Read out by screen readers. { $setting } is "Graphics cards to ignore, by path", { $number } its place in the list.
graphics-card-row-name = { $setting }, placa { $number }
# Read out by screen readers. { $summary } is the name of the setting.
graphics-card-add-name = Adicionar a “{ $summary }”
graphics-card-all-ignored = Todas as placas de vídeo que poderiam mostrar uma imagem estão ignoradas. O Umbriel não vai iniciar assim.
# Shown instead of a control, for a kind of setting this app does not know.
no-editor = Este app ainda não consegue mudar esta configuração

# At the end of the menu. { $versions } is a list such as "1.1.0, 1.2.0".
umbriel-tested = Testado com o Umbriel { $versions }.
umbriel-untested = Você tem o Umbriel { $installed }. Algumas configurações podem estar sem descrição ou ainda não podem ser mudadas aqui.

list-help = As alterações nestas entradas são aplicadas quando você salva.
list-add = Adicionar entrada
list-empty = Nenhuma entrada ainda.
list-entry-empty = Entrada vazia
list-entry-no-settings = Nenhuma configuração nesta entrada ainda. Adicione uma abaixo.
list-expand = Editar
list-collapse = Ocultar
list-expand-name = Editar { $summary }
list-collapse-name = Ocultar { $summary }
list-copy = Copiar
list-copy-name = Copiar { $summary }
list-move-down = Mover para baixo
list-move-up-name = Mover { $summary } para cima
list-move-down-name = Mover { $summary } para baixo
list-remove-name = Remover { $summary }
list-add-setting = Adicionar configuração…
list-add-setting-search = Buscar configurações
list-setting-remove-name = Remover { $setting }
list-summary = { $subject }: { $details }
list-summary-only = { $text }
list-summary-pair = { $name }: { $value }
list-summary-off = { $name }: não
list-summary-more = { $details }, +{ $count }

window-rule-help = As regras são verificadas de cima para baixo, então as últimas prevalecem. As alterações são aplicadas quando você salva.
window-rule-order = nº { $number }
window-rule-add-open = Adicionar de uma janela aberta…
window-rule-pick-open = Escolher entre as janelas abertas…
window-rule-pick-open-name = Escolher uma janela aberta para { $summary }
window-rule-open-refresh = Atualizar
window-rule-open-empty = Nenhuma janela aberta encontrada.
window-rule-open-item = { $app } — { $title }

layer-rule-add-open = Adicionar de um painel aberto…
layer-rule-pick-open = Escolher entre os painéis abertos…
layer-rule-pick-open-name = Escolher um painel aberto para { $summary }
layer-rule-open-empty = Nenhum painel aberto encontrado.
layer-rule-open-item = { $panel } — { $layer }

# The group of the settings that are not for one device only.
input-group-general = Configurações gerais
input-group-general-help = Teclados, mouses, touchpads, o ponteiro e mais.
input-device-add-connected = Adicionar dispositivo conectado…
input-device-pick-connected = Escolher dispositivo conectado…
input-device-pick-connected-name = Escolher um dispositivo conectado para { $summary }
input-device-connected-empty = Nenhum dispositivo de entrada conectado foi encontrado.
input-device-connected-all-added = Todos os dispositivos conectados já foram adicionados.
input-device-connected-item = { $device } — { $kind }
input-device-kind-keyboard = Teclado
input-device-kind-mouse = Mouse
input-device-kind-touchpad = Touchpad
input-device-duplicate = Este dispositivo já está na lista.
input-device-duplicate-attempted = “{ $device }” já está na lista.

workspace-duplicate = Outro espaço de trabalho já usa este nome.
workspace-duplicate-badge = Nome repetido

scratchpad-replaces-builtin = Adicionar sua primeira gaveta com nome substitui a que já vem pronta. Atualize os atalhos de gavetas para indicar o nome da gaveta desejada.
scratchpad-duplicate = Outra gaveta já usa este nome.
scratchpad-duplicate-badge = Nome repetido

sandbox-help = As regras dão permissões extras a apps isolados. As alterações são aplicadas quando você salva e passam a valer quando o app é reiniciado.
sandbox-empty-permissions-badge = Sem permissões
sandbox-empty-permissions-warning = Adicione pelo menos uma permissão antes de salvar, ou o Umbriel recusará esta regra.
sandbox-broad-rule-warning = Nenhum filtro de app ou de isolamento foi definido, então esta regra vale para todos os apps isolados.
sandbox-permission-add = Adicionar permissão…
sandbox-permission-add-name = Adicionar permissão a { $summary }
sandbox-permission-search = Buscar permissões
sandbox-permission-custom-note = Interface Wayland personalizada.
sandbox-permission-custom-placeholder = Nome da interface…
sandbox-permission-custom-name = Interface Wayland personalizada para { $summary }
sandbox-permission-custom-add = Adicionar outra
sandbox-permission-blocked = O Umbriel sempre bloqueia contextos de segurança aninhados, então esta permissão não pode ser concedida.
sandbox-permission-duplicate = Esta permissão já está na lista.
sandbox-permission-remove-name = Remover { $permission }

action-search = Buscar ações
action-choose = Escolher…
action-write = Escrever como texto…
# Shown instead of the name of an action.
action-custom = Escrita como texto
action-text = Texto da ação
action-incomplete = Ainda não é usada, porque falta alguma coisa.
effect-off = Nenhum efeito
effects-bundled-heading = Efeitos incluídos
effects-custom-heading = Efeitos personalizados
effects-custom-add = Adicionar efeito personalizado
effects-custom-new-title = Novo efeito personalizado
effects-name = Nome
effects-kind = Tipo
effects-shader = Arquivo do shader
effects-customized = Personalizado
effects-reset-defaults = Restaurar padrões
effects-toggle-name = Ativar { $name }
effects-edit-name = Editar { $name }
effects-hide-name = Ocultar { $name }
effects-reset-name = Restaurar os padrões de { $name }
effects-remove-name = Remover { $name }
effects-setting-remove-name = Remover { $setting } de { $name }
effects-preset-add-setting = Adicionar configuração…
effects-preset-add-setting-name = Adicionar configuração a { $name }
effects-error-empty = Digite um nome.
effects-error-duplicate = “{ $name }” já é usado por outro efeito ou grupo.
effects-pool-add = Adicionar grupo
effects-pool-empty = Nenhum grupo de efeitos ainda.
effects-pool-new-title = Novo grupo de efeitos
effects-pool-name = Nome do grupo
effects-pool-create = Criar grupo
effects-pool-empty-badge = Sem efeitos
effects-pool-empty-warning = Adicione pelo menos um efeito antes de salvar, ou o Umbriel avisará que este grupo está vazio.
effects-pool-edit-name = Editar o grupo { $name }
effects-pool-hide-name = Ocultar o grupo { $name }
effects-pool-remove-name = Remover o grupo { $name }
effects-pool-kind-name = Tipo do grupo { $name }
effects-pool-selection-name = Ordem de escolha do grupo { $name }
effects-pool-add-member = Adicionar efeito…
effects-pool-add-member-name = Adicionar efeito ao grupo { $name }
effects-pool-member-remove-name = Remover { $effect } do grupo { $name }
# About sets of shortcuts.
submap-reset = Voltar ao conjunto anterior

shortcuts-help = As alterações nos atalhos são aplicadas quando você salva.
shortcuts-add = Adicionar atalho
shortcuts-filter = Filtrar atalhos
shortcuts-empty = Nenhum atalho configurado.
# Shortcuts whose action this app cannot read.
shortcuts-group-other = Outros
# For screen readers.
shortcut-row-name = { $chord }: { $action }
shortcut-chord = Atalho
shortcut-record = Gravar
shortcut-record-name = Gravar atalho para { $chord }
shortcut-record-new = Gravar novo atalho
shortcut-record-prompt = Pressione teclas, clique com um botão do mouse ou role aqui (Esc para cancelar)
shortcut-record-modifiers = Incluir modificadoras
shortcut-mod = Mod
shortcut-super = Super
shortcut-ctrl = Ctrl
shortcut-alt = Alt
shortcut-shift = Shift
shortcut-conflict = Já usado por { $other }.
shortcut-chord-empty = Digite ou grave um atalho primeiro.
shortcut-action = Ação
shortcut-options = Mais opções
shortcut-options-hide = Ocultar opções
shortcut-in-submap = No conjunto de atalhos
shortcut-in-submap-description = Usar este atalho só enquanto o conjunto de atalhos escolhido estiver ativo.
shortcut-submap-main = Principal
shortcut-release = Ao soltar
shortcut-release-description = Ação a executar quando você solta a tecla.
shortcut-repeat = Repetir ao segurar
shortcut-repeat-description = Executar a ação de novo enquanto você continua segurando a tecla.
shortcut-allow-locked = Permitir com a tela bloqueada
shortcut-allow-locked-description = Executar este atalho mesmo quando a tela está bloqueada.
shortcut-allow-inhibited = Permitir durante a captura de atalhos
shortcut-allow-inhibited-description = Executar este atalho mesmo quando um app pede para capturar todos os atalhos de teclado.
shortcut-cooldown = Intervalo mínimo
shortcut-cooldown-description = Esperar este tempo até que o atalho possa ser executado de novo. 0 desativa.
shortcut-cooldown-unit = { " ms" }
shortcut-switch-submap = Mudar para o conjunto
shortcut-switch-submap-description = Mudar para outro conjunto de atalhos depois que este atalho for executado.
shortcut-summary-no-repeat = Sem repetição
shortcut-summary-locked = Com a tela bloqueada
shortcut-summary-inhibited = Durante a captura de atalhos
shortcut-summary-cooldown = Intervalo mínimo de { $ms } ms
shortcut-summary-release = Ao soltar
shortcut-summary-submap = Conjunto: { $name }
shortcut-summary-switch = Muda para: { $name }
shortcut-remove-name = Remover { $chord }
shortcut-new-title = Novo atalho
shortcut-new-add = Adicionar

app-shortcuts-help = As alterações são aplicadas quando você salva. Novos IDs de atalho ainda precisam ser aprovados no Umbriel.
app-shortcuts-refresh = Atualizar
app-shortcuts-add = Adicionar substituição
app-shortcuts-filter = Filtrar apps e atalhos
app-shortcuts-empty = Nenhum app registrou atalhos globais ainda.
app-shortcuts-unavailable = Não foi possível consultar os atalhos de apps no Umbriel. Você ainda pode adicionar substituições acima.
app-shortcuts-app-empty = Nenhum atalho registrado para este app ainda.
app-shortcuts-source-live = Em execução
app-shortcuts-source-remembered = Lembrado
app-shortcuts-source-configured = Da configuração
app-shortcut-new-title = Nova substituição de atalho de app
app-shortcut-app-id = ID do app
app-shortcut-id = ID do atalho
app-shortcut-disable = Desativar este atalho
app-shortcut-enabled = Ativado
app-shortcut-enable-name = Ativar { $shortcut }
app-shortcut-record-prompt = Pressione teclas aqui (Esc para cancelar)
app-shortcut-record-new = Gravar novo atalho de app
app-shortcut-record-name = Gravar atalho para { $shortcut }
app-shortcut-reset-name = Redefinir { $shortcut }
app-shortcut-remove-name = Remover { $shortcut }
app-shortcut-status-disabled = Desativado
app-shortcut-status-pending = Aguardando aprovação no Umbriel
app-shortcut-status-unassigned = Não atribuído
app-shortcut-status-other-chords = Outras teclas para este atalho: { $chords }
app-shortcut-conflict-reserved = Reservado pelo Umbriel
app-shortcut-conflict-in-use = Já usado por outro atalho
app-shortcut-conflict-same-app = Já usado por outra sessão deste app
app-shortcut-conflict-other = Conflito: { $reason }

env-help = Valores passados a todos os apps. As alterações são aplicadas quando você salva e passam a valer depois que você reinicia o Umbriel.
env-add = Adicionar variável
env-filter = Filtrar variáveis
env-empty = Nenhuma variável de ambiente definida.
env-new-title = Nova variável
env-new-add = Adicionar
env-name = Nome
env-value = Valor
env-name-for = Nome de { $name }
env-value-for = Valor de { $name }
env-remove-name = Remover { $name }
env-error-empty = Digite um nome de variável.
env-error-syntax = Nomes de variáveis devem começar com uma letra ou sublinhado e usar apenas letras ASCII, dígitos e sublinhados.
env-error-reserved = “{ $name }” é reservado pelo Umbriel e não pode ser definido aqui.
env-error-duplicate = “{ $name }” já está na lista.
env-error-nul = Os valores não podem conter um caractere NUL.

# The editor of custom pointer acceleration. { $setting } is a name such as "Mouse acceleration".
accel-explanation = Da esquerda para a direita: a velocidade da sua mão. De baixo para cima: a velocidade do ponteiro. A linha tracejada é uma velocidade constante.
# Shown before the number in a small box: the distance between two points, as a speed of the hand.
accel-step-prefix = { "Passo: " }
accel-point-prefix = { $number }:{ " " }
accel-add = Adicionar ponto
accel-remove = Remover o último ponto
accel-not-used = Esta curva ainda não está em uso. Altere-a ou use-a como está.
accel-use = Usar esta curva
# Read out by screen readers.
accel-graph-name = Gráfico da velocidade do ponteiro em relação à da mão: { $setting }
accel-step-name = { $setting }, passo entre os pontos
accel-point-name = { $setting }, velocidade do ponteiro no ponto { $number }
accel-add-name = Adicionar ponto: { $setting }
accel-remove-name = Remover o último ponto: { $setting }

# The groups of the page "Windows".
appearance-group-blur = Desfoque
appearance-group-blur-help = Atrás de janelas e painéis transparentes.
appearance-group-shadows = Sombras
appearance-group-shadows-help = Atrás das janelas: suavidade e posição.
appearance-group-tab-bar = Barra de abas
appearance-group-tab-bar-help = Para janelas agrupadas em abas.
appearance-group-title-bar = Barra de título
appearance-group-title-bar-help = Tamanho, texto e botões.
# The groups of the page "Colors".
colors-group-borders = Bordas
colors-group-borders-help = As linhas ao redor das janelas.
colors-group-tab-bar = Barra de abas
colors-group-tab-bar-help = As abas, o texto delas e a barra.
colors-group-title-bar = Barra de título
colors-group-title-bar-help = A barra, o texto e os botões dela.
colors-group-overview = Visão geral
colors-group-overview-help = O fundo, os espaços e os indicadores de teclas.
# The groups of the page "Arrangement".
layout-group-scrolling = Rolagem
layout-group-scrolling-help = Para janelas em uma faixa que rola.
layout-group-splits = Divisões
layout-group-splits-help = Para janelas que dividem o espaço.
layout-group-main-window = Janela principal
layout-group-main-window-help = Para uma janela principal ao lado das outras.
layout-group-stacking = Empilhamento
layout-group-stacking-help = Para janelas posicionadas livremente.
layout-group-tabs = Abas
layout-group-tabs-help = Como se comportam as janelas agrupadas em abas.
layout-group-reserved-space = Espaço reservado
layout-group-reserved-space-help = Mantido vazio nas bordas da tela.

# The groups of the page "Animations".
animation-group-windows = Janelas
animation-group-windows-help = Abrir, fechar, mover, bordas e mais.
animation-group-desktop = Área de trabalho
animation-group-desktop-help = Espaços de trabalho, visão geral, gavetas e painéis.
animation-group-curves = Curvas e molas
animation-group-curves-help = Movimentos criados por você, para qualquer animação.
# How an animation plays, next to its name. { $ms } is a number of milliseconds.
animation-duration = { $ms } ms
# Instead of the name of a curve, where none is chosen.
animation-curve-standard = Curva própria do Umbriel

curves-graph-name = Gráfico da curva { $name }
# Headings in the menu of a curve, and its last two entries.
curves-group-builtin = Curvas incluídas
curves-group-custom = Curvas personalizadas
curves-group-springs = Molas personalizadas
curves-create = Criar curva…
curves-create-spring = Criar mola…
# The question for a name. { $setting } is a name such as "Default curve".
curves-new-title = Nova curva
curves-new-help = “{ $setting }” vai usá-la. Em seguida, você pode mudar a forma dela.
curves-new-spring-title = Nova mola
curves-new-spring-help = “{ $setting }” vai usá-la. Em seguida, você pode mudar como ela balança.
curves-bezier-add = Adicionar curva
curves-bezier-empty = Nenhuma curva personalizada ainda.
curves-spring-add = Adicionar mola
curves-spring-empty = Nenhuma mola personalizada ainda.
curves-name-label = Nome
curves-name-hint = saida_suave
curves-name-duplicate = Já existe uma curva ou mola com esse nome.
curves-edit-name = Editar a curva “{ $name }”
curves-hide-name = Ocultar a curva “{ $name }”
curves-remove-name = Remover a curva “{ $name }”
curves-handle-1-name = Primeiro ponto de controle de { $name }
curves-handle-2-name = Segundo ponto de controle de { $name }
curves-x1-name = X do primeiro ponto de { $name }
curves-y1-name = Y do primeiro ponto de { $name }
curves-x2-name = X do segundo ponto de { $name }
curves-y2-name = Y do segundo ponto de { $name }
# Shown before the number in a small box.
curves-x1-prefix = { "X1: " }
curves-y1-prefix = { "Y1: " }
curves-x2-prefix = { "X2: " }
curves-y2-prefix = { "Y2: " }
# The coordinates of both handles.
curves-bezier-summary = { $x1 }, { $y1 }, { $x2 }, { $y2 }
curves-spring-stiffness = Rigidez
curves-spring-damping = Amortecimento
curves-spring-summary = Rigidez { $stiffness }, amortecimento { $damping }
curves-remove-warning-title = Remover a curva?
# $name is the curve name, $settings is a comma-separated list of setting names, $count is how many.
curves-remove-warning-body = { $count ->
    [one] “{ $name }” está em uso por { $settings }.
   *[other] “{ $name }” está em uso por { $settings }.
}
curves-remove-warning-reset = Ao removê-la, essas configurações voltam ao padrão.
curves-remove-warning-external = Algumas delas são definidas por outro arquivo e não serão alteradas automaticamente.
curves-remove-warning-confirm = Remover mesmo assim

monitors-help = Arraste os monitores para corresponder à posição deles na sua mesa. As alterações nos monitores são aplicadas quando você salva.
monitor-off = { $monitor }, desligado
monitor-absent = { $monitor }, não conectado
# The groups of the page "Monitors".
output-group-color = Cores e HDR
output-group-color-help = Brilho, contraste e riqueza das cores.
output-group-performance = Desempenho
output-group-performance-help = Jogos, vídeos e janelas em tela cheia mais fluidos.
output-group-workspaces = Espaços de trabalho e organização
output-group-workspaces-help = Como espaços e janelas são organizados aqui.
output-group-effects = Efeitos
output-group-effects-help = Para a imagem e para o compartilhamento de tela.
# A resolution, with and without a refresh rate.
mode-size = { $width } × { $height }
mode-rate = { $width } × { $height }, { $rate } Hz
# Shown before the number in a small box.
position-x = { "X " }
position-y = { "Y " }

banner-missing = Você ainda não tem uma configuração do Umbriel. Crie uma para mudar as configurações.
banner-missing-button = Criar…
banner-foreign = Para mudar as configurações, o app faz backup dos seus arquivos e grava os próprios.
banner-foreign-button = Fazer backup e preparar…
# $files is a list of file names, $count how many there are.
banner-drifted = { $count ->
    [one] Um arquivo foi alterado fora do app: { $files }. As alterações não salvas aqui serão perdidas.
   *[other] Arquivos foram alterados fora do app: { $files }. As alterações não salvas aqui serão perdidas.
}
banner-drifted-button = Fazer backup e ler de novo…

setup-title = Preparar a pasta de configuração
setup-backup = Primeiro, a pasta { $folder } inteira é copiada para { $backups }.
setup-replaced = Depois, estes arquivos são substituídos por { $root } e uma pasta chamada { $sections }. Os comentários ficam só no backup:
setup-external = Estes ficam como estão, porque outros programas podem gravá-los:
setup-missing = Incluído, mas ausente: { $file }
setup-changes = Valores vão mudar em: { $sections }
setup-confirm = Fazer backup e continuar
cancel = Cancelar

closing-title = Você tem alterações não salvas
closing-question = Deseja salvá-las antes de fechar?
closing-save = Salvar e fechar
closing-discard = Descartar e fechar
closing-stay = Ficar

keep-title = Manter estas alterações?
# $count is the number of seconds left.
keep-countdown = { $count ->
    [one] Sem uma resposta, tudo o que você acabou de salvar será desfeito em { $count } segundo.
   *[other] Sem uma resposta, tudo o que você acabou de salvar será desfeito em { $count } segundos.
}
keep-confirm = Manter alterações
keep-undo = Desfazer
keep-undone = Desfeito. Suas configurações anteriores voltaram.
keep-undo-failed = Não foi possível desfazer as alterações salvas. { $reason }

backups-help = O app copia toda a sua pasta de configuração antes de substituir seus arquivos. Você pode trazer de volta qualquer uma dessas cópias.
# The checkbox beside "Backups to keep".
backups-keep-all = Manter todos
backups-not-deleted = Não foi possível excluir os backups antigos. { $reason }
backups-none = Ainda não há backups. O app faz o primeiro quando prepara sua configuração.
# All parts are numbers with leading zeros, such as 2026-12-23, 09:05:00.
backup-date = { $day }/{ $month }/{ $year }, { $hour }:{ $minute }:{ $second }
backup-restore = Restaurar…
# Read aloud instead of "Restore…". $date is a date as above.
backup-restore-name = Restaurar o backup de { $date }

restore-title = Restaurar este backup?
restore-question = Os arquivos de { $date } são colocados de volta em { $folder }. Antes, é feito um backup dos arquivos que estão lá agora.
restore-setup = Para mudar as configurações no app de novo, você precisará prepará-lo outra vez.
restore-unsaved = Suas alterações não salvas serão perdidas.
restore-confirm = Fazer backup e restaurar
restore-done = O backup foi restaurado.
restore-done-backup = O backup foi restaurado. Os arquivos de antes estão guardados em { $folder }
restore-unreadable = O backup foi restaurado, mas o app não consegue lê-lo. { $reason }
restore-failed = Não foi possível restaurar o backup. { $reason }

# The page about the app. Its name is "app-title".
about-description = Mude a aparência e o funcionamento do Umbriel sem editar os arquivos dele à mão. O app faz backup dos seus arquivos antes de substituí-los.
about-version = Versão
about-version-app = Este app: { $version }
about-version-umbriel = Umbriel instalado: { $version }
about-version-unknown = O Umbriel instalado não informa sua versão.
about-developer = Desenvolvedor
about-source = Código-fonte
# Read out by screen readers for a link. { $label } is "Developer" or "Source code".
about-link-name = { $label }: { $address }
# Also the title of the window with the license, whose text is always in English.
about-license = Licença
# Read out by screen readers for the link. { $license } is "Apache License 2.0".
about-license-name = Ler a { $license }
close = Fechar

# The row at the bottom of the window when there is a newer version of this app.
update-available = A versão { $version } deste app está disponível.
update-page = Abrir a página da versão
update-dismiss = Dispensar

saved = Salvo.
# Shown above a list of settings, each on its own line as in "restart-setting".
restart-waiting =
    { $count ->
        [one] Esta configuração passa a valer depois que você reiniciar o Umbriel:
       *[other] Estas configurações passam a valer depois que você reiniciar o Umbriel:
    }
restart-setting = • { $setting }
# Added to the description of settings that wait for a restart.
setting-needs-restart = { $description } Exige reiniciar o Umbriel.
not-saved = Não foi salvo. { $reason }
app-settings-not-stored = Alterado por enquanto, mas não foi possível guardar a mudança para o próximo início. { $reason }
setup-done = Pronto.
setup-done-backup = Pronto. O backup dos seus arquivos está em { $folder }
setup-failed = Não foi possível concluir. { $reason }
preview-refused = O Umbriel recusou “{ $setting }”: { $reason }
preview-end-failed = Não foi possível encerrar a prévia. { $reason }
# $message comes from Umbriel and is always in English.
warning = Aviso: { $message }

error-io = Problema com { $file }: { $reason }
error-parse = { $file } não é válido: { $reason }
error-include-list = { $file } tem uma lista de arquivos incluídos que não é válida.
error-include-depth = { $file } é incluído através de arquivos demais.
error-rejected = O Umbriel não aceitou a configuração:
error-drifted = Alterado fora do app: { $files }
error-changed = A configuração mudou desde que foi lida. Revise-a de novo.
error-not-managed = O app ainda não preparou esta configuração.
error-not-backup = { $folder } não é um backup de uma configuração.
error-no-umbriel = Não foi possível executar o Umbriel. Ele está instalado? { $reason }
error-umbriel-timeout = O Umbriel não respondeu a tempo.
error-umbriel-reply = O Umbriel deu uma resposta inesperada. { $reason }
error-internal = Algo deu errado no app. { $reason }
error-no-home = Não foi possível encontrar sua pasta pessoal.

usage =
    Uso: umbriel-config [--config-dir <pasta>] [--state-dir <pasta>]

    --config-dir: trabalhar em outra pasta em vez de ~/.config/umbriel, sem prévia ao vivo
    --state-dir: guardar os backups em outro lugar; obrigatório com --config-dir
