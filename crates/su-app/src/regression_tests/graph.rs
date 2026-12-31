use super::{HeadlessHarness, mouse_click, text_rect, text_rects};
use crate::{models::Route, views::graph::GraphCanvas};
use mirui::input::event::input::{PointerButton, PointerKind};
use mirui::prelude::*;
use mirui::surface::InputEvent;
use std::time::Duration;

fn click_label(h: &mut HeadlessHarness, name: &str) {
    let r = text_rect(h, name);
    mouse_click(&mut h.app, r.x + r.w / 2, r.y + r.h / 2);
}

fn open_graph(h: &mut HeadlessHarness) -> GraphCanvas {
    h.app.try_step().unwrap();
    h.app.render().unwrap();
    click_label(h, "关系图谱");
    assert_eq!(h.nav.top(), Some(Route::Graph));
    assert!(h.wait_until(Duration::from_secs(5), |h| matches!(
        h.state.graph(),
        crate::models::GraphStatus::Ready(_)
    )));
    let graph = h
        .app
        .world
        .query::<GraphCanvas>()
        .iter()
        .next()
        .unwrap()
        .1
        .clone();
    for _ in 0..90 {
        h.app.try_step().unwrap();
        if graph.settled() {
            break;
        }
    }
    h.app.render().unwrap();
    assert!(graph.settled());
    assert!(h.app.last_text_layout_failure().is_none());
    graph
}

fn snapshot(h: &mut HeadlessHarness, name: &str) {
    if let Ok(dir) = std::env::var("SU_GRAPH_SNAPSHOTS") {
        h.app.render().unwrap();
        std::fs::write(
            std::path::Path::new(&dir).join(format!("{name}.rgba")),
            &*h.fb.borrow(),
        )
        .unwrap();
    }
}

#[test]
fn graph_zoom_pan_drag_and_open_page() {
    let mut h = HeadlessHarness::new(true);
    assert!(
        h.wait_until(Duration::from_secs(5), |h| h.state.total_journal_blocks()
            > 0)
    );
    h.state.dismiss_toast();
    let graph = open_graph(&mut h);
    snapshot(&mut h, "graph");
    let center = graph.page_point("TODO").unwrap();
    h.app.send_input(InputEvent::PointerMove {
        x: center.x,
        y: center.y,
        kind: PointerKind::Mouse,
        id: 0,
    });
    h.app.try_step().unwrap();
    snapshot(&mut h, "graph-hover");
    let other = graph.page_point("阅读清单").unwrap();
    let p = |v| Fixed::from_int(v);
    h.app.send_input(InputEvent::Wheel {
        x: center.x,
        y: center.y,
        dx: Fixed::ZERO,
        dy: p(50),
    });
    h.app.try_step().unwrap();
    assert_ne!(graph.page_point("阅读清单"), Some(other));
    let after = graph.page_point("TODO").unwrap();
    assert!((after.x - center.x).abs() < p(1) && (after.y - center.y).abs() < p(1));

    let corner = Point::new(p(236), p(115));
    h.drag(corner, Point::new(corner.x + p(40), corner.y + p(25)));
    let moved = graph.page_point("TODO").unwrap();
    assert!((moved.x - center.x - p(40)).abs() < p(1));
    assert!((moved.y - center.y - p(25)).abs() < p(1));

    let dest = Point::new(moved.x - p(70), moved.y + p(35));
    h.begin_drag(moved, dest);
    let dragged = graph.page_point("TODO").unwrap();
    assert!((dragged.x - dest.x).abs() < p(1) && (dragged.y - dest.y).abs() < p(1));
    h.app.send_input(InputEvent::PointerUp {
        x: dest.x,
        y: dest.y,
        button: PointerButton::Primary,
        kind: PointerKind::Mouse,
        id: 0,
    });
    h.app.try_step().unwrap();
    assert_eq!(h.nav.top(), Some(Route::Graph));
    click_label(&mut h, "适应");
    for _ in 0..80 {
        h.app.try_step().unwrap();
        if graph.settled() {
            break;
        }
    }
    let at = graph.page_point("TODO").unwrap();
    mouse_click(&mut h.app, at.x, at.y);
    assert_eq!(h.nav.top(), Some(Route::Page("TODO".into())));
    assert!(h.wait_until(Duration::from_secs(5), |h| h.state.active_page().is_some()));
    h.focus_page("TODO", 0);
    h.type_text("[[新计划]] ");
    crate::bridge::navigate_back(&h.bus, &h.state, &h.nav, &h.editor, &h.suggest, &h.prefs);
    assert!(h.wait_until(Duration::from_secs(5), |_| {
        graph.page_point("新计划").is_some()
    }));
}

