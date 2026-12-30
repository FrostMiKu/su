use std::path::PathBuf;

use crossbeam_channel::Sender;
use mirui::app::plugins::KeymapTriggered;
use mirui::ecs::{CommandCommitError, DeferredOperation, DeltaTimeMs, World};
use mirui::input::event::focus::{FocusState, focus_entity};
use mirui::input::event::input::TextCommitted;
use mirui::prelude::*;
use mirui::render::font::FontManager;
use mirui::ui::widgets::navigation::NavigationPath;
use mirui::ui::widgets::recipes::ToastTone;
use mirui::ui::widgets::text_editing::{TextEditing, TextSelection};
use su_core::model::{CoreCmd, CoreEvent, today_journal_day};
use su_core::worker::SuWorkerHandle;

use crate::fonts::{body_font_stack, heading_font_stack, sync_active_font_preset};
use crate::models::{
    ActiveEditor, ActiveEditorRef, AppState, AppStateRef, CoreBusRef, LinkSuggest, LinkSuggestRef,
    NavPathRef, Route, UiPrefs, UiPrefsRef, completion_replace_end, detect_trigger,
    format_completion,
};
use crate::theme::theme_for_dark_mode;

/// Local filesystem directories exposed to Settings and export flows (single source of truth).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkspacePaths {
    pub data_dir: PathBuf,
    pub export_dir: PathBuf,
}

/// Marks the root workspace container whose inherited `FontStack` tracks the selected font preset.
#[mirui::component]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RootFontHost;

/// Marks bold page/journal heading nodes whose `FontStack` tracks the selected font preset.
#[mirui::component]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HeadingFontHost;

struct ApplyFontPresetStacks(u8);

impl DeferredOperation for ApplyFontPresetStacks {
    fn apply(self, world: &mut World) -> Result<(), CommandCommitError> {
        let body_stack = body_font_stack(self.0);
        let root_nodes: Vec<_> = world
            .query::<RootFontHost>()
            .iter()
            .map(|(node, _)| node)
            .collect();
        for node in root_nodes {
            if let Some(style) = world.get_mut::<mirui::ui::Style>(node) {
                style.set_font_stack(body_stack.clone());
            }
        }
        let heading_stack = heading_font_stack(self.0);
        let heading_nodes: Vec<_> = world
            .query::<HeadingFontHost>()
            .iter()
            .map(|(node, _)| node)
            .collect();
        for node in heading_nodes {
            if let Some(style) = world.get_mut::<mirui::ui::Style>(node) {
                style.set_font_stack(heading_stack.clone());
            }
        }
        Ok(())
    }
}

/// Identifies the block represented by each inline `TextInput`.
#[mirui::component]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InlineBlockEditor(pub i64);

/// NavigationStack retains other views of the same block. Let MirUI check which
/// editor can accept focus, and keep the request pending while it mounts.
struct FocusBlockEditor {
    block_id: i64,
    editor: ActiveEditorRef,
}

impl DeferredOperation for FocusBlockEditor {
    fn apply(self, world: &mut World) -> Result<(), CommandCommitError> {
        let candidates: Vec<_> = world
            .query::<InlineBlockEditor>()
            .iter()
            .filter_map(|(node, marker)| (marker.0 == self.block_id).then_some(node))
            .collect();
        if let Some(node) = candidates.into_iter().find(|&node| focus_entity(world, node))
            && let Some(input) = world.get_mut::<TextEditing>(node)
        {
            let requested = self.editor.pending_focus_byte();
            let pos = input.read(|text| text.floor_char_boundary(requested.unwrap_or(text.len())));
            let caret = TextSelection {
                anchor: pos,
                cursor: pos,
            };
            if input.set_selection(caret).is_ok() {
                self.editor.update_cursor(pos);
                self.editor.clear_pending_focus();
            }
        }
        Ok(())
    }
}

/// Registered `#[model]` command bus wrapping `Sender<CoreCmd>` and workspace paths.
#[model]
pub struct CoreBus {
    tx: Sender<CoreCmd>,
    paths: WorkspacePaths,
}

