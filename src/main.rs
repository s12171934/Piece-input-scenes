use eframe::egui;

mod benchmark;
mod command;
mod model;
mod navigation;
mod shortcuts;

const APP_NAME: &str = "Mac Input Scenes";
const DRAFT_ID: &str = "home-draft";

fn main() -> Result<(), model::ModelError> {
    match std::env::args().skip(1).collect::<Vec<_>>().as_slice() {
        [] => run_app().map_err(|error| std::io::Error::other(error.to_string()).into()),
        [flag, name] if flag == "--benchmark" => {
            let model = match name.as_str() {
                "e5" => model::Model::E5,
                "minilm" => model::Model::MiniLm,
                _ => return Err("사용법: mac-input-scenes --benchmark e5|minilm".into()),
            };
            benchmark::run(model)
        }
        _ => Err("사용법: mac-input-scenes [--benchmark e5|minilm]".into()),
    }
}

fn run_app() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([800.0, 520.0])
            .with_min_inner_size([560.0, 360.0]),
        centered: true,
        ..Default::default()
    };

    eframe::run_native(
        APP_NAME,
        options,
        Box::new(|creation| {
            Ok(Box::new(AppState {
                #[cfg(target_os = "macos")]
                dictation_inbox: match command::dictation::Inbox::listen(creation.egui_ctx.clone())
                {
                    Ok(inbox) => Some(inbox),
                    Err(error) => {
                        eprintln!("Dictation receiver: {error}");
                        None
                    }
                },
                ..Default::default()
            }))
        }),
    )
}

#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
enum Screen {
    #[default]
    Home,
    Detail,
    Settings,
}

impl Screen {
    const ALL: [Self; 3] = [Self::Home, Self::Detail, Self::Settings];

    fn title(self) -> &'static str {
        match self {
            Self::Home => "홈",
            Self::Detail => "상세",
            Self::Settings => "설정",
        }
    }
}

#[derive(Default)]
struct AppState {
    screen: Screen,
    draft: String,
    composing: bool,
    pending_screen: Option<Screen>,
    command: command::CommandInput,
    #[cfg(target_os = "macos")]
    dictation_inbox: Option<command::dictation::Inbox>,
}

impl AppState {
    fn request_navigation(&mut self, screen: Screen) {
        if screen != self.screen {
            self.command.supersede();
        }
        self.pending_screen = Some(screen);
    }

    fn navigate(&mut self, ctx: &egui::Context, screen: Screen) {
        if self.screen == screen {
            return;
        }
        ctx.memory_mut(|memory| {
            memory.surrender_focus(egui::Id::unique(DRAFT_ID));
            memory.surrender_focus(egui::Id::unique(command::INPUT_ID));
        });
        self.screen = screen;
        ctx.request_repaint();
    }

    fn apply_navigation(&mut self, ctx: &egui::Context) {
        if !self.composing
            && let Some(screen) = self.pending_screen.take()
        {
            self.navigate(ctx, screen);
        }
    }

