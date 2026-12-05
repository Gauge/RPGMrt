# RPGT interface strings — zh-Hant: translator, own models, settings.
# Key naming: page-area-thing.

# Shared translator / settings actions and status
translator-common-cancel = 取消
translator-common-use = 使用
translator-common-in-use = ✓ 使用中
translator-common-test = 測試
translator-common-remove = 移除
translator-common-file-error = 檔案錯誤
translator-common-remove-failed = 無法移除模型：{ $error }

# File sizes (decimal MB/GB used in Translator)
translator-size-mb = { $value } MB
translator-size-gb = { $value } GB

# Pair ratings
translator-rating-good = 良好
translator-rating-ok = 普通
translator-rating-poor = 不佳
translator-rating-other-pair = 其他語言對
translator-rating-unrated = 未評等
translator-rating-synthetic-detail = 合成資料 { $detail }
translator-rating-human-detail = 人工參考譯文 { $detail }

# Language pair picker and restrictions
translator-pair-label = 語言對
translator-pair-choose-source = 請先選擇來源語言。
translator-pair-only = 僅翻譯 { $pairs }
translator-pair-refusal-generic = 此模型不翻譯 { $source } → { $target }。請在翻譯引擎頁面選擇其他模型。
translator-pair-refusal-only = 此模型僅翻譯 { $pairs }，不翻譯 { $source } → { $target }。請在翻譯引擎頁面選擇其他模型。
translator-pair-test-closed = 語言對測試畫面已關閉

# Translation hardware (shared by Translator and Settings)
translator-hardware-device = 翻譯裝置
translator-hardware-automatic-recommended = 自動（建議）
translator-hardware-cpu-only = 僅 CPU
translator-hardware-translating-on = 在 { $device } 上翻譯
translator-hardware-selected-device = 已選裝置 · { $device }
translator-hardware-detecting = 正在偵測這台電腦的硬體…
translator-hardware-gpu-unavailable = 無法使用所選的 GPU，改用自動。
translator-hardware-no-model-fits = 目錄中沒有能放進 { $gpu } 的模型。能放進系統記憶體的模型會使用 CPU。

# Translator page heading, tabs, and in-use strip
translator-heading = 翻譯引擎
translator-source-self-host = 自行託管
translator-source-local = 本機
translator-source-external = 外部
translator-tab-self-host = 自行託管   { $catalogue }
translator-tab-self-host-own = 自行託管   { $catalogue } + { $own }
translator-tab-local = 本機   { $count }
translator-tab-external = 外部   { $count }
translator-location-this-pc = 這台電腦
translator-summary-place = { $name } · { $source } · { $place }
translator-summary-speed = { $name } · 上次 { $speed } 行/分
translator-summary-place-speed = { $name } · { $source } · { $place } · 上次 { $speed } 行/分
translator-in-use-label = 使用中
translator-in-use-choose-first = 請先選擇翻譯引擎。
translator-in-use-last-speed = 上次 { $speed } 行/分
translator-status-setup = 設定翻譯引擎
translator-status-cant-run = 無法在這台電腦上執行
translator-status-download-needed = 需要下載
translator-status-ready = 就緒
translator-status-selected = 已選取
translator-status-downloading = 下載中

# Translator table column headers
translator-col-model = 模型
translator-col-rating = 評等
translator-col-size = 大小
translator-col-speed = 速度
translator-col-quality = 品質
translator-col-service = 服務
translator-col-thinking = 思考
translator-col-pair-test = 語言對測試
translator-col-connection = 連線
translator-col-address = 位址
translator-col-privacy = 隱私

