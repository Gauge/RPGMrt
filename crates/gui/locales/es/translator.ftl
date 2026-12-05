# RPGT interface strings — es: translator, own models, settings.
# Key naming: page-area-thing.

# Shared translator / settings actions and status
translator-common-cancel = Cancelar
translator-common-use = Usar
translator-common-in-use = ✓ en uso
translator-common-test = Probar
translator-common-remove = Quitar
translator-common-file-error = Error de archivo
translator-common-remove-failed = No se pudo quitar el modelo: { $error }

# File sizes (decimal MB/GB used in Translator)
translator-size-mb = { $value } MB
translator-size-gb = { $value } GB

# Pair ratings
translator-rating-good = Buena
translator-rating-ok = Aceptable
translator-rating-poor = Pobre
translator-rating-other-pair = Otro par
translator-rating-unrated = Sin valorar
translator-rating-synthetic-detail = Sintética { $detail }
translator-rating-human-detail = Referencia humana { $detail }

# Language pair picker and restrictions
translator-pair-label = Par de idiomas
translator-pair-choose-source = Elige primero un idioma de origen.
translator-pair-only = Solo traduce { $pairs }
translator-pair-refusal-generic = Este modelo no traduce { $source } → { $target }. Elige otro modelo en la página Traductor.
translator-pair-refusal-only = Este modelo solo traduce { $pairs }, no { $source } → { $target }. Elige otro modelo en la página Traductor.
translator-pair-test-closed = Se cerró la vista de la prueba del par

# Translation hardware (shared by Translator and Settings)
translator-hardware-device = Dispositivo de traducción
translator-hardware-automatic-recommended = Automático (recomendado)
translator-hardware-cpu-only = Solo CPU
translator-hardware-translating-on = Traduciendo en { $device }
translator-hardware-selected-device = Dispositivo elegido · { $device }
translator-hardware-detecting = Detectando el hardware de este PC…
translator-hardware-gpu-unavailable = La GPU elegida no está disponible. Se usa Automático.
translator-hardware-no-model-fits = Ningún modelo del catálogo cabe en { $gpu }. Los modelos que caben en la memoria del sistema usarán la CPU.

# Translator page heading, tabs, and in-use strip
translator-heading = Traductor
translator-source-self-host = Autoalojado
translator-source-local = Local
translator-source-external = Externo
translator-tab-self-host = Autoalojado   { $catalogue }
translator-tab-self-host-own = Autoalojado   { $catalogue } + { $own }
translator-tab-local = Local   { $count }
translator-tab-external = Externo   { $count }
translator-location-this-pc = Este PC
translator-summary-place = { $name } · { $source } · { $place }
translator-summary-speed = { $name } · { $speed } líneas/min la última vez
translator-summary-place-speed = { $name } · { $source } · { $place } · { $speed } líneas/min la última vez
translator-in-use-label = EN USO
translator-in-use-choose-first = Elige primero un traductor.
translator-in-use-last-speed = { $speed } líneas/min la última vez
translator-status-setup = Configura un traductor
translator-status-cant-run = No funciona en este PC
translator-status-download-needed = Hay que descargarlo
translator-status-ready = Listo
translator-status-selected = Seleccionado
translator-status-downloading = descargando

# Translator table column headers
translator-col-model = MODELO
translator-col-rating = VALORACIÓN
translator-col-size = TAMAÑO
translator-col-speed = VELOCIDAD
translator-col-quality = CALIDAD
translator-col-service = SERVICIO
translator-col-thinking = RAZONAMIENTO
translator-col-pair-test = PRUEBA DEL PAR
translator-col-connection = CONEXIÓN
translator-col-address = DIRECCIÓN
translator-col-privacy = PRIVACIDAD

