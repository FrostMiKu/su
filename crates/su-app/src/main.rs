mod bridge;
mod fonts;
mod models;
#[cfg(test)]
mod regression_tests;
mod scroll_snap;
mod theme;
mod views;
mod widgets;

use std::path::PathBuf;

use directories::ProjectDirs;
use mirui::app::plugins::{
    ArrowFocus, KeyBinding, KeyChord, KeyStroke, KeyboardFocusPlugin, KeymapPlugin,
    KeymapTriggered,
};
use mirui::input::event::contract::Event;
use mirui::input::event::input::TextCommitted;
use mirui::input::event::lifecycle::Quit;
use mirui::core::persistence::PersistencePlugin;
use mirui::core::storage::FileStorage;
use mirui::prelude::*;
use mirui::surface::softbuffer::{SoftbufferError, SoftbufferHost};
use mirui::ui::widgets::navigation::NavigationPath;
use su_core::model::{CoreCmd, today_journal_day};
use su_core::worker::SuWorkerHandle;

use crate::bridge::{
    CoreBus, WorkerResource, WorkspacePaths, bridge_tick, on_app_quit, on_app_text_committed,
    on_keymap,
};
use crate::fonts::{build_font_manager, sync_active_font_preset};
use crate::models::{ActiveEditor, AppState, LinkSuggest, NAV_PATH_CAPACITY, Route, UiPrefs};
use crate::scroll_snap::{ScrollSnapState, snap_scroll_offsets_to_physical_grid};
use crate::theme::theme_for_dark_mode;
use crate::views::app_shell;
use crate::views::rich_text::{rich_paragraph_render, sync_rich_paragraph_heights};
use crate::widgets::block_editor::inline_block_selection_render;
use crate::widgets::lucide::lucide_icon_render;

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
            KeyChord::single(KeyStroke::meta(PhysicalKey::KeyK)),
            "su.search",
            "打开搜索",
        ))
        .bind(KeyBinding::global(
            KeyChord::single(KeyStroke::ctrl(PhysicalKey::KeyK)),
            "su.search",
            "打开搜索",
        ))
        .bind(KeyBinding::global(
            KeyChord::single(KeyStroke::meta(PhysicalKey::Backslash)),
            "su.toggle_sidebar",
            "显示或隐藏侧边栏",
        ))
        .bind(KeyBinding::global(
            KeyChord::single(KeyStroke::ctrl(PhysicalKey::Backslash)),
            "su.toggle_sidebar",
            "显示或隐藏侧边栏",
        ))
        .bind(KeyBinding::global(
            KeyChord::single(KeyStroke::meta(PhysicalKey::Comma)),
            "su.settings",
            "打开设置",
        ))
        .bind(KeyBinding::global(
            KeyChord::single(KeyStroke::ctrl(PhysicalKey::Comma)),
            "su.settings",
            "打开设置",
        ))
}

