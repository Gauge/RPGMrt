# RPGT interface strings — ja: translator, own models, settings.
# Key naming: page-area-thing.

# Shared translator / settings actions and status
translator-common-cancel = キャンセル
translator-common-use = 使う
translator-common-in-use = ✓ 使用中
translator-common-test = テスト
translator-common-remove = 削除
translator-common-file-error = ファイルエラー
translator-common-remove-failed = モデルを削除できませんでした：{ $error }

# File sizes (decimal MB/GB used in Translator)
translator-size-mb = { $value } MB
translator-size-gb = { $value } GB

# Pair ratings
translator-rating-good = 良好
translator-rating-ok = 普通
translator-rating-poor = 不十分
translator-rating-other-pair = 別の言語ペア
translator-rating-unrated = 未評価
translator-rating-synthetic-detail = 合成データ { $detail }
translator-rating-human-detail = 人手による参照訳 { $detail }

# Language pair picker and restrictions
translator-pair-label = 言語ペア
translator-pair-choose-source = 先に翻訳元の言語を選んでください。
translator-pair-only = { $pairs } のみ翻訳します
translator-pair-refusal-generic = このモデルは { $source } → { $target } を翻訳しません。翻訳エンジンのページで別のモデルを選んでください。
translator-pair-refusal-only = このモデルが翻訳するのは { $pairs } のみで、{ $source } → { $target } は翻訳しません。翻訳エンジンのページで別のモデルを選んでください。
translator-pair-test-closed = ペアテストの画面が閉じられました

# Translation hardware (shared by Translator and Settings)
translator-hardware-device = 翻訳デバイス
translator-hardware-automatic-recommended = 自動（推奨）
translator-hardware-cpu-only = CPU のみ
translator-hardware-translating-on = { $device } で翻訳
translator-hardware-selected-device = 選択中のデバイス · { $device }
translator-hardware-detecting = この PC のハードウェアを検出しています…
translator-hardware-gpu-unavailable = 選択した GPU を利用できません。自動を使います。
translator-hardware-no-model-fits = { $gpu } に収まるカタログのモデルはありません。システムメモリに収まるモデルは CPU を使います。

# Translator page heading, tabs, and in-use strip
translator-heading = 翻訳エンジン
translator-source-self-host = セルフホスト
translator-source-local = ローカル
translator-source-external = 外部
translator-tab-self-host = セルフホスト   { $catalogue }
translator-tab-self-host-own = セルフホスト   { $catalogue } + { $own }
translator-tab-local = ローカル   { $count }
translator-tab-external = 外部   { $count }
translator-location-this-pc = この PC
translator-summary-place = { $name } · { $source } · { $place }
translator-summary-speed = { $name } · 前回 { $speed } 行/分
translator-summary-place-speed = { $name } · { $source } · { $place } · 前回 { $speed } 行/分
translator-in-use-label = 使用中
translator-in-use-choose-first = 先に翻訳エンジンを選んでください。
translator-in-use-last-speed = 前回 { $speed } 行/分
translator-status-setup = 翻訳エンジンを設定してください
translator-status-cant-run = この PC では動かせません
translator-status-download-needed = ダウンロードが必要
translator-status-ready = 準備完了
translator-status-selected = 選択中
translator-status-downloading = ダウンロード中

# Translator table column headers
translator-col-model = モデル
translator-col-rating = 評価
translator-col-size = サイズ
translator-col-speed = 速度
translator-col-quality = 品質
translator-col-service = サービス
translator-col-thinking = 思考
translator-col-pair-test = ペアテスト
translator-col-connection = 接続
translator-col-address = アドレス
translator-col-privacy = プライバシー

