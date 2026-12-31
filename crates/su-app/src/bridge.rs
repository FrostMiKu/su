use std::path::PathBuf;

use crossbeam_channel::Sender;
use mirui::app::plugins::KeymapTriggered;
use mirui::ecs::DeltaTimeMs;
use mirui::prelude::*;
use mirui::input::event::scroll::ScrollOffset;
use mirui::render::font::FontManager;
use mirui::ui::widgets::navigation::NavigationPath;
use mirui::ui::widgets::recipes::ToastTone;
use su_core::model::{CoreCmd, CoreEvent, today_journal_day};
use su_core::parser::format_hashtag_or_wikilink;
use su_core::worker::SuWorkerHandle;

use crate::fonts::{FontChoice, FontHost, FontRole};
use crate::models::{
    ActiveEditor, ActiveEditorRef, AppState, AppStateRef, CoreBusRef, Document, DocumentKey,
    EditorSuggestion, EditorSuggestionRef, GraphStatus, NavPathRef, Route, UiPrefs, UiPrefsRef,
    completion_replace_end, detect_trigger, format_completion,
};
use crate::theme::theme_for_dark_mode;
use crate::views::{page::title_opacity, toolbar::DocumentScroll};
use crate::widgets::block_editor::commands::SlashInput;

/// Local filesystem directories exposed to Settings and export flows (single source of truth).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkspacePaths {
    pub data_dir: PathBuf,
    pub export_dir: PathBuf,
}

/// Keep the last applied choices so normal frames do no font loading or style updates.
#[derive(Default)]
pub struct AppliedFonts([FontChoice; FontRole::ALL.len()]);

/// Registered `#[model]` command bus wrapping `Sender<CoreCmd>` and workspace paths.
#[model]
pub struct CoreBus {
    tx: Sender<CoreCmd>,
    paths: WorkspacePaths,
    hyperlink_request: std::cell::Cell<Option<String>>,
}

impl CoreBus {
    pub fn new(tx: Sender<CoreCmd>, paths: WorkspacePaths) -> Self {
        Self {
            tx,
            paths,
            hyperlink_request: Default::default(),
        }
    }
}

#[model]
impl CoreBus {
    pub fn open_hyperlink(&self, url: String) {
        self.hyperlink_request.set(Some(url));
    }

