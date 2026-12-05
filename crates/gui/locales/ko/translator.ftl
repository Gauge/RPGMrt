# RPGT interface strings — ko: translator, own models, settings.
# Key naming: page-area-thing.

# Shared translator / settings actions and status
translator-common-cancel = 취소
translator-common-use = 사용
translator-common-in-use = ✓ 사용 중
translator-common-test = 테스트
translator-common-remove = 제거
translator-common-file-error = 파일 오류
translator-common-remove-failed = 모델을 제거할 수 없습니다: { $error }

# File sizes (decimal MB/GB used in Translator)
translator-size-mb = { $value } MB
translator-size-gb = { $value } GB

# Pair ratings
translator-rating-good = 좋음
translator-rating-ok = 보통
translator-rating-poor = 미흡
translator-rating-other-pair = 다른 언어 쌍
translator-rating-unrated = 평가 없음
translator-rating-synthetic-detail = 합성 데이터 { $detail }
translator-rating-human-detail = 사람 참조 번역 { $detail }

# Language pair picker and restrictions
translator-pair-label = 언어 쌍
translator-pair-choose-source = 먼저 원본 언어를 선택하세요.
translator-pair-only = { $pairs }만 번역합니다
translator-pair-refusal-generic = 이 모델은 { $source } → { $target }을(를) 번역하지 않습니다. 번역 엔진 페이지에서 다른 모델을 선택하세요.
translator-pair-refusal-only = 이 모델은 { $pairs }만 번역하며 { $source } → { $target }은(는) 번역하지 않습니다. 번역 엔진 페이지에서 다른 모델을 선택하세요.
translator-pair-test-closed = 언어 쌍 테스트 화면이 닫혔습니다

# Translation hardware (shared by Translator and Settings)
translator-hardware-device = 번역 장치
translator-hardware-automatic-recommended = 자동(권장)
translator-hardware-cpu-only = CPU만
translator-hardware-translating-on = { $device }에서 번역
translator-hardware-selected-device = 선택한 장치 · { $device }
translator-hardware-detecting = 이 PC의 하드웨어를 감지하는 중…
translator-hardware-gpu-unavailable = 선택한 GPU를 사용할 수 없습니다. 자동을 사용합니다.
translator-hardware-no-model-fits = { $gpu }에 맞는 카탈로그 모델이 없습니다. 시스템 메모리에 맞는 모델은 CPU를 사용합니다.

# Translator page heading, tabs, and in-use strip
translator-heading = 번역 엔진
translator-source-self-host = 셀프 호스트
translator-source-local = 로컬
translator-source-external = 외부
translator-tab-self-host = 셀프 호스트   { $catalogue }
translator-tab-self-host-own = 셀프 호스트   { $catalogue } + { $own }
translator-tab-local = 로컬   { $count }
translator-tab-external = 외부   { $count }
translator-location-this-pc = 이 PC
translator-summary-place = { $name } · { $source } · { $place }
translator-summary-speed = { $name } · 지난 실행 { $speed }줄/분
translator-summary-place-speed = { $name } · { $source } · { $place } · 지난 실행 { $speed }줄/분
translator-in-use-label = 사용 중
translator-in-use-choose-first = 먼저 번역 엔진을 선택하세요.
translator-in-use-last-speed = 지난 실행 { $speed }줄/분
translator-status-setup = 번역 엔진을 설정하세요
translator-status-cant-run = 이 PC에서 실행할 수 없음
translator-status-download-needed = 다운로드 필요
translator-status-ready = 준비됨
translator-status-selected = 선택됨
translator-status-downloading = 다운로드 중

# Translator table column headers
translator-col-model = 모델
translator-col-rating = 평가
translator-col-size = 크기
translator-col-speed = 속도
translator-col-quality = 품질
translator-col-service = 서비스
translator-col-thinking = 추론
translator-col-pair-test = 언어 쌍 테스트
translator-col-connection = 연결
translator-col-address = 주소
translator-col-privacy = 개인 정보

