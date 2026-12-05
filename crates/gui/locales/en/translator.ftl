# RPGT interface strings — English (source of truth): translator, own models, settings.
# Key naming: page-area-thing.

# Shared translator / settings actions and status
translator-common-cancel = Cancel
translator-common-use = Use
translator-common-in-use = ✓ in use
translator-common-test = Test
translator-common-remove = Remove
translator-common-file-error = File error
translator-common-remove-failed = Could not remove model: { $error }

# File sizes (decimal MB/GB used in Translator)
translator-size-mb = { $value } MB
translator-size-gb = { $value } GB

# Pair ratings
translator-rating-good = Good
translator-rating-ok = OK
translator-rating-poor = Poor
translator-rating-other-pair = Other pair
translator-rating-unrated = Unrated
translator-rating-synthetic-detail = Synthetic { $detail }
translator-rating-human-detail = Human reference { $detail }

# Language pair picker and restrictions
translator-pair-label = Language pair
translator-pair-choose-source = Choose a source language first.
translator-pair-only = Translates only { $pairs }
translator-pair-refusal-generic = This model does not translate { $source } → { $target }. Choose another model on the Translator page.
translator-pair-refusal-only = This model translates only { $pairs }, not { $source } → { $target }. Choose another model on the Translator page.
translator-pair-test-closed = The pair test view was closed

# Translation hardware (shared by Translator and Settings)
translator-hardware-device = Translation device
translator-hardware-automatic-recommended = Automatic (recommended)
translator-hardware-cpu-only = CPU only
translator-hardware-translating-on = Translating on { $device }
translator-hardware-selected-device = Selected device · { $device }
translator-hardware-detecting = Detecting the hardware on this PC…
translator-hardware-gpu-unavailable = The selected GPU is unavailable. Using Automatic.
translator-hardware-no-model-fits = No catalogue model fits on { $gpu }. Models that fit in system memory will use the CPU.

# Translator page heading, tabs, and in-use strip
translator-heading = Translator
translator-source-self-host = Self Host
translator-source-local = Local
translator-source-external = External
translator-tab-self-host = Self Host   { $catalogue }
translator-tab-self-host-own = Self Host   { $catalogue } + { $own }
translator-tab-local = Local   { $count }
translator-tab-external = External   { $count }
translator-location-this-pc = This PC
translator-summary-place = { $name } · { $source } · { $place }
translator-summary-speed = { $name } · { $speed } lines/min last run
translator-summary-place-speed = { $name } · { $source } · { $place } · { $speed } lines/min last run
translator-in-use-label = IN USE
translator-in-use-choose-first = Choose a translator first.
translator-in-use-last-speed = { $speed } lines/min last run
translator-status-setup = Set up a translator
translator-status-cant-run = Can't run on this PC
translator-status-download-needed = Download needed
translator-status-ready = Ready
translator-status-selected = Selected
translator-status-downloading = downloading

# Translator table column headers
translator-col-model = MODEL
translator-col-rating = RATING
translator-col-size = SIZE
translator-col-speed = SPEED
translator-col-quality = QUALITY
translator-col-service = SERVICE
translator-col-thinking = THINKING
translator-col-pair-test = PAIR TEST
translator-col-connection = CONNECTION
translator-col-address = ADDRESS
translator-col-privacy = PRIVACY

# Self Host catalogue badges, speed, quality, downloads, and fit
translator-badge-fastest-cpu = fastest on CPU
translator-badge-best-pair = best for this pair
translator-speed-measured = { $speed }/min
translator-speed-estimated = ~{ $speed }/min
translator-speed-low-vram = Low free GPU memory. Close GPU-heavy apps. The model may run slowly or fail to start.
translator-speed-no-benchmark = No speed benchmark for this model
translator-quality-tooltip = Composite quality score from the held-out benchmark
translator-fit-wont-fit-try-gpu = { $reason } Choose Automatic or a GPU under Translation device.
translator-fit-wont-fit-smaller = { $reason } Choose a smaller model.
translator-download-stage = Downloading model
translator-download-heading = Downloading { $model }
translator-download-progress = { $done } of { $total }
translator-model-download = Download
translator-model-resume = Resume
translator-model-choose = Choose a model
translator-error-read-speeds = Could not read this PC's model speeds: { $error }
translator-error-save-thinking = Could not save Thinking. { $error }

