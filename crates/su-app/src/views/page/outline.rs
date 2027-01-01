use super::TOP_INSET;
use crate::theme::tokens;
use crate::widgets::block_editor::PageEditor;
use mirui::input::event::scroll::{ScrollBounds, ScrollOffset};
use mirui::prelude::*;
use mirui::ui::ComputedRect;
use mirui::ui::widgets::popover::{DismissPolicy, Placement, Popover};
use mirui::ui::widgets::{ParagraphStyle, TextOverflow, TextStyle};
use std::{cell::Cell, rc::Rc};

const PITCH: i32 = 10;
const WIDTH: i32 = 36;
const RIGHT_MARGIN: i32 = 18;

#[mirui::component]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) struct HeadingTick {
    scroll: Entity,
    line: usize,
    title: String,
}

impl HeadingTick {
    // Use the same reading position for scroll tracking and navigation.
    fn target(&self, editor: &PageEditor, body: Rect, viewport: Rect) -> Option<Fixed> {
        let top = editor.line_top(self.line)?;
        Some(body.y - viewport.y + top - Fixed::from_int(TOP_INSET))
    }
}

#[mirui::component]
#[derive(Clone)]
pub(crate) struct PageOutline {
    editor: Rc<Cell<Option<Entity>>>,
    source: Option<(Entity, u64)>,
    ticks: Signal<Vec<HeadingTick>>,
    current: Signal<Option<usize>>,
    preview: Signal<Option<(Entity, String)>>,
    end_target: Option<usize>,
    was_at_end: bool,
}

impl PageOutline {
    pub(super) fn new(editor: Rc<Cell<Option<Entity>>>) -> Self {
        Self {
            editor,
            source: None,
            ticks: Signal::new(Vec::new()),
            current: Signal::new(None),
            preview: Signal::new(None),
            end_target: None,
            was_at_end: false,
        }
    }

    pub(super) fn content_padding(&self) -> Padding {
        let mut padding = Padding::hv_px(36, TOP_INSET);
        if self.ticks.with_untracked(|ticks| !ticks.is_empty()) {
            padding.right = Dimension::px(RIGHT_MARGIN + WIDTH + 2);
        }
        padding
    }

    fn update(&mut self, scroll: Entity, node: Entity, editor: &PageEditor) {
        let doc = editor.session.borrow();
        let source = Some((node, doc.generation));
        if self.source == source {
            return;
        }
        self.source = source;
        let ticks = doc
            .syntax
            .headings()
            .map(|(line, title)| HeadingTick {
                scroll,
                line,
                title: if title.trim().is_empty() {
                    "未命名标题".into()
                } else {
                    title
                },
            })
            .collect::<Vec<_>>();
        if self.ticks.with_untracked(|old| *old != ticks) {
            self.preview.set(None);
            self.end_target = None;
            self.ticks.set(ticks);
        }
    }

    fn current_line(
        &mut self,
        editor: &PageEditor,
        body: Rect,
        viewport: Rect,
        offset: ScrollOffset,
        bounds: ScrollBounds,
    ) -> Option<usize> {
        let at_end = offset.y + Fixed::ONE >= bounds.max_y;
        // A jump is applied after layout. Retain the requested line until the reader
        // scrolls away from the end, including the frame before the jump lands.
        if self.was_at_end && !at_end {
            self.end_target = None;
        }
        self.was_at_end = at_end;
        self.ticks.with_untracked(|ticks| {
            let first = ticks.first()?;
            // Several headings can share the same clamped scroll position at the end.
            if at_end && let Some(line) = self.end_target {
                return Some(line);
            }
            if at_end && bounds.max_y > Fixed::ONE {
                return ticks.last().map(|tick| tick.line);
            }
            let target = |tick: &HeadingTick| tick.target(editor, body, viewport);
            let count = ticks.partition_point(|tick| {
                target(tick).is_some_and(|top| top <= offset.y + Fixed::ONE)
            });
            if count == 0 && target(first)? > offset.y + viewport.h - Fixed::from_int(TOP_INSET) {
                return None;
            }
            Some(ticks[count.saturating_sub(1)].line)
        })
    }
}

#[system(order = Normal, expect = PageOutline)]
pub fn sync_heading_rail(
    pages: query!(
        Entity,
        mut PageOutline,
        ScrollOffset,
        ScrollBounds,
        ComputedRect,
        mut Style
    ),
    editors: query!(PageEditor, ComputedRect),
    marks: query!(Entity, HeadingTick),
    commands: commands!(),
) {
    let mut reveal = Vec::new();
    for (scroll, mut outline, offset, bounds, viewport, mut style) in pages {
        let Some((node, (editor, body))) = outline
            .editor
            .get()
            .and_then(|node| editors.get(node).map(|data| (node, data)))
        else {
            continue;
        };
        outline.update(scroll, node, editor);
        let padding = outline.content_padding();
        if style.layout.padding != padding {
            style.layout.padding = padding;
        }
        let current = outline.current_line(editor, body.0, viewport.0, *offset, *bounds);
        if outline.current.get_untracked() != current {
            outline.current.set(current);
            if let Some(line) = current {
                reveal.push((scroll, line));
            }
        }
    }
    if !reveal.is_empty() {
        for (mark, tick) in marks {
            if reveal.contains(&(tick.scroll, tick.line)) {
                commands.scroll_into(mark);
            }
        }
    }
}

