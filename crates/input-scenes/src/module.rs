//! Peace Piece 모듈 `mac-input-scenes`. 화면 경로와 초안, 자연어 이동 요청을 소유한다.

use std::{
    any::TypeId,
    fs,
    io::ErrorKind,
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    rc::Rc,
    sync::{
        Arc,
        mpsc::{self, Sender},
    },
    thread,
};

use module_api::{
    ActionEvent, ActionSpec, Binding, Capability, Command, Effects, HostEffect, Modifier, Module,
    ModuleContext, ModuleDescriptor, ModuleError, ModuleFactory, ModuleId, ModuleMenuSpec, Need,
    Payload, PayloadKind, RequestId, ResultSink, SettingKind, SettingSpec, Settings, Shortcut,
    SurfaceId, SurfaceKind, SurfaceSpec, Trigger, ViewState, WorkResult, WorkValue,
};

use crate::{Screen, dictation, model};

pub const MODULE_ID: ModuleId = ModuleId("mac-input-scenes");
pub const TITLE: &str = "씬";
pub const SURFACE_MAIN: SurfaceId = SurfaceId("main");

pub mod actions {
    use module_api::ActionId;

    pub const NAVIGATE: ActionId = ActionId("navigate");
    pub const SET_DRAFT: ActionId = ActionId("set-draft");
    pub const RESOLVE: ActionId = ActionId("resolve");
    /// 한글 조합의 시작(`true`)과 끝(`false`).
    pub const SET_COMPOSING: ActionId = ActionId("set-composing");
    /// 보드는 피스 설정을 여는 동안 세션을 유지한다. 본문을 다시 장착할 때 바뀐 값을 읽는다.
    pub const RELOAD_SETTINGS: ActionId = ActionId("reload-settings");
}

const LARGE_TEXT: &str = "largeText";
const SHOW_CHARACTER_COUNT: &str = "showCharacterCount";
/// 받아쓰기 문장은 요청이 아니라 입력이므로 예약한 ID로 결과 통로를 지난다.
const DICTATION: RequestId = RequestId(0);
const RESOLVING: &str = "이동할 화면을 찾는 중…";

/// 문장에서 목적지를 찾는 함수. 작업 스레드에서 부른다.
pub type Matcher = Box<dyn FnMut(&str) -> Result<Option<Screen>, ModuleError> + Send>;

struct Dictation(String);

#[derive(Clone, Default)]
pub struct ScenesViewState {
    pub screen: Screen,
    pub draft: String,
    pub large_text: bool,
    pub show_character_count: bool,
    pub resolving: bool,
    pub status: String,
    pub last_dictation: Option<String>,
    /// 받아쓰기 연결 상태. 설정 화면에 표시한다.
    pub dictation_status: String,
}

pub struct ScenesFactory {
    data: PathBuf,
    dictation: Option<PathBuf>,
    matcher: fn() -> Matcher,
}

impl ScenesFactory {
    /// `root`는 보드가 준 모듈 데이터 폴더다. 초안은 `data/draft.txt`에 저장한다.
    pub fn new(root: &Path) -> Self {
        Self {
            data: root.join("data"),
            dictation: dictation::default_directory().ok(),
            matcher: || {
                let mut classifier = None;
                Box::new(move |text| {
                    model::match_command(text, &mut classifier).map_err(|error| error.to_string())
                })
            },
        }
    }
}

