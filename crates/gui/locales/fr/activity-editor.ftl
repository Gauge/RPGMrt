# RPGT interface strings — fr: activity-editor.
# Key naming: page-area-thing.

# Activity drawer — header
activity-header-title = Activité
activity-header-close-tooltip = Fermer Activité
activity-header-copy = Copier ▾
activity-header-copy-filtered = Vue filtrée actuelle
activity-header-copy-all = Tous les événements
activity-header-copy-filtered-wait = Attendez la fin du chargement des filtres de session.
activity-header-save = Enregistrer dans un fichier
activity-header-saving = Enregistrement…
activity-header-save-wait = Attendez la fin de l'enregistrement en cours.
activity-header-jump-to-latest = Aller au plus récent
activity-header-unavailable-no-session = Ouvrez d'abord une session d'Activité.

# Activity drawer — save notices
activity-save-saved-to = Enregistré dans { $path }
activity-save-failed = Impossible d'enregistrer l'Activité : { $error }
activity-save-worker-exited = Le processus d'enregistrement s'est arrêté.

# Activity drawer — filters
activity-filter-all = Tout  { $count }
activity-filter-translations = Traductions  { $count }
activity-filter-ai-requests = Requêtes IA  { $count }
activity-filter-gameplay = Partie  { $count }
activity-filter-problems = Problèmes  { $count }
activity-filter-app = Appli  { $count }
activity-filter-game-all = Tous
activity-filter-game-selected-all = Jeu : tous
activity-filter-game-selected = Jeu : { $game }
activity-filter-search-hint = ⌕ Rechercher dans le journal

# Activity drawer — list states and notices
activity-empty-no-activity = Aucune activité pour l'instant.
activity-empty-no-matches = Aucun événement ne correspond à ces filtres.
activity-dropped-earlier =
    { $count ->
        [one] { $formatted } événement plus ancien est sorti du journal de la session
       *[other] { $formatted } événements plus anciens sont sortis du journal de la session
    }

# Activity drawer — rows
activity-tag-note = NOTE
activity-tag-translated = TRADUIT
activity-tag-ai = IA
activity-tag-gameplay = PARTIE
activity-tag-problem = PROBLÈME
activity-tag-app = APPLI
activity-row-working-copy = Copie du jeu : { $path }
activity-row-copy = Copier la ligne
activity-result-quality-edited = Retouche qualité · ✓
activity-result-improved = ✓ Améliorée · { $reason }
activity-result-fixed-on-retry = corrigée à la nouvelle tentative · ✓
activity-result-kept-unchanged = conservée telle quelle ({ $reason }) · ✓
activity-result-partial = partielle (du texte en langue source subsiste)
activity-result-refused = le service a refusé cette ligne · nouvelle tentative en attente
activity-result-failed = échec ({ $reason })

# Activity drawer — session history
activity-history-this-session = Cette session
activity-history-finding = Recherche des sessions enregistrées…
activity-history-loading = Chargement de l'Activité enregistrée…
activity-history-wait-load = Attendez le chargement de la session enregistrée.
activity-history-choose-openable = Choisissez une session qui peut être ouverte.
activity-history-worker-stopped = Le processus d'Activité s'est arrêté de façon inattendue.
activity-history-list-failed = Impossible de lister l'Activité enregistrée : { $error }
activity-history-open-failed = Impossible d'ouvrir l'Activité enregistrée : { $error }
activity-history-session-unavailable = La session d'Activité n'est pas disponible.
activity-history-warning-both = Activité enregistrée ignorée : version non prise en charge ou enregistrements endommagés.
activity-history-warning-version = Activité enregistrée ignorée : version non prise en charge.
activity-history-warning-damaged = Enregistrements endommagés ignorés dans l'Activité enregistrée.
activity-history-session-unclean = { $date } · arrêt inattendu
activity-history-session-games-unclean = { $date } · { $games } · arrêt inattendu

