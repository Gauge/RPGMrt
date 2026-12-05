# Game page, job status, and shared disabled-reason strings — English.
# Key naming: page-area-thing.

# Empty state
game-empty-heading = Выберите игру

# Primary and menu actions
game-action-play = {"▶"} Играть
game-action-close-game = {"■"} Закрыть игру
game-action-translate = Перевести
game-action-stop = Остановить
game-action-continue = Продолжить
game-action-configure = Настроить
game-action-translate-again = Перевести всё заново
game-action-clear-queued = Очистить очередь строк

# Action tooltips
game-action-close-game-help = Закрывает игру и сохраняет переводы этого сеанса.
game-action-stop-help = Останавливается после текущего пакета; готовые строки сохраняются.
game-action-stop-preparing-help = Прерывает подготовку; при следующем запуске она начнётся заново.
game-action-continue-help = Переводит оставшиеся строки Автоисправления. Во время игры они идут первыми.
game-action-clear-queued-help = Очищает строки в очереди Автоисправления.
game-action-translate-again-help = Переводит все строки заново. Отредактированные вами строки сохраняются.

# Launch button progress
game-launch-starting = Запуск…
game-launch-preparing = Подготовка…
game-launch-copying = Копирование…
game-launch-copying-percent = Копирование… { $percent }%

# Auto fix toggle and hints
game-autofix-toggle = Автоисправление
game-autofix-toggle-help = Во время игры переводит непереведённый текст, который вы видите, и остальной текст этой карты или меню, и сразу подставляет переводы.
game-autofix-unsupported = наблюдение за игрой недоступно для этого движка
game-autofix-hardware-reason = Этот ПК не может одновременно запускать игру и модель перевода, поэтому Автоисправление начинает в выключенном состоянии. Непереведённый текст, который вы видите, ставится в очередь до следующего перевода.
game-autofix-finished =
    { $count ->
        [one] Автоисправление завершило { $formatted } строку из прошлого сеанса.
        [few] Автоисправление завершило { $formatted } строки из прошлого сеанса.
        [many] Автоисправление завершило { $formatted } строк из прошлого сеанса.
       *[other] Автоисправление завершило { $formatted } строки из прошлого сеанса.
    }
game-autofix-finished-with-failed =
    { $count ->
        [one] Автоисправление завершило { $formatted } строку из прошлого сеанса. Строки, которые не удалось обработать ({ $failed_formatted }), есть в журнале.
        [few] Автоисправление завершило { $formatted } строки из прошлого сеанса. Строки, которые не удалось обработать ({ $failed_formatted }), есть в журнале.
        [many] Автоисправление завершило { $formatted } строк из прошлого сеанса. Строки, которые не удалось обработать ({ $failed_formatted }), есть в журнале.
       *[other] Автоисправление завершило { $formatted } строки из прошлого сеанса. Строки, которые не удалось обработать ({ $failed_formatted }), есть в журнале.
    }

# Status hints under the action row
game-status-switching-to-copy = Записываем переводы в копию игры…
game-status-switching-to-load-time = Переключаемся на перевод при загрузке…
game-status-live-pending = Переводы уже видны; в саму игру они попадут при следующем запуске
game-status-already-in-language = Эта игра уже на языке «{ $language }».

# Notices
game-notice-il2cpp-off = Эта игра собрана с IL2CPP. Включите «Игры Unity IL2CPP» в разделе Настройки → Игры.
game-notice-translation-in-copy = В папку игры нельзя записывать, поэтому файл перевода хранится в копии игры

# Token and cost estimate
game-tokens-estimate = Оценка токенов · вход { $input } · выход { $output }
game-tokens-estimate-cost = Оценка токенов · вход { $input } · выход { $output } · {"≈"} ${ $cost } USD
game-tokens-estimate-help = Примерный расход на непереведённые строки. Контекст, рассуждение и повторы могут увеличить счёт сервиса.
game-tokens-estimating = Оцениваем стоимость…

