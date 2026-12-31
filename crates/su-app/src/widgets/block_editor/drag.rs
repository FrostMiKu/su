use super::{
    PageEditor,
    handle::{BLOCK_DRAG_GROUP, BLOCK_GUTTER_WIDTH, Grip},
    page_for,
    paint::{fill, paint_row},
};
use crate::models::BlockAction;
use crate::theme::tokens;
use crate::widgets::lucide::{Lucide, LucideIcon};
use mirui::prelude::*;
use mirui::ui::{IgnoreHitTest, Parent, dirty::Dirty};

/// A single non-interactive overlay spans both the journal and the page view.
/// The source still owns the shaped lines and retains its space until drop.
#[mirui::component]
#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct BlockPreview {
    pub lifted: Option<(Entity, usize)>,
    pub target: Option<(Entity, usize)>,
}

const SHADOW: i32 = 9;
const INSET: i32 = 5;
const LEFT: i32 = SHADOW + BLOCK_GUTTER_WIDTH;
const TOP: i32 = SHADOW + INSET;

#[compose]
pub fn block_preview() -> Entity {
    ui! {
        View (
            position: Position::Absolute,
            left: 0, top: 0, width: 0, height: 0,
            clip_children: true
        ) [IgnoreHitTest, BlockPreview::default()] {
            View (
                position: Position::Absolute,
                left: SHADOW + 5,
                top: TOP + 4,
                frame: 14
            ) [IgnoreHitTest, LucideIcon::new(Lucide::GripVertical, tokens::TEXT_FAINT).with_stroke(1.9)]
        }
    }
}

#[system(order=Normal)]
fn sync_preview(
    previews: query!(Entity, mut BlockPreview, mut Style),
    grips: query!(Grip),
    parents: query!(Parent),
    editors: query!(PageEditor),
    drag: res!(DragDropState),
    commands: commands!(),
) {
    let active = drag.active().filter(|d| d.group == BLOCK_DRAG_GROUP);
    let (next, bounds) = active
        .and_then(|drag| {
            let grip = grips.get(drag.source)?.0?;
            let page = grip.page;
            let editor = editors.get(page)?;
            let l = editor.layout.borrow();
            let doc = editor.session.borrow();
            let index = drag.payload as usize;
            let block = doc.syntax.blocks.get(index)?;
            let span = l.block_bounds(block);
            let bounds = Rect::new(
                drag.x - grip.offset.x - Fixed::from_int(LEFT),
                drag.y - grip.offset.y - Fixed::from_int(TOP),
                grip.width + Fixed::from_int(LEFT + TOP),
                span.end - span.start + Fixed::from_int(2 * TOP),
            );
            let target = drag.hovered_target.and_then(|node| {
                let (node, e) = page_for(node, |n| parents.get(n), |n| editors.get(n))?;
                let slot = destination(editor, index, e, drag.y)?;
                Some((node, slot))
            });
            Some((
                BlockPreview {
                    lifted: Some((page, index)),
                    target,
                },
                bounds,
            ))
        })
        .unwrap_or((BlockPreview::default(), Rect::ZERO));
    for (node, mut preview, mut style) in previews {
        if next.lifted.is_none() && preview.lifted.is_none() {
            continue;
        }
        if *preview != next {
            for (old, new) in [(preview.lifted, next.lifted), (preview.target, next.target)] {
                if old != new {
                    for (page, _) in [old, new].into_iter().flatten() {
                        commands.insert(page, Dirty);
                    }
                }
            }
            *preview = next;
            commands.insert(node, Dirty);
        }
        let layout = &style.layout;
        if layout.left != Dimension::Px(bounds.x)
            || layout.top != Dimension::Px(bounds.y)
            || layout.width != Dimension::Px(bounds.w)
            || layout.height != Dimension::Px(bounds.h)
        {
            style.layout.left = Dimension::Px(bounds.x);
            style.layout.top = Dimension::Px(bounds.y);
            style.layout.width = Dimension::Px(bounds.w);
            style.layout.height = Dimension::Px(bounds.h);
        }
    }
}

