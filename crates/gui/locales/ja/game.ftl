# Game page, job status, and shared disabled-reason strings — English.
# Key naming: page-area-thing.

# Empty state
game-empty-heading = ゲームを選んでください

# Primary and menu actions
game-action-play = {"▶"} プレイ
game-action-close-game = {"■"} ゲームを閉じる
game-action-translate = 翻訳
game-action-stop = 停止
game-action-continue = 続行
game-action-configure = 設定する
game-action-translate-again = すべて翻訳し直す
game-action-clear-queued = 待機中の行を消去

# Action tooltips
game-action-close-game-help = ゲームを閉じ、このセッションの翻訳を保存します。
game-action-stop-help = 現在のバッチの後で停止します。翻訳が終わった行は保持されます。
game-action-stop-preparing-help = 準備を中止します。次にプレイするときは最初からやり直します。
game-action-continue-help = 自動修正の残りの行を翻訳します。プレイ中はそれらが優先されます。
game-action-clear-queued-help = 自動修正の待機中の行を消去します。
game-action-translate-again-help = すべての行を翻訳し直します。編集した行はそのまま残ります。

# Launch button progress
game-launch-starting = 起動中…
game-launch-preparing = 準備中…
game-launch-copying = コピー中…
game-launch-copying-percent = コピー中… { $percent }%

# Auto fix toggle and hints
game-autofix-toggle = 自動修正
game-autofix-toggle-help = プレイ中に表示された未翻訳のテキストと、そのマップやメニューの残りを翻訳し、その場で訳文に置き換えます。
game-autofix-unsupported = このエンジンではゲームの監視を利用できません
game-autofix-hardware-reason = この PC ではゲームと翻訳モデルを同時に動かせないため、自動修正はオフで始まります。表示された未翻訳のテキストは、次の翻訳のために待機リストに入ります。
game-autofix-finished =
    { $count ->
       *[other] 自動修正が前回のセッションの { $formatted } 行を翻訳しました。
    }
game-autofix-finished-with-failed =
    { $count ->
       *[other] 自動修正が前回のセッションの { $formatted } 行を翻訳しました。翻訳できなかった { $failed_formatted } 行はアクティビティに表示されています。
    }

# Status hints under the action row
game-status-switching-to-copy = ゲームのコピーに翻訳を書き込んでいます…
game-status-switching-to-load-time = 読み込み時の翻訳に切り替えています…
game-status-live-pending = 翻訳はすでに表示に反映されています。次にゲームを起動したときにゲームに組み込まれます。
game-status-already-in-language = このゲームはすでに{ $language }です。

# Notices
game-notice-il2cpp-off = このゲームは IL2CPP でビルドされています。設定 → ゲーム で「Unity IL2CPP のゲーム」をオンにしてください。
game-notice-translation-in-copy = ゲームフォルダーに書き込めないため、翻訳ファイルはゲームのコピーに保存されます

# Token and cost estimate
game-tokens-estimate = 推定トークン数 · 入力 { $input } · 出力 { $output }
game-tokens-estimate-cost = 推定トークン数 · 入力 { $input } · 出力 { $output } · {"≈"} ${ $cost } USD
game-tokens-estimate-help = 未翻訳の行に対するおおよその使用量です。文脈、推論、再試行によってサービスの料金が増えることがあります。
game-tokens-estimating = 費用を見積もっています…

# More menu
game-more-open-copy = ゲームのコピーを開く
game-more-open-copy-disabled = 翻訳またはプレイすると、ゲームのコピーが作成されます。
game-more-open-original = 元のフォルダーを開く
game-more-edit-translations = 翻訳を編集…
game-more-rebuild-copy = ゲームのコピーを作り直す…
game-more-clear = 翻訳を消去…
game-more-clear-pair = { $source } → { $target } の翻訳を消去…
game-more-choose-source = 先に翻訳元の言語を選んでください。
game-more-draw-time = 表示時にテキストを置換
game-more-draw-time-subtitle = 翻訳に関する一部の問題を解決できます
game-more-full-copy = フルコピー
game-more-full-copy-subtitle = コピーしたファイルに翻訳を書き込みます