# Self Host catalogue badges, speed, quality, downloads, and fit
translator-badge-fastest-cpu = CPU에서 가장 빠름
translator-badge-best-pair = 이 언어 쌍에 가장 적합
translator-speed-measured = { $speed }/분
translator-speed-estimated = ~{ $speed }/분
translator-speed-low-vram = GPU 여유 메모리가 부족합니다. GPU를 많이 쓰는 앱을 닫으세요. 모델이 느리게 실행되거나 시작되지 않을 수 있습니다.
translator-speed-no-benchmark = 이 모델의 속도 벤치마크가 없습니다
translator-quality-tooltip = 평가용으로 따로 둔 벤치마크의 종합 품질 점수
translator-fit-wont-fit-try-gpu = { $reason } 번역 장치에서 자동 또는 GPU를 선택하세요.
translator-fit-wont-fit-smaller = { $reason } 더 작은 모델을 선택하세요.
translator-download-stage = 모델 다운로드 중
translator-download-heading = { $model } 다운로드 중
translator-download-progress = { $done } / { $total }
translator-model-download = 다운로드
translator-model-resume = 이어 받기
translator-model-choose = 모델 선택
translator-error-read-speeds = 이 PC의 모델 속도를 읽을 수 없습니다: { $error }
translator-error-save-thinking = 추론 설정을 저장할 수 없습니다. { $error }

# Local AI services tab
translator-local-check-again = { $icon } 다시 확인
translator-local-checking-reason = 로컬 서비스 확인이 끝날 때까지 기다리세요.
translator-local-checking = 이 PC의 서비스를 확인하는 중…
translator-local-running = 실행 중
translator-local-not-running = 실행 중이 아님
translator-local-no-models = 표시할 모델이 없습니다
translator-local-start-service = 모델을 보려면 { $service }을(를) 시작하세요
translator-local-load-model-reason = 이 서비스에서 모델을 불러온 다음 다시 확인하세요.
translator-local-use-menu = 사용 ▾
translator-local-test-menu = 테스트 ▾

# External connections tab and form
translator-external-add-button = ＋ 연결 추가
translator-external-scan-button = 네트워크 검색
translator-external-scan-busy = 검색이 끝날 때까지 기다리거나 취소를 누르세요.
translator-external-empty = 저장된 연결이 없습니다
translator-external-online = 온라인
translator-external-copy-address = 주소 복사
translator-external-edit-connection = 연결 편집
translator-external-add-connection = 연결 추가
translator-external-no-address-reason = 서버 주소로 연결을 추가하세요.
translator-external-test-no-model = 먼저 이 연결의 모델을 지정하세요.
translator-external-test-no-address = 먼저 서버 주소를 지정하세요.
translator-external-test-tooltip = 선택한 언어 쌍으로 합성 문장을 번역합니다
translator-external-form-subtitle = OpenAI 호환 서버
translator-external-field-name = 이름
translator-external-field-name-hint = 예: 내 서버
translator-external-field-address = 주소
translator-external-field-address-hint = https://api.example.com 또는 http://192.168.1.50:8080
translator-external-field-api-key = API 키
translator-external-field-optional = 선택 사항
translator-external-field-model = 모델
translator-external-field-price = 100만 토큰당 USD
translator-external-form-no-address = 먼저 서버 주소를 입력하세요.
translator-external-form-no-name = 연결 이름을 입력하세요.
translator-external-form-listing-busy = 현재 모델 목록을 가져올 때까지 기다리세요.
translator-external-form-listing = 모델 목록을 가져오는 중…
translator-external-form-list-models = 모델 목록 가져오기
translator-external-form-save = 테스트 후 저장
translator-external-error-price = 100만 토큰당 가격에는 0 이상의 유한한 숫자를 입력하세요.

# Network scan card
translator-scan-scanning = 네트워크를 검색하는 중…
translator-scan-cancelling = 네트워크 검색을 취소하는 중…
translator-scan-stopping-reason = 검색을 멈추는 중입니다. 취소하려면 새 검색을 시작하세요.
translator-scan-progress = 주소 및 포트 { $total }개 중 { $done }개
translator-scan-results-heading = 네트워크에서 찾은 서비스
translator-scan-results-empty = 응답한 AI 서비스가 없습니다.

# Privacy badges
translator-privacy-network = 내 네트워크
translator-privacy-internet = 인터넷

# Thinking levels
translator-thinking-off = 끄기
translator-thinking-on = 켜기
translator-thinking-minimal = 최소
translator-thinking-low = 낮음
translator-thinking-medium = 보통
translator-thinking-high = 높음
translator-thinking-xhigh = 매우 높음
translator-thinking-max = 최대

# Licence overlay and notice
translator-licence-heading = 라이선스 계약
translator-licence-accept = 동의하고 다운로드
translator-licence-label = 라이선스: { $id }
translator-licence-label-terms = 라이선스: { $id } · { $terms }
translator-licence-terms-link = 라이선스 조건

