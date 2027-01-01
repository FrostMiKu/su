mod autocomplete;
mod backlinks;
mod block_boundaries;
mod block_click;
mod code_blocks;
mod date_commands;
mod graph;
mod headings;
mod highlighting;
mod journal;
mod markdown_blocks;
mod mirui_native;
mod rework;
mod selection;
mod sidebar_and_settings;
mod slash_commands;
mod split_and_save;
mod surface;
mod toolbar;
mod typography;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use mirui::app::plugins::{KeyboardFocusPlugin, KeymapTriggered};
use mirui::input::event::contract::Event;
use mirui::input::event::input::{KeyModifiers, PointerButton, PointerKind, TextCommitted};
use mirui::prelude::*;
use mirui::surface::InputEvent;
use mirui::surface::framebuf::FramebufSurface;
use mirui::ui::widgets::{Button, Text};
use mirui::ui::widgets::navigation::NavigationPath;
use su_core::model::{Block, CoreCmd, Page, PageViewData, SuggestItem, SuggestMode, now_millis};
use su_core::storage::SuStorage;
use su_core::worker::SuWorkerHandle;

use crate::bridge::{
    CoreBus, CoreBusHandle, WorkerResource, WorkspacePaths, accept_suggest_candidate, bridge_tick,
    navigate_back, navigate_home, on_keymap, open_page,
};
use crate::fonts::build_font_manager;
use crate::models::{
    ActiveEditor, ActiveEditorHandle, AppState, AppStateHandle, EditorSuggestion, EditorSuggestionHandle,
    NAV_PATH_CAPACITY, Route, UiPrefs, UiPrefsHandle,
};
use crate::theme::{register_themes, theme_id_for_dark_mode};
use crate::views::app_shell;
use crate::views::rich_text::sync_rich_paragraph_heights;
use crate::widgets::block_editor::PageEditor;

const TEST_W: usize = 1600;
const TEST_H: usize = 1120;

type TestCommandProxy = (
    crossbeam_channel::Sender<CoreCmd>,
    Rc<RefCell<Option<crossbeam_channel::Sender<CoreCmd>>>>,
);
type TestFlushFn = Box<dyn FnMut(&[u8], PhysicalRect)>;

pub(super) fn mouse_click<B: Surface, F: RendererFactory<B>>(
    app: &mut App<B, F>,
    x: Fixed,
    y: Fixed,
) {
    app.send_input(InputEvent::PointerDown {
        x,
        y,
        button: PointerButton::Primary,
        kind: PointerKind::Mouse,
        id: 0,
    });
    app.try_step().expect("pointer down");
    app.send_input(InputEvent::PointerUp {
        x,
        y,
        button: PointerButton::Primary,
        kind: PointerKind::Mouse,
        id: 0,
    });
    app.try_step().expect("pointer up");
}

pub(super) struct HeadlessHarness {
    pub(super) app: App<surface::TestSurface>,
    pub(super) fb: Rc<RefCell<Vec<u8>>>,
    pub(super) bus: CoreBusHandle,
    pub(super) state: AppStateHandle,
    pub(super) editor: ActiveEditorHandle,
    pub(super) suggest: EditorSuggestionHandle,
    pub(super) prefs: UiPrefsHandle,
    pub(super) nav: <NavigationPath<Route> as mirui::core::model::BindType>::Shared,
    pub(super) tmp_dir: PathBuf,
    pub(super) db_path: PathBuf,
}

impl HeadlessHarness {
    pub(super) fn new(seed_demo: bool) -> Self {
        Self::build(seed_demo, None, TEST_W)
    }

    pub(super) fn new_with_cmd_proxy(
        seed_demo: bool,
    ) -> (
        Self,
        crossbeam_channel::Receiver<CoreCmd>,
        crossbeam_channel::Sender<CoreCmd>,
    ) {
        let (ui_cmd_tx, ui_cmd_rx) = crossbeam_channel::unbounded::<CoreCmd>();
        let worker_tx_slot = Rc::new(RefCell::new(None));
        let h = Self::build(seed_demo, Some((ui_cmd_tx, worker_tx_slot.clone())), TEST_W);
        let worker_tx = worker_tx_slot
            .borrow_mut()
            .take()
            .expect("worker_tx captured");
        (h, ui_cmd_rx, worker_tx)
    }