#[mirui::view(
    component = BlockPreview,
    name = "BlockPreview",
    priority = 80,
    invalidation = Layout,
    systems = [sync_preview::system()]
)]
pub fn block_preview_render(
    preview: component!(),
    editors: query!(PageEditor),
    theme: res!(Theme),
    paint: paint!(),
) {
    let Some((page, index)) = preview.lifted else {
        return;
    };
    let Some(editor) = editors.get(page) else {
        return;
    };
    let doc = editor.session.borrow();
    let Some(block) = doc.syntax.blocks.get(index) else {
        return;
    };
    let l = editor.layout.borrow();
    let rows = &l.rows[l.block_rows(block)];
    let Some(first) = rows.first() else { return };
    let px = Fixed::from_int;
    let rect = paint.rect();
    let card = Rect::new(
        rect.x + px(SHADOW),
        rect.y + px(SHADOW),
        rect.w - px(2 * SHADOW),
        rect.h - px(2 * SHADOW),
    );
    for (spread, alpha) in [(6, 4), (4, 7), (2, 10), (1, 13)] {
        let d = px(spread);
        fill(
            paint,
            &theme,
            Rect::new(
                card.x - d,
                card.y - d + px(3),
                card.w + d * 2,
                card.h + d * 2,
            ),
            ColorToken::Shadow,
            alpha,
            8 + spread,
        );
    }
    fill(paint, &theme, card, tokens::THREAD, 255, 8);
    fill(
        paint,
        &theme,
        Rect::new(
            card.x + px(1),
            card.y + px(1),
            card.w - px(2),
            card.h - px(2),
        ),
        tokens::INPUT_BG,
        255,
        7,
    );
    // A wide table can cover the entire insertion line. Keep its position
    // visible at the two edges of the floating paper.
    if let Some((target, slot)) = preview.target
        && let Some(e) = editors.get(target)
    {
        let target = e.layout.borrow();
        let y = target.origin.y + target.drop_y(&e.session.borrow(), slot);
        if card.y <= y
            && y <= card.y + card.h
            && card.x <= target.origin.x
            && card.x + card.w >= target.origin.x + px(target.width)
        {
            for x in [card.x, card.x + card.w] {
                fill(
                    paint,
                    &theme,
                    Rect::new(x - px(4), y - px(2), px(8), px(4)),
                    ColorToken::Primary,
                    255,
                    2,
                );
            }
        }
    }
    let text = Rect::new(
        rect.x + px(LEFT),
        rect.y + px(TOP),
        rect.w - px(LEFT + TOP),
        rect.h - px(2 * TOP),
    );
    let clip = paint.clip();
    for row in rows {
        let y = text.y + (row.y - first.y);
        if y > clip.y + clip.h {
            break;
        }
        if y + row.height >= clip.y {
            paint_row(paint, &theme, row, text, y, None);
        }
    }
}

/// The preview and the committed drop must agree, including no-op positions.
fn destination(from: &PageEditor, index: usize, to: &PageEditor, y: Fixed) -> Option<usize> {
    let target = to.session.borrow();
    if target.key.excerpt.is_some() {
        return None;
    }
    let slot = to.layout.borrow().drop_slot(&target, y);
    if from.session.borrow().key == target.key && (slot == index || slot == index + 1) {
        return None;
    }
    Some(slot)
}

#[event]
pub fn dropped(
    node: entity!(),
    ev: event!(Dropped),
    grips: query!(Grip),
    parents: query!(Parent),
    editors: query!(PageEditor),
    commands: commands!(),
) {
    let Some(grip) = grips.get(ev.source).and_then(|g| g.0) else {
        return;
    };
    let Some(origin) = editors.get(grip.page) else {
        return;
    };
    let Some((node, e)) = page_for(node, |n| parents.get(n), |n| editors.get(n)) else {
        return;
    };
    let source = ev.payload as usize;
    let Some(slot) = destination(origin, source, e, ev.y) else {
        return;
    };
    let key = e.session.borrow().key.clone();
    if origin.session.borrow().key != key {
        for pending in e.editor.poll_saves(u32::MAX) {
            e.bus.send(pending);
        }
        let origin = origin.session.borrow();
        e.bus.send(su_core::model::CoreCmd::TransferBlock {
            from: origin.key.page.clone(),
            source: origin.text(),
            index: source,
            to: key.page,
            target: e.session.borrow().text(),
            slot,
        });
        return;
    }
    let dest = if slot > source { slot - 1 } else { slot };
    e.session
        .borrow_mut()
        .block_action(source, BlockAction::MoveTo(dest));
    commands.focus(node);
}
