# Game page, job status, and shared disabled-reason strings — English.
# Key naming: page-area-thing.

# Empty state
game-empty-heading = 게임을 선택하세요

# Primary and menu actions
game-action-play = {"▶"} 플레이
game-action-close-game = {"■"} 게임 닫기
game-action-translate = 번역
game-action-stop = 중지
game-action-continue = 계속
game-action-configure = 설정
game-action-translate-again = 모두 다시 번역
game-action-clear-queued = 대기 중인 줄 지우기

# Action tooltips
game-action-close-game-help = 게임을 닫고 이번 세션의 번역을 저장합니다.
game-action-stop-help = 현재 배치가 끝나면 중지합니다. 완료된 줄은 유지됩니다.
game-action-stop-preparing-help = 준비를 중지합니다. 다음에 플레이하면 처음부터 다시 시작합니다.
game-action-continue-help = 자동 수정에 남은 줄을 번역합니다. 플레이 중에는 이 줄을 먼저 처리합니다.
game-action-clear-queued-help = 자동 수정에서 대기 중인 줄을 지웁니다.
game-action-translate-again-help = 모든 줄을 다시 번역합니다. 직접 편집한 줄은 유지됩니다.

# Launch button progress
game-launch-starting = 시작하는 중…
game-launch-preparing = 준비하는 중…
game-launch-copying = 복사하는 중…
game-launch-copying-percent = 복사하는 중… { $percent }%

# Auto fix toggle and hints
game-autofix-toggle = 자동 수정
game-autofix-toggle-help = 플레이하는 동안 화면에 보이는 번역되지 않은 텍스트와 해당 맵이나 메뉴의 나머지 텍스트를 번역하고, 번역 결과를 바로 바꿔 넣습니다.
game-autofix-unsupported = 이 엔진에서는 게임 감시를 사용할 수 없습니다
game-autofix-hardware-reason = 이 PC는 게임과 번역 모델을 동시에 실행할 수 없으므로 자동 수정이 꺼진 상태로 시작합니다. 화면에 보이는 번역되지 않은 텍스트는 다음 번역을 위해 대기열에 추가됩니다.
game-autofix-finished =
    { $count ->
       *[other] 자동 수정이 지난 세션의 { $formatted }줄을 완료했습니다.
    }
game-autofix-finished-with-failed =
    { $count ->
       *[other] 자동 수정이 지난 세션의 { $formatted }줄을 완료했습니다. 처리하지 못한 { $failed_formatted }줄은 활동에 표시됩니다.
    }

# Status hints under the action row
game-status-switching-to-copy = 게임 사본에 번역을 쓰는 중…
game-status-switching-to-load-time = 로드 시 번역으로 전환하는 중…
game-status-live-pending = 번역이 지금 화면에 적용되어 있습니다. 다음에 게임을 시작할 때 게임에 반영됩니다.
game-status-already-in-language = 이 게임은 이미 { $language }입니다.

# Notices
game-notice-il2cpp-off = 이 게임은 IL2CPP로 빌드되었습니다. 설정 → 게임에서 “Unity IL2CPP 게임”을 켜세요.
game-notice-translation-in-copy = 게임 폴더에 쓸 수 없으므로 번역 파일은 게임 사본에 보관됩니다

# Token and cost estimate
game-tokens-estimate = 예상 토큰 · 입력 { $input } · 출력 { $output }
game-tokens-estimate-cost = 예상 토큰 · 입력 { $input } · 출력 { $output } · {"≈"} ${ $cost } USD
game-tokens-estimate-help = 번역되지 않은 줄의 대략적인 사용량입니다. 문맥, 추론, 재시도로 서비스 요금이 늘어날 수 있습니다.
game-tokens-estimating = 비용을 추정하는 중…

# More menu
game-more-open-copy = 게임 사본 열기
game-more-open-copy-disabled = 번역하거나 플레이하면 게임 사본이 만들어집니다.
game-more-open-original = 원본 폴더 열기
game-more-edit-translations = 번역 편집…
game-more-rebuild-copy = 게임 사본 다시 만들기…
game-more-clear = 번역 지우기…
game-more-clear-pair = { $source } → { $target } 번역 지우기…
game-more-choose-source = 먼저 원본 언어를 선택하세요.
game-more-draw-time = 표시할 때 텍스트 변경
game-more-draw-time-subtitle = 번역 관련 문제 일부를 해결할 수 있습니다
game-more-full-copy = 전체 복사본
game-more-full-copy-subtitle = 복사한 파일에 번역을 씁니다

