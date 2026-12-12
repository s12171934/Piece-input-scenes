use eframe::egui;

const APP_NAME: &str = "Mac Input Scenes";

fn main() -> eframe::Result {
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
        Box::new(|_| Ok(Box::new(AppState::default()))),
    )
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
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
}

impl AppState {
    fn navigate(&mut self, screen: Screen) {
        self.screen = screen;
    }
}

impl eframe::App for AppState {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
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

                for screen in Screen::ALL {
                    let item = egui::Button::selectable(self.screen == screen, screen.title());
                    if ui.add_sized([ui.available_width(), 36.0], item).clicked() {
                        self.navigate(screen);
                    }
                    ui.add_space(4.0);
                }
            });

        let content_frame = egui::Frame::central_panel(ui.style()).inner_margin(24);
        egui::CentralPanel::default()
            .frame(content_frame)
            .show(ui, |ui| {
                ui.heading(egui::RichText::new(self.screen.title()).size(26.0));
                ui.add_space(12.0);

                match self.screen {
                    Screen::Home => {
                        let label = ui.label("초안");
                        ui.add(
                            egui::TextEdit::multiline(&mut self.draft)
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
    }
}