#[test]
fn graph_focus_and_search_show_direct_neighbors_only() {
    let mut h = HeadlessHarness::new(false);
    h.create_block("起点", "[[中转]]");
    h.create_block("中转", "[[终点]]");
    h.create_block("独立页面", "内容");
    assert!(h.wait_until(Duration::from_secs(5), |h| h.state.all_pages_len() >= 4));
    let graph = open_graph(&mut h);
    let at = graph.page_point("起点").unwrap();
    for down in [true, false] {
        let (button, kind, x, y, id) =
            (PointerButton::Secondary, PointerKind::Mouse, at.x, at.y, 0);
        h.app.send_input(if down {
            InputEvent::PointerDown {
                button,
                kind,
                x,
                y,
                id,
            }
        } else {
            InputEvent::PointerUp {
                button,
                kind,
                x,
                y,
                id,
            }
        });
        h.app.try_step().unwrap();
    }
    assert_eq!(h.nav.top(), Some(Route::Graph));
    assert!(graph.page_point("中转").is_some());
    assert!(graph.page_point("终点").is_none());
    assert!(graph.page_point("独立页面").is_none());
    snapshot(&mut h, "graph-local");
    click_label(&mut h, "退出聚焦");
    h.app.try_step().unwrap();
    assert!(graph.page_point("独立页面").is_some());
    let _ = h.state.graph_query().set_text("终点");
    h.app.try_step().unwrap();
    assert!(graph.page_point("中转").is_some());
    assert!(graph.page_point("终点").is_some());
    assert!(graph.page_point("起点").is_none());
}

#[test]
fn graph_layout_popover_preserves_view_and_consumes_outside_clicks() {
    let mut h = HeadlessHarness::new(true);
    assert!(
        h.wait_until(Duration::from_secs(5), |h| h.state.total_journal_blocks()
            > 0)
    );
    h.state.dismiss_toast();
    h.app.render().unwrap();
    assert!(text_rect(&h, "关系图谱").y < text_rect(&h, "全部页面").y);
    let graph = open_graph(&mut h);
    let positions = || ["阅读清单", "TODO"].map(|name| graph.page_point(name).unwrap());
    let start = positions();
    h.app.send_input(InputEvent::Wheel {
        x: start[0].x,
        y: start[0].y,
        dx: Fixed::ZERO,
        dy: Fixed::from_int(40),
    });
    h.app.try_step().unwrap();
    let zoomed = positions();
    assert_ne!(zoomed, start);
    click_label(&mut h, "布局");
    h.app.try_step().unwrap();
    let trigger = text_rect(&h, "布局");
    let slider = text_rect(&h, "中心引力");
    assert!(slider.y > trigger.y + trigger.h);
    assert_eq!(positions(), zoomed);
    h.key(PhysicalKey::Escape, Default::default());
    assert!(text_rects(&h, "中心引力").is_empty());
    assert_eq!(positions(), zoomed);

    click_label(&mut h, "布局");
    h.app.try_step().unwrap();
    assert!(!text_rects(&h, "中心引力").is_empty());
    mouse_click(&mut h.app, zoomed[0].x, zoomed[0].y);
    assert!(text_rects(&h, "中心引力").is_empty());
    assert_eq!(h.nav.top(), Some(Route::Graph));
    assert_eq!(positions(), zoomed);
    mouse_click(&mut h.app, zoomed[0].x, zoomed[0].y);
    assert_eq!(h.nav.top(), Some(Route::Page("阅读清单".into())));
}

