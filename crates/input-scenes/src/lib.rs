//! 홈·상세·설정 화면 이동. 독립 앱(eframe)과 Peace Piece 모듈이 함께 쓴다.

#[cfg(target_os = "macos")]
pub mod dictation;
pub mod model;
#[cfg(target_os = "macos")]
mod module;
pub mod navigation;

#[cfg(target_os = "macos")]
pub use module::{
    MODULE_ID, Matcher, SURFACE_MAIN, ScenesFactory, ScenesViewState, TITLE, actions,
};

#[derive(Clone, Copy, Debug, Default, Hash, PartialEq, Eq)]
pub enum Screen {
    #[default]
    Home,
    Detail,
    Settings,
}

impl Screen {
    pub const ALL: [Self; 3] = [Self::Home, Self::Detail, Self::Settings];
    /// `ALL`과 같은 순서의 명령 인자.
    pub const IDS: [&'static str; 3] = ["home", "detail", "settings"];

    pub fn title(self) -> &'static str {
        match self {
            Self::Home => "홈",
            Self::Detail => "상세",
            Self::Settings => "설정",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        let index = Self::IDS.iter().position(|known| *known == id)?;
        Some(Self::ALL[index])
    }
}
