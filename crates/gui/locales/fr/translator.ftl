# RPGT interface strings — fr: translator, own models, settings.
# Key naming: page-area-thing.

# Shared translator / settings actions and status
translator-common-cancel = Annuler
translator-common-use = Utiliser
translator-common-in-use = ✓ utilisé
translator-common-test = Tester
translator-common-remove = Retirer
translator-common-file-error = Erreur de fichier
translator-common-remove-failed = Impossible de retirer le modèle : { $error }

# File sizes (decimal MB/GB used in Translator)
translator-size-mb = { $value } Mo
translator-size-gb = { $value } Go

# Pair ratings
translator-rating-good = Bonne
translator-rating-ok = Correcte
translator-rating-poor = Faible
translator-rating-other-pair = Autre paire
translator-rating-unrated = Non évalué
translator-rating-synthetic-detail = Synthétique { $detail }
translator-rating-human-detail = Référence humaine { $detail }

# Language pair picker and restrictions
translator-pair-label = Paire de langues
translator-pair-choose-source = Choisissez d'abord une langue source.
translator-pair-only = Traduit uniquement { $pairs }
translator-pair-refusal-generic = Ce modèle ne traduit pas { $source } → { $target }. Choisissez un autre modèle sur la page Traducteur.
translator-pair-refusal-only = Ce modèle traduit uniquement { $pairs }, pas { $source } → { $target }. Choisissez un autre modèle sur la page Traducteur.
translator-pair-test-closed = La vue du test de la paire a été fermée

# Translation hardware (shared by Translator and Settings)
translator-hardware-device = Appareil de traduction
translator-hardware-automatic-recommended = Automatique (recommandé)
translator-hardware-cpu-only = CPU uniquement
translator-hardware-translating-on = Traduction sur { $device }
translator-hardware-selected-device = Appareil choisi · { $device }
translator-hardware-detecting = Détection du matériel de ce PC…
translator-hardware-gpu-unavailable = Le GPU choisi n'est pas disponible. Automatique est utilisé.
translator-hardware-no-model-fits = Aucun modèle du catalogue ne tient sur { $gpu }. Les modèles qui tiennent en mémoire système utiliseront le CPU.

# Translator page heading, tabs, and in-use strip
translator-heading = Traducteur
translator-source-self-host = Auto-hébergé
translator-source-local = Local
translator-source-external = Externe
translator-tab-self-host = Auto-hébergé   { $catalogue }
translator-tab-self-host-own = Auto-hébergé   { $catalogue } + { $own }
translator-tab-local = Local   { $count }
translator-tab-external = Externe   { $count }
translator-location-this-pc = Ce PC
translator-summary-place = { $name } · { $source } · { $place }
translator-summary-speed = { $name } · { $speed } lignes/min la dernière fois
translator-summary-place-speed = { $name } · { $source } · { $place } · { $speed } lignes/min la dernière fois
translator-in-use-label = UTILISÉ
translator-in-use-choose-first = Choisissez d'abord un traducteur.
translator-in-use-last-speed = { $speed } lignes/min la dernière fois
translator-status-setup = Configurez un traducteur
translator-status-cant-run = Ne fonctionne pas sur ce PC
translator-status-download-needed = Téléchargement nécessaire
translator-status-ready = Prêt
translator-status-selected = Sélectionné
translator-status-downloading = téléchargement

# Translator table column headers
translator-col-model = MODÈLE
translator-col-rating = ÉVALUATION
translator-col-size = TAILLE
translator-col-speed = VITESSE
translator-col-quality = QUALITÉ
translator-col-service = SERVICE
translator-col-thinking = RÉFLEXION
translator-col-pair-test = TEST DE LA PAIRE
translator-col-connection = CONNEXION
translator-col-address = ADRESSE
translator-col-privacy = CONFIDENTIALITÉ

