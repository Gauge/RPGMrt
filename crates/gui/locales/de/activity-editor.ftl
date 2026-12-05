# RPGT interface strings — de: activity-editor.
# Key naming: page-area-thing.

# Activity drawer — header
activity-header-title = Aktivität
activity-header-close-tooltip = Aktivität schließen
activity-header-copy = Kopieren ▾
activity-header-copy-filtered = Aktuelle gefilterte Ansicht
activity-header-copy-all = Alle Ereignisse
activity-header-copy-filtered-wait = Warten Sie, bis die Sitzungsfilter geladen sind.
activity-header-save = In Datei speichern
activity-header-saving = Wird gespeichert…
activity-header-save-wait = Warten Sie, bis das aktuelle Speichern abgeschlossen ist.
activity-header-jump-to-latest = Zum neuesten springen
activity-header-unavailable-no-session = Öffnen Sie zuerst eine Aktivitätssitzung.

# Activity drawer — save notices
activity-save-saved-to = Gespeichert unter { $path }
activity-save-failed = Aktivität konnte nicht gespeichert werden: { $error }
activity-save-worker-exited = Der Speichervorgang wurde beendet.

# Activity drawer — filters
activity-filter-all = Alle  { $count }
activity-filter-translations = Übersetzungen  { $count }
activity-filter-ai-requests = KI-Anfragen  { $count }
activity-filter-gameplay = Gameplay  { $count }
activity-filter-problems = Probleme  { $count }
activity-filter-app = App  { $count }
activity-filter-game-all = Alle
activity-filter-game-selected-all = Spiel: alle
activity-filter-game-selected = Spiel: { $game }
activity-filter-search-hint = ⌕ Protokoll durchsuchen

# Activity drawer — list states and notices
activity-empty-no-activity = Noch keine Aktivität.
activity-empty-no-matches = Keine Ereignisse passen zu diesen Filtern.
activity-dropped-earlier =
    { $count ->
        [one] { $formatted } früheres Ereignis ist aus dem Sitzungsprotokoll gefallen
       *[other] { $formatted } frühere Ereignisse sind aus dem Sitzungsprotokoll gefallen
    }

# Activity drawer — rows
activity-tag-note = HINWEIS
activity-tag-translated = ÜBERSETZT
activity-tag-ai = KI
activity-tag-gameplay = GAMEPLAY
activity-tag-problem = PROBLEM
activity-tag-app = APP
activity-row-working-copy = Spielkopie: { $path }
activity-row-copy = Zeile kopieren
activity-result-quality-edited = Qualitätskorrektur · ✓
activity-result-improved = ✓ Verbessert · { $reason }
activity-result-fixed-on-retry = beim Wiederholen behoben · ✓
activity-result-kept-unchanged = unverändert behalten ({ $reason }) · ✓
activity-result-partial = teilweise (Text in der Ausgangssprache bleibt)
activity-result-refused = der Dienst hat diese Zeile abgelehnt · Wiederholung ausstehend
activity-result-failed = fehlgeschlagen ({ $reason })

# Activity drawer — session history
activity-history-this-session = Diese Sitzung
activity-history-finding = Gespeicherte Sitzungen werden gesucht…
activity-history-loading = Gespeicherte Aktivität wird geladen…
activity-history-wait-load = Warten Sie, bis die gespeicherte Sitzung geladen ist.
activity-history-choose-openable = Wählen Sie eine Sitzung, die sich öffnen lässt.
activity-history-worker-stopped = Der Aktivitätsvorgang wurde unerwartet beendet.
activity-history-list-failed = Gespeicherte Aktivität konnte nicht aufgelistet werden: { $error }
activity-history-open-failed = Gespeicherte Aktivität konnte nicht geöffnet werden: { $error }
activity-history-session-unavailable = Die Aktivitätssitzung ist nicht verfügbar.
activity-history-warning-both = Gespeicherte Aktivität mit nicht unterstützter Version oder beschädigten Einträgen wurde übersprungen.
activity-history-warning-version = Gespeicherte Aktivität mit nicht unterstützter Version wurde übersprungen.
activity-history-warning-damaged = Beschädigte Einträge in der gespeicherten Aktivität wurden übersprungen.
activity-history-session-unclean = { $date } · unerwartet beendet
activity-history-session-games-unclean = { $date } · { $games } · unerwartet beendet

