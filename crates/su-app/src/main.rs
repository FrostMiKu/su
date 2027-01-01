mod bridge;
mod dates;
mod fonts;
mod models;
#[cfg(test)]
mod regression_tests;
mod theme;
mod views;
mod widgets;
mod window;

use std::path::PathBuf;

use directories::ProjectDirs;
use mirui::app::plugins::{
    ArrowFocus, KeyBinding, KeyChord, KeyStroke, KeyboardFocusPlugin, KeymapPlugin, KeymapTriggered,
};
use mirui::core::persistence::PersistencePlugin;
use mirui::core::storage::FileStorage;
use mirui::input::event::contract::Event;
use mirui::input::event::lifecycle::{HostFocusChanged, Quit};
use mirui::prelude::*;
use mirui::surface::builder::WindowSurfaceBuilder;
use mirui::surface::softbuffer::{SoftbufferError, SoftbufferHost};
use mirui::ui::widgets::navigation::NavigationPath;
use su_core::model::{CoreCmd, today_journal_day};
use su_core::worker::SuWorkerHandle;

use crate::bridge::{CoreBus, WorkerResource, WorkspacePaths, bridge_tick, on_keymap};
use crate::fonts::build_font_manager;
use crate::models::{ActiveEditor, AppState, EditorSuggestion, NAV_PATH_CAPACITY, Route, UiPrefs};
use crate::theme::{register_themes, theme_id_for_dark_mode};
use crate::views::app_shell;
use crate::views::rich_text::{rich_paragraph_render, sync_rich_paragraph_heights};
use crate::widgets::block_editor::{block_preview_render, page_editor_render};
use crate::widgets::lucide::lucide_icon_render;

fn register_widgets<B: Surface, F: RendererFactory<B>>(app: &mut App<B, F>) {
    widgets::shortcut_input::register(app);
    app.with_widget(rich_paragraph_render::view());
    app.with_widget(lucide_icon_render::view());
    app.with_widget(page_editor_render::view());
    app.add_system(widgets::block_editor::selection_position::sync_selection_popovers::system());
    app.add_system(views::suggestion::sync_command_menu::system());
    app.add_system(views::page::outline::sync_heading_rail::system());
    app.with_widget(block_preview_render::view());
    app.with_widget(views::graph::graph_render::view());
}

fn register_lifecycle<B: Surface, F: RendererFactory<B>>(
    app: &mut App<B, F>,
    bus: &models::CoreBusRef,
    state: &models::AppStateRef,
    editor: &models::ActiveEditorRef,
    suggest: &models::EditorSuggestionRef,
) {
    app.on_event(
        HostFocusChanged::EVENT,
        bridge::on_host_focus_changed::callback(bus.clone(), state.clone()),
    );
    app.on_event(
        Quit::EVENT,
        bridge::on_app_quit::callback(bus.clone(), editor.clone(), suggest.clone()),
    );
}

fn resolve_data_dir() -> PathBuf {
    if let Some(dirs) = ProjectDirs::from("com", "frostmiku", "Su") {
        let dir = dirs.data_local_dir().to_path_buf();
        let _ = std::fs::create_dir_all(&dir);
        return dir;
    }
    let fallback = std::env::current_dir()
        .unwrap_or_else(|_| PathBuf::from("."))
        .join(".su-data");
    let _ = std::fs::create_dir_all(&fallback);
    fallback
}

fn build_keymap_plugin() -> KeymapPlugin {
    KeymapPlugin::new()
        .bind(KeyBinding::global(
            KeyChord::single(KeyStroke::primary(PhysicalKey::KeyK)),
            "su.search",
            "打开搜索",
        ))
        .bind(KeyBinding::global(
            KeyChord::single(KeyStroke::primary(PhysicalKey::Backslash)),
            "su.toggle_sidebar",
            "显示或隐藏侧边栏",
        ))
        .bind(KeyBinding::global(
            KeyChord::single(KeyStroke::primary(PhysicalKey::Comma)),
            "su.settings",
            "打开设置",
        ))
}

