# mac-input-scenes

macOS 앱이 정해진 입력을 받으면 **같은 창 안에서 다른 화면으로 이동**한다. 첫 프로토타입은 홈·상세·설정 화면을 예시로 사용하고, 사이드바, 창 단축키, 전역 단축키, 자연어 텍스트로 이동을 검증한다.

**현재 구현 범위**는 macOS 앱 실행과 사이드바 네비게이션이다. 홈에서 입력한 초안은 상세에서 미리 볼 수 있고, 홈·상세·설정을 오가는 동안 앱 상태에 유지된다.

## 실행

개발 중에는 `cargo run --locked`로 앱을 실행한다. Finder에서 실행할 번들은 아래 명령으로 만든다.

```sh
/usr/bin/python3 scripts/bundle-macos.py
open "target/macos/Mac Input Scenes.app"
```

## 첫 프로토타입 개발 순서

```mermaid
flowchart TD
    accTitle: 첫 프로토타입 개발과 검증 순서
    accDescr: Finder에서 실행할 앱을 만든 뒤 사이드바, 활성 창 단축키, 전역 단축키를 차례로 검증한다. 같은 Mac에서 로컬 모델을 비교하고 선정 모델을 연결해 자연어로 화면을 이동한다.
    App["1. 실행 가능한 macOS 앱<br/>Finder에서 .app 실행"]
    App --> Sidebar["2. 사이드바 네비게이션<br/>홈·상세·설정 이동"]
    Sidebar --> Focused["3. 활성 창 단축키<br/>⌘1·⌘2·⌘3 검증"]
    Focused --> Background["4. 전역 단축키<br/>다른 앱이 활성일 때 검증"]
    Background --> Models["5. 로컬 모델 탐색<br/>한국어 목적지 매칭 비교"]
    Models --> Natural["6. 자연어 화면 이동<br/>오프라인 앱에서 확인"]
```