    fn build(seed_demo: bool, proxy: Option<TestCommandProxy>, width: usize) -> Self {
        static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let tmp_dir = std::env::temp_dir().join(format!(
            "su_echo_regression_{}_{}_{}",
            std::process::id(),
            now_millis(),
            seq
        ));
        let _ = std::fs::create_dir_all(&tmp_dir);
        let db_path = tmp_dir.join("su_test.db");
        let paths = WorkspacePaths {
            data_dir: tmp_dir.clone(),
            export_dir: tmp_dir.join("exports"),
        };

        let worker = SuWorkerHandle::spawn(db_path.clone());
        let worker_tx = worker.cmd_tx.clone();
        if seed_demo {
            let _ = worker_tx.send(CoreCmd::SeedDemoData);
        }
        let bus_tx = match proxy {
            Some((ui_tx, slot)) => {
                *slot.borrow_mut() = Some(worker_tx);
                ui_tx
            }
            None => worker_tx,
        };

        let fb = Rc::new(RefCell::new(vec![0u8; width * TEST_H * 4]));
        let fb_write = fb.clone();
        let surface = FramebufSurface::builder(
            width as u16,
            TEST_H as u16,
            Box::new(move |bytes: &[u8], area: PhysicalRect| {
                let mut dst = fb_write.borrow_mut();
                let w = area.width() as usize;
                let h = area.height() as usize;
                let x0 = area.x() as usize;
                let y0 = area.y() as usize;
                for row in 0..h {
                    let src_off = row * w * 4;
                    let dst_off = ((y0 + row) * width + x0) * 4;
                    if src_off + w * 4 <= bytes.len() && dst_off + w * 4 <= dst.len() {
                        dst[dst_off..dst_off + w * 4]
                            .copy_from_slice(&bytes[src_off..src_off + w * 4]);
                    }
                }
            }) as TestFlushFn,
        )
        .scale(Fixed::from_int(2))
        .format(mirui::render::texture::ColorFormat::RGBA8888)
        .build();

        let surface = surface::TestSurface {
            pixels: surface,
            text_input: None,
            clipboard: None,
            clipboard_available: true,
            chrome_insets: WindowChromeInsets::ZERO,
            window_host: Some(mirui::surface::WindowControlHost::new(WindowState {
                focused: true,
                chrome: WindowChrome::integrated_height(crate::window::TOOLBAR_HEIGHT as u16),
                chrome_insets: WindowChromeInsets::ZERO,
                available: true,
                ..WindowState::default()
            })),
            system_scheme: None,
            window_theme: None,
        };
        let mut app = App::builder(surface)
            .config(AppConfig::default().offscreen_pool_budget(16 * 1024 * 1024))
            .fonts(build_font_manager())
            .build();
        crate::register_widgets(&mut app);
        app.add_plugin(
            KeyboardFocusPlugin::new().with_arrows(mirui::app::plugins::ArrowFocus::Fallback),
        );
        app.add_plugin(crate::build_keymap_plugin());
        app.add_resource(WorkerResource { handle: worker });
        app.add_resource(crate::bridge::AppliedFonts::default());

        let bus = app.add_model(CoreBus::new(bus_tx, paths)).finish();
        let prefs = app.add_model(UiPrefs::default()).finish();
        register_themes(&mut app);
        let _ = app.set_theme(theme_id_for_dark_mode(false));
        let state = app.add_model(AppState::default()).finish();
        let editor = app.add_model(ActiveEditor::default()).finish();
        let suggest = app.add_model(EditorSuggestion::default()).finish();
        let nav = app
            .add_model(NavigationPath::<Route>::with_capacity(NAV_PATH_CAPACITY))
            .finish();

        app.add_system(bridge_tick::system(
            bus.clone(),
            state.clone(),
            editor.clone(),
            suggest.clone(),
            prefs.clone(),
            nav.clone(),
        ));
        app.add_system(sync_rich_paragraph_heights::system());
        app.on_event(
            KeymapTriggered::EVENT,
            on_keymap::callback(
                bus.clone(),
                editor.clone(),
                suggest.clone(),
                prefs.clone(),
                nav.clone(),
            ),
        );
        crate::register_lifecycle(&mut app, &bus, &state, &editor, &suggest);

        let chrome = app
            .world
            .resource::<WindowChromeInsetsSignal>()
            .cloned()
            .unwrap_or_default();
        let root = app.spawn_root().id();
        app.compose(
            root,
            app_shell(
                bus.clone(),
                state.clone(),
                editor.clone(),
                suggest.clone(),
                prefs.clone(),
                nav.clone(),
                chrome,
            ),
        );

        Self {
            app,
            fb,
            bus,
            state,
            editor,
            suggest,
            prefs,
            nav,
            tmp_dir,
            db_path,
        }
    }

