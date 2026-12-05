# RPGT interface strings — zh-Hant: activity-editor.
# Key naming: page-area-thing.

# Activity drawer — header
activity-header-title = 活動
activity-header-close-tooltip = 關閉活動
activity-header-copy = 複製 ▾
activity-header-copy-filtered = 目前的篩選檢視
activity-header-copy-all = 所有事件
activity-header-copy-filtered-wait = 請等待工作階段篩選載入完成。
activity-header-save = 儲存為檔案
activity-header-saving = 正在儲存…
activity-header-save-wait = 請等待目前的儲存完成。
activity-header-jump-to-latest = 跳到最新
activity-header-unavailable-no-session = 請先開啟一個活動工作階段。

# Activity drawer — save notices
activity-save-saved-to = 已儲存到 { $path }
activity-save-failed = 無法儲存活動：{ $error }
activity-save-worker-exited = 儲存程序已結束。

# Activity drawer — filters
activity-filter-all = 全部  { $count }
activity-filter-translations = 翻譯  { $count }
activity-filter-ai-requests = AI 請求  { $count }
activity-filter-gameplay = 遊戲過程  { $count }
activity-filter-problems = 問題  { $count }
activity-filter-app = 應用程式  { $count }
activity-filter-game-all = 全部
activity-filter-game-selected-all = 遊戲：全部
activity-filter-game-selected = 遊戲：{ $game }
activity-filter-search-hint = ⌕ 搜尋記錄

# Activity drawer — list states and notices
activity-empty-no-activity = 還沒有活動。
activity-empty-no-matches = 沒有符合這些篩選條件的事件。
activity-dropped-earlier =
    { $count ->
       *[other] { $formatted } 個較早的事件已移出工作階段記錄
    }

# Activity drawer — rows
activity-tag-note = 備註
activity-tag-translated = 已翻譯
activity-tag-ai = AI
activity-tag-gameplay = 遊戲過程
activity-tag-problem = 問題
activity-tag-app = 應用程式
activity-row-working-copy = 遊戲副本：{ $path }
activity-row-copy = 複製此列
activity-result-quality-edited = 品質修改 · ✓
activity-result-improved = ✓ 已改進 · { $reason }
activity-result-fixed-on-retry = 重試後修正 · ✓
activity-result-kept-unchanged = 維持不變（{ $reason }） · ✓
activity-result-partial = 部分翻譯（仍有來源語言文字）
activity-result-refused = 服務拒絕了這一行 · 等待重試
activity-result-failed = 失敗（{ $reason }）

# Activity drawer — session history
activity-history-this-session = 本次工作階段
activity-history-finding = 正在尋找已儲存的工作階段…
activity-history-loading = 正在載入已儲存的活動…
activity-history-wait-load = 請等待已儲存的工作階段載入完成。
activity-history-choose-openable = 請選擇可以開啟的工作階段。
activity-history-worker-stopped = 活動程序意外停止。
activity-history-list-failed = 無法列出已儲存的活動：{ $error }
activity-history-open-failed = 無法開啟已儲存的活動：{ $error }
activity-history-session-unavailable = 無法使用此活動工作階段。
activity-history-warning-both = 已略過版本不受支援或記錄損毀的已儲存活動。
activity-history-warning-version = 已略過版本不受支援的已儲存活動。
activity-history-warning-damaged = 已略過已儲存活動中損毀的記錄。
activity-history-session-unclean = { $date } · 意外結束
activity-history-session-games-unclean = { $date } · { $games } · 意外結束

# Translation editor — header and loading
editor-header-back = 返回
editor-header-title = 翻譯編輯器
editor-loading = 正在載入擷取的行…
editor-worker-stopped = 編輯器程序意外停止。
editor-error-invalid-game-path = 遊戲路徑無效
editor-error-cannot-scan = 無法掃描這個遊戲。

# Translation editor — filters and search
editor-search-hint = 搜尋原文或譯文
editor-filter-all = 全部  { $count }
editor-filter-failed = 失敗  { $count }
editor-filter-partly = 部分  { $count }
editor-filter-unreviewed = 未審閱  { $count }
editor-filter-reviewed = 已審閱  { $count }

# Translation editor — table columns, rows, and footer
editor-column-where = 位置
editor-column-original = 原文
editor-column-translation = 譯文
editor-row-failed = 失敗
editor-row-no-answer = 尚無譯文
editor-footer-filtering = 正在篩選…
editor-footer-saving = 正在儲存…
editor-footer-search-matches =
    { $total ->
       *[other] { $total_formatted } 行中有 { $matched } 行符合
    }
editor-footer-showing =
    { $total ->
       *[other] 顯示 { $total_formatted } 行中的 { $shown } 行
    }

# Translation editor — location labels
editor-place-map = 地圖 { $id }
editor-place-map-named = 地圖 { $id } · { $name }
editor-place-troop = 敵群 { $id }
editor-place-common-event = 公共事件 { $id }
editor-place-plugins = 外掛程式
editor-place-menus-and-terms = 選單和用語
editor-place-database = 資料庫
editor-detail-event-page = 事件 { $event } · 第 { $page } 頁
editor-detail-event-page-speaker = 事件 { $event } · 第 { $page } 頁 · { $speaker }
editor-detail-command = 指令 { $number }
editor-detail-command-speaker = 指令 { $number } · { $speaker }
editor-field-word = 詞語 { $index }
editor-field-comment-tag = 註解標籤 { $name }

# Translation editor — detail pane
editor-detail-no-matches = 沒有符合篩選條件的行。
editor-detail-original = 原文
editor-detail-translation = 譯文
editor-detail-translation-source-none = 譯文來源：—
editor-detail-translation-source-model = 譯文來源：{ $model }
editor-detail-translation-source-translated = 譯文來源：翻譯
editor-detail-translation-source-improved = 譯文來源：改進
editor-detail-translation-source-manual = 譯文來源：手動
editor-detail-translation-source-imported = 譯文來源：匯入
editor-action-save = 儲存
editor-action-improve = 改進
editor-detail-improving = 正在使用 { $name } 改進…

# Translation editor — disabled tooltips and validation errors
editor-disabled-saving = 請等待目前的編輯儲存完成。
editor-disabled-improving = 請等待改進完成。
editor-disabled-no-changes = 沒有未儲存的變更。
editor-disabled-editor-busy = 請等待編輯器完成。
editor-save-empty = 請先輸入譯文。
editor-save-codes-mismatch = 代碼必須與原文一致。
editor-save-codes-mismatch-before-save = 代碼必須與原文一致，才能儲存此變更。
editor-improve-missing-line = 改進沒有傳回這一行
editor-improve-line-changed = 這一行已變更。請重新開啟編輯器查看目前的譯文。

# Translation editor — code chips and draft input
editor-draft-hint = 輸入譯文，或按改進
editor-chip-tooltip = 按一下選取，再到文字中按一下即可移動。按 Delete 會刪除整個代碼。
editor-chip-remove = 刪除代碼
editor-chip-insert = 插入代碼 ▾

# Translation editor — discard confirmation modal
editor-discard-title = 捨棄未儲存的編輯？
editor-discard-body = 你對這一行的變更尚未儲存。
editor-discard-continue = 繼續編輯
editor-discard-confirm = 捨棄變更
