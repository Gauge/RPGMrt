# RPGT interface strings — de: translator, own models, settings.
# Key naming: page-area-thing.

# Shared translator / settings actions and status
translator-common-cancel = Abbrechen
translator-common-use = Verwenden
translator-common-in-use = ✓ in Verwendung
translator-common-test = Testen
translator-common-remove = Entfernen
translator-common-file-error = Dateifehler
translator-common-remove-failed = Modell konnte nicht entfernt werden: { $error }

# File sizes (decimal MB/GB used in Translator)
translator-size-mb = { $value } MB
translator-size-gb = { $value } GB

# Pair ratings
translator-rating-good = Gut
translator-rating-ok = Mittel
translator-rating-poor = Schwach
translator-rating-other-pair = Anderes Paar
translator-rating-unrated = Unbewertet
translator-rating-synthetic-detail = Synthetisch { $detail }
translator-rating-human-detail = Menschliche Referenz { $detail }

# Language pair picker and restrictions
translator-pair-label = Sprachpaar
translator-pair-choose-source = Wählen Sie zuerst eine Ausgangssprache.
translator-pair-only = Übersetzt nur { $pairs }
translator-pair-refusal-generic = Dieses Modell übersetzt nicht { $source } → { $target }. Wählen Sie auf der Seite Übersetzer ein anderes Modell.
translator-pair-refusal-only = Dieses Modell übersetzt nur { $pairs }, nicht { $source } → { $target }. Wählen Sie auf der Seite Übersetzer ein anderes Modell.
translator-pair-test-closed = Die Ansicht des Paartests wurde geschlossen

# Translation hardware (shared by Translator and Settings)
translator-hardware-device = Übersetzungsgerät
translator-hardware-automatic-recommended = Automatisch (empfohlen)
translator-hardware-cpu-only = Nur CPU
translator-hardware-translating-on = Übersetzt auf { $device }
translator-hardware-selected-device = Gewähltes Gerät · { $device }
translator-hardware-detecting = Hardware dieses PCs wird erkannt…
translator-hardware-gpu-unavailable = Die gewählte GPU ist nicht verfügbar. Automatisch wird verwendet.
translator-hardware-no-model-fits = Kein Katalogmodell passt auf { $gpu }. Modelle, die in den Arbeitsspeicher passen, nutzen die CPU.

# Translator page heading, tabs, and in-use strip
translator-heading = Übersetzer
translator-source-self-host = Selbst gehostet
translator-source-local = Lokal
translator-source-external = Extern
translator-tab-self-host = Selbst gehostet   { $catalogue }
translator-tab-self-host-own = Selbst gehostet   { $catalogue } + { $own }
translator-tab-local = Lokal   { $count }
translator-tab-external = Extern   { $count }
translator-location-this-pc = Dieser PC
translator-summary-place = { $name } · { $source } · { $place }
translator-summary-speed = { $name } · zuletzt { $speed } Zeilen/min
translator-summary-place-speed = { $name } · { $source } · { $place } · zuletzt { $speed } Zeilen/min
translator-in-use-label = IN VERWENDUNG
translator-in-use-choose-first = Wählen Sie zuerst einen Übersetzer.
translator-in-use-last-speed = zuletzt { $speed } Zeilen/min
translator-status-setup = Übersetzer einrichten
translator-status-cant-run = Läuft nicht auf diesem PC
translator-status-download-needed = Download nötig
translator-status-ready = Bereit
translator-status-selected = Ausgewählt
translator-status-downloading = wird heruntergeladen

# Translator table column headers
translator-col-model = MODELL
translator-col-rating = BEWERTUNG
translator-col-size = GRÖSSE
translator-col-speed = TEMPO
translator-col-quality = QUALITÄT
translator-col-service = DIENST
translator-col-thinking = NACHDENKEN
translator-col-pair-test = PAARTEST
translator-col-connection = VERBINDUNG
translator-col-address = ADRESSE
translator-col-privacy = DATENSCHUTZ

