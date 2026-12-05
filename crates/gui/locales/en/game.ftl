# Game page, job status, and shared disabled-reason strings — English.
# Key naming: page-area-thing.

# Empty state
game-empty-heading = Pick a game

# Primary and menu actions
game-action-play = {"▶"} Play
game-action-close-game = {"■"} Close game
game-action-translate = Translate
game-action-stop = Stop
game-action-continue = Continue
game-action-configure = Configure
game-action-translate-again = Translate everything again
game-action-clear-queued = Clear queued lines

# Action tooltips
game-action-close-game-help = Closes the game and saves this session's translations.
game-action-stop-help = Stops after the current batch; completed lines are kept.
game-action-stop-preparing-help = Stops preparing; next Play starts over.
game-action-continue-help = Translates the remaining Auto fix lines. Playing does them first.
game-action-clear-queued-help = Clears queued Auto fix lines.
game-action-translate-again-help = Translates every line again. Lines you edited are kept.

# Launch button progress
game-launch-starting = Starting…
game-launch-preparing = Preparing…
game-launch-copying = Copying…
game-launch-copying-percent = Copying… { $percent }%

# Auto fix toggle and hints
game-autofix-toggle = Auto fix
game-autofix-toggle-help = While you play, translates the untranslated text you see, and the rest of that map or menu, and swaps the answers in live.
game-autofix-unsupported = watching the game is not available for this engine
game-autofix-hardware-reason = This PC can't run the game and the translation model together, so Auto fix starts off. Untranslated text you see is queued for the next Translate.
game-autofix-finished =
    { $count ->
        [one] Auto fix finished { $formatted } line from the last session.
       *[other] Auto fix finished { $formatted } lines from the last session.
    }
game-autofix-finished-with-failed =
    { $count ->
        [one] Auto fix finished { $formatted } line from the last session. Activity lists the { $failed_formatted } it couldn't do.
       *[other] Auto fix finished { $formatted } lines from the last session. Activity lists the { $failed_formatted } it couldn't do.
    }

# Status hints under the action row
game-status-switching-to-copy = Writing translations into the game copy…
game-status-switching-to-load-time = Switching to load-time translation…
game-status-live-pending = Translations are live now; they'll be built into the game the next time it starts
game-status-already-in-language = This game is already in { $language }.

# Notices
game-notice-il2cpp-off = This game is built with IL2CPP. Turn on “Unity IL2CPP games” in Settings → Games.
game-notice-translation-in-copy = The game folder can't be written, so the translation file is kept in the working copy

# Token and cost estimate
game-tokens-estimate = Estimated tokens · { $input } input · { $output } output
game-tokens-estimate-cost = Estimated tokens · { $input } input · { $output } output · {"≈"} ${ $cost } USD
game-tokens-estimate-help = Approximate usage for untranslated lines. Context, reasoning and retries can increase the service's bill.
game-tokens-estimating = Estimating cost…

# More menu
game-more-open-copy = Open working copy
game-more-open-copy-disabled = Translate or play to create a working copy.
game-more-open-original = Open original folder
game-more-edit-translations = Edit translations…
game-more-rebuild-copy = Rebuild working copy…
game-more-clear = Clear translations…
game-more-clear-pair = Clear translations for { $source } → { $target }…
game-more-choose-source = Choose a source language first.
game-more-draw-time = Change text on draw
game-more-draw-time-subtitle = Can fix some translation related problems
game-more-full-copy = Full copy
game-more-full-copy-subtitle = Writes translations into the copied files

# Mode tooltips and disabled reasons
game-mode-draw-time-help = On: nothing in the game's memory is translated. Messages, choices, names, help text and battle lines are translated as they appear, from the same translation file. Text a plugin builds from pieces may stay untranslated; Auto fix catches it on screen.{"\u000A"}Off: translated as it loads (the default).
game-mode-draw-time-unavailable = Screen-only translation is unavailable for this engine.
game-mode-draw-time-in-copy = Not used in a game copy.
game-mode-copy-always = This engine is always translated in a game copy.
game-mode-copy-overridden = translation_mode is set in the settings file for every game.

# Confirmation dialogs
game-confirm-cancel = Cancel
game-confirm-forget-title = Forget the lines Auto fix still has to do?
game-confirm-forget-body = They leave the seen list and Queued goes to 0. Answers already on screen are kept, and untranslated text you see again is queued again.
game-confirm-forget-confirm = Forget these lines
game-confirm-clear-title = Clear translations for { $source } → { $target }?
game-confirm-clear-body = This clears translations for this game only. The current translations are kept as a backup.
game-confirm-clear-confirm = Yes, clear it
game-confirm-switch-title = Switch to load-time translation?
game-confirm-switch-changed =
    { $count ->
        [one] { $formatted } data file in the working copy was changed outside RPGT: { $files }.
       *[other] { $formatted } data files in the working copy were changed outside RPGT: { $files }.
    }