impl CoreBus {
    pub fn new(tx: Sender<CoreCmd>, paths: WorkspacePaths) -> Self {
        Self { tx, paths }
    }
}

#[model]
impl CoreBus {
    pub fn send(&self, cmd: CoreCmd) {
        let _ = self.tx.send(cmd);
    }

    pub fn data_dir(&self) -> PathBuf {
        self.paths.data_dir.clone()
    }

    pub fn export_dir(&self) -> PathBuf {
        self.paths.export_dir.clone()
    }
}

/// ECS Resource owning the `su-core` background worker thread and event receiver.
pub struct WorkerResource {
    pub handle: SuWorkerHandle,
}

/// Non-blocking per-frame bridge system (`#[system(order = Normal)]`).
#[system(order = Normal)]
#[allow(clippy::too_many_arguments)]
pub fn bridge_tick(
    worker: res!(WorkerResource),
    delta: res!(DeltaTimeMs),
    theme: res!(Theme),
    fonts: res!(optional FontManager),
    focus: res!(FocusState),
    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    prefs: model!(UiPrefs),
    nav: model!(NavigationPath<Route>),
    commands: commands!(),
) {
    // 1. Keep active_page aligned with the authoritative nav route, then drain worker events
    state.sync_active_page_with_route(expected_page_name(&nav).as_deref());
    while let Some(event) = worker.handle.try_recv() {
        apply_core_event(event, &bus, &state, &editor, &suggest, &nav);
    }
    state.sync_active_page_with_route(expected_page_name(&nav).as_deref());

    // 2. Track active focused entity (for caret-anchored Popover) and auto-focus newly mounted block editors
    if editor.focused_editor_entity() != focus.focused {
        editor.set_focused_editor_entity(focus.focused);
    }
    if let Some(block_id) = editor.pending_focus_block() {
        commands.enqueue(FocusBlockEditor {
            block_id,
            editor: editor.clone(),
        });
    }

    // 3. Sync theme and font preset with persisted preferences
    let want_id = if prefs.dark_mode() {
        "su-dusk"
    } else {
        "su-paper"
    };
    if theme.id().as_str() != want_id {
        commands.set_theme(theme_for_dark_mode(prefs.dark_mode()));
    }
    if let Some(manager) = fonts {
        let preset = prefs.font_preset();
        if sync_active_font_preset(&manager, preset) {
            commands.enqueue(ApplyFontPresetStacks(preset));
        }
    }

    // 4. Observe inline edit_draft revision (autocomplete + 400ms autosave debounce)
    let edit_rev = editor.edit_draft().revision();
    if edit_rev != editor.last_edit_revision() {
        editor.set_last_edit_revision(edit_rev);
        if editor.editing_block_id().is_some() && !editor.is_buffering_pending_edit() {
            editor.mark_edited();
            let text = editor.edit_draft_text();
            update_suggest_for_text(&bus, &editor, &suggest, &text);
        }
    }

    // 5. Tick 400ms auto-save debounce for inline block edits
    let dt_ms = u32::from(delta.0.min(100));
    editor.tick_debounce(dt_ms);
    if editor.autosave_due()
        && !editor.is_buffering_pending_edit()
        && let Some(block_id) = editor.editing_block_id()
    {
        save_block(bus, editor, block_id, editor.edit_draft_text(), false);
    }

    // 6. Observe Search query document revision for live FTS5 search
    let search_rev = state.search_query().revision();
    if search_rev != state.last_search_revision() {
        state.next_search_request(search_rev);
        let req_id = state.search_request_seq();
        let query = state.search_query().read(|s| s.to_string());
        bus.send(CoreCmd::SearchBlocks {
            request_id: req_id,
            query,
            limit: 60,
        });
    }

    // 7. Tick Toast countdown
    state.tick_toast(dt_ms);
}

