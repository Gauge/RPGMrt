# RPGT interface strings — ru: translator, own models, settings.
# Key naming: page-area-thing.

# Shared translator / settings actions and status
translator-common-cancel = Отмена
translator-common-use = Использовать
translator-common-in-use = ✓ используется
translator-common-test = Проверить
translator-common-remove = Удалить
translator-common-file-error = Ошибка файла
translator-common-remove-failed = Не удалось удалить модель: { $error }

# File sizes (decimal MB/GB used in Translator)
translator-size-mb = { $value } МБ
translator-size-gb = { $value } ГБ

# Pair ratings
translator-rating-good = Хорошо
translator-rating-ok = Средне
translator-rating-poor = Слабо
translator-rating-other-pair = Другая пара
translator-rating-unrated = Без оценки
translator-rating-synthetic-detail = Синтетика { $detail }
translator-rating-human-detail = Эталон от человека { $detail }

# Language pair picker and restrictions
translator-pair-label = Языковая пара
translator-pair-choose-source = Сначала выберите исходный язык.
translator-pair-only = Переводит только { $pairs }
translator-pair-refusal-generic = Эта модель не переводит { $source } → { $target }. Выберите другую модель на странице «Переводчик».
translator-pair-refusal-only = Эта модель переводит только { $pairs }, но не { $source } → { $target }. Выберите другую модель на странице «Переводчик».
translator-pair-test-closed = Окно проверки пары закрыто

# Translation hardware (shared by Translator and Settings)
translator-hardware-device = Устройство перевода
translator-hardware-automatic-recommended = Автоматически (рекомендуется)
translator-hardware-cpu-only = Только CPU
translator-hardware-translating-on = Перевод на { $device }
translator-hardware-selected-device = Выбранное устройство · { $device }
translator-hardware-detecting = Определяем оборудование этого ПК…
translator-hardware-gpu-unavailable = Выбранный GPU недоступен. Используется автоматический выбор.
translator-hardware-no-model-fits = Ни одна модель из каталога не помещается на { $gpu }. Модели, которые помещаются в оперативную память, будут работать на CPU.

# Translator page heading, tabs, and in-use strip
translator-heading = Переводчик
translator-source-self-host = Встроенный
translator-source-local = Локальный
translator-source-external = Внешний
translator-tab-self-host = Встроенный   { $catalogue }
translator-tab-self-host-own = Встроенный   { $catalogue } + { $own }
translator-tab-local = Локальный   { $count }
translator-tab-external = Внешний   { $count }
translator-location-this-pc = Этот ПК
translator-summary-place = { $name } · { $source } · { $place }
translator-summary-speed = { $name } · в прошлый раз { $speed } строк/мин
translator-summary-place-speed = { $name } · { $source } · { $place } · в прошлый раз { $speed } строк/мин
translator-in-use-label = ИСПОЛЬЗУЕТСЯ
translator-in-use-choose-first = Сначала выберите переводчик.
translator-in-use-last-speed = в прошлый раз { $speed } строк/мин
translator-status-setup = Настройте переводчик
translator-status-cant-run = Не запустится на этом ПК
translator-status-download-needed = Нужно скачать
translator-status-ready = Готово
translator-status-selected = Выбрано
translator-status-downloading = скачивается

# Translator table column headers
translator-col-model = МОДЕЛЬ
translator-col-rating = ОЦЕНКА
translator-col-size = РАЗМЕР
translator-col-speed = СКОРОСТЬ
translator-col-quality = КАЧЕСТВО
translator-col-service = СЕРВИС
translator-col-thinking = РАССУЖДЕНИЕ
translator-col-pair-test = ПРОВЕРКА ПАРЫ
translator-col-connection = ПОДКЛЮЧЕНИЕ
translator-col-address = АДРЕС
translator-col-privacy = КОНФИДЕНЦИАЛЬНОСТЬ