# Self Host catalogue badges, speed, quality, downloads, and fit
translator-badge-fastest-cpu = am schnellsten auf CPU
translator-badge-best-pair = am besten für dieses Paar
translator-speed-measured = { $speed }/min
translator-speed-estimated = ~{ $speed }/min
translator-speed-low-vram = Wenig freier GPU-Speicher. Schließen Sie GPU-intensive Apps. Das Modell kann langsam laufen oder nicht starten.
translator-speed-no-benchmark = Kein Geschwindigkeitstest für dieses Modell
translator-quality-tooltip = Kombinierter Qualitätswert aus dem unabhängigen Bewertungstest
translator-fit-wont-fit-try-gpu = { $reason } Wählen Sie unter Übersetzungsgerät Automatisch oder eine GPU.
translator-fit-wont-fit-smaller = { $reason } Wählen Sie ein kleineres Modell.
translator-download-stage = Modell wird heruntergeladen
translator-download-heading = { $model } wird heruntergeladen
translator-download-progress = { $done } von { $total }
translator-model-download = Herunterladen
translator-model-resume = Fortsetzen
translator-model-choose = Modell wählen
translator-error-read-speeds = Die Modellgeschwindigkeiten dieses PCs konnten nicht gelesen werden: { $error }
translator-error-save-thinking = Nachdenken konnte nicht gespeichert werden. { $error }

# Local AI services tab
translator-local-check-again = { $icon } Erneut prüfen
translator-local-checking-reason = Warten Sie, bis die Prüfung der lokalen Dienste abgeschlossen ist.
translator-local-checking = Dienste auf diesem PC werden geprüft…
translator-local-running = läuft
translator-local-not-running = läuft nicht
translator-local-no-models = Keine Modelle aufgeführt
translator-local-start-service = Starten Sie { $service }, um seine Modelle zu sehen
translator-local-load-model-reason = Laden Sie in diesem Dienst ein Modell und prüfen Sie dann erneut.
translator-local-use-menu = Verwenden ▾
translator-local-test-menu = Testen ▾

# External connections tab and form
translator-external-add-button = ＋ Verbindung hinzufügen
translator-external-scan-button = Netzwerk durchsuchen
translator-external-scan-busy = Warten Sie, bis die Suche fertig ist, oder drücken Sie Abbrechen.
translator-external-empty = Keine gespeicherten Verbindungen
translator-external-online = online
translator-external-copy-address = Adresse kopieren
translator-external-edit-connection = Verbindung bearbeiten
translator-external-add-connection = Verbindung hinzufügen
translator-external-no-address-reason = Fügen Sie eine Verbindung mit einer Serveradresse hinzu.
translator-external-test-no-model = Legen Sie zuerst ein Modell für diese Verbindung fest.
translator-external-test-no-address = Legen Sie zuerst eine Serveradresse fest.
translator-external-test-tooltip = Übersetzt synthetische Zeilen für das gewählte Paar
translator-external-form-subtitle = Jeder OpenAI-kompatible Server
translator-external-field-name = Name
translator-external-field-name-hint = z. B. Mein Server
translator-external-field-address = Adresse
translator-external-field-address-hint = https://api.example.com oder http://192.168.1.50:8080
translator-external-field-api-key = API-Schlüssel
translator-external-field-optional = optional
translator-external-field-model = Modell
translator-external-field-price = USD pro Million Token
translator-external-form-no-address = Geben Sie zuerst eine Serveradresse ein.
translator-external-form-no-name = Geben Sie einen Namen für die Verbindung ein.
translator-external-form-listing-busy = Warten Sie, bis die aktuelle Modellliste abgerufen ist.
translator-external-form-listing = Modelle werden aufgelistet…
translator-external-form-list-models = Modelle auflisten
translator-external-form-save = Testen und speichern
translator-external-error-price = Geben Sie einen endlichen, nicht negativen Preis pro Million Token ein.

# Network scan card
translator-scan-scanning = Ihr Netzwerk wird durchsucht…
translator-scan-cancelling = Netzwerksuche wird abgebrochen…
translator-scan-stopping-reason = Die Suche wird beendet. Starten Sie eine neue Suche, um sie abzubrechen.
translator-scan-progress = { $done } von { $total } Adressen und Ports
translator-scan-results-heading = In Ihrem Netzwerk gefundene Dienste
translator-scan-results-empty = Kein KI-Dienst hat geantwortet.

# Privacy badges
translator-privacy-network = Ihr Netzwerk
translator-privacy-internet = Internet

# Thinking levels
translator-thinking-off = Aus
translator-thinking-on = Ein
translator-thinking-minimal = Minimal
translator-thinking-low = Niedrig
translator-thinking-medium = Mittel
translator-thinking-high = Hoch
translator-thinking-xhigh = Sehr hoch
translator-thinking-max = Maximal

# Licence overlay and notice
translator-licence-heading = Lizenzvereinbarung
translator-licence-accept = Akzeptieren und herunterladen
translator-licence-label = Lizenz: { $id }
translator-licence-label-terms = Lizenz: { $id } · { $terms }
translator-licence-terms-link = Lizenzbedingungen

