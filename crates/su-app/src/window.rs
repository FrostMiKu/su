//! Window constants and shared native tooltip constructors.
//!
//! Native macOS/Windows/Linux integrated chrome, traffic-light positioning,
//! titlebar double-click behavior, and window dragging are handled directly by
//! MirUI's `WindowChrome`, `WindowChromeInsetsSignal`, and `WindowDragRegion`.
use mirui::prelude::Tooltip;
use mirui::ui::widgets::popover::Placement;

pub const TOOLBAR_HEIGHT: i32 = 52;
pub const MIN_WINDOW_WIDTH: u16 = 660;
pub const WINDOW_TITLE: &str = "溯 · Su";

pub fn toolbar_tooltip(label: &'static str, shortcut: Option<&'static str>) -> Tooltip {
    action_tooltip(label, shortcut).with_placement(Placement::BottomCenter)
}

pub fn action_tooltip(label: &'static str, shortcut: Option<&'static str>) -> Tooltip {
    match shortcut {
        Some(key) => Tooltip::new(format!("{label}  {key}")),
        None => Tooltip::const_new(label),
    }
}

#[cfg(test)]
pub fn tooltip_matches(tooltip: &Tooltip, label: &str) -> bool {
    let text = tooltip.text.as_ref();
    text == label
        || text
            .strip_prefix(label)
            .is_some_and(|rest| rest.starts_with("  "))
}