| 단계 | 구현 작업 | 완료 기준 |
| --- | --- | --- |
| 1. macOS 앱 | `eframe 0.38.0`과 `eframe::run_native`로 창 하나를 연다. `cargo build --release` 결과를 `Contents/Info.plist`와 `Contents/MacOS`가 있는 `.app`으로 묶는다. | `cargo run`으로 개발 중 실행하고, Finder에서 `.app`을 더블클릭해 창을 열고 닫을 수 있다. [Apple 앱 번들 구조](https://developer.apple.com/library/archive/documentation/CoreFoundation/Conceptual/CFBundles/BundleTypes/BundleTypes.html) |
| 2. 사이드바 | `Screen`에 홈·상세·설정을 둔다. 사이드바 항목이 `Navigate(Screen)`을 보내고, 우측 본문과 선택 표시가 `AppState`의 현재 화면을 읽는다. 홈 초안도 앱 상태에 보관한다. | 세 화면을 클릭으로 오가면 선택 표시와 본문이 일치하고 홈 초안이 유지된다. |
| 3. 활성 창 단축키 | `egui`가 처리한 이벤트에서 정확한 보조키와 논리 키가 일치하는 최초 눌림을 고른다. 한글 조합 중에는 전환을 보류하고, 확정 문자열은 기존 입력란에 반영한다. | 활성 창에서 `⌘1`·`⌘2`·`⌘3`으로 이동한다. 키 반복과 추가 보조키는 전환을 일으키지 않고, Tab은 새 화면의 컨트롤에 접근한다. [egui 키 이벤트](https://docs.rs/egui/0.38.0/egui/enum.Event.html) |
| 4. 전역 단축키 | macOS 메인 스레드에서 `global-hotkey`로 전역 조합을 등록한다. 등록 실패를 앱에 표시하고, 수신한 최초 눌림을 앱의 `Navigate(Screen)`으로 전달한다. | 앱을 실행한 채 Finder나 브라우저를 활성화한다. 전역 조합을 누르면 전면 앱 포커스가 유지되고, 돌아왔을 때 대상 화면과 사이드바 선택이 일치한다. [global-hotkey macOS 요건](https://docs.rs/global-hotkey/latest/global_hotkey/#platform-specific-notes) |
| 5. 로컬 모델 탐색 | 같은 Mac에서 한국어 화면 이동 문장으로 다국어 임베딩 모델을 비교한다. 화면별 예문과 입력 문장의 유사도를 비교해 목적지를 고른다. | 정답 화면, 잘못된 이동, 보류, 처리 시간과 메모리를 기록하고 앱에 연결할 모델과 보류 기준을 결정한다. |
| 6. 자연어 화면 이동 | 앱에 명령 입력란을 추가한다. 사용자가 확정한 문장을 제출하면 백그라운드 작업에서 로컬 추론을 실행하고, 매칭된 화면을 `Navigate(Screen)`으로 넘긴다. | 모델 파일을 준비한 뒤 오프라인에서 한국어 명령으로 화면을 이동한다. 모호한 입력에는 현재 화면을 유지하고 대상 화면을 구체적으로 입력하도록 안내한다. |

## 입력이 화면을 바꾸는 과정

```mermaid
flowchart TD
    accTitle: 네 가지 입력으로 앱 내부 화면 전환
    accDescr: 사이드바, 활성 창 단축키, 전역 단축키, 자연어 명령에서 목적지를 얻는다. 네 입력은 같은 화면 전환 동작을 사용한다. 자연어 목적지가 모호하면 현재 화면을 유지한다.
    Sidebar["사이드바 선택"] --> Navigate["Navigate(Screen)"]
    Shortcut["활성 창 단축키"] --> WindowInput["키·보조키·자동 반복·한글 조합 확인"]
    WindowInput -->|전환 조건 충족| Navigate
    Global["등록된 전역 단축키"] --> Navigate
    Text["자연어 문장 제출"] --> Model["로컬 모델로 화면 후보 비교"]
    Model -->|한 화면으로 매칭| Navigate
    Model -->|대상이 모호함| Stay["현재 화면 유지 및 안내"]
    Navigate --> Render["같은 창의 본문과 사이드바 선택 갱신"]
```

이미 열려 있는 화면을 다시 선택하면 상태와 포커스를 유지한다. 화면이 바뀔 때는 이전 본문 위젯의 포커스를 해제하고 새 화면의 컨트롤로 Tab이 이동하게 한다. 일반 문자와 한글 조합·확정 이벤트는 편집 위젯에 맡긴다. [egui 입력기 이벤트](https://docs.rs/egui/0.38.0/egui/enum.ImeEvent.html)

| 화면 | 활성 창 단축키 | 전역 단축키 후보 | 자연어 명령 예시 |
| --- | --- | --- | --- |
| 홈 | `⌘1` | `⌃⌥⌘1` | 홈으로 돌아가 줘 |
| 상세 | `⌘2` | `⌃⌥⌘2` | 세부 내용을 보고 싶어 |
| 설정 | `⌘3` | `⌃⌥⌘3` | 앱 설정을 열어 줘 |

## 현재 클래스 다이어그램과 추상화

```mermaid
classDiagram
    direction LR
    accTitle: 현재 Rust 타입과 eframe 연결
    accDescr: AppState는 현재 화면인 Screen과 초안을 소유한다. AppState가 eframe의 App 트레이트를 구현하고 사이드바에서 선택한 화면을 navigate 메서드로 반영한다.

    class EframeApp["eframe::App"]
    class EframeApp {
        <<trait>>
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
```

프로젝트가 직접 정의한 Rust 타입을 대상으로 `A = 트레이트 수 ÷ (트레이트 + 구조체 + 열거형 수)`를 계산했다. [`src/main.rs`](src/main.rs)

| 측정 항목 | 결과 |
| --- | --- |
| 자체 트레이트 | 0개 |
| 자체 구조체 | 1개 `AppState` |
| 자체 열거형 | 1개 `Screen` |
| 타입 추상화 비율 `A` | `0 ÷ 2 = 0.00` |
| 구현한 외부 트레이트 | 1개 `eframe::App` |

타입 수준의 자체 추상화는 낮다. `Screen`은 목적지를 타입으로 표현하고, `AppState`는 화면 상태·초안·UI 렌더링을 함께 맡는다. 화면 변경은 `navigate(Screen)` 한 곳을 거친다.

## 로컬 모델 탐색

Rust의 `fastembed`에서 다음 두 후보를 실행할 수 있다. 단계 5에서 모델 파일을 준비한 뒤 같은 Apple Silicon Mac과 같은 한국어 평가 문장으로 비교한다. [fastembed 지원 모델](https://docs.rs/fastembed/latest/fastembed/enum.EmbeddingModel.html)

| 후보 | 비교 방법 |
| --- | --- |
| `multilingual-e5-small` | 명령 문장을 `query:`, 화면별 설명과 예문을 `passage:`로 인코딩해 코사인 유사도를 비교한다. [E5 모델 카드](https://huggingface.co/intfloat/multilingual-e5-small) |
| `paraphrase-multilingual-MiniLM-L12-v2` | 명령과 화면별 예문을 문장 임베딩으로 바꿔 의미가 같은 표현을 찾아낸다. [MiniLM 모델 카드](https://huggingface.co/sentence-transformers/paraphrase-multilingual-MiniLM-L12-v2) |

화면별로 이름을 직접 말한 문장과 이름 없이 목적을 설명한 문장을 평가한다. 여기에 대상 화면이 없는 문장과 모호한 문장을 넣고, 비교에 쓰는 화면별 예문과 평가 문장은 따로 준비한다. 잘못 이동한 횟수를 우선 비교하고 정확도, 첫 요청과 이후 요청의 처리 시간, 메모리 사용량을 함께 기록한다. 최상위 점수와 1·2위 점수 차를 바탕으로 화면 이동을 보류할 기준을 정한다.

## 첫 프로토타입의 합격 기준

| 실험 | 확인할 결과 |
| --- | --- |
| Finder에서 `.app`을 열고 사이드바의 세 항목을 클릭 | 같은 창에서 본문과 선택 표시가 함께 바뀐다. 홈에 돌아오면 초안이 남아 있다. |
| 활성 창에서 ⌘1·⌘2·⌘3을 누르고, ⌘2를 길게 누르거나 같은 화면에서 다시 누름 | 각 조합으로 지정한 화면에 도달한다. 반복과 같은 화면 재선택에서 상태 초기화나 깜박임이 없다. |
| 한글 조합 중 ⌘2를 누른 뒤, 조합을 확정하고 ⌘2를 새로 누름 | 조합 중에는 홈을 유지한다. 확정한 문자가 초안에 남고, 새로 누른 ⌘2로 상세로 이동한다. |
| 홈 입력란에 일반 숫자 1·2 또는 한글을 입력 | 입력한 내용이 표시되고 홈 화면을 유지한다. |
| 다른 앱을 활성화한 상태에서 창 단축키와 전역 단축키를 각각 시험 | `⌘1`·`⌘2`·`⌘3`은 활성 앱에 전달된다. 전역 조합은 다른 앱의 포커스를 유지한 채 이 앱의 대상 화면을 바꾼다. |
| 새 화면에서 Tab으로 첫 컨트롤에 접근 | 이전 화면의 숨은 위젯으로 포커스가 돌아가지 않는다. |
| 네트워크 연결 없이 자연어 예시 세 문장과 모호한 문장을 제출 | 각 예시는 대응하는 화면으로 이동한다. 모호한 문장은 현재 화면을 유지하고 재입력을 안내한다. |

`cargo test`로 전환표, 최초 키 눌림 판정, 모호한 입력의 보류 규칙을 검증한다. 실제 Mac에서는 위 절차로 화면 렌더링, 두벌식 입력기, 전역 단축키, 오프라인 추론을 확인한다.
