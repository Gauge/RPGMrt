# Game page, job status, and shared disabled-reason strings — English.
# Key naming: page-area-thing.

# Empty state
game-empty-heading = Spiel wählen

# Primary and menu actions
game-action-play = {"▶"} Spielen
game-action-close-game = {"■"} Spiel schließen
game-action-translate = Übersetzen
game-action-stop = Stopp
game-action-continue = Fortsetzen
game-action-configure = Einrichten
game-action-translate-again = Alles neu übersetzen
game-action-clear-queued = Wartende Zeilen löschen

# Action tooltips
game-action-close-game-help = Schließt das Spiel und speichert die Übersetzungen dieser Sitzung.
game-action-stop-help = Stoppt nach dem aktuellen Stapel; fertige Zeilen bleiben erhalten.
game-action-stop-preparing-help = Bricht die Vorbereitung ab; beim nächsten Spielen beginnt sie von vorn.
game-action-continue-help = Übersetzt die restlichen Zeilen der Auto-Korrektur. Beim Spielen kommen sie zuerst dran.
game-action-clear-queued-help = Löscht die wartenden Zeilen der Auto-Korrektur.
game-action-translate-again-help = Übersetzt jede Zeile neu. Von Ihnen bearbeitete Zeilen bleiben erhalten.

# Launch button progress
game-launch-starting = Wird gestartet…
game-launch-preparing = Wird vorbereitet…
game-launch-copying = Wird kopiert…
game-launch-copying-percent = Wird kopiert… { $percent } %

# Auto fix toggle and hints
game-autofix-toggle = Auto-Korrektur
game-autofix-toggle-help = Übersetzt beim Spielen den unübersetzten Text, den Sie sehen, sowie den Rest dieser Karte oder dieses Menüs, und setzt die Übersetzungen live ein.
game-autofix-unsupported = Das Beobachten des Spiels ist für diese Engine nicht verfügbar
game-autofix-hardware-reason = Dieser PC kann das Spiel und das Übersetzungsmodell nicht gleichzeitig ausführen, daher startet die Auto-Korrektur ausgeschaltet. Unübersetzter Text, den Sie sehen, wird für das nächste Übersetzen vorgemerkt.
game-autofix-finished =
    { $count ->
        [one] Die Auto-Korrektur hat { $formatted } Zeile aus der letzten Sitzung erledigt.
       *[other] Die Auto-Korrektur hat { $formatted } Zeilen aus der letzten Sitzung erledigt.
    }
game-autofix-finished-with-failed =
    { $count ->
        [one] Die Auto-Korrektur hat { $formatted } Zeile aus der letzten Sitzung erledigt. Nicht erledigte Zeilen ({ $failed_formatted }) stehen unter Aktivität.
       *[other] Die Auto-Korrektur hat { $formatted } Zeilen aus der letzten Sitzung erledigt. Nicht erledigte Zeilen ({ $failed_formatted }) stehen unter Aktivität.
    }

# Status hints under the action row
game-status-switching-to-copy = Übersetzungen werden in die Spielkopie geschrieben…
game-status-switching-to-load-time = Wechsel zur Übersetzung beim Laden…
game-status-live-pending = Die Übersetzungen sind bereits sichtbar; beim nächsten Start werden sie ins Spiel übernommen
game-status-already-in-language = Dieses Spiel ist bereits auf { $language }.

# Notices
game-notice-il2cpp-off = Dieses Spiel wurde mit IL2CPP erstellt. Schalten Sie „Unity-IL2CPP-Spiele“ unter Einstellungen → Spiele ein.
game-notice-translation-in-copy = In den Spielordner kann nicht geschrieben werden, daher liegt die Übersetzungsdatei in der Spielkopie

# Token and cost estimate
game-tokens-estimate = Geschätzte Token · { $input } Eingabe · { $output } Ausgabe
game-tokens-estimate-cost = Geschätzte Token · { $input } Eingabe · { $output } Ausgabe · {"≈"} ${ $cost } USD
game-tokens-estimate-help = Ungefährer Verbrauch für die unübersetzten Zeilen. Kontext, Nachdenken und Wiederholungen können die Rechnung des Dienstes erhöhen.
game-tokens-estimating = Kosten werden geschätzt…

# More menu
game-more-open-copy = Spielkopie öffnen
game-more-open-copy-disabled = Übersetzen oder spielen Sie, um eine Spielkopie anzulegen.
game-more-open-original = Originalordner öffnen
game-more-edit-translations = Übersetzungen bearbeiten…
game-more-rebuild-copy = Spielkopie neu aufbauen…
game-more-clear = Übersetzungen löschen…
game-more-clear-pair = Übersetzungen für { $source } → { $target } löschen…
game-more-choose-source = Wählen Sie zuerst eine Ausgangssprache.
game-more-draw-time = Text beim Anzeigen ändern
game-more-draw-time-subtitle = Kann einige Übersetzungsprobleme beheben
game-more-full-copy = Vollständige Kopie
game-more-full-copy-subtitle = Schreibt Übersetzungen in die kopierten Dateien