fn update_suggest_for_text(
    bus: &CoreBusRef,
    editor: &ActiveEditorRef,
    suggest: &LinkSuggestRef,
    text: &str,
) {
    let cursor = editor.cursor_byte().min(text.len());
    if let Some((mode, trig_start, query)) = detect_trigger(text, cursor) {
        suggest.begin_query(mode, trig_start, cursor, query.clone());
        let req_id = suggest.latest_request_id();
        bus.send(CoreCmd::QuerySuggest {
            request_id: req_id,
            mode,
            query,
            limit: 8,
        });
    } else if suggest.open() {
        suggest.close();
    }
}

pub(crate) fn apply_core_event(
    event: CoreEvent,
    bus: &CoreBusRef,
    state: &AppStateRef,
    editor: &ActiveEditorRef,
    suggest: &LinkSuggestRef,
    nav: &NavPathRef,
) {
    match event {
        CoreEvent::JournalStreamLoaded {
            days,
            has_more_older,
            replace,
        } => {
            state.apply_journal_stream(days, has_more_older, replace);
        }
        CoreEvent::PageLoaded(data) => {
            let expected = expected_page_name(nav);
            let prev_page_name = state.active_page().map(|v| v.page.name);
            state.apply_page_loaded(data, expected.as_deref());
            if let Some(cur_name) = state.active_page().map(|v| v.page.name)
                && prev_page_name.as_deref() != Some(cur_name.as_str())
            {
                bus.send(CoreCmd::LoadUnlinkedMentions {
                    page_name: cur_name,
                });
            }
        }
        CoreEvent::UnlinkedMentionsLoaded {
            page_name,
            mentions,
        } => {
            state.apply_unlinked_mentions(page_name, mentions);
        }
        CoreEvent::BlockSaved {
            block,
            is_new,
            focus_after_create,
            save_seq,
        } => {
            if is_new && focus_after_create {
                let preserving_failed_draft = editor.editing_block_id().is_some()
                    && editor.is_dirty()
                    && editor.in_flight_save_seq().is_none()
                    && !editor.is_buffering_pending_edit();
                if preserving_failed_draft {
                    editor.clear_pending_trailing_create();
                } else {
                    editor.begin_edit_block_at_start(block.id, &block.page_name, &block.content);
                }
            } else if !is_new {
                editor.ack_block_saved(block.id, save_seq);
            }
            if let Some(page_name) = expected_page_name(nav) {
                bus.send(CoreCmd::LoadPage { page_name });
                // Unlinked mentions only come from other pages; editing own blocks leaves them unchanged.
                if let Some(active_name) = state.active_page().map(|v| v.page.name)
                    && block.page_name != active_name
                {
                    bus.send(CoreCmd::LoadUnlinkedMentions {
                        page_name: active_name,
                    });
                }
            }
        }
        CoreEvent::BlockSplit {
            split_id,
            original_block,
            new_block,
            focus_after_create,
        } => {
            editor.complete_pending_edit(
                split_id,
                original_block.id,
                new_block,
                0,
                focus_after_create,
            );
        }
        CoreEvent::BlocksMerged {
            edit_id,
            source_block_id,
            block,
            caret,
        } => {
            editor.complete_pending_edit(edit_id, source_block_id, block, caret, true);
        }
        CoreEvent::BlockSaveFailed {
            block_id,
            op,
            message,
        } => {
            editor.clear_pending_trailing_create();
            editor.handle_block_save_failed(block_id, op);
            state.show_toast(ToastTone::Error, message, None, 4500);
        }
        CoreEvent::BlockDeleted { page_name: deleted_from, .. } => {
            if let Some(page_name) = expected_page_name(nav) {
                bus.send(CoreCmd::LoadPage { page_name });
                if let Some(active_name) = state.active_page().map(|v| v.page.name)
                    && deleted_from != active_name
                {
                    bus.send(CoreCmd::LoadUnlinkedMentions {
                        page_name: active_name,
                    });
                }
            }
        }
        CoreEvent::SuggestResult {
            request_id,
            mode,
            items,
        } => {
            suggest.set_results(request_id, mode, items);
        }
        CoreEvent::PageMetaUpdated { page } => {
            state.show_toast(
                ToastTone::Success,
                format!("已保存页面「{}」的设置", page.name),
                None,
                3000,
            );
            if state
                .active_page()
                .is_some_and(|view| view.page.name == page.name)
            {
                bus.send(CoreCmd::LoadUnlinkedMentions {
                    page_name: page.name,
                });
            }
        }
        CoreEvent::SearchResults {
            request_id, hits, ..
        } => {
            state.apply_search_results(request_id, hits);
        }
        CoreEvent::SidebarDataLoaded {
            focus_day,
            day_pages,
            all_pages,
            on_this_day,
            active_days,
            recent_refactors,
        } => {
            state.apply_sidebar_data(
                focus_day,
                day_pages,
                all_pages,
                on_this_day,
                active_days,
                recent_refactors,
            );
        }
        CoreEvent::RefactorPreviewReady { action, preview } => {
            state.set_pending_refactor(action, preview);
        }
        CoreEvent::RefactorCompleted { result } => {
            state.clear_pending_refactor();
            state.show_toast(ToastTone::Success, result.summary, Some(result.log_id), 5000);
            if let Some(page_name) = expected_page_name(nav) {
                if result.renamed_from.as_deref() == Some(page_name.as_str())
                    && let Some(target_name) = result.renamed_to
                {
                    let _ = nav.pop();
                    let _ = nav.push(Route::Page(target_name.clone()));
                    state.sync_active_page_with_route(Some(&target_name));
                    bus.send(CoreCmd::LoadPage {
                        page_name: target_name,
                    });
                } else {
                    bus.send(CoreCmd::LoadPage {
                        page_name: page_name.clone(),
                    });
                    bus.send(CoreCmd::LoadUnlinkedMentions { page_name });
                }
            }
        }
        CoreEvent::RefactorUndone { summary } => {
            state.show_toast(ToastTone::Info, format!("已撤销：{summary}"), None, 3500);
            if let Some(page_name) = expected_page_name(nav) {
                bus.send(CoreCmd::LoadPage {
                    page_name: page_name.clone(),
                });
                bus.send(CoreCmd::LoadUnlinkedMentions { page_name });
            }
        }
        CoreEvent::ExportCompleted {
            output_dir,
            file_count,
            block_count,
        } => {
            state.show_toast(
                ToastTone::Success,
                format!(
                    "已导出 {file_count} 个页面共 {block_count} 条笔记块至 {}",
                    output_dir.display()
                ),
                None,
                5000,
            );
        }
        CoreEvent::DemoDataSeeded { block_count } => {
            state.show_toast(
                ToastTone::Info,
                format!("已载入 {block_count} 条入门示例"),
                None,
                3500,
            );
        }
        CoreEvent::PageDeleted {
            page_id,
            page_name,
            deleted_blocks,
            unwrapped_links,
        } => {
            state.on_page_deleted(page_id, &page_name);
            let viewing_deleted = expected_page_name(nav).as_deref() == Some(page_name.as_str());
            if viewing_deleted {
                editor.exit_inline_edit();
                suggest.close();
                let _ = nav.pop();
                let next_target = expected_page_name(nav);
                state.sync_active_page_with_route(next_target.as_deref());
                if let Some(next_page) = next_target {
                    bus.send(CoreCmd::LoadPage {
                        page_name: next_page,
                    });
                }
            } else if let Some(current_page) = expected_page_name(nav) {
                bus.send(CoreCmd::LoadPage {
                    page_name: current_page.clone(),
                });
                bus.send(CoreCmd::LoadUnlinkedMentions {
                    page_name: current_page,
                });
            }
            let detail = match (deleted_blocks, unwrapped_links) {
                (0, 0) => format!("已删除页面「{page_name}」"),
                (b, 0) => format!("已删除页面「{page_name}」（共移除 {b} 条正文）"),
                (0, l) => format!("已删除页面「{page_name}」（已将 {l} 处引用转为普通文字）"),
                (b, l) => format!(
                    "已删除页面「{page_name}」（移除 {b} 条正文，{l} 处引用转为普通文字）"
                ),
            };
            state.show_toast(ToastTone::Success, detail, None, 4000);
        }
        CoreEvent::AllDataCleared {
            deleted_pages,
            deleted_blocks,
        } => {
            editor.exit_inline_edit();
            suggest.close();
            state.on_all_data_cleared();
            if expected_page_name(nav).is_some() {
                let _ = nav.clear();
            }
            state.show_toast(
                ToastTone::Success,
                format!(
                    "已清空 {deleted_pages} 个页面与 {deleted_blocks} 条笔记，现在可以正式开始记录"
                ),
                None,
                4000,
            );
        }
        CoreEvent::Error { message } => {
            editor.clear_pending_trailing_create();
            state.show_toast(ToastTone::Error, message, None, 4500);
        }
    }
}

