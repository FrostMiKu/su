mod editor;
mod items;
mod prefs;
mod state;
mod trigger;

pub use editor::{ActiveEditor, ActiveEditorHandle, LinkSuggest, LinkSuggestHandle};
pub use items::{NAV_PATH_CAPACITY, Route};
pub use prefs::UiPrefs;
#[cfg(test)]
pub use prefs::UiPrefsHandle;
pub use state::{AppState, AppStateHandle, page_view_matches_route};
pub use trigger::{detect_trigger, format_completion};

use mirui::core::model::BindType;
use mirui::ui::widgets::navigation::NavigationPath;

use crate::bridge::CoreBusHandle;

pub type CoreBusRef = CoreBusHandle;
pub type AppStateRef = AppStateHandle;
pub type ActiveEditorRef = ActiveEditorHandle;
pub type LinkSuggestRef = LinkSuggestHandle;
pub type NavPathRef = <NavigationPath<Route> as BindType>::Shared;