    fn show(&mut self, ui: &mut egui::Ui) {
        if !ui.memory(|memory| {
            memory.has_focus(egui::Id::unique(DRAFT_ID))
                || memory.has_focus(egui::Id::unique(command::INPUT_ID))
        }) {
            self.composing = false;
        }
        let (shortcut, ime_event) =
            ui.input_mut(|input| shortcuts::window_shortcut(input, &mut self.composing));
        if let Some(screen) = shortcut {
            self.request_navigation(screen);
        }
        if !ime_event {
            self.apply_navigation(ui.ctx());
        }

        let sidebar_frame = egui::Frame::side_top_panel(ui.style())
            .inner_margin(16)
            .fill(ui.visuals().faint_bg_color);

        egui::Panel::left("navigation")
            .resizable(false)
            .exact_size(178.0)
            .frame(sidebar_frame)
            .show(ui, |ui| {
                ui.strong(APP_NAME);
                ui.add_space(16.0);

                for (index, screen) in Screen::ALL.into_iter().enumerate() {
                    let item = egui::Button::selectable(self.screen == screen, screen.title());
                    if ui
                        .add_sized([ui.available_width(), 36.0], item)
                        .on_hover_text(shortcuts::WINDOW_LABELS[index])
                        .clicked()
                    {
                        self.request_navigation(screen);
                    }
                    ui.add_space(4.0);
                }
            });

        egui::Panel::bottom("command")
            .resizable(false)
            .frame(egui::Frame::side_top_panel(ui.style()).inner_margin(16))
            .show(ui, |ui| self.command.show(ui, self.composing || ime_event));

        let content_frame = egui::Frame::central_panel(ui.style()).inner_margin(24);
        egui::CentralPanel::default()
            .frame(content_frame)
            .show(ui, |ui| {
                ui.push_id(self.screen, |ui| {
                    ui.heading(egui::RichText::new(self.screen.title()).size(26.0));
                    ui.add_space(12.0);

                    match self.screen {
                        Screen::Home => {
                            let label = ui.label("초안");
                            ui.add(
                                egui::TextEdit::multiline(&mut self.draft)
                                    .id(egui::Id::unique(DRAFT_ID))
                                    .hint_text("초안을 입력하세요")
                                    .desired_width(f32::INFINITY)
                                    .desired_rows(6),
                            )
                            .labelled_by(label.id);
                        }
                        Screen::Detail => {
                            ui.label("초안 미리보기");
                            egui::ScrollArea::vertical().show(ui, |ui| {
                                if self.draft.is_empty() {
                                    ui.weak("홈에서 작성한 내용이 여기에 표시됩니다.");
                                } else {
                                    ui.label(&self.draft);
                                }
                            });
                        }
                        Screen::Settings => {
                            egui::Grid::new("appearance-settings").show(ui, |ui| {
                                ui.strong("화면 모드");
                                ui.label("시스템 설정 사용");
                                ui.end_row();
                                ui.strong("표시 언어");
                                ui.label("한국어");
                                ui.end_row();
                            });
                        }
                    }
                });
            });

        // Finish rendering the selected screen and let its editor receive any IME commit.
        self.apply_navigation(ui.ctx());
    }
}

impl eframe::App for AppState {
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        #[cfg(target_os = "macos")]
        if let Some(text) = self
            .dictation_inbox
            .as_ref()
            .and_then(command::dictation::Inbox::take)
        {
            self.command.submit_dictation(ctx, text);
        }
        if let Some(screen) = self.command.destination(ctx) {
            self.pending_screen = Some(screen);
        }
        if ctx.input(|input| {
            let viewport = input.viewport();
            viewport.visible() == Some(false)
        }) {
            self.composing = false;
            self.apply_navigation(ctx);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.show(ui);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn show(app: &mut AppState, ctx: &egui::Context, events: Vec<egui::Event>) {
        ctx.run_ui(
            egui::RawInput {
                focused: true,
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 520.0),
                )),
                events,
                ..Default::default()
            },
            |ui| app.show(ui),
        )
        .drop_without_applying_deltas();
    }

    fn key(key: egui::Key, pressed: bool, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        }
    }

    #[test]
    fn keeps_draft_and_focus_on_reselect_and_releases_editor_on_navigation() {
        let ctx = egui::Context::default();
        let mut app = AppState::default();
        let draft_id = egui::Id::unique(DRAFT_ID);
        let command_id = egui::Id::unique(command::INPUT_ID);
        show(&mut app, &ctx, vec![]);
        ctx.memory_mut(|memory| memory.request_focus(draft_id));
        let cmd = egui::Modifiers::MAC_CMD;
        show(
            &mut app,
            &ctx,
            vec![
                egui::Event::Text("1".into()),
                key(egui::Key::Num1, true, cmd),
            ],
        );
        assert_eq!(app.screen, Screen::Home);
        assert!(ctx.memory(|memory| memory.has_focus(draft_id)));
        show(
            &mut app,
            &ctx,
            vec![
                egui::Event::Ime(egui::ImeEvent::Preedit {
                    text: "하".into(),
                    active_range_chars: None,
                }),
                key(egui::Key::Num2, true, cmd),
            ],
        );
        assert_eq!(app.screen, Screen::Home);
        show(
            &mut app,
            &ctx,
            vec![
                egui::Event::Ime(egui::ImeEvent::Commit("한글".into())),
                key(egui::Key::Num2, false, cmd),
                key(egui::Key::Num2, true, cmd),
            ],
        );
        assert_eq!(app.screen, Screen::Detail);
        assert_eq!(app.draft, "1한글");
        assert!(!ctx.memory(|memory| memory.has_focus(draft_id)));
        for _ in 0..4 {
            show(
                &mut app,
                &ctx,
                vec![
                    key(egui::Key::Tab, true, egui::Modifiers::NONE),
                    key(egui::Key::Tab, false, egui::Modifiers::NONE),
                ],
            );
            if ctx.memory(|memory| memory.has_focus(command_id)) {
                return;
            }
        }
        panic!("Tab did not reach the new screen's command field");
    }
}
