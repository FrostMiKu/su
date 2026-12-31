use super::{HeadlessHarness, PageEditor, click_label, mouse_click, navigate_back, text_rects};
use mirui::input::event::input::KeyModifiers;
use mirui::prelude::*;
use std::time::Duration;
use su_core::model::{CoreCmd, today_page_name};
use su_core::parser::page_source;

const TARGET: &str = "读书";
const ORIGINAL: &str = "今天 [[读书]]";
const TIMEOUT: Duration = Duration::from_secs(4);

fn editing_backlink() -> (HeadlessHarness, Entity) {
    let mut h = HeadlessHarness::new(false);
    let source = today_page_name();
    h.create_block(&source, "开头");
    h.create_block(&source, ORIGINAL);
    h.create_block(&source, "末尾");
    h.bus.send(CoreCmd::CreatePage {
        page_name: TARGET.into(),
    });
    h.open_detail(TARGET);
    let node = h.focus_page(&source, ORIGINAL.len());
    assert_eq!(h.editor.edit_draft_text(), ORIGINAL);
    (h, node)
}

fn save(h: &mut HeadlessHarness, draft: &str) {
    let session = h.editor.active().unwrap();
    for _ in 0..6 {
        h.app.advance_ms(100);
        h.app.try_step().unwrap();
    }
    let expected = if draft.is_empty() {
        "开头\n\n末尾".to_string()
    } else {
        format!("开头\n\n{draft}\n\n末尾")
    };
    assert!(h.wait_until(TIMEOUT, |h| {
        !session.borrow().dirty() && page_source(&h.state.journal_days()[0].blocks) == expected
    }));
    assert_eq!(h.editor.edit_draft_text(), draft);
}

fn backlinks(h: &HeadlessHarness) -> Vec<String> {
    h.state
        .active_page()
        .unwrap()
        .backlinks
        .into_iter()
        .map(|b| b.content)
        .collect()
}

fn retained_blocks(h: &HeadlessHarness) -> Vec<String> {
    h.state
        .active_page()
        .unwrap()
        .retained_blocks
        .into_iter()
        .map(|b| b.content)
        .collect()
}

fn settle(h: &mut HeadlessHarness) {
    for _ in 0..3 {
        h.app.try_step().unwrap();
    }
    h.app.render().unwrap();
}

fn visible_excerpts_in_visual_order(h: &mut HeadlessHarness) -> Vec<String> {
    settle(h);
    let mut items: Vec<_> = h
        .app
        .world
        .query::<PageEditor>()
        .iter()
        .filter_map(|(_, e)| {
            let doc = e.session.borrow();
            doc.key.excerpt?;
            Some((e.layout.borrow().origin.y, doc.text()))
        })
        .collect();
    items.sort_by_key(|(y, _)| *y);
    items.into_iter().map(|(_, text)| text).collect()
}

fn excerpt_entity(h: &mut HeadlessHarness, text: &str) -> (Entity, Point) {
    settle(h);
    let pages = h.app.world.query::<PageEditor>();
    let (node, page) = pages
        .iter()
        .find(|(_, e)| {
            let doc = e.session.borrow();
            doc.key.excerpt.is_some() && doc.text() == text
        })
        .unwrap_or_else(|| panic!("missing excerpt editor with text `{text}`"));
    let origin = page.layout.borrow().origin;
    (
        node,
        Point::new(origin.x + Fixed::ONE, origin.y + Fixed::from_int(10)),
    )
}