# Self Host catalogue badges, speed, quality, downloads, and fit
translator-badge-fastest-cpu = CPU 上最快
translator-badge-best-pair = 最適合此語言對
translator-speed-measured = { $speed }/分
translator-speed-estimated = ~{ $speed }/分
translator-speed-low-vram = GPU 可用記憶體不足。請關閉大量使用 GPU 的應用程式。模型可能執行緩慢或無法啟動。
translator-speed-no-benchmark = 此模型沒有速度基準測試
translator-quality-tooltip = 依據獨立基準測試得出的綜合品質分數
translator-fit-wont-fit-try-gpu = { $reason } 請在翻譯裝置中選擇自動或一張 GPU。
translator-fit-wont-fit-smaller = { $reason } 請選擇較小的模型。
translator-download-stage = 正在下載模型
translator-download-heading = 正在下載 { $model }
translator-download-progress = { $done } / { $total }
translator-model-download = 下載
translator-model-resume = 繼續下載
translator-model-choose = 選擇模型
translator-error-read-speeds = 無法讀取這台電腦的模型速度：{ $error }
translator-error-save-thinking = 無法儲存思考設定。{ $error }

# Local AI services tab
translator-local-check-again = { $icon } 重新檢查
translator-local-checking-reason = 請等待本機服務檢查完成。
translator-local-checking = 正在檢查這台電腦上的服務…
translator-local-running = 執行中
translator-local-not-running = 未執行
translator-local-no-models = 沒有列出模型
translator-local-start-service = 啟動 { $service } 以查看其模型
translator-local-load-model-reason = 請在這個服務中載入模型，然後重新檢查。
translator-local-use-menu = 使用 ▾
translator-local-test-menu = 測試 ▾

# External connections tab and form
translator-external-add-button = ＋ 新增連線
translator-external-scan-button = 掃描網路
translator-external-scan-busy = 請等待掃描完成，或按取消。
translator-external-empty = 沒有已儲存的連線
translator-external-online = 線上
translator-external-copy-address = 複製位址
translator-external-edit-connection = 編輯連線
translator-external-add-connection = 新增連線
translator-external-no-address-reason = 請新增含伺服器位址的連線。
translator-external-test-no-model = 請先為此連線設定模型。
translator-external-test-no-address = 請先設定伺服器位址。
translator-external-test-tooltip = 以所選語言對翻譯合成的測試句
translator-external-form-subtitle = 任何相容 OpenAI 的伺服器
translator-external-field-name = 名稱
translator-external-field-name-hint = 例如：我的伺服器
translator-external-field-address = 位址
translator-external-field-address-hint = https://api.example.com 或 http://192.168.1.50:8080
translator-external-field-api-key = API 金鑰
translator-external-field-optional = 選填
translator-external-field-model = 模型
translator-external-field-price = 每百萬 token 的價格（USD）
translator-external-form-no-address = 請先輸入伺服器位址。
translator-external-form-no-name = 請輸入連線名稱。
translator-external-form-listing-busy = 請等待目前的模型清單取得完成。
translator-external-form-listing = 正在列出模型…
translator-external-form-list-models = 列出模型
translator-external-form-save = 測試並儲存
translator-external-error-price = 請輸入不小於 0 的有效每百萬 token 價格。

# Network scan card
translator-scan-scanning = 正在掃描你的網路…
translator-scan-cancelling = 正在取消網路掃描…
translator-scan-stopping-reason = 掃描正在停止。開始另一次掃描即可取消它。
translator-scan-progress = 位址和連接埠 { $done } / { $total }
translator-scan-results-heading = 在你的網路上找到的服務
translator-scan-results-empty = 沒有 AI 服務回應。

# Privacy badges
translator-privacy-network = 你的網路
translator-privacy-internet = 網際網路

# Thinking levels
translator-thinking-off = 關
translator-thinking-on = 開
translator-thinking-minimal = 最小
translator-thinking-low = 低
translator-thinking-medium = 中
translator-thinking-high = 高
translator-thinking-xhigh = 超高
translator-thinking-max = 最大

# Licence overlay and notice
translator-licence-heading = 授權合約
translator-licence-accept = 接受並下載
translator-licence-label = 授權：{ $id }
translator-licence-label-terms = 授權：{ $id } · { $terms }
translator-licence-terms-link = 授權條款