# Self Host catalogue badges, speed, quality, downloads, and fit
translator-badge-fastest-cpu = CPU で最速
translator-badge-best-pair = この言語ペアに最適
translator-speed-measured = { $speed }/分
translator-speed-estimated = ~{ $speed }/分
translator-speed-low-vram = GPU の空きメモリが少なくなっています。GPU を多く使うアプリを閉じてください。モデルの動作が遅くなるか、起動できない可能性があります。
translator-speed-no-benchmark = このモデルの速度ベンチマークはありません
translator-quality-tooltip = 評価用に取り分けたベンチマークによる総合品質スコア
translator-fit-wont-fit-try-gpu = { $reason } 翻訳デバイスで「自動」か GPU を選んでください。
translator-fit-wont-fit-smaller = { $reason } もっと小さいモデルを選んでください。
translator-download-stage = モデルをダウンロード中
translator-download-heading = { $model } をダウンロード中
translator-download-progress = { $done } / { $total }
translator-model-download = ダウンロード
translator-model-resume = 再開
translator-model-choose = モデルを選択
translator-error-read-speeds = この PC のモデル速度を読み込めませんでした：{ $error }
translator-error-save-thinking = 思考の設定を保存できませんでした。{ $error }

# Local AI services tab
translator-local-check-again = { $icon } 再確認
translator-local-checking-reason = ローカルサービスの確認が終わるまでお待ちください。
translator-local-checking = この PC のサービスを確認しています…
translator-local-running = 実行中
translator-local-not-running = 停止中
translator-local-no-models = モデルがありません
translator-local-start-service = モデルを表示するには { $service } を起動してください
translator-local-load-model-reason = このサービスでモデルを読み込んでから、もう一度確認してください。
translator-local-use-menu = 使う ▾
translator-local-test-menu = テスト ▾

# External connections tab and form
translator-external-add-button = ＋ 接続を追加
translator-external-scan-button = ネットワークをスキャン
translator-external-scan-busy = スキャンが終わるまで待つか、キャンセルを押してください。
translator-external-empty = 保存された接続はありません
translator-external-online = オンライン
translator-external-copy-address = アドレスをコピー
translator-external-edit-connection = 接続を編集
translator-external-add-connection = 接続を追加
translator-external-no-address-reason = サーバーのアドレスを指定して接続を追加してください。
translator-external-test-no-model = 先にこの接続のモデルを設定してください。
translator-external-test-no-address = 先にサーバーのアドレスを設定してください。
translator-external-test-tooltip = 選んだ言語ペアでテスト用の文を翻訳します
translator-external-form-subtitle = OpenAI 互換の任意のサーバー
translator-external-field-name = 名前
translator-external-field-name-hint = 例：自分のサーバー
translator-external-field-address = アドレス
translator-external-field-address-hint = https://api.example.com または http://192.168.1.50:8080
translator-external-field-api-key = API キー
translator-external-field-optional = 省略可
translator-external-field-model = モデル
translator-external-field-price = 100 万トークンあたりの料金（USD）
translator-external-form-no-address = 先にサーバーのアドレスを入力してください。
translator-external-form-no-name = 接続の名前を入力してください。
translator-external-form-listing-busy = モデル一覧の取得が終わるまでお待ちください。
translator-external-form-listing = モデル一覧を取得中…
translator-external-form-list-models = モデル一覧を取得
translator-external-form-save = テストして保存
translator-external-error-price = 100 万トークンあたりの料金には 0 以上の有限の数を入力してください。

# Network scan card
translator-scan-scanning = ネットワークをスキャンしています…
translator-scan-cancelling = ネットワークのスキャンを中止しています…
translator-scan-stopping-reason = スキャンを停止しています。中止するには、別のスキャンを開始してください。
translator-scan-progress = アドレスとポート { $done } / { $total }
translator-scan-results-heading = ネットワーク上で見つかったサービス
translator-scan-results-empty = 応答した AI サービスはありません。

# Privacy badges
translator-privacy-network = ローカルネットワーク
translator-privacy-internet = インターネット

# Thinking levels
translator-thinking-off = オフ
translator-thinking-on = オン
translator-thinking-minimal = 最小
translator-thinking-low = 低
translator-thinking-medium = 中
translator-thinking-high = 高
translator-thinking-xhigh = 超高
translator-thinking-max = 最大

# Licence overlay and notice
translator-licence-heading = ライセンス契約
translator-licence-accept = 同意してダウンロード
translator-licence-label = ライセンス：{ $id }
translator-licence-label-terms = ライセンス：{ $id } · { $terms }
translator-licence-terms-link = ライセンス条項