# Self Host catalogue badges, speed, quality, downloads, and fit
translator-badge-fastest-cpu = el más rápido en CPU
translator-badge-best-pair = el mejor para este par
translator-speed-measured = { $speed }/min
translator-speed-estimated = ~{ $speed }/min
translator-speed-low-vram = Poca memoria libre en la GPU. Cierra las aplicaciones que usen mucho la GPU. El modelo puede ir lento o no iniciarse.
translator-speed-no-benchmark = No hay prueba de velocidad para este modelo
translator-quality-tooltip = Puntuación de calidad combinada de la prueba de evaluación independiente
translator-fit-wont-fit-try-gpu = { $reason } Elige Automático o una GPU en Dispositivo de traducción.
translator-fit-wont-fit-smaller = { $reason } Elige un modelo más pequeño.
translator-download-stage = Descargando el modelo
translator-download-heading = Descargando { $model }
translator-download-progress = { $done } de { $total }
translator-model-download = Descargar
translator-model-resume = Reanudar
translator-model-choose = Elige un modelo
translator-error-read-speeds = No se pudieron leer las velocidades de los modelos en este PC: { $error }
translator-error-save-thinking = No se pudo guardar Razonamiento. { $error }

# Local AI services tab
translator-local-check-again = { $icon } Volver a comprobar
translator-local-checking-reason = Espera a que termine la comprobación de servicios locales.
translator-local-checking = Comprobando servicios en este PC…
translator-local-running = en ejecución
translator-local-not-running = detenido
translator-local-no-models = No hay modelos en la lista
translator-local-start-service = Inicia { $service } para ver sus modelos
translator-local-load-model-reason = Carga un modelo en este servicio y vuelve a comprobar.
translator-local-use-menu = Usar ▾
translator-local-test-menu = Probar ▾

# External connections tab and form
translator-external-add-button = ＋ Añadir conexión
translator-external-scan-button = Buscar en la red
translator-external-scan-busy = Espera a que termine la búsqueda o pulsa Cancelar.
translator-external-empty = No hay conexiones guardadas
translator-external-online = en línea
translator-external-copy-address = Copiar dirección
translator-external-edit-connection = Editar conexión
translator-external-add-connection = Añadir conexión
translator-external-no-address-reason = Añade una conexión con la dirección de un servidor.
translator-external-test-no-model = Indica primero un modelo para esta conexión.
translator-external-test-no-address = Indica primero la dirección del servidor.
translator-external-test-tooltip = Traduce frases sintéticas del par elegido
translator-external-form-subtitle = Cualquier servidor compatible con OpenAI
translator-external-field-name = Nombre
translator-external-field-name-hint = p. ej. Mi servidor
translator-external-field-address = Dirección
translator-external-field-address-hint = https://api.example.com o http://192.168.1.50:8080
translator-external-field-api-key = Clave de API
translator-external-field-optional = opcional
translator-external-field-model = Modelo
translator-external-field-price = USD por millón de tokens
translator-external-form-no-address = Escribe primero la dirección del servidor.
translator-external-form-no-name = Escribe un nombre para la conexión.
translator-external-form-listing-busy = Espera a que termine la lista de modelos actual.
translator-external-form-listing = Listando modelos…
translator-external-form-list-models = Listar modelos
translator-external-form-save = Probar y guardar
translator-external-error-price = Escribe un precio válido por millón de tokens, sin valores negativos.

# Network scan card
translator-scan-scanning = Buscando en tu red…
translator-scan-cancelling = Cancelando la búsqueda en la red…
translator-scan-stopping-reason = La búsqueda se está deteniendo. Inicia otra búsqueda para cancelarla.
translator-scan-progress = { $done } de { $total } direcciones y puertos
translator-scan-results-heading = Servicios encontrados en tu red
translator-scan-results-empty = Ningún servicio de IA respondió.

# Privacy badges
translator-privacy-network = tu red
translator-privacy-internet = internet

# Thinking levels
translator-thinking-off = Desactivado
translator-thinking-on = Activado
translator-thinking-minimal = Mínimo
translator-thinking-low = Bajo
translator-thinking-medium = Medio
translator-thinking-high = Alto
translator-thinking-xhigh = Muy alto
translator-thinking-max = Máximo

# Licence overlay and notice
translator-licence-heading = Acuerdo de licencia
translator-licence-accept = Aceptar y descargar
translator-licence-label = Licencia: { $id }
translator-licence-label-terms = Licencia: { $id } · { $terms }
translator-licence-terms-link = Términos de la licencia