# Mode tooltips and disabled reasons
game-mode-draw-time-help = Ein: Im Speicher des Spiels wird nichts übersetzt. Nachrichten, Auswahlen, Namen, Hilfetexte und Kampfzeilen werden beim Erscheinen übersetzt, aus derselben Übersetzungsdatei. Text, den ein Plugin aus Teilen zusammensetzt, kann unübersetzt bleiben; die Auto-Korrektur findet ihn auf dem Bildschirm.{"\u000A"}Aus: wird beim Laden übersetzt (Standard).
game-mode-draw-time-unavailable = Reine Bildschirmübersetzung ist für diese Engine nicht verfügbar.
game-mode-draw-time-in-copy = Wird in einer Spielkopie nicht verwendet.
game-mode-copy-always = Diese Engine wird immer in einer Spielkopie übersetzt.
game-mode-copy-overridden = translation_mode ist in der Einstellungsdatei für alle Spiele festgelegt.

# Confirmation dialogs
game-confirm-cancel = Abbrechen
game-confirm-forget-title = Zeilen vergessen, die die Auto-Korrektur noch erledigen muss?
game-confirm-forget-body = Sie verlassen die Liste der gesehenen Zeilen, und Wartend fällt auf 0. Übersetzungen auf dem Bildschirm bleiben erhalten, und unübersetzter Text, den Sie erneut sehen, wird wieder vorgemerkt.
game-confirm-forget-confirm = Diese Zeilen vergessen
game-confirm-clear-title = Übersetzungen für { $source } → { $target } löschen?
game-confirm-clear-body = Gelöscht werden nur die Übersetzungen dieses Spiels. Die aktuellen Übersetzungen bleiben als Sicherung erhalten.
game-confirm-clear-confirm = Ja, löschen
game-confirm-switch-title = Zur Übersetzung beim Laden wechseln?
game-confirm-switch-changed =
    { $count ->
        [one] { $formatted } Datendatei in der Spielkopie wurde außerhalb von RPGT geändert: { $files }.
       *[other] { $formatted } Datendateien in der Spielkopie wurden außerhalb von RPGT geändert: { $files }.
    }
game-confirm-switch-changed-more =
    { $count ->
        [one] { $formatted } Datendatei in der Spielkopie wurde außerhalb von RPGT geändert: { $files } und { $more } weitere.
       *[other] { $formatted } Datendateien in der Spielkopie wurden außerhalb von RPGT geändert: { $files } und { $more } weitere.
    }
game-confirm-switch-backup = Beim Wechsel werden die Originaldateien wiederhergestellt. Ihre Änderungen werden in der Spielkopie unter { $dir }/ gesichert. Übersetzungen und Spielstände bleiben erhalten.
game-confirm-switch-confirm = Wechseln
game-confirm-rebuild-title = Spielkopie neu aufbauen?
game-confirm-rebuild-body = Ersetzt beschädigte Dateien durch die Originaldateien
game-confirm-rebuild-replace-saves = Auch Spielstände ersetzen
game-confirm-rebuild-confirm = Neu aufbauen

# Progress card
game-progress-speed = { $speed } Zeilen/min
game-progress-translating = Wird übersetzt
game-progress-translating-eta = Wird übersetzt · { $eta }
game-progress-translating-switching = Wird übersetzt · Wechsel zu { $model }…
game-progress-translating-stage = Wird übersetzt · { $stage }
game-progress-paused-switch = Pausiert: { $model } konnte nicht übersetzen ({ $error }). Wählen Sie unter Übersetzer ein anderes Modell, um fortzufahren, oder drücken Sie Stopp.
game-progress-autofix = Auto-Korrektur
game-progress-autofix-eta = Auto-Korrektur · { $eta }
game-progress-autofix-stopped = Auto-Korrektur gestoppt
game-progress-percent-translated = { $percent } % übersetzt

# Untranslated lines report card
game-untranslated-heading =
    { $count ->
        [one] Übersetzt, aber { $formatted } Zeile ist noch unübersetzt
       *[other] Übersetzt, aber { $formatted } Zeilen sind noch unübersetzt
    }
game-untranslated-more = und { $formatted } weitere
game-untranslated-translator-settings = Übersetzer-Einstellungen
game-untranslated-open-editor = Editor öffnen
game-untranslated-editor-open = Der Editor ist bereits geöffnet.

