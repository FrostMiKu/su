//! Screen-space positioning shared by the selection toolbar and hyperlink form.
use crate::models::{ActiveEditorRef, SelectionBar};
use mirui::prelude::*;
use mirui::ui::ComputedRect;
use mirui::ui::widgets::popover::{Placement, Popover, compute_placement};

const GAP: Fixed = Fixed::from_int(6);

/// Only the selection identifies a popover. Scrolling changes its anchor in place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SelectionAnchor {
    pub bar: SelectionBar,
    bounds: Rect,
    viewport: Rect,
}

impl SelectionAnchor {
    pub fn new(
        bar: SelectionBar,
        mut bounds: Rect,
        origin: Point,
        viewport: Rect,
        pin: bool,
    ) -> Option<Self> {
        bounds.x += origin.x;
        bounds.y += origin.y;
        let bounds = match bounds.intersect(&viewport) {
            Some(visible) => visible,
            None if pin => {
                // Keep an open input at the nearest edge until its selection returns.
                let y = bounds.y.clamp(viewport.y, viewport.y + viewport.h);
                Rect::new(bounds.x, y, bounds.w, Fixed::ZERO)
            }
            None => return None,
        };
        Some(Self {
            bar,
            bounds,
            viewport,
        })
    }

    pub fn popover(self, width: i32, height: i32) -> Popover {
        self.place(Fixed::from_int(width), Fixed::from_int(height))
    }

    fn place(self, width: Fixed, height: Fixed) -> Popover {
        let mut viewport = self.viewport;
        let inset = GAP.min(((viewport.w - width) / 2).max(Fixed::ZERO));
        viewport.x += inset;
        viewport.w -= inset * 2;
        let (point, _) = compute_placement(
            self.bounds,
            width,
            height,
            viewport,
            Placement::TopCenter,
            GAP,
            true,
            true,
        );
        // The document viewport already accounts for the sidebar and header.
        Popover::at_point(point).with_flip(false)
    }
}

#[mirui::component]
#[derive(Clone)]
pub struct SelectionPopover(pub ActiveEditorRef);

/// Use measured dimensions after the first layout, including validation messages.
#[system(order = Normal, expect = SelectionPopover)]
pub fn sync_selection_popovers(popovers: query!(SelectionPopover, ComputedRect, mut Popover)) {
    for (owner, rect, mut popup) in popovers {
        let Some(anchor) = owner.0.selection_anchor() else {
            continue;
        };
        if rect.0.w > Fixed::ZERO && rect.0.h > Fixed::ZERO {
            let next = anchor.place(rect.0.w, rect.0.h).anchor;
            if popup.anchor != next {
                popup.anchor = next;
            }
        }
    }
}
