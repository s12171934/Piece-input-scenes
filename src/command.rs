use std::{
    sync::mpsc::{self, Receiver, Sender, TryRecvError},
    thread,
};

use eframe::egui;

use crate::{
    Screen,
    model::{ModelError, match_command},
};

pub(crate) const INPUT_ID: &str = "navigation-command";
type CommandResult = Result<Option<Screen>, ModelError>;
type Request = (String, Sender<CommandResult>);

#[derive(Default)]
pub(crate) struct CommandInput {
    text: String,
    status: String,
    last_dictation: Option<String>,
    worker: Option<Sender<Request>>,
    pending: Option<Receiver<CommandResult>>,
    superseded: bool,
    queued_dictation: Option<String>,
}

impl CommandInput {
    pub(crate) fn show(&mut self, ui: &mut egui::Ui, ime_active: bool) {
        let id = egui::Id::unique(INPUT_ID);
        let label = ui.label("화면 이동 명령");
        ui.horizontal(|ui| {
            let enter = !ime_active
                && ui.memory(|memory| memory.has_focus(id))
                && ui.input(|input| {
                    input.events.iter().any(|event| {
                        matches!(event, egui::Event::Key {
                        key: egui::Key::Enter, pressed: true, repeat: false, modifiers, ..
                    } if modifiers.is_none())
                    })
                });
            ui.add(
                egui::TextEdit::singleline(&mut self.text)
                    .id(id)
                    .return_key(None)
                    .char_limit(240)
                    .hint_text("예: 앱 설정을 열어 줘")
                    .desired_width((ui.available_width() - 72.0).max(0.0)),
            )
            .labelled_by(label.id);
            let can_submit = !ime_active && self.pending.is_none() && !self.text.trim().is_empty();
            let submitted = ui
                .add_enabled(can_submit, egui::Button::new("이동"))
                .clicked();
            if can_submit && (submitted || enter) {
                self.submit(ui.ctx(), self.text.trim().to_owned());
            }
        });
        if let Some(text) = &self.last_dictation {
            ui.add(
                egui::Label::new(format!("최근 받아쓰기 입력 · {text}"))
                    .wrap()
                    .selectable(true),
            );
        }
        if !self.status.is_empty() {
            ui.label(&self.status);
        }
    }

    fn submit(&mut self, ctx: &egui::Context, text: String) {
        if self.worker.is_none() {
            match start_worker(ctx.clone()) {
                Ok(worker) => self.worker = Some(worker),
                Err(error) => {
                    self.status = format!("명령 처리 작업을 시작할 수 없습니다. {error}");
                    return;
                }
            }
        }
        let (send, receive) = mpsc::channel();
        let worker = self.worker.as_ref().unwrap();
        if worker.send((text, send)).is_err() {
            self.worker = None;
            self.status = "명령 처리가 중단되었습니다. 다시 시도해 주세요.".into();
            return;
        }
        self.pending = Some(receive);
        self.superseded = false;
        self.status = "이동할 화면을 찾는 중…".into();
    }

    pub(crate) fn supersede(&mut self) {
        self.superseded = true;
        self.queued_dictation = None;
        self.status.clear();
    }

    #[cfg(target_os = "macos")]
    pub(crate) fn submit_dictation(&mut self, ctx: &egui::Context, text: String) {
        self.last_dictation = Some(text.clone());
        if self.pending.is_some() {
            self.superseded = true;
            self.queued_dictation = Some(text);
            self.status = "이동할 화면을 찾는 중…".into();
        } else {
            self.submit(ctx, text);
        }
    }

    pub(crate) fn destination(&mut self, ctx: &egui::Context) -> Option<Screen> {
        let result = match self.pending.as_ref()?.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => {
                self.worker = None;
                Err("명령 처리가 중단되었습니다.".into())
            }
        };
        self.pending = None;
        if let Some(text) = self.queued_dictation.take() {
            self.submit(ctx, text);
            return None;
        }
        if self.superseded {
            return None;
        }
        match result {
            Ok(Some(screen)) => {
                self.status = format!("{} 화면을 열었습니다.", screen.title());
                Some(screen)
            }
            Ok(None) => {
                self.status = "이동할 화면을 찾지 못했습니다. 홈, 상세, 설정 중 하나를 구체적으로 입력해 주세요.".into();
                None
            }
            Err(error) => {
                self.status = "로컬 모델로 명령을 처리할 수 없습니다. README의 모델 준비 절차를 확인해 주세요.".into();
                eprintln!("Local model error: {error}");
                None
            }
        }
    }
}

