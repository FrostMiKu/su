use std::time::Duration;

use mirui::input::event::input::{KEY_RETURN, KEY_UNKNOWN, TextCommitted};
use mirui::prelude::*;
use mirui::surface::InputEvent;
use mirui::ui::text_input::TextInputCaret;
use mirui::ui::widgets::popover::{AnchorTarget, Popover};
use su_core::model::{SuggestItem, SuggestMode, today_page_name};

use super::HeadlessHarness;
use crate::bridge::accept_suggest_candidate;

const POPOVER_CARET_OFFSET: i32 = 4;

#[test]
fn wikilink_suggestions_close_on_leading_whitespace_and_resume_after_backspace() {
    for (opening, space) in [("[[", " "), ("【【", "　")] {
        let mut h = HeadlessHarness::editing("正文", "正文".len());
        h.type_text(opening);
        assert!(h.suggest.open());
        h.type_text(space);
        assert!(!h.suggest.open());
        h.key(PhysicalKey::Backspace, Default::default());
        assert!(h.suggest.open());
        h.type_text(space);
        h.type_text("wow");
        assert!(!h.suggest.open());
        h.type_text(" ]] [[Project Notes");
        assert!(h.suggest.open());
        assert_eq!(h.suggest.query(), "Project Notes");
    }
}

#[test]
fn autocomplete_popover_tracks_live_caret_below_line() {
    for (open_detail, bracket, prefix, tail) in [
        (false, "【", "今日测试", ""),
        (true, "[", "今日测试", "中间插入"),
    ] {
        let mut h = HeadlessHarness::new(false);
        let page = today_page_name();
        h.create_block(&page, &format!("{prefix}{tail}"));
        assert!(h.wait_until(Duration::from_secs(5), |h| {
            h.state.has_journal_content()
        }));
        if open_detail {
            h.open_detail(&page);
        }

        h.focus_page(&page, prefix.len());
        h.app.try_step().expect("mount editor");
        h.app.try_step().expect("focus editor");
        let input = h.app.focused().expect("editor focused");

        // Trigger WikiLink autocomplete (`[[` / `【【`), then keep typing query chars.
        h.app.send_input(TextCommitted::new(bracket).into());
        h.app.send_input(TextCommitted::new(bracket).into());
        h.app.try_step().expect("trigger suggest");
        h.app.try_step().expect("mount suggest popover");
        h.app.render().expect("layout suggest popover");

        let mut prev_x = None;
        for extra in ["", "跑", "步"] {
            if !extra.is_empty() {
                h.app.send_input(TextCommitted::new(extra).into());
                h.app.try_step().expect("type suggest query");
                h.app.try_step().expect("reconcile popover");
                h.app.render().expect("render popover");
            }
            let caret = h
                .app
                .world
                .get::<TextInputCaret>(input)
                .and_then(|c| c.rect)
                .expect("live caret rect available");
            let popovers: Vec<_> = h
                .app
                .world
                .query::<Popover>()
                .iter()
                .map(|(node, pop)| (pop.anchor, h.app.rect_of(node)))
                .collect();
            assert_eq!(popovers.len(), 1, "one suggest popover should be mounted");
            assert_eq!(
                popovers[0].0,
                AnchorTarget::Caret(input),
                "suggest popover must anchor to focused editor caret"
            );
            let rect = popovers[0].1.expect("popover rect laid out");
            assert_eq!(rect.x, caret.x, "popover left edge aligns with caret");
            assert_eq!(
                rect.y,
                caret.y + caret.h + Fixed::from_int(POPOVER_CARET_OFFSET),
                "popover sits directly below caret line"
            );
            if let Some(last_x) = prev_x {
                assert!(
                    rect.x > last_x,
                    "popover tracks caret horizontally as query grows"
                );
            }
            prev_x = Some(rect.x);
        }

        let tmp_dir = h.tmp_dir.clone();
        drop(h);
        let _ = std::fs::remove_dir_all(tmp_dir);
    }
}

