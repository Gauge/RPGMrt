# RPGT interface strings — zh-Hans: translator, own models, settings.
# Key naming: page-area-thing.

# Shared translator / settings actions and status
translator-common-cancel = 取消
translator-common-use = 使用
translator-common-in-use = ✓ 使用中
translator-common-test = 测试
translator-common-remove = 移除
translator-common-file-error = 文件错误
translator-common-remove-failed = 无法移除模型：{ $error }

# File sizes (decimal MB/GB used in Translator)
translator-size-mb = { $value } MB
translator-size-gb = { $value } GB

# Pair ratings
translator-rating-good = 良好
translator-rating-ok = 一般
translator-rating-poor = 较差
translator-rating-other-pair = 其他语言对
translator-rating-unrated = 未评级
translator-rating-synthetic-detail = 合成数据 { $detail }
translator-rating-human-detail = 人工参考译文 { $detail }

# Language pair picker and restrictions
translator-pair-label = 语言对
translator-pair-choose-source = 请先选择源语言。
translator-pair-only = 仅翻译 { $pairs }
translator-pair-refusal-generic = 此模型不翻译 { $source } → { $target }。请在翻译引擎页面选择其他模型。
translator-pair-refusal-only = 此模型仅翻译 { $pairs }，不翻译 { $source } → { $target }。请在翻译引擎页面选择其他模型。
translator-pair-test-closed = 语言对测试视图已关闭

# Translation hardware (shared by Translator and Settings)
translator-hardware-device = 翻译设备
translator-hardware-automatic-recommended = 自动（推荐）
translator-hardware-cpu-only = 仅 CPU
translator-hardware-translating-on = 在 { $device } 上翻译
translator-hardware-selected-device = 已选设备 · { $device }
translator-hardware-detecting = 正在检测此电脑的硬件…
translator-hardware-gpu-unavailable = 所选 GPU 不可用，改用自动。
translator-hardware-no-model-fits = 目录中没有能放入 { $gpu } 的模型。能放入系统内存的模型将使用 CPU。

# Translator page heading, tabs, and in-use strip
translator-heading = 翻译引擎
translator-source-self-host = 自托管
translator-source-local = 本地
translator-source-external = 外部
translator-tab-self-host = 自托管   { $catalogue }
translator-tab-self-host-own = 自托管   { $catalogue } + { $own }
translator-tab-local = 本地   { $count }
translator-tab-external = 外部   { $count }
translator-location-this-pc = 此电脑
translator-summary-place = { $name } · { $source } · { $place }
translator-summary-speed = { $name } · 上次 { $speed } 行/分
translator-summary-place-speed = { $name } · { $source } · { $place } · 上次 { $speed } 行/分
translator-in-use-label = 使用中
translator-in-use-choose-first = 请先选择翻译引擎。
translator-in-use-last-speed = 上次 { $speed } 行/分
translator-status-setup = 设置翻译引擎
translator-status-cant-run = 无法在此电脑上运行
translator-status-download-needed = 需要下载
translator-status-ready = 就绪
translator-status-selected = 已选择
translator-status-downloading = 正在下载

# Translator table column headers
translator-col-model = 模型
translator-col-rating = 评级
translator-col-size = 大小
translator-col-speed = 速度
translator-col-quality = 质量
translator-col-service = 服务
translator-col-thinking = 思考
translator-col-pair-test = 语言对测试
translator-col-connection = 连接
translator-col-address = 地址
translator-col-privacy = 隐私

# Self Host catalogue badges, speed, quality, downloads, and fit
translator-badge-fastest-cpu = CPU 上最快
translator-badge-best-pair = 最适合此语言对
translator-speed-measured = { $speed }/分
translator-speed-estimated = ~{ $speed }/分
translator-speed-low-vram = GPU 可用内存不足。请关闭占用 GPU 较多的应用。模型可能运行缓慢或无法启动。
translator-speed-no-benchmark = 此模型没有速度基准测试
translator-quality-tooltip = 基于独立基准测试得出的综合质量分数
translator-fit-wont-fit-try-gpu = { $reason } 请在翻译设备中选择自动或一块 GPU。
translator-fit-wont-fit-smaller = { $reason } 请选择更小的模型。
translator-download-stage = 正在下载模型
translator-download-heading = 正在下载 { $model }
translator-download-progress = { $done } / { $total }
translator-model-download = 下载
translator-model-resume = 继续下载
translator-model-choose = 选择模型
translator-error-read-speeds = 无法读取此电脑的模型速度：{ $error }
translator-error-save-thinking = 无法保存思考设置。{ $error }