# Own models (Self Host → Your models)
translator-own-heading = 追加したモデル
translator-own-add-button = ＋ GGUF ファイルを追加
translator-own-add-hint = .gguf ファイルのパス（例：~/Models/my-model.Q4_K_M.gguf）
translator-own-add-empty-reason = 先に .gguf ファイルのパスを入力してください。
translator-own-busy-checking = 現在の確認が終わるまでお待ちください。
translator-own-busy-dialog = 開いているファイル選択画面を先に閉じてください。
translator-own-busy-operation = 現在の処理が終わるまでお待ちください。
translator-own-test-generic = 言語ペアでテスト
translator-own-test-pair = { $pair } でテスト
translator-own-test-no-pair = 先に上で言語ペアを選んでください。
translator-own-test-wont-fit = この PC ではこのモデルを動かせません。
translator-own-details-button = 詳細
translator-own-remove-button = 一覧から削除
translator-own-remove-tooltip = ファイル自体はディスクに残ります。
translator-own-file-missing = ファイルがないか、変更されています
translator-own-file-missing-tooltip = 追加した後にファイルが移動、削除、または変更されました。もう一度追加してください。
translator-own-pair-stats = { $rating } · { $speed }/分
translator-own-step-reading = GGUF のメタデータを読み込んでいます…
translator-own-step-hashing = SHA-256 を計算しています · { $done } / { $total }
translator-own-step-loading = { $device } で読み込んでいます… 最大 90 秒
translator-own-step-loading-cpu = GPU で読み込めませんでした。CPU で試しています…
translator-own-recognition-tested = RPGT でテスト済み
translator-own-recognition-based-on = { $model } がベース、このファイルは未テスト
translator-own-recognition-untested = RPGT では未テスト
translator-own-recognition-tested-detail = このファイルはカタログの { $model } と同一です。RPGT はテスト済みの設定、プロンプトプロファイル、評価を使います。
translator-own-recognition-based-on-detail = { $model } の別のファイル（別の量子化または別のアップロード）として認識しました。RPGT はそのモデルのテスト済み設定を使い、メモリはこのファイルを基に見積もりますが、このファイル自体は測定していません。使う前に、ご自分の言語ペアでテストしてください。
translator-own-recognition-untested-detail = RPGT はこのモデルを測定していません。汎用のプロンプトプロファイル（JSON での回答、用語集のみ、思考オフ）を使います。使う前に、ご自分の言語ペアでテストしてください。
translator-own-detail-file = ファイル
translator-own-detail-architecture = アーキテクチャ
translator-own-detail-architecture-value = { $arch } · パラメーター { $params } B · { $size }
translator-own-detail-tokenizer = トークナイザー
translator-own-detail-tokenizer-missing = ファイルに記述されていません
translator-own-detail-tokenizer-value =
    { $count ->
       *[other] { $model } · { $tokens } トークン
    }
translator-own-detail-chat-template = チャットテンプレート
translator-own-detail-template-file-template = ファイル内 · 思考の切り替え：enable_thinking（RPGT は思考をオフにします）
translator-own-detail-template-file-tags = ファイル内 · 思考の切り替え：推論タグ（RPGT は思考予算を 0 にします）
translator-own-detail-template-file-none = ファイル内 · 思考の切り替え：見つかりません
translator-own-detail-template-none-template = ファイルになし · 思考の切り替え：enable_thinking（RPGT は思考をオフにします）
translator-own-detail-template-none-tags = ファイルになし · 思考の切り替え：推論タグ（RPGT は思考予算を 0 にします）
translator-own-detail-template-none-none = ファイルになし · 思考の切り替え：見つかりません
translator-own-detail-loaded-on = 読み込み先
translator-own-detail-loaded-on-fallback = { $device }（GPU で読み込めませんでした：{ $reason }）
translator-own-detail-prompt-profile = プロンプトプロファイル
translator-own-detail-sha256 = SHA-256