pub fn save_block(
    bus: &CoreBusRef,
    editor: &ActiveEditorRef,
    block_id: i64,
    content: String,
    exit_after_save: bool,
) {
    editor.prepare_save_dispatch(block_id, exit_after_save);
    if let Some(save_seq) = editor.dispatched_save_seq() {
        bus.send(CoreCmd::UpdateBlock {
            block_id,
            content,
            save_seq: Some(save_seq),
        });
    }
}

/// Flush the active inline block (deleting it automatically if left completely blank).
/// Keeps a non-empty dirty draft mounted until `CoreEvent::BlockSaved` confirms persistence
/// so a failed database write preserves the user's text in the editor.
pub fn flush_and_exit_editor(
    bus: &CoreBusRef,
    editor: &ActiveEditorRef,
    suggest: &LinkSuggestRef,
) {
    suggest.close();
    if editor.has_pending_edit() {
        if let Some((edit_id, text)) = editor.pending_edit_flush() {
            bus.send(CoreCmd::FlushPendingEdit { edit_id, text });
        }
        editor.exit_inline_edit();
        return;
    }
    if let Some(block_id) = editor.editing_block_id() {
        let content = editor.edit_draft_text();
        if content.trim().is_empty() {
            bus.send(CoreCmd::DeleteBlock { block_id });
            editor.exit_inline_edit();
        } else if editor.has_unsaved_changes() {
            save_block(bus, editor, block_id, content.trim_end().to_owned(), true);
        } else {
            editor.exit_inline_edit();
        }
    }
}

