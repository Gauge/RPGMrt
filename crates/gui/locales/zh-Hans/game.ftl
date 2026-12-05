# Game page, job status, and shared disabled-reason strings — English.
# Key naming: page-area-thing.

# Empty state
game-empty-heading = 选择一个游戏

# Primary and menu actions
game-action-play = {"▶"} 开始游戏
game-action-close-game = {"■"} 关闭游戏
game-action-translate = 翻译
game-action-stop = 停止
game-action-continue = 继续
game-action-configure = 配置
game-action-translate-again = 全部重新翻译
game-action-clear-queued = 清除排队的行

# Action tooltips
game-action-close-game-help = 关闭游戏并保存本次会话的翻译。
game-action-stop-help = 在当前批次完成后停止，已完成的行会保留。
game-action-stop-preparing-help = 停止准备，下次开始游戏时将从头开始。
game-action-continue-help = 翻译自动修复剩余的行。游戏时会优先处理这些行。
game-action-clear-queued-help = 清除自动修复中排队的行。
game-action-translate-again-help = 重新翻译每一行。你编辑过的行会保留。

# Launch button progress
game-launch-starting = 正在启动…
game-launch-preparing = 正在准备…
game-launch-copying = 正在复制…
game-launch-copying-percent = 正在复制… { $percent }%

# Auto fix toggle and hints
game-autofix-toggle = 自动修复
game-autofix-toggle-help = 游玩时翻译你看到的未翻译文本，以及该地图或菜单的其余部分，并实时替换为译文。
game-autofix-unsupported = 此引擎不支持监视游戏
game-autofix-hardware-reason = 此电脑无法同时运行游戏和翻译模型，因此自动修复默认关闭。你看到的未翻译文本会排队，等待下次翻译。
game-autofix-finished =
    { $count ->
       *[other] 自动修复已完成上次会话中的 { $formatted } 行。
    }
game-autofix-finished-with-failed =
    { $count ->
       *[other] 自动修复已完成上次会话中的 { $formatted } 行。未能完成的 { $failed_formatted } 行已列在活动中。
    }

# Status hints under the action row
game-status-switching-to-copy = 正在将翻译写入游戏副本…
game-status-switching-to-load-time = 正在切换到加载时翻译…
game-status-live-pending = 翻译已实时生效，下次启动游戏时会写入游戏
game-status-already-in-language = 此游戏已经是{ $language }。

# Notices
game-notice-il2cpp-off = 此游戏使用 IL2CPP 构建。请在 设置 → 游戏 中开启“Unity IL2CPP 游戏”。
game-notice-translation-in-copy = 无法写入游戏文件夹，因此翻译文件保存在游戏副本中

# Token and cost estimate
game-tokens-estimate = 预计 token · 输入 { $input } · 输出 { $output }
game-tokens-estimate-cost = 预计 token · 输入 { $input } · 输出 { $output } · {"≈"} ${ $cost } USD
game-tokens-estimate-help = 未翻译行的大致用量。上下文、推理和重试可能会增加服务费用。
game-tokens-estimating = 正在估算费用…

# More menu
game-more-open-copy = 打开游戏副本
game-more-open-copy-disabled = 翻译或开始游戏后会创建游戏副本。
game-more-open-original = 打开原始文件夹
game-more-edit-translations = 编辑翻译…
game-more-rebuild-copy = 重建游戏副本…
game-more-clear = 清除翻译…
game-more-clear-pair = 清除 { $source } → { $target } 的翻译…
game-more-choose-source = 请先选择源语言。
game-more-draw-time = 显示时替换文本
game-more-draw-time-subtitle = 可以解决部分翻译相关问题
game-more-full-copy = 完整副本
game-more-full-copy-subtitle = 将翻译写入复制的文件

# Mode tooltips and disabled reasons
game-mode-draw-time-help = 开启：不翻译游戏内存中的任何内容。消息、选项、名称、帮助文本和战斗文本会在显示时，使用同一个翻译文件进行翻译。插件拼接生成的文本可能保持未翻译，自动修复会在画面上发现它。{"\u000A"}关闭：在加载时翻译（默认）。
game-mode-draw-time-unavailable = 此引擎不支持仅画面翻译。
game-mode-draw-time-in-copy = 游戏副本中不使用。
game-mode-copy-always = 此引擎始终在游戏副本中翻译。
game-mode-copy-overridden = 设置文件已为所有游戏指定 translation_mode。

# Confirmation dialogs
game-confirm-cancel = 取消
game-confirm-forget-title = 清除自动修复尚未处理的行？
game-confirm-forget-body = 这些行将移出已显示列表，排队数归零。已显示在画面上的译文会保留；再次看到的未翻译文本会重新排队。
game-confirm-forget-confirm = 清除这些行
game-confirm-clear-title = 清除 { $source } → { $target } 的翻译？
game-confirm-clear-body = 只清除此游戏的翻译。当前翻译会保留为备份。
game-confirm-clear-confirm = 是，清除
game-confirm-switch-title = 切换到加载时翻译？
game-confirm-switch-changed =
    { $count ->
       *[other] 游戏副本中有 { $formatted } 个数据文件在 RPGT 之外被修改：{ $files }。
    }