    fn today_source(&self) -> String {
        su_core::parser::page_source(&self.state.journal_days()[0].blocks)
    }

    fn editing(source: &str, at: usize) -> Self {
        let mut h = Self::new(false);
        let page = su_core::model::today_page_name();
        h.create_block(&page, source);
        assert!(
            h.wait_until(Duration::from_secs(5), |h| h.state.has_journal_content())
        );
        h.focus_page(&page, at);
        h
    }

    fn queue_key(&mut self, key: PhysicalKey, mods: KeyModifiers) {
        self.app.send_input(InputEvent::Key {
            code: match key {
                PhysicalKey::Enter | PhysicalKey::NumpadEnter => mirui::input::event::input::KEY_RETURN,
                PhysicalKey::ArrowLeft => mirui::input::event::input::KEY_LEFT,
                PhysicalKey::ArrowRight => mirui::input::event::input::KEY_RIGHT,
                _ => 0,
            },
            physical: Some(key),
            pressed: true,
            modifiers: Some(mods),
            repeat: Some(false),
        });
    }

    fn key(&mut self, key: PhysicalKey, mods: KeyModifiers) {
        self.queue_key(key, mods);
        self.app.try_step().unwrap();
    }

    // A desktop key press can deliver both events in a single batch.
    fn key_with_text(&mut self, key: PhysicalKey, mods: KeyModifiers, text: &'static str) {
        let session = self.app.backend.text_input.expect("focused text input");
        self.queue_key(key, mods);
        self.app.send_input(session.commit(text));
        self.app.try_step().unwrap();
    }

    fn type_text(&mut self, text: &'static str) {
        self.app.send_input(TextCommitted::new(text).into());
        self.app.try_step().unwrap();
    }

    fn begin_drag(&mut self, from: Point, to: Point) {
        let kind = PointerKind::Mouse;
        let button = PointerButton::Primary;
        for event in [
            InputEvent::PointerDown {
                kind,
                id: 0,
                button,
                x: from.x,
                y: from.y,
            },
            InputEvent::PointerMove {
                kind,
                id: 0,
                x: (from.x + to.x) / 2,
                y: (from.y + to.y) / 2,
            },
            InputEvent::PointerMove {
                kind,
                id: 0,
                x: to.x,
                y: to.y,
            },
        ] {
            self.app.send_input(event);
            self.app.try_step().unwrap();
        }
    }

    fn drag(&mut self, from: Point, to: Point) {
        self.begin_drag(from, to);
        self.app.send_input(InputEvent::PointerUp {
            kind: PointerKind::Mouse,
            id: 0,
            button: PointerButton::Primary,
            x: to.x,
            y: to.y,
        });
        self.app.try_step().unwrap();
    }

    #[track_caller]
    fn continuation_point(&mut self, node: Entity) -> Point {
        self.app.render().unwrap();
        let layout = self
            .app
            .world
            .get::<PageEditor>(node)
            .unwrap()
            .layout
            .borrow();
        let last = layout.rows.last().unwrap();
        assert_eq!(last.cells[0].layout.visible_text, "继续写作…");
        let point = Point::new(
            layout.origin.x + Fixed::from_int(24),
            layout.origin.y + last.y + last.height / 2,
        );
        assert_eq!(self.app.hit_test(point.x, point.y), Some(node));
        point
    }