# More menu
game-more-open-copy = Открыть копию игры
game-more-open-copy-disabled = Переведите или запустите игру, чтобы создать копию игры.
game-more-open-original = Открыть исходную папку
game-more-edit-translations = Редактировать переводы…
game-more-rebuild-copy = Пересоздать копию игры…
game-more-clear = Очистить переводы…
game-more-clear-pair = Очистить переводы { $source } → { $target }…
game-more-choose-source = Сначала выберите исходный язык.
game-more-draw-time = Заменять текст при показе
game-more-draw-time-subtitle = Может решить некоторые проблемы с переводом
game-more-full-copy = Полная копия
game-more-full-copy-subtitle = Записывает переводы в скопированные файлы

# Mode tooltips and disabled reasons
game-mode-draw-time-help = Вкл.: в памяти игры ничего не переводится. Сообщения, варианты выбора, имена, справка и реплики в бою переводятся при появлении, по тому же файлу перевода. Текст, который плагин собирает из частей, может остаться непереведённым; Автоисправление находит его на экране.{"\u000A"}Выкл.: перевод при загрузке (по умолчанию).
game-mode-draw-time-unavailable = Перевод только на экране недоступен для этого движка.
game-mode-draw-time-in-copy = Не используется в копии игры.
game-mode-copy-always = Этот движок всегда переводится в копии игры.
game-mode-copy-overridden = translation_mode задан в файле настроек для всех игр.

# Confirmation dialogs
game-confirm-cancel = Отмена
game-confirm-forget-title = Забыть строки, которые ещё ждут Автоисправления?
game-confirm-forget-body = Они исчезнут из списка увиденных, а счётчик очереди станет 0. Переводы, уже показанные на экране, сохранятся, а непереведённый текст, который вы увидите снова, опять встанет в очередь.
game-confirm-forget-confirm = Забыть эти строки
game-confirm-clear-title = Очистить переводы { $source } → { $target }?
game-confirm-clear-body = Очищаются переводы только этой игры. Текущие переводы сохраняются как резервная копия.
game-confirm-clear-confirm = Да, очистить
game-confirm-switch-title = Переключиться на перевод при загрузке?
game-confirm-switch-changed =
    { $count ->
        [one] { $formatted } файл данных в копии игры изменён вне RPGT: { $files }.
        [few] { $formatted } файла данных в копии игры изменены вне RPGT: { $files }.
        [many] { $formatted } файлов данных в копии игры изменены вне RPGT: { $files }.
       *[other] { $formatted } файла данных в копии игры изменены вне RPGT: { $files }.
    }
game-confirm-switch-changed-more =
    { $count ->
        [one] { $formatted } файл данных в копии игры изменён вне RPGT: { $files } и ещё { $more }.
        [few] { $formatted } файла данных в копии игры изменены вне RPGT: { $files } и ещё { $more }.
        [many] { $formatted } файлов данных в копии игры изменены вне RPGT: { $files } и ещё { $more }.
       *[other] { $formatted } файла данных в копии игры изменены вне RPGT: { $files } и ещё { $more }.
    }
game-confirm-switch-backup = При переключении возвращаются исходные файлы. Ваши изменения сохраняются в копии игры в папке { $dir }/. Переводы и сохранения игры остаются.
game-confirm-switch-confirm = Переключить
game-confirm-rebuild-title = Пересоздать копию игры?
game-confirm-rebuild-body = Заменяет повреждённые файлы исходными
game-confirm-rebuild-replace-saves = Заменить и сохранения игры
game-confirm-rebuild-confirm = Пересоздать

# Progress card
game-progress-speed = { $speed } строк/мин
game-progress-translating = Перевод
game-progress-translating-eta = Перевод · { $eta }
game-progress-translating-switching = Перевод · переключение на { $model }…
game-progress-translating-stage = Перевод · { $stage }
game-progress-paused-switch = Пауза: { $model } не смогла перевести ({ $error }). Чтобы продолжить, выберите другую модель в разделе «Переводчик» или нажмите «Остановить».
game-progress-autofix = Автоисправление
game-progress-autofix-eta = Автоисправление · { $eta }
game-progress-autofix-stopped = Автоисправление остановлено
game-progress-percent-translated = Переведено { $percent }%

# Untranslated lines report card
game-untranslated-heading =
    { $count ->
        [one] Перевод выполнен, но { $formatted } строка осталась непереведённой
        [few] Перевод выполнен, но { $formatted } строки остались непереведёнными
        [many] Перевод выполнен, но { $formatted } строк остались непереведёнными
       *[other] Перевод выполнен, но { $formatted } строки остались непереведёнными
    }