# Self Host catalogue badges, speed, quality, downloads, and fit
translator-badge-fastest-cpu = самая быстрая на CPU
translator-badge-best-pair = лучшая для этой пары
translator-speed-measured = { $speed }/мин
translator-speed-estimated = ~{ $speed }/мин
translator-speed-low-vram = Мало свободной памяти GPU. Закройте приложения, сильно нагружающие GPU. Модель может работать медленно или не запуститься.
translator-speed-no-benchmark = Для этой модели нет теста скорости
translator-quality-tooltip = Сводная оценка качества по независимому тесту
translator-fit-wont-fit-try-gpu = { $reason } Выберите «Автоматически» или GPU в разделе «Устройство перевода».
translator-fit-wont-fit-smaller = { $reason } Выберите модель поменьше.
translator-download-stage = Скачивание модели
translator-download-heading = Скачивание { $model }
translator-download-progress = { $done } из { $total }
translator-model-download = Скачать
translator-model-resume = Продолжить
translator-model-choose = Выберите модель
translator-error-read-speeds = Не удалось прочитать скорость моделей на этом ПК: { $error }
translator-error-save-thinking = Не удалось сохранить настройку рассуждения. { $error }

# Local AI services tab
translator-local-check-again = { $icon } Проверить снова
translator-local-checking-reason = Дождитесь окончания проверки локальных сервисов.
translator-local-checking = Проверяем сервисы на этом ПК…
translator-local-running = работает
translator-local-not-running = не запущен
translator-local-no-models = Моделей нет
translator-local-start-service = Запустите { $service }, чтобы увидеть его модели
translator-local-load-model-reason = Загрузите модель в этом сервисе и проверьте снова.
translator-local-use-menu = Использовать ▾
translator-local-test-menu = Проверить ▾

# External connections tab and form
translator-external-add-button = ＋ Добавить подключение
translator-external-scan-button = Сканировать сеть
translator-external-scan-busy = Дождитесь окончания сканирования или нажмите «Отмена».
translator-external-empty = Нет сохранённых подключений
translator-external-online = в сети
translator-external-copy-address = Копировать адрес
translator-external-edit-connection = Изменить подключение
translator-external-add-connection = Добавить подключение
translator-external-no-address-reason = Добавьте подключение с адресом сервера.
translator-external-test-no-model = Сначала укажите модель для этого подключения.
translator-external-test-no-address = Сначала укажите адрес сервера.
translator-external-test-tooltip = Переводит синтетические фразы для выбранной пары
translator-external-form-subtitle = Любой сервер, совместимый с OpenAI
translator-external-field-name = Название
translator-external-field-name-hint = например, Мой сервер
translator-external-field-address = Адрес
translator-external-field-address-hint = https://api.example.com или http://192.168.1.50:8080
translator-external-field-api-key = Ключ API
translator-external-field-optional = необязательно
translator-external-field-model = Модель
translator-external-field-price = USD за миллион токенов
translator-external-form-no-address = Сначала введите адрес сервера.
translator-external-form-no-name = Введите название подключения.
translator-external-form-listing-busy = Дождитесь получения текущего списка моделей.
translator-external-form-listing = Получаем список моделей…
translator-external-form-list-models = Получить список моделей
translator-external-form-save = Проверить и сохранить
translator-external-error-price = Введите допустимую цену за миллион токенов (не меньше 0).

# Network scan card
translator-scan-scanning = Сканируем вашу сеть…
translator-scan-cancelling = Отменяем сканирование сети…
translator-scan-stopping-reason = Сканирование останавливается. Чтобы отменить его, начните новое сканирование.
translator-scan-progress = { $done } из { $total } адресов и портов
translator-scan-results-heading = Сервисы, найденные в вашей сети
translator-scan-results-empty = Ни один ИИ-сервис не ответил.

# Privacy badges
translator-privacy-network = ваша сеть
translator-privacy-internet = интернет

# Thinking levels
translator-thinking-off = Выкл.
translator-thinking-on = Вкл.
translator-thinking-minimal = Минимальное
translator-thinking-low = Низкое
translator-thinking-medium = Среднее
translator-thinking-high = Высокое
translator-thinking-xhigh = Очень высокое
translator-thinking-max = Максимальное

# Licence overlay and notice
translator-licence-heading = Лицензионное соглашение
translator-licence-accept = Принять и скачать
translator-licence-label = Лицензия: { $id }
translator-licence-label-terms = Лицензия: { $id } · { $terms }
translator-licence-terms-link = Условия лицензии

