# Game page, job status, and shared disabled-reason strings — English.
# Key naming: page-area-thing.

# Empty state
game-empty-heading = Elige un juego

# Primary and menu actions
game-action-play = {"▶"} Jugar
game-action-close-game = {"■"} Cerrar juego
game-action-translate = Traducir
game-action-stop = Detener
game-action-continue = Continuar
game-action-configure = Configurar
game-action-translate-again = Volver a traducir todo
game-action-clear-queued = Borrar líneas en cola

# Action tooltips
game-action-close-game-help = Cierra el juego y guarda las traducciones de esta sesión.
game-action-stop-help = Se detiene tras el lote actual; las líneas terminadas se conservan.
game-action-stop-preparing-help = Detiene la preparación; la próxima vez que juegues empezará de nuevo.
game-action-continue-help = Traduce las líneas pendientes de Corrección automática. Al jugar, se hacen primero.
game-action-clear-queued-help = Borra las líneas en cola de Corrección automática.
game-action-translate-again-help = Vuelve a traducir todas las líneas. Las que editaste se conservan.

# Launch button progress
game-launch-starting = Iniciando…
game-launch-preparing = Preparando…
game-launch-copying = Copiando…
game-launch-copying-percent = Copiando… { $percent } %

# Auto fix toggle and hints
game-autofix-toggle = Corrección automática
game-autofix-toggle-help = Mientras juegas, traduce el texto sin traducir que ves y el resto de ese mapa o menú, y coloca las traducciones en directo.
game-autofix-unsupported = no se puede observar el juego en este motor
game-autofix-hardware-reason = Este PC no puede ejecutar el juego y el modelo de traducción a la vez, así que Corrección automática empieza desactivada. El texto sin traducir que veas queda en cola para la próxima vez que pulses Traducir.
game-autofix-finished =
    { $count ->
        [one] Corrección automática terminó { $formatted } línea de la última sesión.
       *[other] Corrección automática terminó { $formatted } líneas de la última sesión.
    }
game-autofix-finished-with-failed =
    { $count ->
        [one] Corrección automática terminó { $formatted } línea de la última sesión. Las que no pudo hacer ({ $failed_formatted }) aparecen en Actividad.
       *[other] Corrección automática terminó { $formatted } líneas de la última sesión. Las que no pudo hacer ({ $failed_formatted }) aparecen en Actividad.
    }

# Status hints under the action row
game-status-switching-to-copy = Escribiendo las traducciones en la copia del juego…
game-status-switching-to-load-time = Cambiando a traducción al cargar…
game-status-live-pending = Las traducciones ya se ven; se integrarán en el juego la próxima vez que se inicie
game-status-already-in-language = Este juego ya está en { $language }.

# Notices
game-notice-il2cpp-off = Este juego está compilado con IL2CPP. Activa “Juegos Unity IL2CPP” en Ajustes → Juegos.
game-notice-translation-in-copy = No se puede escribir en la carpeta del juego, así que el archivo de traducción se guarda en la copia del juego

# Token and cost estimate
game-tokens-estimate = Tokens estimados · { $input } de entrada · { $output } de salida
game-tokens-estimate-cost = Tokens estimados · { $input } de entrada · { $output } de salida · {"≈"} ${ $cost } USD
game-tokens-estimate-help = Uso aproximado para las líneas sin traducir. El contexto, el razonamiento y los reintentos pueden aumentar la factura del servicio.
game-tokens-estimating = Estimando el coste…

# More menu
game-more-open-copy = Abrir la copia del juego
game-more-open-copy-disabled = Traduce o juega para crear una copia del juego.
game-more-open-original = Abrir la carpeta original
game-more-edit-translations = Editar traducciones…
game-more-rebuild-copy = Rehacer la copia del juego…
game-more-clear = Borrar traducciones…
game-more-clear-pair = Borrar traducciones de { $source } → { $target }…
game-more-choose-source = Elige primero un idioma de origen.
game-more-draw-time = Cambiar el texto al mostrarlo
game-more-draw-time-subtitle = Puede resolver algunos problemas de traducción
game-more-full-copy = Copia completa
game-more-full-copy-subtitle = Escribe las traducciones en los archivos copiados