impl ModuleFactory for ScenesFactory {
    fn descriptor(&self) -> ModuleDescriptor {
        let action = |id, title, input, needs| ActionSpec {
            id,
            title,
            trigger: Trigger::Invoke,
            input,
            needs,
            views: vec![SURFACE_MAIN],
        };
        ModuleDescriptor {
            id: MODULE_ID,
            title: TITLE,
            menu_entry: Some(ModuleMenuSpec {
                surface: SURFACE_MAIN,
            }),
            settings: vec![
                SettingSpec {
                    key: LARGE_TEXT,
                    title: "초안과 상세 화면의 글자 크게 표시",
                    kind: SettingKind::Toggle { default: false },
                },
                SettingSpec {
                    key: SHOW_CHARACTER_COUNT,
                    title: "글자 수 표시",
                    kind: SettingKind::Toggle { default: true },
                },
            ],
            actions: vec![
                action(
                    actions::NAVIGATE,
                    "화면 이동",
                    PayloadKind::Choice(&Screen::IDS),
                    vec![],
                ),
                action(actions::SET_DRAFT, "초안 수정", PayloadKind::Text, vec![]),
                // 화면 이름이 있는 문장은 모델 없이 처리한다.
                action(
                    actions::RESOLVE,
                    "문장으로 화면 이동",
                    PayloadKind::Text,
                    vec![Need::ForBranch(Capability::Model("multilingual-e5-small"))],
                ),
                action(
                    actions::SET_COMPOSING,
                    "입력기 조합 상태",
                    PayloadKind::Choice(&["true", "false"]),
                    vec![],
                ),
                action(
                    actions::RELOAD_SETTINGS,
                    "설정 다시 읽기",
                    PayloadKind::Empty,
                    vec![],
                ),
            ],
            bindings: ["1", "2", "3"]
                .into_iter()
                .zip(Screen::IDS)
                .map(|(key, id)| {
                    Binding::Window(
                        SURFACE_MAIN,
                        Shortcut {
                            key,
                            modifiers: vec![Modifier::Command],
                        },
                        Command {
                            action: actions::NAVIGATE,
                            payload: Payload::Choice(id),
                        },
                    )
                })
                .collect(),
            surfaces: vec![SurfaceSpec {
                id: SURFACE_MAIN,
                title: TITLE,
                kind: SurfaceKind::Content,
                state_type: TypeId::of::<ScenesViewState>(),
            }],
        }
    }

    fn create(&self) -> Result<Box<dyn Module>, ModuleError> {
        Ok(Box::new(ScenesModule {
            state: ScenesViewState::default(),
            data: self.data.clone(),
            dictation: self.dictation.clone(),
            matcher: self.matcher,
            settings: None,
            results: None,
            inbox: None,
            worker: None,
            last_request: DICTATION.0,
            pending: None,
            composing: false,
            held: None,
        }))
    }
}

struct ScenesModule {
    state: ScenesViewState,
    data: PathBuf,
    dictation: Option<PathBuf>,
    matcher: fn() -> Matcher,
    settings: Option<Rc<dyn Settings>>,
    results: Option<Arc<dyn ResultSink>>,
    inbox: Option<dictation::Inbox>,
    worker: Option<Sender<(RequestId, String)>>,
    last_request: u64,
    /// 결과를 기다리는 최신 요청. 대체된 요청의 결과는 버린다.
    pending: Option<RequestId>,
    composing: bool,
    /// 조합 중에 판정된 목적지. 조합이 끝나면 적용한다.
    held: Option<Screen>,
}

impl ScenesModule {
    fn draft_path(&self) -> PathBuf {
        self.data.join("draft.txt")
    }

    fn save_draft(&self) -> Result<(), ModuleError> {
        // 임시 파일에 쓴 뒤 바꿔 넣어 실패해도 이전 초안을 유지한다.
        let temporary = self.data.join(".draft.tmp");
        fs::create_dir_all(&self.data)
            .and_then(|()| fs::write(&temporary, &self.state.draft))
            .and_then(|()| fs::rename(&temporary, self.draft_path()))
            .map_err(|error| format!("초안을 저장하지 못했습니다. {error}"))
    }

    fn read_settings(&mut self) -> Result<(), ModuleError> {
        if let Some(settings) = &self.settings {
            self.state.large_text = toggle(settings, LARGE_TEXT, false)?;
            self.state.show_character_count = toggle(settings, SHOW_CHARACTER_COUNT, true)?;
        }
        Ok(())
    }

    fn cancel_request(&mut self) {
        self.pending = None;
        self.held = None;
        self.state.resolving = false;
        self.state.status.clear();
    }

    fn resolve(&mut self, text: &str) -> Result<(), ModuleError> {
        let text = text.trim();
        if text.is_empty() {
            return Ok(());
        }
        self.cancel_request();
        let results = self.results.clone().ok_or("모듈이 시작되지 않았습니다.")?;
        self.last_request += 1;
        let request = RequestId(self.last_request);
        let worker = match &self.worker {
            Some(worker) => worker,
            None => self.worker.insert(start_worker((self.matcher)(), results)?),
        };
        if worker.send((request, text.to_owned())).is_err() {
            self.worker = None;
            return Err("명령 처리가 중단되었습니다. 다시 시도해 주세요.".into());
        }
        self.pending = Some(request);
        self.state.resolving = true;
        self.state.status = RESOLVING.into();
        Ok(())
    }