# Own models (Self Host → Your models)
translator-own-heading = Ваши модели
translator-own-add-button = ＋ Добавить файл GGUF
translator-own-add-hint = Путь к файлу .gguf, например ~/Models/my-model.Q4_K_M.gguf
translator-own-add-empty-reason = Сначала введите путь к файлу .gguf.
translator-own-busy-checking = Дождитесь окончания текущей проверки.
translator-own-busy-dialog = Сначала завершите или закройте открытое окно выбора файла.
translator-own-busy-operation = Дождитесь завершения текущей операции.
translator-own-test-generic = Проверить на языковой паре
translator-own-test-pair = Проверить на паре { $pair }
translator-own-test-no-pair = Сначала выберите языковую пару выше.
translator-own-test-wont-fit = Этот ПК не может запустить эту модель.
translator-own-details-button = Подробнее
translator-own-remove-button = Убрать из списка
translator-own-remove-tooltip = Сам файл останется на диске.
translator-own-file-missing = файл отсутствует или изменён
translator-own-file-missing-tooltip = После добавления файл был перемещён, удалён или изменён. Добавьте его снова.
translator-own-pair-stats = { $rating } · { $speed }/мин
translator-own-step-reading = Читаем метаданные GGUF…
translator-own-step-hashing = Вычисляем SHA-256 · { $done } из { $total }
translator-own-step-loading = Загрузка на { $device }… до 90 секунд
translator-own-step-loading-cpu = GPU не смог её загрузить. Пробуем CPU…
translator-own-recognition-tested = проверено RPGT
translator-own-recognition-based-on = на основе { $model }, этот файл не проверен
translator-own-recognition-untested = не проверено RPGT
translator-own-recognition-tested-detail = Этот файл идентичен модели { $model } из каталога. RPGT использует её проверенные настройки, профиль промпта и оценки.
translator-own-recognition-based-on-detail = Распознан как другой файл модели { $model } (другое квантование или другая загрузка). RPGT использует проверенные настройки этой модели и рассчитывает память по этому файлу, но именно этот файл не измерялся. Проверьте его на своей языковой паре, прежде чем полагаться на него.
translator-own-recognition-untested-detail = RPGT не измерял эту модель. Используется общий профиль промпта (ответы в JSON, только глоссарий, рассуждение выключено). Проверьте её на своей языковой паре, прежде чем полагаться на неё.
translator-own-detail-file = Файл
translator-own-detail-architecture = Архитектура
translator-own-detail-architecture-value = { $arch } · { $params } млрд параметров · { $size }
translator-own-detail-tokenizer = Токенизатор
translator-own-detail-tokenizer-missing = не описан в файле
translator-own-detail-tokenizer-value =
    { $count ->
        [one] { $model } · { $tokens } токен
        [few] { $model } · { $tokens } токена
        [many] { $model } · { $tokens } токенов
       *[other] { $model } · { $tokens } токена
    }
translator-own-detail-chat-template = Шаблон чата
translator-own-detail-template-file-template = из файла · переключатель рассуждения: enable_thinking (RPGT выключает рассуждение)
translator-own-detail-template-file-tags = из файла · переключатель рассуждения: теги рассуждения (RPGT задаёт нулевой бюджет)
translator-own-detail-template-file-none = из файла · переключатель рассуждения: не найден
translator-own-detail-template-none-template = нет в файле · переключатель рассуждения: enable_thinking (RPGT выключает рассуждение)
translator-own-detail-template-none-tags = нет в файле · переключатель рассуждения: теги рассуждения (RPGT задаёт нулевой бюджет)
translator-own-detail-template-none-none = нет в файле · переключатель рассуждения: не найден
translator-own-detail-loaded-on = Загружено на
translator-own-detail-loaded-on-fallback = { $device } (GPU не смог её загрузить: { $reason })
translator-own-detail-prompt-profile = Профиль промпта
translator-own-detail-sha256 = SHA-256

