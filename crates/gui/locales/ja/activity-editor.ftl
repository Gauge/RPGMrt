# RPGT interface strings — ja: activity-editor.
# Key naming: page-area-thing.

# Activity drawer — header
activity-header-title = アクティビティ
activity-header-close-tooltip = アクティビティを閉じる
activity-header-copy = コピー ▾
activity-header-copy-filtered = 現在の絞り込み表示
activity-header-copy-all = すべてのイベント
activity-header-copy-filtered-wait = セッションの絞り込みの読み込みが終わるまでお待ちください。
activity-header-save = ファイルに保存
activity-header-saving = 保存中…
activity-header-save-wait = 現在の保存が終わるまでお待ちください。
activity-header-jump-to-latest = 最新へ移動
activity-header-unavailable-no-session = 先にアクティビティのセッションを開いてください。

# Activity drawer — save notices
activity-save-saved-to = { $path } に保存しました
activity-save-failed = アクティビティを保存できませんでした：{ $error }
activity-save-worker-exited = 保存処理が途中で終了しました。

# Activity drawer — filters
activity-filter-all = すべて  { $count }
activity-filter-translations = 翻訳  { $count }
activity-filter-ai-requests = AI リクエスト  { $count }
activity-filter-gameplay = ゲームプレイ  { $count }
activity-filter-problems = 問題  { $count }
activity-filter-app = アプリ  { $count }
activity-filter-game-all = すべて
activity-filter-game-selected-all = ゲーム：すべて
activity-filter-game-selected = ゲーム：{ $game }
activity-filter-search-hint = ⌕ ログを検索

# Activity drawer — list states and notices
activity-empty-no-activity = まだアクティビティはありません。
activity-empty-no-matches = この条件に一致するイベントはありません。
activity-dropped-earlier =
    { $count ->
       *[other] 以前のイベント { $formatted } 件がセッションのログから外れました
    }

# Activity drawer — rows
activity-tag-note = メモ
activity-tag-translated = 翻訳済み
activity-tag-ai = AI
activity-tag-gameplay = プレイ
activity-tag-problem = 問題
activity-tag-app = アプリ
activity-row-working-copy = ゲームのコピー：{ $path }
activity-row-copy = 行をコピー
activity-result-quality-edited = 品質の修正 · ✓
activity-result-improved = ✓ 改善 · { $reason }
activity-result-fixed-on-retry = 再試行で修正 · ✓
activity-result-kept-unchanged = 変更なしで保持（{ $reason }） · ✓
activity-result-partial = 一部のみ（翻訳元の言語のテキストが残っています）
activity-result-refused = サービスがこの行を拒否しました · 再試行待ち
activity-result-failed = 失敗（{ $reason }）

# Activity drawer — session history
activity-history-this-session = このセッション
activity-history-finding = 保存されたセッションを探しています…
activity-history-loading = 保存されたアクティビティを読み込んでいます…
activity-history-wait-load = 保存されたセッションの読み込みが終わるまでお待ちください。
activity-history-choose-openable = 開けるセッションを選んでください。
activity-history-worker-stopped = アクティビティの処理が予期せず停止しました。
activity-history-list-failed = 保存されたアクティビティを一覧表示できませんでした：{ $error }
activity-history-open-failed = 保存されたアクティビティを開けませんでした：{ $error }
activity-history-session-unavailable = このアクティビティのセッションは利用できません。
activity-history-warning-both = 対応していないバージョンまたは破損した記録を含む保存されたアクティビティをスキップしました。
activity-history-warning-version = 対応していないバージョンの保存されたアクティビティをスキップしました。
activity-history-warning-damaged = 保存されたアクティビティ内の破損した記録をスキップしました。
activity-history-session-unclean = { $date } · 予期せず終了
activity-history-session-games-unclean = { $date } · { $games } · 予期せず終了

# Translation editor — header and loading
editor-header-back = 戻る
editor-header-title = 翻訳エディター
editor-loading = 抽出した行を読み込んでいます…
editor-worker-stopped = エディターの処理が予期せず停止しました。
editor-error-invalid-game-path = ゲームのパスが無効です
editor-error-cannot-scan = このゲームはスキャンできません。

# Translation editor — filters and search
editor-search-hint = 原文または訳文を検索
editor-filter-all = すべて  { $count }
editor-filter-failed = 失敗  { $count }
editor-filter-partly = 一部のみ  { $count }
editor-filter-unreviewed = 未確認  { $count }
editor-filter-reviewed = 確認済み  { $count }

# Translation editor — table columns, rows, and footer
editor-column-where = 場所
editor-column-original = 原文
editor-column-translation = 訳文
editor-row-failed = 失敗
editor-row-no-answer = まだ訳文がありません
editor-footer-filtering = 絞り込み中…
editor-footer-saving = 保存中…
editor-footer-search-matches =
    { $total ->
       *[other] { $total_formatted } 行中 { $matched } 行が一致
    }
editor-footer-showing =
    { $total ->
       *[other] { $total_formatted } 行中 { $shown } 行を表示
    }

# Translation editor — location labels
editor-place-map = マップ { $id }
editor-place-map-named = マップ { $id } · { $name }
editor-place-troop = 敵グループ { $id }
editor-place-common-event = コモンイベント { $id }
editor-place-plugins = プラグイン
editor-place-menus-and-terms = メニューと用語
editor-place-database = データベース
editor-detail-event-page = イベント { $event } · { $page } ページ
editor-detail-event-page-speaker = イベント { $event } · { $page } ページ · { $speaker }
editor-detail-command = コマンド { $number }
editor-detail-command-speaker = コマンド { $number } · { $speaker }
editor-field-word = 単語 { $index }
editor-field-comment-tag = 注釈タグ { $name }

# Translation editor — detail pane
editor-detail-no-matches = 条件に一致する行はありません。
editor-detail-original = 原文
editor-detail-translation = 訳文
editor-detail-translation-source-none = 訳文の出所：—
editor-detail-translation-source-model = 訳文の出所：{ $model }
editor-detail-translation-source-translated = 訳文の出所：翻訳
editor-detail-translation-source-improved = 訳文の出所：改善
editor-detail-translation-source-manual = 訳文の出所：手動
editor-detail-translation-source-imported = 訳文の出所：インポート
editor-action-save = 保存
editor-action-improve = 改善
editor-detail-improving = { $name } で改善中…

# Translation editor — disabled tooltips and validation errors
editor-disabled-saving = 現在の編集が保存されるまでお待ちください。
editor-disabled-improving = 改善が終わるまでお待ちください。
editor-disabled-no-changes = 未保存の変更はありません。
editor-disabled-editor-busy = エディターの処理が終わるまでお待ちください。
editor-save-empty = 先に訳文を入力してください。
editor-save-codes-mismatch = 制御コードを原文と一致させてください。
editor-save-codes-mismatch-before-save = この変更を保存するには、制御コードを原文と一致させてください。
editor-improve-missing-line = 改善でこの行が返されませんでした
editor-improve-line-changed = この行は変更されています。現在の訳文を見るには、エディターを開き直してください。

# Translation editor — code chips and draft input
editor-draft-hint = 訳文を入力するか、「改善」を押してください
editor-chip-tooltip = クリックして選択し、テキスト内をクリックして移動します。Delete キーでコード全体を削除します。
editor-chip-remove = コードを削除
editor-chip-insert = コードを挿入 ▾

# Translation editor — discard confirmation modal
editor-discard-title = 未保存の編集を破棄しますか？
editor-discard-body = この行の変更はまだ保存されていません。
editor-discard-continue = 編集を続ける
editor-discard-confirm = 変更を破棄