#[test]
fn autosave_preserves_draft_until_escape_then_retains_unlinked_blocks_in_source_order() {
    use PhysicalKey::*;
    let (mut h, node) = editing_backlink();
    h.key(Enter, Default::default());
    h.type_text("晚上跑步");
    let draft = "今天 [[读书]]\n\n晚上跑步";
    save(&mut h, draft);
    assert_eq!(h.app.focused(), Some(node));
    assert_eq!(h.editor.cursor_byte(), draft.len());
    assert_eq!(visible_excerpts_in_visual_order(&mut h), [draft]);
    assert_eq!(h.state.journal_days()[0].blocks.len(), 4);
    h.key(ArrowUp, Default::default());
    h.key(ArrowDown, Default::default());
    h.key(End, Default::default());
    h.type_text("。");
    h.key(Enter, Default::default());
    h.type_text("明天也 [[读书]]");
    let all = "今天 [[读书]]\n\n晚上跑步。\n\n明天也 [[读书]]";
    save(&mut h, all);
    assert_eq!(h.app.focused(), Some(node));
    assert_eq!(visible_excerpts_in_visual_order(&mut h), [all]);
    assert_eq!(backlinks(&h), [ORIGINAL]);
    h.key(Escape, Default::default());
    assert!(h.wait_until(TIMEOUT, |h| {
        backlinks(h) == [ORIGINAL, "明天也 [[读书]]"]
            && retained_blocks(h) == ["晚上跑步。"]
    }));
    assert_eq!(
        visible_excerpts_in_visual_order(&mut h),
        [ORIGINAL, "晚上跑步。", "明天也 [[读书]]"]
    );
    assert!(!text_rects(&h, "反向链接 · 2").is_empty());
    assert_eq!(text_rects(&h, "未链接到本页").len(), 1);
    h.open_detail(&today_page_name());
    let blocks = h.state.active_page().unwrap().blocks;
    assert_eq!(blocks.len(), 5);
    assert_eq!(page_source(&blocks), format!("开头\n\n{all}\n\n末尾"));
}

#[test]
fn removing_the_last_link_keeps_focus_and_retains_section_after_blur() {
    let (mut h, node) = editing_backlink();
    h.key(
        PhysicalKey::KeyA,
        KeyModifiers {
            meta: true,
            ..Default::default()
        },
    );
    h.type_text("早上散步");
    save(&mut h, "早上散步");
    assert_eq!(h.app.focused(), Some(node));
    assert_eq!(visible_excerpts_in_visual_order(&mut h), ["早上散步"]);
    h.type_text("。");
    let body = h
        .app
        .world
        .query::<PageEditor>()
        .iter()
        .find(|(_, e)| e.session.borrow().key.page == TARGET)
        .unwrap()
        .0;
    let point = h.continuation_point(body);
    mouse_click(&mut h.app, point.x, point.y);
    assert!(h.wait_until(TIMEOUT, |h| {
        backlinks(h).is_empty() && retained_blocks(h) == ["早上散步。"]
    }));
    assert_eq!(h.app.focused(), Some(body));
    assert_eq!(visible_excerpts_in_visual_order(&mut h), ["早上散步。"]);
    assert!(!text_rects(&h, "反向链接 · 0").is_empty());
    assert_eq!(text_rects(&h, "未链接到本页").len(), 1);
    assert_eq!(
        page_source(&h.state.journal_days()[0].blocks),
        "开头\n\n早上散步。\n\n末尾"
    );
}

#[test]
fn leaving_and_reopening_page_clears_retained_blocks_while_keeping_source_content() {
    let (mut h, _) = editing_backlink();
    h.key(PhysicalKey::Enter, Default::default());
    h.type_text("晚上跑步");
    save(&mut h, "今天 [[读书]]\n\n晚上跑步");
    h.key(PhysicalKey::Escape, Default::default());
    assert!(h.wait_until(TIMEOUT, |h| retained_blocks(h) == ["晚上跑步"]));
    assert_eq!(
        visible_excerpts_in_visual_order(&mut h),
        [ORIGINAL, "晚上跑步"]
    );

    h.open_detail(&today_page_name());
    let blocks = h.state.active_page().unwrap().blocks;
    assert_eq!(blocks.len(), 4);
    assert_eq!(blocks[2].content, "晚上跑步");

    navigate_back(&h.bus, &h.state, &h.nav, &h.editor, &h.suggest, &h.prefs);
    assert!(h.wait_until(TIMEOUT, |h| {
        h.state.active_page().is_some_and(|d| d.page.name == TARGET)
    }));
    assert_eq!(backlinks(&h), [ORIGINAL]);
    assert!(retained_blocks(&h).is_empty());
    assert_eq!(visible_excerpts_in_visual_order(&mut h), [ORIGINAL]);
    assert!(text_rects(&h, "未链接到本页").is_empty());
}

