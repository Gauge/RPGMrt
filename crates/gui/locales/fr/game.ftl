# Game page, job status, and shared disabled-reason strings — English.
# Key naming: page-area-thing.

# Empty state
game-empty-heading = Choisissez un jeu

# Primary and menu actions
game-action-play = {"▶"} Jouer
game-action-close-game = {"■"} Fermer le jeu
game-action-translate = Traduire
game-action-stop = Arrêter
game-action-continue = Continuer
game-action-configure = Configurer
game-action-translate-again = Tout retraduire
game-action-clear-queued = Effacer les lignes en attente

# Action tooltips
game-action-close-game-help = Ferme le jeu et enregistre les traductions de cette session.
game-action-stop-help = S'arrête après le lot en cours ; les lignes terminées sont conservées.
game-action-stop-preparing-help = Arrête la préparation ; le prochain lancement repartira de zéro.
game-action-continue-help = Traduit les lignes restantes de Correction auto. Elles passent en premier quand vous jouez.
game-action-clear-queued-help = Efface les lignes en attente de Correction auto.
game-action-translate-again-help = Retraduit toutes les lignes. Les lignes que vous avez modifiées sont conservées.

# Launch button progress
game-launch-starting = Lancement…
game-launch-preparing = Préparation…
game-launch-copying = Copie…
game-launch-copying-percent = Copie… { $percent } %

# Auto fix toggle and hints
game-autofix-toggle = Correction auto
game-autofix-toggle-help = Pendant que vous jouez, traduit le texte non traduit que vous voyez ainsi que le reste de cette carte ou de ce menu, et affiche les traductions en direct.
game-autofix-unsupported = la surveillance du jeu n'est pas disponible pour ce moteur
game-autofix-hardware-reason = Ce PC ne peut pas exécuter le jeu et le modèle de traduction en même temps, Correction auto démarre donc désactivée. Le texte non traduit que vous voyez est mis en attente pour la prochaine traduction.
game-autofix-finished =
    { $count ->
        [one] Correction auto a terminé { $formatted } ligne de la dernière session.
       *[other] Correction auto a terminé { $formatted } lignes de la dernière session.
    }
game-autofix-finished-with-failed =
    { $count ->
        [one] Correction auto a terminé { $formatted } ligne de la dernière session. Celles qu'elle n'a pas pu traiter ({ $failed_formatted }) figurent dans Activité.
       *[other] Correction auto a terminé { $formatted } lignes de la dernière session. Celles qu'elle n'a pas pu traiter ({ $failed_formatted }) figurent dans Activité.
    }

# Status hints under the action row
game-status-switching-to-copy = Écriture des traductions dans la copie du jeu…
game-status-switching-to-load-time = Passage à la traduction au chargement…
game-status-live-pending = Les traductions s'affichent déjà ; elles seront intégrées au jeu à son prochain lancement
game-status-already-in-language = Ce jeu est déjà en { $language }.

# Notices
game-notice-il2cpp-off = Ce jeu est compilé avec IL2CPP. Activez « Jeux Unity IL2CPP » dans Paramètres → Jeux.
game-notice-translation-in-copy = Le dossier du jeu n'est pas modifiable, le fichier de traduction est donc conservé dans la copie du jeu

# Token and cost estimate
game-tokens-estimate = Jetons estimés · { $input } en entrée · { $output } en sortie
game-tokens-estimate-cost = Jetons estimés · { $input } en entrée · { $output } en sortie · {"≈"} ${ $cost } USD
game-tokens-estimate-help = Consommation approximative pour les lignes non traduites. Le contexte, le raisonnement et les nouvelles tentatives peuvent augmenter la facture du service.
game-tokens-estimating = Estimation du coût…

# More menu
game-more-open-copy = Ouvrir la copie du jeu
game-more-open-copy-disabled = Traduisez ou jouez pour créer une copie du jeu.
game-more-open-original = Ouvrir le dossier d'origine
game-more-edit-translations = Modifier les traductions…
game-more-rebuild-copy = Reconstruire la copie du jeu…
game-more-clear = Effacer les traductions…
game-more-clear-pair = Effacer les traductions { $source } → { $target }…
game-more-choose-source = Choisissez d'abord une langue source.
game-more-draw-time = Changer le texte à l'affichage
game-more-draw-time-subtitle = Peut résoudre certains problèmes de traduction
game-more-full-copy = Copie complète
game-more-full-copy-subtitle = Écrit les traductions dans les fichiers copiés

