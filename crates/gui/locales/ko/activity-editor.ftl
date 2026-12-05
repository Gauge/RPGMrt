# RPGT interface strings — ko: activity-editor.
# Key naming: page-area-thing.

# Activity drawer — header
activity-header-title = 활동
activity-header-close-tooltip = 활동 닫기
activity-header-copy = 복사 ▾
activity-header-copy-filtered = 현재 필터 보기
activity-header-copy-all = 모든 이벤트
activity-header-copy-filtered-wait = 세션 필터를 다 불러올 때까지 기다리세요.
activity-header-save = 파일로 저장
activity-header-saving = 저장하는 중…
activity-header-save-wait = 현재 저장이 끝날 때까지 기다리세요.
activity-header-jump-to-latest = 최신으로 이동
activity-header-unavailable-no-session = 먼저 활동 세션을 여세요.

# Activity drawer — save notices
activity-save-saved-to = { $path }에 저장했습니다
activity-save-failed = 활동을 저장할 수 없습니다: { $error }
activity-save-worker-exited = 저장 작업이 중간에 종료되었습니다.

# Activity drawer — filters
activity-filter-all = 전체  { $count }
activity-filter-translations = 번역  { $count }
activity-filter-ai-requests = AI 요청  { $count }
activity-filter-gameplay = 게임플레이  { $count }
activity-filter-problems = 문제  { $count }
activity-filter-app = 앱  { $count }
activity-filter-game-all = 전체
activity-filter-game-selected-all = 게임: 전체
activity-filter-game-selected = 게임: { $game }
activity-filter-search-hint = ⌕ 로그 검색

# Activity drawer — list states and notices
activity-empty-no-activity = 아직 활동이 없습니다.
activity-empty-no-matches = 이 필터와 일치하는 이벤트가 없습니다.
activity-dropped-earlier =
    { $count ->
       *[other] 이전 이벤트 { $formatted }개가 세션 로그에서 빠졌습니다
    }

# Activity drawer — rows
activity-tag-note = 메모
activity-tag-translated = 번역됨
activity-tag-ai = AI
activity-tag-gameplay = 게임플레이
activity-tag-problem = 문제
activity-tag-app = 앱
activity-row-working-copy = 게임 사본: { $path }
activity-row-copy = 행 복사
activity-result-quality-edited = 품질 수정 · ✓
activity-result-improved = ✓ 개선됨 · { $reason }
activity-result-fixed-on-retry = 재시도로 수정됨 · ✓
activity-result-kept-unchanged = 변경 없이 유지({ $reason }) · ✓
activity-result-partial = 일부만(원본 언어 텍스트가 남아 있음)
activity-result-refused = 서비스가 이 줄을 거부했습니다 · 재시도 대기 중
activity-result-failed = 실패({ $reason })

# Activity drawer — session history
activity-history-this-session = 이번 세션
activity-history-finding = 저장된 세션을 찾는 중…
activity-history-loading = 저장된 활동을 불러오는 중…
activity-history-wait-load = 저장된 세션을 불러올 때까지 기다리세요.
activity-history-choose-openable = 열 수 있는 세션을 선택하세요.
activity-history-worker-stopped = 활동 작업이 예기치 않게 중지되었습니다.
activity-history-list-failed = 저장된 활동 목록을 가져올 수 없습니다: { $error }
activity-history-open-failed = 저장된 활동을 열 수 없습니다: { $error }
activity-history-session-unavailable = 이 활동 세션을 사용할 수 없습니다.
activity-history-warning-both = 지원하지 않는 버전이거나 손상된 기록이 있는 저장된 활동을 건너뛰었습니다.
activity-history-warning-version = 지원하지 않는 버전의 저장된 활동을 건너뛰었습니다.
activity-history-warning-damaged = 저장된 활동에서 손상된 기록을 건너뛰었습니다.
activity-history-session-unclean = { $date } · 예기치 않게 종료됨
activity-history-session-games-unclean = { $date } · { $games } · 예기치 않게 종료됨