# Local AI services tab
translator-local-check-again = { $icon } 重新检查
translator-local-checking-reason = 请等待本地服务检查完成。
translator-local-checking = 正在检查此电脑上的服务…
translator-local-running = 运行中
translator-local-not-running = 未运行
translator-local-no-models = 没有列出模型
translator-local-start-service = 启动 { $service } 以查看其模型
translator-local-load-model-reason = 请在此服务中加载模型，然后重新检查。
translator-local-use-menu = 使用 ▾
translator-local-test-menu = 测试 ▾

# External connections tab and form
translator-external-add-button = ＋ 添加连接
translator-external-scan-button = 扫描网络
translator-external-scan-busy = 请等待扫描完成，或按取消。
translator-external-empty = 没有已保存的连接
translator-external-online = 在线
translator-external-copy-address = 复制地址
translator-external-edit-connection = 编辑连接
translator-external-add-connection = 添加连接
translator-external-no-address-reason = 请添加带有服务器地址的连接。
translator-external-test-no-model = 请先为此连接设置模型。
translator-external-test-no-address = 请先设置服务器地址。
translator-external-test-tooltip = 用所选语言对翻译合成的测试句
translator-external-form-subtitle = 任意兼容 OpenAI 的服务器
translator-external-field-name = 名称
translator-external-field-name-hint = 例如：我的服务器
translator-external-field-address = 地址
translator-external-field-address-hint = https://api.example.com 或 http://192.168.1.50:8080
translator-external-field-api-key = API 密钥
translator-external-field-optional = 可选
translator-external-field-model = 模型
translator-external-field-price = 每百万 token 的价格（USD）
translator-external-form-no-address = 请先输入服务器地址。
translator-external-form-no-name = 请输入连接名称。
translator-external-form-listing-busy = 请等待当前模型列表获取完成。
translator-external-form-listing = 正在列出模型…
translator-external-form-list-models = 列出模型
translator-external-form-save = 测试并保存
translator-external-error-price = 请输入不小于 0 的有效每百万 token 价格。

# Network scan card
translator-scan-scanning = 正在扫描你的网络…
translator-scan-cancelling = 正在取消网络扫描…
translator-scan-stopping-reason = 扫描正在停止。开始另一次扫描可将其取消。
translator-scan-progress = 地址和端口 { $done } / { $total }
translator-scan-results-heading = 在你的网络上找到的服务
translator-scan-results-empty = 没有 AI 服务响应。

# Privacy badges
translator-privacy-network = 你的网络
translator-privacy-internet = 互联网

# Thinking levels
translator-thinking-off = 关
translator-thinking-on = 开
translator-thinking-minimal = 最小
translator-thinking-low = 低
translator-thinking-medium = 中
translator-thinking-high = 高
translator-thinking-xhigh = 超高
translator-thinking-max = 最大

# Licence overlay and notice
translator-licence-heading = 许可协议
translator-licence-accept = 接受并下载
translator-licence-label = 许可：{ $id }
translator-licence-label-terms = 许可：{ $id } · { $terms }
translator-licence-terms-link = 许可条款

# Own models (Self Host → Your models)
translator-own-heading = 我的模型
translator-own-add-button = ＋ 添加 GGUF 文件
translator-own-add-hint = .gguf 文件路径，例如 ~/Models/my-model.Q4_K_M.gguf
translator-own-add-empty-reason = 请先输入 .gguf 文件路径。
translator-own-busy-checking = 请等待当前检查完成。
translator-own-busy-dialog = 请先完成或关闭已打开的文件对话框。
translator-own-busy-operation = 请等待当前操作完成。
translator-own-test-generic = 在语言对上测试
translator-own-test-pair = 在 { $pair } 上测试
translator-own-test-no-pair = 请先在上方选择语言对。
translator-own-test-wont-fit = 此电脑无法运行此模型。
translator-own-details-button = 详情
translator-own-remove-button = 从列表中移除
translator-own-remove-tooltip = 文件本身仍保留在磁盘上。
translator-own-file-missing = 文件丢失或已更改
translator-own-file-missing-tooltip = 添加后，文件被移动、删除或更改。请重新添加。
translator-own-pair-stats = { $rating } · { $speed }/分
translator-own-step-reading = 正在读取 GGUF 元数据…
translator-own-step-hashing = 正在计算 SHA-256 · { $done } / { $total }
translator-own-step-loading = 正在加载到 { $device }… 最多 90 秒
translator-own-step-loading-cpu = GPU 无法加载，正在尝试 CPU…
translator-own-recognition-tested = 经 RPGT 测试
translator-own-recognition-based-on = 基于 { $model }，此文件未经测试
translator-own-recognition-untested = 未经 RPGT 测试
translator-own-recognition-tested-detail = 此文件与目录中的 { $model } 完全相同。RPGT 会使用其测试过的设置、提示词配置和评级。
translator-own-recognition-based-on-detail = 识别为 { $model } 的另一个文件（不同的量化或上传）。RPGT 会使用该模型测试过的设置，并按此文件估算内存，但并未测量这个文件本身。使用前请在你的语言对上测试。
translator-own-recognition-untested-detail = RPGT 尚未测量此模型，将使用通用提示词配置（JSON 回答、仅术语表、关闭思考）。使用前请在你的语言对上测试。
translator-own-detail-file = 文件
translator-own-detail-architecture = 架构
translator-own-detail-architecture-value = { $arch } · { $params }B 参数 · { $size }
translator-own-detail-tokenizer = 分词器
translator-own-detail-tokenizer-missing = 文件中未描述
translator-own-detail-tokenizer-value =
    { $count ->
       *[other] { $model } · { $tokens } 个 token
    }