# Mode tooltips and disabled reasons
game-mode-draw-time-help = Activado: no se traduce nada en la memoria del juego. Los mensajes, opciones, nombres, textos de ayuda y frases de combate se traducen al aparecer, con el mismo archivo de traducción. El texto que un plugin monta a partir de piezas puede quedar sin traducir; Corrección automática lo detecta en pantalla.{"\u000A"}Desactivado: se traduce al cargar (predeterminado).
game-mode-draw-time-unavailable = La traducción solo en pantalla no está disponible para este motor.
game-mode-draw-time-in-copy = No se usa en una copia del juego.
game-mode-copy-always = Los juegos de este motor siempre se traducen en una copia del juego.
game-mode-copy-overridden = translation_mode está fijado en el archivo de ajustes para todos los juegos.

# Confirmation dialogs
game-confirm-cancel = Cancelar
game-confirm-forget-title = ¿Olvidar las líneas que le quedan a Corrección automática?
game-confirm-forget-body = Salen de la lista de líneas vistas y En cola pasa a 0. Las traducciones que ya están en pantalla se conservan, y el texto sin traducir que vuelvas a ver se pondrá otra vez en cola.
game-confirm-forget-confirm = Olvidar estas líneas
game-confirm-clear-title = ¿Borrar las traducciones de { $source } → { $target }?
game-confirm-clear-body = Solo se borran las traducciones de este juego. Las traducciones actuales se guardan como copia de seguridad.
game-confirm-clear-confirm = Sí, borrar
game-confirm-switch-title = ¿Cambiar a traducción al cargar?
game-confirm-switch-changed =
    { $count ->
        [one] { $formatted } archivo de datos de la copia del juego se modificó fuera de RPGT: { $files }.
       *[other] { $formatted } archivos de datos de la copia del juego se modificaron fuera de RPGT: { $files }.
    }
game-confirm-switch-changed-more =
    { $count ->
        [one] { $formatted } archivo de datos de la copia del juego se modificó fuera de RPGT: { $files } y { $more } más.
       *[other] { $formatted } archivos de datos de la copia del juego se modificaron fuera de RPGT: { $files } y { $more } más.
    }
game-confirm-switch-backup = Al cambiar se restauran los archivos originales. Tus cambios se guardan en la copia del juego, en { $dir }/. Las traducciones y las partidas guardadas se conservan.
game-confirm-switch-confirm = Cambiar
game-confirm-rebuild-title = ¿Rehacer la copia del juego?
game-confirm-rebuild-body = Sustituye los archivos dañados por los originales
game-confirm-rebuild-replace-saves = Sustituir también las partidas guardadas
game-confirm-rebuild-confirm = Rehacer

# Progress card
game-progress-speed = { $speed } líneas/min
game-progress-translating = Traduciendo
game-progress-translating-eta = Traduciendo · { $eta }
game-progress-translating-switching = Traduciendo · Cambiando a { $model }…
game-progress-translating-stage = Traduciendo · { $stage }
game-progress-paused-switch = En pausa: { $model } no pudo traducir ({ $error }). Elige otro modelo en Traductor para continuar, o pulsa Detener.
game-progress-autofix = Corrección automática
game-progress-autofix-eta = Corrección automática · { $eta }
game-progress-autofix-stopped = Corrección automática detenida
game-progress-percent-translated = { $percent } % traducido

# Untranslated lines report card
game-untranslated-heading =
    { $count ->
        [one] Traducido, pero { $formatted } línea sigue sin traducir
       *[other] Traducido, pero { $formatted } líneas siguen sin traducir
    }