# Self Host catalogue badges, speed, quality, downloads, and fit
translator-badge-fastest-cpu = le plus rapide sur CPU
translator-badge-best-pair = le meilleur pour cette paire
translator-speed-measured = { $speed }/min
translator-speed-estimated = ~{ $speed }/min
translator-speed-low-vram = Peu de mémoire GPU libre. Fermez les applications qui sollicitent le GPU. Le modèle risque d'être lent ou de ne pas démarrer.
translator-speed-no-benchmark = Aucun test de vitesse pour ce modèle
translator-quality-tooltip = Score de qualité combiné issu du test d’évaluation indépendant
translator-fit-wont-fit-try-gpu = { $reason } Choisissez Automatique ou un GPU dans Appareil de traduction.
translator-fit-wont-fit-smaller = { $reason } Choisissez un modèle plus petit.
translator-download-stage = Téléchargement du modèle
translator-download-heading = Téléchargement de { $model }
translator-download-progress = { $done } sur { $total }
translator-model-download = Télécharger
translator-model-resume = Reprendre
translator-model-choose = Choisir un modèle
translator-error-read-speeds = Impossible de lire les vitesses des modèles sur ce PC : { $error }
translator-error-save-thinking = Impossible d'enregistrer Réflexion. { $error }

# Local AI services tab
translator-local-check-again = { $icon } Vérifier à nouveau
translator-local-checking-reason = Attendez la fin de la vérification des services locaux.
translator-local-checking = Vérification des services sur ce PC…
translator-local-running = en cours
translator-local-not-running = arrêté
translator-local-no-models = Aucun modèle listé
translator-local-start-service = Lancez { $service } pour voir ses modèles
translator-local-load-model-reason = Chargez un modèle dans ce service, puis vérifiez à nouveau.
translator-local-use-menu = Utiliser ▾
translator-local-test-menu = Tester ▾

# External connections tab and form
translator-external-add-button = ＋ Ajouter une connexion
translator-external-scan-button = Analyser le réseau
translator-external-scan-busy = Attendez la fin de l'analyse ou appuyez sur Annuler.
translator-external-empty = Aucune connexion enregistrée
translator-external-online = en ligne
translator-external-copy-address = Copier l'adresse
translator-external-edit-connection = Modifier la connexion
translator-external-add-connection = Ajouter une connexion
translator-external-no-address-reason = Ajoutez une connexion avec l'adresse d'un serveur.
translator-external-test-no-model = Indiquez d'abord un modèle pour cette connexion.
translator-external-test-no-address = Indiquez d'abord l'adresse du serveur.
translator-external-test-tooltip = Traduit des phrases synthétiques pour la paire choisie
translator-external-form-subtitle = Tout serveur compatible OpenAI
translator-external-field-name = Nom
translator-external-field-name-hint = p. ex. Mon serveur
translator-external-field-address = Adresse
translator-external-field-address-hint = https://api.example.com ou http://192.168.1.50:8080
translator-external-field-api-key = Clé API
translator-external-field-optional = facultatif
translator-external-field-model = Modèle
translator-external-field-price = USD par million de jetons
translator-external-form-no-address = Saisissez d'abord l'adresse du serveur.
translator-external-form-no-name = Saisissez un nom pour la connexion.
translator-external-form-listing-busy = Attendez la fin de la récupération des modèles.
translator-external-form-listing = Récupération des modèles…
translator-external-form-list-models = Lister les modèles
translator-external-form-save = Tester et enregistrer
translator-external-error-price = Saisissez un prix par million de jetons fini et positif ou nul.

# Network scan card
translator-scan-scanning = Analyse de votre réseau…
translator-scan-cancelling = Annulation de l'analyse du réseau…
translator-scan-stopping-reason = L'analyse s'arrête. Lancez une autre analyse pour l'annuler.
translator-scan-progress = { $done } adresses et ports sur { $total }
translator-scan-results-heading = Services trouvés sur votre réseau
translator-scan-results-empty = Aucun service d'IA n'a répondu.

# Privacy badges
translator-privacy-network = votre réseau
translator-privacy-internet = Internet

# Thinking levels
translator-thinking-off = Désactivée
translator-thinking-on = Activée
translator-thinking-minimal = Minimale
translator-thinking-low = Faible
translator-thinking-medium = Moyenne
translator-thinking-high = Élevée
translator-thinking-xhigh = Très élevée
translator-thinking-max = Maximale

# Licence overlay and notice
translator-licence-heading = Contrat de licence
translator-licence-accept = Accepter et télécharger
translator-licence-label = Licence : { $id }
translator-licence-label-terms = Licence : { $id } · { $terms }
translator-licence-terms-link = Conditions de la licence

