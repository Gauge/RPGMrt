# RPGT interface strings — English (source of truth): activity-editor.
# Key naming: page-area-thing.

# Activity drawer — header
activity-header-title = Activity
activity-header-close-tooltip = Close Activity
activity-header-copy = Copy ▾
activity-header-copy-filtered = Current filtered view
activity-header-copy-all = All events
activity-header-copy-filtered-wait = Wait for the session filters to finish loading.
activity-header-save = Save to file
activity-header-saving = Saving…
activity-header-save-wait = Wait for the current save to finish.
activity-header-jump-to-latest = Jump to latest
activity-header-unavailable-no-session = Open an Activity session first.

# Activity drawer — save notices
activity-save-saved-to = Saved to { $path }
activity-save-failed = Could not save Activity: { $error }
activity-save-worker-exited = The save worker exited.

# Activity drawer — filters
activity-filter-all = All  { $count }
activity-filter-translations = Translations  { $count }
activity-filter-ai-requests = AI requests  { $count }
activity-filter-gameplay = Gameplay  { $count }
activity-filter-problems = Problems  { $count }
activity-filter-app = App  { $count }
activity-filter-game-all = All
activity-filter-game-selected-all = Game: All
activity-filter-game-selected = Game: { $game }
activity-filter-search-hint = ⌕ Search the log

# Activity drawer — list states and notices
activity-empty-no-activity = No activity yet.
activity-empty-no-matches = No events match these filters.
activity-dropped-earlier =
    { $count ->
        [one] { $formatted } earlier event fell out of the session log
       *[other] { $formatted } earlier events fell out of the session log
    }

# Activity drawer — rows
activity-tag-note = NOTE
activity-tag-translated = TRANSLATED
activity-tag-ai = AI
activity-tag-gameplay = GAMEPLAY
activity-tag-problem = PROBLEM
activity-tag-app = APP
activity-row-working-copy = Working copy: { $path }
activity-row-copy = Copy row
activity-result-quality-edited = Quality edit · ✓
activity-result-improved = ✓ Improved · { $reason }
activity-result-fixed-on-retry = fixed on retry · ✓
activity-result-kept-unchanged = kept unchanged ({ $reason }) · ✓
activity-result-partial = partial (source-language text remains)
activity-result-refused = the service refused this line · retry pending
activity-result-failed = failed ({ $reason })

# Activity drawer — session history
activity-history-this-session = This session
activity-history-finding = Finding saved sessions…
activity-history-loading = Loading saved Activity…
activity-history-wait-load = Wait for the saved session to load.
activity-history-choose-openable = Choose a session that can be opened.
activity-history-worker-stopped = The Activity worker stopped unexpectedly.
activity-history-list-failed = Could not list saved Activity: { $error }
activity-history-open-failed = Could not open saved Activity: { $error }
activity-history-session-unavailable = The Activity session is unavailable.
activity-history-warning-both = Skipped saved Activity with an unsupported version or damaged records.
activity-history-warning-version = Skipped saved Activity with an unsupported version.
activity-history-warning-damaged = Skipped damaged records in saved Activity.
activity-history-session-unclean = { $date } · ended unexpectedly
activity-history-session-games-unclean = { $date } · { $games } · ended unexpectedly

# Translation editor — header and loading
editor-header-back = Back
editor-header-title = Translation Editor
editor-loading = Loading extracted lines…
editor-worker-stopped = The editor worker stopped unexpectedly.
editor-error-invalid-game-path = Invalid game path
editor-error-cannot-scan = This game cannot be scanned.

# Translation editor — filters and search
editor-search-hint = Search original or translation
editor-filter-all = All  { $count }
editor-filter-failed = Failed  { $count }
editor-filter-partly = Partly  { $count }
editor-filter-unreviewed = Not reviewed  { $count }
editor-filter-reviewed = Reviewed  { $count }

# Translation editor — table columns, rows, and footer
editor-column-where = WHERE
editor-column-original = ORIGINAL
editor-column-translation = TRANSLATION
editor-row-failed = Failed
editor-row-no-answer = No answer yet
editor-footer-filtering = Filtering…
editor-footer-saving = Saving…
editor-footer-search-matches =
    { $total ->
        [one] { $matched } of { $total_formatted } line match
       *[other] { $matched } of { $total_formatted } lines match
    }
editor-footer-showing =
    { $total ->
        [one] Showing { $shown } of { $total_formatted } line
       *[other] Showing { $shown } of { $total_formatted } lines
    }

# Translation editor — location labels
editor-place-map = Map { $id }
editor-place-map-named = Map { $id } · { $name }
editor-place-troop = Troop { $id }
editor-place-common-event = Common event { $id }
editor-place-plugins = Plugins
editor-place-menus-and-terms = Menus and terms
editor-place-database = Database
editor-detail-event-page = Event { $event } · page { $page }
editor-detail-event-page-speaker = Event { $event } · page { $page } · { $speaker }
editor-detail-command = Command { $number }
editor-detail-command-speaker = Command { $number } · { $speaker }
editor-field-word = word { $index }
editor-field-comment-tag = comment tag { $name }

# Translation editor — detail pane
editor-detail-no-matches = No lines match the filters.
editor-detail-original = ORIGINAL
editor-detail-translation = TRANSLATION
editor-detail-translation-source-none = Translation Source: —
editor-detail-translation-source-model = Translation Source: { $model }
editor-detail-translation-source-translated = Translation Source: Translated
editor-detail-translation-source-improved = Translation Source: Improved
editor-detail-translation-source-manual = Translation Source: Manual
editor-detail-translation-source-imported = Translation Source: Imported
editor-action-save = Save
editor-action-improve = Improve
editor-detail-improving = Improving with { $name }…

# Translation editor — disabled tooltips and validation errors
editor-disabled-saving = Wait for the current edit to save.
editor-disabled-improving = Wait for Improve to finish.
editor-disabled-no-changes = No unsaved changes.
editor-disabled-editor-busy = Wait for the editor to finish.
editor-save-empty = Enter a translation first.
editor-save-codes-mismatch = Codes must match the original.
editor-save-codes-mismatch-before-save = Codes must match the original before this change can save.
editor-improve-missing-line = Improve did not return this line
editor-improve-line-changed = This line changed. Reopen the editor to see its current translation.

# Translation editor — code chips and draft input
editor-draft-hint = Type a translation, or press Improve
editor-chip-tooltip = Click to select, then click in the text to move. Delete removes the whole code.
editor-chip-remove = Remove code
editor-chip-insert = Insert code ▾

# Translation editor — discard confirmation modal
editor-discard-title = Discard unsaved edits?
editor-discard-body = Your changes to this line have not been saved yet.
editor-discard-continue = Continue editing
editor-discard-confirm = Discard changes
