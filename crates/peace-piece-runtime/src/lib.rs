//! Peace Piece 실행 인터페이스(버전 1). 보드가 dylib을 같은 프로세스에 로드하고 macOS 메인
//! 스레드에서 `start` → `view` → `stop` 순서로 부른다. 세션마다 셸 역할(설정 범위, 활성화에
//! 고정한 결과 통로, 뷰 명령 검사)을 맡아 씬 모듈과 AppKit 화면을 잇는다.
#![cfg(target_os = "macos")]

use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    ffi::{CStr, c_char, c_void},
    path::Path,
    ptr,
    rc::Rc,
    sync::Arc,
    time::Instant,
};

use dispatch2::DispatchQueue;
use input_scenes::{MODULE_ID, SURFACE_MAIN, ScenesFactory, ScenesViewState, actions};
use input_scenes_appkit::ScenesSurface;
use module_api::{
    ActionEvent, ActivationId, Command, Effects, HostEffect, Module, ModuleContext,
    ModuleDescriptor, ModuleFactory, Payload, Phase, Source,
};
use module_host::{
    FileSettings, HostResultSink, ResultQueue, check_view_command, validate_descriptor,
};
use objc2::MainThreadMarker;

thread_local! {
    static NEXT_SESSION: Cell<u64> = const { Cell::new(1) };
    static SESSIONS: RefCell<BTreeMap<u64, Session>> = const { RefCell::new(BTreeMap::new()) };
}

struct Session {
    descriptor: ModuleDescriptor,
    module: Box<dyn Module>,
    surface: ScenesSurface,
    activation: ActivationId,
    sink: Arc<HostResultSink>,
    results: ResultQueue,
}

impl Session {
    /// `root`는 보드가 준 모듈 데이터 폴더다. 설정은 `settings/modules/<id>/`, 초안은 `data/`에 둔다.
    fn start(id: u64, mtm: MainThreadMarker, root: &Path) -> Result<Self, String> {
        let factory = ScenesFactory::new(root);
        let descriptor = factory.descriptor();
        validate_descriptor(&descriptor).map_err(|errors| errors.join(", "))?;
        let activation = ActivationId(id);
        let results = ResultQueue::new(move || {
            DispatchQueue::main().exec_async(move || on_session(id, Session::drain));
        });
        let sink = results.sink(MODULE_ID, activation);
        let module = factory.create()?;
        // AppKit 콜백 안에서 세션을 다시 빌리지 않도록 명령은 다음 메인 턴에 처리한다.
        let surface = ScenesSurface::new(mtm, move |command| {
            DispatchQueue::main().exec_async(move || {
                on_session(id, |session| session.handle(command));
            });
        });
        let mut session = Self {
            descriptor,
            module,
            surface,
            activation,
            sink,
            results,
        };
        let effects = session.module.start(ModuleContext {
            settings: Rc::new(FileSettings::new(root.join("settings"), MODULE_ID)),
            results: session.sink.clone(),
        })?;
        session.apply(Ok(effects));
        Ok(session)
    }

    fn act(&mut self, command: Command) -> Effects {
        check_view_command(&self.descriptor, SURFACE_MAIN, &command)?;
        self.module.handle_action(ActionEvent {
            command,
            source: Source::View(SURFACE_MAIN),
            phase: Phase::Invoke,
            at: Instant::now(),
        })
    }

    fn handle(&mut self, command: Command) {
        let effects = self.act(command);
        self.apply(effects);
    }

    fn drain(&mut self) {
        for result in self.results.drain() {
            if result.activation == self.activation && result.module == MODULE_ID {
                let effects = self.module.handle_result(result);
                self.apply(effects);
            }
        }
    }

    fn apply(&self, effects: Effects) {
        match effects {
            Ok(effects) => {
                if effects
                    .iter()
                    .any(|effect| matches!(effect, HostEffect::Invalidate(s) if *s == SURFACE_MAIN))
                {
                    self.render(None);
                }
            }
            Err(error) => self.render(Some(&error)),
        }
    }

    fn render(&self, error: Option<&str>) {
        if let Some(state) = self
            .module
            .view_state(SURFACE_MAIN)
            .ok()
            .and_then(|state| state.downcast_ref::<ScenesViewState>())
        {
            self.surface.render(state, error);
        }
    }
}

/// 세션을 끝낸다. 큐에 남아 아직 전달되지 않은 입력도 초안에 반영한다.
fn finish(mut session: Session) {
    session.sink.close();
    let draft = session.surface.draft();
    if let Err(error) = session.act(Command {
        action: actions::SET_DRAFT,
        payload: Payload::Text(draft),
    }) {
        eprintln!("Mac Input Scenes: {error}");
    }
    if let Err(error) = session.module.stop() {
        eprintln!("Mac Input Scenes: {error}");
    }
}

fn on_session(id: u64, action: impl FnOnce(&mut Session)) {
    SESSIONS.with(|sessions| {
        if let Some(session) = sessions.borrow_mut().get_mut(&id) {
            action(session);
        }
    });
}

#[unsafe(no_mangle)]
pub extern "C" fn peace_piece_runtime_version() -> u32 {
    1
}

#[unsafe(no_mangle)]
pub extern "C" fn peace_piece_runtime_id() -> *const c_char {
    c"mac-input-scenes".as_ptr()
}

/// # Safety
/// When non-null, `data_directory` must point to a readable, NUL-terminated path for this call.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn peace_piece_runtime_start(data_directory: *const c_char) -> u64 {
    let Some(mtm) = MainThreadMarker::new() else {
        return 0;
    };
    if data_directory.is_null() {
        return 0;
    }
    let Ok(root) = (unsafe { CStr::from_ptr(data_directory) }).to_str() else {
        return 0;
    };
    if root.is_empty() {
        return 0;
    }
    let id = NEXT_SESSION.with(|next| next.replace(next.get() + 1));
    match Session::start(id, mtm, Path::new(root)) {
        Ok(session) => {
            SESSIONS.with(|sessions| sessions.borrow_mut().insert(id, session));
            id
        }
        Err(error) => {
            eprintln!("Mac Input Scenes: {error}");
            0
        }
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn peace_piece_runtime_view(session: u64) -> *mut c_void {
    if MainThreadMarker::new().is_none() {
        return ptr::null_mut();
    }
    SESSIONS.with(|sessions| {
        sessions
            .borrow()
            .get(&session)
            .map_or(ptr::null_mut(), |session| {
                ptr::from_ref(session.surface.view()).cast_mut().cast()
            })
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn peace_piece_runtime_stop(session: u64) {
    if MainThreadMarker::new().is_none() {
        return;
    }
    // 대여를 끝낸 뒤 정리한다.
    let session = SESSIONS.with(|sessions| sessions.borrow_mut().remove(&session));
    if let Some(session) = session {
        finish(session);
    }
}