/// Application-level fallback for `TextCommitted` arriving when no `TextInput` currently holds
/// focus during a split or merge, or right before the newly mounted block gains focus.
#[event]
pub fn on_app_text_committed(
    ev: event!(TextCommitted),
    focus: res!(FocusState),
    editor: model!(ActiveEditor),
) -> bool {
    if focus.focused.is_some() {
        return false;
    }
    buffer_editor_text(editor, ev.text())
}

pub fn buffer_editor_text(editor: &ActiveEditorRef, text: &str) -> bool {
    if editor.is_buffering_pending_edit() {
        editor.queue_pending_edit_text(text);
        return true;
    }
    if editor.pending_focus_block().is_some() {
        editor.insert_text_before_focus(text);
        return true;
    }
    false
}

/// Application lifecycle Quit handler: flushes any unsaved inline editor draft to the
/// background SQLite worker before `SuWorkerHandle` sends `CoreCmd::Shutdown` and joins.
#[event]
pub fn on_app_quit(
    _ev: event!(mirui::input::event::lifecycle::Quit),
    bus: model!(CoreBus),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
) {
    flush_and_exit_editor(&bus, &editor, &suggest);
}

pub fn begin_block_edit(editor: &ActiveEditorRef, block_id: i64, caret: usize) -> u64 {
    editor.begin_pending_edit(block_id, caret);
    editor.pending_edit_id().expect("block edit just started")
}