# Own models (Self Host → Your models)
translator-own-heading = Tus modelos
translator-own-add-button = ＋ Añadir archivo GGUF
translator-own-add-hint = Ruta a un archivo .gguf, p. ej. ~/Models/my-model.Q4_K_M.gguf
translator-own-add-empty-reason = Escribe primero la ruta a un archivo .gguf.
translator-own-busy-checking = Espera a que termine la comprobación actual.
translator-own-busy-dialog = Termina o cierra primero el diálogo de archivo abierto.
translator-own-busy-operation = Espera a que termine la operación actual.
translator-own-test-generic = Probar con un par de idiomas
translator-own-test-pair = Probar con { $pair }
translator-own-test-no-pair = Elige primero un par de idiomas arriba.
translator-own-test-wont-fit = Este PC no puede ejecutar este modelo.
translator-own-details-button = Detalles
translator-own-remove-button = Quitar de la lista
translator-own-remove-tooltip = El archivo sigue en el disco.
translator-own-file-missing = archivo ausente o modificado
translator-own-file-missing-tooltip = El archivo se movió, se eliminó o cambió después de añadirlo. Vuelve a añadirlo.
translator-own-pair-stats = { $rating } · { $speed }/min
translator-own-step-reading = Leyendo los metadatos GGUF…
translator-own-step-hashing = Calculando SHA-256 · { $done } de { $total }
translator-own-step-loading = Cargando en { $device }… hasta 90 segundos
translator-own-step-loading-cpu = La GPU no pudo cargarlo. Probando con la CPU…
translator-own-recognition-tested = probado por RPGT
translator-own-recognition-based-on = basado en { $model }, este archivo no se ha probado
translator-own-recognition-untested = no probado por RPGT
translator-own-recognition-tested-detail = Este archivo es idéntico a { $model } del catálogo. RPGT usa sus ajustes probados, su perfil de prompt y sus valoraciones.
translator-own-recognition-based-on-detail = Reconocido como otro archivo de { $model } (otra cuantización u otra subida). RPGT usa los ajustes probados de ese modelo y calcula la memoria a partir de este archivo, pero este archivo concreto no se ha medido. Pruébalo con tu par de idiomas antes de confiar en él.
translator-own-recognition-untested-detail = RPGT no ha medido este modelo. Usa un perfil de prompt genérico (respuestas JSON, solo glosario, razonamiento desactivado). Pruébalo con tu par de idiomas antes de confiar en él.
translator-own-detail-file = Archivo
translator-own-detail-architecture = Arquitectura
translator-own-detail-architecture-value = { $arch } · { $params } mil millones de parámetros · { $size }
translator-own-detail-tokenizer = Tokenizador
translator-own-detail-tokenizer-missing = no se describe en el archivo
translator-own-detail-tokenizer-value =
    { $count ->
        [one] { $model } · { $tokens } token
       *[other] { $model } · { $tokens } tokens
    }
translator-own-detail-chat-template = Plantilla de chat
translator-own-detail-template-file-template = del archivo · interruptor de razonamiento: enable_thinking (RPGT desactiva el razonamiento)
translator-own-detail-template-file-tags = del archivo · interruptor de razonamiento: etiquetas de razonamiento (RPGT fija un presupuesto de cero)
translator-own-detail-template-file-none = del archivo · interruptor de razonamiento: no se encontró
translator-own-detail-template-none-template = no hay en el archivo · interruptor de razonamiento: enable_thinking (RPGT desactiva el razonamiento)
translator-own-detail-template-none-tags = no hay en el archivo · interruptor de razonamiento: etiquetas de razonamiento (RPGT fija un presupuesto de cero)
translator-own-detail-template-none-none = no hay en el archivo · interruptor de razonamiento: no se encontró
translator-own-detail-loaded-on = Cargado en
translator-own-detail-loaded-on-fallback = { $device } (la GPU no pudo cargarlo: { $reason })
translator-own-detail-prompt-profile = Perfil de prompt
translator-own-detail-sha256 = SHA-256