# Own models (Self Host → Your models)
translator-own-heading = 我的模型
translator-own-add-button = ＋ 新增 GGUF 檔案
translator-own-add-hint = .gguf 檔案路徑，例如 ~/Models/my-model.Q4_K_M.gguf
translator-own-add-empty-reason = 請先輸入 .gguf 檔案路徑。
translator-own-busy-checking = 請等待目前的檢查完成。
translator-own-busy-dialog = 請先完成或關閉已開啟的檔案對話方塊。
translator-own-busy-operation = 請等待目前的操作完成。
translator-own-test-generic = 在語言對上測試
translator-own-test-pair = 在 { $pair } 上測試
translator-own-test-no-pair = 請先在上方選擇語言對。
translator-own-test-wont-fit = 這台電腦無法執行此模型。
translator-own-details-button = 詳細資料
translator-own-remove-button = 從清單中移除
translator-own-remove-tooltip = 檔案本身仍會留在磁碟上。
translator-own-file-missing = 檔案遺失或已變更
translator-own-file-missing-tooltip = 新增後，檔案遭到移動、刪除或變更。請重新新增。
translator-own-pair-stats = { $rating } · { $speed }/分
translator-own-step-reading = 正在讀取 GGUF 中繼資料…
translator-own-step-hashing = 正在計算 SHA-256 · { $done } / { $total }
translator-own-step-loading = 正在載入到 { $device }… 最多 90 秒
translator-own-step-loading-cpu = GPU 無法載入，正在嘗試 CPU…
translator-own-recognition-tested = 經 RPGT 測試
translator-own-recognition-based-on = 以 { $model } 為基礎，此檔案未經測試
translator-own-recognition-untested = 未經 RPGT 測試
translator-own-recognition-tested-detail = 此檔案與目錄中的 { $model } 完全相同。RPGT 會使用其測試過的設定、提示詞設定檔和評等。
translator-own-recognition-based-on-detail = 辨識為 { $model } 的另一個檔案（不同的量化或上傳）。RPGT 會使用該模型測試過的設定，並依此檔案估算記憶體，但並未測量這個檔案本身。使用前請在你的語言對上測試。
translator-own-recognition-untested-detail = RPGT 尚未測量此模型，將使用通用提示詞設定檔（JSON 回答、僅術語表、關閉思考）。使用前請在你的語言對上測試。
translator-own-detail-file = 檔案
translator-own-detail-architecture = 架構
translator-own-detail-architecture-value = { $arch } · { $params }B 參數 · { $size }
translator-own-detail-tokenizer = 斷詞器
translator-own-detail-tokenizer-missing = 檔案中未描述
translator-own-detail-tokenizer-value =
    { $count ->
       *[other] { $model } · { $tokens } 個 token
    }
translator-own-detail-chat-template = 聊天範本
translator-own-detail-template-file-template = 來自檔案 · 思考開關：enable_thinking（RPGT 會關閉思考）
translator-own-detail-template-file-tags = 來自檔案 · 思考開關：推理標籤（RPGT 將推理預算設為 0）
translator-own-detail-template-file-none = 來自檔案 · 思考開關：找不到
translator-own-detail-template-none-template = 檔案中沒有 · 思考開關：enable_thinking（RPGT 會關閉思考）
translator-own-detail-template-none-tags = 檔案中沒有 · 思考開關：推理標籤（RPGT 將推理預算設為 0）
translator-own-detail-template-none-none = 檔案中沒有 · 思考開關：找不到
translator-own-detail-loaded-on = 載入位置
translator-own-detail-loaded-on-fallback = { $device }（GPU 無法載入：{ $reason }）
translator-own-detail-prompt-profile = 提示詞設定檔
translator-own-detail-sha256 = SHA-256