# Translation editor — header and loading
editor-header-back = 뒤로
editor-header-title = 번역 편집기
editor-loading = 추출한 줄을 불러오는 중…
editor-worker-stopped = 편집기 작업이 예기치 않게 중지되었습니다.
editor-error-invalid-game-path = 게임 경로가 잘못되었습니다
editor-error-cannot-scan = 이 게임은 검사할 수 없습니다.

# Translation editor — filters and search
editor-search-hint = 원문 또는 번역 검색
editor-filter-all = 전체  { $count }
editor-filter-failed = 실패  { $count }
editor-filter-partly = 일부  { $count }
editor-filter-unreviewed = 검토 안 함  { $count }
editor-filter-reviewed = 검토함  { $count }

# Translation editor — table columns, rows, and footer
editor-column-where = 위치
editor-column-original = 원문
editor-column-translation = 번역
editor-row-failed = 실패
editor-row-no-answer = 아직 번역 없음
editor-footer-filtering = 필터링하는 중…
editor-footer-saving = 저장하는 중…
editor-footer-search-matches =
    { $total ->
       *[other] { $total_formatted }줄 중 { $matched }줄 일치
    }
editor-footer-showing =
    { $total ->
       *[other] { $total_formatted }줄 중 { $shown }줄 표시
    }

# Translation editor — location labels
editor-place-map = 맵 { $id }
editor-place-map-named = 맵 { $id } · { $name }
editor-place-troop = 적 그룹 { $id }
editor-place-common-event = 공통 이벤트 { $id }
editor-place-plugins = 플러그인
editor-place-menus-and-terms = 메뉴 및 용어
editor-place-database = 데이터베이스
editor-detail-event-page = 이벤트 { $event } · { $page }페이지
editor-detail-event-page-speaker = 이벤트 { $event } · { $page }페이지 · { $speaker }
editor-detail-command = 명령 { $number }
editor-detail-command-speaker = 명령 { $number } · { $speaker }
editor-field-word = 단어 { $index }
editor-field-comment-tag = 주석 태그 { $name }

# Translation editor — detail pane
editor-detail-no-matches = 필터와 일치하는 줄이 없습니다.
editor-detail-original = 원문
editor-detail-translation = 번역
editor-detail-translation-source-none = 번역 출처: —
editor-detail-translation-source-model = 번역 출처: { $model }
editor-detail-translation-source-translated = 번역 출처: 번역
editor-detail-translation-source-improved = 번역 출처: 개선
editor-detail-translation-source-manual = 번역 출처: 직접 입력
editor-detail-translation-source-imported = 번역 출처: 가져옴
editor-action-save = 저장
editor-action-improve = 개선
editor-detail-improving = { $name }(으)로 개선하는 중…

# Translation editor — disabled tooltips and validation errors
editor-disabled-saving = 현재 편집이 저장될 때까지 기다리세요.
editor-disabled-improving = 개선이 끝날 때까지 기다리세요.
editor-disabled-no-changes = 저장하지 않은 변경 사항이 없습니다.
editor-disabled-editor-busy = 편집기 작업이 끝날 때까지 기다리세요.
editor-save-empty = 먼저 번역을 입력하세요.
editor-save-codes-mismatch = 코드가 원문과 일치해야 합니다.
editor-save-codes-mismatch-before-save = 이 변경 사항을 저장하려면 코드가 원문과 일치해야 합니다.
editor-improve-missing-line = 개선 결과에 이 줄이 없습니다
editor-improve-line-changed = 이 줄이 변경되었습니다. 현재 번역을 보려면 편집기를 다시 여세요.

# Translation editor — code chips and draft input
editor-draft-hint = 번역을 입력하거나 개선을 누르세요
editor-chip-tooltip = 클릭하여 선택한 다음 텍스트 안을 클릭해 옮깁니다. Delete 키를 누르면 코드 전체가 삭제됩니다.
editor-chip-remove = 코드 제거
editor-chip-insert = 코드 삽입 ▾

# Translation editor — discard confirmation modal
editor-discard-title = 저장하지 않은 편집을 버리시겠습니까?
editor-discard-body = 이 줄의 변경 사항이 아직 저장되지 않았습니다.
editor-discard-continue = 계속 편집
editor-discard-confirm = 변경 사항 버리기
