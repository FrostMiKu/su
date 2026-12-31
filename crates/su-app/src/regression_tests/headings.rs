use super::{HeadlessHarness, PageEditor, TEST_W, mouse_click, snapshot, text_rect, text_rects};
use crate::views::page::outline::HeadingTick;
use crate::views::toolbar::DocumentScroll;
use mirui::input::event::input::{KeyModifiers, PointerKind};
use mirui::input::event::scroll::ScrollOffset;
use mirui::prelude::*;
use mirui::surface::InputEvent;
use mirui::ui::Parent;

const PAGE: &str = "阅读笔记";

fn settle(h: &mut HeadlessHarness) {
    for _ in 0..4 {
        h.app.try_step().unwrap();
    }
    h.app.render().unwrap();
    assert!(h.app.last_text_layout_failure().is_none());
}

fn detail(source: &str) -> HeadlessHarness {
    let mut h = HeadlessHarness::new(false);
    h.create_block(PAGE, source);
    h.open_detail(PAGE);
    settle(&mut h);
    h
}

fn ticks(h: &HeadlessHarness) -> Vec<Rect> {
    let mut ticks: Vec<_> = h
        .app
        .world
        .query::<HeadingTick>()
        .iter()
        .filter(|(node, _)| !mirui::ui::branch::is_hidden_in_tree(&h.app.world, *node))
        .filter_map(|(node, _)| {
            let mut r = h.app.rect_of(node)?;
            let mut parent = node;
            while let Some(p) = h.app.world.get::<Parent>(parent) {
                parent = p.0;
                if let Some(offset) = h.app.world.get::<ScrollOffset>(parent) {
                    r.y -= offset.y;
                }
            }
            Some(r)
        })
        .filter(|r| r.w > Fixed::ZERO && r.h > Fixed::ZERO)
        .collect();
    ticks.sort_by_key(|r| r.y);
    ticks
}

fn viewport(h: &HeadlessHarness) -> Rect {
    h.app
        .world
        .query::<DocumentScroll>()
        .iter()
        .find(|(_, scroll)| scroll.0 == h.nav.len())
        .and_then(|(node, _)| h.app.rect_of(node))
        .unwrap()
}

fn hover(h: &mut HeadlessHarness, r: Rect) {
    h.app.send_input(InputEvent::PointerMove {
        x: r.x + r.w / 2,
        y: r.y + r.h / 2,
        kind: PointerKind::Mouse,
        id: 0,
    });
    settle(h);
}

fn scroll(h: &mut HeadlessHarness, area: Rect, dy: Fixed) {
    h.app.send_input(InputEvent::Wheel {
        x: area.x + area.w / 2,
        y: area.y + area.h / 2,
        dx: Fixed::ZERO,
        dy,
    });
    settle(h);
}

fn highlighted(h: &HeadlessHarness) -> Vec<usize> {
    // Sample the rendered marks, including the rail's own scroll offset.
    let color = h
        .app
        .world
        .resource::<Theme>()
        .unwrap()
        .resolve(ColorToken::Primary);
    let pixels = h.fb.borrow();
    ticks(h)
        .iter()
        .enumerate()
        .filter_map(|(index, mark)| {
            let y = (mark.y * 2 + mark.h).to_int();
            let x = (mark.x * 2 + mark.w).to_int();
            let byte = usize::try_from(y)
                .ok()?
                .checked_mul(TEST_W)?
                .checked_add(x as usize)?
                * 4;
            (pixels.get(byte..byte + 3)? == [color.r, color.g, color.b]).then_some(index)
        })
        .collect()
}

fn heading_y(h: &HeadlessHarness, line: usize) -> Fixed {
    let pages = h.app.world.query::<PageEditor>();
    let (_, page) = pages
        .iter()
        .find(|(_, p)| p.session.borrow().key.page == PAGE)
        .unwrap();
    let layout = page.layout.borrow();
    layout.origin.y + layout.rows[line].y
}

#[test]
fn hovered_tick_previews_the_title_and_duplicates_jump_to_their_own_rows() {
    let prose = "这一段包含足够长的文字，缩窄页面时会在不同位置换行。".repeat(5);
    let source = format!(
        "## 序章\n\n{prose}\n\n### **读书** [[笔记|摘录]]\n\n{prose}\n\n#### 序章\n\n{}",
        prose.repeat(6)
    );
    let mut h = detail(&source);
    let marks = ticks(&h);
    assert_eq!(marks.len(), 3, "{marks:?}");
    let view = viewport(&h);
    let middle = marks[1];
    assert!(
        (middle.y + middle.h / 2 - view.y - view.h / 2).abs() < Fixed::from_int(2),
        "{view:?} {marks:?}"
    );
    let right_gap = view.x + view.w - middle.x - middle.w;
    assert!(right_gap >= Fixed::from_int(16) && right_gap < Fixed::from_int(32));
    assert!(middle.w >= Fixed::from_int(32));
    assert_eq!(highlighted(&h), vec![0]);
    assert!(text_rects(&h, "读书 摘录").is_empty());
    hover(&mut h, middle);
    let tip = text_rect(&h, "读书 摘录");
    assert!(tip.x + tip.w < middle.x);
    assert_eq!(highlighted(&h), vec![0]);
    snapshot(&mut h, "headings");
    hover(&mut h, marks[2]);
    assert!(text_rects(&h, "读书 摘录").is_empty());
    text_rect(&h, "序章");
    h.prefs.set_body_font_size(19);
    settle(&mut h);
    for (mark, line) in [(marks[2], 8), (marks[0], 0), (marks[1], 4)] {
        mouse_click(&mut h.app, mark.x + mark.w / 2, mark.y + mark.h / 2);
        settle(&mut h);
        let y = heading_y(&h, line);
        assert!(
            y >= view.y && y < view.y + Fixed::from_int(32),
            "{line} {y:?} {view:?}"
        );
        assert_eq!(ticks(&h), marks);
        assert_eq!(highlighted(&h), vec![line / 4]);
    }
    hover(&mut h, view);
    assert!(text_rects(&h, "读书 摘录").is_empty());
    assert!(text_rects(&h, "序章").is_empty());
}