game-untranslated-more = и ещё { $formatted }
game-untranslated-translator-settings = Настройки переводчика
game-untranslated-open-editor = Открыть редактор
game-untranslated-editor-open = Редактор уже открыт.

# Error and boot report banners
game-banner-details = Подробнее
game-banner-retry = Повторить
game-boot-warnings = Предупреждения игры
game-boot-errors =
    { $count ->
        [one] Игра сообщила о { $formatted } ошибке во время игры.
        [few] Игра сообщила о { $formatted } ошибках во время игры.
        [many] Игра сообщила о { $formatted } ошибках во время игры.
       *[other] Игра сообщила о { $formatted } ошибках во время игры.
    }
game-error-autofix = Автоисправление не смогло завершить пакет.
game-error-translate = Не удалось завершить перевод.
game-error-launch = Не удалось запустить игру.
game-error-launch-reason = Не удалось запустить игру: { $reason }.
game-error-rebuild = Не удалось пересоздать копию игры.
game-error-scan = Не удалось просканировать игру.
game-error-clear-cache = Не удалось очистить переводы.
game-error-probe = Не удалось связаться с сервером.
game-error-download = Не удалось скачать модель.
game-error-add-model = Не удалось добавить файл модели.
game-error-switch = Не удалось переключить копию игры.
game-error-source-unsure = Не удалось определить исходный язык. Выберите его выше и попробуйте снова.
game-error-read-pair = Не удалось прочитать игры, переведённые для этой пары. { $error }
game-error-read-autofix = Не удалось прочитать оставшиеся строки Автоисправления: { $error }
game-error-read-coverage = Не удалось прочитать очередь непереведённого текста: { $error }
game-error-save-autofix = Не удалось сохранить Автоисправление. { $error }
game-error-library-panicked = Поток обновления библиотеки аварийно завершился
game-error-worker-panicked = рабочий поток аварийно завершился; в журнале видно, докуда он дошёл
game-error-read-boot-log = Не удалось прочитать журнал ошибок игры: { $error }

# Job labels (status bar)
game-job-scan = Сканирование
game-job-translate = Перевод
game-job-autofix = Автоисправление
game-job-inject = Применение переводов
game-job-rebuild = Пересоздание копии игры
game-job-launch = Запуск
game-job-clear-cache = Очистка кэша
game-job-probe = Проверка сервера
game-job-download = Скачивание модели
game-job-add-model = Проверка файла модели
game-job-switch = Смена способа перевода игры

# Disabled-control wait reasons
game-wait-autofix-io = Дождитесь, пока Автоисправление сохранит или загрузит свои строки.
game-wait-close-game = Сначала закройте игру.
game-wait-start-translation = Сначала начните перевод.
game-wait-autofix-other-game = Автоисправление работает с другой игрой.
game-wait-editor = Дождитесь, пока редактор закончит.
game-wait-play-for-copy = Сначала запустите игру один раз, чтобы создать копию игры.
game-wait-stop-autofix = Сначала остановите Автоисправление.
game-wait-game-not-running = Игра не запущена.
game-wait-close-before-start = Закройте игру перед повторным запуском.
game-wait-game-start = Дождитесь запуска игры.
game-wait-different-target = Для перевода выберите другой язык перевода.
game-wait-download-model = Сначала скачайте { $model } на вкладке «Переводчик».
game-wait-choose-translator = Сначала выберите переводчик на вкладке «Переводчик».
game-wait-close-for-inject = Закройте игру, чтобы завершить применение переводов.
game-wait-updating = Дождитесь окончания обновления копии игры.
game-wait-autofix-finishing = Дождитесь, пока Автоисправление обработает увиденные строки, или нажмите «Остановить».
game-wait-current-op = Дождитесь завершения текущей операции.
game-wait-close-waiting-inject = Закройте игру, которая ждёт применения переводов.
game-wait-translate = Дождитесь окончания перевода или нажмите «Остановить» на странице игры.
game-wait-switching = Дождитесь окончания переключения копии игры.
game-wait-download = Дождитесь окончания скачивания или нажмите «Отмена».
