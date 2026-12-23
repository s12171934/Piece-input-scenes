//! 씬 모듈의 본문(표면 `main`). 사용자 입력은 `Command`로만 보내고 화면은 `render`로만 갱신한다.
//! 모든 호출은 메인 스레드에서 이뤄진다.

use std::{
    cell::{Cell, OnceCell},
    rc::{Rc, Weak},
};

use input_scenes::{ScenesViewState, Screen, actions};
use module_api::{ActionId, Command, Payload};
use objc2::{
    DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{NSObject, NSObjectProtocol, ProtocolObject},
    sel,
};
use objc2_app_kit::{
    NSAccessibility, NSBezelStyle, NSBorderType, NSBox, NSBoxType, NSButton, NSColor,
    NSControlTextEditingDelegate, NSEvent, NSEventModifierFlags, NSFont, NSLayoutAttribute,
    NSLayoutConstraint, NSLayoutConstraintOrientation, NSScrollView, NSSegmentSwitchTracking,
    NSSegmentedControl, NSStackView, NSTextDelegate, NSTextField, NSTextFieldDelegate,
    NSTextInputClient, NSTextView, NSTextViewDelegate, NSUserInterfaceLayoutOrientation, NSView,
};
use objc2_foundation::{NSInteger, NSNotification, NSSize, NSString};

/// 보드 계약의 상한(764×572pt)보다 작은 표면 최소 크기.
const MIN_WIDTH: f64 = 440.0;
const MIN_HEIGHT: f64 = 360.0;
const INSET: f64 = 20.0;
const MAX_COMMAND_CHARS: usize = 240;

type Send = Box<dyn Fn(Command)>;

struct Shared {
    send: Send,
    root: Retained<RootView>,
    screens: Retained<NSSegmentedControl>,
    /// `Screen::ALL`과 같은 순서의 본문.
    pages: [Retained<NSView>; 3],
    draft: Retained<NSTextView>,
    draft_count: Retained<NSTextField>,
    preview: Retained<NSTextView>,
    preview_empty: Retained<NSTextField>,
    preview_count: Retained<NSTextField>,
    dictation_status: Retained<NSTextField>,
    command: Retained<NSTextField>,
    submit: Retained<NSButton>,
    last_dictation: Retained<NSTextField>,
    status: Retained<NSTextField>,
    shown: Cell<Option<Screen>>,
    resolving: Cell<bool>,
    composing: Cell<bool>,
}

pub struct ScenesSurface {
    shared: Rc<Shared>,
    _controls: Retained<Controls>,
}

fn ns(text: &str) -> Retained<NSString> {
    NSString::from_str(text)
}

fn activate(constraints: &[Retained<NSLayoutConstraint>]) {
    for constraint in constraints {
        constraint.setActive(true);
    }
}

/// 오토레이아웃으로 배치할 하위 뷰를 붙인다.
fn add(parent: &NSView, views: &[&NSView]) {
    for view in views {
        view.setTranslatesAutoresizingMaskIntoConstraints(false);
        parent.addSubview(view);
    }
}

fn fill_width(view: &NSView, parent: &NSView) {
    activate(&[
        view.leadingAnchor()
            .constraintEqualToAnchor(&parent.leadingAnchor()),
        view.trailingAnchor()
            .constraintEqualToAnchor(&parent.trailingAnchor()),
    ]);
}

fn label(text: &str, mtm: MainThreadMarker) -> Retained<NSTextField> {
    NSTextField::labelWithString(&ns(text), mtm)
}

/// 폭이 모자라면 줄을 바꾸는 보조 문구. 긴 문장이 표면의 최소 폭을 키우지 않는다.
fn note(text: &str, mtm: MainThreadMarker) -> Retained<NSTextField> {
    let field = NSTextField::wrappingLabelWithString(&ns(text), mtm);
    field.setTextColor(Some(&NSColor::secondaryLabelColor()));
    field.setContentCompressionResistancePriority_forOrientation(
        1.0,
        NSLayoutConstraintOrientation::Horizontal,
    );
    field
}