/// Activate the virtual `TrailingNode` at the bottom of `page_name`.
///
/// Guarantees a single trailing writable block:
/// - Ignores duplicate clicks while a trailing create or split is already in flight.
/// - Keeps focus in place when the last block is already an empty active editor.
/// - Focuses an existing blank last block instead of appending a second empty block.
/// - Otherwise flushes any active edit and appends a single new empty block below.
pub fn activate_trailing_node(
    bus: &CoreBusRef,
    state: &AppStateRef,
    editor: &ActiveEditorRef,
    suggest: &LinkSuggestRef,
    page_name: String,
    after_block_id: Option<i64>,
) {
    if editor.is_buffering_pending_edit() || editor.is_creating_trailing_for(&page_name) {
        return;
    }

    let authoritative_last = state.last_block_on_page(&page_name);
    let effective_after_id = authoritative_last
        .as_ref()
        .map(|b| b.id)
        .or(after_block_id);

    if let Some(editing_id) = editor.editing_block_id() {
        if effective_after_id == Some(editing_id) {
            if editor.edit_draft_text().trim().is_empty() {
                return;
            }
            split_and_focus_block(
                bus,
                editor,
                suggest,
                page_name,
                effective_after_id,
                None,
                String::new(),
            );
            return;
        }
        flush_and_exit_editor(bus, editor, suggest);
    }

    if let Some(last) = authoritative_last
        && last.content.trim().is_empty()
    {
        editor.begin_edit_block_at_start(last.id, &page_name, "");
        return;
    }

    editor.begin_pending_trailing_create(&page_name);
    bus.send(CoreCmd::CreateBlock {
        page_name,
        after_block_id: effective_after_id,
        content: String::new(),
        focus_after_create: true,
    });
}

/// Create a new block on `page_name` (after `after_block_id` if given) and focus it immediately.
/// When `initial_content` is non-empty (e.g. splitting a block mid-line on Enter), `current_override`
/// saves the left half into the current block and seeds the new block with the right half.
pub fn insert_and_focus_block(
    bus: &CoreBusRef,
    editor: &ActiveEditorRef,
    suggest: &LinkSuggestRef,
    page_name: String,
    after_block_id: Option<i64>,
) {
    split_and_focus_block(bus, editor, suggest, page_name, after_block_id, None, String::new());
}

pub fn split_and_focus_block(
    bus: &CoreBusRef,
    editor: &ActiveEditorRef,
    suggest: &LinkSuggestRef,
    page_name: String,
    after_block_id: Option<i64>,
    left_override: Option<String>,
    new_block_content: String,
) {
    suggest.close();
    if let Some(block_id) = editor.editing_block_id() {
        if after_block_id == Some(block_id) {
            if editor.is_buffering_pending_edit() {
                return;
            }
            let raw_left = left_override.unwrap_or_else(|| editor.edit_draft_text());
            let left_content = raw_left.trim_end().to_string();
            let split_caret = raw_left.len().min(editor.edit_draft_len());
            let split_id = begin_block_edit(editor, block_id, split_caret);
            bus.send(CoreCmd::SplitBlock {
                split_id,
                block_id,
                left_content,
                right_content: new_block_content,
                focus_after_create: true,
            });
            return;
        }
        flush_and_exit_editor(bus, editor, suggest);
    }
    bus.send(CoreCmd::CreateBlock {
        page_name,
        after_block_id,
        content: new_block_content,
        focus_after_create: true,
    });
}

/// Insert a chosen autocomplete candidate into the active block draft and return
/// the new UTF-8 byte offset right at the end of the inserted link/tag.
pub fn accept_suggest_candidate(
    editor: &ActiveEditorRef,
    suggest: &LinkSuggestRef,
    page_name: &str,
) -> usize {
    let mode = suggest.mode();
    let start = suggest.trigger_start_byte();
    let text = editor.edit_draft_text();
    let end = completion_replace_end(mode, &text, suggest.trigger_end_byte());
    let replacement = format_completion(mode, page_name);
    editor.apply_completion(start, end, &replacement);
    let new_cursor = editor.cursor_byte();
    suggest.close();
    new_cursor
}