translator-own-detail-chat-template = 聊天模板
translator-own-detail-template-file-template = 来自文件 · 思考开关：enable_thinking（RPGT 会关闭思考）
translator-own-detail-template-file-tags = 来自文件 · 思考开关：推理标签（RPGT 将推理预算设为 0）
translator-own-detail-template-file-none = 来自文件 · 思考开关：未找到
translator-own-detail-template-none-template = 文件中没有 · 思考开关：enable_thinking（RPGT 会关闭思考）
translator-own-detail-template-none-tags = 文件中没有 · 思考开关：推理标签（RPGT 将推理预算设为 0）
translator-own-detail-template-none-none = 文件中没有 · 思考开关：未找到
translator-own-detail-loaded-on = 加载位置
translator-own-detail-loaded-on-fallback = { $device }（GPU 无法加载：{ $reason }）
translator-own-detail-prompt-profile = 提示词配置
translator-own-detail-sha256 = SHA-256

# Settings page
settings-heading = 设置
settings-autosave-note = ✓ 更改会自动保存
settings-translation-language = 语言
settings-translation-text-fitting = 文本适配
settings-translation-min-font = 最小字号
settings-translation-min-font-tooltip = RPGT 适配文本时可缩小到的最小字号。默认为 8 像素。
settings-unit-px = px
settings-unit-hz = { $rate } Hz
settings-games-folders = 游戏文件夹
settings-games-remove-folder-tooltip = 从游戏库中移除此文件夹
settings-games-folder-checking = 请等待 RPGT 检查文件夹。
settings-games-folder-dialog-open = 请先完成或关闭已打开的文件夹对话框。
settings-games-add-folder-picker = ＋ 添加文件夹…
settings-games-add-folder = ＋ 添加文件夹
settings-games-folder-hint = 游戏文件夹路径
settings-games-auto-fix = 新游戏使用自动修复
settings-games-full-copy = 新游戏使用完整副本
settings-games-unity-il2cpp = Unity IL2CPP 游戏
settings-playing-no-proton = 未安装 Proton。要玩 Windows 游戏，请安装带有 Proton 的 Steam，或安装 GE-Proton。
settings-playing-proton-not-installed = 未安装
settings-playing-proton-newest = 已安装的最新版本
settings-playing-no-gamescope = 未安装 Gamescope
settings-playing-display-unavailable = 无法获取显示尺寸，显示所有预设。
settings-playing-gamescope-missing-tooltip = 未安装 Gamescope。安装后可在 Gamescope 中运行游戏。
settings-playing-gamescope-linux-only = Gamescope 仅在 Linux 上可用。
settings-playing-gamescope-off = 开启 Gamescope 后才能使用。
settings-playing-gamescope-fullscreen = 以全屏启动游戏
settings-playing-gamescope-resolution = 分辨率
settings-playing-gamescope-framerate = 帧率
settings-playing-gamescope-save-failed = 无法保存 Gamescope 分辨率。{ $error }
settings-playing-no-game-gpu = 无法识别任何 GPU。请连接 GPU 并重启 RPGT。
settings-playing-windows-gpu-reason = RPGT 无法为原生 Windows 游戏选择 GPU。请在 Windows 图形设置中为游戏选择 GPU。
settings-playing-detecting-gpus = 请等待 RPGT 检测此电脑上的 GPU。
settings-playing-gpu-automatic = 自动
settings-playing-game-gpu = 游戏显示 GPU
settings-playing-game-gpu-note = 自动模式会在翻译期间使用桌面 GPU 或集成显卡。
settings-playing-game-gpu-tooltip = 自动模式使用桌面 GPU。如果在独立 GPU 上运行的翻译占用了大部分 GPU 内存，MV 和 MZ 游戏可以改用集成显卡。
settings-activity-keep = 在会话之间保留活动
settings-activity-deleting-reason = 请等待已保存的活动删除完成。
settings-activity-no-session-reason = 请先打开一个活动会话。
settings-activity-delete-button = 删除已保存的活动
settings-activity-deleted = 已删除保存的活动。
settings-activity-delete-failed = 无法删除已保存的活动。{ $error }
settings-activity-delete-heading = 删除已保存的活动？
settings-activity-delete-body = 这会删除以前的活动会话
settings-storage-data = RPGT 数据
settings-storage-open = 打开
settings-storage-size-unavailable = 无法获取大小（{ $error }）
settings-storage-measuring = 正在计算大小…
settings-size-b = { $value } B
settings-size-kib = { $value } KiB
settings-size-mib = { $value } MiB
settings-size-gib = { $value } GiB
settings-size-tib = { $value } TiB
settings-size-pib = { $value } PiB
settings-advanced-monitoring = 实时翻译监控
settings-advanced-request-logging = 请求日志
settings-advanced-on = 开
settings-advanced-request-logging-tooltip = 在本机记录请求和响应文本
settings-error-save-failed = 无法保存 { $key }。{ $error }
settings-error-open-failed = 无法打开 { $path }。{ $error }
settings-error-number-range = 请输入 { $min } 到 { $max } 之间的整数。
settings-error-invalid-endpoint = 请输入有效的 HTTP 或 HTTPS 地址，不要包含凭据或查询参数。
settings-error-folder-missing = 请输入一个包含游戏的现有文件夹路径。
settings-error-folder-duplicate = 此文件夹已在游戏库中。