fn text_area(name: &str, mtm: MainThreadMarker) -> (Retained<NSScrollView>, Retained<NSTextView>) {
    let scroll = NSTextView::scrollableTextView(mtm);
    let text = scroll
        .documentView()
        .and_then(|view| view.downcast::<NSTextView>().ok())
        .expect("scrollableTextView contains an NSTextView");
    scroll.setBorderType(NSBorderType::LineBorder);
    text.setRichText(false);
    text.setTextContainerInset(NSSize::new(6.0, 8.0));
    text.setAccessibilityLabel(Some(&ns(name)));
    (scroll, text)
}

/// 제목, 글 영역, 글자 수를 세로로 배치한 본문.
fn text_page(
    title: &str,
    scroll: &NSScrollView,
    count: &NSTextField,
    mtm: MainThreadMarker,
) -> Retained<NSView> {
    let page = NSView::new(mtm);
    let title = label(title, mtm);
    count.setTextColor(Some(&NSColor::secondaryLabelColor()));
    add(&page, &[&title, scroll, count]);
    fill_width(&title, &page);
    fill_width(scroll, &page);
    fill_width(count, &page);
    activate(&[
        title.topAnchor().constraintEqualToAnchor(&page.topAnchor()),
        scroll
            .topAnchor()
            .constraintEqualToAnchor_constant(&title.bottomAnchor(), 8.0),
        count
            .topAnchor()
            .constraintEqualToAnchor_constant(&scroll.bottomAnchor(), 6.0),
        count
            .bottomAnchor()
            .constraintEqualToAnchor(&page.bottomAnchor()),
    ]);
    page
}

fn settings_page(dictation_status: &NSTextField, mtm: MainThreadMarker) -> Retained<NSView> {
    let page = NSView::new(mtm);
    let rows = NSStackView::new(mtm);
    rows.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
    rows.setAlignment(NSLayoutAttribute::Leading);
    rows.setSpacing(4.0);
    add(&page, &[&rows]);
    fill_width(&rows, &page);
    activate(&[
        rows.topAnchor().constraintEqualToAnchor(&page.topAnchor()),
        rows.bottomAnchor()
            .constraintLessThanOrEqualToAnchor(&page.bottomAnchor()),
    ]);
    let appearance = note("보드 설정 사용", mtm);
    let language = note("한국어", mtm);
    let text = note(
        "보드의 피스 설정에서 글자 크기와 글자 수 표시를 바꿉니다.",
        mtm,
    );
    for (title, value) in [
        ("화면 모드", &*appearance),
        ("표시 언어", &*language),
        ("글자 표시", &*text),
        ("받아쓰기 연결", dictation_status),
    ] {
        let title = label(title, mtm);
        title.setFont(Some(
            &NSFont::boldSystemFontOfSize(NSFont::systemFontSize()),
        ));
        rows.addArrangedSubview(&title);
        rows.addArrangedSubview(value);
        fill_width(value, &rows);
        rows.setCustomSpacing_afterView(14.0, value);
    }
    page
}