/// Global `KeymapPlugin` event handler (`Cmd/Ctrl + K` Search, `Cmd/Ctrl + \` Sidebar, `Cmd/Ctrl + ,` Settings).
#[event]
pub fn on_keymap(
    ev: event!(KeymapTriggered),
    bus: model!(CoreBus),
    editor: model!(ActiveEditor),
    suggest: model!(LinkSuggest),
    prefs: model!(UiPrefs),
    nav: model!(NavigationPath<Route>),
) {
    match ev.action {
        "su.search" => {
            open_workspace_route(&bus, &nav, &editor, &suggest, Route::Search);
        }
        "su.toggle_sidebar" => {
            prefs.toggle_sidebar();
        }
        "su.settings" => {
            open_workspace_route(&bus, &nav, &editor, &suggest, Route::Settings);
        }
        _ => {}
    }
}

/// Navigate to a top-level workspace tool route (`Search`, `AllPages`, `Settings`),
/// replacing another active tool route so sidebar switching keeps the stack clean.
pub fn open_workspace_route(
    bus: &CoreBusRef,
    nav: &NavPathRef,
    editor: &ActiveEditorRef,
    suggest: &LinkSuggestRef,
    route: Route,
) {
    if nav.top().as_ref() == Some(&route) {
        return;
    }
    flush_and_exit_editor(bus, editor, suggest);
    if matches!(
        nav.top(),
        Some(Route::Search | Route::AllPages | Route::Settings)
    ) {
        let _ = nav.pop();
    }
    let _ = nav.push(route);
}

/// Single source of truth for the page name expected by the current navigation route.
pub fn expected_page_name(nav: &NavPathRef) -> Option<String> {
    nav.top()
        .and_then(|route| route.page_name().map(str::to_string))
}

/// Unified navigation helper: opens any Page (journal date page or topic page).
pub fn open_page(
    bus: &CoreBusRef,
    nav: &NavPathRef,
    editor: &ActiveEditorRef,
    suggest: &LinkSuggestRef,
    page_name: String,
) {
    let trimmed = page_name.trim().to_string();
    if trimmed.is_empty() {
        return;
    }
    flush_and_exit_editor(bus, editor, suggest);
    let _ = nav.push(Route::Page(trimmed.clone()));
    bus.send(CoreCmd::LoadPage { page_name: trimmed });
}

/// Pop the top route and load the newly exposed destination so header and body stay in sync.
pub fn navigate_back(
    bus: &CoreBusRef,
    state: &AppStateRef,
    nav: &NavPathRef,
    editor: &ActiveEditorRef,
    suggest: &LinkSuggestRef,
    prefs: &UiPrefsRef,
) {
    flush_and_exit_editor(bus, editor, suggest);
    let _ = nav.pop();
    let target = expected_page_name(nav);
    state.sync_active_page_with_route(target.as_deref());
    match target {
        Some(page_name) => {
            bus.send(CoreCmd::LoadPage { page_name });
        }
        None if nav.is_empty() => {
            bus.send(CoreCmd::LoadJournalStream {
                limit_days: usize::from(prefs.journal_days_limit()),
            });
            bus.send(CoreCmd::LoadSidebarData {
                focus_day: today_journal_day(),
            });
        }
        None => {}
    }
}

/// Return directly to today's Journal stream, clearing stacked routes and stale page state.
pub fn navigate_home(
    bus: &CoreBusRef,
    state: &AppStateRef,
    nav: &NavPathRef,
    editor: &ActiveEditorRef,
    suggest: &LinkSuggestRef,
    prefs: &UiPrefsRef,
) {
    flush_and_exit_editor(bus, editor, suggest);
    let _ = nav.clear();
    state.clear_active_page();
    bus.send(CoreCmd::LoadJournalStream {
        limit_days: usize::from(prefs.journal_days_limit()),
    });
    bus.send(CoreCmd::LoadSidebarData {
        focus_day: today_journal_day(),
    });
}