# Mode tooltips and disabled reasons
game-mode-draw-time-help = 켜기: 게임 메모리의 내용은 번역하지 않습니다. 메시지, 선택지, 이름, 도움말, 전투 대사는 같은 번역 파일을 사용해 화면에 나타날 때 번역됩니다. 플러그인이 조각을 이어 만드는 텍스트는 번역되지 않을 수 있지만, 자동 수정이 화면에서 찾아냅니다.{"\u000A"}끄기: 불러올 때 번역합니다(기본값).
game-mode-draw-time-unavailable = 이 엔진에서는 화면 전용 번역을 사용할 수 없습니다.
game-mode-draw-time-in-copy = 게임 사본에서는 사용하지 않습니다.
game-mode-copy-always = 이 엔진은 항상 게임 사본에서 번역됩니다.
game-mode-copy-overridden = 설정 파일에서 모든 게임에 translation_mode가 지정되어 있습니다.

# Confirmation dialogs
game-confirm-cancel = 취소
game-confirm-forget-title = 자동 수정에 남은 줄을 지우시겠습니까?
game-confirm-forget-body = 이 줄들은 표시된 목록에서 빠지고 대기 중은 0이 됩니다. 이미 화면에 있는 번역은 유지되며, 번역되지 않은 텍스트를 다시 보면 다시 대기열에 추가됩니다.
game-confirm-forget-confirm = 이 줄 지우기
game-confirm-clear-title = { $source } → { $target } 번역을 지우시겠습니까?
game-confirm-clear-body = 이 게임의 번역만 지웁니다. 현재 번역은 백업으로 보관됩니다.
game-confirm-clear-confirm = 예, 지웁니다
game-confirm-switch-title = 로드 시 번역으로 전환하시겠습니까?
game-confirm-switch-changed =
    { $count ->
       *[other] 게임 사본의 데이터 파일 { $formatted }개가 RPGT 외부에서 변경되었습니다: { $files }.
    }
game-confirm-switch-changed-more =
    { $count ->
       *[other] 게임 사본의 데이터 파일 { $formatted }개가 RPGT 외부에서 변경되었습니다: { $files } 외 { $more }개.
    }
game-confirm-switch-backup = 전환하면 원본 파일로 되돌립니다. 변경 내용은 게임 사본의 { $dir }/에 백업됩니다. 번역과 세이브 파일은 유지됩니다.
game-confirm-switch-confirm = 전환
game-confirm-rebuild-title = 게임 사본을 다시 만드시겠습니까?
game-confirm-rebuild-body = 손상된 파일을 원본 파일로 바꿉니다
game-confirm-rebuild-replace-saves = 세이브 파일도 바꾸기
game-confirm-rebuild-confirm = 다시 만들기

# Progress card
game-progress-speed = { $speed }줄/분
game-progress-translating = 번역 중
game-progress-translating-eta = 번역 중 · { $eta }
game-progress-translating-switching = 번역 중 · { $model }(으)로 전환하는 중…
game-progress-translating-stage = 번역 중 · { $stage }
game-progress-paused-switch = 일시 중지됨: { $model }이(가) 번역하지 못했습니다({ $error }). 계속하려면 번역 엔진에서 다른 모델을 선택하거나 중지를 누르세요.
game-progress-autofix = 자동 수정
game-progress-autofix-eta = 자동 수정 · { $eta }
game-progress-autofix-stopped = 자동 수정이 중지됨
game-progress-percent-translated = { $percent }% 번역됨

# Untranslated lines report card
game-untranslated-heading =
    { $count ->
       *[other] 번역했지만 { $formatted }줄이 아직 번역되지 않았습니다
    }
game-untranslated-more = 외 { $formatted }줄
game-untranslated-translator-settings = 번역 엔진 설정
game-untranslated-open-editor = 편집기 열기
game-untranslated-editor-open = 편집기가 이미 열려 있습니다.