fn main() -> Result<(), SoftbufferError> {
    let data_dir = resolve_data_dir();
    let db_path = data_dir.join("su.db");
    let prefs_path = data_dir.join("ui_prefs.bin");
    let has_saved_prefs = prefs_path.exists();
    let paths = WorkspacePaths {
        data_dir: data_dir.clone(),
        export_dir: data_dir.join("exports"),
    };

    let keep_awake = std::rc::Rc::new(std::cell::RefCell::new(
        None::<(
            crate::models::ActiveEditorHandle,
            crate::models::AppStateHandle,
        )>,
    ));
    let keep_awake_build = keep_awake.clone();

    let host = SoftbufferHost::new(window::WINDOW_TITLE, 1160, 760)
        .min_size(window::MIN_WINDOW_WIDTH, 420)
        .window_chrome(WindowChrome::integrated_height(window::TOOLBAR_HEIGHT as u16));
    host.run_with_hooks(
        move |surface, waker| {
            // 1. Spawn dedicated su-core SQLite worker thread with event-loop wakeup
            let worker = SuWorkerHandle::spawn_with_wake(db_path, move || {
                let _ = waker.wake();
            });
            let initial_tx = worker.cmd_tx.clone();

            // 2. Configure CJK + Latin font fallback stack & offscreen pool
            let font_manager = build_font_manager();
            let mut app = App::builder(surface)
                .config(AppConfig::default().offscreen_pool_budget(16 * 1024 * 1024))
                .fonts(font_manager)
                .build();
            crate::register_widgets(&mut app);
            app.add_plugin(KeyboardFocusPlugin::new().with_arrows(ArrowFocus::Fallback));
            app.add_plugin(build_keymap_plugin());

            // 3. Install PersistencePlugin exclusively for lightweight UI preferences
            if let Ok(storage) = FileStorage::open(&prefs_path) {
                app.add_plugin(PersistencePlugin::new(storage).autosave(1000));
            }

            // 4. Register Models & ECS Resources
            app.add_resource(WorkerResource { handle: worker });

            let bus = app
                .add_model(CoreBus::new(initial_tx.clone(), paths))
                .finish();
            let prefs = app.add_model(UiPrefs::default()).finish();
            register_themes(&mut app);
            if !has_saved_prefs && app.system_color_scheme() == Some(ColorScheme::Dark) {
                prefs.set_dark_mode(true);
            }
            let _ = app.set_theme(theme_id_for_dark_mode(prefs.dark_mode()));
            app.add_resource(crate::bridge::AppliedFonts::default());

            let _ = initial_tx.send(CoreCmd::LoadJournalStream {
                limit_days: usize::from(prefs.journal_days_limit()),
            });
            let _ = initial_tx.send(CoreCmd::LoadSidebarData {
                focus_day: today_journal_day(),
            });

            let state = app.add_model(AppState::default()).finish();
            let editor = app.add_model(ActiveEditor::default()).finish();
            let suggest = app.add_model(EditorSuggestion::default()).finish();
            let nav = app
                .add_model(NavigationPath::<Route>::with_capacity(NAV_PATH_CAPACITY))
                .finish();
            let chrome = app
                .world
                .resource::<WindowChromeInsetsSignal>()
                .cloned()
                .unwrap_or_default();

            // 5. Register #[system(order = Normal)] non-blocking bridge & rich-text height sync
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
            register_lifecycle(&mut app, &bus, &state, &editor, &suggest);

            *keep_awake_build.borrow_mut() = Some((editor.clone(), state.clone()));

            // 6. Compose root view tree
            let root = app.spawn_root().id();
            app.compose(
                root,
                app_shell(bus, state, editor, suggest, prefs, nav, chrome),
            );
            app
        },
        move |_, _| {
            keep_awake
                .borrow()
                .as_ref()
                .is_some_and(|(ed, st)| ed.needs_debounce_tick() || st.toast_visible())
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::regression_tests::mouse_click;
    use models::{detect_trigger, format_completion};
    use std::time::{Duration, Instant};
    use su_core::model::SuggestMode;

    #[test]
    fn trigger_detection_handles_halfwidth_and_fullwidth_cjk() {
        assert_eq!(
            detect_trigger("今天和 [[老王", "今天和 [[老王".len()),
            Some((SuggestMode::WikiLink, "今天和 ".len(), "老王".to_string()))
        );
        assert_eq!(
            detect_trigger("今天和 【【老王", "今天和 【【老王".len()),
            Some((SuggestMode::WikiLink, "今天和 ".len(), "老王".to_string()))
        );
        assert_eq!(
            detect_trigger("加班到十点#情绪/平", "加班到十点#情绪/平".len()),
            Some((
                SuggestMode::Hashtag,
                "加班到十点".len(),
                "情绪/平".to_string()
            ))
        );
        assert_eq!(
            detect_trigger("加班到十点＃吐槽", "加班到十点＃吐槽".len()),
            Some((SuggestMode::Hashtag, "加班到十点".len(), "吐槽".to_string()))
        );
        assert_eq!(detect_trigger("写了一点 C#", "写了一点 C#".len()), None);

        assert_eq!(format_completion(SuggestMode::WikiLink, "老王"), "[[老王]]");
        assert_eq!(
            format_completion(SuggestMode::Hashtag, "情绪/平静"),
            "#情绪/平静 "
        );
    }

    #[test]
    fn hidpi_font_raster_scales_bearings_once() {
        use mirui::render::font::FontToken;

        let fm = build_font_manager();
        let latin = fm.resolve(FontToken::Default.cache_key());
        let cjk = fm.resolve(FontToken::FALLBACK.cache_key());

        for (font, sample_ch) in [(latin, 'A'), (cjk, '溯')] {
            let gid = font.provider().map_char(sample_ch).expect("glyph exists");
            let mut r1x = None;
            assert!(font.provider().with_raster(gid, 15, 15, &mut |raster| {
                r1x = Some((
                    raster.representation.design_ppem(),
                    raster.offset_x,
                    raster.offset_y,
                ));
            }));
            let mut r2x = None;
            assert!(font.provider().with_raster(gid, 15, 30, &mut |raster| {
                r2x = Some((
                    raster.representation.design_ppem(),
                    raster.offset_x,
                    raster.offset_y,
                ));
            }));

            let (ppem1, ox1, oy1) = r1x.expect("1x rasterization succeeds");
            let (ppem2, ox2, oy2) = r2x.expect("2x rasterization succeeds");
            assert_eq!(ppem1, 15);
            assert_eq!(ppem2, 30);

            let dx = (ox1.to_f32() - ox2.to_f32()).abs();
            let dy = (oy1.to_f32() - oy2.to_f32()).abs();
            assert!(
                dx <= 1.2 && dy <= 1.2,
                "HiDPI offsets diverged for '{sample_ch}': 1x=({:.2}, {:.2}), 2x=({:.2}, {:.2})",
                ox1.to_f32(),
                oy1.to_f32(),
                ox2.to_f32(),
                oy2.to_f32()
            );
        }
    }

    #[test]
    fn headless_app_renders_unified_pages_journal_backlinks_and_routes() {
        let tmp_dir =
            std::env::temp_dir().join(format!("su_headless_test_{}", su_core::model::now_millis()));
        let _ = std::fs::create_dir_all(&tmp_dir);
        let db_path = tmp_dir.join("su_test.db");
        let paths = WorkspacePaths {
            data_dir: tmp_dir.clone(),
            export_dir: tmp_dir.join("exports"),
        };

        let worker = SuWorkerHandle::spawn(db_path);
        let initial_tx = worker.cmd_tx.clone();
        let _ = initial_tx.send(CoreCmd::SeedDemoData);

        const PHYS_W: usize = 2048;
        const PHYS_H: usize = 1440;
        let fb = std::rc::Rc::new(std::cell::RefCell::new(vec![0u8; PHYS_W * PHYS_H * 4]));
        let fb_write = fb.clone();
        let surface = mirui::surface::framebuf::FramebufSurface::builder(
            PHYS_W as u16,
            PHYS_H as u16,
            move |bytes: &[u8], area: PhysicalRect| {
                let mut dst = fb_write.borrow_mut();
                let w = area.width() as usize;
                let h = area.height() as usize;
                let x0 = area.x() as usize;
                let y0 = area.y() as usize;
                for row in 0..h {
                    let src_off = row * w * 4;
                    let dst_off = ((y0 + row) * PHYS_W + x0) * 4;
                    if src_off + w * 4 <= bytes.len() && dst_off + w * 4 <= dst.len() {
                        dst[dst_off..dst_off + w * 4]
                            .copy_from_slice(&bytes[src_off..src_off + w * 4]);
                    }
                }
            },
        )
        .scale(Fixed::from_int(2))
        .format(mirui::render::texture::ColorFormat::RGBA8888)
        .build();

        let mut app = App::builder(surface)
            .config(AppConfig::default().offscreen_pool_budget(16 * 1024 * 1024))
            .fonts(build_font_manager())
            .build();
        crate::register_widgets(&mut app);

        app.add_resource(WorkerResource { handle: worker });
        app.add_resource(crate::bridge::AppliedFonts::default());

        let bus = app.add_model(CoreBus::new(initial_tx, paths)).finish();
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
        register_lifecycle(&mut app, &bus, &state, &editor, &suggest);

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

        let deadline = Instant::now() + Duration::from_secs(5);
        while (!state.has_journal_content()
            || state.all_pages_len() == 0
            || state.pinned_pages().is_empty())
            && Instant::now() < deadline
        {
            app.try_step().expect("app step renders cleanly");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            state.journal_days().len() >= 3,
            "journal stream should load multiple days"
        );
        assert!(
            !state.journal_days()[0].backlinks.is_empty(),
            "today's journal page should show incoming schedule reminder backlink from yesterday"
        );
        assert!(state.all_pages_len() > 0, "all pages index should populate");
        assert!(
            state.pinned_pages().len() >= 2,
            "tutorial workspace should pin 快速上手 and TODO"
        );

        // Capture the rendered page before placing the caret inside the first heading.
        app.try_step().expect("layout before pointer click");
        if std::env::var_os("SU_SNAPSHOT_JOURNAL").is_some()
            || std::env::var_os("SU_SNAPSHOT_JOURNAL_DARK").is_some()
        {
            state.dismiss_toast();
            app.try_step().expect("settle pristine journal");
            app.render().expect("render pristine journal");
            if let Ok(path) = std::env::var("SU_SNAPSHOT_JOURNAL") {
                let _ = std::fs::write(path, &*fb.borrow());
            }
            if let Ok(path) = std::env::var("SU_SNAPSHOT_JOURNAL_DARK") {
                prefs.toggle_theme();
                app.try_step()
                    .expect("apply dark theme for journal snapshot");
                app.render().expect("render dark journal");
                let _ = std::fs::write(path, &*fb.borrow());
                prefs.toggle_theme();
                app.try_step()
                    .expect("restore light theme after journal snapshot");
            }
        }
        for _ in 0..3 {
            app.try_step().unwrap();
        }
        app.render().unwrap();
        let first = state.journal_days()[0].blocks[0].clone();
        let rect = app
            .world
            .query::<crate::widgets::block_editor::PageEditor>()
            .iter()
            .find_map(|(node, e)| {
                (e.session.borrow().key.page == first.page_name)
                    .then(|| app.rect_of(node))
                    .flatten()
            })
            .unwrap();
        mouse_click(
            &mut app,
            rect.x + Fixed::from_int(60),
            rect.y + Fixed::from_int(10),
        );
        assert!(editor.cursor_byte() > 0 && editor.cursor_byte() < first.content.len());
        if let Ok(path) = std::env::var("SU_SNAPSHOT_EDITING") {
            state.dismiss_toast();
            app.try_step().unwrap();
            app.render().unwrap();
            std::fs::write(path, &*fb.borrow()).unwrap();
        }
        mirui::input::event::focus::blur_focus(&mut app.world);
        state.dismiss_toast();
        app.try_step().expect("dismiss toast step renders cleanly");
        app.render().expect("initial Journal render succeeds");
        assert!(app.last_text_layout_failure().is_none());

        // Open unified Page view for standalone page "TODO" (pinned, has both own blocks and backlinks)
        bus.send(CoreCmd::LoadPage {
            page_name: "TODO".to_string(),
        });
        let _ = nav.push(Route::Page("TODO".to_string()));
        let deadline = Instant::now() + Duration::from_secs(3);
        while state.active_page().is_none() && Instant::now() < deadline {
            app.try_step().expect("page step renders cleanly");
            std::thread::sleep(Duration::from_millis(10));
        }
        let todo_page = state.active_page().expect("page loaded");
        assert!(
            !todo_page.blocks.is_empty(),
            "standalone page should have own blocks"
        );
        assert!(
            !todo_page.backlinks.is_empty(),
            "standalone page should have backlinks"
        );
        for _ in 0..3 {
            app.try_step().expect("settle standalone page editors");
        }
        app.render().expect("standalone page render succeeds");
        if let Ok(path) = std::env::var("SU_SNAPSHOT_PAGE") {
            let _ = std::fs::write(path, &*fb.borrow());
        }

        // Exercise Search & AllPages routes + dark theme switch
        let _ = nav.push(Route::Search);
        let _ = state.search_query().set_text("日程提醒");
        let search_deadline = Instant::now() + Duration::from_secs(3);
        while state.search_hits_len() == 0 && Instant::now() < search_deadline {
            app.try_step().expect("search step renders cleanly");
            std::thread::sleep(Duration::from_millis(10));
        }
        app.try_step().expect("layout search results");
        app.render().expect("search render succeeds");
        if let Ok(path) = std::env::var("SU_SNAPSHOT_SEARCH") {
            let _ = std::fs::write(path, &*fb.borrow());
        }

        let _ = nav.push(Route::AllPages);
        app.try_step().expect("all pages step renders cleanly");
        app.try_step().expect("hydrate all pages cells");
        app.render().expect("all pages render succeeds");
        if let Ok(path) = std::env::var("SU_SNAPSHOT_ALL_PAGES") {
            let _ = std::fs::write(path, &*fb.borrow());
        }

        let _ = nav.push(Route::Settings);
        app.try_step().expect("mount settings route");
        app.advance_ms(1000);
        app.try_step().expect("settle settings light transition");
        app.render().expect("settings light render succeeds");
        if let Ok(path) = std::env::var("SU_SNAPSHOT_SETTINGS_LIGHT") {
            let _ = std::fs::write(path, &*fb.borrow());
        }

        prefs.toggle_theme();
        app.try_step().expect("theme step renders cleanly");
        app.render().expect("dark mode settings render succeeds");
        if let Ok(path) = std::env::var("SU_SNAPSHOT_SETTINGS_DARK") {
            let _ = std::fs::write(path, &*fb.borrow());
        }

        let _ = std::fs::remove_dir_all(&tmp_dir);
    }
}