# Own models (Self Host → Your models)
translator-own-heading = Ihre Modelle
translator-own-add-button = ＋ GGUF-Datei hinzufügen
translator-own-add-hint = Pfad zu einer .gguf-Datei, z. B. ~/Models/my-model.Q4_K_M.gguf
translator-own-add-empty-reason = Geben Sie zuerst den Pfad zu einer .gguf-Datei ein.
translator-own-busy-checking = Warten Sie, bis die aktuelle Prüfung abgeschlossen ist.
translator-own-busy-dialog = Schließen Sie zuerst den offenen Dateidialog ab.
translator-own-busy-operation = Warten Sie, bis der aktuelle Vorgang abgeschlossen ist.
translator-own-test-generic = Mit einem Sprachpaar testen
translator-own-test-pair = Mit { $pair } testen
translator-own-test-no-pair = Wählen Sie zuerst oben ein Sprachpaar.
translator-own-test-wont-fit = Dieser PC kann dieses Modell nicht ausführen.
translator-own-details-button = Details
translator-own-remove-button = Aus der Liste entfernen
translator-own-remove-tooltip = Die Datei selbst bleibt auf dem Datenträger.
translator-own-file-missing = Datei fehlt oder wurde geändert
translator-own-file-missing-tooltip = Die Datei wurde nach dem Hinzufügen verschoben, gelöscht oder geändert. Fügen Sie sie erneut hinzu.
translator-own-pair-stats = { $rating } · { $speed }/min
translator-own-step-reading = GGUF-Metadaten werden gelesen…
translator-own-step-hashing = SHA-256 wird berechnet · { $done } von { $total }
translator-own-step-loading = Wird auf { $device } geladen… bis zu 90 Sekunden
translator-own-step-loading-cpu = Die GPU konnte es nicht laden. Versuch mit der CPU…
translator-own-recognition-tested = von RPGT getestet
translator-own-recognition-based-on = basiert auf { $model }, diese Datei ist ungetestet
translator-own-recognition-untested = nicht von RPGT getestet
translator-own-recognition-tested-detail = Diese Datei ist identisch mit { $model } aus dem Katalog. RPGT verwendet die getesteten Einstellungen, das Prompt-Profil und die Bewertungen dieses Modells.
translator-own-recognition-based-on-detail = Als andere Datei von { $model } erkannt (andere Quantisierung oder anderer Upload). RPGT verwendet die getesteten Einstellungen dieses Modells und berechnet den Speicher aus dieser Datei, aber genau diese Datei wurde nicht gemessen. Testen Sie sie mit Ihrem Sprachpaar, bevor Sie sich darauf verlassen.
translator-own-recognition-untested-detail = RPGT hat dieses Modell nicht gemessen. Es wird ein allgemeines Prompt-Profil verwendet (JSON-Antworten, nur Glossar, Nachdenken aus). Testen Sie es mit Ihrem Sprachpaar, bevor Sie sich darauf verlassen.
translator-own-detail-file = Datei
translator-own-detail-architecture = Architektur
translator-own-detail-architecture-value = { $arch } · { $params } Mrd. Parameter · { $size }
translator-own-detail-tokenizer = Tokenizer
translator-own-detail-tokenizer-missing = in der Datei nicht beschrieben
translator-own-detail-tokenizer-value =
    { $count ->
        [one] { $model } · { $tokens } Token
       *[other] { $model } · { $tokens } Token
    }
translator-own-detail-chat-template = Chat-Vorlage
translator-own-detail-template-file-template = aus der Datei · Nachdenken-Schalter: enable_thinking (RPGT schaltet Nachdenken aus)
translator-own-detail-template-file-tags = aus der Datei · Nachdenken-Schalter: Reasoning-Tags (RPGT setzt ein Budget von null)
translator-own-detail-template-file-none = aus der Datei · Nachdenken-Schalter: keiner gefunden
translator-own-detail-template-none-template = keine in der Datei · Nachdenken-Schalter: enable_thinking (RPGT schaltet Nachdenken aus)
translator-own-detail-template-none-tags = keine in der Datei · Nachdenken-Schalter: Reasoning-Tags (RPGT setzt ein Budget von null)
translator-own-detail-template-none-none = keine in der Datei · Nachdenken-Schalter: keiner gefunden
translator-own-detail-loaded-on = Geladen auf
translator-own-detail-loaded-on-fallback = { $device } (die GPU konnte es nicht laden: { $reason })
translator-own-detail-prompt-profile = Prompt-Profil
translator-own-detail-sha256 = SHA-256