# Local AI services tab
translator-local-check-again = { $icon } Check again
translator-local-checking-reason = Wait for the local service check to finish.
translator-local-checking = Checking services on this PC…
translator-local-running = running
translator-local-not-running = not running
translator-local-no-models = No models listed
translator-local-start-service = Start { $service } to see its models
translator-local-load-model-reason = Load a model in this service, then check again.
translator-local-use-menu = Use ▾
translator-local-test-menu = Test ▾

# External connections tab and form
translator-external-add-button = ＋ Add connection
translator-external-scan-button = Scan network
translator-external-scan-busy = Wait for this scan to finish or press Cancel.
translator-external-empty = No saved connections
translator-external-online = online
translator-external-copy-address = Copy address
translator-external-edit-connection = Edit connection
translator-external-add-connection = Add connection
translator-external-no-address-reason = Add a connection with a server address.
translator-external-test-no-model = Set a model for this connection first.
translator-external-test-no-address = Set a server address first.
translator-external-test-tooltip = Translate synthetic lines for the chosen pair
translator-external-form-subtitle = Any OpenAI-compatible server
translator-external-field-name = Name
translator-external-field-name-hint = e.g. My server
translator-external-field-address = Address
translator-external-field-address-hint = https://api.example.com or http://192.168.1.50:8080
translator-external-field-api-key = API key
translator-external-field-optional = optional
translator-external-field-model = Model
translator-external-field-price = USD per million tokens
translator-external-form-no-address = Enter a server address first.
translator-external-form-no-name = Enter a name for the connection.
translator-external-form-listing-busy = Wait for the current model listing.
translator-external-form-listing = Listing models…
translator-external-form-list-models = List models
translator-external-form-save = Test and save
translator-external-error-price = Enter a finite, non-negative price per million tokens.

# Network scan card
translator-scan-scanning = Scanning your network…
translator-scan-cancelling = Cancelling network scan…
translator-scan-stopping-reason = The scan is stopping. Start another scan to cancel it.
translator-scan-progress = { $done } of { $total } addresses and ports
translator-scan-results-heading = Services found on your network
translator-scan-results-empty = No AI services answered.

# Privacy badges
translator-privacy-network = your network
translator-privacy-internet = internet

# Thinking levels
translator-thinking-off = Off
translator-thinking-on = On
translator-thinking-minimal = Minimal
translator-thinking-low = Low
translator-thinking-medium = Medium
translator-thinking-high = High
translator-thinking-xhigh = Extra high
translator-thinking-max = Max

# Licence overlay and notice
translator-licence-heading = Licence Agreement
translator-licence-accept = Accept and download
translator-licence-label = Licence: { $id }
translator-licence-label-terms = Licence: { $id } · { $terms }
translator-licence-terms-link = Licence terms

# Own models (Self Host → Your models)
translator-own-heading = Your models
translator-own-add-button = ＋ Add GGUF file
translator-own-add-hint = Path to a .gguf file, e.g. ~/Models/my-model.Q4_K_M.gguf
translator-own-add-empty-reason = Enter the path to a .gguf file first.
translator-own-busy-checking = Wait for the current check to finish.
translator-own-busy-dialog = Finish or close the open file dialog first.
translator-own-busy-operation = Wait for the current operation to finish.
translator-own-test-generic = Test on a language pair
translator-own-test-pair = Test on { $pair }
translator-own-test-no-pair = Choose a language pair above first.
translator-own-test-wont-fit = This PC can't run this model.
translator-own-details-button = Details
translator-own-remove-button = Remove from list
translator-own-remove-tooltip = The file itself stays on disk.
translator-own-file-missing = file missing or changed
translator-own-file-missing-tooltip = The file was moved, deleted or changed after it was added. Add it again.
translator-own-pair-stats = { $rating } · { $speed }/min
translator-own-step-reading = Reading GGUF metadata…
translator-own-step-hashing = Computing SHA-256 · { $done } of { $total }
translator-own-step-loading = Loading on { $device }… up to 90 seconds
translator-own-step-loading-cpu = The GPU could not load it. Trying the CPU…
translator-own-recognition-tested = RPGT-tested
translator-own-recognition-based-on = based on { $model }, this file not tested
translator-own-recognition-untested = not tested by RPGT
translator-own-recognition-tested-detail = This file is identical to the catalogue's { $model }. RPGT uses its tested settings, prompt profile and ratings.
translator-own-recognition-based-on-detail = Recognised as a different file of { $model } (another quantization or upload). RPGT uses that model's tested settings and sizes memory from this file, but this exact file was not measured. Test it on your language pair before relying on it.
translator-own-recognition-untested-detail = RPGT has not measured this model. It uses a generic prompt profile (JSON answers, glossary only, thinking off). Test it on your language pair before relying on it.
translator-own-detail-file = File
translator-own-detail-architecture = Architecture
translator-own-detail-architecture-value = { $arch } · { $params } billion parameters · { $size }
translator-own-detail-tokenizer = Tokenizer
translator-own-detail-tokenizer-missing = not described in the file
translator-own-detail-tokenizer-value =
    { $count ->
        [one] { $model } · { $tokens } token
       *[other] { $model } · { $tokens } tokens
    }