#[event]
fn jump_to_heading(
    node: entity!(),
    ticks: query!(HeadingTick),
    pages: query!(mut PageOutline, ScrollBounds, ComputedRect),
    editors: query!(PageEditor, ComputedRect),
    commands: commands!(),
) {
    let Some(tick) = ticks.get(node) else { return };
    let Some((mut outline, bounds, viewport)) = pages.get(tick.scroll) else {
        return;
    };
    let Some((editor, body)) = outline.editor.get().and_then(|node| editors.get(node)) else {
        return;
    };
    let Some(y) = tick.target(editor, body.0, viewport.0) else {
        return;
    };
    outline.end_target = (y + Fixed::ONE >= bounds.max_y).then_some(tick.line);
    commands.scroll_to(tick.scroll, ScrollOffset { x: Fixed::ZERO, y });
}

#[compose]
pub(super) fn heading_rail(outline: PageOutline) -> Entity {
    let visible = outline.ticks.clone();
    let count = outline.ticks.clone();
    let ticks = outline.ticks.clone();
    let preview = outline.preview.clone();
    ui! {
        Column (
            style: StylePreset::OVERLAY,
            justify: JustifyContent::Center, align: AlignItems::FlexEnd,
            padding: (RIGHT_MARGIN, 36)
        ) {
            if ${ visible.with(|ticks| !ticks.is_empty()) } {
                Scroll (
                    width: WIDTH,
                    height: ${ Dimension::px(count.with(Vec::len) as i32 * PITCH) },
                    min_height: 0, shrink: 1
                ) [PointerFocus::Preserve] {
                    walk ${ ticks.get() } with tick by tick.clone() {
                        heading_tick(tick, outline.current.clone(), outline.preview.clone())
                    }
                }
            }
            walk ${ preview.get().into_iter().collect::<Vec<_>>() } with item by item.clone() {
                heading_preview(item.0, item.1)
            }
        }
    }
}

#[compose]
fn heading_tick(
    tick: HeadingTick,
    current: Signal<Option<usize>>,
    preview: Signal<Option<(Entity, String)>>,
) -> Entity {
    let title = tick.title.clone();
    let line = tick.line;
    let hovered = Signal::new(false);
    let wide = hovered.clone();
    let bright = hovered.clone();
    let active = current.clone();
    ui! {
        Row (
            width: WIDTH, height: PITCH, shrink: 0,
            justify: JustifyContent::FlexEnd, align: AlignItems::Center,
            padding: (6, 0)
        ) [tick, HitTarget, HoverCursor(CursorIcon::Pointer), PointerFocus::Preserve] {
            View (
                width: ${ Dimension::px(if wide.get() { 24 } else if active.get() == Some(line) { 20 } else { 14 }) },
                height: 2,
                border_radius: 1,
                bg_color: ${ if current.get() == Some(line) { ColorToken::Primary } else if bright.get() { ColorToken::OnSurface } else { tokens::THREAD } }
            )
        }
        on Tap(jump_to_heading::callback())
        on HoverChanged(|node: entity!(), ev: event!(HoverChanged)| {
            hovered.set(ev.hovered);
            if ev.hovered {
                preview.set(Some((node, title.clone())));
            } else if preview.with_untracked(|p| p.as_ref().is_some_and(|(n, _)| *n == node)) {
                preview.set(None);
            }
        })
    }
}

#[compose]
fn heading_preview(node: Entity, title: String) -> Entity {
    let anchor = Popover::at_entity(node)
        .with_placement(Placement::LeftCenter)
        .with_offset(Fixed::from_int(14))
        .with_dismiss(DismissPolicy::Manual);
    ui! {
        Column (
            width: 260, min_height: 42, padding: (12, 10),
            justify: JustifyContent::Center,
            bg_color: tokens::CARD_BG, border: (tokens::HAIRLINE, 1), border_radius: 13
        ) [anchor, PointerFocus::Preserve] {
            Text (
                title, width: Dimension::FULL, font_size: 13, text_color: ColorToken::OnSurface,
                paragraph: ParagraphStyle::new().with_text_style(TextStyle::PLAIN.bold())
                    .with_max_lines(4).with_overflow(TextOverflow::Ellipsis)
            )
        }
    }
}
