use std::time::Duration;

use mirui::prelude::*;
use mirui::ui::text_input::TextInputCaret;
use su_core::model::today_page_name;

use super::{HeadlessHarness, mouse_click};
use crate::bridge::navigate_home;
use crate::widgets::block_editor::PageEditor;

fn with_block(page_name: &str, content: &str, check: impl FnOnce(&mut HeadlessHarness)) {
    let mut h = HeadlessHarness::new(false);
    h.create_block(page_name, content);
    check(&mut h);
    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(tmp_dir);
}

fn click_and_type(h: &mut HeadlessHarness, after_chars: i32, insert: &'static str, expected: &str) {
    // Each page in this fixture shows one paragraph, starting with full-width Chinese text.
    for _ in 0..3 {
        h.app.try_step().unwrap();
    }
    let offset = Fixed::from_int(i32::from(h.prefs.body_font_size()) * after_chars);
    let (x, y) = h
        .app
        .world
        .query::<PageEditor>()
        .iter()
        .find_map(|(node, e)| {
            if e.session.borrow().buffer.is_empty() {
                return None;
            }
            let rect = h.app.rect_of(node)?;
            let x = rect.x + offset;
            let y = rect.y + Fixed::from_int(12);
            (h.app.hit_test(x, y) == Some(node)).then_some((x, y))
        })
        .expect("visible paragraph under the pointer");

    mouse_click(&mut h.app, x, y);
    h.app.try_step().expect("focus block");

    let focused = h
        .app
        .focused()
        .expect("one click gives the block keyboard focus");
    let caret = h
        .app
        .world
        .get::<TextInputCaret>(focused)
        .and_then(|c| c.rect)
        .expect("visible caret");
    assert!(
        (caret.x - x).abs() <= Fixed::ONE && caret.y <= y && y <= caret.y + caret.h,
        "expected a caret at ({x:?}, {y:?}), got {caret:?}"
    );
    h.app.send_input(TextCommitted::new(insert).into());
    h.app.try_step().expect("type at click");
    assert_eq!(h.editor.edit_draft_text(), expected);
}

#[test]
fn same_block_accepts_typing_at_the_click_in_date_page_backlink_and_journal() {
    let date = today_page_name();
    with_block(&date, "今天去河边[[散步]]", |h| {
        assert!(h.wait_until(Duration::from_secs(5), |h| {
            h.state.total_journal_blocks() == 1
        }));

        h.open_detail(&date);
        click_and_type(h, 2, "早上", "今天早上去河边[[散步]]");

        h.open_detail("散步");
        click_and_type(h, 4, "一起", "今天早上一起去河边[[散步]]");

        navigate_home(&h.bus, &h.state, &h.nav, &h.editor, &h.suggest, &h.prefs);
        assert!(h.wait_until(Duration::from_secs(3), |h| {
            h.state.journal_days()[0].blocks[0].content.contains("一起")
        }));
        h.app.advance_ms(1000);
        click_and_type(h, 0, "计划：", "计划：今天早上一起去河边[[散步]]");
    });
}

#[test]
fn reopening_a_topic_page_focuses_the_copy_under_the_pointer() {
    with_block("读书", "这本书很有意思", |h| {
        h.open_detail("读书");
        h.open_detail("读书");
        click_and_type(h, 3, "真的", "这本书真的很有意思");
    });
}