translator-own-detail-chat-template = Chat template
translator-own-detail-template-file-template = from the file · thinking switch: enable_thinking (RPGT turns thinking off)
translator-own-detail-template-file-tags = from the file · thinking switch: reasoning tags (RPGT sets a zero budget)
translator-own-detail-template-file-none = from the file · thinking switch: none found
translator-own-detail-template-none-template = none in the file · thinking switch: enable_thinking (RPGT turns thinking off)
translator-own-detail-template-none-tags = none in the file · thinking switch: reasoning tags (RPGT sets a zero budget)
translator-own-detail-template-none-none = none in the file · thinking switch: none found
translator-own-detail-loaded-on = Loaded on
translator-own-detail-loaded-on-fallback = { $device } (the GPU could not load it: { $reason })
translator-own-detail-prompt-profile = Prompt profile
translator-own-detail-sha256 = SHA-256

# Settings page
settings-heading = Settings
settings-autosave-note = ✓ Changes save automatically
settings-translation-language = Language
settings-translation-text-fitting = Text fitting
settings-translation-min-font = Smallest font size
settings-translation-min-font-tooltip = The smallest font RPGT can shrink text to while fitting. Default 8 pixels.
settings-unit-px = px
settings-unit-hz = { $rate } Hz
settings-games-folders = Game folders
settings-games-remove-folder-tooltip = Remove this folder from the library
settings-games-folder-checking = Wait for RPGT to check the folder.
settings-games-folder-dialog-open = Finish or close the open folder dialog first.
settings-games-add-folder-picker = ＋ Add folder…
settings-games-add-folder = ＋ Add folder
settings-games-folder-hint = Path to a game folder
settings-games-auto-fix = Auto fix for new games
settings-games-full-copy = Full copy for new games
settings-games-unity-il2cpp = Unity IL2CPP games
settings-playing-no-proton = Proton isn't installed. Install Steam with Proton, or GE-Proton, to play Windows games.
settings-playing-proton-not-installed = Not installed
settings-playing-proton-newest = Newest installed
settings-playing-no-gamescope = Gamescope isn't installed
settings-playing-display-unavailable = Display size unavailable. Showing all presets.
settings-playing-gamescope-missing-tooltip = Gamescope isn't installed. Install it to run games inside Gamescope.
settings-playing-gamescope-linux-only = Gamescope is available on Linux.
settings-playing-gamescope-off = Turn on Gamescope to use this.
settings-playing-gamescope-fullscreen = Start games full screen
settings-playing-gamescope-resolution = Resolution
settings-playing-gamescope-framerate = Frame rate
settings-playing-gamescope-save-failed = Could not save Gamescope resolution. { $error }
settings-playing-no-game-gpu = No GPU could be identified. Connect a GPU and restart RPGT.
settings-playing-windows-gpu-reason = RPGT cannot choose the GPU for native Windows games. Choose a GPU for the game in Windows Graphics settings.
settings-playing-detecting-gpus = Wait for RPGT to detect the GPUs on this PC.
settings-playing-gpu-automatic = Automatic
settings-playing-game-gpu = Game display GPU
settings-playing-game-gpu-note = Automatic uses the desktop GPU or integrated graphics during translation.
settings-playing-game-gpu-tooltip = Automatic uses the desktop GPU. MV and MZ games can use integrated graphics if a translation running on a discrete GPU leaves little free GPU memory.
settings-activity-keep = Keep activity between sessions
settings-activity-deleting-reason = Wait for saved Activity to finish deleting.
settings-activity-no-session-reason = Open an Activity session first.
settings-activity-delete-button = Delete saved activity
settings-activity-deleted = Saved Activity deleted.
settings-activity-delete-failed = Could not delete saved Activity. { $error }
settings-activity-delete-heading = Delete saved activity?
settings-activity-delete-body = This removes previous activity sessions
settings-storage-data = RPGT data
settings-storage-open = Open
settings-storage-size-unavailable = Size unavailable ({ $error })
settings-storage-measuring = Measuring size…
settings-size-b = { $value } B
settings-size-kib = { $value } KiB
settings-size-mib = { $value } MiB
settings-size-gib = { $value } GiB
settings-size-tib = { $value } TiB
settings-size-pib = { $value } PiB
settings-advanced-monitoring = Active Translation Monitoring
settings-advanced-request-logging = Request logging
settings-advanced-on = On
settings-advanced-request-logging-tooltip = Record request and response text locally
settings-error-save-failed = Could not save { $key }. { $error }
settings-error-open-failed = Could not open { $path }. { $error }
settings-error-number-range = Enter a whole number from { $min } to { $max }.
settings-error-invalid-endpoint = Enter a valid HTTP or HTTPS endpoint without credentials or a query.
settings-error-folder-missing = Enter the path to an existing folder containing games.
settings-error-folder-duplicate = This folder is already in the library.