# Mode tooltips and disabled reasons
game-mode-draw-time-help = Activé : rien n'est traduit dans la mémoire du jeu. Les messages, choix, noms, textes d'aide et répliques de combat sont traduits au moment où ils s'affichent, à partir du même fichier de traduction. Le texte qu'un plugin assemble à partir de morceaux peut rester non traduit ; Correction auto le repère à l'écran.{"\u000A"}Désactivé : traduit au chargement (par défaut).
game-mode-draw-time-unavailable = La traduction à l'écran uniquement n'est pas disponible pour ce moteur.
game-mode-draw-time-in-copy = Non utilisé dans une copie du jeu.
game-mode-copy-always = Ce moteur est toujours traduit dans une copie du jeu.
game-mode-copy-overridden = translation_mode est défini dans le fichier de paramètres pour tous les jeux.

# Confirmation dialogs
game-confirm-cancel = Annuler
game-confirm-forget-title = Oublier les lignes que Correction auto doit encore traiter ?
game-confirm-forget-body = Elles quittent la liste des lignes vues et En attente passe à 0. Les traductions déjà à l'écran sont conservées, et le texte non traduit que vous reverrez sera remis en attente.
game-confirm-forget-confirm = Oublier ces lignes
game-confirm-clear-title = Effacer les traductions { $source } → { $target } ?
game-confirm-clear-body = Seules les traductions de ce jeu sont effacées. Les traductions actuelles sont conservées en sauvegarde.
game-confirm-clear-confirm = Oui, effacer
game-confirm-switch-title = Passer à la traduction au chargement ?
game-confirm-switch-changed =
    { $count ->
        [one] { $formatted } fichier de données de la copie du jeu a été modifié hors de RPGT : { $files }.
       *[other] { $formatted } fichiers de données de la copie du jeu ont été modifiés hors de RPGT : { $files }.
    }
game-confirm-switch-changed-more =
    { $count ->
        [one] { $formatted } fichier de données de la copie du jeu a été modifié hors de RPGT : { $files } et { $more } autres.
       *[other] { $formatted } fichiers de données de la copie du jeu ont été modifiés hors de RPGT : { $files } et { $more } autres.
    }
game-confirm-switch-backup = Le changement remet les fichiers d'origine en place. Vos modifications sont sauvegardées dans la copie du jeu, sous { $dir }/. Les traductions et les sauvegardes sont conservées.
game-confirm-switch-confirm = Changer
game-confirm-rebuild-title = Reconstruire la copie du jeu ?
game-confirm-rebuild-body = Remplace les fichiers corrompus par ceux d'origine
game-confirm-rebuild-replace-saves = Remplacer aussi les sauvegardes
game-confirm-rebuild-confirm = Reconstruire

# Progress card
game-progress-speed = { $speed } lignes/min
game-progress-translating = Traduction
game-progress-translating-eta = Traduction · { $eta }
game-progress-translating-switching = Traduction · Passage à { $model }…
game-progress-translating-stage = Traduction · { $stage }
game-progress-paused-switch = En pause : { $model } n'a pas pu traduire ({ $error }). Choisissez un autre modèle dans Traducteur pour continuer, ou appuyez sur Arrêter.
game-progress-autofix = Correction auto
game-progress-autofix-eta = Correction auto · { $eta }
game-progress-autofix-stopped = Correction auto arrêtée
game-progress-percent-translated = { $percent } % traduit

# Untranslated lines report card
game-untranslated-heading =
    { $count ->
        [one] Traduit, mais { $formatted } ligne reste non traduite
       *[other] Traduit, mais { $formatted } lignes restent non traduites
    }
game-untranslated-more = et { $formatted } de plus
game-untranslated-translator-settings = Paramètres du traducteur
game-untranslated-open-editor = Ouvrir l'éditeur
game-untranslated-editor-open = L'éditeur est déjà ouvert.