impl ScenesSurface {
    pub fn new(mtm: MainThreadMarker, send: impl Fn(Command) + 'static) -> Self {
        let root = RootView::new(mtm);

        let screens = NSSegmentedControl::new(mtm);
        screens.setSegmentCount(Screen::ALL.len() as NSInteger);
        screens.setTrackingMode(NSSegmentSwitchTracking::SelectOne);
        screens.setAccessibilityLabel(Some(&ns("화면")));
        for (index, screen) in Screen::ALL.into_iter().enumerate() {
            let segment = index as NSInteger;
            screens.setLabel_forSegment(&ns(screen.title()), segment);
            screens.setWidth_forSegment(84.0, segment);
            screens.setToolTip_forSegment(Some(&ns(&format!("⌘{}", index + 1))), segment);
        }

        let (draft_scroll, draft) = text_area("초안", mtm);
        draft.setAllowsUndo(true);
        let draft_count = label("", mtm);
        let (preview_scroll, preview) = text_area("초안 미리보기", mtm);
        preview.setEditable(false);
        let preview_count = label("", mtm);
        let preview_empty = note("홈에서 작성한 내용이 여기에 표시됩니다.", mtm);
        let dictation_status = note("", mtm);
        let home = text_page("초안", &draft_scroll, &draft_count, mtm);
        let detail = text_page("초안 미리보기", &preview_scroll, &preview_count, mtm);
        add(&detail, &[&preview_empty]);
        activate(&[
            preview_empty
                .topAnchor()
                .constraintEqualToAnchor_constant(&preview_scroll.topAnchor(), 10.0),
            preview_empty
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&preview_scroll.leadingAnchor(), 10.0),
            preview_empty
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&preview_scroll.trailingAnchor(), -10.0),
        ]);
        let pages = [home, detail, settings_page(&dictation_status, mtm)];

        let separator = NSBox::new(mtm);
        separator.setBoxType(NSBoxType::Separator);

        let command = NSTextField::new(mtm);
        command.setPlaceholderString(Some(&ns("예: 앱 설정을 열어 줘")));
        command.setAccessibilityLabel(Some(&ns("화면 이동 명령")));
        if let Some(cell) = command.cell() {
            cell.setSendsActionOnEndEditing(false);
            cell.setScrollable(true);
        }
        let submit = NSButton::new(mtm);
        submit.setTitle(&ns("이동"));
        submit.setBezelStyle(NSBezelStyle::Push);
        submit.setEnabled(false);
        let row = NSView::new(mtm);
        add(&row, &[&command, &submit]);
        activate(&[
            command
                .leadingAnchor()
                .constraintEqualToAnchor(&row.leadingAnchor()),
            command
                .topAnchor()
                .constraintEqualToAnchor(&row.topAnchor()),
            command
                .bottomAnchor()
                .constraintEqualToAnchor(&row.bottomAnchor()),
            submit
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&command.trailingAnchor(), 8.0),
            submit
                .trailingAnchor()
                .constraintEqualToAnchor(&row.trailingAnchor()),
            submit
                .centerYAnchor()
                .constraintEqualToAnchor(&command.centerYAnchor()),
            submit.widthAnchor().constraintEqualToConstant(64.0),
        ]);
        let last_dictation = note("", mtm);
        last_dictation.setSelectable(true);
        let status = note("", mtm);
        let footer = NSStackView::new(mtm);
        footer.setOrientation(NSUserInterfaceLayoutOrientation::Vertical);
        footer.setAlignment(NSLayoutAttribute::Leading);
        footer.setSpacing(8.0);
        let command_title = label("화면 이동 명령", mtm);
        let footer_rows: [&NSView; 4] = [&command_title, &row, &last_dictation, &status];
        for view in footer_rows {
            footer.addArrangedSubview(view);
            fill_width(view, &footer);
        }

        add(&root, &[&screens, &separator, &footer]);
        let below_screens = screens.bottomAnchor();
        for page in &pages {
            page.setHidden(true);
            add(&root, &[page]);
            activate(&[
                page.topAnchor()
                    .constraintEqualToAnchor_constant(&below_screens, 16.0),
                page.bottomAnchor()
                    .constraintEqualToAnchor_constant(&separator.topAnchor(), -14.0),
                page.leadingAnchor()
                    .constraintEqualToAnchor_constant(&root.leadingAnchor(), INSET),
                page.trailingAnchor()
                    .constraintEqualToAnchor_constant(&root.trailingAnchor(), -INSET),
            ]);
        }
        fill_width(&separator, &root);
        activate(&[
            root.widthAnchor()
                .constraintGreaterThanOrEqualToConstant(MIN_WIDTH),
            root.heightAnchor()
                .constraintGreaterThanOrEqualToConstant(MIN_HEIGHT),
            screens
                .topAnchor()
                .constraintEqualToAnchor_constant(&root.topAnchor(), 16.0),
            screens
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&root.leadingAnchor(), INSET),
            footer
                .topAnchor()
                .constraintEqualToAnchor_constant(&separator.bottomAnchor(), 14.0),
            footer
                .leadingAnchor()
                .constraintEqualToAnchor_constant(&root.leadingAnchor(), INSET),
            footer
                .trailingAnchor()
                .constraintEqualToAnchor_constant(&root.trailingAnchor(), -INSET),
            footer
                .bottomAnchor()
                .constraintEqualToAnchor_constant(&root.bottomAnchor(), -16.0),
        ]);

        let shared = Rc::new(Shared {
            send: Box::new(send),
            root,
            screens,
            pages,
            draft,
            draft_count,
            preview,
            preview_empty,
            preview_count,
            dictation_status,
            command,
            submit,
            last_dictation,
            status,
            shown: Cell::new(None),
            resolving: Cell::new(false),
            composing: Cell::new(false),
        });
        let controls = Controls::new(mtm, Rc::downgrade(&shared));
        let _ = shared.root.ivars().set(Rc::downgrade(&shared));
        shared
            .draft
            .setDelegate(Some(ProtocolObject::from_ref(&*controls)));
        // SAFETY: `controls` implements both selectors and outlives the views' use of it;
        // `ScenesSurface::drop` clears the targets.
        unsafe {
            shared
                .command
                .setDelegate(Some(ProtocolObject::from_ref(&*controls)));
            shared.screens.setTarget(Some(&controls));
            shared.screens.setAction(Some(sel!(selectScreen:)));
            shared.command.setTarget(Some(&controls));
            shared.command.setAction(Some(sel!(submitCommand:)));
            shared.submit.setTarget(Some(&controls));
            shared.submit.setAction(Some(sel!(submitCommand:)));
        }
        Self {
            shared,
            _controls: controls,
        }
    }

    pub fn view(&self) -> &NSView {
        &self.shared.root
    }

    /// 화면에 있는 초안. 세션을 끝낼 때 아직 전달되지 않은 입력까지 저장하는 데 쓴다.
    pub fn draft(&self) -> String {
        self.shared.draft.string().to_string()
    }

    pub fn render(&self, state: &ScenesViewState, error: Option<&str>) {
        self.shared.render(state, error);
    }
}

