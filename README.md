# mac-input-scenes

사이드바, 활성 창 단축키, 한국어 이동 명령으로 **같은 창에서 홈·상세·설정을 오갈 수 있다.** 홈에서 입력한 초안은 화면을 오가는 동안 유지되며 상세에서 미리 볼 수 있다.

## 실행

개발 중에는 `cargo run --locked`로 앱을 실행한다. Finder에서 실행할 번들은 아래 명령으로 만든다.

```sh
/usr/bin/python3 scripts/bundle-macos.py
open "target/macos/Mac Input Scenes.app"
```

앱의 **화면 이동 명령**에 화면 이름이나 문장을 입력하고 Return 또는 **이동**을 누른다. `상새 화면으로 이동`, `설졍을 열어 줘`처럼 오타가 있어도 유사한 목적지가 하나로 좁혀지면 해당 화면을 연다. 문장의 의미만으로 목적지를 찾는 명령을 쓰려면 최초 한 번 아래 명령으로 E5 모델을 준비한다. 모델은 `~/Library/Application Support/Mac Input Scenes/models/e5`에 저장된다. 다른 위치를 사용하려면 모델 준비와 앱 실행에 같은 `MAC_INPUT_SCENES_MODELS` 값을 지정한다. 추론은 로컬 파일만 사용한다.

```sh
/usr/bin/python3 scripts/prepare-models.py e5
```

## peace piece 보드에서 사용

