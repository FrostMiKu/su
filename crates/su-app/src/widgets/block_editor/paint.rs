use super::selection_position::SelectionAnchor;
use super::{PageEditor, clipboard, drag::BlockPreview, input, keyboard, layout::Row};
use crate::models::{Document, SelectionBar};
use crate::theme::tokens;
use crate::views::rich_text::draw_layout;
use mirui::ecs::MonoClock;
use mirui::input::event::{focus::FocusState, scroll::ScrollOffset};
use mirui::prelude::*;
use mirui::render::command::DrawCommand;
use mirui::render::font::FontManager;
use mirui::ui::dirty::Dirty;
use mirui::ui::text_input::TextInputCaret;
use mirui::ui::view::PaintCtx;
use mirui::ui::{ComputedRect, FontSize, Parent};
use su_core::parser::LineMarker;

#[system(order=Normal)]
pub fn sync_editors(
    rows: query!(Entity, PageEditor, mut Style, mut TextInputCaret),
    rects: query!(ComputedRect),
    parents: query!(Parent),
    scrolls: query!(mut ScrollOffset),
    focus: res!(FocusState),
    clock: res!(optional MonoClock),
    fonts: res!(FontManager),
    commands: commands!(),
) {
    for (node, editor, mut style, mut caret) in rows {
        let Some(rect) = rects.get(node).map(|r| r.0).filter(|r| r.w > Fixed::ZERO) else {
            continue;
        };
        let mut layout = editor.layout.borrow_mut();
        if layout.generation == 0 {
            // Hover feedback belongs to the handle. Keep the page colors stable while typing.
            commands.remove::<mirui::ui::InteractionFeedback>(node);
        }
        let mut doc = editor.session.borrow_mut();
        if focus.focused.is_none() && editor.editor.requested_focus() == Some(node) {
            commands.focus(node);
        }
        let editing_link = editor
            .editor
            .hyperlink_form()
            .is_some_and(|bar| bar.node == node);
        let focused = focus.focused == Some(node) || editing_link;
        let size = match style.font_size {
            FontSize::Pixels(s) => s,
            _ => 15,
        };
        let now = clock.as_deref().map_or(0, |t| t.now_ns());
        if focused && (!layout.focused || layout.generation != doc.generation) {
            layout.blink_start = now;
        }
        let blink = (now.saturating_sub(layout.blink_start) / 500_000_000) % 2 == 0;
        let grips = (doc.key.excerpt.is_none()
            && (layout.generation != doc.generation
                || layout.focused != focused
                || layout.width != rect.w.to_int().max(80)
                || layout.size != size))
            .then(|| layout.grips.clone());
        let refresh = layout.refresh(&fonts, &doc, rect.w.to_int().max(80), size, focused);
        if refresh {
            let headers: Vec<_> = layout
                .rows
                .iter()
                .enumerate()
                .filter(|(_, row)| row.spec.marker == Some(LineMarker::FenceStart))
                .map(|(i, row)| {
                    (
                        i,
                        row.y.to_int()
                            + (row.height.to_int() - super::code_block::COPY_SIZE).max(0) / 2,
                        layout.width - super::code_block::COPY_SIZE - 6,
                    )
                })
                .collect();
            if editor.code_headers.with_untracked(|old| *old != headers) {
                editor.code_headers.set(headers);
            }
            let height = Dimension::px(layout.height.to_f32().ceil() as i32);
            if style.layout.height != height {
                style.layout.height = height;
            }
            if doc.key.excerpt.is_none() && grips.as_ref() != Some(&layout.grips) {
                editor
                    .editor
                    .update_grips(doc.key.clone(), layout.grips.clone());
            }
        }
        if refresh || (focused && layout.blink != blink) {
            layout.blink = blink;
            commands.insert(node, Dirty);
        }
        if !focused {
            continue;
        }
        let Some(local_caret) = layout.caret else {
            continue;
        };
        let mut pos = local_caret;
        pos.x += rect.x;
        pos.y += rect.y;
        let mut viewport = rect;
        let mut parent = node;
        while let Some(p) = parents.get(parent) {
            parent = p.0;
            if let Some(mut scroll) = scrolls.get(parent) {
                if !editing_link
                    && doc.reveal
                    && let Some(bounds) = rects.get(parent)
                {
                    let top = bounds.0.y + Fixed::from_int(12);
                    let bottom = bounds.0.y + bounds.0.h - Fixed::from_int(12);
                    let delta = (pos.y - scroll.y - top).min(Fixed::ZERO)
                        + (pos.y + pos.h - scroll.y - bottom).max(Fixed::ZERO);
                    if delta != Fixed::ZERO {
                        let max = (rect.y + layout.height - bounds.0.y - bounds.0.h
                            + Fixed::from_int(18))
                        .max(Fixed::ZERO);
                        scroll.y = (scroll.y + delta).clamp(Fixed::ZERO, max);
                    }
                    doc.reveal = false;
                }
                if let Some(bounds) = rects.get(parent) {
                    viewport = bounds.0;
                }
                pos.x -= scroll.x;
                pos.y -= scroll.y;
            }
        }
        let anchor = layout
            .selection_bounds
            .filter(|_| {
                doc.show_selection_bar
                    && editor.editor.focused_editor_entity() == Some(node)
                    && editor.editor.block_menu_target().is_none()
                    && !editor.suggest.open()
            })
            .and_then(|bounds| {
                SelectionAnchor::new(
                    SelectionBar {
                        node,
                        generation: doc.generation,
                    },
                    bounds,
                    Point::new(pos.x - local_caret.x, pos.y - local_caret.y),
                    viewport,
                    editing_link,
                )
            });
        if editor.editor.selection_anchor() != anchor {
            editor.editor.set_selection_anchor(anchor);
        }
        if caret.rect != Some(pos) {
            caret.rect = Some(pos);
        }
    }
}