# Error and boot report banners
game-banner-details = Details
game-banner-retry = Wiederholen
game-boot-warnings = Spielwarnungen
game-boot-errors =
    { $count ->
        [one] Das Spiel hat beim Spielen { $formatted } Fehler gemeldet.
       *[other] Das Spiel hat beim Spielen { $formatted } Fehler gemeldet.
    }
game-error-autofix = Die Auto-Korrektur konnte einen Stapel nicht abschließen.
game-error-translate = Die Übersetzung konnte nicht abgeschlossen werden.
game-error-launch = Das Spiel konnte nicht gestartet werden.
game-error-launch-reason = Das Spiel konnte nicht gestartet werden: { $reason }.
game-error-rebuild = Die Spielkopie konnte nicht neu aufgebaut werden.
game-error-scan = Das Spiel konnte nicht durchsucht werden.
game-error-clear-cache = Die Übersetzungen konnten nicht gelöscht werden.
game-error-probe = Der Server war nicht erreichbar.
game-error-download = Das Modell konnte nicht heruntergeladen werden.
game-error-add-model = Die Modelldatei konnte nicht hinzugefügt werden.
game-error-switch = Die Spielkopie konnte nicht umgestellt werden.
game-error-source-unsure = Die Ausgangssprache konnte nicht erkannt werden. Wählen Sie sie oben aus und versuchen Sie es erneut.
game-error-read-pair = Die für dieses Sprachpaar übersetzten Spiele konnten nicht gelesen werden. { $error }
game-error-read-autofix = Die restlichen Zeilen der Auto-Korrektur konnten nicht gelesen werden: { $error }
game-error-read-coverage = Die Warteschlange für unübersetzten Text konnte nicht gelesen werden: { $error }
game-error-save-autofix = Auto-Korrektur konnte nicht gespeichert werden. { $error }
game-error-library-panicked = Der Thread zum Aktualisieren der Bibliothek ist abgestürzt
game-error-worker-panicked = Der Arbeitsthread ist abgestürzt; das Protokoll zeigt, wie weit er kam
game-error-read-boot-log = Das Fehlerprotokoll des Spiels konnte nicht gelesen werden: { $error }

# Job labels (status bar)
game-job-scan = Wird durchsucht
game-job-translate = Wird übersetzt
game-job-autofix = Auto-Korrektur
game-job-inject = Übersetzungen werden angewendet
game-job-rebuild = Spielkopie wird neu aufgebaut
game-job-launch = Wird gestartet
game-job-clear-cache = Cache wird geleert
game-job-probe = Server wird geprüft
game-job-download = Modell wird heruntergeladen
game-job-add-model = Modelldatei wird geprüft
game-job-switch = Übersetzungsart des Spiels wird umgestellt

# Disabled-control wait reasons
game-wait-autofix-io = Warten Sie, bis die Auto-Korrektur ihre Zeilen gespeichert oder geladen hat.
game-wait-close-game = Schließen Sie zuerst das Spiel.
game-wait-start-translation = Starten Sie zuerst eine Übersetzung.
game-wait-autofix-other-game = Die Auto-Korrektur arbeitet gerade an einem anderen Spiel.
game-wait-editor = Warten Sie, bis der Editor fertig ist.
game-wait-play-for-copy = Spielen Sie einmal, um zuerst eine Spielkopie anzulegen.
game-wait-stop-autofix = Stoppen Sie zuerst die Auto-Korrektur.
game-wait-game-not-running = Das Spiel läuft nicht.
game-wait-close-before-start = Schließen Sie das Spiel, bevor Sie es erneut starten.
game-wait-game-start = Warten Sie, bis das Spiel gestartet ist.
game-wait-different-target = Wählen Sie eine andere Zielsprache zum Übersetzen.
game-wait-download-model = Laden Sie zuerst { $model } im Tab Übersetzer herunter.
game-wait-choose-translator = Wählen Sie zuerst im Tab Übersetzer einen Übersetzer.
game-wait-close-for-inject = Schließen Sie das Spiel, um das Anwenden der Übersetzungen abzuschließen.
game-wait-updating = Warten Sie, bis die Spielkopie aktualisiert ist.
game-wait-autofix-finishing = Warten Sie, bis die Auto-Korrektur die gesehenen Zeilen erledigt hat, oder drücken Sie Stopp.
game-wait-current-op = Warten Sie, bis der aktuelle Vorgang abgeschlossen ist.
game-wait-close-waiting-inject = Schließen Sie das Spiel, das auf das Anwenden der Übersetzungen wartet.
game-wait-translate = Warten Sie, bis die Übersetzung fertig ist, oder drücken Sie auf der Spielseite Stopp.
game-wait-switching = Warten Sie, bis die Spielkopie umgestellt ist.
game-wait-download = Warten Sie, bis der Download fertig ist, oder drücken Sie Abbrechen.
