# Game page, job status, and shared disabled-reason strings — English.
# Key naming: page-area-thing.

# Empty state
game-empty-heading = Escolha um jogo

# Primary and menu actions
game-action-play = {"▶"} Jogar
game-action-close-game = {"■"} Fechar jogo
game-action-translate = Traduzir
game-action-stop = Parar
game-action-continue = Continuar
game-action-configure = Configurar
game-action-translate-again = Traduzir tudo de novo
game-action-clear-queued = Limpar linhas na fila

# Action tooltips
game-action-close-game-help = Fecha o jogo e salva as traduções desta sessão.
game-action-stop-help = Para depois do lote atual; as linhas concluídas são mantidas.
game-action-stop-preparing-help = Para a preparação; ao jogar de novo, tudo recomeça.
game-action-continue-help = Traduz as linhas restantes da Correção automática. Ao jogar, elas vêm primeiro.
game-action-clear-queued-help = Limpa as linhas na fila da Correção automática.
game-action-translate-again-help = Traduz todas as linhas de novo. As linhas que você editou são mantidas.

# Launch button progress
game-launch-starting = Iniciando…
game-launch-preparing = Preparando…
game-launch-copying = Copiando…
game-launch-copying-percent = Copiando… { $percent }%

# Auto fix toggle and hints
game-autofix-toggle = Correção automática
game-autofix-toggle-help = Enquanto você joga, traduz o texto não traduzido que você vê e o resto daquele mapa ou menu, e troca as traduções ao vivo.
game-autofix-unsupported = não é possível observar o jogo neste motor
game-autofix-hardware-reason = Este PC não consegue rodar o jogo e o modelo de tradução ao mesmo tempo, então a Correção automática começa desativada. O texto não traduzido que você vê entra na fila para a próxima vez que você usar Traduzir.
game-autofix-finished =
    { $count ->
        [one] A Correção automática concluiu { $formatted } linha da última sessão.
       *[other] A Correção automática concluiu { $formatted } linhas da última sessão.
    }
game-autofix-finished-with-failed =
    { $count ->
        [one] A Correção automática concluiu { $formatted } linha da última sessão. As que ela não conseguiu fazer ({ $failed_formatted }) aparecem na Atividade.
       *[other] A Correção automática concluiu { $formatted } linhas da última sessão. As que ela não conseguiu fazer ({ $failed_formatted }) aparecem na Atividade.
    }

# Status hints under the action row
game-status-switching-to-copy = Gravando as traduções na cópia do jogo…
game-status-switching-to-load-time = Mudando para tradução ao carregar…
game-status-live-pending = As traduções já estão aparecendo; elas serão incorporadas ao jogo na próxima vez que ele iniciar
game-status-already-in-language = Este jogo já está em { $language }.

# Notices
game-notice-il2cpp-off = Este jogo foi compilado com IL2CPP. Ative “Jogos Unity IL2CPP” em Configurações → Jogos.
game-notice-translation-in-copy = Não é possível gravar na pasta do jogo, então o arquivo de tradução fica na cópia do jogo

# Token and cost estimate
game-tokens-estimate = Tokens estimados · { $input } de entrada · { $output } de saída
game-tokens-estimate-cost = Tokens estimados · { $input } de entrada · { $output } de saída · {"≈"} ${ $cost } USD
game-tokens-estimate-help = Uso aproximado para as linhas não traduzidas. Contexto, raciocínio e novas tentativas podem aumentar a conta do serviço.
game-tokens-estimating = Estimando o custo…

# More menu
game-more-open-copy = Abrir a cópia do jogo
game-more-open-copy-disabled = Traduza ou jogue para criar uma cópia do jogo.
game-more-open-original = Abrir a pasta original
game-more-edit-translations = Editar traduções…
game-more-rebuild-copy = Refazer a cópia do jogo…
game-more-clear = Limpar traduções…
game-more-clear-pair = Limpar traduções de { $source } → { $target }…
game-more-choose-source = Escolha primeiro um idioma de origem.
game-more-draw-time = Trocar o texto ao exibir
game-more-draw-time-subtitle = Pode resolver alguns problemas de tradução
game-more-full-copy = Cópia completa
game-more-full-copy-subtitle = Grava as traduções nos arquivos copiados