impl Drop for ScenesSurface {
    fn drop(&mut self) {
        let shared = &self.shared;
        shared.draft.setDelegate(None);
        // SAFETY: Clearing targets and delegates is always valid.
        unsafe {
            shared.command.setDelegate(None);
            shared.screens.setTarget(None);
            shared.command.setTarget(None);
            shared.submit.setTarget(None);
        }
    }
}

impl Shared {
    fn send(&self, action: ActionId, payload: Payload) {
        (self.send)(Command { action, payload });
    }

    /// 현재 포커스를 가진 편집기. 한 줄 입력란은 공용 필드 편집기(`NSTextView`)를 쓴다.
    fn focused_editor(&self) -> Option<Retained<NSTextView>> {
        let responder = self.root.window()?.firstResponder()?;
        let editor = responder.downcast::<NSTextView>().ok()?;
        editor.isDescendantOf(&self.root).then_some(editor)
    }

    fn has_marked_text(&self) -> bool {
        self.focused_editor()
            .is_some_and(|editor| editor.hasMarkedText())
    }

    fn sync_composing(&self) {
        let composing = self.has_marked_text();
        if self.composing.replace(composing) != composing {
            self.send(
                actions::SET_COMPOSING,
                Payload::Choice(if composing { "true" } else { "false" }),
            );
        }
    }

    fn sync_draft(&self) {
        // 확정한 글자를 먼저 반영한 뒤 조합 종료를 알린다.
        let draft = self.draft.string().to_string();
        self.send(actions::SET_DRAFT, Payload::Text(draft));
        self.sync_composing();
    }

    fn navigate(&self, index: usize) {
        self.send(actions::NAVIGATE, Payload::Choice(Screen::IDS[index]));
    }

    fn update_submit(&self) {
        let empty = self.command.stringValue().to_string().trim().is_empty();
        self.submit.setEnabled(!self.resolving.get() && !empty);
    }

