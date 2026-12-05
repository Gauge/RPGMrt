# RPGT interface strings — pt-BR: activity-editor.
# Key naming: page-area-thing.

# Activity drawer — header
activity-header-title = Atividade
activity-header-close-tooltip = Fechar Atividade
activity-header-copy = Copiar ▾
activity-header-copy-filtered = Visualização filtrada atual
activity-header-copy-all = Todos os eventos
activity-header-copy-filtered-wait = Aguarde os filtros da sessão terminarem de carregar.
activity-header-save = Salvar em arquivo
activity-header-saving = Salvando…
activity-header-save-wait = Aguarde o salvamento atual terminar.
activity-header-jump-to-latest = Ir para o mais recente
activity-header-unavailable-no-session = Abra primeiro uma sessão de Atividade.

# Activity drawer — save notices
activity-save-saved-to = Salvo em { $path }
activity-save-failed = Não foi possível salvar a Atividade: { $error }
activity-save-worker-exited = O processo de salvamento foi encerrado.

# Activity drawer — filters
activity-filter-all = Tudo  { $count }
activity-filter-translations = Traduções  { $count }
activity-filter-ai-requests = Solicitações de IA  { $count }
activity-filter-gameplay = Partida  { $count }
activity-filter-problems = Problemas  { $count }
activity-filter-app = App  { $count }
activity-filter-game-all = Todos
activity-filter-game-selected-all = Jogo: todos
activity-filter-game-selected = Jogo: { $game }
activity-filter-search-hint = ⌕ Pesquisar no log

# Activity drawer — list states and notices
activity-empty-no-activity = Nenhuma atividade ainda.
activity-empty-no-matches = Nenhum evento corresponde a estes filtros.
activity-dropped-earlier =
    { $count ->
        [one] { $formatted } evento anterior saiu do log da sessão
       *[other] { $formatted } eventos anteriores saíram do log da sessão
    }

# Activity drawer — rows
activity-tag-note = NOTA
activity-tag-translated = TRADUZIDO
activity-tag-ai = IA
activity-tag-gameplay = PARTIDA
activity-tag-problem = PROBLEMA
activity-tag-app = APP
activity-row-working-copy = Cópia do jogo: { $path }
activity-row-copy = Copiar linha
activity-result-quality-edited = Edição de qualidade · ✓
activity-result-improved = ✓ Melhorada · { $reason }
activity-result-fixed-on-retry = corrigida na nova tentativa · ✓
activity-result-kept-unchanged = mantida sem alteração ({ $reason }) · ✓
activity-result-partial = parcial (ainda há texto no idioma de origem)
activity-result-refused = o serviço recusou esta linha · nova tentativa pendente
activity-result-failed = com falha ({ $reason })

# Activity drawer — session history
activity-history-this-session = Esta sessão
activity-history-finding = Procurando sessões salvas…
activity-history-loading = Carregando a Atividade salva…
activity-history-wait-load = Aguarde a sessão salva carregar.
activity-history-choose-openable = Escolha uma sessão que possa ser aberta.
activity-history-worker-stopped = O processo de Atividade parou inesperadamente.
activity-history-list-failed = Não foi possível listar a Atividade salva: { $error }
activity-history-open-failed = Não foi possível abrir a Atividade salva: { $error }
activity-history-session-unavailable = A sessão de Atividade não está disponível.
activity-history-warning-both = Atividade salva com versão sem suporte ou registros danificados foi ignorada.
activity-history-warning-version = Atividade salva com versão sem suporte foi ignorada.
activity-history-warning-damaged = Registros danificados na Atividade salva foram ignorados.
activity-history-session-unclean = { $date } · terminou inesperadamente
activity-history-session-games-unclean = { $date } · { $games } · terminou inesperadamente