# Mode tooltips and disabled reasons
game-mode-draw-time-help = オン：ゲームのメモリ内のものは翻訳しません。メッセージ、選択肢、名前、ヘルプ、戦闘中のテキストは、同じ翻訳ファイルを使って表示される時点で翻訳されます。プラグインが部品を組み合わせて作るテキストは未翻訳のまま残ることがありますが、自動修正が画面上で見つけます。{"\u000A"}オフ：読み込む時点で翻訳します（既定）。
game-mode-draw-time-unavailable = このエンジンでは画面のみの翻訳を利用できません。
game-mode-draw-time-in-copy = ゲームのコピーでは使いません。
game-mode-copy-always = このエンジンは常にゲームのコピーで翻訳されます。
game-mode-copy-overridden = 設定ファイルで translation_mode がすべてのゲームに指定されています。

# Confirmation dialogs
game-confirm-cancel = キャンセル
game-confirm-forget-title = 自動修正の残りの行を消去しますか？
game-confirm-forget-body = これらの行は表示済みリストから外れ、待機中は 0 になります。すでに画面に表示されている訳文は残ります。未翻訳のテキストをもう一度見ると、再び待機リストに入ります。
game-confirm-forget-confirm = これらの行を消去
game-confirm-clear-title = { $source } → { $target } の翻訳を消去しますか？
game-confirm-clear-body = このゲームの翻訳だけを消去します。現在の翻訳はバックアップとして保存されます。
game-confirm-clear-confirm = 消去する
game-confirm-switch-title = 読み込み時の翻訳に切り替えますか？
game-confirm-switch-changed =
    { $count ->
       *[other] ゲームのコピー内の { $formatted } 個のデータファイルが RPGT 以外で変更されています：{ $files }。
    }
game-confirm-switch-changed-more =
    { $count ->
       *[other] ゲームのコピー内の { $formatted } 個のデータファイルが RPGT 以外で変更されています：{ $files } ほか { $more } 個。
    }
game-confirm-switch-backup = 切り替えると元のファイルに戻ります。変更内容はゲームのコピー内の { $dir }/ にバックアップされます。翻訳とセーブデータは保持されます。
game-confirm-switch-confirm = 切り替える
game-confirm-rebuild-title = ゲームのコピーを作り直しますか？
game-confirm-rebuild-body = 壊れたファイルを元のファイルで置き換えます
game-confirm-rebuild-replace-saves = セーブデータも置き換える
game-confirm-rebuild-confirm = 作り直す

# Progress card
game-progress-speed = { $speed } 行/分
game-progress-translating = 翻訳中
game-progress-translating-eta = 翻訳中 · { $eta }
game-progress-translating-switching = 翻訳中 · { $model } に切り替えています…
game-progress-translating-stage = 翻訳中 · { $stage }
game-progress-paused-switch = 一時停止：{ $model } で翻訳できませんでした（{ $error }）。続けるには翻訳エンジンで別のモデルを選ぶか、停止を押してください。
game-progress-autofix = 自動修正
game-progress-autofix-eta = 自動修正 · { $eta }
game-progress-autofix-stopped = 自動修正を停止しました
game-progress-percent-translated = { $percent }% 翻訳済み

# Untranslated lines report card
game-untranslated-heading =
    { $count ->
       *[other] 翻訳しましたが、{ $formatted } 行がまだ未翻訳です
    }
game-untranslated-more = ほか { $formatted } 行
game-untranslated-translator-settings = 翻訳エンジンの設定
game-untranslated-open-editor = エディターを開く
game-untranslated-editor-open = エディターはすでに開いています。

