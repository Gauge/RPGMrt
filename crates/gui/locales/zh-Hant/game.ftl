# Game page, job status, and shared disabled-reason strings — English.
# Key naming: page-area-thing.

# Empty state
game-empty-heading = 選擇一個遊戲

# Primary and menu actions
game-action-play = {"▶"} 開始遊戲
game-action-close-game = {"■"} 關閉遊戲
game-action-translate = 翻譯
game-action-stop = 停止
game-action-continue = 繼續
game-action-configure = 設定
game-action-translate-again = 全部重新翻譯
game-action-clear-queued = 清除排隊的行

# Action tooltips
game-action-close-game-help = 關閉遊戲並儲存這次工作階段的翻譯。
game-action-stop-help = 在目前批次完成後停止，已完成的行會保留。
game-action-stop-preparing-help = 停止準備，下次開始遊戲時會從頭開始。
game-action-continue-help = 翻譯自動修復剩下的行。遊玩時會優先處理這些行。
game-action-clear-queued-help = 清除自動修復中排隊的行。
game-action-translate-again-help = 重新翻譯每一行。你編輯過的行會保留。

# Launch button progress
game-launch-starting = 正在啟動…
game-launch-preparing = 正在準備…
game-launch-copying = 正在複製…
game-launch-copying-percent = 正在複製… { $percent }%

# Auto fix toggle and hints
game-autofix-toggle = 自動修復
game-autofix-toggle-help = 遊玩時翻譯你看到的未翻譯文字，以及該地圖或選單的其餘部分，並即時替換為譯文。
game-autofix-unsupported = 此引擎不支援監看遊戲
game-autofix-hardware-reason = 這台電腦無法同時執行遊戲和翻譯模型，因此自動修復預設為關閉。你看到的未翻譯文字會排入佇列，等待下次翻譯。
game-autofix-finished =
    { $count ->
       *[other] 自動修復已完成上次工作階段的 { $formatted } 行。
    }
game-autofix-finished-with-failed =
    { $count ->
       *[other] 自動修復已完成上次工作階段的 { $formatted } 行。無法完成的 { $failed_formatted } 行已列在活動中。
    }

# Status hints under the action row
game-status-switching-to-copy = 正在將翻譯寫入遊戲副本…
game-status-switching-to-load-time = 正在切換為載入時翻譯…
game-status-live-pending = 翻譯已即時生效，下次啟動遊戲時會寫入遊戲
game-status-already-in-language = 這個遊戲已經是{ $language }。

# Notices
game-notice-il2cpp-off = 這個遊戲以 IL2CPP 建置。請在 設定 → 遊戲 中開啟「Unity IL2CPP 遊戲」。
game-notice-translation-in-copy = 無法寫入遊戲資料夾，因此翻譯檔案保存在遊戲副本中

# Token and cost estimate
game-tokens-estimate = 預估 token · 輸入 { $input } · 輸出 { $output }
game-tokens-estimate-cost = 預估 token · 輸入 { $input } · 輸出 { $output } · {"≈"} ${ $cost } USD
game-tokens-estimate-help = 未翻譯行的大約用量。上下文、推理和重試可能會增加服務費用。
game-tokens-estimating = 正在估算費用…

# More menu
game-more-open-copy = 開啟遊戲副本
game-more-open-copy-disabled = 翻譯或開始遊戲後會建立遊戲副本。
game-more-open-original = 開啟原始資料夾
game-more-edit-translations = 編輯翻譯…
game-more-rebuild-copy = 重建遊戲副本…
game-more-clear = 清除翻譯…
game-more-clear-pair = 清除 { $source } → { $target } 的翻譯…
game-more-choose-source = 請先選擇來源語言。
game-more-draw-time = 顯示時替換文字
game-more-draw-time-subtitle = 可以解決部分翻譯相關問題
game-more-full-copy = 完整副本
game-more-full-copy-subtitle = 將翻譯寫入複製的檔案

# Mode tooltips and disabled reasons
game-mode-draw-time-help = 開啟：不翻譯遊戲記憶體中的任何內容。訊息、選項、名稱、說明文字和戰鬥文字會在顯示時，使用同一個翻譯檔案進行翻譯。外掛程式拼接產生的文字可能維持未翻譯，自動修復會在畫面上找到它。{"\u000A"}關閉：在載入時翻譯（預設）。
game-mode-draw-time-unavailable = 此引擎不支援僅畫面翻譯。
game-mode-draw-time-in-copy = 遊戲副本中不使用。
game-mode-copy-always = 此引擎一律在遊戲副本中翻譯。
game-mode-copy-overridden = 設定檔已為所有遊戲指定 translation_mode。

# Confirmation dialogs
game-confirm-cancel = 取消
game-confirm-forget-title = 清除自動修復尚未處理的行？
game-confirm-forget-body = 這些行會移出已顯示清單，排隊數歸零。已顯示在畫面上的譯文會保留；再次看到的未翻譯文字會重新排入佇列。
game-confirm-forget-confirm = 清除這些行
game-confirm-clear-title = 清除 { $source } → { $target } 的翻譯？
game-confirm-clear-body = 只會清除這個遊戲的翻譯。目前的翻譯會保留為備份。
game-confirm-clear-confirm = 是，清除
game-confirm-switch-title = 切換為載入時翻譯？
game-confirm-switch-changed =
    { $count ->
       *[other] 遊戲副本中有 { $formatted } 個資料檔案在 RPGT 之外遭到修改：{ $files }。
    }