#[test]
fn graph_controls_update_layout_and_filter_visible_pages() {
    let mut h = HeadlessHarness::new(true);
    assert!(
        h.wait_until(Duration::from_secs(5), |h| h.state.total_journal_blocks()
            > 0)
    );
    h.create_block("独立页面", "正文");
    assert!(h.wait_until(Duration::from_secs(5), |h| h.state.all_pages_len() >= 10));
    h.state.dismiss_toast();
    let graph = open_graph(&mut h);
    click_label(&mut h, "布局");
    h.app.try_step().unwrap();
    h.app.try_step().unwrap();
    snapshot(&mut h, "graph-settings");
    let start = graph.page_point("TODO").unwrap();
    let label = text_rect(&h, "中心引力");
    let from = Point::new(
        label.x + label.w + Fixed::from_int(40),
        label.y + label.h / 2,
    );
    let to = Point::new(from.x + Fixed::from_int(65), from.y);
    h.drag(from, to);
    for _ in 0..10 {
        h.app.try_step().unwrap();
    }
    assert_ne!(graph.page_point("TODO"), Some(start));
    click_label(&mut h, "恢复默认");
    h.app.try_step().unwrap();
    click_label(&mut h, "布局");
    h.app.try_step().unwrap();
    assert!(text_rects(&h, "中心引力").is_empty());
    let isolated = text_rect(&h, "孤立页面");
    mouse_click(
        &mut h.app,
        isolated.x - Fixed::from_int(19),
        isolated.y + isolated.h / 2,
    );
    h.app.try_step().unwrap();
    assert!(graph.page_point("独立页面").is_none());
    let journal = su_core::model::today_page_name();
    assert!(graph.page_point(&journal).is_some());
    let label = text_rects(&h, "日记")
        .into_iter()
        .max_by_key(|r| r.x)
        .unwrap();
    mouse_click(
        &mut h.app,
        label.x - Fixed::from_int(19),
        label.y + label.h / 2,
    );
    h.app.try_step().unwrap();
    assert!(graph.page_point(&journal).is_none());
    assert!(graph.page_point("TODO").is_some());
}

#[test]
fn graph_renders_a_larger_network_in_both_themes() {
    let mut h = HeadlessHarness::new(false);
    let pages = [
        (
            "阅读",
            "[[书摘]] [[科幻]] [[读书会]] [[散文]] [[哲学]] [[科普]]",
        ),
        ("读书会", "[[书摘]] [[周末]] [[小林]] [[科幻]] [[图书馆]]"),
        ("灵感", "[[书摘]] [[写作]] [[绘画]] [[设计]] [[摄影]]"),
        ("写作", "[[个人博客]] [[随笔]] [[散文]] [[出版]] [[读书会]]"),
        (
            "徒步",
            "[[周末]] [[装备]] [[小林]] [[露营]] [[旅行]] [[户外]]",
        ),
        (
            "摄影",
            "[[徒步]] [[旅行]] [[胶片]] [[风光]] [[相机]] [[构图]]",
        ),
        (
            "旅行",
            "[[相册]] [[大理]] [[青海]] [[周末]] [[露营]] [[成都]]",
        ),
        (
            "设计",
            "[[配色]] [[插画]] [[排版]] [[字体]] [[个人博客]] [[工作室]]",
        ),
        ("工作室", "[[项目计划]] [[产品]] [[发布]] [[开发]] [[复盘]]"),
        (
            "开发",
            "[[Rust]] [[工具]] [[开源]] [[项目计划]] [[产品]] [[设计]]",
        ),
        ("2026-12-28", "[[工作室]] [[产品]] [[阅读]]"),
        ("2026-12-29", "[[工作室]] [[设计]] [[摄影]]"),
        ("2026-12-30", "[[徒步]] [[旅行]] [[写作]]"),
        ("2026-12-31", "[[读书会]] [[阅读]] [[周末]]"),
    ];
    for (title, body) in pages {
        h.create_block(title, body);
    }
    assert!(h.wait_until(Duration::from_secs(5), |h| h.state.all_pages_len() >= 45));
    let graph = open_graph(&mut h);
    assert!(graph.page_point("配色").is_some());
    snapshot(&mut h, "graph-network");
    h.prefs.set_dark_mode(true);
    h.app.try_step().unwrap();
    h.app.try_step().unwrap();
    h.app.render().unwrap();
    assert!(h.app.last_text_layout_failure().is_none());
    snapshot(&mut h, "graph-dark");
}

#[test]
fn graph_recovers_from_empty_search_and_opens_an_isolated_page_by_title() {
    let mut h = HeadlessHarness::new(false);
    h.create_block("独立页面", "正文");
    assert!(h.wait_until(Duration::from_secs(5), |h| h.state.all_pages_len() > 0));
    let graph = open_graph(&mut h);
    assert!(graph.page_point("独立页面").is_some());
    let _ = h.state.graph_query().set_text("没有匹配");
    h.app.try_step().unwrap();
    assert!(graph.page_point("独立页面").is_none());
    let _ = h.state.graph_query().set_text("独立");
    h.app.try_step().unwrap();
    h.app.render().unwrap();
    let at = graph.page_point("独立页面").unwrap();
    mouse_click(&mut h.app, at.x, at.y + Fixed::from_int(18));
    assert_eq!(h.nav.top(), Some(Route::Page("独立页面".into())));
}