game-confirm-switch-changed-more =
    { $count ->
        [one] { $formatted } data file in the working copy was changed outside RPGT: { $files } and { $more } more.
       *[other] { $formatted } data files in the working copy were changed outside RPGT: { $files } and { $more } more.
    }
game-confirm-switch-backup = Switching puts the original files back. Your changes are backed up in the working copy under { $dir }/. Translations and saves are kept.
game-confirm-switch-confirm = Switch
game-confirm-rebuild-title = Rebuild working copy?
game-confirm-rebuild-body = Replaces corrupted files with the source files
game-confirm-rebuild-replace-saves = Replace save files
game-confirm-rebuild-confirm = Rebuild

# Progress card
game-progress-speed = { $speed } lines/min
game-progress-translating = Translating
game-progress-translating-eta = Translating · { $eta }
game-progress-translating-switching = Translating · Switching to { $model }…
game-progress-translating-stage = Translating · { $stage }
game-progress-paused-switch = Paused: { $model } could not translate ({ $error }). Choose another model in Translator to continue, or press Stop.
game-progress-autofix = Auto fix
game-progress-autofix-eta = Auto fix · { $eta }
game-progress-autofix-stopped = Auto fix stopped
game-progress-percent-translated = { $percent }% translated

# Untranslated lines report card
game-untranslated-heading =
    { $count ->
        [one] Translated, { $formatted } line is still untranslated
       *[other] Translated, { $formatted } lines are still untranslated
    }
game-untranslated-more = and { $formatted } more
game-untranslated-translator-settings = Translator settings
game-untranslated-open-editor = Open editor
game-untranslated-editor-open = The editor is already open.

# Error and boot report banners
game-banner-details = Details
game-banner-retry = Retry
game-boot-warnings = Game warnings
game-boot-errors =
    { $count ->
        [one] The game reported { $formatted } error during play.
       *[other] The game reported { $formatted } errors during play.
    }
game-error-autofix = Auto fix could not finish a batch.
game-error-translate = Translation could not finish.
game-error-launch = The game could not start.
game-error-launch-reason = The game could not start: { $reason }.
game-error-rebuild = The working copy could not be rebuilt.
game-error-scan = The game could not be scanned.
game-error-clear-cache = The translations could not be cleared.
game-error-probe = The endpoint could not be reached.
game-error-download = The model could not be downloaded.
game-error-add-model = The model file could not be added.
game-error-switch = The working copy could not be switched.
game-error-source-unsure = Could not detect the source language. Choose it above and try again.
game-error-read-pair = Could not read the games translated for this pair. { $error }
game-error-read-autofix = Could not read the lines Auto fix still has: { $error }
game-error-read-coverage = Could not read the coverage queue: { $error }
game-error-save-autofix = Could not save Auto fix. { $error }
game-error-library-panicked = The library refresh thread panicked
game-error-worker-panicked = the worker thread panicked; the log shows how far it got
game-error-read-boot-log = Could not read the game error log: { $error }

# Job labels (status bar)
game-job-scan = Scanning
game-job-translate = Translating
game-job-autofix = Auto fix
game-job-inject = Applying translations
game-job-rebuild = Rebuilding working copy
game-job-launch = Launching
game-job-clear-cache = Clearing the cache
game-job-probe = Checking the endpoint
game-job-download = Downloading a model
game-job-add-model = Checking a model file
game-job-switch = Switching how the game is translated

# Disabled-control wait reasons
game-wait-autofix-io = Wait for Auto fix to finish saving or loading its lines.
game-wait-close-game = Close the game first.
game-wait-start-translation = Start a translation first.
game-wait-autofix-other-game = Auto fix is working on another game.
game-wait-editor = Wait for the editor to finish.
game-wait-play-for-copy = Play once to make a working copy first.
game-wait-stop-autofix = Stop Auto fix first.
game-wait-game-not-running = The game is not running.
game-wait-close-before-start = Close the game before starting it again.
game-wait-game-start = Wait for the game to start.
game-wait-different-target = Choose a different target language to translate.
game-wait-download-model = Download { $model } first in the Translator tab.
game-wait-choose-translator = Choose a translator in the Translator tab first.
game-wait-close-for-inject = Close the game to finish applying translations.
game-wait-updating = Wait for the working copy to finish updating.
game-wait-autofix-finishing = Wait for Auto fix to finish the seen lines, or press Stop.
game-wait-current-op = Wait for the current operation to finish.
game-wait-close-waiting-inject = Close the game waiting to apply translations.
game-wait-translate = Wait for translation to finish or press Stop on the game page.
game-wait-switching = Wait for the working copy to finish switching.
game-wait-download = Wait for the download to finish or press Cancel.
