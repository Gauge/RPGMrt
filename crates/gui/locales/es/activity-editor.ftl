# RPGT interface strings — es: activity-editor.
# Key naming: page-area-thing.

# Activity drawer — header
activity-header-title = Actividad
activity-header-close-tooltip = Cerrar Actividad
activity-header-copy = Copiar ▾
activity-header-copy-filtered = Vista filtrada actual
activity-header-copy-all = Todos los eventos
activity-header-copy-filtered-wait = Espera a que terminen de cargarse los filtros de la sesión.
activity-header-save = Guardar en archivo
activity-header-saving = Guardando…
activity-header-save-wait = Espera a que termine el guardado actual.
activity-header-jump-to-latest = Ir al más reciente
activity-header-unavailable-no-session = Abre primero una sesión de Actividad.

# Activity drawer — save notices
activity-save-saved-to = Guardado en { $path }
activity-save-failed = No se pudo guardar la Actividad: { $error }
activity-save-worker-exited = El proceso de guardado terminó.

# Activity drawer — filters
activity-filter-all = Todo  { $count }
activity-filter-translations = Traducciones  { $count }
activity-filter-ai-requests = Solicitudes de IA  { $count }
activity-filter-gameplay = Partida  { $count }
activity-filter-problems = Problemas  { $count }
activity-filter-app = App  { $count }
activity-filter-game-all = Todos
activity-filter-game-selected-all = Juego: todos
activity-filter-game-selected = Juego: { $game }
activity-filter-search-hint = ⌕ Buscar en el registro

# Activity drawer — list states and notices
activity-empty-no-activity = Aún no hay actividad.
activity-empty-no-matches = Ningún evento coincide con estos filtros.
activity-dropped-earlier =
    { $count ->
        [one] { $formatted } evento anterior salió del registro de la sesión
       *[other] { $formatted } eventos anteriores salieron del registro de la sesión
    }

# Activity drawer — rows
activity-tag-note = NOTA
activity-tag-translated = TRADUCIDO
activity-tag-ai = IA
activity-tag-gameplay = PARTIDA
activity-tag-problem = PROBLEMA
activity-tag-app = APP
activity-row-working-copy = Copia del juego: { $path }
activity-row-copy = Copiar fila
activity-result-quality-edited = Edición de calidad · ✓
activity-result-improved = ✓ Mejorada · { $reason }
activity-result-fixed-on-retry = corregida al reintentar · ✓
activity-result-kept-unchanged = sin cambios ({ $reason }) · ✓
activity-result-partial = parcial (queda texto en el idioma de origen)
activity-result-refused = el servicio rechazó esta línea · reintento pendiente
activity-result-failed = fallida ({ $reason })

# Activity drawer — session history
activity-history-this-session = Esta sesión
activity-history-finding = Buscando sesiones guardadas…
activity-history-loading = Cargando la Actividad guardada…
activity-history-wait-load = Espera a que se cargue la sesión guardada.
activity-history-choose-openable = Elige una sesión que se pueda abrir.
activity-history-worker-stopped = El proceso de Actividad se detuvo de forma inesperada.
activity-history-list-failed = No se pudo listar la Actividad guardada: { $error }
activity-history-open-failed = No se pudo abrir la Actividad guardada: { $error }
activity-history-session-unavailable = La sesión de Actividad no está disponible.
activity-history-warning-both = Se omitió la Actividad guardada con una versión no compatible o registros dañados.
activity-history-warning-version = Se omitió la Actividad guardada con una versión no compatible.
activity-history-warning-damaged = Se omitieron registros dañados de la Actividad guardada.
activity-history-session-unclean = { $date } · terminó de forma inesperada
activity-history-session-games-unclean = { $date } · { $games } · terminó de forma inesperada

# Translation editor — header and loading
editor-header-back = Atrás
editor-header-title = Editor de traducciones
editor-loading = Cargando las líneas extraídas…
editor-worker-stopped = El proceso del editor se detuvo de forma inesperada.
editor-error-invalid-game-path = Ruta del juego no válida
editor-error-cannot-scan = No se puede analizar este juego.