    fn open(&mut self, screen: Screen) {
        self.state.screen = screen;
        self.state.status = format!("{} 화면을 열었습니다.", screen.title());
    }

    fn listen(&mut self, results: Arc<dyn ResultSink>) {
        let Some(directory) = &self.dictation else {
            self.state.dictation_status = "사용자 홈 폴더를 찾을 수 없습니다.".into();
            return;
        };
        self.state.dictation_status = match dictation::Inbox::listen(directory, move |text| {
            let _ = results.post(DICTATION, Ok(WorkValue::Data(Box::new(Dictation(text)))));
        }) {
            Ok(inbox) => {
                self.inbox = Some(inbox);
                "입력 대기 중".into()
            }
            Err(error) if error.kind() == ErrorKind::WouldBlock => {
                "다른 Mac Input Scenes가 입력을 받고 있습니다.".into()
            }
            Err(error) => format!("연결할 수 없습니다. {error}"),
        };
    }
}

fn start_worker(
    mut matcher: Matcher,
    results: Arc<dyn ResultSink>,
) -> Result<Sender<(RequestId, String)>, ModuleError> {
    let (send, receive) = mpsc::channel::<(RequestId, String)>();
    thread::Builder::new()
        .name("local-model".into())
        .spawn(move || {
            while let Ok((request, text)) = receive.recv() {
                let outcome = catch_unwind(AssertUnwindSafe(|| matcher(&text)))
                    .unwrap_or_else(|_| Err("명령 처리가 중단되었습니다.".into()))
                    .map(|screen| WorkValue::Data(Box::new(screen)));
                if results.post(request, outcome).is_err() {
                    break;
                }
            }
        })
        .map_err(|error| format!("명령 처리 작업을 시작할 수 없습니다. {error}"))?;
    Ok(send)
}

fn toggle(settings: &Rc<dyn Settings>, key: &str, default: bool) -> Result<bool, ModuleError> {
    Ok(settings.read(key)?.map_or(default, |value| value == "true"))
}

fn invalidate() -> Effects {
    Ok(vec![HostEffect::Invalidate(SURFACE_MAIN)])
}

impl Module for ScenesModule {
    fn start(&mut self, cx: ModuleContext) -> Effects {
        self.settings = Some(cx.settings);
        self.read_settings()?;
        // 읽지 못한 초안을 빈 초안으로 덮어쓰지 않도록 시작을 멈춘다.
        self.state.draft = match fs::read_to_string(self.draft_path()) {
            Ok(draft) => draft,
            Err(error) if error.kind() == ErrorKind::NotFound => String::new(),
            Err(error) => return Err(format!("초안을 읽지 못했습니다. {error}")),
        };
        self.results = Some(cx.results.clone());
        self.listen(cx.results);
        invalidate()
    }

    fn handle_action(&mut self, event: ActionEvent) -> Effects {
        let Command { action, payload } = event.command;
        match (action, payload) {
            (actions::NAVIGATE, Payload::Choice(id)) => {
                let screen = Screen::from_id(id).ok_or("알 수 없는 화면입니다.")?;
                if screen != self.state.screen {
                    self.cancel_request();
                    self.state.screen = screen;
                }
            }
            (actions::SET_DRAFT, Payload::Text(draft)) => {
                if draft == self.state.draft {
                    return Ok(vec![]);
                }
                self.state.draft = draft;
                self.save_draft()?;
            }
            (actions::RESOLVE, Payload::Text(text)) => self.resolve(&text)?,
            (actions::SET_COMPOSING, Payload::Choice(value)) => {
                self.composing = value == "true";
                if self.composing {
                    return Ok(vec![]);
                }
                match self.held.take() {
                    Some(screen) => self.open(screen),
                    None => return Ok(vec![]),
                }
            }
            (actions::RELOAD_SETTINGS, Payload::Empty) => self.read_settings()?,
            _ => return Err("지원하지 않는 명령입니다.".into()),
        }
        invalidate()
    }