# Own models (Self Host → Your models)
translator-own-heading = Vos modèles
translator-own-add-button = ＋ Ajouter un fichier GGUF
translator-own-add-hint = Chemin d'un fichier .gguf, p. ex. ~/Models/my-model.Q4_K_M.gguf
translator-own-add-empty-reason = Saisissez d'abord le chemin d'un fichier .gguf.
translator-own-busy-checking = Attendez la fin de la vérification en cours.
translator-own-busy-dialog = Terminez ou fermez d'abord la fenêtre de fichier ouverte.
translator-own-busy-operation = Attendez la fin de l'opération en cours.
translator-own-test-generic = Tester sur une paire de langues
translator-own-test-pair = Tester sur { $pair }
translator-own-test-no-pair = Choisissez d'abord une paire de langues ci-dessus.
translator-own-test-wont-fit = Ce PC ne peut pas exécuter ce modèle.
translator-own-details-button = Détails
translator-own-remove-button = Retirer de la liste
translator-own-remove-tooltip = Le fichier lui-même reste sur le disque.
translator-own-file-missing = fichier absent ou modifié
translator-own-file-missing-tooltip = Le fichier a été déplacé, supprimé ou modifié après son ajout. Ajoutez-le à nouveau.
translator-own-pair-stats = { $rating } · { $speed }/min
translator-own-step-reading = Lecture des métadonnées GGUF…
translator-own-step-hashing = Calcul du SHA-256 · { $done } sur { $total }
translator-own-step-loading = Chargement sur { $device }… jusqu'à 90 secondes
translator-own-step-loading-cpu = Le GPU n'a pas pu le charger. Essai sur le CPU…
translator-own-recognition-tested = testé par RPGT
translator-own-recognition-based-on = basé sur { $model }, ce fichier n'a pas été testé
translator-own-recognition-untested = non testé par RPGT
translator-own-recognition-tested-detail = Ce fichier est identique à { $model } du catalogue. RPGT utilise ses réglages testés, son profil de prompt et ses notes.
translator-own-recognition-based-on-detail = Reconnu comme un autre fichier de { $model } (autre quantification ou autre mise en ligne). RPGT utilise les réglages testés de ce modèle et estime la mémoire à partir de ce fichier, mais ce fichier précis n'a pas été mesuré. Testez-le sur votre paire de langues avant de vous y fier.
translator-own-recognition-untested-detail = RPGT n'a pas mesuré ce modèle. Il utilise un profil de prompt générique (réponses JSON, glossaire seul, réflexion désactivée). Testez-le sur votre paire de langues avant de vous y fier.
translator-own-detail-file = Fichier
translator-own-detail-architecture = Architecture
translator-own-detail-architecture-value = { $arch } · { $params } milliards de paramètres · { $size }
translator-own-detail-tokenizer = Tokeniseur
translator-own-detail-tokenizer-missing = non décrit dans le fichier
translator-own-detail-tokenizer-value =
    { $count ->
        [one] { $model } · { $tokens } jeton
       *[other] { $model } · { $tokens } jetons
    }