#[cfg(target_os = "macos")]
pub(crate) mod dictation {
    use std::{
        fs::{self, DirBuilder, OpenOptions},
        io::{self, ErrorKind},
        os::unix::{
            fs::{DirBuilderExt, FileTypeExt, PermissionsExt},
            net::UnixDatagram,
        },
        sync::{Arc, Mutex},
        thread,
    };

    use eframe::egui;

    const MAX_CHARS: usize = 240;
    const MAX_BYTES: usize = MAX_CHARS * 4;

    #[derive(Clone, Default)]
    pub(crate) struct Inbox(Arc<Mutex<Option<String>>>);

    impl Inbox {
        pub(crate) fn listen(ctx: egui::Context) -> io::Result<Self> {
            let directory = std::env::home_dir()
                .ok_or_else(|| io::Error::other("사용자 홈 폴더를 찾을 수 없습니다."))?
                .join("Library/Caches/local.mac-input-scenes");
            match DirBuilder::new().mode(0o700).create(&directory) {
                Ok(()) => {}
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
            let metadata = fs::symlink_metadata(&directory)?;
            if !metadata.is_dir() || metadata.permissions().mode() & 0o077 != 0 {
                return Err(io::Error::other(
                    "받아쓰기 연결 폴더는 사용자 전용이어야 합니다.",
                ));
            }

            // Hold the lock for the lifetime of the receiver so a second launch
            // cannot remove the live socket. A crash leaves only a stale path.
            let lock = OpenOptions::new()
                .write(true)
                .create(true)
                .truncate(false)
                .open(directory.join("dictation.lock"))?;
            lock.try_lock()?;
            let path = directory.join("dictation.sock");
            match fs::symlink_metadata(&path) {
                Ok(metadata) if metadata.file_type().is_socket() => fs::remove_file(&path)?,
                Ok(_) => return Err(io::Error::other("받아쓰기 소켓 경로가 사용 중입니다.")),
                Err(error) if error.kind() == ErrorKind::NotFound => {}
                Err(error) => return Err(error),
            }
            let socket = UnixDatagram::bind(&path)?;
            let inbox = Self::default();
            let receiver = inbox.clone();
            thread::Builder::new()
                .name("dictation-inbox".into())
                .spawn(move || {
                    let mut packet = [0; MAX_BYTES + 1];
                    loop {
                        match socket.recv(&mut packet) {
                            Ok(n) => {
                                if let Some(text) = command_text(&packet[..n]) {
                                    *receiver.0.lock().unwrap() = Some(text.to_owned());
                                    ctx.request_repaint();
                                }
                            }
                            Err(error) if error.kind() == ErrorKind::Interrupted => continue,
                            Err(error) => {
                                eprintln!("Dictation receiver: {error}");
                                break;
                            }
                        }
                    }
                    let _ = fs::remove_file(path);
                    drop(lock);
                })?;
            Ok(inbox)
        }

        pub(crate) fn take(&self) -> Option<String> {
            self.0.lock().unwrap().take()
        }
    }

    fn command_text(packet: &[u8]) -> Option<&str> {
        let text = std::str::from_utf8(packet).ok()?.trim();
        (packet.len() <= MAX_BYTES && !text.is_empty() && text.chars().count() <= MAX_CHARS)
            .then_some(text)
    }

    #[cfg(test)]
    #[test]
    fn accepts_complete_korean_commands_and_rejects_invalid_packets() {
        assert_eq!(
            command_text("  설정 화면으로 이동.  ".as_bytes()),
            Some("설정 화면으로 이동.")
        );
        for packet in [
            b" ".as_slice(),
            &[0xff],
            "가".repeat(MAX_CHARS + 1).as_bytes(),
            &vec![b' '; MAX_BYTES + 1],
        ] {
            assert_eq!(command_text(packet), None);
        }
    }
}

fn start_worker(ctx: egui::Context) -> std::io::Result<Sender<Request>> {
    let (send, receive) = mpsc::channel::<Request>();
    thread::Builder::new()
        .name("local-model".into())
        .spawn(move || {
            let mut classifier = None;
            while let Ok((text, respond)) = receive.recv() {
                let result = match_command(&text, &mut classifier);
                if respond.send(result).is_ok() {
                    ctx.request_repaint();
                }
            }
        })?;
    Ok(send)
}
