//! Native titlebar integration. MirUI remains the owner of every toolbar control.
pub const TOOLBAR_HEIGHT: i32 = 52;
pub const MIN_WINDOW_WIDTH: u16 = 660;
pub const WINDOW_TITLE: &str = "溯 · Su";

#[mirui::component]
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ToolbarControl {
    pub label: &'static str,
    shortcut: Option<&'static str>,
}

impl ToolbarControl {
    pub const fn new(label: &'static str) -> Self {
        Self {
            label,
            shortcut: None,
        }
    }

    pub const fn shortcut(mut self, shortcut: &'static str) -> Self {
        self.shortcut = Some(shortcut);
        self
    }
}

#[mirui::component]
#[derive(Clone, Copy)]
pub struct SidebarPane;

#[cfg(target_os = "macos")]
pub use mac::Titlebar;

#[cfg(target_os = "macos")]
mod mac {
    use super::*;
    use crate::models::AppStateHandle;
    use mirui::app::plugin::{Plugin, PluginContext};
    use mirui::ecs::World;
    use mirui::prelude::*;
    use mirui::ui::ComputedRect;
    use mirui::ui::branch::is_hidden_in_tree;
    use mirui::ui::widgets::popover::Popover;
    use std::ffi::{CString, c_char};

    #[repr(C)]
    struct Control {
        x: f32,
        y: f32,
        width: f32,
        height: f32,
        tip: *const c_char,
    }

    unsafe extern "C" {
        fn su_install_titlebar(title: *const c_char, height: f32) -> bool;
        fn su_update_titlebar(controls: *const Control, count: usize, blocked: bool);
    }

    /// Synchronizes AppKit hit regions with the finished layout.
    ///
    /// **Inserts**
    /// - hooks: `build`, `post_render`
    pub struct Titlebar {
        state: AppStateHandle,
        prev: Vec<(Rect, ToolbarControl)>,
        next: Vec<(Rect, ToolbarControl)>,
        blocked: bool,
    }

    impl Titlebar {
        pub fn new(state: AppStateHandle) -> Self {
            Self {
                state,
                prev: Vec::new(),
                next: Vec::new(),
                blocked: false,
            }
        }
    }

    impl Plugin for Titlebar {
        fn build(&mut self, _: &mut PluginContext<'_>) {
            let name = CString::new(WINDOW_TITLE).unwrap();
            // The Softbuffer build callback runs on the AppKit thread after creating the window.
            if !unsafe { su_install_titlebar(name.as_ptr(), TOOLBAR_HEIGHT as f32) } {
                eprintln!("Su: could not attach to the workspace window");
            }
        }

        fn post_render(&mut self, world: &mut World, _: Option<u64>) {
            self.next.clear();
            for (entity, control) in world.query::<ToolbarControl>().iter() {
                if let Some(&ComputedRect(r)) = world.get::<ComputedRect>(entity)
                    && !is_hidden_in_tree(world, entity)
                    && r.w > Fixed::ZERO
                    && r.h > Fixed::ZERO
                {
                    self.next.push((r, *control));
                }
            }
            // Keep SplitPane's resize handle active all the way to the top edge.
            for (entity, _) in world.query::<SidebarPane>().iter() {
                if let Some(&ComputedRect(r)) = world.get::<ComputedRect>(entity)
                    && !is_hidden_in_tree(world, entity)
                {
                    let handle = Rect::new(
                        r.x + r.w,
                        r.y,
                        Fixed::from_int(crate::views::SIDEBAR_HANDLE_SIZE),
                        Fixed::from_int(TOOLBAR_HEIGHT),
                    );
                    self.next.push((handle, ToolbarControl::new("")));
                }
            }
            let blocked = world
                .query::<Popover>()
                .iter()
                .any(|(e, _)| !is_hidden_in_tree(world, e))
                || self.state.pending_danger().is_some()
                || self.state.pending_refactor().is_some()
                || self.state.page_settings_open()
                || self.state.subpage_creator_open();
            if self.prev == self.next && self.blocked == blocked {
                return;
            }
            self.blocked = blocked;
            std::mem::swap(&mut self.prev, &mut self.next);
            let tips: Vec<_> = self
                .prev
                .iter()
                .map(|(_, control)| {
                    match control.shortcut {
                        Some(key) => CString::new(format!("{}  {key}", control.label)),
                        None => CString::new(control.label),
                    }
                    .expect("toolbar labels are valid C strings")
                })
                .collect();
            let items: Vec<_> = self
                .prev
                .iter()
                .zip(&tips)
                .map(|((r, _), tip)| Control {
                    x: r.x.to_f32(),
                    y: r.y.to_f32(),
                    width: r.w.to_f32(),
                    height: r.h.to_f32(),
                    tip: tip.as_ptr(),
                })
                .collect();
            // AppKit copies the rectangles and strings before returning to the render loop.
            unsafe { su_update_titlebar(items.as_ptr(), items.len(), blocked) };
        }
    }
}