# Settings page
settings-heading = Настройки
settings-autosave-note = ✓ Изменения сохраняются автоматически
settings-translation-language = Язык
settings-translation-text-fitting = Подгонка текста
settings-translation-min-font = Минимальный размер шрифта
settings-translation-min-font-tooltip = Наименьший размер шрифта, до которого RPGT может уменьшить текст при подгонке. По умолчанию 8 пикселей.
settings-unit-px = пикс.
settings-unit-hz = { $rate } Гц
settings-games-folders = Папки с играми
settings-games-remove-folder-tooltip = Убрать эту папку из библиотеки
settings-games-folder-checking = Дождитесь, пока RPGT проверит папку.
settings-games-folder-dialog-open = Сначала завершите или закройте открытое окно выбора папки.
settings-games-add-folder-picker = ＋ Добавить папку…
settings-games-add-folder = ＋ Добавить папку
settings-games-folder-hint = Путь к папке с играми
settings-games-auto-fix = Автоисправление для новых игр
settings-games-full-copy = Полная копия для новых игр
settings-games-unity-il2cpp = Игры Unity IL2CPP
settings-playing-no-proton = Proton не установлен. Чтобы играть в игры для Windows, установите Steam с Proton или GE-Proton.
settings-playing-proton-not-installed = Не установлен
settings-playing-proton-newest = Самый новый из установленных
settings-playing-no-gamescope = Gamescope не установлен
settings-playing-display-unavailable = Размер экрана неизвестен. Показаны все предустановки.
settings-playing-gamescope-missing-tooltip = Gamescope не установлен. Установите его, чтобы запускать игры внутри Gamescope.
settings-playing-gamescope-linux-only = Gamescope доступен в Linux.
settings-playing-gamescope-off = Чтобы использовать это, включите Gamescope.
settings-playing-gamescope-fullscreen = Запускать игры на весь экран
settings-playing-gamescope-resolution = Разрешение
settings-playing-gamescope-framerate = Частота кадров
settings-playing-gamescope-save-failed = Не удалось сохранить разрешение Gamescope. { $error }
settings-playing-no-game-gpu = Не удалось определить ни одного GPU. Подключите GPU и перезапустите RPGT.
settings-playing-windows-gpu-reason = RPGT не может выбрать GPU для нативных игр Windows. Выберите GPU для игры в настройках графики Windows.
settings-playing-detecting-gpus = Дождитесь, пока RPGT определит GPU этого ПК.
settings-playing-gpu-automatic = Автоматически
settings-playing-game-gpu = GPU для вывода игры
settings-playing-game-gpu-note = В автоматическом режиме во время перевода используется GPU рабочего стола или встроенная графика.
settings-playing-game-gpu-tooltip = В автоматическом режиме используется GPU рабочего стола. Игры MV и MZ могут использовать встроенную графику, если перевод на дискретном GPU оставляет мало свободной памяти GPU.
settings-activity-keep = Сохранять журнал между сеансами
settings-activity-deleting-reason = Дождитесь окончания удаления сохранённого журнала.
settings-activity-no-session-reason = Сначала откройте сеанс журнала.
settings-activity-delete-button = Удалить сохранённый журнал
settings-activity-deleted = Сохранённый журнал удалён.
settings-activity-delete-failed = Не удалось удалить сохранённый журнал. { $error }
settings-activity-delete-heading = Удалить сохранённый журнал?
settings-activity-delete-body = Будут удалены прошлые сеансы журнала
settings-storage-data = Данные RPGT
settings-storage-open = Открыть
settings-storage-size-unavailable = Размер недоступен ({ $error })
settings-storage-measuring = Определяем размер…
settings-size-b = { $value } Б
settings-size-kib = { $value } КиБ
settings-size-mib = { $value } МиБ
settings-size-gib = { $value } ГиБ
settings-size-tib = { $value } ТиБ
settings-size-pib = { $value } ПиБ
settings-advanced-monitoring = Активный контроль перевода
settings-advanced-request-logging = Запись запросов
settings-advanced-on = Вкл.
settings-advanced-request-logging-tooltip = Записывать текст запросов и ответов на этом ПК
settings-error-save-failed = Не удалось сохранить { $key }. { $error }
settings-error-open-failed = Не удалось открыть { $path }. { $error }
settings-error-number-range = Введите целое число от { $min } до { $max }.
settings-error-invalid-endpoint = Введите корректный адрес HTTP или HTTPS без учётных данных и параметров запроса.
settings-error-folder-missing = Введите путь к существующей папке с играми.
settings-error-folder-duplicate = Эта папка уже есть в библиотеке.