# Translation editor — header and loading
editor-header-back = Voltar
editor-header-title = Editor de traduções
editor-loading = Carregando as linhas extraídas…
editor-worker-stopped = O processo do editor parou inesperadamente.
editor-error-invalid-game-path = Caminho do jogo inválido
editor-error-cannot-scan = Este jogo não pode ser verificado.

# Translation editor — filters and search
editor-search-hint = Pesquisar no original ou na tradução
editor-filter-all = Todas  { $count }
editor-filter-failed = Com falha  { $count }
editor-filter-partly = Parciais  { $count }
editor-filter-unreviewed = Não revisadas  { $count }
editor-filter-reviewed = Revisadas  { $count }

# Translation editor — table columns, rows, and footer
editor-column-where = ONDE
editor-column-original = ORIGINAL
editor-column-translation = TRADUÇÃO
editor-row-failed = Com falha
editor-row-no-answer = Ainda sem tradução
editor-footer-filtering = Filtrando…
editor-footer-saving = Salvando…
editor-footer-search-matches =
    { $total ->
        [one] Correspondências: { $matched } de { $total_formatted } linha
       *[other] Correspondências: { $matched } de { $total_formatted } linhas
    }
editor-footer-showing =
    { $total ->
        [one] Mostrando { $shown } de { $total_formatted } linha
       *[other] Mostrando { $shown } de { $total_formatted } linhas
    }

# Translation editor — location labels
editor-place-map = Mapa { $id }
editor-place-map-named = Mapa { $id } · { $name }
editor-place-troop = Tropa { $id }
editor-place-common-event = Evento comum { $id }
editor-place-plugins = Plugins
editor-place-menus-and-terms = Menus e termos
editor-place-database = Banco de dados
editor-detail-event-page = Evento { $event } · página { $page }
editor-detail-event-page-speaker = Evento { $event } · página { $page } · { $speaker }
editor-detail-command = Comando { $number }
editor-detail-command-speaker = Comando { $number } · { $speaker }
editor-field-word = palavra { $index }
editor-field-comment-tag = tag de comentário { $name }

# Translation editor — detail pane
editor-detail-no-matches = Nenhuma linha corresponde aos filtros.
editor-detail-original = ORIGINAL
editor-detail-translation = TRADUÇÃO
editor-detail-translation-source-none = Origem da tradução: —
editor-detail-translation-source-model = Origem da tradução: { $model }
editor-detail-translation-source-translated = Origem da tradução: Traduzida
editor-detail-translation-source-improved = Origem da tradução: Melhorada
editor-detail-translation-source-manual = Origem da tradução: Manual
editor-detail-translation-source-imported = Origem da tradução: Importada
editor-action-save = Salvar
editor-action-improve = Melhorar
editor-detail-improving = Melhorando com { $name }…

# Translation editor — disabled tooltips and validation errors
editor-disabled-saving = Aguarde a edição atual ser salva.
editor-disabled-improving = Aguarde o Melhorar terminar.
editor-disabled-no-changes = Não há alterações não salvas.
editor-disabled-editor-busy = Aguarde o editor terminar.
editor-save-empty = Digite primeiro uma tradução.
editor-save-codes-mismatch = Os códigos precisam corresponder ao original.
editor-save-codes-mismatch-before-save = Os códigos precisam corresponder ao original para que esta alteração possa ser salva.
editor-improve-missing-line = O Melhorar não devolveu esta linha
editor-improve-line-changed = Esta linha mudou. Abra o editor de novo para ver a tradução atual.

# Translation editor — code chips and draft input
editor-draft-hint = Digite uma tradução ou pressione Melhorar
editor-chip-tooltip = Clique para selecionar e depois clique no texto para mover. Delete remove o código inteiro.
editor-chip-remove = Remover código
editor-chip-insert = Inserir código ▾

# Translation editor — discard confirmation modal
editor-discard-title = Descartar as edições não salvas?
editor-discard-body = Suas alterações nesta linha ainda não foram salvas.
editor-discard-continue = Continuar editando
editor-discard-confirm = Descartar alterações