# Settings page
settings-heading = Ajustes
settings-autosave-note = ✓ Los cambios se guardan solos
settings-translation-language = Idioma
settings-translation-text-fitting = Ajuste de texto
settings-translation-min-font = Tamaño de letra mínimo
settings-translation-min-font-tooltip = El tamaño de letra más pequeño al que RPGT puede reducir el texto para que quepa. Por defecto, 8 píxeles.
settings-unit-px = px
settings-unit-hz = { $rate } Hz
settings-games-folders = Carpetas de juegos
settings-games-remove-folder-tooltip = Quitar esta carpeta de la biblioteca
settings-games-folder-checking = Espera a que RPGT compruebe la carpeta.
settings-games-folder-dialog-open = Termina o cierra primero el diálogo de carpeta abierto.
settings-games-add-folder-picker = ＋ Añadir carpeta…
settings-games-add-folder = ＋ Añadir carpeta
settings-games-folder-hint = Ruta a una carpeta de juegos
settings-games-auto-fix = Corrección automática en juegos nuevos
settings-games-full-copy = Copia completa en juegos nuevos
settings-games-unity-il2cpp = Juegos Unity IL2CPP
settings-playing-no-proton = Proton no está instalado. Instala Steam con Proton, o GE-Proton, para jugar a juegos de Windows.
settings-playing-proton-not-installed = No instalado
settings-playing-proton-newest = El más reciente instalado
settings-playing-no-gamescope = Gamescope no está instalado
settings-playing-display-unavailable = No se conoce el tamaño de la pantalla. Se muestran todos los preajustes.
settings-playing-gamescope-missing-tooltip = Gamescope no está instalado. Instálalo para ejecutar los juegos dentro de Gamescope.
settings-playing-gamescope-linux-only = Gamescope solo está disponible en Linux.
settings-playing-gamescope-off = Activa Gamescope para usar esto.
settings-playing-gamescope-fullscreen = Iniciar los juegos a pantalla completa
settings-playing-gamescope-resolution = Resolución
settings-playing-gamescope-framerate = Fotogramas por segundo
settings-playing-gamescope-save-failed = No se pudo guardar la resolución de Gamescope. { $error }
settings-playing-no-game-gpu = No se pudo identificar ninguna GPU. Conecta una GPU y reinicia RPGT.
settings-playing-windows-gpu-reason = RPGT no puede elegir la GPU para juegos nativos de Windows. Elige una GPU para el juego en la configuración de gráficos de Windows.
settings-playing-detecting-gpus = Espera a que RPGT detecte las GPU de este PC.
settings-playing-gpu-automatic = Automático
settings-playing-game-gpu = GPU para mostrar el juego
settings-playing-game-gpu-note = Automático usa la GPU del escritorio o los gráficos integrados durante la traducción.
settings-playing-game-gpu-tooltip = Automático usa la GPU del escritorio. Los juegos MV y MZ pueden usar los gráficos integrados si una traducción en una GPU dedicada deja poca memoria libre en la GPU.
settings-activity-keep = Conservar la actividad entre sesiones
settings-activity-deleting-reason = Espera a que termine de eliminarse la Actividad guardada.
settings-activity-no-session-reason = Abre primero una sesión de Actividad.
settings-activity-delete-button = Eliminar la actividad guardada
settings-activity-deleted = Actividad guardada eliminada.
settings-activity-delete-failed = No se pudo eliminar la Actividad guardada. { $error }
settings-activity-delete-heading = ¿Eliminar la actividad guardada?
settings-activity-delete-body = Se eliminan las sesiones de actividad anteriores
settings-storage-data = Datos de RPGT
settings-storage-open = Abrir
settings-storage-size-unavailable = Tamaño no disponible ({ $error })
settings-storage-measuring = Calculando el tamaño…
settings-size-b = { $value } B
settings-size-kib = { $value } KiB
settings-size-mib = { $value } MiB
settings-size-gib = { $value } GiB
settings-size-tib = { $value } TiB
settings-size-pib = { $value } PiB
settings-advanced-monitoring = Supervisión activa de la traducción
settings-advanced-request-logging = Registro de solicitudes
settings-advanced-on = Activado
settings-advanced-request-logging-tooltip = Guarda en este PC el texto de las solicitudes y respuestas
settings-error-save-failed = No se pudo guardar { $key }. { $error }
settings-error-open-failed = No se pudo abrir { $path }. { $error }
settings-error-number-range = Escribe un número entero de { $min } a { $max }.
settings-error-invalid-endpoint = Escribe una dirección HTTP o HTTPS válida, sin credenciales ni consulta.
settings-error-folder-missing = Escribe la ruta a una carpeta existente que contenga juegos.
settings-error-folder-duplicate = Esta carpeta ya está en la biblioteca.