# Translation editor — header and loading
editor-header-back = Retour
editor-header-title = Éditeur de traductions
editor-loading = Chargement des lignes extraites…
editor-worker-stopped = Le processus de l'éditeur s'est arrêté de façon inattendue.
editor-error-invalid-game-path = Chemin du jeu non valide
editor-error-cannot-scan = Ce jeu ne peut pas être analysé.

# Translation editor — filters and search
editor-search-hint = Rechercher dans l'original ou la traduction
editor-filter-all = Toutes  { $count }
editor-filter-failed = En échec  { $count }
editor-filter-partly = Partielles  { $count }
editor-filter-unreviewed = Non relues  { $count }
editor-filter-reviewed = Relues  { $count }

# Translation editor — table columns, rows, and footer
editor-column-where = OÙ
editor-column-original = ORIGINAL
editor-column-translation = TRADUCTION
editor-row-failed = En échec
editor-row-no-answer = Pas encore de traduction
editor-footer-filtering = Filtrage…
editor-footer-saving = Enregistrement…
editor-footer-search-matches =
    { $total ->
        [one] Correspondances : { $matched } sur { $total_formatted } ligne
       *[other] Correspondances : { $matched } sur { $total_formatted } lignes
    }
editor-footer-showing =
    { $total ->
        [one] { $shown } ligne affichée sur { $total_formatted }
       *[other] { $shown } lignes affichées sur { $total_formatted }
    }

# Translation editor — location labels
editor-place-map = Carte { $id }
editor-place-map-named = Carte { $id } · { $name }
editor-place-troop = Troupe { $id }
editor-place-common-event = Événement commun { $id }
editor-place-plugins = Plugins
editor-place-menus-and-terms = Menus et termes
editor-place-database = Base de données
editor-detail-event-page = Événement { $event } · page { $page }
editor-detail-event-page-speaker = Événement { $event } · page { $page } · { $speaker }
editor-detail-command = Commande { $number }
editor-detail-command-speaker = Commande { $number } · { $speaker }
editor-field-word = mot { $index }
editor-field-comment-tag = balise de commentaire { $name }

# Translation editor — detail pane
editor-detail-no-matches = Aucune ligne ne correspond aux filtres.
editor-detail-original = ORIGINAL
editor-detail-translation = TRADUCTION
editor-detail-translation-source-none = Source de la traduction : —
editor-detail-translation-source-model = Source de la traduction : { $model }
editor-detail-translation-source-translated = Source de la traduction : Traduite
editor-detail-translation-source-improved = Source de la traduction : Améliorée
editor-detail-translation-source-manual = Source de la traduction : Manuelle
editor-detail-translation-source-imported = Source de la traduction : Importée
editor-action-save = Enregistrer
editor-action-improve = Améliorer
editor-detail-improving = Amélioration avec { $name }…

# Translation editor — disabled tooltips and validation errors
editor-disabled-saving = Attendez l'enregistrement de la modification en cours.
editor-disabled-improving = Attendez la fin d'Améliorer.
editor-disabled-no-changes = Aucune modification non enregistrée.
editor-disabled-editor-busy = Attendez que l'éditeur ait terminé.
editor-save-empty = Saisissez d'abord une traduction.
editor-save-codes-mismatch = Les codes doivent correspondre à l'original.
editor-save-codes-mismatch-before-save = Les codes doivent correspondre à l'original pour que cette modification puisse être enregistrée.
editor-improve-missing-line = Améliorer n'a pas renvoyé cette ligne
editor-improve-line-changed = Cette ligne a changé. Rouvrez l'éditeur pour voir sa traduction actuelle.

# Translation editor — code chips and draft input
editor-draft-hint = Saisissez une traduction ou appuyez sur Améliorer
editor-chip-tooltip = Cliquez pour sélectionner, puis cliquez dans le texte pour déplacer. Suppr retire le code entier.
editor-chip-remove = Retirer le code
editor-chip-insert = Insérer un code ▾

# Translation editor — discard confirmation modal
editor-discard-title = Abandonner les modifications non enregistrées ?
editor-discard-body = Vos modifications de cette ligne ne sont pas encore enregistrées.
editor-discard-continue = Continuer à modifier
editor-discard-confirm = Abandonner les modifications