game-confirm-switch-changed-more =
    { $count ->
       *[other] 游戏副本中有 { $formatted } 个数据文件在 RPGT 之外被修改：{ $files } 以及另外 { $more } 个。
    }
game-confirm-switch-backup = 切换会恢复原始文件。你的修改会备份在游戏副本的 { $dir }/ 中。翻译和存档会保留。
game-confirm-switch-confirm = 切换
game-confirm-rebuild-title = 重建游戏副本？
game-confirm-rebuild-body = 用原始文件替换损坏的文件
game-confirm-rebuild-replace-saves = 同时替换存档
game-confirm-rebuild-confirm = 重建

# Progress card
game-progress-speed = { $speed } 行/分
game-progress-translating = 正在翻译
game-progress-translating-eta = 正在翻译 · { $eta }
game-progress-translating-switching = 正在翻译 · 正在切换到 { $model }…
game-progress-translating-stage = 正在翻译 · { $stage }
game-progress-paused-switch = 已暂停：{ $model } 无法翻译（{ $error }）。请在翻译引擎中选择其他模型以继续，或按停止。
game-progress-autofix = 自动修复
game-progress-autofix-eta = 自动修复 · { $eta }
game-progress-autofix-stopped = 自动修复已停止
game-progress-percent-translated = 已翻译 { $percent }%

# Untranslated lines report card
game-untranslated-heading =
    { $count ->
       *[other] 翻译已完成，仍有 { $formatted } 行未翻译
    }
game-untranslated-more = 还有 { $formatted } 行
game-untranslated-translator-settings = 翻译引擎设置
game-untranslated-open-editor = 打开编辑器
game-untranslated-editor-open = 编辑器已打开。

# Error and boot report banners
game-banner-details = 详情
game-banner-retry = 重试
game-boot-warnings = 游戏警告
game-boot-errors =
    { $count ->
       *[other] 游戏在游玩期间报告了 { $formatted } 个错误。
    }
game-error-autofix = 自动修复未能完成一个批次。
game-error-translate = 翻译未能完成。
game-error-launch = 游戏无法启动。
game-error-launch-reason = 游戏无法启动：{ $reason }。
game-error-rebuild = 无法重建游戏副本。
game-error-scan = 无法扫描游戏。
game-error-clear-cache = 无法清除翻译。
game-error-probe = 无法连接服务器。
game-error-download = 无法下载模型。
game-error-add-model = 无法添加模型文件。
game-error-switch = 无法切换游戏副本。
game-error-source-unsure = 无法检测源语言。请在上方选择后重试。
game-error-read-pair = 无法读取此语言对已翻译的游戏。{ $error }
game-error-read-autofix = 无法读取自动修复剩余的行：{ $error }
game-error-read-coverage = 无法读取未翻译文本队列：{ $error }
game-error-save-autofix = 无法保存自动修复。{ $error }
game-error-library-panicked = 游戏库刷新线程异常终止
game-error-worker-panicked = 工作线程异常终止，日志中记录了进行到哪一步
game-error-read-boot-log = 无法读取游戏错误日志：{ $error }

# Job labels (status bar)
game-job-scan = 正在扫描
game-job-translate = 正在翻译
game-job-autofix = 自动修复
game-job-inject = 正在应用翻译
game-job-rebuild = 正在重建游戏副本
game-job-launch = 正在启动
game-job-clear-cache = 正在清除缓存
game-job-probe = 正在检查服务器
game-job-download = 正在下载模型
game-job-add-model = 正在检查模型文件
game-job-switch = 正在切换游戏的翻译方式

# Disabled-control wait reasons
game-wait-autofix-io = 请等待自动修复完成保存或加载。
game-wait-close-game = 请先关闭游戏。
game-wait-start-translation = 请先开始翻译。
game-wait-autofix-other-game = 自动修复正在处理另一个游戏。
game-wait-editor = 请等待编辑器完成。
game-wait-play-for-copy = 请先开始一次游戏以创建游戏副本。
game-wait-stop-autofix = 请先停止自动修复。
game-wait-game-not-running = 游戏未在运行。
game-wait-close-before-start = 请先关闭游戏再重新启动。
game-wait-game-start = 请等待游戏启动。
game-wait-different-target = 请选择其他目标语言进行翻译。
game-wait-download-model = 请先在翻译引擎标签页下载 { $model }。
game-wait-choose-translator = 请先在翻译引擎标签页选择翻译引擎。
game-wait-close-for-inject = 关闭游戏以完成应用翻译。
game-wait-updating = 请等待游戏副本更新完成。
game-wait-autofix-finishing = 请等待自动修复处理完已显示的行，或按停止。
game-wait-current-op = 请等待当前操作完成。
game-wait-close-waiting-inject = 请关闭正在等待应用翻译的游戏。
game-wait-translate = 请等待翻译完成，或在游戏页面按停止。
game-wait-switching = 请等待游戏副本切换完成。
game-wait-download = 请等待下载完成，或按取消。