# Settings page
settings-heading = Einstellungen
settings-autosave-note = ✓ Änderungen werden automatisch gespeichert
settings-translation-language = Sprache
settings-translation-text-fitting = Textanpassung
settings-translation-min-font = Kleinste Schriftgröße
settings-translation-min-font-tooltip = Die kleinste Schrift, auf die RPGT Text beim Anpassen verkleinern darf. Standard: 8 Pixel.
settings-unit-px = px
settings-unit-hz = { $rate } Hz
settings-games-folders = Spieleordner
settings-games-remove-folder-tooltip = Diesen Ordner aus der Bibliothek entfernen
settings-games-folder-checking = Warten Sie, bis RPGT den Ordner geprüft hat.
settings-games-folder-dialog-open = Schließen Sie zuerst den offenen Ordnerdialog ab.
settings-games-add-folder-picker = ＋ Ordner hinzufügen…
settings-games-add-folder = ＋ Ordner hinzufügen
settings-games-folder-hint = Pfad zu einem Spieleordner
settings-games-auto-fix = Auto-Korrektur für neue Spiele
settings-games-full-copy = Vollständige Kopie für neue Spiele
settings-games-unity-il2cpp = Unity-IL2CPP-Spiele
settings-playing-no-proton = Proton ist nicht installiert. Installieren Sie Steam mit Proton oder GE-Proton, um Windows-Spiele zu spielen.
settings-playing-proton-not-installed = Nicht installiert
settings-playing-proton-newest = Neueste installierte
settings-playing-no-gamescope = Gamescope ist nicht installiert
settings-playing-display-unavailable = Bildschirmgröße unbekannt. Alle Vorgaben werden angezeigt.
settings-playing-gamescope-missing-tooltip = Gamescope ist nicht installiert. Installieren Sie es, um Spiele in Gamescope auszuführen.
settings-playing-gamescope-linux-only = Gamescope ist unter Linux verfügbar.
settings-playing-gamescope-off = Schalten Sie Gamescope ein, um dies zu nutzen.
settings-playing-gamescope-fullscreen = Spiele im Vollbild starten
settings-playing-gamescope-resolution = Auflösung
settings-playing-gamescope-framerate = Bildrate
settings-playing-gamescope-save-failed = Gamescope-Auflösung konnte nicht gespeichert werden. { $error }
settings-playing-no-game-gpu = Es konnte keine GPU erkannt werden. Schließen Sie eine GPU an und starten Sie RPGT neu.
settings-playing-windows-gpu-reason = RPGT kann die GPU für native Windows-Spiele nicht wählen. Wählen Sie in den Windows-Grafikeinstellungen eine GPU für das Spiel.
settings-playing-detecting-gpus = Warten Sie, bis RPGT die GPUs dieses PCs erkannt hat.
settings-playing-gpu-automatic = Automatisch
settings-playing-game-gpu = GPU für die Spielanzeige
settings-playing-game-gpu-note = Automatisch nutzt während der Übersetzung die Desktop-GPU oder die integrierte Grafik.
settings-playing-game-gpu-tooltip = Automatisch nutzt die Desktop-GPU. MV- und MZ-Spiele können die integrierte Grafik nutzen, wenn eine Übersetzung auf einer dedizierten GPU wenig freien GPU-Speicher übrig lässt.
settings-activity-keep = Aktivität zwischen Sitzungen behalten
settings-activity-deleting-reason = Warten Sie, bis die gespeicherte Aktivität gelöscht ist.
settings-activity-no-session-reason = Öffnen Sie zuerst eine Aktivitätssitzung.
settings-activity-delete-button = Gespeicherte Aktivität löschen
settings-activity-deleted = Gespeicherte Aktivität gelöscht.
settings-activity-delete-failed = Gespeicherte Aktivität konnte nicht gelöscht werden. { $error }
settings-activity-delete-heading = Gespeicherte Aktivität löschen?
settings-activity-delete-body = Dadurch werden frühere Aktivitätssitzungen entfernt
settings-storage-data = RPGT-Daten
settings-storage-open = Öffnen
settings-storage-size-unavailable = Größe nicht verfügbar ({ $error })
settings-storage-measuring = Größe wird ermittelt…
settings-size-b = { $value } B
settings-size-kib = { $value } KiB
settings-size-mib = { $value } MiB
settings-size-gib = { $value } GiB
settings-size-tib = { $value } TiB
settings-size-pib = { $value } PiB
settings-advanced-monitoring = Aktive Übersetzungsüberwachung
settings-advanced-request-logging = Anfrageprotokoll
settings-advanced-on = Ein
settings-advanced-request-logging-tooltip = Text von Anfragen und Antworten lokal aufzeichnen
settings-error-save-failed = { $key } konnte nicht gespeichert werden. { $error }
settings-error-open-failed = { $path } konnte nicht geöffnet werden. { $error }
settings-error-number-range = Geben Sie eine ganze Zahl von { $min } bis { $max } ein.
settings-error-invalid-endpoint = Geben Sie eine gültige HTTP- oder HTTPS-Adresse ohne Zugangsdaten oder Abfrage ein.
settings-error-folder-missing = Geben Sie den Pfad zu einem vorhandenen Ordner mit Spielen ein.
settings-error-folder-duplicate = Dieser Ordner ist bereits in der Bibliothek.