# Own models (Self Host → Your models)
translator-own-heading = 내 모델
translator-own-add-button = ＋ GGUF 파일 추가
translator-own-add-hint = .gguf 파일 경로(예: ~/Models/my-model.Q4_K_M.gguf)
translator-own-add-empty-reason = 먼저 .gguf 파일 경로를 입력하세요.
translator-own-busy-checking = 현재 확인이 끝날 때까지 기다리세요.
translator-own-busy-dialog = 열려 있는 파일 선택 창을 먼저 완료하거나 닫으세요.
translator-own-busy-operation = 현재 작업이 끝날 때까지 기다리세요.
translator-own-test-generic = 언어 쌍으로 테스트
translator-own-test-pair = { $pair }(으)로 테스트
translator-own-test-no-pair = 먼저 위에서 언어 쌍을 선택하세요.
translator-own-test-wont-fit = 이 PC에서는 이 모델을 실행할 수 없습니다.
translator-own-details-button = 자세히
translator-own-remove-button = 목록에서 제거
translator-own-remove-tooltip = 파일 자체는 디스크에 남습니다.
translator-own-file-missing = 파일이 없거나 변경됨
translator-own-file-missing-tooltip = 추가한 후 파일이 이동, 삭제 또는 변경되었습니다. 다시 추가하세요.
translator-own-pair-stats = { $rating } · { $speed }/분
translator-own-step-reading = GGUF 메타데이터를 읽는 중…
translator-own-step-hashing = SHA-256 계산 중 · { $total } 중 { $done }
translator-own-step-loading = { $device }에 불러오는 중… 최대 90초
translator-own-step-loading-cpu = GPU에 불러오지 못했습니다. CPU로 시도하는 중…
translator-own-recognition-tested = RPGT 테스트 완료
translator-own-recognition-based-on = { $model } 기반, 이 파일은 테스트하지 않음
translator-own-recognition-untested = RPGT에서 테스트하지 않음
translator-own-recognition-tested-detail = 이 파일은 카탈로그의 { $model }과(와) 동일합니다. RPGT는 테스트를 거친 설정, 프롬프트 프로필, 평가를 사용합니다.
translator-own-recognition-based-on-detail = { $model }의 다른 파일(다른 양자화 또는 다른 업로드)로 인식했습니다. RPGT는 그 모델의 테스트를 거친 설정을 사용하고 메모리는 이 파일을 기준으로 계산하지만, 이 파일 자체는 측정하지 않았습니다. 사용하기 전에 내 언어 쌍으로 테스트하세요.
translator-own-recognition-untested-detail = RPGT가 이 모델을 측정하지 않았습니다. 범용 프롬프트 프로필(JSON 응답, 용어집만, 추론 끄기)을 사용합니다. 사용하기 전에 내 언어 쌍으로 테스트하세요.
translator-own-detail-file = 파일
translator-own-detail-architecture = 아키텍처
translator-own-detail-architecture-value = { $arch } · 매개변수 { $params }B · { $size }
translator-own-detail-tokenizer = 토크나이저
translator-own-detail-tokenizer-missing = 파일에 설명이 없음
translator-own-detail-tokenizer-value =
    { $count ->
       *[other] { $model } · { $tokens }토큰
    }
translator-own-detail-chat-template = 채팅 템플릿
translator-own-detail-template-file-template = 파일에 있음 · 추론 전환: enable_thinking (RPGT가 추론을 끔)
translator-own-detail-template-file-tags = 파일에 있음 · 추론 전환: 추론 태그 (RPGT가 추론 예산을 0으로 설정)
translator-own-detail-template-file-none = 파일에 있음 · 추론 전환: 찾을 수 없음
translator-own-detail-template-none-template = 파일에 없음 · 추론 전환: enable_thinking (RPGT가 추론을 끔)
translator-own-detail-template-none-tags = 파일에 없음 · 추론 전환: 추론 태그 (RPGT가 추론 예산을 0으로 설정)
translator-own-detail-template-none-none = 파일에 없음 · 추론 전환: 찾을 수 없음
translator-own-detail-loaded-on = 불러온 장치
translator-own-detail-loaded-on-fallback = { $device } (GPU에 불러오지 못함: { $reason })
translator-own-detail-prompt-profile = 프롬프트 프로필
translator-own-detail-sha256 = SHA-256