이 저장소는 [peace piece 보드](https://github.com/s12171934/mac-module-shell)에 설치하는 피스 **씬**(`mac-input-scenes`)이기도 하다. 보드의 **둘러보기**에서 저장소 주소를 등록해 설치하고, **홈**에서 켠 뒤 연다. 홈·상세·설정은 피스 본문 위쪽의 버튼과 `⌘1`·`⌘2`·`⌘3`, 화면 이동 명령, 받아쓰기로 오간다.

- 초안은 보드가 준 데이터 폴더의 `data/draft.txt`에 저장되어 피스를 다시 열어도 남는다. 화면은 홈에서 시작한다.
- 보드의 피스 설정에서 **초안과 상세 화면의 글자 크게 표시**와 **글자 수 표시**를 바꾼다. 바꾼 값은 피스로 돌아오면 반영된다.
- 의미 추론에는 독립 앱과 같은 위치의 E5 모델을 쓴다. 모델이 없어도 화면 이름이 있는 명령은 동작한다.
- 받아쓰기 입력은 피스가 열려 있는 동안 받는다. 독립 앱과 피스를 함께 열면 먼저 연 쪽이 받고, 피스의 **설정** 화면에 연결 상태가 표시된다.

| 위치 | 역할 |
| --- | --- |
| [piece.json](piece.json) | 보드가 읽는 피스 선언 |
| [crates/input-scenes](crates/input-scenes/src/lib.rs) | 화면 판정, 로컬 모델, 받아쓰기 수신과 씬 모듈. 독립 앱도 함께 쓴다. |
| [crates/input-scenes-appkit](crates/input-scenes-appkit/src/lib.rs) | 피스 본문의 AppKit 화면 |
| [crates/peace-piece-runtime](crates/peace-piece-runtime/src/lib.rs) | 보드가 로드하는 `cdylib` |
| `crates/module-api`, `crates/module-host` | 보드 모듈 계약의 사본. 다른 피스 저장소와 같은 코드다. |
| [src](src/main.rs) | 독립 앱(`eframe`) |

보드와 같은 방식으로 실행 파일을 빌드한다.

```sh
MACOSX_DEPLOYMENT_TARGET=14.0 cargo build --locked --release --lib --target aarch64-apple-darwin \
  --manifest-path crates/peace-piece-runtime/Cargo.toml
```

배포할 때는 `piece.json`과 피스 크레이트의 버전을 함께 올리고 같은 값의 태그(`v0.0.1`)를 push한다. [릴리스 워크플로](.github/workflows/piece-release.yml)가 `piece-runtime.dylib`을 GitHub 릴리스에 올린다.

## 받아쓰기로 화면 이동

Mac Input Scenes를 열고 받아쓰기 앱의 저장소에서 `open -g target/mac-dictation.app --args --scenes`로 실행한다. 실행 중인 받아쓰기는 먼저 종료한다. 받아쓰기 앱의 빌드와 단축키 설정은 [mac-dictation-toggle 실행 안내](https://github.com/s12171934/mac-dictation-toggle)를 참고한다.

받아쓰기에서 “상세 화면으로 이동”을 말하거나 **받아쓰기 → 텍스트 입력 열기**에서 그 문장을 제출한다. Mac Input Scenes는 로컬 소켓으로 받은 최종 텍스트를 **화면 이동 명령**과 같은 방식으로 처리한다. 목적지가 명확하면 해당 본문과 사이드바 선택이 바뀌며 결과 안내가 표시된다. 입력이 모호하면 현재 화면을 유지한다. 창 하단의 **최근 받아쓰기 입력**에서 마지막으로 전달된 문장을 확인할 수 있다.

## 첫 프로토타입 개발 순서

```mermaid
flowchart TD
    accTitle: 첫 프로토타입 개발과 검증 순서
    accDescr: Finder에서 실행할 앱을 만든 뒤 사이드바와 활성 창 단축키를 차례로 검증한다. 같은 Mac에서 로컬 모델을 비교하고 선정 모델을 연결해 자연어로 화면을 이동한다.
    App["1. 실행 가능한 macOS 앱<br/>Finder에서 .app 실행"]
    App --> Sidebar["2. 사이드바 네비게이션<br/>홈·상세·설정 이동"]
    Sidebar --> Focused["3. 활성 창 단축키<br/>⌘1·⌘2·⌘3 검증"]
    Focused --> Models["4. 로컬 모델 탐색<br/>한국어 목적지 매칭 비교"]
    Models --> Natural["5. 자연어 화면 이동<br/>오프라인 앱에서 확인"]
```

| 단계 | 구현 작업 | 완료 기준 |
| --- | --- | --- |
| 1. macOS 앱 | `eframe 0.38.0`과 `eframe::run_native`로 창 하나를 연다. `cargo build --release` 결과를 `Contents/Info.plist`와 `Contents/MacOS`가 있는 `.app`으로 묶는다. | `cargo run`으로 개발 중 실행하고, Finder에서 `.app`을 더블클릭해 창을 열고 닫을 수 있다. [Apple 앱 번들 구조](https://developer.apple.com/library/archive/documentation/CoreFoundation/Conceptual/CFBundles/BundleTypes/BundleTypes.html) |
| 2. 사이드바 | `Screen`에 홈·상세·설정을 둔다. 사이드바 항목이 `Navigate(Screen)`을 보내고, 우측 본문과 선택 표시가 `AppState`의 현재 화면을 읽는다. 홈 초안도 앱 상태에 보관한다. | 세 화면을 클릭으로 오가면 선택 표시와 본문이 일치하고 홈 초안이 유지된다. |
| 3. 활성 창 단축키 | `egui`가 처리한 이벤트에서 정확한 보조키와 논리 키가 일치하는 최초 눌림을 고른다. 한글 조합 중에는 전환을 보류하고, 확정 문자열은 기존 입력란에 반영한다. | 활성 창에서 `⌘1`·`⌘2`·`⌘3`으로 이동한다. 키 반복과 추가 보조키는 전환을 일으키지 않고, Tab은 새 화면의 컨트롤에 접근한다. [egui 키 이벤트](https://docs.rs/egui/0.38.0/egui/enum.Event.html) |
| 4. 로컬 모델 탐색 | 같은 Mac에서 한국어 화면 이동 문장으로 다국어 임베딩 모델을 비교한다. 화면별 예문과 입력 문장의 유사도를 비교해 목적지를 고른다. | 정답 화면, 잘못된 이동, 보류, 처리 시간과 메모리를 기록하고 앱에 연결할 모델과 보류 기준을 결정한다. |
| 5. 자연어 화면 이동 | 앱에 명령 입력란을 추가한다. 사용자가 확정한 문장을 제출하면 백그라운드 작업에서 로컬 추론을 실행하고, 매칭된 화면을 `Navigate(Screen)`으로 넘긴다. | 모델 파일을 준비한 뒤 오프라인에서 한국어 명령으로 화면을 이동한다. 모호한 입력에는 현재 화면을 유지하고 대상 화면을 구체적으로 입력하도록 안내한다. |

## 입력이 화면을 바꾸는 과정

```mermaid
flowchart TD
    accTitle: 앱 내부 화면 전환
    accDescr: 사이드바, 활성 창 단축키, 자연어 명령은 같은 화면 전환 동작을 사용한다. 자연어 목적지가 모호하면 현재 화면을 유지한다.
    Sidebar["사이드바 선택"] --> Navigate["Navigate(Screen)"]
    Shortcut["활성 창 단축키"] --> WindowInput["키·보조키·자동 반복·한글 조합 확인"]
    WindowInput -->|전환 조건 충족| Navigate
    Text["자연어 명령 제출"] --> Model["로컬 모델로 화면 및 보류 후보 비교"]
    Model -->|한 화면으로 매칭| Navigate
    Model -->|대상이 모호함| Stay["현재 화면 유지 및 안내"]
    Navigate --> Render["같은 창의 본문과 사이드바 선택 갱신"]
```

이미 열려 있는 화면을 다시 선택하면 상태와 포커스를 유지한다. 화면이 바뀔 때는 이전 본문 위젯의 포커스를 해제하고 새 화면의 컨트롤로 Tab이 이동하게 한다. 일반 문자와 한글 조합·확정 이벤트는 편집 위젯에 맡긴다. [egui 입력기 이벤트](https://docs.rs/egui/0.38.0/egui/enum.ImeEvent.html)

| 화면 | 활성 창 단축키 | 자연어 명령 예시 |
| --- | --- | --- |
| 홈 | `⌘1` | 홈으로 돌아가 줘 |
| 상세 | `⌘2` | 세부 내용을 보고 싶어 |
| 설정 | `⌘3` | 앱 설정을 열어 줘 |

## 현재 Rust 타입

```mermaid
classDiagram
    direction LR
    accTitle: 화면 전환과 입력 처리
    accDescr: AppState가 화면과 초안을 보관하고 단축키와 자연어 명령에서 받은 목적지를 navigate로 반영한다. 자연어 명령의 분류기는 백그라운드에서 실행된다.

    class EframeApp["eframe::App"]
    class EframeApp {
        <<trait>>
        +logic(Context, Frame)
        +ui(Ui, Frame)
    }
    class AppState {
        -Screen screen
        -String draft
        -navigate(Screen)
        +ui(Ui, Frame)
    }
    class Screen {
        <<enumeration>>
        Home
        Detail
        Settings
        -title() str
    }
    AppState ..|> EframeApp : 구현
    AppState *-- "1" Screen : 현재 화면
    AppState *-- CommandInput : 명령 입력
    CommandInput ..> Classifier : 백그라운드 추론
```

화면 변경은 `AppState::navigate` 한 곳을 거친다. 모델 로드와 임베딩은 UI와 별도의 스레드에서 실행된다. [앱 상태](src/main.rs) · [명령 처리](src/command.rs)

## 로컬 모델 탐색

앱은 이름을 직접 입력하거나 화면을 지정하는 문장에서 먼저 목적지를 찾는다. 화면명은 한글 자모로 비교하며, 한 번의 입력 누락·추가·순서 변경·인접 키 오타로 목적지 하나가 확인되면 이동한다. 이동 대상이 여러 개이거나 이동을 취소하는 요청은 현재 화면을 유지한다. 의미로 목적지를 판단해야 하는 문장은 로컬 E5로 처리한다. [명령 구현](crates/input-scenes/src/navigation.rs)

앱은 INT8 multilingual-e5-small을 사용한다. 입력과 비교 예문을 모두 `query:`로 인코딩하고 코사인 유사도로 비교한다. 비교 예문에는 사이드바 화면명과 `상세 화면`·`상세화면` 같은 표기를 포함한다. 화면별 상위 두 점수를 75:25로 합산하며, 화면을 유지해야 하는 예문도 후보에 넣는다. 화면 후보가 1위이고 점수 **0.93 이상**과 1·2위 점수 차 **0.02 이상**을 충족하면 이동한다. [E5 모델 카드](https://huggingface.co/intfloat/multilingual-e5-small#faq) · [분류 구현](crates/input-scenes/src/model.rs)

초기 비교에서는 두 후보의 INT8 ONNX 변형을 `fastembed`에서 실행하고 화면 예문 중 가장 높은 유사도를 화면 점수로 사용했다. [fastembed 지원 모델](https://docs.rs/fastembed/latest/fastembed/enum.EmbeddingModel.html)

| 후보 | 비교 방법 |
| --- | --- |
| `multilingual-e5-small` | 명령 문장을 `query:`, 화면별 설명과 예문을 `passage:`로 인코딩해 코사인 유사도를 비교한다. [E5 모델 카드](https://huggingface.co/intfloat/multilingual-e5-small) |
| `paraphrase-multilingual-MiniLM-L12-v2` | 명령과 화면별 예문을 문장 임베딩으로 바꿔 의미가 같은 표현을 찾아낸다. [MiniLM 모델 카드](https://huggingface.co/sentence-transformers/paraphrase-multilingual-MiniLM-L12-v2) |

화면별 예문과 별도로 기준 설정용 22문장과 평가용 22문장을 사용했다. 각 묶음에 화면이 명확한 12문장, 모호하거나 이동 목적이 없는 10문장이 들어 있다. 기준 설정에서는 오이동 최소화, 명확한 명령의 보류 최소화 순으로 점수와 점수 차를 고른다. [평가 문장과 계산 방법](src/benchmark.rs)

Apple M4에서 네트워크 접근을 차단하고 릴리스 빌드를 실행한 결과다. 전체 정확도에는 모호하거나 이동 목적이 없는 10문장을 보류한 경우도 포함된다. 첫 요청 시간에는 모델 로드와 예문 인코딩이 포함된다.

| INT8 모델 | 올바른 이동 | 오이동 | 명확한 명령 보류 | 전체 정확도 | 첫 요청 | 이후 요청 평균 | 최대 RSS |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| multilingual-e5-small | 3 | 0 | 9 | 13/22 | 1,397 ms | 11.7 ms | 1,141 MiB |
| paraphrase-multilingual-MiniLM-L12-v2 | 0 | 0 | 12 | 10/22 | 1,494 ms | 13.8 ms | 1,163 MiB |

`--benchmark e5`는 E5 점수 평가에 이어 앱과 같은 경로에서 화면 이동 회귀 테스트 1,000개를 실행한다. 케이스마다 입력과 기대 화면을 기록하고, 실패가 있으면 종료 코드로 알린다. [테스트 케이스](docs/qa/natural-language-cases-0001-1000.tsv) · [검증 결과](docs/qa/natural-language-navigation.md)

```sh
/usr/bin/python3 scripts/prepare-models.py all
cargo build --release --locked
/usr/bin/time -l target/release/mac-input-scenes --benchmark e5
/usr/bin/time -l target/release/mac-input-scenes --benchmark minilm
```

## 첫 프로토타입의 합격 기준

| 실험 | 확인할 결과 |
| --- | --- |
| Finder에서 `.app`을 열고 사이드바의 세 항목을 클릭 | 같은 창에서 본문과 선택 표시가 함께 바뀐다. 홈에 돌아오면 초안이 남아 있다. |
| 활성 창에서 ⌘1·⌘2·⌘3을 누르고, ⌘2를 길게 누르거나 같은 화면에서 다시 누름 | 각 조합으로 지정한 화면에 도달한다. 반복과 같은 화면 재선택에서 상태 초기화나 깜박임이 없다. |
| 한글 조합 중 ⌘2를 누른 뒤, 조합을 확정하고 ⌘2를 새로 누름 | 조합 중에는 홈을 유지한다. 확정한 문자가 초안에 남고, 새로 누른 ⌘2로 상세로 이동한다. |
| 홈 입력란에 일반 숫자 1·2 또는 한글을 입력 | 입력한 내용이 표시되고 홈 화면을 유지한다. |
| 다른 앱을 활성화한 상태에서 ⌘1·⌘2·⌘3을 누름 | 키는 활성 앱에 전달되고 Mac Input Scenes의 화면은 유지된다. |
| 새 화면에서 Tab으로 첫 컨트롤에 접근 | 이전 화면의 숨은 위젯으로 포커스가 돌아가지 않는다. |
| 네트워크 연결 없이 자연어 예시 세 문장과 모호한 문장을 제출 | 각 예시는 대응하는 화면으로 이동한다. 모호한 문장은 현재 화면을 유지하고 재입력을 안내한다. |

`cargo test --workspace`로 전환표, 최초 키 눌림 판정, 모호한 입력의 보류 규칙을 검증한다. 실제 Mac에서는 위 절차로 화면 렌더링, 두벌식 입력기, 활성 창 단축키, 오프라인 추론을 확인한다.