# Mode tooltips and disabled reasons
game-mode-draw-time-help = Ativado: nada na memória do jogo é traduzido. Mensagens, escolhas, nomes, textos de ajuda e falas de batalha são traduzidos quando aparecem, a partir do mesmo arquivo de tradução. Texto que um plugin monta a partir de pedaços pode ficar sem tradução; a Correção automática o encontra na tela.{"\u000A"}Desativado: traduz ao carregar (padrão).
game-mode-draw-time-unavailable = A tradução só na tela não está disponível para este motor.
game-mode-draw-time-in-copy = Não é usado em uma cópia do jogo.
game-mode-copy-always = Os jogos deste motor são sempre traduzidos em uma cópia do jogo.
game-mode-copy-overridden = translation_mode está definido no arquivo de configurações para todos os jogos.

# Confirmation dialogs
game-confirm-cancel = Cancelar
game-confirm-forget-title = Esquecer as linhas que a Correção automática ainda tem para fazer?
game-confirm-forget-body = Elas saem da lista de linhas vistas e Na fila vai para 0. As traduções que já estão na tela são mantidas, e o texto não traduzido que você vir de novo volta para a fila.
game-confirm-forget-confirm = Esquecer estas linhas
game-confirm-clear-title = Limpar as traduções de { $source } → { $target }?
game-confirm-clear-body = Isso limpa as traduções só deste jogo. As traduções atuais são mantidas como backup.
game-confirm-clear-confirm = Sim, limpar
game-confirm-switch-title = Mudar para tradução ao carregar?
game-confirm-switch-changed =
    { $count ->
        [one] { $formatted } arquivo de dados da cópia do jogo foi alterado fora do RPGT: { $files }.
       *[other] { $formatted } arquivos de dados da cópia do jogo foram alterados fora do RPGT: { $files }.
    }
game-confirm-switch-changed-more =
    { $count ->
        [one] { $formatted } arquivo de dados da cópia do jogo foi alterado fora do RPGT: { $files } e mais { $more }.
       *[other] { $formatted } arquivos de dados da cópia do jogo foram alterados fora do RPGT: { $files } e mais { $more }.
    }
game-confirm-switch-backup = Ao mudar, os arquivos originais voltam. Suas alterações ficam salvas na cópia do jogo, em { $dir }/. As traduções e os saves são mantidos.
game-confirm-switch-confirm = Mudar
game-confirm-rebuild-title = Refazer a cópia do jogo?
game-confirm-rebuild-body = Substitui os arquivos corrompidos pelos originais
game-confirm-rebuild-replace-saves = Substituir também os saves
game-confirm-rebuild-confirm = Refazer

# Progress card
game-progress-speed = { $speed } linhas/min
game-progress-translating = Traduzindo
game-progress-translating-eta = Traduzindo · { $eta }
game-progress-translating-switching = Traduzindo · Mudando para { $model }…
game-progress-translating-stage = Traduzindo · { $stage }
game-progress-paused-switch = Pausado: { $model } não conseguiu traduzir ({ $error }). Escolha outro modelo no Tradutor para continuar, ou pressione Parar.
game-progress-autofix = Correção automática
game-progress-autofix-eta = Correção automática · { $eta }
game-progress-autofix-stopped = Correção automática parada
game-progress-percent-translated = { $percent }% traduzido

# Untranslated lines report card
game-untranslated-heading =
    { $count ->
        [one] Traduzido, mas { $formatted } linha ainda não foi traduzida
       *[other] Traduzido, mas { $formatted } linhas ainda não foram traduzidas
    }
game-untranslated-more = e mais { $formatted }
game-untranslated-translator-settings = Configurações do tradutor
game-untranslated-open-editor = Abrir o editor
game-untranslated-editor-open = O editor já está aberto.