# Settings page
settings-heading = 設定
settings-autosave-note = ✓ 變更會自動儲存
settings-translation-language = 語言
settings-translation-text-fitting = 文字調整
settings-translation-min-font = 最小字型大小
settings-translation-min-font-tooltip = RPGT 調整文字大小時可縮小到的最小字型大小。預設為 8 像素。
settings-unit-px = px
settings-unit-hz = { $rate } Hz
settings-games-folders = 遊戲資料夾
settings-games-remove-folder-tooltip = 從遊戲庫移除此資料夾
settings-games-folder-checking = 請等待 RPGT 檢查資料夾。
settings-games-folder-dialog-open = 請先完成或關閉已開啟的資料夾對話方塊。
settings-games-add-folder-picker = ＋ 新增資料夾…
settings-games-add-folder = ＋ 新增資料夾
settings-games-folder-hint = 遊戲資料夾路徑
settings-games-auto-fix = 新遊戲使用自動修復
settings-games-full-copy = 新遊戲使用完整副本
settings-games-unity-il2cpp = Unity IL2CPP 遊戲
settings-playing-no-proton = 未安裝 Proton。若要玩 Windows 遊戲，請安裝含 Proton 的 Steam，或安裝 GE-Proton。
settings-playing-proton-not-installed = 未安裝
settings-playing-proton-newest = 已安裝的最新版本
settings-playing-no-gamescope = 未安裝 Gamescope
settings-playing-display-unavailable = 無法取得顯示尺寸，顯示所有預設集。
settings-playing-gamescope-missing-tooltip = 未安裝 Gamescope。安裝後即可在 Gamescope 中執行遊戲。
settings-playing-gamescope-linux-only = Gamescope 僅適用於 Linux。
settings-playing-gamescope-off = 開啟 Gamescope 後才能使用。
settings-playing-gamescope-fullscreen = 以全螢幕啟動遊戲
settings-playing-gamescope-resolution = 解析度
settings-playing-gamescope-framerate = 影格率
settings-playing-gamescope-save-failed = 無法儲存 Gamescope 解析度。{ $error }
settings-playing-no-game-gpu = 無法辨識任何 GPU。請連接 GPU 並重新啟動 RPGT。
settings-playing-windows-gpu-reason = RPGT 無法為原生 Windows 遊戲選擇 GPU。請在 Windows 圖形設定中為遊戲選擇 GPU。
settings-playing-detecting-gpus = 請等待 RPGT 偵測這台電腦上的 GPU。
settings-playing-gpu-automatic = 自動
settings-playing-game-gpu = 遊戲顯示 GPU
settings-playing-game-gpu-note = 自動模式會在翻譯期間使用桌面 GPU 或內建顯示晶片。
settings-playing-game-gpu-tooltip = 自動模式使用桌面 GPU。如果在獨立 GPU 上執行的翻譯占用大部分 GPU 記憶體，MV 和 MZ 遊戲可以改用內建顯示晶片。
settings-activity-keep = 在工作階段之間保留活動
settings-activity-deleting-reason = 請等待已儲存的活動刪除完成。
settings-activity-no-session-reason = 請先開啟一個活動工作階段。
settings-activity-delete-button = 刪除已儲存的活動
settings-activity-deleted = 已刪除儲存的活動。
settings-activity-delete-failed = 無法刪除已儲存的活動。{ $error }
settings-activity-delete-heading = 刪除已儲存的活動？
settings-activity-delete-body = 這會刪除先前的活動工作階段
settings-storage-data = RPGT 資料
settings-storage-open = 開啟
settings-storage-size-unavailable = 無法取得大小（{ $error }）
settings-storage-measuring = 正在計算大小…
settings-size-b = { $value } B
settings-size-kib = { $value } KiB
settings-size-mib = { $value } MiB
settings-size-gib = { $value } GiB
settings-size-tib = { $value } TiB
settings-size-pib = { $value } PiB
settings-advanced-monitoring = 即時翻譯監控
settings-advanced-request-logging = 請求記錄
settings-advanced-on = 開
settings-advanced-request-logging-tooltip = 在本機記錄請求和回應文字
settings-error-save-failed = 無法儲存 { $key }。{ $error }
settings-error-open-failed = 無法開啟 { $path }。{ $error }
settings-error-number-range = 請輸入 { $min } 到 { $max } 之間的整數。
settings-error-invalid-endpoint = 請輸入有效的 HTTP 或 HTTPS 位址，且不含憑證或查詢參數。
settings-error-folder-missing = 請輸入一個包含遊戲的現有資料夾路徑。
settings-error-folder-duplicate = 此資料夾已在遊戲庫中。