# Keychain warnings
translator-keychain-session-only = 系统钥匙串不可用。API 密钥只在本次会话中保留。
translator-keychain-read-failed = 无法从系统钥匙串读取 API 密钥。请在翻译引擎中重新输入。
translator-keychain-deferred-migration = 没有可用的系统钥匙串，因此 API 密钥仍像以前一样保存在 config.json 中。钥匙串可用后会自动迁移。

# Licence notices and catalogue licence copy
translator-licence-notice = 许可：{ $id }
translator-licence-notice-terms = 许可：{ $id } · { $terms }
translator-licence-notice-url = 许可：{ $id } · { $url }
translator-licence-notice-terms-url = 许可：{ $id } · { $terms } · { $url }
translator-licence-terms-plamo = 个人和非商业用途免费；商业用途需先在 Preferred Networks 登记，年收入超过 10 亿日元时需另行取得许可
translator-licence-terms-cc-by-4 = 分享模型时，请注明原始 quickmt ja-en 模型的作者（huggingface.co/quickmt/quickmt-ja-en），以及完成 quickmt-ja-en-v2 微调的 Yokii2（huggingface.co/Yokii2/quickmt-ja-en-v2）。
translator-licence-reason-apache-weights = 上游权重和此 GGUF 均为 Apache-2.0，允许在遵守许可和声明条款的前提下本地使用和再分发。
translator-licence-reason-apache-both = 上游权重和指定版本的 GGUF 都指定为 Apache-2.0。
translator-licence-reason-plamo = 上游权重和此官方 GGUF 采用 Preferred Networks 的自定义许可；本地使用免费，商业用途有附加条件。
translator-licence-reason-cc-by-4 = 模型卡将此社区微调模型以 CC BY 4.0 授权。

# Benchmark detail tooltips
translator-benchmark-summary = chrF2 { $chrf } · 通过 { $accepted }/{ $strings } · 完整 { $complete }/{ $strings } · 首次回答代码完好 { $codes_intact }/{ $code_checks } · { $lpm } 行/分
translator-benchmark-reference-complete = { $summary } · 参考译文完整 { $reference }/{ $strings }
translator-benchmark-calibrated-complete = { $summary } · 校准完整率 { $percent }%
translator-benchmark-below = 低于{ $rating } · { $misses }
translator-benchmark-metric-chrf2 = chrF2 { $value } < { $minimum }
translator-benchmark-metric-acceptance = 通过率 % { $value } < { $minimum }
translator-benchmark-metric-completeness = 完整率 % { $value } < { $minimum }

# User model errors
translator-own-error-missing = 找不到 { $path }。请在 翻译引擎 → 自托管 → 我的模型 中重新添加。
translator-own-error-changed = { $path } 在添加后被更改。请重新添加，以便 RPGT 检查。
translator-own-error-not-found = 没有 ID 为 { $id } 的已添加模型
translator-own-error-removed = 已添加的模型 { $id } 已从“我的模型”中移除。请选择其他翻译引擎。
translator-own-error-not-a-file = { $path } 不是文件
translator-own-error-context-too-small =
    { $count ->
       *[other] 此模型的上下文为 { $context } 个 token。RPGT 至少需要 { $minimum } 个。
    }
translator-own-error-cancelled = 已取消添加模型