    pub fn take_hyperlink_request(&self) -> Option<String> {
        self.hyperlink_request.take()
    }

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

type OpenTarget = dyn Fn(&str) -> std::io::Result<()>;

/// Override the system opener when running in an embedded or headless host.
pub struct LinkOpener(pub Box<OpenTarget>);

/// Non-blocking per-frame bridge system (`#[system(order = Normal)]`).
#[system(order = Normal)]
#[allow(clippy::too_many_arguments)]
pub fn bridge_tick(
    worker: res!(WorkerResource),
    opener: res!(optional LinkOpener),
    delta: res!(DeltaTimeMs),
    theme: res!(Theme),
    fonts: res!(FontManager),
    applied_fonts: res!(mut AppliedFonts),
    font_hosts: query!(FontHost, mut Style),
    documents: query!(Entity, DocumentScroll, ScrollOffset),

    bus: model!(CoreBus),
    state: model!(AppState),
    editor: model!(ActiveEditor),
    suggest: model!(EditorSuggestion),
    prefs: model!(UiPrefs),
    nav: model!(NavigationPath<Route>),
    commands: commands!(),
) {
    // Keep active_page aligned with the authoritative nav route, then drain worker events
    state.sync_active_page_with_route(expected_page_name(nav).as_deref());
    while let Some(event) = worker.handle.try_recv() {
        apply_core_event(event, bus, state, editor, suggest, nav);
    }
    state.sync_active_page_with_route(expected_page_name(nav).as_deref());

    let route = nav.top();
    if let Some((menu, _)) = state.toolbar_menu()
        && !menu.supports(route.as_ref())
    {
        state.set_toolbar_menu(None);
    }
    if route == Some(Route::AllPages) {
        state.sync_directory();
    }
    let mut active_scroll_alpha = 0u8;
    let is_doc_route = route.is_none() || matches!(route, Some(Route::Page(_)));
    for (entity, doc, offset) in documents {
        if doc.0 != nav.len() {
            continue;
        }
        if state.scroll_to_top() {
            commands.scroll_to(entity, ScrollOffset::default());
            state.set_scroll_to_top(false);
            active_scroll_alpha = 0;
        } else if is_doc_route {
            active_scroll_alpha = title_opacity(offset.y);
        }
    }
    let title_color = theme
        .resolve(ColorToken::OnSurface)
        .scale_alpha(active_scroll_alpha);
    if state.toolbar_title_alpha() != active_scroll_alpha
        || state.toolbar_title_color() != title_color
    {
        state.set_toolbar_scroll_state(active_scroll_alpha, title_color);
    }

    // Read after queued edits, only when the graph is visible and its index is stale.
    match (route, state.graph()) {
        (Some(Route::Graph), GraphStatus::Idle) => {
            state.set_graph(GraphStatus::Loading);
            bus.send(CoreCmd::LoadGraph);
        }
        (Some(Route::Graph), _) | (_, GraphStatus::Idle) => {}
        _ => state.set_graph(GraphStatus::Idle),
    }

    // Sync theme and the selected fonts with persisted preferences
    let want_id = if prefs.dark_mode() {
        "su-dusk"
    } else {
        "su-paper"
    };
    // The page has its own caret. Restore keyboard focus outlines on every other control.
    let editing = editor.focused_editor_entity().is_some();
    if theme.id().as_str() != want_id
        || (theme.resolve(ColorToken::Focus) == Color::rgba(0, 0, 0, 0)) != editing
    {
        let mut palette = theme_for_dark_mode(prefs.dark_mode());
        if editing {
            palette.set(ColorToken::Focus, Color::rgba(0, 0, 0, 0));
        }
        commands.set_theme(palette);
    }
    let choices = FontRole::ALL.map(|role| prefs.font_for(role));
    if choices != applied_fonts.0 {
        for (i, role) in FontRole::ALL.into_iter().enumerate() {
            if choices[i] != applied_fonts.0[i] {
                choices[i].activate(&fonts, role);
            }
        }
        for (host, mut style) in font_hosts {
            let stack = prefs.font_for(host.0).stack(host.0);
            if style.font_stack.as_ref() != Some(&stack) {
                style.set_font_stack(stack);
            }
        }
        applied_fonts.0 = choices;
    }

    if let Some(doc) = editor.active() {
        // Desktop backends can send a text commit alongside a shortcut in this input batch.
        let mut doc = doc.borrow_mut();
        doc.suppressed = None;
        if doc.suggestion_pending {
            update_suggestions(bus, suggest, &mut doc, None);
        }
    }
    let dt_ms = u32::from(delta.0.min(100));
    for cmd in editor.poll_saves(dt_ms) {
        bus.send(cmd);
    }

    // Observe Search query & Settings font search documents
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
    let font_search_rev = state.font_search_doc().revision();
    if font_search_rev != state.last_font_search_revision() && state.font_picker_target().is_some()
    {
        state.sync_font_search_query(font_search_rev);
    }

    if let Some(target) = bus.take_hyperlink_request() {
        let result = match opener.as_deref() {
            Some(opener) => (opener.0)(&target),
            None => open::that_detached(&target),
        };
        if result.is_err() {
            state.show_toast(ToastTone::Error, "系统无法打开此链接".into(), None, 4000);
        }
    }
    // Tick Toast countdown
    state.tick_toast(dt_ms);
}

pub(crate) fn update_suggestions(
    bus: &CoreBusRef,
    suggest: &EditorSuggestionRef,
    doc: &mut Document,
    typed_slash: Option<SlashInput>,
) {
    doc.suggestion_pending = false;
    if doc.preedit.is_some() {
        suggest.suspend();
        return;
    }
    if !doc.selection.is_empty() || doc.syntax.lines[doc.line()].code {
        suggest.close();
        return;
    }

    // A slash inside a page name or hierarchical tag belongs to that query.
    let cursor = doc.selection.cursor;
    let link = doc.buffer.read_str(|text| detect_trigger(text, cursor))
        .filter(|(_, start, _)| doc.syntax.allows_suggestions_at(*start));
    if let Some((mode, start, query)) = link {
        suggest.begin_query(mode, start, cursor, query.clone());
        bus.send(CoreCmd::QuerySuggest {
            request_id: suggest.latest_request_id(),
            mode,
            query,
            limit: crate::models::LINK_LIMIT,
        });
    } else {
        suggest.update_slash(doc, typed_slash);
    }
}

pub(crate) fn apply_core_event(
    event: CoreEvent,
    bus: &CoreBusRef,
    state: &AppStateRef,
    editor: &ActiveEditorRef,
    suggest: &EditorSuggestionRef,
    nav: &NavPathRef,
) {
    match event {
        CoreEvent::JournalStreamLoaded {
            days,
            has_more_older,
            replace,
        } => {
            editor.release_closed_pages();
            for day in &days {
                editor.refresh(&day.page.name, &day.blocks);
            }
            // A new day's query can omit yesterday while its first edit is still local.
            let draft = editor.active().and_then(|session| {
                let doc = session.borrow();
                (doc.key.excerpt.is_none() && (doc.dirty() || doc.preedit.is_some()))
                    .then(|| doc.key.page.clone())
            });
            state.apply_journal_stream(days, has_more_older, replace, draft.as_deref());
        }
        CoreEvent::PageLoaded(data) => {
            editor.release_closed_pages();
            editor.refresh(&data.page.name, &data.blocks);
            let expected = expected_page_name(nav);
            if !expected
                .as_deref()
                .is_some_and(|name| state.view_matches_expected_page(&data, name))
            {
                return;
            }
            // Keep the current editor mounted even if the last link is removed.
            // FinishExcerpt reloads the target after the final queued write.
            if !editor.refresh_backlinks(&data.backlinks, &data.retained_blocks) {
                return;
            }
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
        CoreEvent::DocumentSaved { sequence } => {
            if let Some(key) = editor.acknowledge(sequence, true)
                && key.excerpt.is_none()
                && let Some(page_name) = expected_page_name(nav)
            {
                bus.send(CoreCmd::LoadPage { page_name });
            }
        }
        CoreEvent::DocumentSaveFailed { sequence, message } => {
            editor.acknowledge(sequence, false);
            state.show_toast(ToastTone::Error, message, None, 4500);
        }
        CoreEvent::BlockSaveFailed { message, .. } => {
            state.show_toast(ToastTone::Error, message, None, 4500)
        }
        CoreEvent::BlockSaved { block, .. } => {
            if let Some(page_name) = expected_page_name(nav) {
                bus.send(CoreCmd::LoadPage {
                    page_name: page_name.clone(),
                });
                if block.page_name != page_name {
                    bus.send(CoreCmd::LoadUnlinkedMentions { page_name });
                }
            }
        }
        CoreEvent::BlockSplit { .. } | CoreEvent::BlocksMerged { .. } => {
            if let Some(page_name) = expected_page_name(nav) {
                bus.send(CoreCmd::LoadPage { page_name });
            }
        }
        CoreEvent::BlockDeleted {
            page_name: deleted_from,
            ..
        } => {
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
        CoreEvent::GraphLoaded(result) => match result {
            Ok(graph) => state.set_graph(GraphStatus::Ready(graph.into())),
            Err(message) => {
                eprintln!("Loading page graph failed: {message}");
                state.set_graph(GraphStatus::Failed);
            }
        },
        CoreEvent::SidebarDataLoaded {
            focus_day,
            day_pages,
            all_pages,
            on_this_day,
            recent_refactors,
        } => {
            state.apply_sidebar_data(
                focus_day,
                day_pages,
                all_pages,
                on_this_day,
                recent_refactors,
            );
        }
        CoreEvent::RefactorPreviewReady { action, preview } => {
            state.set_pending_refactor(action, preview);
        }
        CoreEvent::RefactorCompleted { result } => {
            state.clear_pending_refactor();
            state.close_page_settings();
            state.show_toast(
                ToastTone::Success,
                result.summary,
                Some(result.log_id),
                5000,
            );
            if let Some(page_name) = expected_page_name(nav) {
                if result.renamed_from.as_deref() == Some(page_name.as_str())
                    && let Some(target_name) = result.renamed_to
                {
                    let _ = nav.pop();
                    let _ = nav.push(Route::Page(target_name.clone()));
                    state.sync_active_page_with_route(Some(&target_name));
                    bus.send(CoreCmd::OpenPage {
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
        } => {
            state.show_toast(
                ToastTone::Success,
                format!("已导出 {file_count} 个页面至 {}", output_dir.display()),
                None,
                5000,
            );
        }
        CoreEvent::DemoDataSeeded => {
            state.show_toast(
                ToastTone::Info,
                "已载入入门示例".to_string(),
                None,
                3500,
            );
        }
        CoreEvent::PageDeleted {
            page_id,
            page_name,
            unwrapped_links,
        } => {
            editor.forget(Some(&page_name));
            state.on_page_deleted(page_id, &page_name);
            let viewing_deleted = expected_page_name(nav).as_deref() == Some(page_name.as_str());
            if viewing_deleted {
                editor.exit_inline_edit();
                suggest.close();
                let _ = nav.pop();
                let next_target = expected_page_name(nav);
                state.sync_active_page_with_route(next_target.as_deref());
                if let Some(next_page) = next_target {
                    bus.send(CoreCmd::OpenPage {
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
            let detail = if unwrapped_links > 0 {
                format!("已删除页面「{page_name}」（已将 {unwrapped_links} 处引用转为普通文字）")
            } else {
                format!("已删除页面「{page_name}」")
            };
            state.show_toast(ToastTone::Success, detail, None, 4000);
        }
        CoreEvent::AllDataCleared { deleted_pages } => {
            editor.exit_inline_edit();
            suggest.close();
            editor.forget(None);
            state.on_all_data_cleared();
            if expected_page_name(nav).is_some() {
                let _ = nav.clear();
            }
            state.show_toast(
                ToastTone::Success,
                format!("已清空 {deleted_pages} 个页面"),
                None,
                4000,
            );
        }
        CoreEvent::Error { message } => {
            state.show_toast(ToastTone::Error, message, None, 4500);
        }
    }
}

pub fn flush_and_exit_editor(
    bus: &CoreBusRef,
    editor: &ActiveEditorRef,
    suggest: &EditorSuggestionRef,
) {
    suggest.close();
    for cmd in editor.poll_saves(u32::MAX) {
        bus.send(cmd);
    }
    if let Some(cmd) = editor.finish_excerpt() {
        bus.send(cmd);
    }
    editor.exit_inline_edit();
}

/// Append a hashtag link (falling back to a wikilink when the page name cannot be a hashtag)
/// onto a retained backlink excerpt and save immediately, reusing the block's own editor session.
pub fn append_backlink_to_page(
    bus: &CoreBusRef,
    editor: &ActiveEditorRef,
    suggest: &EditorSuggestionRef,
    key: DocumentKey,
    fallback_content: String,
    target_page: String,
) {
    let is_active = editor.active().is_some_and(|doc| doc.borrow().key == key);
    if !is_active {
        flush_and_exit_editor(bus, editor, suggest);
    }
    let session = editor.session(key.clone(), fallback_content);
    {
        let mut doc = session.borrow_mut();
        let text = doc.text();
        let trimmed_end = text.trim_end_matches([' ', '\t']);
        let link = format_hashtag_or_wikilink(&target_page);
        let addition = if trimmed_end.is_empty() || trimmed_end.ends_with('\n') {
            link
        } else {
            format!(" {link}")
        };
        let start = trimmed_end.len();
        let end = text.len();
        doc.edit(start..end, &addition, start + addition.len());
    }
    for cmd in editor.poll_saves(u32::MAX) {
        bus.send(cmd);
    }
    if is_active {
        bus.send(CoreCmd::LoadPage {
            page_name: target_page,
        });
    } else if let Some(block_id) = key.excerpt {
        bus.send(CoreCmd::FinishExcerpt {
            block_id,
            target_page,
        });
    }
}

#[event]
pub fn on_host_focus_changed(
    ev: event!(HostFocusChanged),
    bus: model!(CoreBus),
    state: model!(AppState),
) {
    if ev.focused
        && let Some(day) = state.journal_today()
        && day != today_journal_day()
    {
        bus.send(CoreCmd::RefreshJournalDate);
    }
}

/// Application lifecycle Quit handler: flushes any unsaved inline editor draft to the
/// background SQLite worker before `SuWorkerHandle` sends `CoreCmd::Shutdown` and joins.
#[event]
pub fn on_app_quit(
    _ev: event!(mirui::input::event::lifecycle::Quit),
    bus: model!(CoreBus),
    editor: model!(ActiveEditor),
    suggest: model!(EditorSuggestion),
) {
    flush_and_exit_editor(bus, editor, suggest);
}

/// Insert a chosen autocomplete candidate into the active block draft and return
/// the new UTF-8 byte offset right at the end of the inserted link/tag.
pub fn accept_suggest_candidate(
    editor: &ActiveEditorRef,
    suggest: &EditorSuggestionRef,
    page_name: &str,
) -> usize {
    let Some((mode, range)) = suggest.link_target() else {
        return editor.cursor_byte();
    };
    let start = range.start;
    let text = editor.edit_draft_text();
    let end = completion_replace_end(mode, &text, range.end);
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
    suggest: model!(EditorSuggestion),
    prefs: model!(UiPrefs),
    nav: model!(NavigationPath<Route>),
) {
    match ev.action {
        "su.search" => {
            open_workspace_route(bus, nav, editor, suggest, Route::Search);
        }
        "su.toggle_sidebar" => {
            prefs.toggle_sidebar();
        }
        "su.settings" => {
            open_workspace_route(bus, nav, editor, suggest, Route::Settings);
        }
        _ => {}
    }
}

/// Navigate to a top-level workspace tool route,
/// replacing another active tool route so sidebar switching keeps the stack clean.
pub fn open_workspace_route(
    bus: &CoreBusRef,
    nav: &NavPathRef,
    editor: &ActiveEditorRef,
    suggest: &EditorSuggestionRef,
    route: Route,
) {
    if nav.top().as_ref() == Some(&route) {
        return;
    }
    flush_and_exit_editor(bus, editor, suggest);
    if matches!(
        nav.top(),
        Some(Route::Search | Route::AllPages | Route::Graph | Route::Settings)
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
    suggest: &EditorSuggestionRef,
    page_name: String,
) {
    let trimmed = page_name.trim().to_string();
    if trimmed.is_empty() {
        return;
    }
    flush_and_exit_editor(bus, editor, suggest);
    let _ = nav.push(Route::Page(trimmed.clone()));
    bus.send(CoreCmd::OpenPage { page_name: trimmed });
}

/// Pop the top route and load the newly exposed destination so header and body stay in sync.
pub fn navigate_back(
    bus: &CoreBusRef,
    state: &AppStateRef,
    nav: &NavPathRef,
    editor: &ActiveEditorRef,
    suggest: &EditorSuggestionRef,
    prefs: &UiPrefsRef,
) {
    flush_and_exit_editor(bus, editor, suggest);
    let _ = nav.pop();
    let target = expected_page_name(nav);
    state.sync_active_page_with_route(target.as_deref());
    match target {
        Some(page_name) => {
            bus.send(CoreCmd::OpenPage { page_name });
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
    suggest: &EditorSuggestionRef,
    prefs: &UiPrefsRef,
) {
    flush_and_exit_editor(bus, editor, suggest);
    let _ = nav.clear();
    state.set_scroll_to_top(true);
    state.clear_active_page();
    bus.send(CoreCmd::LoadJournalStream {
        limit_days: usize::from(prefs.journal_days_limit()),
    });
    bus.send(CoreCmd::LoadSidebarData {
        focus_day: today_journal_day(),
    });
}