# Keychain warnings
translator-keychain-session-only = Системное хранилище ключей недоступно. Ключ API хранится только до конца этого сеанса.
translator-keychain-read-failed = Не удалось прочитать ключ API из системного хранилища ключей. Введите его снова в разделе «Переводчик».
translator-keychain-deferred-migration = Системного хранилища ключей нет, поэтому ключ API, как и раньше, хранится в config.json. Он будет перенесён в хранилище, когда оно появится.

# Licence notices and catalogue licence copy
translator-licence-notice = Лицензия: { $id }
translator-licence-notice-terms = Лицензия: { $id } · { $terms }
translator-licence-notice-url = Лицензия: { $id } · { $url }
translator-licence-notice-terms-url = Лицензия: { $id } · { $terms } · { $url }
translator-licence-terms-plamo = Бесплатно для личного и некоммерческого использования; для коммерческого использования сначала нужна регистрация у Preferred Networks, а при годовой выручке свыше 1 млрд JPY — отдельная лицензия
translator-licence-terms-cc-by-4 = При распространении модели укажите авторов исходной модели quickmt ja-en (huggingface.co/quickmt/quickmt-ja-en) и Yokii2 как автора дообучения quickmt-ja-en-v2 (huggingface.co/Yokii2/quickmt-ja-en-v2).
translator-licence-reason-apache-weights = Исходные веса и этот GGUF распространяются под Apache-2.0, что разрешает локальное использование и распространение на условиях лицензии и уведомления.
translator-licence-reason-apache-both = И исходные веса, и закреплённый GGUF указывают Apache-2.0.
translator-licence-reason-plamo = Собственная лицензия Preferred Networks на исходные веса и этот официальный GGUF; локальное использование бесплатно, для коммерческого действуют условия.
translator-licence-reason-cc-by-4 = В карточке модели это дообучение от сообщества выпущено под лицензией CC BY 4.0.

# Benchmark detail tooltips
translator-benchmark-summary = chrF2 { $chrf } · принято { $accepted }/{ $strings } · полных { $complete }/{ $strings } · коды целы в первом ответе { $codes_intact }/{ $code_checks } · { $lpm } строк/мин
translator-benchmark-reference-complete = { $summary } · полных по эталону { $reference }/{ $strings }
translator-benchmark-calibrated-complete = { $summary } · полнота после калибровки { $percent }%
translator-benchmark-below = Ниже уровня «{ $rating }» · { $misses }
translator-benchmark-metric-chrf2 = chrF2 { $value } < { $minimum }
translator-benchmark-metric-acceptance = принятие (%) { $value } < { $minimum }
translator-benchmark-metric-completeness = полнота (%) { $value } < { $minimum }

# User model errors
translator-own-error-missing = { $path } не найден. Добавьте его снова в разделе Переводчик → Встроенный → Ваши модели.
translator-own-error-changed = { $path } изменился после добавления. Добавьте его снова, чтобы RPGT мог его проверить.
translator-own-error-not-found = Нет добавленной модели с ID { $id }
translator-own-error-removed = Добавленная модель { $id } удалена из раздела «Ваши модели». Выберите другой переводчик.
translator-own-error-not-a-file = { $path } не является файлом
translator-own-error-context-too-small =
    { $count ->
        [one] Контекст этой модели — { $context } токен. RPGT нужно не меньше { $minimum }.
        [few] Контекст этой модели — { $context } токена. RPGT нужно не меньше { $minimum }.
        [many] Контекст этой модели — { $context } токенов. RPGT нужно не меньше { $minimum }.
       *[other] Контекст этой модели — { $context } токена. RPGT нужно не меньше { $minimum }.
    }
translator-own-error-cancelled = Добавление модели отменено
