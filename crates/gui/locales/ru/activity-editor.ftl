# RPGT interface strings — ru: activity-editor.
# Key naming: page-area-thing.

# Activity drawer — header
activity-header-title = Журнал
activity-header-close-tooltip = Закрыть журнал
activity-header-copy = Копировать ▾
activity-header-copy-filtered = Текущий отфильтрованный вид
activity-header-copy-all = Все события
activity-header-copy-filtered-wait = Дождитесь загрузки фильтров сеанса.
activity-header-save = Сохранить в файл
activity-header-saving = Сохранение…
activity-header-save-wait = Дождитесь окончания текущего сохранения.
activity-header-jump-to-latest = К последним
activity-header-unavailable-no-session = Сначала откройте сеанс журнала.

# Activity drawer — save notices
activity-save-saved-to = Сохранено в { $path }
activity-save-failed = Не удалось сохранить журнал: { $error }
activity-save-worker-exited = Процесс сохранения завершился.

# Activity drawer — filters
activity-filter-all = Все  { $count }
activity-filter-translations = Переводы  { $count }
activity-filter-ai-requests = Запросы к ИИ  { $count }
activity-filter-gameplay = Игровой процесс  { $count }
activity-filter-problems = Проблемы  { $count }
activity-filter-app = Приложение  { $count }
activity-filter-game-all = Все
activity-filter-game-selected-all = Игра: все
activity-filter-game-selected = Игра: { $game }
activity-filter-search-hint = ⌕ Поиск по журналу

# Activity drawer — list states and notices
activity-empty-no-activity = Событий пока нет.
activity-empty-no-matches = Нет событий, подходящих под эти фильтры.
activity-dropped-earlier =
    { $count ->
        [one] { $formatted } более раннее событие выпало из журнала сеанса
        [few] { $formatted } более ранних события выпали из журнала сеанса
        [many] { $formatted } более ранних событий выпали из журнала сеанса
       *[other] { $formatted } более раннего события выпало из журнала сеанса
    }

# Activity drawer — rows
activity-tag-note = ЗАМЕТКА
activity-tag-translated = ПЕРЕВОД
activity-tag-ai = ИИ
activity-tag-gameplay = ИГРА
activity-tag-problem = ПРОБЛЕМА
activity-tag-app = ПРИЛОЖЕНИЕ
activity-row-working-copy = Копия игры: { $path }
activity-row-copy = Копировать строку
activity-result-quality-edited = Правка качества · ✓
activity-result-improved = ✓ Улучшено · { $reason }
activity-result-fixed-on-retry = исправлено при повторе · ✓
activity-result-kept-unchanged = оставлено без изменений ({ $reason }) · ✓
activity-result-partial = частично (остался текст на исходном языке)
activity-result-refused = сервис отказался переводить эту строку · ожидает повтора
activity-result-failed = ошибка ({ $reason })

# Activity drawer — session history
activity-history-this-session = Этот сеанс
activity-history-finding = Ищем сохранённые сеансы…
activity-history-loading = Загружаем сохранённый журнал…
activity-history-wait-load = Дождитесь загрузки сохранённого сеанса.
activity-history-choose-openable = Выберите сеанс, который можно открыть.
activity-history-worker-stopped = Процесс журнала неожиданно остановился.
activity-history-list-failed = Не удалось получить список сохранённого журнала: { $error }
activity-history-open-failed = Не удалось открыть сохранённый журнал: { $error }
activity-history-session-unavailable = Сеанс журнала недоступен.
activity-history-warning-both = Пропущен сохранённый журнал с неподдерживаемой версией или повреждёнными записями.
activity-history-warning-version = Пропущен сохранённый журнал с неподдерживаемой версией.
activity-history-warning-damaged = Пропущены повреждённые записи в сохранённом журнале.
activity-history-session-unclean = { $date } · неожиданно завершён
activity-history-session-games-unclean = { $date } · { $games } · неожиданно завершён

# Translation editor — header and loading
editor-header-back = Назад
editor-header-title = Редактор переводов
editor-loading = Загружаем извлечённые строки…
editor-worker-stopped = Процесс редактора неожиданно остановился.
editor-error-invalid-game-path = Недопустимый путь к игре
editor-error-cannot-scan = Эту игру нельзя просканировать.