pub(super) fn fill(
    paint: &mut PaintCtx<'_>,
    theme: &Theme,
    rect: Rect,
    token: ColorToken,
    opa: u8,
    radius: i32,
) {
    let color = ThemedColor::from(token).resolve_in(theme, paint.state());
    paint.draw(&DrawCommand::Fill {
        area: rect,
        transform: paint.transform(),
        quad: paint.quad(),
        color,
        radius: Fixed::from_int(radius),
        opa,
    });
}

#[mirui::view(
    component = PageEditor,
    name = "PageEditor",
    priority = 80,
    invalidation = Layout,
    input = (
        keyboard::key::callback(),
        input::committed::callback(),
        input::preedit::callback(),
        input::composition_end::callback(),
        input::tap::callback(),
        input::drag_start::callback(),
        input::drag_move::callback(),
        input::drag_end::callback(),
        input::drag_cancel::callback(),
        (
            clipboard::all::callback(),
            clipboard::inspect::callback(),
            clipboard::copy::callback(),
            clipboard::cut::callback(),
            clipboard::paste::callback(),
        ),
    ),
    systems = [sync_editors::system()]
)]
pub fn page_editor_render(
    node: entity!(),
    editor: component!(),
    previews: query!(BlockPreview),
    theme: res!(Theme),
    paint: paint!(),
) {
    let mut l = editor.layout.borrow_mut();
    let rect = paint.rect();
    let transform = paint.transform();
    l.origin = transform.apply_point(Point {
        x: rect.x,
        y: rect.y,
    });
    let doc = editor.session.borrow();
    let preview = previews.into_iter().next().copied().unwrap_or_default();
    let lifted = preview
        .lifted
        .filter(|(page, _)| *page == node)
        .and_then(|(_, i)| doc.syntax.blocks.get(i));
    let clip = paint.clip();
    let px = Fixed::from_int;
    if let Some(block) = lifted {
        let bounds = l.block_bounds(block);
        fill(
            paint,
            &theme,
            Rect::new(
                rect.x,
                rect.y + bounds.start,
                rect.w,
                bounds.end - bounds.start,
            ),
            tokens::NAV_ACTIVE,
            145,
            6,
        );
    }
    let first = l
        .rows
        .partition_point(|row| l.origin.y + row.y + row.height < clip.y);
    for row in &l.rows[first..] {
        if l.origin.y + row.y > clip.y + clip.h {
            break;
        }
        if lifted.is_some_and(|block| block.contains(&row.spec.source.start)) {
            continue;
        }
        paint_row(
            paint,
            &theme,
            row,
            rect,
            rect.y + row.y,
            (l.focused && lifted.is_none()).then_some(&doc),
        );
    }
    if lifted.is_none()
        && let Some(mut c) = l.caret
        && (l.blink || doc.preedit.is_some())
        && (doc.selection.is_empty() || doc.preedit.is_some())
    {
        c.x += rect.x;
        c.y += rect.y;
        c.w = Fixed::from_f32(1.5);
        fill(paint, &theme, c, ColorToken::Primary, 255, 0);
    }
    if lifted.is_none() && l.focused && doc.selection.is_empty() && doc.preedit.is_none() {
        paint.request_frame();
    }
    if let Some((_, slot)) = preview.target.filter(|(page, _)| *page == node) {
        let y = rect.y + l.drop_y(&doc, slot);
        fill(
            paint,
            &theme,
            Rect::new(rect.x, y - px(1), rect.w, px(2)),
            ColorToken::Primary,
            255,
            1,
        );
        fill(
            paint,
            &theme,
            Rect::new(rect.x, y - px(3), px(6), px(6)),
            ColorToken::Primary,
            255,
            3,
        );
    }
}