# Keychain warnings
translator-keychain-session-only = El llavero del sistema no está disponible. La clave de API solo se guarda durante esta sesión.
translator-keychain-read-failed = No se pudo leer la clave de API del llavero del sistema. Vuelve a escribirla en Traductor.
translator-keychain-deferred-migration = No hay llavero del sistema, así que la clave de API sigue en config.json como antes. Se moverá al llavero cuando haya uno disponible.

# Licence notices and catalogue licence copy
translator-licence-notice = Licencia: { $id }
translator-licence-notice-terms = Licencia: { $id } · { $terms }
translator-licence-notice-url = Licencia: { $id } · { $url }
translator-licence-notice-terms-url = Licencia: { $id } · { $terms } · { $url }
translator-licence-terms-plamo = Gratis para uso personal y no comercial; el uso comercial requiere registrarse antes con Preferred Networks, y una licencia aparte por encima de 1000 millones de JPY de ingresos anuales
translator-licence-terms-cc-by-4 = Al compartir el modelo, cita a los autores del modelo original quickmt ja-en (huggingface.co/quickmt/quickmt-ja-en) y a Yokii2 por el ajuste fino quickmt-ja-en-v2 (huggingface.co/Yokii2/quickmt-ja-en-v2).
translator-licence-reason-apache-weights = Los pesos originales y este GGUF son Apache-2.0, que permite el uso local y la redistribución según los términos de la licencia y del aviso.
translator-licence-reason-apache-both = Tanto los pesos originales como el GGUF fijado indican Apache-2.0.
translator-licence-reason-plamo = Licencia propia de Preferred Networks para los pesos originales y este GGUF oficial; el uso local es gratuito, con condiciones para el uso comercial.
translator-licence-reason-cc-by-4 = La ficha del modelo publica este ajuste fino de la comunidad con licencia CC BY 4.0.

# Benchmark detail tooltips
translator-benchmark-summary = chrF2 { $chrf } · { $accepted }/{ $strings } aceptadas · { $complete }/{ $strings } completas · { $codes_intact }/{ $code_checks } códigos intactos en la primera respuesta · { $lpm } líneas/min
translator-benchmark-reference-complete = { $summary } · { $reference }/{ $strings } completas según referencia
translator-benchmark-calibrated-complete = { $summary } · { $percent } % completas (calibrado)
translator-benchmark-below = Por debajo de { $rating } · { $misses }
translator-benchmark-metric-chrf2 = chrF2 { $value } < { $minimum }
translator-benchmark-metric-acceptance = aceptación (%) { $value } < { $minimum }
translator-benchmark-metric-completeness = completitud (%) { $value } < { $minimum }

# User model errors
translator-own-error-missing = Falta { $path }. Vuelve a añadirlo en Traductor → Autoalojado → Tus modelos.
translator-own-error-changed = { $path } cambió después de añadirlo. Vuelve a añadirlo para que RPGT pueda comprobarlo.
translator-own-error-not-found = Ningún modelo añadido tiene el ID { $id }
translator-own-error-removed = El modelo añadido { $id } se quitó de Tus modelos. Elige otro traductor.
translator-own-error-not-a-file = { $path } no es un archivo
translator-own-error-context-too-small =
    { $count ->
        [one] Este modelo tiene un contexto de { $context } token. RPGT necesita al menos { $minimum }.
       *[other] Este modelo tiene un contexto de { $context } tokens. RPGT necesita al menos { $minimum }.
    }
translator-own-error-cancelled = Se canceló la adición del modelo