    fn handle_result(&mut self, result: WorkResult) -> Effects {
        if result.request == DICTATION {
            let Ok(WorkValue::Data(data)) = result.outcome else {
                return Ok(vec![]);
            };
            let Ok(dictation) = data.downcast::<Dictation>() else {
                return Ok(vec![]);
            };
            self.resolve(&dictation.0)?;
            self.state.last_dictation = Some(dictation.0);
            return invalidate();
        }
        if self.pending != Some(result.request) {
            return Ok(vec![]);
        }
        self.pending = None;
        self.state.resolving = false;
        let screen = result.outcome.and_then(|value| match value {
            WorkValue::Data(data) => data
                .downcast::<Option<Screen>>()
                .map(|screen| *screen)
                .map_err(|_| "결과 형식이 다릅니다.".into()),
            _ => Err("결과 형식이 다릅니다.".into()),
        });
        match screen {
            Ok(Some(screen)) if self.composing => {
                self.held = Some(screen);
                self.state.status = "입력을 마치면 화면을 이동합니다.".into();
            }
            Ok(Some(screen)) => self.open(screen),
            Ok(None) => {
                self.state.status = "이동할 화면을 찾지 못했습니다. 홈, 상세, 설정 중 하나를 구체적으로 입력해 주세요.".into();
            }
            Err(error) => {
                eprintln!("Local model error: {error}");
                self.state.status = "로컬 모델로 명령을 처리할 수 없습니다. README의 모델 준비 절차를 확인해 주세요.".into();
            }
        }
        invalidate()
    }

    fn view_state(&self, surface: SurfaceId) -> Result<&ViewState, ModuleError> {
        if surface == SURFACE_MAIN {
            Ok(&self.state)
        } else {
            Err("선언하지 않은 표면입니다.".into())
        }
    }

