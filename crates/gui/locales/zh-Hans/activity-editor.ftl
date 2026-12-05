# RPGT interface strings — zh-Hans: activity-editor.
# Key naming: page-area-thing.

# Activity drawer — header
activity-header-title = 活动
activity-header-close-tooltip = 关闭活动
activity-header-copy = 复制 ▾
activity-header-copy-filtered = 当前筛选视图
activity-header-copy-all = 所有事件
activity-header-copy-filtered-wait = 请等待会话筛选加载完成。
activity-header-save = 保存到文件
activity-header-saving = 正在保存…
activity-header-save-wait = 请等待当前保存完成。
activity-header-jump-to-latest = 跳到最新
activity-header-unavailable-no-session = 请先打开一个活动会话。

# Activity drawer — save notices
activity-save-saved-to = 已保存到 { $path }
activity-save-failed = 无法保存活动：{ $error }
activity-save-worker-exited = 保存进程已退出。

# Activity drawer — filters
activity-filter-all = 全部  { $count }
activity-filter-translations = 翻译  { $count }
activity-filter-ai-requests = AI 请求  { $count }
activity-filter-gameplay = 游戏过程  { $count }
activity-filter-problems = 问题  { $count }
activity-filter-app = 应用  { $count }
activity-filter-game-all = 全部
activity-filter-game-selected-all = 游戏：全部
activity-filter-game-selected = 游戏：{ $game }
activity-filter-search-hint = ⌕ 搜索日志

# Activity drawer — list states and notices
activity-empty-no-activity = 还没有活动。
activity-empty-no-matches = 没有符合这些筛选条件的事件。
activity-dropped-earlier =
    { $count ->
       *[other] { $formatted } 个较早的事件已移出会话日志
    }

# Activity drawer — rows
activity-tag-note = 备注
activity-tag-translated = 已翻译
activity-tag-ai = AI
activity-tag-gameplay = 游戏过程
activity-tag-problem = 问题
activity-tag-app = 应用
activity-row-working-copy = 游戏副本：{ $path }
activity-row-copy = 复制此行
activity-result-quality-edited = 质量修改 · ✓
activity-result-improved = ✓ 已改进 · { $reason }
activity-result-fixed-on-retry = 重试后修复 · ✓
activity-result-kept-unchanged = 保持不变（{ $reason }） · ✓
activity-result-partial = 部分翻译（仍有源语言文本）
activity-result-refused = 服务拒绝了此行 · 等待重试
activity-result-failed = 失败（{ $reason }）

# Activity drawer — session history
activity-history-this-session = 本次会话
activity-history-finding = 正在查找已保存的会话…
activity-history-loading = 正在加载已保存的活动…
activity-history-wait-load = 请等待已保存的会话加载完成。
activity-history-choose-openable = 请选择一个可以打开的会话。
activity-history-worker-stopped = 活动进程意外停止。
activity-history-list-failed = 无法列出已保存的活动：{ $error }
activity-history-open-failed = 无法打开已保存的活动：{ $error }
activity-history-session-unavailable = 此活动会话不可用。
activity-history-warning-both = 已跳过版本不受支持或记录损坏的已保存活动。
activity-history-warning-version = 已跳过版本不受支持的已保存活动。
activity-history-warning-damaged = 已跳过已保存活动中损坏的记录。
activity-history-session-unclean = { $date } · 意外结束
activity-history-session-games-unclean = { $date } · { $games } · 意外结束

# Translation editor — header and loading
editor-header-back = 返回
editor-header-title = 翻译编辑器
editor-loading = 正在加载提取的行…
editor-worker-stopped = 编辑器进程意外停止。
editor-error-invalid-game-path = 游戏路径无效
editor-error-cannot-scan = 无法扫描此游戏。

# Translation editor — filters and search
editor-search-hint = 搜索原文或译文
editor-filter-all = 全部  { $count }
editor-filter-failed = 失败  { $count }
editor-filter-partly = 部分  { $count }
editor-filter-unreviewed = 未审阅  { $count }
editor-filter-reviewed = 已审阅  { $count }

# Translation editor — table columns, rows, and footer
editor-column-where = 位置
editor-column-original = 原文
editor-column-translation = 译文
editor-row-failed = 失败
editor-row-no-answer = 尚无译文
editor-footer-filtering = 正在筛选…
editor-footer-saving = 正在保存…
editor-footer-search-matches =
    { $total ->
       *[other] { $total_formatted } 行中有 { $matched } 行匹配
    }
editor-footer-showing =
    { $total ->
       *[other] 显示 { $total_formatted } 行中的 { $shown } 行
    }

# Translation editor — location labels
editor-place-map = 地图 { $id }
editor-place-map-named = 地图 { $id } · { $name }
editor-place-troop = 敌群 { $id }
editor-place-common-event = 公共事件 { $id }
editor-place-plugins = 插件
editor-place-menus-and-terms = 菜单和用语
editor-place-database = 数据库
editor-detail-event-page = 事件 { $event } · 第 { $page } 页
editor-detail-event-page-speaker = 事件 { $event } · 第 { $page } 页 · { $speaker }
editor-detail-command = 指令 { $number }
editor-detail-command-speaker = 指令 { $number } · { $speaker }
editor-field-word = 词语 { $index }
editor-field-comment-tag = 注释标签 { $name }

# Translation editor — detail pane
editor-detail-no-matches = 没有符合筛选条件的行。
editor-detail-original = 原文
editor-detail-translation = 译文
editor-detail-translation-source-none = 译文来源：—
editor-detail-translation-source-model = 译文来源：{ $model }
editor-detail-translation-source-translated = 译文来源：翻译
editor-detail-translation-source-improved = 译文来源：改进
editor-detail-translation-source-manual = 译文来源：手动
editor-detail-translation-source-imported = 译文来源：导入
editor-action-save = 保存
editor-action-improve = 改进
editor-detail-improving = 正在使用 { $name } 改进…

# Translation editor — disabled tooltips and validation errors
editor-disabled-saving = 请等待当前编辑保存完成。
editor-disabled-improving = 请等待改进完成。
editor-disabled-no-changes = 没有未保存的更改。
editor-disabled-editor-busy = 请等待编辑器完成。
editor-save-empty = 请先输入译文。
editor-save-codes-mismatch = 代码必须与原文一致。
editor-save-codes-mismatch-before-save = 代码必须与原文一致才能保存此更改。
editor-improve-missing-line = 改进未返回此行
editor-improve-line-changed = 此行已更改。请重新打开编辑器查看当前译文。

# Translation editor — code chips and draft input
editor-draft-hint = 输入译文，或按改进
editor-chip-tooltip = 单击选中，然后在文本中单击以移动。按 Delete 删除整个代码。
editor-chip-remove = 删除代码
editor-chip-insert = 插入代码 ▾

# Translation editor — discard confirmation modal
editor-discard-title = 放弃未保存的编辑？
editor-discard-body = 你对此行的更改尚未保存。
editor-discard-continue = 继续编辑
editor-discard-confirm = 放弃更改