    fn focus_page(&mut self, page: &str, at: usize) -> Entity {
        for _ in 0..3 {
            self.app.try_step().unwrap();
        }
        self.app.render().unwrap();
        let nodes: Vec<_> = self
            .app
            .world
            .query::<PageEditor>()
            .iter()
            .filter(|(_, e)| e.session.borrow().key.page == page)
            .map(|(node, _)| node)
            .collect();
        let node = nodes
            .into_iter()
            .rev()
            .find(|&node| mirui::input::event::focus::focus_entity(&mut self.app.world, node))
            .expect("visible editor");
        self.app.try_step().unwrap();
        let doc = self.editor.active().expect("active session");
        doc.borrow_mut()
            .select(mirui::ui::widgets::EditorCursor::caret(at));
        self.app.try_step().unwrap();
        node
    }

    fn create_block(&self, page: &str, content: &str) {
        self.bus.send(CoreCmd::CreateBlock {
            page_name: page.to_owned(),
            after_block_id: None,
            content: content.to_owned(),
            focus_after_create: false,
        });
    }

    fn open_detail(&mut self, name: &str) {
        open_page(
            &self.bus,
            &self.nav,
            &self.editor,
            &self.suggest,
            name.to_owned(),
        );
        assert!(self.wait_until(Duration::from_secs(3), |h| {
            h.state.active_page().is_some_and(|p| p.page.name == name)
        }));
        self.app.advance_ms(1000); // Finish the navigation slide.
    }