#[test]
fn accepting_completion_absorbs_auto_paired_closing_brackets() {
    for (initial, cursor, expected) in [
        ("[[跑]]", "[[跑".len(), "[[跑步]]"),
        ("【【跑】】", "【【跑".len(), "[[跑步]]"),
        ("前[[跑]]后", "前[[跑".len(), "前[[跑步]]后"),
    ] {
        let mut h = HeadlessHarness::new(false);
        let page = today_page_name();
        h.create_block(&page, initial);
        assert!(h.wait_until(Duration::from_secs(5), |h| {
            h.state.has_journal_content()
        }));

        h.focus_page(&page, cursor);
        h.app.try_step().expect("mount editor");
        h.app.try_step().expect("focus editor");

        let trigger_start = initial.find("[[").or_else(|| initial.find("【【")).unwrap();
        h.suggest.begin_query(
            SuggestMode::WikiLink,
            trigger_start,
            cursor,
            "跑".to_string(),
        );
        let req_id = h.suggest.latest_request_id();
        h.suggest.set_results(
            req_id,
            SuggestMode::WikiLink,
            vec![SuggestItem {
                page_id: 1,
                page_name: "跑步".to_string(),
                matched_alias: None,
                backlink_count: 1,
                pinned: false,
            }],
        );

        let new_cursor = accept_suggest_candidate(&h.editor, &h.suggest, "跑步");
        assert_eq!(h.editor.edit_draft_text(), expected);
        assert_eq!(new_cursor, trigger_start + "[[跑步]]".len());

        let tmp_dir = h.tmp_dir.clone();
        drop(h);
        let _ = std::fs::remove_dir_all(tmp_dir);
    }
}

#[test]
fn enter_applies_selected_or_new_autocomplete_without_splitting_block() {
    let mut h = HeadlessHarness::new(false);
    let page = today_page_name();
    h.create_block(&page, "今天去 ");
    assert!(h.wait_until(Duration::from_secs(5), |h| {
        h.state.has_journal_content()
    }));

    let block = h.state.journal_days()[0].blocks[0].clone();
    let focused = h.focus_page(&page, block.content.len());
    h.app.try_step().expect("mount editor");
    h.app.try_step().expect("focus editor");

    // 1. Existing candidates: ArrowDown selects second item, Enter applies it in the same block.
    h.app.send_input(TextCommitted::new("[[跑").into());
    h.app.try_step().expect("trigger wikilink suggest");
    assert!(h.suggest.open(), "suggest should open after [[跑");
    let req_id = h.suggest.latest_request_id();
    h.suggest.set_results(
        req_id,
        SuggestMode::WikiLink,
        vec![
            SuggestItem {
                page_id: 1,
                page_name: "跑步".to_string(),
                matched_alias: None,
                backlink_count: 3,
                pinned: false,
            },
            SuggestItem {
                page_id: 2,
                page_name: "跑团".to_string(),
                matched_alias: None,
                backlink_count: 1,
                pinned: false,
            },
        ],
    );
    h.app.send_input(InputEvent::Key {
        code: KEY_UNKNOWN,
        physical: Some(PhysicalKey::ArrowDown),
        pressed: true,
        modifiers: None,
        repeat: Some(false),
    });
    h.app.send_input(InputEvent::Key {
        code: KEY_RETURN,
        physical: Some(PhysicalKey::Enter),
        pressed: true,
        modifiers: None,
        repeat: Some(false),
    });
    h.app
        .try_step()
        .expect("accept selected candidate on enter");

    assert!(
        !h.suggest.open(),
        "suggest should close after Enter acceptance"
    );
    assert_eq!(h.app.focused(), Some(focused));
    assert_eq!(h.editor.edit_draft_text(), "今天去 [[跑团]]");

    // Subsequent typing continues immediately after the inserted link.
    h.app.send_input(TextCommitted::new(" 打卡 ").into());
    h.app.try_step().expect("type after first completion");
    assert_eq!(h.editor.edit_draft_text(), "今天去 [[跑团]] 打卡 ");

    // 2. No existing candidates with non-empty query: Enter inserts new page link in place.
    h.app.send_input(TextCommitted::new("[[新目标").into());
    h.app.try_step().expect("trigger suggest for new page");
    assert!(h.suggest.open());
    let req_id = h.suggest.latest_request_id();
    h.suggest.set_results(req_id, SuggestMode::WikiLink, vec![]);
    h.app.send_input(InputEvent::Key {
        code: KEY_RETURN,
        physical: Some(PhysicalKey::Enter),
        pressed: true,
        modifiers: None,
        repeat: Some(false),
    });
    h.app.try_step().expect("accept new query on enter");

    assert!(!h.suggest.open());
    assert_eq!(h.app.focused(), Some(focused));
    assert_eq!(
        h.editor.edit_draft_text(),
        "今天去 [[跑团]] 打卡 [[新目标]]"
    );
    h.app.advance_ms(500);
    assert!(h.wait_until(Duration::from_secs(5), |h| {
        h.today_source() == "今天去 [[跑团]] 打卡 [[新目标]]"
    }));

    let tmp_dir = h.tmp_dir.clone();
    drop(h);
    let _ = std::fs::remove_dir_all(tmp_dir);
}