#[test]
fn live_headings_appear_and_disappear_with_edits_and_undo() {
    let mut h = detail("正文\n\n```md\n## 示例\n```\n\n#标签");
    assert!(ticks(&h).is_empty());
    let node = h.focus_page(PAGE, 0);
    h.type_text("### ");
    settle(&mut h);
    let marks = ticks(&h);
    assert_eq!(marks.len(), 1);
    hover(&mut h, marks[0]);
    text_rect(&h, "正文");
    mouse_click(
        &mut h.app,
        marks[0].x + marks[0].w / 2,
        marks[0].y + marks[0].h / 2,
    );
    settle(&mut h);
    assert_eq!(h.app.focused(), Some(node));
    assert_eq!(h.editor.cursor_byte(), 4);
    h.key(
        PhysicalKey::KeyZ,
        KeyModifiers {
            meta: true,
            ..Default::default()
        },
    );
    settle(&mut h);
    assert!(ticks(&h).is_empty());
    assert!(text_rects(&h, "正文").is_empty());
}

#[test]
fn only_the_page_body_contributes_ticks() {
    let mut h = HeadlessHarness::new(false);
    h.create_block(&su_core::model::today_page_name(), "## 今天");
    h.create_block(PAGE, "一段正文");
    h.create_block("其他页面", "### 转引 [[阅读笔记]]");
    h.create_block("阅读笔记/附录", "### 附录标题");
    assert!(h.wait_until(std::time::Duration::from_secs(3), |h| {
        h.state.has_journal_content()
    }));
    settle(&mut h);
    assert!(ticks(&h).is_empty());
    h.open_detail(PAGE);
    settle(&mut h);
    assert!(ticks(&h).is_empty());
    h.open_detail("其他页面");
    settle(&mut h);
    assert_eq!(ticks(&h).len(), 1);
    super::click_tool(&mut h, "返回");
    settle(&mut h);
    assert!(ticks(&h).is_empty());
}

#[test]
fn the_rail_stays_inside_the_viewport_for_long_documents() {
    let mut h = detail(
        &(1..=120)
            .map(|n| format!("## 第 {n} 章\n\n正文\n\n"))
            .collect::<String>(),
    );
    let view = viewport(&h);
    let marks = ticks(&h);
    assert_eq!(marks.len(), 120);
    let first = marks[0];
    assert!(first.y >= view.y, "{first:?} {view:?}");
    h.prefs.set_dark_mode(true);
    hover(&mut h, marks[10]);
    text_rect(&h, "第 11 章");
    snapshot(&mut h, "headings-dark");
    scroll(&mut h, first, Fixed::from_int(-1500));
    let last = *ticks(&h).last().unwrap();
    assert!(last.y + last.h < view.y + view.h, "{last:?} {view:?}");
    hover(&mut h, last);
    let tip = text_rect(&h, "第 120 章");
    assert!(
        (tip.y + tip.h / 2 - last.y - last.h / 2).abs() < Fixed::from_int(3),
        "{tip:?} {last:?}"
    );
    mouse_click(&mut h.app, last.x + last.w / 2, last.y + last.h / 2);
    settle(&mut h);
    let y = heading_y(&h, 119 * 4);
    assert!(y >= view.y && y < view.y + view.h);
    assert_eq!(highlighted(&h), vec![119]);
    hover(&mut h, view);
    scroll(&mut h, view, Fixed::from_int(16000));
    assert_eq!(highlighted(&h), vec![0]);
    scroll(&mut h, view, Fixed::from_int(-16000));
    assert_eq!(highlighted(&h), vec![119]);
}

#[test]
fn wheel_tracks_the_reading_position_in_both_directions_and_at_the_end() {
    let text = "正文。".repeat(560);
    let mut h = detail(&format!(
        "## 开篇\n\n{text}\n\n### 细节\n\n{text}\n\n#### 补充\n\n## 结语"
    ));
    let view = viewport(&h);
    let marks = ticks(&h);
    assert_eq!(marks.len(), 4);
    let middle = heading_y(&h, 4) - view.y;
    scroll(&mut h, view, -middle);
    assert_eq!(highlighted(&h), vec![1]);
    hover(&mut h, marks[3]);
    assert_eq!(highlighted(&h), vec![1]);
    text_rect(&h, "结语");
    snapshot(&mut h, "headings-scroll");
    hover(&mut h, view);
    scroll(&mut h, view, Fixed::from_int(-8000));
    assert_eq!(highlighted(&h), vec![3]);
    mouse_click(
        &mut h.app,
        marks[2].x + marks[2].w / 2,
        marks[2].y + marks[2].h / 2,
    );
    settle(&mut h);
    assert_eq!(highlighted(&h), vec![2]);
    scroll(&mut h, view, Fixed::from_int(120));
    assert_eq!(highlighted(&h), vec![1]);
    scroll(&mut h, view, Fixed::from_int(8000));
    assert_eq!(highlighted(&h), vec![0]);
    mouse_click(
        &mut h.app,
        marks[2].x + marks[2].w / 2,
        marks[2].y + marks[2].h / 2,
    );
    settle(&mut h);
    assert_eq!(highlighted(&h), vec![2]);
}