# Translation editor — filters and search
editor-search-hint = Поиск по оригиналу или переводу
editor-filter-all = Все  { $count }
editor-filter-failed = С ошибкой  { $count }
editor-filter-partly = Частично  { $count }
editor-filter-unreviewed = Не проверены  { $count }
editor-filter-reviewed = Проверены  { $count }

# Translation editor — table columns, rows, and footer
editor-column-where = ГДЕ
editor-column-original = ОРИГИНАЛ
editor-column-translation = ПЕРЕВОД
editor-row-failed = Ошибка
editor-row-no-answer = Перевода пока нет
editor-footer-filtering = Фильтрация…
editor-footer-saving = Сохранение…
editor-footer-search-matches =
    { $total ->
        [one] Совпадает { $matched } из { $total_formatted } строки
        [few] Совпадает { $matched } из { $total_formatted } строк
        [many] Совпадает { $matched } из { $total_formatted } строк
       *[other] Совпадает { $matched } из { $total_formatted } строки
    }
editor-footer-showing =
    { $total ->
        [one] Показано { $shown } из { $total_formatted } строки
        [few] Показано { $shown } из { $total_formatted } строк
        [many] Показано { $shown } из { $total_formatted } строк
       *[other] Показано { $shown } из { $total_formatted } строки
    }

# Translation editor — location labels
editor-place-map = Карта { $id }
editor-place-map-named = Карта { $id } · { $name }
editor-place-troop = Отряд { $id }
editor-place-common-event = Общее событие { $id }
editor-place-plugins = Плагины
editor-place-menus-and-terms = Меню и термины
editor-place-database = База данных
editor-detail-event-page = Событие { $event } · страница { $page }
editor-detail-event-page-speaker = Событие { $event } · страница { $page } · { $speaker }
editor-detail-command = Команда { $number }
editor-detail-command-speaker = Команда { $number } · { $speaker }
editor-field-word = слово { $index }
editor-field-comment-tag = тег комментария { $name }

# Translation editor — detail pane
editor-detail-no-matches = Нет строк, подходящих под фильтры.
editor-detail-original = ОРИГИНАЛ
editor-detail-translation = ПЕРЕВОД
editor-detail-translation-source-none = Источник перевода: —
editor-detail-translation-source-model = Источник перевода: { $model }
editor-detail-translation-source-translated = Источник перевода: перевод
editor-detail-translation-source-improved = Источник перевода: улучшение
editor-detail-translation-source-manual = Источник перевода: вручную
editor-detail-translation-source-imported = Источник перевода: импорт
editor-action-save = Сохранить
editor-action-improve = Улучшить
editor-detail-improving = Улучшаем с помощью { $name }…

# Translation editor — disabled tooltips and validation errors
editor-disabled-saving = Дождитесь сохранения текущей правки.
editor-disabled-improving = Дождитесь окончания улучшения.
editor-disabled-no-changes = Несохранённых изменений нет.
editor-disabled-editor-busy = Дождитесь, пока редактор закончит.
editor-save-empty = Сначала введите перевод.
editor-save-codes-mismatch = Коды должны совпадать с оригиналом.
editor-save-codes-mismatch-before-save = Чтобы сохранить это изменение, коды должны совпадать с оригиналом.
editor-improve-missing-line = Улучшение не вернуло эту строку
editor-improve-line-changed = Эта строка изменилась. Откройте редактор заново, чтобы увидеть текущий перевод.

# Translation editor — code chips and draft input
editor-draft-hint = Введите перевод или нажмите «Улучшить»
editor-chip-tooltip = Щёлкните, чтобы выделить, затем щёлкните в тексте, чтобы переместить. Delete удаляет код целиком.
editor-chip-remove = Удалить код
editor-chip-insert = Вставить код ▾

# Translation editor — discard confirmation modal
editor-discard-title = Отменить несохранённые правки?
editor-discard-body = Изменения в этой строке ещё не сохранены.
editor-discard-continue = Продолжить правку
editor-discard-confirm = Отменить изменения