game-untranslated-more = y { $formatted } más
game-untranslated-translator-settings = Ajustes del traductor
game-untranslated-open-editor = Abrir el editor
game-untranslated-editor-open = El editor ya está abierto.

# Error and boot report banners
game-banner-details = Detalles
game-banner-retry = Reintentar
game-boot-warnings = Avisos del juego
game-boot-errors =
    { $count ->
        [one] El juego informó de { $formatted } error durante la partida.
       *[other] El juego informó de { $formatted } errores durante la partida.
    }
game-error-autofix = Corrección automática no pudo terminar un lote.
game-error-translate = La traducción no pudo terminar.
game-error-launch = El juego no pudo iniciarse.
game-error-launch-reason = El juego no pudo iniciarse: { $reason }.
game-error-rebuild = No se pudo rehacer la copia del juego.
game-error-scan = No se pudo analizar el juego.
game-error-clear-cache = No se pudieron borrar las traducciones.
game-error-probe = No se pudo conectar con el servidor.
game-error-download = No se pudo descargar el modelo.
game-error-add-model = No se pudo añadir el archivo del modelo.
game-error-switch = No se pudo cambiar la copia del juego.
game-error-source-unsure = No se pudo detectar el idioma de origen. Elígelo arriba y vuelve a intentarlo.
game-error-read-pair = No se pudieron leer los juegos traducidos para este par. { $error }
game-error-read-autofix = No se pudieron leer las líneas pendientes de Corrección automática: { $error }
game-error-read-coverage = No se pudo leer la cola de texto sin traducir: { $error }
game-error-save-autofix = No se pudo guardar Corrección automática. { $error }
game-error-library-panicked = El hilo de actualización de la biblioteca falló
game-error-worker-panicked = el hilo de trabajo falló; el registro muestra hasta dónde llegó
game-error-read-boot-log = No se pudo leer el registro de errores del juego: { $error }

# Job labels (status bar)
game-job-scan = Analizando
game-job-translate = Traduciendo
game-job-autofix = Corrección automática
game-job-inject = Aplicando traducciones
game-job-rebuild = Rehaciendo la copia del juego
game-job-launch = Iniciando
game-job-clear-cache = Borrando la caché
game-job-probe = Comprobando el servidor
game-job-download = Descargando un modelo
game-job-add-model = Comprobando un archivo de modelo
game-job-switch = Cambiando cómo se traduce el juego

# Disabled-control wait reasons
game-wait-autofix-io = Espera a que Corrección automática termine de guardar o cargar sus líneas.
game-wait-close-game = Cierra primero el juego.
game-wait-start-translation = Inicia primero una traducción.
game-wait-autofix-other-game = Corrección automática está trabajando en otro juego.
game-wait-editor = Espera a que el editor termine.
game-wait-play-for-copy = Juega una vez para crear primero una copia del juego.
game-wait-stop-autofix = Detén primero Corrección automática.
game-wait-game-not-running = El juego no está en ejecución.
game-wait-close-before-start = Cierra el juego antes de volver a iniciarlo.
game-wait-game-start = Espera a que el juego se inicie.
game-wait-different-target = Elige otro idioma de destino para traducir.
game-wait-download-model = Descarga primero { $model } en la pestaña Traductor.
game-wait-choose-translator = Elige primero un traductor en la pestaña Traductor.
game-wait-close-for-inject = Cierra el juego para terminar de aplicar las traducciones.
game-wait-updating = Espera a que termine de actualizarse la copia del juego.
game-wait-autofix-finishing = Espera a que Corrección automática termine las líneas vistas, o pulsa Detener.
game-wait-current-op = Espera a que termine la operación actual.
game-wait-close-waiting-inject = Cierra el juego que espera para aplicar las traducciones.
game-wait-translate = Espera a que termine la traducción o pulsa Detener en la página del juego.
game-wait-switching = Espera a que termine el cambio de la copia del juego.
game-wait-download = Espera a que termine la descarga o pulsa Cancelar.