    fn stop(&mut self) -> Result<(), ModuleError> {
        self.cancel_request();
        self.inbox = None;
        self.worker = None;
        self.results = None;
        self.settings = None;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use module_api::{ActivationId, Phase, Source};
    use module_host::{MemorySettings, ResultQueue, validate_descriptor};
    use std::time::{Duration, Instant};

    struct Host {
        root: PathBuf,
        module: Box<dyn Module>,
        settings: Rc<MemorySettings>,
        results: ResultQueue,
    }

    impl Host {
        fn start(name: &str, settings: &[(&str, &str)]) -> Self {
            let root = std::env::temp_dir().join(format!("scenes-{name}-{}", std::process::id()));
            fs::create_dir_all(&root).unwrap();
            let factory = ScenesFactory {
                data: root.join("data"),
                dictation: Some(root.join("inbox")),
                matcher: || {
                    Box::new(|text| match text {
                        "상세" => Ok(Some(Screen::Detail)),
                        "설정" => Ok(Some(Screen::Settings)),
                        "고장" => panic!("테스트용 중단"),
                        _ => Ok(None),
                    })
                },
            };
            let mut module = factory.create().unwrap();
            let results = ResultQueue::new(|| {});
            let settings = Rc::new(MemorySettings::with(settings));
            module
                .start(ModuleContext {
                    settings: settings.clone(),
                    results: results.sink(MODULE_ID, ActivationId(1)),
                })
                .unwrap();
            Self {
                root,
                module,
                settings,
                results,
            }
        }

        /// 수신기를 멈춘 뒤 소켓이 있는 폴더를 지운다.
        fn clean(mut self) {
            self.module.stop().unwrap();
            fs::remove_dir_all(&self.root).unwrap();
        }

        fn send(&mut self, action: module_api::ActionId, payload: Payload) {
            self.module
                .handle_action(ActionEvent {
                    command: Command { action, payload },
                    source: Source::View(SURFACE_MAIN),
                    phase: Phase::Invoke,
                    at: Instant::now(),
                })
                .unwrap();
        }

        fn resolve(&mut self, text: &str) {
            self.send(actions::RESOLVE, Payload::Text(text.into()));
        }

        fn settle(&mut self, count: usize) {
            let deadline = Instant::now() + Duration::from_secs(5);
            let mut handled = 0;
            while handled < count {
                assert!(Instant::now() < deadline, "결과가 오지 않았습니다.");
                for result in self.results.drain() {
                    self.module.handle_result(result).unwrap();
                    handled += 1;
                }
                thread::sleep(Duration::from_millis(5));
            }
        }

        fn state(&self) -> &ScenesViewState {
            self.module
                .view_state(SURFACE_MAIN)
                .unwrap()
                .downcast_ref()
                .unwrap()
        }
    }

    impl Drop for Host {
        fn drop(&mut self) {
            let _ = self.module.stop();
        }
    }

    #[test]
    fn declaration_is_valid_and_matches_piece_json() {
        let descriptor = ScenesFactory::new(Path::new("/unused")).descriptor();
        assert_eq!(validate_descriptor(&descriptor), Ok(()));
        let manifest = include_str!("../../../piece.json");
        assert!(manifest.contains(&format!("\"id\": \"{}\"", MODULE_ID.0)));
        assert!(manifest.contains(&format!("\"title\": \"{TITLE}\"")));
        assert!(manifest.contains(&format!("\"version\": \"{}\"", env!("CARGO_PKG_VERSION"))));
        for setting in descriptor.settings {
            let SettingKind::Toggle { default } = setting.kind;
            assert!(manifest.contains(&format!(
                "\"key\": \"{}\",\n        \"title\": \"{}\",\n        \"defaultValue\": {default}",
                setting.key, setting.title
            )));
        }
    }

    #[test]
    fn keeps_the_draft_across_navigation_and_sessions() {
        let mut host = Host::start("draft", &[(LARGE_TEXT, "true")]);
        assert!(host.state().large_text && host.state().show_character_count);
        host.send(actions::SET_DRAFT, Payload::Text("한글 초안".into()));
        host.send(actions::NAVIGATE, Payload::Choice("detail"));
        assert_eq!(host.state().screen, Screen::Detail);
        assert_eq!(host.state().draft, "한글 초안");
        drop(host);
        let host = Host::start("draft", &[]);
        assert_eq!(host.state().screen, Screen::Home);
        assert_eq!(host.state().draft, "한글 초안");
        host.clean();
    }

    #[test]
    fn rereads_settings_changed_while_the_session_is_open() {
        let mut host = Host::start("settings", &[]);
        host.settings.write(LARGE_TEXT, "true").unwrap();
        host.settings.write(SHOW_CHARACTER_COUNT, "false").unwrap();
        host.send(actions::RELOAD_SETTINGS, Payload::Empty);
        assert!(host.state().large_text && !host.state().show_character_count);
        host.clean();
    }

    #[test]
    fn applies_only_the_latest_request() {
        let mut host = Host::start("latest", &[]);
        host.resolve("상세");
        host.resolve("설정");
        host.settle(2);
        assert_eq!(host.state().screen, Screen::Settings);

        host.resolve("상세");
        host.send(actions::NAVIGATE, Payload::Choice("home"));
        host.settle(1);
        assert_eq!(host.state().screen, Screen::Home);

        host.resolve("아무거나");
        host.settle(1);
        assert_eq!(host.state().screen, Screen::Home);
        assert!(!host.state().resolving);

        host.resolve("고장");
        host.settle(1);
        assert!(!host.state().resolving);
        host.resolve("상세");
        host.settle(1);
        assert_eq!(host.state().screen, Screen::Detail);
        host.clean();
    }

    #[test]
    fn holds_a_destination_until_composition_ends() {
        let mut host = Host::start("compose", &[]);
        host.resolve("상세");
        host.send(actions::SET_COMPOSING, Payload::Choice("true"));
        host.settle(1);
        assert_eq!(host.state().screen, Screen::Home);
        host.send(actions::SET_COMPOSING, Payload::Choice("false"));
        assert_eq!(host.state().screen, Screen::Detail);

        host.resolve("설정");
        host.send(actions::SET_COMPOSING, Payload::Choice("true"));
        host.settle(1);
        host.send(actions::NAVIGATE, Payload::Choice("home"));
        host.send(actions::SET_COMPOSING, Payload::Choice("false"));
        assert_eq!(host.state().screen, Screen::Home);
        host.clean();
    }

    #[test]
    fn resolves_dictated_commands() {
        let mut host = Host::start("dictation", &[]);
        std::os::unix::net::UnixDatagram::unbound()
            .unwrap()
            .send_to("설정".as_bytes(), host.root.join("inbox/dictation.sock"))
            .unwrap();
        host.settle(2);
        assert_eq!(host.state().screen, Screen::Settings);
        assert_eq!(host.state().last_dictation.as_deref(), Some("설정"));
        host.clean();
    }
}