fn main() -> Result<(), SoftbufferError> {
    let data_dir = resolve_data_dir();
    let db_path = data_dir.join("su.db");
    let prefs_path = data_dir.join("ui_prefs.bin");
    let paths = WorkspacePaths {
        data_dir: data_dir.clone(),
        export_dir: data_dir.join("exports"),
    };

    let keep_awake = std::rc::Rc::new(std::cell::RefCell::new(None::<(
        crate::models::ActiveEditorHandle,
        crate::models::AppStateHandle,
    )>));
    let keep_awake_build = keep_awake.clone();

    SoftbufferHost::new("溯 · Su", 1160, 760).run_with_hooks(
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
            app.with_widget(rich_paragraph_render::view());
            app.with_widget(lucide_icon_render::view());
            app.with_widget(inline_block_selection_render::view());
            app.add_plugin(KeyboardFocusPlugin::new().with_arrows(ArrowFocus::Fallback));
            app.add_plugin(build_keymap_plugin());

            // 3. Install PersistencePlugin exclusively for lightweight UI preferences
            if let Ok(storage) = FileStorage::open(&prefs_path) {
                app.add_plugin(PersistencePlugin::new(storage).autosave(1000));
            }

            // 4. Register Models & ECS Resources
            app.add_resource(WorkerResource { handle: worker });
            app.add_resource(ScrollSnapState::default());

            let bus = app.add_model(CoreBus::new(initial_tx.clone(), paths)).finish();
            let prefs = app.add_model(UiPrefs::default()).finish();
            let _ = app.set_theme(theme_for_dark_mode(prefs.dark_mode()));
            if let Some(manager) = app.world.resource::<mirui::render::font::FontManager>() {
                sync_active_font_preset(&manager, prefs.font_preset());
            }

            let _ = initial_tx.send(CoreCmd::LoadJournalStream {
                limit_days: usize::from(prefs.journal_days_limit()),
            });
            let _ = initial_tx.send(CoreCmd::LoadSidebarData {
                focus_day: today_journal_day(),
            });

            let state = app.add_model(AppState::default()).finish();
            let editor = app.add_model(ActiveEditor::default()).finish();
            let suggest = app.add_model(LinkSuggest::default()).finish();
            let nav = app
                .add_model(NavigationPath::<Route>::with_capacity(NAV_PATH_CAPACITY))
                .finish();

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
            app.add_system(snap_scroll_offsets_to_physical_grid::system());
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
            app.on_event(
                Quit::EVENT,
                on_app_quit::callback(bus.clone(), editor.clone(), suggest.clone()),
            );
            app.on_event(
                TextCommitted::EVENT,
                on_app_text_committed::callback(editor.clone()),
            );

            *keep_awake_build.borrow_mut() = Some((editor.clone(), state.clone()));

            // 6. Compose root view tree
            let root = app.spawn_root().id();
            app.compose(root, app_shell(bus, state, editor, suggest, prefs, nav));
            app
        },
        move |_, _| {
            keep_awake.borrow().as_ref().is_some_and(|(ed, st)| {
                ed.pending_focus_block().is_some()
                    || ed.needs_debounce_tick()
                    || st.toast_visible()
            })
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
            let r1x = font
                .provider()
                .raster(gid, 15, 15)
                .expect("1x rasterization succeeds");
            let r2x = font
                .provider()
                .raster(gid, 15, 30)
                .expect("2x rasterization succeeds");

            assert_eq!(r1x.representation.design_ppem(), 15);
            assert_eq!(r2x.representation.design_ppem(), 30);

            let dx = (r1x.offset_x.to_f32() - r2x.offset_x.to_f32()).abs();
            let dy = (r1x.offset_y.to_f32() - r2x.offset_y.to_f32()).abs();
            assert!(
                dx <= 1.2 && dy <= 1.2,
                "HiDPI offsets diverged for '{sample_ch}': 1x=({:.2}, {:.2}), 2x=({:.2}, {:.2})",
                r1x.offset_x.to_f32(),
                r1x.offset_y.to_f32(),
                r2x.offset_x.to_f32(),
                r2x.offset_y.to_f32()
            );
        }
    }

    #[test]
    fn headless_app_renders_unified_pages_journal_backlinks_and_routes() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "su_headless_test_{}",
            su_core::model::now_millis()
        ));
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
        app.with_widget(rich_paragraph_render::view());
        app.with_widget(lucide_icon_render::view());
        app.with_widget(inline_block_selection_render::view());

        app.add_resource(WorkerResource { handle: worker });

        let bus = app.add_model(CoreBus::new(initial_tx, paths)).finish();
        let prefs = app.add_model(UiPrefs::default()).finish();
        let _ = app.set_theme(theme_for_dark_mode(false));
        let state = app.add_model(AppState::default()).finish();
        let editor = app.add_model(ActiveEditor::default()).finish();
        let suggest = app.add_model(LinkSuggest::default()).finish();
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
            Quit::EVENT,
            on_app_quit::callback(bus.clone(), editor.clone(), suggest.clone()),
        );
        app.on_event(
            TextCommitted::EVENT,
            on_app_text_committed::callback(editor.clone()),
        );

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
            ),
        );

        let deadline = Instant::now() + Duration::from_secs(5);
        while (state.total_journal_blocks() == 0
            || state.all_pages_len() == 0
            || state.pinned_pages().is_empty())
            && Instant::now() < deadline
        {
            app.try_step().expect("app step renders cleanly");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(state.journal_days().len() >= 3, "journal stream should load multiple days");
        assert!(
            !state.journal_days()[0].backlinks.is_empty(),
            "today's journal page should show incoming schedule reminder backlink from yesterday"
        );
        assert!(state.all_pages_len() > 0, "all pages index should populate");
        assert!(
            state.pinned_pages().len() >= 2,
            "tutorial workspace should pin 快速上手 and TODO"
        );

        // Regression test: real pointer click in the middle of a RichParagraph must place
        // the caret near the clicked character (neither 0 nor end of string).
        // Capture pristine Journal screenshots before interactive click/edit assertions mutate block 0.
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
                app.try_step().expect("apply dark theme for journal snapshot");
                app.render().expect("render dark journal");
                let _ = std::fs::write(path, &*fb.borrow());
                prefs.toggle_theme();
                app.try_step().expect("restore light theme after journal snapshot");
            }
        }
        app.render().expect("paint RichParagraph so last_screen_origin is recorded");
        let first_blk_raw = state.journal_days()[0].blocks[0].clone();
        // Locate the first rendered RichParagraph's exact logical screen origin
        let first_origin = app
            .world
            .query::<crate::views::rich_text::RichParagraph>()
            .iter()
            .map(|(_, r)| r.screen_origin())
            .filter(|p| p.y > Fixed::ZERO)
            .min_by_key(|p| (p.y.to_bits(), p.x.to_bits()))
            .expect("at least one visible RichParagraph rendered");
        let click_x = first_origin.x + Fixed::from_int(60);
        let click_y = first_origin.y + Fixed::from_int(10);
        mouse_click(&mut app, click_x, click_y);
        app.try_step().expect("mount & focus inline editor at clicked caret");
        assert_eq!(
            editor.editing_block_id(),
            Some(first_blk_raw.id),
            "clicking on first block must enter inline edit mode"
        );
        assert!(
            editor.cursor_byte() > 0 && editor.cursor_byte() < first_blk_raw.content.len(),
            "clicking in the middle of block must place caret inside text, got {} of {}",
            editor.cursor_byte(),
            first_blk_raw.content.len()
        );
        editor.exit_inline_edit();
        app.try_step().expect("exit pointer click edit");

        // Regression test: clicking the trailing empty block line below today's blocks
        // must actually create and focus a new empty block.
        let before_count = state.journal_days()[0].blocks.len();
        let today_trailing_rect = app
            .world
            .query::<mirui::ui::widgets::Text>()
            .iter()
            .filter(|(_, t)| t.resolve(None).as_ref() == "继续写作…")
            .filter_map(|(ent, _)| app.rect_of(ent))
            .filter(|r| r.w > Fixed::ZERO && r.h > Fixed::ZERO)
            .min_by_key(|r| r.y.to_bits())
            .expect("today's trailing continuation line rendered");
        let ghost_x = today_trailing_rect.x + Fixed::from_int(40);
        let ghost_y = today_trailing_rect.y + today_trailing_rect.h / 2;
        mouse_click(&mut app, ghost_x, ghost_y);
        let ghost_deadline = Instant::now() + Duration::from_secs(3);
        while (state.journal_days()[0].blocks.len() <= before_count
            || editor.editing_block_id().is_none()
            || editor.pending_focus_block().is_some())
            && Instant::now() < ghost_deadline
        {
            app.try_step().expect("step ghost line create & focus");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(
            state.journal_days()[0].blocks.len(),
            before_count + 1,
            "clicking trailing blank line must append a new block"
        );
        assert!(
            app.focused().is_some(),
            "newly appended block from trailing blank line must be focused for immediate typing"
        );
        // Clean up the empty block via flush_and_exit_editor (deletes blank block automatically)
        crate::bridge::flush_and_exit_editor(&bus, &editor, &suggest);
        let cleanup_deadline = Instant::now() + Duration::from_secs(3);
        while state.journal_days()[0].blocks.len() != before_count
            && Instant::now() < cleanup_deadline
        {
            app.try_step().expect("step blank block cleanup");
            std::thread::sleep(Duration::from_millis(10));
        }

        // Regression test: clicking the grip handle must open the anchored block menu nearby
        if let Ok(path) = std::env::var("SU_SNAPSHOT_POPOVER") {
            let grip_x = Fixed::from_int(268);
            let grip_y = Fixed::from_int(130);
            mouse_click(&mut app, grip_x, grip_y);
            app.try_step().expect("layout block grip popover");
            state.dismiss_toast();
            app.render().expect("render block grip popover");
            let _ = std::fs::write(path, &*fb.borrow());
            editor.close_block_menu();
            app.try_step().expect("close block grip popover");
        }

        // Regression test: verify TextInput handles Backspace deletion (not swallowed by on Key)
        let first_blk = state.journal_days()[0].blocks[0].clone();
        editor.begin_edit_block(first_blk.id, &first_blk.page_name, &first_blk.content);
        app.try_step().expect("mount inline editor");
        app.try_step().expect("auto-focus inline editor");
        assert!(app.focused().is_some(), "inline editor must be focused");
        if let Ok(path) = std::env::var("SU_SNAPSHOT_EDITING") {
            state.dismiss_toast();
            app.try_step().expect("editing snapshot step");
            app.render().expect("editing snapshot render");
            let _ = std::fs::write(path, &*fb.borrow());
        }
        editor.begin_edit_block(first_blk.id, &first_blk.page_name, "abc");
        app.try_step().expect("mount abc inline editor");
        app.try_step().expect("auto-focus abc inline editor");
        assert!(app.focused().is_some(), "inline editor must be focused");
        app.send_input(mirui::surface::InputEvent::Key {
            code: mirui::input::event::input::KEY_BACKSPACE,
            physical: Some(PhysicalKey::Backspace),
            pressed: true,
            modifiers: None,
            repeat: Some(false),
        });
        app.try_step().expect("process backspace");
        assert_eq!(
            editor.edit_draft_text(),
            "ab",
            "Backspace must delete a character inside TextInput"
        );

        // Regression test: Cmd+Z followed by macOS winit's trailing TextCommitted("z")
        // must undo cleanly to "abc" without inserting a ghost "z"
        app.send_input(mirui::surface::InputEvent::Key {
            code: 0,
            physical: Some(PhysicalKey::KeyZ),
            pressed: true,
            modifiers: Some(mirui::input::event::input::KeyModifiers {
                meta: true,
                ..Default::default()
            }),
            repeat: Some(false),
        });
        app.send_input(mirui::input::event::input::TextCommitted::new("z").into());
        app.try_step().expect("process Cmd+Z undo + ghost text");
        assert_eq!(
            editor.edit_draft_text(),
            "abc",
            "Cmd+Z must undo deletion without inserting a ghost 'z'"
        );
        assert_eq!(
            editor.cursor_byte(),
            3,
            "Cmd+Z must restore caret position right after the restored character"
        );

        // Regression test: Cmd+Shift+Z must redo and return to "ab" with caret at 2
        app.send_input(mirui::surface::InputEvent::Key {
            code: 0,
            physical: Some(PhysicalKey::KeyZ),
            pressed: true,
            modifiers: Some(mirui::input::event::input::KeyModifiers {
                meta: true,
                shift: true,
                ..Default::default()
            }),
            repeat: Some(false),
        });
        app.try_step().expect("process Cmd+Shift+Z redo");
        assert_eq!(
            editor.edit_draft_text(),
            "ab",
            "Cmd+Shift+Z must redo inside TextInput"
        );
        assert_eq!(
            editor.cursor_byte(),
            2,
            "Cmd+Shift+Z must move caret to 2"
        );

        // Regression test: pressing Enter at end of a block creates & auto-focuses the next block
        let prev_block_id = first_blk.id;
        app.send_input(mirui::surface::InputEvent::Key {
            code: mirui::input::event::input::KEY_RETURN,
            physical: Some(PhysicalKey::Enter),
            pressed: true,
            modifiers: None,
            repeat: Some(false),
        });
        let enter_deadline = Instant::now() + Duration::from_secs(3);
        while (editor.editing_block_id().is_none()
            || editor.editing_block_id() == Some(prev_block_id)
            || editor.pending_focus_block().is_some())
            && Instant::now() < enter_deadline
        {
            app.try_step().expect("step enter next block");
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            editor.editing_block_id().is_some_and(|id| id != prev_block_id),
            "Enter must create and switch editing focus to a new block below"
        );
        assert!(
            app.focused().is_some(),
            "newly created block after Enter must automatically receive keyboard focus"
        );

        editor.exit_inline_edit();
        app.try_step().expect("exit inline editor");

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
        assert!(!todo_page.blocks.is_empty(), "standalone page should have own blocks");
        assert!(!todo_page.backlinks.is_empty(), "standalone page should have backlinks");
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