pub(super) fn paint_row(
    paint: &mut PaintCtx<'_>,
    theme: &Theme,
    row: &Row,
    rect: Rect,
    y: Fixed,
    selection: Option<&Document>,
) {
    let transform = paint.transform();
    let px = Fixed::from_int;
    let spec = &row.spec;
    let area = Rect::new(rect.x, y, rect.w, row.height);
    let hidden = row.raw.is_none();
    if spec.code {
        let top = spec.marker == Some(LineMarker::FenceStart);
        let bottom = spec.marker == Some(LineMarker::FenceEnd);
        if top || bottom {
            fill(paint, theme, area, tokens::CODE_BG, 255, 5);
            let half = row.height / 2;
            let square = Rect::new(
                rect.x,
                if top { y + half } else { y },
                rect.w,
                row.height - half,
            );
            fill(paint, theme, square, tokens::CODE_BG, 255, 0);
        } else {
            fill(paint, theme, area, tokens::CODE_BG, 255, 0);
        }
    }
    if hidden {
        if !spec.code && (spec.quote > 0 || spec.table_header) {
            fill(paint, theme, area, tokens::CARD_BG, 255, 2);
        }
        for level in 0..spec.quote {
            fill(
                paint,
                theme,
                Rect::new(rect.x + px(level as i32 * 16), y, px(3), row.height),
                tokens::THREAD,
                255,
                1,
            );
        }
        if matches!(
            spec.marker,
            Some(LineMarker::Rule | LineMarker::TableDivider)
        ) {
            fill(
                paint,
                theme,
                Rect::new(rect.x, y + row.height / 2, rect.w, Fixed::ONE),
                tokens::THREAD,
                255,
                0,
            );
        }
        if let Some(LineMarker::Task { checked, .. }) = spec.marker {
            let left = rect.x + row.cells[0].x - px(21);
            let top = y + px(5);
            fill(
                paint,
                theme,
                Rect::new(left, top, px(15), px(15)),
                if checked {
                    ColorToken::Primary
                } else {
                    tokens::THREAD
                },
                255,
                4,
            );
            if checked {
                let color = theme.resolve(ColorToken::OnPrimary);
                for ((a, b), (c, d)) in [((3, 7), (6, 10)), ((6, 10), (12, 4))] {
                    paint.draw(&DrawCommand::Line {
                        p1: Point::new(left + px(a), top + px(b)),
                        p2: Point::new(left + px(c), top + px(d)),
                        transform,
                        color,
                        width: px(2),
                        opa: 255,
                    });
                }
            } else {
                fill(
                    paint,
                    theme,
                    Rect::new(left + px(1), top + px(1), px(13), px(13)),
                    tokens::INPUT_BG,
                    255,
                    3,
                );
            }
        }
        if !spec.cells.is_empty() {
            fill(
                paint,
                theme,
                Rect::new(rect.x + rect.w - Fixed::ONE, y, Fixed::ONE, row.height),
                tokens::HAIRLINE,
                255,
                0,
            );
        }
        if let Some(label) = &row.label {
            draw_layout(
                paint,
                theme,
                label,
                Rect::new(
                    rect.x + row.cells[0].x - px(21),
                    y + px(2),
                    px(21),
                    row.height,
                ),
            );
        }
    }
    for cell in &row.cells {
        let x = rect.x + cell.x;
        let top = y + px(2);
        let text = &cell.layout;
        if hidden && !spec.cells.is_empty() {
            fill(
                paint,
                theme,
                Rect::new(x - px(5), y, Fixed::ONE, row.height),
                tokens::HAIRLINE,
                255,
                0,
            );
            fill(
                paint,
                theme,
                Rect::new(
                    x - px(5),
                    y + row.height - Fixed::ONE,
                    cell.width + px(10),
                    Fixed::ONE,
                ),
                tokens::HAIRLINE,
                255,
                0,
            );
        }
        draw_layout(
            paint,
            theme,
            text,
            Rect::new(x, top, cell.width, row.height),
        );
        let Some(doc) = selection.filter(|_| !row.placeholder) else {
            continue;
        };
        let selection = doc.selection.range();
        let composing = doc.preedit.is_some() && !hidden;
        let range = if let Some((preview, _)) = doc.preedit.as_ref().filter(|_| composing) {
            selection.start..selection.start + preview.len()
        } else {
            selection.clone()
        };
        if range.is_empty() || range.end <= spec.source.start || range.start > spec.source.end {
            continue;
        }
        let h = text.line_height;
        let mut draw = |area| {
            fill(
                paint,
                theme,
                area,
                ColorToken::Primary,
                if composing { 255 } else { 60 },
                0,
            )
        };
        cell.selection_rects(&range, top, |mut area| {
            area.x += rect.x;
            if composing {
                area.y += area.h - Fixed::ONE;
                area.h = Fixed::ONE;
            }
            draw(area);
        });
        if range.end > spec.source.end && !composing && spec.cells.is_empty() {
            let end = cell.caret(spec.source.end);
            draw(Rect::new(
                rect.x + end.x,
                top + end.y,
                px(5),
                h.min(row.height),
            ));
        }
    }
}