#[test]
fn clicking_add_link_links_retained_block_and_preserves_editor_identity() {
    let (mut h, _) = editing_backlink();
    h.key(PhysicalKey::Enter, Default::default());
    h.type_text("晚上跑步");
    save(&mut h, "今天 [[读书]]\n\n晚上跑步");
    h.key(PhysicalKey::Escape, Default::default());
    assert!(h.wait_until(TIMEOUT, |h| retained_blocks(h) == ["晚上跑步"]));

    let (retained_node, _) = excerpt_entity(&mut h, "晚上跑步");
    click_label(&mut h, "添加链接");

    assert!(h.wait_until(TIMEOUT, |h| {
        backlinks(h) == [ORIGINAL, "晚上跑步 #读书"] && retained_blocks(h).is_empty()
    }));
    let (linked_node, _) = excerpt_entity(&mut h, "晚上跑步 #读书");
    assert_eq!(linked_node, retained_node);
    assert!(!text_rects(&h, "反向链接 · 2").is_empty());
    assert!(text_rects(&h, "未链接到本页").is_empty());
    assert_eq!(
        page_source(&h.state.journal_days()[0].blocks),
        "开头\n\n今天 [[读书]]\n\n晚上跑步 #读书\n\n末尾"
    );
}

#[test]
fn continuing_to_edit_a_retained_block_retains_newly_created_blocks() {
    let (mut h, _) = editing_backlink();
    h.key(PhysicalKey::Enter, Default::default());
    h.type_text("晚上跑步");
    save(&mut h, "今天 [[读书]]\n\n晚上跑步");
    h.key(PhysicalKey::Escape, Default::default());
    assert!(h.wait_until(TIMEOUT, |h| retained_blocks(h) == ["晚上跑步"]));

    let (_, point) = excerpt_entity(&mut h, "晚上跑步");
    mouse_click(&mut h.app, point.x, point.y);
    h.key(PhysicalKey::End, Default::default());
    h.key(PhysicalKey::Enter, Default::default());
    h.type_text("顺便买菜");
    h.key(PhysicalKey::Escape, Default::default());

    assert!(h.wait_until(TIMEOUT, |h| {
        retained_blocks(h) == ["晚上跑步", "顺便买菜"]
    }));
    assert_eq!(backlinks(&h), [ORIGINAL]);
    assert_eq!(
        visible_excerpts_in_visual_order(&mut h),
        [ORIGINAL, "晚上跑步", "顺便买菜"]
    );
    assert_eq!(text_rects(&h, "未链接到本页").len(), 2);
}

#[test]
fn navigating_away_flushes_the_last_revision_and_preserves_soft_breaks() {
    let (mut h, _) = editing_backlink();
    h.key(
        PhysicalKey::Enter,
        KeyModifiers {
            shift: true,
            ..Default::default()
        },
    );
    h.type_text("段内换行");
    h.key(PhysicalKey::Enter, Default::default());
    h.type_text("另一段");
    h.open_detail(&today_page_name());
    let blocks = h.state.active_page().unwrap().blocks;
    assert_eq!(blocks.len(), 4);
    assert_eq!(blocks[2].content, "另一段");
    navigate_back(&h.bus, &h.state, &h.nav, &h.editor, &h.suggest, &h.prefs);
    assert!(h.wait_until(TIMEOUT, |h| {
        h.state.active_page().is_some_and(|d| d.page.name == TARGET)
    }));
    assert_eq!(backlinks(&h), ["今天 [[读书]]\n段内换行"]);
    assert!(retained_blocks(&h).is_empty());
    assert_eq!(
        visible_excerpts_in_visual_order(&mut h),
        ["今天 [[读书]]\n段内换行"]
    );
}