# Error and boot report banners
game-banner-details = 자세히
game-banner-retry = 다시 시도
game-boot-warnings = 게임 경고
game-boot-errors =
    { $count ->
       *[other] 플레이 중 게임에서 오류 { $formatted }개를 보고했습니다.
    }
game-error-autofix = 자동 수정이 배치를 완료하지 못했습니다.
game-error-translate = 번역을 완료하지 못했습니다.
game-error-launch = 게임을 시작할 수 없습니다.
game-error-launch-reason = 게임을 시작할 수 없습니다: { $reason }.
game-error-rebuild = 게임 사본을 다시 만들 수 없습니다.
game-error-scan = 게임을 검사할 수 없습니다.
game-error-clear-cache = 번역을 지울 수 없습니다.
game-error-probe = 서버에 연결할 수 없습니다.
game-error-download = 모델을 다운로드할 수 없습니다.
game-error-add-model = 모델 파일을 추가할 수 없습니다.
game-error-switch = 게임 사본을 전환할 수 없습니다.
game-error-source-unsure = 원본 언어를 감지할 수 없습니다. 위에서 선택한 후 다시 시도하세요.
game-error-read-pair = 이 언어 쌍으로 번역한 게임을 읽을 수 없습니다. { $error }
game-error-read-autofix = 자동 수정에 남은 줄을 읽을 수 없습니다: { $error }
game-error-read-coverage = 번역되지 않은 텍스트 대기열을 읽을 수 없습니다: { $error }
game-error-save-autofix = 자동 수정을 저장할 수 없습니다. { $error }
game-error-library-panicked = 라이브러리 새로 고침 스레드가 비정상 종료되었습니다
game-error-worker-panicked = 작업 스레드가 비정상 종료되었습니다. 어디까지 진행되었는지는 로그에서 볼 수 있습니다.
game-error-read-boot-log = 게임 오류 로그를 읽을 수 없습니다: { $error }

# Job labels (status bar)
game-job-scan = 검사 중
game-job-translate = 번역 중
game-job-autofix = 자동 수정
game-job-inject = 번역 적용 중
game-job-rebuild = 게임 사본 다시 만드는 중
game-job-launch = 시작하는 중
game-job-clear-cache = 캐시 지우는 중
game-job-probe = 서버 확인 중
game-job-download = 모델 다운로드 중
game-job-add-model = 모델 파일 확인 중
game-job-switch = 게임 번역 방식 전환 중

# Disabled-control wait reasons
game-wait-autofix-io = 자동 수정이 줄 저장 또는 불러오기를 마칠 때까지 기다리세요.
game-wait-close-game = 먼저 게임을 닫으세요.
game-wait-start-translation = 먼저 번역을 시작하세요.
game-wait-autofix-other-game = 자동 수정이 다른 게임에서 작동 중입니다.
game-wait-editor = 편집기 작업이 끝날 때까지 기다리세요.
game-wait-play-for-copy = 먼저 한 번 플레이하여 게임 사본을 만드세요.
game-wait-stop-autofix = 먼저 자동 수정을 중지하세요.
game-wait-game-not-running = 게임이 실행 중이 아닙니다.
game-wait-close-before-start = 다시 시작하기 전에 게임을 닫으세요.
game-wait-game-start = 게임이 시작될 때까지 기다리세요.
game-wait-different-target = 번역하려면 다른 대상 언어를 선택하세요.
game-wait-download-model = 먼저 번역 엔진 탭에서 { $model }을(를) 다운로드하세요.
game-wait-choose-translator = 먼저 번역 엔진 탭에서 번역 엔진을 선택하세요.
game-wait-close-for-inject = 번역 적용을 마치려면 게임을 닫으세요.
game-wait-updating = 게임 사본 업데이트가 끝날 때까지 기다리세요.
game-wait-autofix-finishing = 자동 수정이 표시된 줄을 마칠 때까지 기다리거나 중지를 누르세요.
game-wait-current-op = 현재 작업이 끝날 때까지 기다리세요.
game-wait-close-waiting-inject = 번역 적용을 기다리는 게임을 닫으세요.
game-wait-translate = 번역이 끝날 때까지 기다리거나 게임 페이지에서 중지를 누르세요.
game-wait-switching = 게임 사본 전환이 끝날 때까지 기다리세요.
game-wait-download = 다운로드가 끝날 때까지 기다리거나 취소를 누르세요.