# Settings page
settings-heading = 설정
settings-autosave-note = ✓ 변경 사항은 자동으로 저장됩니다
settings-translation-language = 언어
settings-translation-text-fitting = 텍스트 맞춤
settings-translation-min-font = 최소 글꼴 크기
settings-translation-min-font-tooltip = 텍스트를 맞출 때 RPGT가 줄일 수 있는 가장 작은 글꼴 크기입니다. 기본값은 8픽셀입니다.
settings-unit-px = px
settings-unit-hz = { $rate } Hz
settings-games-folders = 게임 폴더
settings-games-remove-folder-tooltip = 라이브러리에서 이 폴더 제거
settings-games-folder-checking = RPGT가 폴더를 확인할 때까지 기다리세요.
settings-games-folder-dialog-open = 열려 있는 폴더 선택 창을 먼저 완료하거나 닫으세요.
settings-games-add-folder-picker = ＋ 폴더 추가…
settings-games-add-folder = ＋ 폴더 추가
settings-games-folder-hint = 게임 폴더 경로
settings-games-auto-fix = 새 게임에 자동 수정
settings-games-full-copy = 새 게임에 전체 복사본
settings-games-unity-il2cpp = Unity IL2CPP 게임
settings-playing-no-proton = Proton이 설치되어 있지 않습니다. Windows 게임을 플레이하려면 Proton이 포함된 Steam 또는 GE-Proton을 설치하세요.
settings-playing-proton-not-installed = 설치되지 않음
settings-playing-proton-newest = 설치된 최신 버전
settings-playing-no-gamescope = Gamescope가 설치되어 있지 않습니다
settings-playing-display-unavailable = 화면 크기를 알 수 없습니다. 모든 프리셋을 표시합니다.
settings-playing-gamescope-missing-tooltip = Gamescope가 설치되어 있지 않습니다. Gamescope 안에서 게임을 실행하려면 설치하세요.
settings-playing-gamescope-linux-only = Gamescope는 Linux에서 사용할 수 있습니다.
settings-playing-gamescope-off = 사용하려면 Gamescope를 켜세요.
settings-playing-gamescope-fullscreen = 게임을 전체 화면으로 시작
settings-playing-gamescope-resolution = 해상도
settings-playing-gamescope-framerate = 프레임 속도
settings-playing-gamescope-save-failed = Gamescope 해상도를 저장할 수 없습니다. { $error }
settings-playing-no-game-gpu = GPU를 식별할 수 없습니다. GPU를 연결하고 RPGT를 다시 시작하세요.
settings-playing-windows-gpu-reason = Windows 기본 게임에서는 RPGT가 GPU를 선택할 수 없습니다. Windows 그래픽 설정에서 게임에 사용할 GPU를 선택하세요.
settings-playing-detecting-gpus = RPGT가 이 PC의 GPU를 감지할 때까지 기다리세요.
settings-playing-gpu-automatic = 자동
settings-playing-game-gpu = 게임 표시용 GPU
settings-playing-game-gpu-note = 자동은 번역 중에 데스크톱 GPU 또는 내장 그래픽을 사용합니다.
settings-playing-game-gpu-tooltip = 자동은 데스크톱 GPU를 사용합니다. 외장 GPU에서 실행 중인 번역이 GPU 메모리를 거의 다 쓰면 MV와 MZ 게임은 내장 그래픽을 사용할 수 있습니다.
settings-activity-keep = 세션 간 활동 유지
settings-activity-deleting-reason = 저장된 활동 삭제가 끝날 때까지 기다리세요.
settings-activity-no-session-reason = 먼저 활동 세션을 여세요.
settings-activity-delete-button = 저장된 활동 삭제
settings-activity-deleted = 저장된 활동을 삭제했습니다.
settings-activity-delete-failed = 저장된 활동을 삭제할 수 없습니다. { $error }
settings-activity-delete-heading = 저장된 활동을 삭제하시겠습니까?
settings-activity-delete-body = 이전 활동 세션을 삭제합니다
settings-storage-data = RPGT 데이터
settings-storage-open = 열기
settings-storage-size-unavailable = 크기를 알 수 없음({ $error })
settings-storage-measuring = 크기를 측정하는 중…
settings-size-b = { $value } B
settings-size-kib = { $value } KiB
settings-size-mib = { $value } MiB
settings-size-gib = { $value } GiB
settings-size-tib = { $value } TiB
settings-size-pib = { $value } PiB
settings-advanced-monitoring = 실시간 번역 모니터링
settings-advanced-request-logging = 요청 기록
settings-advanced-on = 켜기
settings-advanced-request-logging-tooltip = 요청과 응답 텍스트를 이 PC에 기록합니다
settings-error-save-failed = { $key }을(를) 저장할 수 없습니다. { $error }
settings-error-open-failed = { $path }을(를) 열 수 없습니다. { $error }
settings-error-number-range = { $min }에서 { $max } 사이의 정수를 입력하세요.
settings-error-invalid-endpoint = 인증 정보나 쿼리가 없는 올바른 HTTP 또는 HTTPS 주소를 입력하세요.
settings-error-folder-missing = 게임이 들어 있는 기존 폴더의 경로를 입력하세요.
settings-error-folder-duplicate = 이 폴더는 이미 라이브러리에 있습니다.