game-confirm-switch-changed-more =
    { $count ->
       *[other] 遊戲副本中有 { $formatted } 個資料檔案在 RPGT 之外遭到修改：{ $files } 以及另外 { $more } 個。
    }
game-confirm-switch-backup = 切換會還原原始檔案。你的修改會備份在遊戲副本的 { $dir }/ 中。翻譯和存檔會保留。
game-confirm-switch-confirm = 切換
game-confirm-rebuild-title = 重建遊戲副本？
game-confirm-rebuild-body = 以原始檔案取代損毀的檔案
game-confirm-rebuild-replace-saves = 一併取代存檔
game-confirm-rebuild-confirm = 重建

# Progress card
game-progress-speed = { $speed } 行/分
game-progress-translating = 翻譯中
game-progress-translating-eta = 翻譯中 · { $eta }
game-progress-translating-switching = 翻譯中 · 正在切換到 { $model }…
game-progress-translating-stage = 翻譯中 · { $stage }
game-progress-paused-switch = 已暫停：{ $model } 無法翻譯（{ $error }）。請在翻譯引擎中選擇其他模型以繼續，或按停止。
game-progress-autofix = 自動修復
game-progress-autofix-eta = 自動修復 · { $eta }
game-progress-autofix-stopped = 自動修復已停止
game-progress-percent-translated = 已翻譯 { $percent }%

# Untranslated lines report card
game-untranslated-heading =
    { $count ->
       *[other] 翻譯已完成，仍有 { $formatted } 行未翻譯
    }
game-untranslated-more = 還有 { $formatted } 行
game-untranslated-translator-settings = 翻譯引擎設定
game-untranslated-open-editor = 開啟編輯器
game-untranslated-editor-open = 編輯器已開啟。

# Error and boot report banners
game-banner-details = 詳細資料
game-banner-retry = 重試
game-boot-warnings = 遊戲警告
game-boot-errors =
    { $count ->
       *[other] 遊戲在遊玩期間回報了 { $formatted } 個錯誤。
    }
game-error-autofix = 自動修復無法完成一個批次。
game-error-translate = 翻譯無法完成。
game-error-launch = 遊戲無法啟動。
game-error-launch-reason = 遊戲無法啟動：{ $reason }。
game-error-rebuild = 無法重建遊戲副本。
game-error-scan = 無法掃描遊戲。
game-error-clear-cache = 無法清除翻譯。
game-error-probe = 無法連線到伺服器。
game-error-download = 無法下載模型。
game-error-add-model = 無法新增模型檔案。
game-error-switch = 無法切換遊戲副本。
game-error-source-unsure = 無法偵測來源語言。請在上方選擇後重試。
game-error-read-pair = 無法讀取此語言對已翻譯的遊戲。{ $error }
game-error-read-autofix = 無法讀取自動修復剩下的行：{ $error }
game-error-read-coverage = 無法讀取未翻譯文字佇列：{ $error }
game-error-save-autofix = 無法儲存自動修復。{ $error }
game-error-library-panicked = 遊戲庫重新整理執行緒異常終止
game-error-worker-panicked = 工作執行緒異常終止，記錄中寫明了進行到哪一步
game-error-read-boot-log = 無法讀取遊戲錯誤記錄：{ $error }

# Job labels (status bar)
game-job-scan = 掃描中
game-job-translate = 翻譯中
game-job-autofix = 自動修復
game-job-inject = 正在套用翻譯
game-job-rebuild = 正在重建遊戲副本
game-job-launch = 正在啟動
game-job-clear-cache = 正在清除快取
game-job-probe = 正在檢查伺服器
game-job-download = 正在下載模型
game-job-add-model = 正在檢查模型檔案
game-job-switch = 正在切換遊戲的翻譯方式

# Disabled-control wait reasons
game-wait-autofix-io = 請等待自動修復完成儲存或載入。
game-wait-close-game = 請先關閉遊戲。
game-wait-start-translation = 請先開始翻譯。
game-wait-autofix-other-game = 自動修復正在處理另一個遊戲。
game-wait-editor = 請等待編輯器完成。
game-wait-play-for-copy = 請先開始一次遊戲以建立遊戲副本。
game-wait-stop-autofix = 請先停止自動修復。
game-wait-game-not-running = 遊戲未在執行。
game-wait-close-before-start = 請先關閉遊戲再重新啟動。
game-wait-game-start = 請等待遊戲啟動。
game-wait-different-target = 請選擇其他目標語言進行翻譯。
game-wait-download-model = 請先在翻譯引擎分頁下載 { $model }。
game-wait-choose-translator = 請先在翻譯引擎分頁選擇翻譯引擎。
game-wait-close-for-inject = 關閉遊戲以完成套用翻譯。
game-wait-updating = 請等待遊戲副本更新完成。
game-wait-autofix-finishing = 請等待自動修復處理完已顯示的行，或按停止。
game-wait-current-op = 請等待目前的操作完成。
game-wait-close-waiting-inject = 請關閉正在等待套用翻譯的遊戲。
game-wait-translate = 請等待翻譯完成，或在遊戲頁面按停止。
game-wait-switching = 請等待遊戲副本切換完成。
game-wait-download = 請等待下載完成，或按取消。