translator-own-detail-chat-template = Gabarit de chat
translator-own-detail-template-file-template = dans le fichier · interrupteur de réflexion : enable_thinking (RPGT désactive la réflexion)
translator-own-detail-template-file-tags = dans le fichier · interrupteur de réflexion : balises de raisonnement (RPGT fixe un budget nul)
translator-own-detail-template-file-none = dans le fichier · interrupteur de réflexion : aucun trouvé
translator-own-detail-template-none-template = absent du fichier · interrupteur de réflexion : enable_thinking (RPGT désactive la réflexion)
translator-own-detail-template-none-tags = absent du fichier · interrupteur de réflexion : balises de raisonnement (RPGT fixe un budget nul)
translator-own-detail-template-none-none = absent du fichier · interrupteur de réflexion : aucun trouvé
translator-own-detail-loaded-on = Chargé sur
translator-own-detail-loaded-on-fallback = { $device } (le GPU n'a pas pu le charger : { $reason })
translator-own-detail-prompt-profile = Profil de prompt
translator-own-detail-sha256 = SHA-256

# Settings page
settings-heading = Paramètres
settings-autosave-note = ✓ Les modifications sont enregistrées automatiquement
settings-translation-language = Langue
settings-translation-text-fitting = Ajustement du texte
settings-translation-min-font = Taille de police minimale
settings-translation-min-font-tooltip = La plus petite police à laquelle RPGT peut réduire le texte pour l'ajuster. Par défaut : 8 pixels.
settings-unit-px = px
settings-unit-hz = { $rate } Hz
settings-games-folders = Dossiers de jeux
settings-games-remove-folder-tooltip = Retirer ce dossier de la bibliothèque
settings-games-folder-checking = Attendez que RPGT vérifie le dossier.
settings-games-folder-dialog-open = Terminez ou fermez d'abord la fenêtre de dossier ouverte.
settings-games-add-folder-picker = ＋ Ajouter un dossier…
settings-games-add-folder = ＋ Ajouter un dossier
settings-games-folder-hint = Chemin d'un dossier de jeux
settings-games-auto-fix = Correction auto pour les nouveaux jeux
settings-games-full-copy = Copie complète pour les nouveaux jeux
settings-games-unity-il2cpp = Jeux Unity IL2CPP
settings-playing-no-proton = Proton n'est pas installé. Installez Steam avec Proton, ou GE-Proton, pour jouer aux jeux Windows.
settings-playing-proton-not-installed = Non installé
settings-playing-proton-newest = Le plus récent installé
settings-playing-no-gamescope = Gamescope n'est pas installé
settings-playing-display-unavailable = Taille d'écran inconnue. Tous les préréglages sont affichés.
settings-playing-gamescope-missing-tooltip = Gamescope n'est pas installé. Installez-le pour lancer les jeux dans Gamescope.
settings-playing-gamescope-linux-only = Gamescope est disponible sous Linux.
settings-playing-gamescope-off = Activez Gamescope pour utiliser cette option.
settings-playing-gamescope-fullscreen = Lancer les jeux en plein écran
settings-playing-gamescope-resolution = Résolution
settings-playing-gamescope-framerate = Fréquence d'images
settings-playing-gamescope-save-failed = Impossible d'enregistrer la résolution Gamescope. { $error }
settings-playing-no-game-gpu = Aucun GPU identifié. Branchez un GPU et redémarrez RPGT.
settings-playing-windows-gpu-reason = RPGT ne peut pas choisir le GPU des jeux Windows natifs. Choisissez un GPU pour le jeu dans les paramètres graphiques de Windows.
settings-playing-detecting-gpus = Attendez que RPGT détecte les GPU de ce PC.
settings-playing-gpu-automatic = Automatique
settings-playing-game-gpu = GPU d'affichage du jeu
settings-playing-game-gpu-note = Automatique utilise le GPU du bureau ou la puce graphique intégrée pendant la traduction.
settings-playing-game-gpu-tooltip = Automatique utilise le GPU du bureau. Les jeux MV et MZ peuvent utiliser la puce graphique intégrée si une traduction exécutée sur un GPU dédié laisse peu de mémoire GPU libre.
settings-activity-keep = Conserver l'activité entre les sessions
settings-activity-deleting-reason = Attendez la fin de la suppression de l'Activité enregistrée.
settings-activity-no-session-reason = Ouvrez d'abord une session d'Activité.
settings-activity-delete-button = Supprimer l'activité enregistrée
settings-activity-deleted = Activité enregistrée supprimée.
settings-activity-delete-failed = Impossible de supprimer l'Activité enregistrée. { $error }
settings-activity-delete-heading = Supprimer l'activité enregistrée ?
settings-activity-delete-body = Les sessions d'activité précédentes seront supprimées
settings-storage-data = Données de RPGT
settings-storage-open = Ouvrir
settings-storage-size-unavailable = Taille indisponible ({ $error })
settings-storage-measuring = Calcul de la taille…
settings-size-b = { $value } o
settings-size-kib = { $value } Kio
settings-size-mib = { $value } Mio
settings-size-gib = { $value } Gio
settings-size-tib = { $value } Tio
settings-size-pib = { $value } Pio
settings-advanced-monitoring = Surveillance active de la traduction
settings-advanced-request-logging = Journal des requêtes
settings-advanced-on = Activé
settings-advanced-request-logging-tooltip = Enregistre localement le texte des requêtes et des réponses
settings-error-save-failed = Impossible d'enregistrer { $key }. { $error }
settings-error-open-failed = Impossible d'ouvrir { $path }. { $error }
settings-error-number-range = Saisissez un nombre entier de { $min } à { $max }.
settings-error-invalid-endpoint = Saisissez une adresse HTTP ou HTTPS valide, sans identifiants ni requête.
settings-error-folder-missing = Saisissez le chemin d'un dossier existant contenant des jeux.
settings-error-folder-duplicate = Ce dossier est déjà dans la bibliothèque.

# Keychain warnings
translator-keychain-session-only = Le trousseau du système n'est pas disponible. La clé API n'est conservée que pour cette session.
translator-keychain-read-failed = Impossible de lire la clé API dans le trousseau du système. Saisissez-la à nouveau dans Traducteur.
translator-keychain-deferred-migration = Aucun trousseau du système n'est disponible, la clé API reste donc dans config.json comme avant. Elle sera déplacée dans le trousseau dès qu'il y en aura un.

# Licence notices and catalogue licence copy
translator-licence-notice = Licence : { $id }
translator-licence-notice-terms = Licence : { $id } · { $terms }
translator-licence-notice-url = Licence : { $id } · { $url }
translator-licence-notice-terms-url = Licence : { $id } · { $terms } · { $url }
translator-licence-terms-plamo = Gratuit pour un usage personnel et non commercial ; l'usage commercial nécessite d'abord une inscription auprès de Preferred Networks, et une licence distincte au-delà d'un milliard de JPY de chiffre d'affaires annuel
translator-licence-terms-cc-by-4 = En partageant le modèle, créditez les auteurs du modèle original quickmt ja-en (huggingface.co/quickmt/quickmt-ja-en) et Yokii2 pour l'affinage quickmt-ja-en-v2 (huggingface.co/Yokii2/quickmt-ja-en-v2).
translator-licence-reason-apache-weights = Les poids d'origine et ce GGUF sont sous Apache-2.0, qui autorise l'usage local et la redistribution selon les conditions de la licence et de l'avis.
translator-licence-reason-apache-both = Les poids d'origine et le GGUF épinglé indiquent tous deux Apache-2.0.
translator-licence-reason-plamo = Licence propre à Preferred Networks pour les poids d'origine et ce GGUF officiel ; l'usage local est gratuit, avec des conditions pour l'usage commercial.
translator-licence-reason-cc-by-4 = La fiche du modèle place cet affinage communautaire sous licence CC BY 4.0.

# Benchmark detail tooltips
translator-benchmark-summary = chrF2 { $chrf } · { $accepted }/{ $strings } acceptées · { $complete }/{ $strings } complètes · { $codes_intact }/{ $code_checks } codes intacts à la première réponse · { $lpm } lignes/min
translator-benchmark-reference-complete = { $summary } · { $reference }/{ $strings } complètes selon la référence
translator-benchmark-calibrated-complete = { $summary } · { $percent } % complètes (calibré)
translator-benchmark-below = Sous { $rating } · { $misses }
translator-benchmark-metric-chrf2 = chrF2 { $value } < { $minimum }
translator-benchmark-metric-acceptance = acceptation (%) { $value } < { $minimum }
translator-benchmark-metric-completeness = complétude (%) { $value } < { $minimum }

# User model errors
translator-own-error-missing = { $path } est introuvable. Ajoutez-le à nouveau dans Traducteur → Auto-hébergé → Vos modèles.
translator-own-error-changed = { $path } a changé depuis son ajout. Ajoutez-le à nouveau pour que RPGT puisse le vérifier.
translator-own-error-not-found = Aucun modèle ajouté n'a l'ID { $id }
translator-own-error-removed = Le modèle ajouté { $id } a été retiré de Vos modèles. Choisissez un autre traducteur.
translator-own-error-not-a-file = { $path } n'est pas un fichier
translator-own-error-context-too-small =
    { $count ->
        [one] Ce modèle a un contexte de { $context } jeton. RPGT en demande au moins { $minimum }.
       *[other] Ce modèle a un contexte de { $context } jetons. RPGT en demande au moins { $minimum }.
    }
translator-own-error-cancelled = L'ajout du modèle a été annulé