# Error and boot report banners
game-banner-details = Détails
game-banner-retry = Réessayer
game-boot-warnings = Avertissements du jeu
game-boot-errors =
    { $count ->
        [one] Le jeu a signalé { $formatted } erreur pendant la partie.
       *[other] Le jeu a signalé { $formatted } erreurs pendant la partie.
    }
game-error-autofix = Correction auto n'a pas pu terminer un lot.
game-error-translate = La traduction n'a pas pu se terminer.
game-error-launch = Le jeu n'a pas pu démarrer.
game-error-launch-reason = Le jeu n'a pas pu démarrer : { $reason }.
game-error-rebuild = Impossible de reconstruire la copie du jeu.
game-error-scan = Impossible d'analyser le jeu.
game-error-clear-cache = Impossible d'effacer les traductions.
game-error-probe = Impossible de joindre le serveur.
game-error-download = Impossible de télécharger le modèle.
game-error-add-model = Impossible d'ajouter le fichier du modèle.
game-error-switch = Impossible de changer la copie du jeu.
game-error-source-unsure = Impossible de détecter la langue source. Choisissez-la ci-dessus et réessayez.
game-error-read-pair = Impossible de lire les jeux traduits pour cette paire. { $error }
game-error-read-autofix = Impossible de lire les lignes restantes de Correction auto : { $error }
game-error-read-coverage = Impossible de lire la file du texte non traduit : { $error }
game-error-save-autofix = Impossible d'enregistrer Correction auto. { $error }
game-error-library-panicked = Le thread d'actualisation de la bibliothèque a planté
game-error-worker-panicked = le thread de travail a planté ; le journal montre jusqu'où il est allé
game-error-read-boot-log = Impossible de lire le journal d'erreurs du jeu : { $error }

# Job labels (status bar)
game-job-scan = Analyse
game-job-translate = Traduction
game-job-autofix = Correction auto
game-job-inject = Application des traductions
game-job-rebuild = Reconstruction de la copie du jeu
game-job-launch = Lancement
game-job-clear-cache = Effacement du cache
game-job-probe = Vérification du serveur
game-job-download = Téléchargement d'un modèle
game-job-add-model = Vérification d'un fichier de modèle
game-job-switch = Changement du mode de traduction du jeu

# Disabled-control wait reasons
game-wait-autofix-io = Attendez que Correction auto ait fini d'enregistrer ou de charger ses lignes.
game-wait-close-game = Fermez d'abord le jeu.
game-wait-start-translation = Lancez d'abord une traduction.
game-wait-autofix-other-game = Correction auto travaille sur un autre jeu.
game-wait-editor = Attendez que l'éditeur ait terminé.
game-wait-play-for-copy = Jouez une fois pour créer d'abord une copie du jeu.
game-wait-stop-autofix = Arrêtez d'abord Correction auto.
game-wait-game-not-running = Le jeu n'est pas en cours d'exécution.
game-wait-close-before-start = Fermez le jeu avant de le relancer.
game-wait-game-start = Attendez que le jeu démarre.
game-wait-different-target = Choisissez une autre langue cible pour traduire.
game-wait-download-model = Téléchargez d'abord { $model } dans l'onglet Traducteur.
game-wait-choose-translator = Choisissez d'abord un traducteur dans l'onglet Traducteur.
game-wait-close-for-inject = Fermez le jeu pour terminer l'application des traductions.
game-wait-updating = Attendez la fin de la mise à jour de la copie du jeu.
game-wait-autofix-finishing = Attendez que Correction auto ait fini les lignes vues, ou appuyez sur Arrêter.
game-wait-current-op = Attendez la fin de l'opération en cours.
game-wait-close-waiting-inject = Fermez le jeu qui attend l'application des traductions.
game-wait-translate = Attendez la fin de la traduction ou appuyez sur Arrêter sur la page du jeu.
game-wait-switching = Attendez la fin du changement de la copie du jeu.
game-wait-download = Attendez la fin du téléchargement ou appuyez sur Annuler.
