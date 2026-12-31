mod document;
pub use document::{BlockAction, Document, DocumentKey, Session};
mod editor;
mod items;
mod prefs;
mod state;
mod suggestion;
mod trigger;

#[cfg(test)]
pub use editor::AUTOSAVE_DEBOUNCE_MS;
pub use editor::{ActiveEditor, ActiveEditorHandle, SelectionBar};
pub use items::{
    GraphForces, NAV_PATH_CAPACITY, PageContextMenu, PageContextSource, PendingDangerAction, Route,
    SidebarPageEntry, ToolbarMenu, compose_subpage_name, page_leaf_heading,
    page_parent_breadcrumbs, relative_subpage_label,
};
#[cfg(test)]
pub use prefs::DEFAULT_BODY_FONT_SIZE;
pub use prefs::{
    JOURNAL_DAYS_PRESETS, MAX_BODY_FONT_SIZE, MIN_BODY_FONT_SIZE, UiPrefs, UiPrefsHandle,
};
pub use state::{AppState, AppStateHandle, GraphStatus};
pub use suggestion::{
    EditorSuggestion, EditorSuggestionHandle, LINK_LIMIT, LinkChoice, SuggestionMenu,
};
pub use trigger::{completion_marker, completion_replace_end, detect_trigger, format_completion};

use mirui::core::model::BindType;
use mirui::ui::widgets::navigation::NavigationPath;

use crate::bridge::CoreBusHandle;

pub type CoreBusRef = CoreBusHandle;
pub type AppStateRef = AppStateHandle;
pub type ActiveEditorRef = ActiveEditorHandle;
pub type EditorSuggestionRef = EditorSuggestionHandle;
pub type UiPrefsRef = UiPrefsHandle;
pub type NavPathRef = <NavigationPath<Route> as BindType>::Shared;