# Keychain warnings
translator-keychain-session-only = OS 키체인을 사용할 수 없습니다. API 키는 이번 세션 동안만 유지됩니다.
translator-keychain-read-failed = OS 키체인에서 API 키를 읽을 수 없습니다. 번역 엔진에서 다시 입력하세요.
translator-keychain-deferred-migration = 시스템 키체인이 없어 API 키가 이전처럼 config.json에 남아 있습니다. 키체인을 사용할 수 있게 되면 옮겨집니다.

# Licence notices and catalogue licence copy
translator-licence-notice = 라이선스: { $id }
translator-licence-notice-terms = 라이선스: { $id } · { $terms }
translator-licence-notice-url = 라이선스: { $id } · { $url }
translator-licence-notice-terms-url = 라이선스: { $id } · { $terms } · { $url }
translator-licence-terms-plamo = 개인 및 비상업적 사용은 무료입니다. 상업적 사용은 먼저 Preferred Networks에 등록해야 하며, 연 매출이 10억 엔을 넘으면 별도 라이선스가 필요합니다.
translator-licence-terms-cc-by-4 = 모델을 공유할 때는 원본 quickmt ja-en 모델 제작자(huggingface.co/quickmt/quickmt-ja-en)와 quickmt-ja-en-v2 미세 조정을 만든 Yokii2(huggingface.co/Yokii2/quickmt-ja-en-v2)를 표시하세요.
translator-licence-reason-apache-weights = 원본 가중치와 이 GGUF는 Apache-2.0이며, 라이선스 및 고지 조건에 따라 로컬 사용과 재배포가 허용됩니다.
translator-licence-reason-apache-both = 원본 가중치와 지정된 GGUF 모두 Apache-2.0입니다.
translator-licence-reason-plamo = 원본 가중치와 이 공식 GGUF에는 Preferred Networks의 자체 라이선스가 적용됩니다. 로컬 사용은 무료이며 상업적 사용에는 조건이 있습니다.
translator-licence-reason-cc-by-4 = 모델 카드에 따르면 이 커뮤니티 미세 조정 모델은 CC BY 4.0 라이선스입니다.

# Benchmark detail tooltips
translator-benchmark-summary = chrF2 { $chrf } · 합격 { $accepted }/{ $strings } · 완전 { $complete }/{ $strings } · 첫 응답 코드 유지 { $codes_intact }/{ $code_checks } · { $lpm }줄/분
translator-benchmark-reference-complete = { $summary } · 참조 번역 기준 완전 { $reference }/{ $strings }
translator-benchmark-calibrated-complete = { $summary } · 보정 완전도 { $percent }%
translator-benchmark-below = { $rating } 미만 · { $misses }
translator-benchmark-metric-chrf2 = chrF2 { $value } < { $minimum }
translator-benchmark-metric-acceptance = 합격률 % { $value } < { $minimum }
translator-benchmark-metric-completeness = 완전도 % { $value } < { $minimum }

# User model errors
translator-own-error-missing = { $path }이(가) 없습니다. 번역 엔진 → 셀프 호스트 → 내 모델에서 다시 추가하세요.
translator-own-error-changed = { $path }이(가) 추가된 후 변경되었습니다. RPGT가 확인할 수 있도록 다시 추가하세요.
translator-own-error-not-found = ID가 { $id }인 추가한 모델이 없습니다
translator-own-error-removed = 추가한 모델 { $id }이(가) 내 모델에서 제거되었습니다. 다른 번역 엔진을 선택하세요.
translator-own-error-not-a-file = { $path }은(는) 파일이 아닙니다
translator-own-error-context-too-small =
    { $count ->
       *[other] 이 모델의 컨텍스트는 { $context }토큰입니다. RPGT에는 최소 { $minimum }토큰이 필요합니다.
    }
translator-own-error-cancelled = 모델 추가가 취소되었습니다