# Error and boot report banners
game-banner-details = 詳細
game-banner-retry = 再試行
game-boot-warnings = ゲームの警告
game-boot-errors =
    { $count ->
       *[other] プレイ中にゲームが { $formatted } 件のエラーを報告しました。
    }
game-error-autofix = 自動修正でバッチを完了できませんでした。
game-error-translate = 翻訳を完了できませんでした。
game-error-launch = ゲームを起動できませんでした。
game-error-launch-reason = ゲームを起動できませんでした：{ $reason }。
game-error-rebuild = ゲームのコピーを作り直せませんでした。
game-error-scan = ゲームをスキャンできませんでした。
game-error-clear-cache = 翻訳を消去できませんでした。
game-error-probe = サーバーに接続できませんでした。
game-error-download = モデルをダウンロードできませんでした。
game-error-add-model = モデルファイルを追加できませんでした。
game-error-switch = ゲームのコピーを切り替えられませんでした。
game-error-source-unsure = 翻訳元の言語を判別できませんでした。上で選んでからやり直してください。
game-error-read-pair = この言語ペアで翻訳したゲームを読み込めませんでした。{ $error }
game-error-read-autofix = 自動修正の残りの行を読み込めませんでした：{ $error }
game-error-read-coverage = 未翻訳テキストの待機リストを読み込めませんでした：{ $error }
game-error-save-autofix = 自動修正を保存できませんでした。{ $error }
game-error-library-panicked = ライブラリ更新スレッドが異常終了しました
game-error-worker-panicked = 作業スレッドが異常終了しました。どこまで進んだかはログで確認できます。
game-error-read-boot-log = ゲームのエラーログを読み込めませんでした：{ $error }

# Job labels (status bar)
game-job-scan = スキャン中
game-job-translate = 翻訳中
game-job-autofix = 自動修正
game-job-inject = 翻訳を適用中
game-job-rebuild = ゲームのコピーを作り直し中
game-job-launch = 起動中
game-job-clear-cache = キャッシュを消去中
game-job-probe = サーバーを確認中
game-job-download = モデルをダウンロード中
game-job-add-model = モデルファイルを確認中
game-job-switch = ゲームの翻訳方法を切り替え中

# Disabled-control wait reasons
game-wait-autofix-io = 自動修正が行の保存または読み込みを終えるまでお待ちください。
game-wait-close-game = 先にゲームを閉じてください。
game-wait-start-translation = 先に翻訳を開始してください。
game-wait-autofix-other-game = 自動修正は別のゲームで動作中です。
game-wait-editor = エディターの処理が終わるまでお待ちください。
game-wait-play-for-copy = 先に一度プレイして、ゲームのコピーを作成してください。
game-wait-stop-autofix = 先に自動修正を停止してください。
game-wait-game-not-running = ゲームは起動していません。
game-wait-close-before-start = もう一度起動する前にゲームを閉じてください。
game-wait-game-start = ゲームが起動するまでお待ちください。
game-wait-different-target = 翻訳するには、別の翻訳先の言語を選んでください。
game-wait-download-model = 先に翻訳エンジンのタブで { $model } をダウンロードしてください。
game-wait-choose-translator = 先に翻訳エンジンのタブで翻訳エンジンを選んでください。
game-wait-close-for-inject = 翻訳の適用を完了するには、ゲームを閉じてください。
game-wait-updating = ゲームのコピーの更新が終わるまでお待ちください。
game-wait-autofix-finishing = 自動修正が表示された行を終えるまで待つか、停止を押してください。
game-wait-current-op = 現在の処理が終わるまでお待ちください。
game-wait-close-waiting-inject = 翻訳の適用を待っているゲームを閉じてください。
game-wait-translate = 翻訳が終わるまで待つか、ゲームのページで停止を押してください。
game-wait-switching = ゲームのコピーの切り替えが終わるまでお待ちください。
game-wait-download = ダウンロードが終わるまで待つか、キャンセルを押してください。