# Keychain warnings
translator-keychain-session-only = Der Schlüsselbund des Systems ist nicht verfügbar. Der API-Schlüssel wird nur für diese Sitzung behalten.
translator-keychain-read-failed = Der API-Schlüssel konnte nicht aus dem Schlüsselbund des Systems gelesen werden. Geben Sie ihn unter Übersetzer erneut ein.
translator-keychain-deferred-migration = Kein Schlüsselbund des Systems verfügbar, daher bleibt der API-Schlüssel wie bisher in config.json. Er wird in den Schlüsselbund verschoben, sobald einer verfügbar ist.

# Licence notices and catalogue licence copy
translator-licence-notice = Lizenz: { $id }
translator-licence-notice-terms = Lizenz: { $id } · { $terms }
translator-licence-notice-url = Lizenz: { $id } · { $url }
translator-licence-notice-terms-url = Lizenz: { $id } · { $terms } · { $url }
translator-licence-terms-plamo = Kostenlos für private und nichtkommerzielle Nutzung; kommerzielle Nutzung erfordert vorher eine Registrierung bei Preferred Networks und ab 1 Milliarde JPY Jahresumsatz eine eigene Lizenz
translator-licence-terms-cc-by-4 = Nennen Sie beim Weitergeben des Modells die Autoren des ursprünglichen quickmt-ja-en-Modells (huggingface.co/quickmt/quickmt-ja-en) und Yokii2 für das Fine-Tuning quickmt-ja-en-v2 (huggingface.co/Yokii2/quickmt-ja-en-v2).
translator-licence-reason-apache-weights = Die ursprünglichen Gewichte und dieses GGUF stehen unter Apache-2.0, das lokale Nutzung und Weitergabe gemäß Lizenz- und Hinweisbedingungen erlaubt.
translator-licence-reason-apache-both = Sowohl die ursprünglichen Gewichte als auch das festgelegte GGUF nennen Apache-2.0.
translator-licence-reason-plamo = Eigene Lizenz von Preferred Networks für die ursprünglichen Gewichte und dieses offizielle GGUF; lokale Nutzung ist kostenlos, für kommerzielle Nutzung gelten Bedingungen.
translator-licence-reason-cc-by-4 = Laut Modellkarte steht dieses Community-Fine-Tuning unter CC BY 4.0.

# Benchmark detail tooltips
translator-benchmark-summary = chrF2 { $chrf } · { $accepted }/{ $strings } akzeptiert · { $complete }/{ $strings } vollständig · { $codes_intact }/{ $code_checks } Codes intakt in der ersten Antwort · { $lpm } Zeilen/min
translator-benchmark-reference-complete = { $summary } · { $reference }/{ $strings } laut Referenz vollständig
translator-benchmark-calibrated-complete = { $summary } · { $percent } % vollständig (kalibriert)
translator-benchmark-below = Unter { $rating } · { $misses }
translator-benchmark-metric-chrf2 = chrF2 { $value } < { $minimum }
translator-benchmark-metric-acceptance = Akzeptanz (%) { $value } < { $minimum }
translator-benchmark-metric-completeness = Vollständigkeit (%) { $value } < { $minimum }

# User model errors
translator-own-error-missing = { $path } fehlt. Fügen Sie die Datei unter Übersetzer → Selbst gehostet → Ihre Modelle erneut hinzu.
translator-own-error-changed = { $path } wurde nach dem Hinzufügen geändert. Fügen Sie die Datei erneut hinzu, damit RPGT sie prüfen kann.
translator-own-error-not-found = Kein hinzugefügtes Modell hat die ID { $id }
translator-own-error-removed = Das hinzugefügte Modell { $id } wurde aus „Ihre Modelle“ entfernt. Wählen Sie einen anderen Übersetzer.
translator-own-error-not-a-file = { $path } ist keine Datei
translator-own-error-context-too-small =
    { $count ->
        [one] Dieses Modell hat einen Kontext von { $context } Token. RPGT braucht mindestens { $minimum }.
       *[other] Dieses Modell hat einen Kontext von { $context } Token. RPGT braucht mindestens { $minimum }.
    }
translator-own-error-cancelled = Das Hinzufügen des Modells wurde abgebrochen