    pub(super) fn wait_until(
        &mut self,
        timeout: Duration,
        mut pred: impl FnMut(&mut Self) -> bool,
    ) -> bool {
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            let _ = self.app.try_step();
            if pred(self) {
                return true;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        pred(self)
    }
}

fn snapshot(h: &mut HeadlessHarness, name: &str) {
    if let Ok(dir) = std::env::var("SU_GRAPH_SNAPSHOTS") {
        h.app.render().unwrap();
        std::fs::write(
            std::path::Path::new(&dir).join(format!("{name}.rgba")),
            &*h.fb.borrow(),
        )
        .unwrap();
    }
}

fn toolbar_rect(h: &HeadlessHarness, name: &str) -> Rect {
    h.app
        .world
        .query::<Tooltip>()
        .iter()
        .filter(|(_, tooltip)| crate::window::tooltip_matches(tooltip, name))
        .filter(|(entity, _)| !mirui::ui::branch::is_hidden_in_tree(&h.app.world, *entity))
        .filter_map(|(entity, _)| h.app.rect_of(entity))
        .find(|r| r.w > Fixed::ZERO && r.h > Fixed::ZERO && r.x >= Fixed::ZERO)
        .unwrap_or_else(|| panic!("missing toolbar action {name}"))
}

fn click_label(h: &mut HeadlessHarness, name: &str) {
    let r = text_rect(h, name);
    mouse_click(&mut h.app, r.x + r.w / 2, r.y + r.h / 2);
}

fn click_tool(h: &mut HeadlessHarness, name: &str) {
    let r = toolbar_rect(h, name);
    mouse_click(&mut h.app, r.x + r.w / 2, r.y + r.h / 2);
}

fn text_rects(h: &HeadlessHarness, value: &str) -> Vec<Rect> {
    let mut rects: Vec<_> = h.app.world.query::<Text>().iter()
        .filter(|(_, text)| text.resolve(None).as_ref() == value)
        .filter(|(entity, _)| !mirui::ui::branch::is_hidden_in_tree(&h.app.world, *entity))
        .filter_map(|(entity, _)| h.app.rect_of(entity))
        .filter(|r| r.w > Fixed::ZERO && r.h > Fixed::ZERO)
        .collect();
    rects.sort_by_key(|r| r.y);
    rects
}

fn text_rect(h: &HeadlessHarness, value: &str) -> Rect {
    text_rects(h, value).into_iter().next().unwrap_or_else(|| panic!("missing {value}"))
}

fn make_page_view(name: &str, aliases: Vec<&str>) -> PageViewData {
    PageViewData {
        page: Page {
            id: 1,
            name: name.to_string(),
            journal_day: None,
            is_explicit: true,
            pinned: false,
            created_at: 1,
            updated_at: 1,
            aliases: aliases.into_iter().map(str::to_string).collect(),
            has_content: true,
            backlink_count: 0,
        },
        blocks: vec![Block {
            id: 101,
            page_id: 1,
            page_name: name.to_string(),
            page_journal_day: None,
            content: format!("正文属于 {name}"),
            created_at: 1,
            updated_at: 1,
        }],
        backlinks: Vec::new(),
        retained_blocks: Vec::new(),
        backlink_order: Vec::new(),
        child_pages: Vec::new(),
        descendant_count: 0,
        heatmap: Vec::new(),
        shadowed_aliases: Vec::new(),
    }
}

#[test]
fn quit_flushes_unsaved_editor_draft_before_worker_shutdown() {
    let mut h = HeadlessHarness::new(true);
    assert!(
        h.wait_until(Duration::from_secs(5), |h| h.state.has_journal_content())
    );

    let target_block = h.state.journal_days()[0].blocks[0].clone();
    h.focus_page(&target_block.page_name, target_block.content.len());
    h.app.try_step().expect("mount editor");
    h.app.try_step().expect("focus editor");

    // Commit text and immediately send Quit without waiting for the 400ms debounce timer
    let suffix = " · 退出前瞬间补写";
    h.app.send_input(TextCommitted::new(suffix).into());
    h.app.send_input(mirui::surface::InputEvent::Quit);
    let _ = h.app.try_step();

    let db_path = h.db_path.clone();
    let tmp_dir = h.tmp_dir.clone();
    // Dropping harness drops App -> WorkerResource -> SuWorkerHandle (sends Shutdown & joins)
    drop(h);

    let storage = SuStorage::open(&db_path).expect("reopen test db");
    let view = storage
        .load_page_view(&target_block.page_name)
        .expect("reload page from sqlite");
    let saved = view
        .blocks
        .iter()
        .find(|b| b.id == target_block.id)
        .expect("edited block exists");
    assert!(
        saved.content.ends_with(suffix),
        "text typed immediately before Quit must be flushed to SQLite, got: {}",
        saved.content
    );
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn apply_page_loaded_ignores_mismatched_and_stale_routes() {
    let mut state = AppState::default();

    // When route expects "老王", a late "跑步" payload is ignored
    state.apply_page_loaded(make_page_view("跑步", vec![]), Some("老王"));
    assert!(state.active_page.is_none());

    // Matching canonical page name is accepted
    state.apply_page_loaded(make_page_view("老王", vec!["王哥"]), Some("老王"));
    assert_eq!(
        state.active_page.as_ref().map(|p| p.page.name.as_str()),
        Some("老王")
    );

    // When route returns to Journal root (expected = None), late PageLoaded is ignored
    state.clear_active_page();
    state.apply_page_loaded(make_page_view("跑步", vec![]), None);
    assert!(state.active_page.is_none());

    // Alias target ("王哥") matches canonical page "老王" carrying alias "王哥"
    state.apply_page_loaded(make_page_view("老王", vec!["王哥"]), Some("王哥"));
    assert_eq!(
        state.active_page.as_ref().map(|p| p.page.name.as_str()),
        Some("老王")
    );
}

#[test]
fn navigation_back_and_home_reload_expected_page_without_mixup() {
    let mut h = HeadlessHarness::new(true);
    assert!(
        h.wait_until(Duration::from_secs(5), |h| h.state.has_journal_content())
    );

    // Open TODO -> verify loaded
    open_page(&h.bus, &h.nav, &h.editor, &h.suggest, "TODO".to_string());
    assert!(h.wait_until(Duration::from_secs(3), |h| {
        h.state.active_page().is_some_and(|p| p.page.name == "TODO")
    }));

    // Enter 阅读清单 from TODO -> verify loaded
    open_page(
        &h.bus,
        &h.nav,
        &h.editor,
        &h.suggest,
        "阅读清单".to_string(),
    );
    assert!(h.wait_until(Duration::from_secs(3), |h| {
        h.state
            .active_page()
            .is_some_and(|p| p.page.name == "阅读清单")
    }));

    // Navigate back -> route becomes TODO, stale 阅读清单 body is cleared immediately, then TODO loads
    navigate_back(&h.bus, &h.state, &h.nav, &h.editor, &h.suggest, &h.prefs);
    assert_eq!(h.nav.top(), Some(Route::Page("TODO".to_string())));
    assert!(
        h.state.active_page().is_none_or(|p| p.page.name == "TODO"),
        "going back to TODO must never keep 阅读清单 as active_page"
    );
    assert!(h.wait_until(Duration::from_secs(3), |h| {
        h.state.active_page().is_some_and(|p| p.page.name == "TODO")
    }));

    // Return home -> nav empty, active_page cleared, journal stream available
    navigate_home(&h.bus, &h.state, &h.nav, &h.editor, &h.suggest, &h.prefs);
    assert!(h.nav.is_empty());
    assert!(h.state.active_page().is_none());
    assert!(h.wait_until(Duration::from_secs(3), |h| {
        !h.state.journal_days().is_empty()
    }));

    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn navigation_path_supports_fifty_plus_nested_levels() {
    let mut nav = NavigationPath::<Route>::with_capacity(NAV_PATH_CAPACITY);
    for depth in 0..60 {
        nav.push(Route::Page(format!("层级-{depth}")))
            .expect("pushing up to 60 levels must succeed");
    }
    assert_eq!(nav.len(), 60);
    assert_eq!(nav.top(), Some(Route::Page("层级-59".to_string())));

    for _ in 0..60 {
        nav.pop().expect("popping nested level succeeds");
    }
    assert!(nav.is_empty());
}

#[test]
fn sidebar_all_pages_accepts_2300_pages_without_dropping_items() {
    let h = HeadlessHarness::new(false);
    let pages: Vec<Page> = (0..2300)
        .map(|i| Page {
            id: i as i64 + 1,
            name: format!("page-{i}"),
            journal_day: None,
            is_explicit: true,
            pinned: false,
            created_at: i as i64,
            updated_at: i as i64,
            aliases: Vec::new(),
            has_content: true,
            backlink_count: 0,
        })
        .collect();

    h.state.apply_sidebar_data(
        20261229,
        Vec::new(),
        pages,
        Vec::new(),
        Vec::new(),
    );

    assert_eq!(h.state.all_pages_len(), 2300);
    assert_eq!(h.state.directory_pages().len(), 2300);
    let last = h
        .state
        .directory_pages()
        .get(2299)
        .expect("2300th page must be present");
    assert_eq!(last.page_name(), "page-2299");

    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn accepting_completion_moves_live_caret_to_end_of_inserted_link() {
    let mut h = HeadlessHarness::new(true);
    assert!(
        h.wait_until(Duration::from_secs(5), |h| h.state.has_journal_content())
    );

    let blk = h.state.journal_days()[0].blocks[0].clone();
    h.focus_page(&blk.page_name, 0);
    let doc = h.editor.active().unwrap();
    let len = doc.borrow().buffer.len();
    doc.borrow_mut().edit(0..len, "", 0);
    h.app.try_step().expect("mount editor");
    h.app.try_step().expect("focus editor");

    // Type "[[" then accept "跑步" via suggest popover callback path
    h.app.send_input(TextCommitted::new("[[").into());
    h.app.try_step().expect("commit [[");

    h.suggest
        .begin_query(SuggestMode::WikiLink, 0, 2, String::new());
    let req_id = h.suggest.latest_request_id();
    h.suggest.set_results(
        req_id,
        SuggestMode::WikiLink,
        vec![SuggestItem {
            page_id: 1,
            page_name: "跑步".to_string(),
            matched_alias: None,
            backlink_count: 2,
            pinned: false,
        }],
    );

    let _ = accept_suggest_candidate(&h.editor, &h.suggest, "跑步");
    h.app
        .try_step()
        .expect("sync live editor selection after completion");

    // Typing "吃饭" immediately after completion must append after "[[跑步]]"
    h.app.send_input(TextCommitted::new("吃饭").into());
    h.app.try_step().expect("commit 吃饭 after completion");

    assert_eq!(
        h.editor.edit_draft_text(),
        "[[跑步]]吃饭",
        "typing after accepting [[跑步]] must append after closing brackets"
    );
    assert_eq!(h.editor.cursor_byte(), "[[跑步]]吃饭".len());

    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn suggest_popover_highlight_follows_keyboard_selection_reactively() {
    let mut h = HeadlessHarness::new(true);
    assert!(
        h.wait_until(Duration::from_secs(5), |h| h.state.has_journal_content())
    );

    h.suggest
        .begin_query(SuggestMode::WikiLink, 0, 2, String::new());
    let req_id = h.suggest.latest_request_id();
    h.suggest.set_results(
        req_id,
        SuggestMode::WikiLink,
        vec![
            SuggestItem {
                page_id: 1,
                page_name: "候选项甲".to_string(),
                matched_alias: None,
                backlink_count: 3,
                pinned: false,
            },
            SuggestItem {
                page_id: 2,
                page_name: "候选项乙".to_string(),
                matched_alias: None,
                backlink_count: 2,
                pinned: false,
            },
            SuggestItem {
                page_id: 3,
                page_name: "候选项丙".to_string(),
                matched_alias: None,
                backlink_count: 1,
                pinned: false,
            },
        ],
    );
    h.app.try_step().expect("mount suggest popover");
    h.app.try_step().expect("settle suggest popover");
    h.app.try_step().expect("settle suggest rows");

    let primary: ThemedColor = ColorToken::Primary.into();
    let on_primary: ThemedColor = ColorToken::OnPrimary.into();
    let on_surface: ThemedColor = ColorToken::OnSurface.into();

    let label_color = |world: &mirui::ecs::World, label: &str| -> ThemedColor {
        let (ent, _) = world
            .query::<mirui::ui::widgets::Text>()
            .iter()
            .find(|(_, t)| t.resolve(None).as_ref() == label)
            .unwrap_or_else(|| panic!("candidate label {label:?} not found"));
        let style = world
            .get::<mirui::ui::Style>(ent)
            .expect("candidate label has Style");
        style.text_color.unwrap_or_else(|| {
            panic!("candidate label {label:?} has text_color=None; style={style:?}")
        })
    };
    let primary_row_buttons = |world: &mirui::ecs::World| -> Vec<Entity> {
        world
            .query::<Button>()
            .iter()
            .filter(|(_, btn)| btn.normal_color == primary)
            .filter(|(ent, _)| {
                world.get::<mirui::ui::Style>(*ent).is_some_and(|s| {
                    s.layout.height == Dimension::px(30) && s.border_radius == Fixed::from_int(6)
                })
            })
            .map(|(ent, _)| ent)
            .collect()
    };

    assert_eq!(label_color(&h.app.world, "候选项甲"), on_primary);
    assert_eq!(label_color(&h.app.world, "候选项乙"), on_surface);
    assert_eq!(label_color(&h.app.world, "候选项丙"), on_surface);
    let initial_primary = primary_row_buttons(&h.app.world);
    assert_eq!(
        initial_primary.len(),
        1,
        "exactly one candidate button highlighted initially"
    );

    h.suggest.move_down();
    h.app.try_step().expect("reactive update on move_down");
    assert_eq!(
        label_color(&h.app.world, "候选项甲"),
        on_surface,
        "previous candidate unhighlights on move_down"
    );
    assert_eq!(
        label_color(&h.app.world, "候选项乙"),
        on_primary,
        "selected candidate highlights on move_down"
    );
    assert_eq!(label_color(&h.app.world, "候选项丙"), on_surface);
    let after_down_primary = primary_row_buttons(&h.app.world);
    assert_eq!(after_down_primary.len(), 1);
    assert_ne!(
        after_down_primary[0], initial_primary[0],
        "highlighted button entity must move on move_down"
    );

    h.suggest.move_up();
    h.app.try_step().expect("reactive update on move_up");
    assert_eq!(
        label_color(&h.app.world, "候选项甲"),
        on_primary,
        "highlight returns to first candidate on move_up"
    );
    assert_eq!(label_color(&h.app.world, "候选项乙"), on_surface);
    assert_eq!(
        primary_row_buttons(&h.app.world),
        initial_primary,
        "highlighted button entity returns on move_up"
    );

    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn long_cjk_text_over_6000_chars_is_accepted_intact() {
    let mut h = HeadlessHarness::new(true);
    assert!(
        h.wait_until(Duration::from_secs(5), |h| h.state.has_journal_content())
    );

    let blk = h.state.journal_days()[0].blocks[0].clone();
    h.focus_page(&blk.page_name, 0);
    let doc = h.editor.active().unwrap();
    let len = doc.borrow().buffer.len();
    doc.borrow_mut().edit(0..len, "", 0);
    h.app.try_step().expect("mount editor");
    h.app.try_step().expect("focus editor");

    let long_cjk = "溯".repeat(6500);
    assert!(
        long_cjk.len() > 18 * 1024,
        "payload exceeds legacy 16KB cap"
    );

    h.app
        .send_input(TextCommitted::new(long_cjk.clone()).into());
    h.app.try_step().expect("commit 6500 CJK characters");

    assert_eq!(
        h.editor.edit_draft_text(),
        long_cjk,
        "6500 CJK chars (~19.5KB) must be accepted intact without truncation or rejection"
    );

    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn font_size_slider_restyles_existing_page_editors_reactively() {
    let mut h = HeadlessHarness::new(true);
    assert!(
        h.wait_until(Duration::from_secs(5), |h| h.state.has_journal_content())
    );

    h.app.try_step().expect("layout at 15px");
    h.app.render().expect("render at 15px");
    h.app.try_step().expect("sync heights at 15px");
    h.app.render().expect("re-render at 15px");

    let before_fb = h.fb.borrow().clone();
    let before_sizes: Vec<(Entity, u16, Fixed)> = h
        .app
        .world
        .query::<PageEditor>()
        .iter()
        .map(|(ent, page)| {
            let layout = page.layout.borrow();
            (ent, layout.size, layout.height)
        })
        .collect();
    assert!(
        before_sizes
            .iter()
            .any(|(_, sz, _)| *sz == crate::models::DEFAULT_BODY_FONT_SIZE),
        "initial journal reading text should be laid out at default body font size (16px)"
    );

    // Move font size slider from default 16px to 20px without remounting blocks
    h.prefs.set_body_font_size(20);
    h.app.try_step().expect("propagate reactive font_size");
    h.app.render().expect("re-layout and paint at 20px");
    h.app.try_step().expect("sync taller paragraph heights");
    h.app.render().expect("final paint at 20px");

    let after_fb = h.fb.borrow().clone();
    assert_ne!(
        before_fb, after_fb,
        "rendered pixels must update when font size moves from 16 to 20"
    );

    let viewport_h = Fixed::from_int((TEST_H / 2) as i32);
    let mut grew_count = 0usize;
    for (target_ent, old_size, old_h) in &before_sizes {
        if *old_size == crate::models::DEFAULT_BODY_FONT_SIZE {
            // Skip paragraphs pushed below the Scroll viewport after font growth (culled by renderer).
            let still_visible = h
                .app
                .rect_of(*target_ent)
                .is_some_and(|r| r.y < viewport_h && r.y + r.h > Fixed::ZERO);
            if !still_visible {
                continue;
            }
            let updated = h
                .app
                .world
                .query::<PageEditor>()
                .iter()
                .find(|(ent, _)| ent == target_ent)
                .map(|(_, rp)| {
                    (
                        Some(rp.layout.borrow().size),
                        Some(rp.layout.borrow().height),
                    )
                });
            if let Some((Some(new_size), Some(new_h))) = updated {
                assert_eq!(new_size, 20, "existing PageEditor must restyle to 20px");
                assert!(
                    new_h > *old_h,
                    "existing PageEditor height must grow from {old_h:?} to {new_h:?}"
                );
                grew_count += 1;
            }
        }
    }
    assert!(
        grew_count > 0,
        "at least one existing body PageEditor must restyle in place"
    );

    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(&tmp_dir);
}