    fn submit_command(&self) {
        if self.resolving.get() || self.has_marked_text() {
            return;
        }
        let text = self.command.stringValue().to_string();
        if !text.trim().is_empty() {
            self.send(actions::RESOLVE, Payload::Text(text));
        }
    }

    fn render(&self, state: &ScenesViewState, error: Option<&str>) {
        let previous = self.shown.replace(Some(state.screen));
        if previous.is_none() {
            // 초안은 편집기가 원본이다. 처음 한 번만 채워 입력 중인 글을 덮어쓰지 않는다.
            self.draft.setString(&ns(&state.draft));
        } else if previous != Some(state.screen) && self.focused_editor().is_some() {
            // 숨은 편집기에 포커스를 남기지 않는다. 다음 Tab은 새 화면의 컨트롤로 간다.
            if let Some(window) = self.root.window() {
                window.makeFirstResponder(Some(&self.root));
            }
        }
        for (index, screen) in Screen::ALL.into_iter().enumerate() {
            let selected = screen == state.screen;
            self.pages[index].setHidden(!selected);
            if selected {
                self.screens.setSelectedSegment(index as NSInteger);
            }
        }

        if self.preview.string().to_string() != state.draft {
            self.preview.setString(&ns(&state.draft));
        }
        self.preview_empty.setHidden(!state.draft.is_empty());
        let size = NSFont::systemFontSize() + if state.large_text { 6.0 } else { 0.0 };
        for text in [&self.draft, &self.preview] {
            if text.font().is_none_or(|font| font.pointSize() != size) {
                text.setFont(Some(&NSFont::systemFontOfSize(size)));
            }
        }
        let count = ns(&format!("{}자", state.draft.chars().count()));
        for field in [&self.draft_count, &self.preview_count] {
            field.setStringValue(&count);
            field.setHidden(!state.show_character_count);
        }

        self.dictation_status
            .setStringValue(&ns(&state.dictation_status));
        set_note(
            &self.last_dictation,
            state
                .last_dictation
                .as_ref()
                .map(|text| format!("최근 받아쓰기 입력 · {text}"))
                .as_deref(),
        );
        let status = error.or((!state.status.is_empty()).then_some(&state.status));
        set_note(&self.status, status);
        self.resolving.set(state.resolving);
        self.update_submit();
    }
}

fn set_note(field: &NSTextField, text: Option<&str>) {
    field.setStringValue(&ns(text.unwrap_or_default()));
    field.setHidden(text.is_none());
}

// 클래스 이름을 고정하지 않는다. 보드는 업데이트 뒤에도 이전 dylib을 메모리에 두므로 버전이 들어가는
// 기본 이름을 써야 새 버전의 클래스를 등록할 수 있다.
define_class!(
    /// 창 단축키를 받고, 화면을 옮긴 뒤 포커스를 잠시 맡는 루트 뷰.
    // SAFETY: NSView has no extra subclassing requirements and RootView does not implement Drop.
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[ivars = OnceCell<Weak<Shared>>]
    struct RootView;

    // SAFETY: NSObjectProtocol has no safety requirements.
    unsafe impl NSObjectProtocol for RootView {}

    impl RootView {
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        /// Tab 순서에는 들어가지 않는다.
        #[unsafe(method(canBecomeKeyView))]
        fn can_become_key_view(&self) -> bool {
            false
        }

        #[unsafe(method(viewDidMoveToWindow))]
        fn view_did_move_to_window(&self) {
            unsafe { msg_send![super(self), viewDidMoveToWindow] }
            if self.window().is_some()
                && let Some(shared) = self.ivars().get().and_then(Weak::upgrade)
            {
                shared.send(actions::RELOAD_SETTINGS, Payload::Empty);
            }
        }

        #[unsafe(method(performKeyEquivalent:))]
        fn perform_key_equivalent(&self, event: &NSEvent) -> bool {
            self.shortcut(event)
                || unsafe { msg_send![super(self), performKeyEquivalent: event] }
        }
    }
);