# Translation editor — filters and search
editor-search-hint = Buscar en el original o la traducción
editor-filter-all = Todas  { $count }
editor-filter-failed = Fallidas  { $count }
editor-filter-partly = Parciales  { $count }
editor-filter-unreviewed = Sin revisar  { $count }
editor-filter-reviewed = Revisadas  { $count }

# Translation editor — table columns, rows, and footer
editor-column-where = DÓNDE
editor-column-original = ORIGINAL
editor-column-translation = TRADUCCIÓN
editor-row-failed = Fallida
editor-row-no-answer = Aún sin traducción
editor-footer-filtering = Filtrando…
editor-footer-saving = Guardando…
editor-footer-search-matches =
    { $total ->
        [one] Coincidencias: { $matched } de { $total_formatted } línea
       *[other] Coincidencias: { $matched } de { $total_formatted } líneas
    }
editor-footer-showing =
    { $total ->
        [one] Mostrando { $shown } de { $total_formatted } línea
       *[other] Mostrando { $shown } de { $total_formatted } líneas
    }

# Translation editor — location labels
editor-place-map = Mapa { $id }
editor-place-map-named = Mapa { $id } · { $name }
editor-place-troop = Tropa { $id }
editor-place-common-event = Evento común { $id }
editor-place-plugins = Plugins
editor-place-menus-and-terms = Menús y términos
editor-place-database = Base de datos
editor-detail-event-page = Evento { $event } · página { $page }
editor-detail-event-page-speaker = Evento { $event } · página { $page } · { $speaker }
editor-detail-command = Comando { $number }
editor-detail-command-speaker = Comando { $number } · { $speaker }
editor-field-word = palabra { $index }
editor-field-comment-tag = etiqueta de comentario { $name }

# Translation editor — detail pane
editor-detail-no-matches = Ninguna línea coincide con los filtros.
editor-detail-original = ORIGINAL
editor-detail-translation = TRADUCCIÓN
editor-detail-translation-source-none = Origen de la traducción: —
editor-detail-translation-source-model = Origen de la traducción: { $model }
editor-detail-translation-source-translated = Origen de la traducción: Traducida
editor-detail-translation-source-improved = Origen de la traducción: Mejorada
editor-detail-translation-source-manual = Origen de la traducción: Manual
editor-detail-translation-source-imported = Origen de la traducción: Importada
editor-action-save = Guardar
editor-action-improve = Mejorar
editor-detail-improving = Mejorando con { $name }…

# Translation editor — disabled tooltips and validation errors
editor-disabled-saving = Espera a que se guarde la edición actual.
editor-disabled-improving = Espera a que termine Mejorar.
editor-disabled-no-changes = No hay cambios sin guardar.
editor-disabled-editor-busy = Espera a que el editor termine.
editor-save-empty = Escribe primero una traducción.
editor-save-codes-mismatch = Los códigos deben coincidir con el original.
editor-save-codes-mismatch-before-save = Los códigos deben coincidir con el original para poder guardar este cambio.
editor-improve-missing-line = Mejorar no devolvió esta línea
editor-improve-line-changed = Esta línea ha cambiado. Vuelve a abrir el editor para ver su traducción actual.

# Translation editor — code chips and draft input
editor-draft-hint = Escribe una traducción o pulsa Mejorar
editor-chip-tooltip = Haz clic para seleccionarlo y luego haz clic en el texto para moverlo. Supr elimina el código entero.
editor-chip-remove = Quitar código
editor-chip-insert = Insertar código ▾

# Translation editor — discard confirmation modal
editor-discard-title = ¿Descartar las ediciones sin guardar?
editor-discard-body = Los cambios en esta línea aún no se han guardado.
editor-discard-continue = Seguir editando
editor-discard-confirm = Descartar cambios