# Settings page
settings-heading = 設定
settings-autosave-note = ✓ 変更は自動で保存されます
settings-translation-language = 言語
settings-translation-text-fitting = テキストの収まり調整
settings-translation-min-font = 最小フォントサイズ
settings-translation-min-font-tooltip = テキストを収めるときに RPGT が縮小できる最小のフォントサイズです。既定は 8 ピクセルです。
settings-unit-px = px
settings-unit-hz = { $rate } Hz
settings-games-folders = ゲームフォルダー
settings-games-remove-folder-tooltip = このフォルダーをライブラリから外す
settings-games-folder-checking = RPGT がフォルダーを確認するまでお待ちください。
settings-games-folder-dialog-open = 開いているフォルダー選択画面を先に閉じてください。
settings-games-add-folder-picker = ＋ フォルダーを追加…
settings-games-add-folder = ＋ フォルダーを追加
settings-games-folder-hint = ゲームフォルダーのパス
settings-games-auto-fix = 新しいゲームで自動修正
settings-games-full-copy = 新しいゲームでフルコピー
settings-games-unity-il2cpp = Unity IL2CPP のゲーム
settings-playing-no-proton = Proton がインストールされていません。Windows 用のゲームをプレイするには、Proton 付きの Steam か GE-Proton をインストールしてください。
settings-playing-proton-not-installed = 未インストール
settings-playing-proton-newest = インストール済みの最新版
settings-playing-no-gamescope = Gamescope がインストールされていません
settings-playing-display-unavailable = 画面サイズを取得できません。すべてのプリセットを表示しています。
settings-playing-gamescope-missing-tooltip = Gamescope がインストールされていません。Gamescope 内でゲームを実行するにはインストールしてください。
settings-playing-gamescope-linux-only = Gamescope は Linux で利用できます。
settings-playing-gamescope-off = 使うには Gamescope をオンにしてください。
settings-playing-gamescope-fullscreen = ゲームをフルスクリーンで起動
settings-playing-gamescope-resolution = 解像度
settings-playing-gamescope-framerate = フレームレート
settings-playing-gamescope-save-failed = Gamescope の解像度を保存できませんでした。{ $error }
settings-playing-no-game-gpu = GPU を特定できませんでした。GPU を接続して RPGT を再起動してください。
settings-playing-windows-gpu-reason = Windows のネイティブゲームでは RPGT が GPU を選べません。Windows のグラフィックス設定でゲームの GPU を選んでください。
settings-playing-detecting-gpus = RPGT がこの PC の GPU を検出するまでお待ちください。
settings-playing-gpu-automatic = 自動
settings-playing-game-gpu = ゲーム表示用の GPU
settings-playing-game-gpu-note = 自動では、翻訳中はデスクトップの GPU か内蔵グラフィックスを使います。
settings-playing-game-gpu-tooltip = 自動ではデスクトップの GPU を使います。外部 GPU で動く翻訳が GPU メモリをほとんど使っている場合、MV と MZ のゲームは内蔵グラフィックスを使うことがあります。
settings-activity-keep = セッション間でアクティビティを保持
settings-activity-deleting-reason = 保存されたアクティビティの削除が終わるまでお待ちください。
settings-activity-no-session-reason = 先にアクティビティのセッションを開いてください。
settings-activity-delete-button = 保存されたアクティビティを削除
settings-activity-deleted = 保存されたアクティビティを削除しました。
settings-activity-delete-failed = 保存されたアクティビティを削除できませんでした。{ $error }
settings-activity-delete-heading = 保存されたアクティビティを削除しますか？
settings-activity-delete-body = 以前のアクティビティのセッションを削除します
settings-storage-data = RPGT のデータ
settings-storage-open = 開く
settings-storage-size-unavailable = サイズを取得できません（{ $error }）
settings-storage-measuring = サイズを計測中…
settings-size-b = { $value } B
settings-size-kib = { $value } KiB
settings-size-mib = { $value } MiB
settings-size-gib = { $value } GiB
settings-size-tib = { $value } TiB
settings-size-pib = { $value } PiB
settings-advanced-monitoring = 翻訳状況のモニタリング
settings-advanced-request-logging = リクエストの記録
settings-advanced-on = オン
settings-advanced-request-logging-tooltip = リクエストと応答のテキストをこの PC に記録します
settings-error-save-failed = { $key } を保存できませんでした。{ $error }
settings-error-open-failed = { $path } を開けませんでした。{ $error }
settings-error-number-range = { $min } から { $max } までの整数を入力してください。
settings-error-invalid-endpoint = 認証情報やクエリを含まない、有効な HTTP または HTTPS のアドレスを入力してください。
settings-error-folder-missing = ゲームが入っている既存のフォルダーのパスを入力してください。
settings-error-folder-duplicate = このフォルダーはすでにライブラリにあります。