#[test]
fn reopening_an_excerpt_edits_only_the_linked_block() {
    let (mut h, _) = editing_backlink();
    h.key(PhysicalKey::Enter, Default::default());
    h.type_text("晚上跑步");
    save(&mut h, "今天 [[读书]]\n\n晚上跑步");
    h.key(PhysicalKey::Escape, Default::default());
    assert!(h.wait_until(TIMEOUT, |h| retained_blocks(h) == ["晚上跑步"]));
    assert_eq!(
        visible_excerpts_in_visual_order(&mut h),
        [ORIGINAL, "晚上跑步"]
    );
    let (_, point) = excerpt_entity(&mut h, ORIGINAL);
    mouse_click(&mut h.app, point.x, point.y);
    h.key(PhysicalKey::End, Default::default());
    h.type_text("一小时");
    h.key(PhysicalKey::Escape, Default::default());
    assert!(h.wait_until(TIMEOUT, |h| backlinks(h) == ["今天 [[读书]]一小时"]));
    assert_eq!(retained_blocks(&h), ["晚上跑步"]);
    assert_eq!(
        page_source(&h.state.journal_days()[0].blocks),
        "开头\n\n今天 [[读书]]一小时\n\n晚上跑步\n\n末尾"
    );
}

#[test]
fn switching_to_a_sibling_keeps_its_editor_when_the_previous_link_disappears() {
    let (mut h, _) = editing_backlink();
    h.key(PhysicalKey::Enter, Default::default());
    h.type_text("明天 [[读书]]");
    h.key(PhysicalKey::Escape, Default::default());
    assert!(h.wait_until(TIMEOUT, |h| backlinks(h) == [ORIGINAL, "明天 [[读书]]"]));
    assert_eq!(
        visible_excerpts_in_visual_order(&mut h),
        [ORIGINAL, "明天 [[读书]]"]
    );
    let first = excerpt_entity(&mut h, ORIGINAL);
    let second = excerpt_entity(&mut h, "明天 [[读书]]");
    mouse_click(&mut h.app, first.1.x, first.1.y);
    h.key(
        PhysicalKey::KeyA,
        KeyModifiers {
            meta: true,
            ..Default::default()
        },
    );
    h.type_text("今天跑步");
    mouse_click(&mut h.app, second.1.x, second.1.y);
    assert!(h.wait_until(TIMEOUT, |h| {
        backlinks(h) == ["明天 [[读书]]"] && retained_blocks(h) == ["今天跑步"]
    }));
    assert_eq!(h.app.focused(), Some(second.0));
    h.type_text("计划");
    assert_eq!(h.editor.edit_draft_text(), "计划明天 [[读书]]");
}

#[test]
fn clicking_blank_space_finishes_an_autosaved_excerpt_and_retains_new_block() {
    let (mut h, _) = editing_backlink();
    h.key(PhysicalKey::Enter, Default::default());
    h.type_text("散步");
    save(&mut h, "今天 [[读书]]\n\n散步");
    h.app.render().unwrap();
    let point = h
        .app
        .world
        .query::<PageEditor>()
        .iter()
        .find_map(|(_, e)| {
            e.session.borrow().key.excerpt?;
            let layout = e.layout.borrow();
            Some(Point::new(
                layout.origin.x + Fixed::from_int(40),
                layout.origin.y + layout.height + Fixed::from_int(35),
            ))
        })
        .unwrap();
    mouse_click(&mut h.app, point.x, point.y);
    assert!(h.editor.active().is_none());
    assert!(h.wait_until(TIMEOUT, |h| retained_blocks(h) == ["散步"]));
    assert_eq!(backlinks(&h), [ORIGINAL]);
    assert_eq!(visible_excerpts_in_visual_order(&mut h), [ORIGINAL, "散步"]);
}

#[test]
fn undo_restores_an_autosaved_deletion_at_its_original_position() {
    let (mut h, node) = editing_backlink();
    let primary = KeyModifiers {
        meta: true,
        ..Default::default()
    };
    h.key(PhysicalKey::KeyA, primary);
    h.key(PhysicalKey::Backspace, Default::default());
    save(&mut h, "");
    assert_eq!(h.app.focused(), Some(node));
    h.key(PhysicalKey::KeyZ, primary);
    save(&mut h, ORIGINAL);
    h.key(PhysicalKey::Escape, Default::default());
    assert!(h.wait_until(TIMEOUT, |h| {
        let saved_id = h.state.journal_days()[0].blocks[1].id;
        h.state
            .active_page()
            .unwrap()
            .backlinks
            .iter()
            .any(|b| b.id == saved_id)
    }));
    assert_eq!(visible_excerpts_in_visual_order(&mut h), [ORIGINAL]);
}
