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
    worker: Option<Sender<Request>>,
    pending: Option<Receiver<CommandResult>>,
    superseded: bool,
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
                self.submit(ui.ctx());
            }
        });
        if !self.status.is_empty() {
            ui.label(&self.status);
        }
    }

    fn submit(&mut self, ctx: &egui::Context) {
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
        if worker.send((self.text.trim().into(), send)).is_err() {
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
        self.status.clear();
    }

    pub(crate) fn destination(&mut self) -> Option<Screen> {
        let result = match self.pending.as_ref()?.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => {
                self.worker = None;
                Err("명령 처리가 중단되었습니다.".into())
            }
        };
        self.pending = None;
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