# Keychain warnings
translator-keychain-session-only = OS のキーチェーンを利用できません。API キーはこのセッションの間だけ保持されます。
translator-keychain-read-failed = OS のキーチェーンから API キーを読み込めませんでした。翻訳エンジンでもう一度入力してください。
translator-keychain-deferred-migration = システムのキーチェーンがないため、API キーはこれまでどおり config.json に保存されます。キーチェーンが使えるようになると移動されます。

# Licence notices and catalogue licence copy
translator-licence-notice = ライセンス：{ $id }
translator-licence-notice-terms = ライセンス：{ $id } · { $terms }
translator-licence-notice-url = ライセンス：{ $id } · { $url }
translator-licence-notice-terms-url = ライセンス：{ $id } · { $terms } · { $url }
translator-licence-terms-plamo = 個人利用と非商用利用は無料です。商用利用には事前に Preferred Networks への登録が必要で、年間売上が 10 億円を超える場合は別途ライセンスが必要です。
translator-licence-terms-cc-by-4 = モデルを共有するときは、元の quickmt ja-en モデルの作者（huggingface.co/quickmt/quickmt-ja-en）と、quickmt-ja-en-v2 のファインチューンを行った Yokii2（huggingface.co/Yokii2/quickmt-ja-en-v2）をクレジットしてください。
translator-licence-reason-apache-weights = 元の重みとこの GGUF は Apache-2.0 で、ライセンスと告知の条件のもとでローカルでの利用と再配布が認められています。
translator-licence-reason-apache-both = 元の重みと指定された GGUF のどちらも Apache-2.0 です。
translator-licence-reason-plamo = 元の重みとこの公式 GGUF には Preferred Networks 独自のライセンスが適用されます。ローカルでの利用は無料で、商用利用には条件があります。
translator-licence-reason-cc-by-4 = モデルカードでは、このコミュニティによるファインチューンは CC BY 4.0 でライセンスされています。

# Benchmark detail tooltips
translator-benchmark-summary = chrF2 { $chrf } · 合格 { $accepted }/{ $strings } · 完全 { $complete }/{ $strings } · 初回応答でコード維持 { $codes_intact }/{ $code_checks } · { $lpm } 行/分
translator-benchmark-reference-complete = { $summary } · 参照訳で完全 { $reference }/{ $strings }
translator-benchmark-calibrated-complete = { $summary } · 補正後の完全率 { $percent }%
translator-benchmark-below = { $rating } 未満 · { $misses }
translator-benchmark-metric-chrf2 = chrF2 { $value } < { $minimum }
translator-benchmark-metric-acceptance = 合格率 % { $value } < { $minimum }
translator-benchmark-metric-completeness = 完全率 % { $value } < { $minimum }

# User model errors
translator-own-error-missing = { $path } が見つかりません。翻訳エンジン → セルフホスト → 追加したモデル でもう一度追加してください。
translator-own-error-changed = { $path } は追加後に変更されました。RPGT が確認できるよう、もう一度追加してください。
translator-own-error-not-found = ID が { $id } の追加したモデルはありません
translator-own-error-removed = 追加したモデル { $id } は「追加したモデル」から削除されました。別の翻訳エンジンを選んでください。
translator-own-error-not-a-file = { $path } はファイルではありません
translator-own-error-context-too-small =
    { $count ->
       *[other] このモデルのコンテキストは { $context } トークンです。RPGT には { $minimum } 以上が必要です。
    }
translator-own-error-cancelled = モデルの追加はキャンセルされました