# Error and boot report banners
game-banner-details = Detalhes
game-banner-retry = Tentar de novo
game-boot-warnings = Avisos do jogo
game-boot-errors =
    { $count ->
        [one] O jogo relatou { $formatted } erro durante a partida.
       *[other] O jogo relatou { $formatted } erros durante a partida.
    }
game-error-autofix = A Correção automática não conseguiu concluir um lote.
game-error-translate = A tradução não pôde ser concluída.
game-error-launch = O jogo não pôde iniciar.
game-error-launch-reason = O jogo não pôde iniciar: { $reason }.
game-error-rebuild = Não foi possível refazer a cópia do jogo.
game-error-scan = Não foi possível verificar o jogo.
game-error-clear-cache = Não foi possível limpar as traduções.
game-error-probe = Não foi possível acessar o servidor.
game-error-download = Não foi possível baixar o modelo.
game-error-add-model = Não foi possível adicionar o arquivo do modelo.
game-error-switch = Não foi possível mudar a cópia do jogo.
game-error-source-unsure = Não foi possível detectar o idioma de origem. Escolha-o acima e tente de novo.
game-error-read-pair = Não foi possível ler os jogos traduzidos para este par. { $error }
game-error-read-autofix = Não foi possível ler as linhas restantes da Correção automática: { $error }
game-error-read-coverage = Não foi possível ler a fila de texto não traduzido: { $error }
game-error-save-autofix = Não foi possível salvar a Correção automática. { $error }
game-error-library-panicked = A thread de atualização da biblioteca falhou
game-error-worker-panicked = a thread de trabalho falhou; o log mostra até onde ela chegou
game-error-read-boot-log = Não foi possível ler o log de erros do jogo: { $error }

# Job labels (status bar)
game-job-scan = Verificando
game-job-translate = Traduzindo
game-job-autofix = Correção automática
game-job-inject = Aplicando traduções
game-job-rebuild = Refazendo a cópia do jogo
game-job-launch = Iniciando
game-job-clear-cache = Limpando o cache
game-job-probe = Verificando o servidor
game-job-download = Baixando um modelo
game-job-add-model = Verificando um arquivo de modelo
game-job-switch = Mudando como o jogo é traduzido

# Disabled-control wait reasons
game-wait-autofix-io = Aguarde a Correção automática terminar de salvar ou carregar as linhas.
game-wait-close-game = Feche o jogo primeiro.
game-wait-start-translation = Inicie uma tradução primeiro.
game-wait-autofix-other-game = A Correção automática está trabalhando em outro jogo.
game-wait-editor = Aguarde o editor terminar.
game-wait-play-for-copy = Jogue uma vez para criar primeiro uma cópia do jogo.
game-wait-stop-autofix = Pare a Correção automática primeiro.
game-wait-game-not-running = O jogo não está em execução.
game-wait-close-before-start = Feche o jogo antes de iniciá-lo de novo.
game-wait-game-start = Aguarde o jogo iniciar.
game-wait-different-target = Escolha outro idioma de destino para traduzir.
game-wait-download-model = Baixe primeiro { $model } na aba Tradutor.
game-wait-choose-translator = Escolha primeiro um tradutor na aba Tradutor.
game-wait-close-for-inject = Feche o jogo para terminar de aplicar as traduções.
game-wait-updating = Aguarde a cópia do jogo terminar de atualizar.
game-wait-autofix-finishing = Aguarde a Correção automática terminar as linhas vistas, ou pressione Parar.
game-wait-current-op = Aguarde a operação atual terminar.
game-wait-close-waiting-inject = Feche o jogo que está aguardando para aplicar as traduções.
game-wait-translate = Aguarde a tradução terminar ou pressione Parar na página do jogo.
game-wait-switching = Aguarde a cópia do jogo terminar de mudar.
game-wait-download = Aguarde o download terminar ou pressione Cancelar.