# Keychain warnings
translator-keychain-session-only = 無法使用作業系統鑰匙圈。API 金鑰只會在這次工作階段中保留。
translator-keychain-read-failed = 無法從作業系統鑰匙圈讀取 API 金鑰。請在翻譯引擎中重新輸入。
translator-keychain-deferred-migration = 沒有可用的系統鑰匙圈，因此 API 金鑰仍像以前一樣存放在 config.json。鑰匙圈可用後就會搬移過去。

# Licence notices and catalogue licence copy
translator-licence-notice = 授權：{ $id }
translator-licence-notice-terms = 授權：{ $id } · { $terms }
translator-licence-notice-url = 授權：{ $id } · { $url }
translator-licence-notice-terms-url = 授權：{ $id } · { $terms } · { $url }
translator-licence-terms-plamo = 個人與非商業用途免費；商業用途須先向 Preferred Networks 登記，年營收超過 10 億日圓時須另行取得授權
translator-licence-terms-cc-by-4 = 分享模型時，請標示原始 quickmt ja-en 模型的作者（huggingface.co/quickmt/quickmt-ja-en），以及完成 quickmt-ja-en-v2 微調的 Yokii2（huggingface.co/Yokii2/quickmt-ja-en-v2）。
translator-licence-reason-apache-weights = 上游權重和此 GGUF 皆為 Apache-2.0，在遵守授權與聲明條款的前提下允許本機使用與再散布。
translator-licence-reason-apache-both = 上游權重和指定版本的 GGUF 都指定為 Apache-2.0。
translator-licence-reason-plamo = 上游權重和此官方 GGUF 採用 Preferred Networks 的自訂授權；本機使用免費，商業用途有附加條件。
translator-licence-reason-cc-by-4 = 模型卡將此社群微調模型以 CC BY 4.0 授權。

# Benchmark detail tooltips
translator-benchmark-summary = chrF2 { $chrf } · 通過 { $accepted }/{ $strings } · 完整 { $complete }/{ $strings } · 首次回答代碼完好 { $codes_intact }/{ $code_checks } · { $lpm } 行/分
translator-benchmark-reference-complete = { $summary } · 參考譯文完整 { $reference }/{ $strings }
translator-benchmark-calibrated-complete = { $summary } · 校準完整率 { $percent }%
translator-benchmark-below = 低於{ $rating } · { $misses }
translator-benchmark-metric-chrf2 = chrF2 { $value } < { $minimum }
translator-benchmark-metric-acceptance = 通過率 % { $value } < { $minimum }
translator-benchmark-metric-completeness = 完整率 % { $value } < { $minimum }

# User model errors
translator-own-error-missing = 找不到 { $path }。請在 翻譯引擎 → 自行託管 → 我的模型 中重新新增。
translator-own-error-changed = { $path } 在新增後遭到變更。請重新新增，讓 RPGT 檢查。
translator-own-error-not-found = 沒有 ID 為 { $id } 的已新增模型
translator-own-error-removed = 已新增的模型 { $id } 已從「我的模型」移除。請選擇其他翻譯引擎。
translator-own-error-not-a-file = { $path } 不是檔案
translator-own-error-context-too-small =
    { $count ->
       *[other] 此模型的上下文為 { $context } 個 token。RPGT 至少需要 { $minimum } 個。
    }
translator-own-error-cancelled = 已取消新增模型