# Keychain warnings
translator-keychain-session-only = The OS keychain is unavailable. The API key is kept for this session only.
translator-keychain-read-failed = The API key could not be read from the OS keychain. Re-enter it in Translator.
translator-keychain-deferred-migration = No system keychain is available, so the API key stays in config.json as before. It moves to the keychain once one is available

# Licence notices and catalogue licence copy
translator-licence-notice = Licence: { $id }
translator-licence-notice-terms = Licence: { $id } · { $terms }
translator-licence-notice-url = Licence: { $id } · { $url }
translator-licence-notice-terms-url = Licence: { $id } · { $terms } · { $url }
translator-licence-terms-plamo = Free for personal and non-commercial use; commercial use needs registration with Preferred Networks first, and a separate licence above JPY 1 billion yearly revenue
translator-licence-terms-cc-by-4 = Credit the original quickmt ja-en model authors (huggingface.co/quickmt/quickmt-ja-en) and Yokii2 for the quickmt-ja-en-v2 fine-tune (huggingface.co/Yokii2/quickmt-ja-en-v2) when sharing the model.
translator-licence-reason-apache-weights = The upstream weights and this GGUF are Apache-2.0, permitting local use and redistribution under the licence and notice terms.
translator-licence-reason-apache-both = Both the upstream weights and pinned GGUF specify Apache-2.0.
translator-licence-reason-plamo = Preferred Networks' custom licence for the upstream weights and this official GGUF; local use is free, with conditions for commercial use.
translator-licence-reason-cc-by-4 = The model card licenses this community fine-tune under CC BY 4.0.

# Benchmark detail tooltips
translator-benchmark-summary = chrF2 { $chrf } · { $accepted }/{ $strings } accepted · { $complete }/{ $strings } complete · { $codes_intact }/{ $code_checks } codes intact on first reply · { $lpm } lines/min
translator-benchmark-reference-complete = { $summary } · { $reference }/{ $strings } reference complete
translator-benchmark-calibrated-complete = { $summary } · { $percent }% calibrated complete
translator-benchmark-below = Below { $rating } · { $misses }
translator-benchmark-metric-chrf2 = chrF2 { $value } < { $minimum }
translator-benchmark-metric-acceptance = acceptance % { $value } < { $minimum }
translator-benchmark-metric-completeness = completeness % { $value } < { $minimum }

# User model errors
translator-own-error-missing = { $path } is missing. Add it again under Translator → Self Host → Your models.
translator-own-error-changed = { $path } changed after it was added. Add it again so RPGT can check it.
translator-own-error-not-found = No added model has the ID { $id }
translator-own-error-removed = The added model { $id } was removed from Your models. Choose another translator.
translator-own-error-not-a-file = { $path } is not a file
translator-own-error-context-too-small =
    { $count ->
        [one] This model has a context of { $context } token. RPGT needs at least { $minimum }.
       *[other] This model has a context of { $context } tokens. RPGT needs at least { $minimum }.
    }
translator-own-error-cancelled = Adding the model was cancelled