impl RootView {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(OnceCell::new());
        unsafe { msg_send![super(this), init] }
    }

    /// 정확한 ⌘1·⌘2·⌘3만 처리한다. 한글 조합 중에는 소비하지도 기억하지도 않는다.
    fn shortcut(&self, event: &NSEvent) -> bool {
        let modifiers = event.modifierFlags()
            & (NSEventModifierFlags::Command
                | NSEventModifierFlags::Control
                | NSEventModifierFlags::Option
                | NSEventModifierFlags::Shift);
        if modifiers != NSEventModifierFlags::Command {
            return false;
        }
        let Some(key) = event.charactersIgnoringModifiers() else {
            return false;
        };
        let Some(index) = ["1", "2", "3"]
            .iter()
            .position(|known| *known == key.to_string())
        else {
            return false;
        };
        let Some(shared) = self.ivars().get().and_then(Weak::upgrade) else {
            return false;
        };
        if shared.has_marked_text() {
            return false;
        }
        if !event.isARepeat() {
            shared.navigate(index);
        }
        true
    }
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements and Controls does not implement Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Weak<Shared>]
    struct Controls;

    // SAFETY: NSObjectProtocol has no safety requirements.
    unsafe impl NSObjectProtocol for Controls {}

    // SAFETY: Signatures match the protocol.
    unsafe impl NSTextDelegate for Controls {
        #[unsafe(method(textDidChange:))]
        fn text_did_change(&self, _notification: &NSNotification) {
            if let Some(shared) = self.ivars().upgrade() {
                shared.sync_draft();
            }
        }

        #[unsafe(method(textDidEndEditing:))]
        fn text_did_end_editing(&self, _notification: &NSNotification) {
            if let Some(shared) = self.ivars().upgrade() {
                shared.sync_draft();
            }
        }
    }

    // SAFETY: Signatures match the protocol.
    unsafe impl NSTextViewDelegate for Controls {
        #[unsafe(method(textViewDidChangeSelection:))]
        fn selection_did_change(&self, _notification: &NSNotification) {
            if let Some(shared) = self.ivars().upgrade() {
                shared.sync_composing();
            }
        }
    }

    // SAFETY: Signatures match the protocol.
    unsafe impl NSControlTextEditingDelegate for Controls {
        #[unsafe(method(controlTextDidChange:))]
        fn control_text_did_change(&self, _notification: &NSNotification) {
            if let Some(shared) = self.ivars().upgrade() {
                shared.sync_composing();
                if !shared.has_marked_text() {
                    let text = shared.command.stringValue().to_string();
                    if let Some((end, _)) = text.char_indices().nth(MAX_COMMAND_CHARS) {
                        shared.command.setStringValue(&ns(&text[..end]));
                    }
                }
                shared.update_submit();
            }
        }

        #[unsafe(method(controlTextDidEndEditing:))]
        fn control_text_did_end_editing(&self, _notification: &NSNotification) {
            if let Some(shared) = self.ivars().upgrade() {
                shared.sync_composing();
            }
        }
    }

    // SAFETY: NSTextFieldDelegate has no required methods.
    unsafe impl NSTextFieldDelegate for Controls {}

    impl Controls {
        #[unsafe(method(selectScreen:))]
        fn select_screen(&self, _sender: &NSSegmentedControl) {
            let Some(shared) = self.ivars().upgrade() else {
                return;
            };
            let index = shared.screens.selectedSegment();
            let Some(screen) = usize::try_from(index).ok().and_then(|i| Screen::ALL.get(i)) else {
                return;
            };
            // 조합 중인 글자를 확정한 뒤 이동한다.
            if shared.shown.get() != Some(*screen)
                && shared.has_marked_text()
                && let Some(window) = shared.root.window()
            {
                window.makeFirstResponder(Some(&shared.root));
            }
            shared.navigate(index as usize);
        }

        #[unsafe(method(submitCommand:))]
        fn submit_command(&self, _sender: &NSObject) {
            if let Some(shared) = self.ivars().upgrade() {
                shared.submit_command();
            }
        }
    }
);

impl Controls {
    fn new(mtm: MainThreadMarker, shared: Weak<Shared>) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(shared);
        unsafe { msg_send![super(this), init] }
    }
}