# Translation editor — header and loading
editor-header-back = Zurück
editor-header-title = Übersetzungseditor
editor-loading = Extrahierte Zeilen werden geladen…
editor-worker-stopped = Der Editorvorgang wurde unerwartet beendet.
editor-error-invalid-game-path = Ungültiger Spielpfad
editor-error-cannot-scan = Dieses Spiel kann nicht durchsucht werden.

# Translation editor — filters and search
editor-search-hint = Original oder Übersetzung durchsuchen
editor-filter-all = Alle  { $count }
editor-filter-failed = Fehlgeschlagen  { $count }
editor-filter-partly = Teilweise  { $count }
editor-filter-unreviewed = Nicht geprüft  { $count }
editor-filter-reviewed = Geprüft  { $count }

# Translation editor — table columns, rows, and footer
editor-column-where = WO
editor-column-original = ORIGINAL
editor-column-translation = ÜBERSETZUNG
editor-row-failed = Fehlgeschlagen
editor-row-no-answer = Noch keine Übersetzung
editor-footer-filtering = Wird gefiltert…
editor-footer-saving = Wird gespeichert…
editor-footer-search-matches =
    { $total ->
        [one] Treffer: { $matched } von { $total_formatted } Zeile
       *[other] Treffer: { $matched } von { $total_formatted } Zeilen
    }
editor-footer-showing =
    { $total ->
        [one] { $shown } von { $total_formatted } Zeile angezeigt
       *[other] { $shown } von { $total_formatted } Zeilen angezeigt
    }

# Translation editor — location labels
editor-place-map = Karte { $id }
editor-place-map-named = Karte { $id } · { $name }
editor-place-troop = Truppe { $id }
editor-place-common-event = Gemeinsames Ereignis { $id }
editor-place-plugins = Plugins
editor-place-menus-and-terms = Menüs und Begriffe
editor-place-database = Datenbank
editor-detail-event-page = Ereignis { $event } · Seite { $page }
editor-detail-event-page-speaker = Ereignis { $event } · Seite { $page } · { $speaker }
editor-detail-command = Befehl { $number }
editor-detail-command-speaker = Befehl { $number } · { $speaker }
editor-field-word = Wort { $index }
editor-field-comment-tag = Kommentar-Tag { $name }

# Translation editor — detail pane
editor-detail-no-matches = Keine Zeilen passen zu den Filtern.
editor-detail-original = ORIGINAL
editor-detail-translation = ÜBERSETZUNG
editor-detail-translation-source-none = Herkunft der Übersetzung: —
editor-detail-translation-source-model = Herkunft der Übersetzung: { $model }
editor-detail-translation-source-translated = Herkunft der Übersetzung: Übersetzt
editor-detail-translation-source-improved = Herkunft der Übersetzung: Verbessert
editor-detail-translation-source-manual = Herkunft der Übersetzung: Manuell
editor-detail-translation-source-imported = Herkunft der Übersetzung: Importiert
editor-action-save = Speichern
editor-action-improve = Verbessern
editor-detail-improving = Wird mit { $name } verbessert…

# Translation editor — disabled tooltips and validation errors
editor-disabled-saving = Warten Sie, bis die aktuelle Bearbeitung gespeichert ist.
editor-disabled-improving = Warten Sie, bis Verbessern fertig ist.
editor-disabled-no-changes = Keine ungespeicherten Änderungen.
editor-disabled-editor-busy = Warten Sie, bis der Editor fertig ist.
editor-save-empty = Geben Sie zuerst eine Übersetzung ein.
editor-save-codes-mismatch = Die Codes müssen mit dem Original übereinstimmen.
editor-save-codes-mismatch-before-save = Die Codes müssen mit dem Original übereinstimmen, bevor diese Änderung gespeichert werden kann.
editor-improve-missing-line = Verbessern hat diese Zeile nicht zurückgegeben
editor-improve-line-changed = Diese Zeile hat sich geändert. Öffnen Sie den Editor erneut, um die aktuelle Übersetzung zu sehen.

# Translation editor — code chips and draft input
editor-draft-hint = Übersetzung eingeben oder Verbessern drücken
editor-chip-tooltip = Zum Auswählen klicken, dann in den Text klicken, um ihn zu verschieben. Entf entfernt den ganzen Code.
editor-chip-remove = Code entfernen
editor-chip-insert = Code einfügen ▾

# Translation editor — discard confirmation modal
editor-discard-title = Ungespeicherte Bearbeitungen verwerfen?
editor-discard-body = Ihre Änderungen an dieser Zeile sind noch nicht gespeichert.
editor-discard-continue = Weiter bearbeiten
editor-discard-confirm = Änderungen verwerfen
