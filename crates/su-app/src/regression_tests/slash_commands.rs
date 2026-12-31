use super::{HeadlessHarness, click_label, snapshot, text_rect};
use crate::models::SuggestionMenu;
use PhysicalKey::*;
use mirui::input::event::input::KeyModifiers;
use mirui::input::event::scroll::ScrollOffset;
use mirui::prelude::*;
use mirui::surface::InputEvent;
use mirui::ui::clipboard::{ClipboardData, ClipboardInput};
use mirui::ui::widgets::popover::Popover;
use std::time::Duration;
use su_core::model::{SuggestMode, today_page_name};
use su_core::parser::page_source;
use su_core::storage::SuStorage;

fn key(h: &mut HeadlessHarness, k: PhysicalKey) {
    h.key(k, Default::default());
}

fn render(h: &mut HeadlessHarness) {
    for _ in 0..3 {
        h.app.try_step().unwrap();
    }
    h.app.render().unwrap();
}

fn new_paragraph() -> HeadlessHarness {
    let mut h = HeadlessHarness::editing("前文", "前文".len());
    key(&mut h, Enter);
    h
}

#[test]
fn demo_guide_turns_the_weekend_exercise_into_a_journal_reminder() {
    use chrono::{Datelike, Days};

    let mut h = HeadlessHarness::new(true);
    let page = "快捷命令";
    h.open_detail(page);
    h.state.dismiss_toast();
    let guide = h.state.active_page().unwrap();
    for entry in ["快速上手", &today_page_name()] {
        assert!(guide.backlinks.iter().any(|link| link.page_name == entry));
    }
    render(&mut h);
    snapshot(&mut h, "quick-commands-guide");

    let exercise = "去图书馆还书";
    let source = page_source(&guide.blocks);
    let start = source.find(exercise).expect("editable practice line");
    h.focus_page(page, start + exercise.len());
    h.type_text(" ");
    h.type_text("/周末");
    render(&mut h);
    click_label(&mut h, "本周日");
    h.focus_page(page, start);
    h.type_text("/待办");
    key(&mut h, Enter);

    let today = crate::dates::today();
    let sunday = today + Days::new(6 - u64::from(today.weekday().num_days_from_monday()));
    h.open_detail(&sunday.to_string());
    let journal = h.state.active_page().unwrap();
    let task = format!("- [ ] {exercise} [[{sunday}]]");
    assert!(
        journal
            .backlinks
            .iter()
            .any(|b| b.page_name == page && b.content == task)
    );
}

#[test]
fn keyboard_wraps_and_mouse_accepts_without_moving_focus() {
    let mut h = new_paragraph();
    let focused = h.app.focused();
    h.type_text("/");
    render(&mut h);
    snapshot(&mut h, "slash-menu");
    assert!(h.suggest.commands().iter().any(|c| c.title == "选择日期"));
    assert_eq!(h.suggest.selected_command().unwrap().title, "待办事项");
    key(&mut h, ArrowUp);
    render(&mut h);
    snapshot(&mut h, "slash-end");
    let mut visible = text_rect(&h, "当前时间");
    visible.y -= h
        .app
        .world
        .query::<ScrollOffset>()
        .iter()
        .map(|(_, offset)| offset.y)
        .max()
        .unwrap_or_default();
    let popovers = h.app.world.query::<Popover>();
    let pop = h.app.rect_of(popovers.iter().next().unwrap().0).unwrap();
    assert!(
        visible.y >= pop.y && visible.y + visible.h <= pop.y + pop.h,
        "last command should scroll into view {visible:?}, {pop:?}"
    );
    assert_eq!(h.suggest.selected_command().unwrap().title, "当前时间");
    key(&mut h, ArrowDown);
    render(&mut h);
    assert_eq!(h.suggest.selected_command().unwrap().title, "待办事项");
    click_label(&mut h, "二级标题");
    assert_eq!(h.app.focused(), focused);
    h.type_text("计划");
    assert_eq!(h.editor.edit_draft_text(), "前文\n\n## 计划");
}

#[test]
fn prefix_commands_preserve_prose_and_undo_restores_query_and_caret() {
    let primary = KeyModifiers {
        control: true,
        ..Default::default()
    };
    for (input, prefix) in [
        ("/db", "- [ ] "),
        ("/h1", "# "),
        ("／二级", "## "),
        ("/H3", "### "),
        ("/ul", "- "),
        ("/ol", "1. "),
        ("/quote", "> "),
    ] {
        let mut h = HeadlessHarness::editing("甲\n\n项目\n\n乙", "甲\n\n".len());
        h.type_text(input);
        assert!(h.suggest.open(), "{input}");
        key(&mut h, Tab);
        let edited = format!("甲\n\n{prefix}项目\n\n乙");
        assert_eq!(h.editor.edit_draft_text(), edited);
        assert_eq!(h.editor.cursor_byte(), "甲\n\n".len() + prefix.len());
        h.key(KeyZ, primary);
        assert_eq!(
            h.editor.edit_draft_text(),
            format!("甲\n\n{input}项目\n\n乙")
        );
        assert_eq!(h.editor.cursor_byte(), "甲\n\n".len() + input.len());
        assert!(!h.suggest.open());
        h.key(
            KeyZ,
            KeyModifiers {
                shift: true,
                ..primary
            },
        );
        assert_eq!(h.editor.edit_draft_text(), edited);
    }
}

#[test]
fn templates_leave_the_caret_ready_for_typing() {
    for (input, expected) in [
        ("/dm", "```\n内容\n```"),
        ("/表格", "| 内容 |  |\n| --- | --- |\n|  |  |"),
        ("/hr", "---\n\n内容"),
    ] {
        let mut h = new_paragraph();
        h.type_text(input);
        key(&mut h, Enter);
        h.type_text("内容");
        assert_eq!(h.editor.edit_draft_text(), format!("前文\n\n{expected}"));
        if input == "/表格" {
            key(&mut h, Tab);
            h.type_text("日期");
            let text = h.editor.edit_draft_text();
            let header = text.lines().nth(2).unwrap();
            let cells: Vec<_> = header.trim_matches('|').split('|').map(str::trim).collect();
            assert_eq!(cells, ["内容", "日期"]);
        }
    }
}

#[test]
fn typed_slash_filters_and_cancel_preserves_text_until_the_next_trigger() {
    let mut h = new_paragraph();
    h.type_text("／");
    h.type_text("标");
    let titles: Vec<_> = h.suggest.commands().into_iter().map(|c| c.title).collect();
    assert_eq!(titles, ["一级标题", "二级标题", "三级标题", "标签"]);
    h.type_text("题");
    h.type_text("外");
    assert!(!h.suggest.open());
    key(&mut h, Backspace);
    assert_eq!(h.suggest.commands().len(), 3);
    render(&mut h);
    key(&mut h, Escape);
    h.type_text("目");
    key(&mut h, Backspace);
    assert_eq!(h.editor.edit_draft_text(), "前文\n\n／标题");
    assert!(!h.suggest.open());
    h.type_text(" /");
    assert!(h.suggest.open());
    key(&mut h, Backspace);
    assert!(!h.suggest.open());
}

#[test]
fn link_and_tag_commands_continue_in_the_existing_completion_menu() {
    for (input, mode, expected) in [
        ("/双链", SuggestMode::WikiLink, "[[项目/溯]]"),
        ("/tag", SuggestMode::Hashtag, "#项目/溯 "),
    ] {
        let mut h = HeadlessHarness::editing("记录 ", "记录 ".len());
        h.type_text(input);
        key(&mut h, Enter);
        assert_eq!(h.suggest.menu(), SuggestionMenu::Link(mode));
        h.type_text("项目/");
        assert_eq!(h.suggest.menu(), SuggestionMenu::Link(mode));
        h.type_text("溯");
        key(&mut h, Enter);
        assert_eq!(h.editor.edit_draft_text(), format!("记录 {expected}"));
    }
}

#[test]
fn dates_are_journal_links_and_time_is_local() {
    for (input, day) in [
        ("/今天", today_page_name()),
        (
            "/tomorrow",
            chrono::Local::now()
                .date_naive()
                .succ_opt()
                .unwrap()
                .to_string(),
        ),
    ] {
        let mut h = HeadlessHarness::editing("计划 结束", "计划 ".len());
        h.type_text(input);
        key(&mut h, Enter);
        assert_eq!(h.editor.edit_draft_text(), format!("计划 [[{day}]]结束"));
        assert_eq!(h.editor.cursor_byte(), format!("计划 [[{day}]]").len());
        assert!(!h.suggest.open());
    }
    let mut h = new_paragraph();
    h.type_text("/time");
    let before = chrono::Local::now().format("%H:%M").to_string();
    key(&mut h, Enter);
    let after = chrono::Local::now().format("%H:%M").to_string();
    assert!([before, after].contains(&h.editor.edit_draft_text()["前文\n\n".len()..].to_string()));
}

#[test]
fn literal_slashes_and_paste_keep_their_editing_behavior() {
    for input in [
        "https://example.com",
        "2026/12/31",
        "前端/后端",
        "/Users/lex",
        "a/b",
    ] {
        let mut h = new_paragraph();
        h.type_text(input);
        assert!(!h.suggest.open(), "{input}");
        assert_eq!(h.editor.edit_draft_text(), format!("前文\n\n{input}"));
    }
    let mut h = new_paragraph();
    h.app
        .send_input(InputEvent::ClipboardInput(ClipboardInput::paste(
            ClipboardData::text("/todo"),
        )));
    h.app.try_step().unwrap();
    assert!(!h.suggest.open());
    h.type_text("s");
    key(&mut h, Backspace);
    assert!(!h.suggest.open());
    assert_eq!(h.editor.edit_draft_text(), "前文\n\n/todo");
    h.key(
        KeyA,
        KeyModifiers {
            control: true,
            ..Default::default()
        },
    );
    h.type_text("/");
    assert!(!h.suggest.open());
}

#[test]
fn only_show_commands_that_fit_the_markdown_context() {
    for (prefix, suffix, allowed) in [
        ("", "正文", "待办事项"),
        ("正文 ", "后文", "今天"),
        ("- ", "任务", "今天"),
        ("> ", "引用", "今天"),
        ("| ", " | 乙 |\n| --- | --- |", "今天"),
        ("行内 `code ", "`", ""),
        ("```sh\n", "\n```", ""),
        ("| `a ", "` | b |\n| --- | --- |", ""),
    ] {
        let mut h = HeadlessHarness::editing(&format!("{prefix}{suffix}"), prefix.len());
        h.type_text("/");
        let choices = h.suggest.commands();
        if allowed.is_empty() {
            assert!(choices.is_empty(), "{prefix}|{suffix}");
        } else {
            assert!(
                choices.iter().any(|c| c.title == allowed),
                "{prefix}|{suffix}"
            );
        }
        assert!(choices.iter().all(|c| c.title != "表格"));
        if allowed == "今天" {
            assert!(
                choices
                    .iter()
                    .all(|c| matches!(c.group(), "引用" | "日期与时间"))
            );
        }
    }
}

#[test]
fn composition_controls_the_caret_until_chinese_is_committed() {
    let mut h = super::block_boundaries::editing_with_input_method("发布说明", 0);
    key(&mut h, Slash);
    assert_eq!(h.editor.edit_draft_text(), "/发布说明");
    assert!(h.suggest.open());
    key(&mut h, KeyD);
    assert!(!h.suggest.open());
    assert_eq!(h.editor.edit_draft_text(), "/发布说明");
    key(&mut h, KeyB);
    assert_eq!(h.editor.edit_draft_text(), "/待办发布说明");
    assert_eq!(h.suggest.selected_command().unwrap().title, "待办事项");
    key(&mut h, Tab);
    assert_eq!(h.editor.edit_draft_text(), "- [ ] 发布说明");
}

#[test]
fn old_link_results_and_cursor_movement_cannot_apply_an_outdated_command() {
    let mut h = new_paragraph();
    h.type_text("[[");
    let old = h.suggest.latest_request_id();
    key(&mut h, Backspace);
    key(&mut h, Backspace);
    h.type_text("/h1");
    h.suggest.set_results(old, SuggestMode::WikiLink, vec![]);
    assert_eq!(h.suggest.menu(), SuggestionMenu::Slash);
    key(&mut h, ArrowLeft);
    assert!(!h.suggest.open());
    h.type_text("2");
    assert_eq!(h.editor.edit_draft_text(), "前文\n\n/h21");
    assert!(!h.suggest.open());
}

#[test]
fn page_and_backlink_edits_persist_with_their_journal_link() {
    let mut h = HeadlessHarness::new(false);
    let page = "发布计划";
    h.create_block(page, "评审 ");
    h.open_detail(page);
    h.focus_page(page, "评审 ".len());
    h.type_text("/今天");
    key(&mut h, Enter);
    let today = today_page_name();
    let linked = format!("评审 [[{today}]]");
    assert_eq!(h.editor.edit_draft_text(), linked);
    h.open_detail(&today);
    h.focus_page(page, 0);
    assert_eq!(h.editor.edit_draft_text(), linked);
    h.type_text("/todo");
    key(&mut h, Enter);
    let expected = format!("- [ ] {linked}");
    let session = h.editor.active().unwrap();
    assert_eq!(h.editor.edit_draft_text(), expected);
    for _ in 0..6 {
        h.app.advance_ms(100);
        h.app.try_step().unwrap();
    }
    assert!(h.wait_until(Duration::from_secs(4), |_| !session.borrow().dirty()));
    let db = SuStorage::open(&h.db_path).unwrap();
    assert_eq!(
        page_source(&db.load_page_view(page).unwrap().blocks),
        expected
    );
    let backlinks = db.load_page_view(&today).unwrap().backlinks;
    assert!(
        backlinks
            .iter()
            .any(|b| b.page_name == page && b.content == expected)
    );
}

#[test]
fn filtering_in_dark_mode_keeps_the_matching_command_clickable() {
    let mut h = new_paragraph();
    h.prefs.set_dark_mode(true);
    h.type_text("/");
    render(&mut h);
    key(&mut h, ArrowUp);
    render(&mut h);
    h.type_text("code");
    render(&mut h);
    snapshot(&mut h, "slash-filtered-dark");
    click_label(&mut h, "代码块");
    h.type_text("let x = 1;");
    assert_eq!(h.editor.edit_draft_text(), "前文\n\n```\nlet x = 1;\n```");
}

#[test]
fn menu_keeps_the_caret_visible_near_the_middle_and_bottom_of_the_window() {
    use mirui::ui::text_input::TextInputCaret;
    for paragraphs in [4, 8] {
        let source = "段落\n\n".repeat(paragraphs);
        let mut h = HeadlessHarness::editing(&source, source.len());
        h.type_text("/");
        render(&mut h);
        let caret = h
            .app
            .world
            .get::<TextInputCaret>(h.app.focused().unwrap())
            .unwrap()
            .rect
            .unwrap();
        let popovers = h.app.world.query::<Popover>();
        let popup = h.app.rect_of(popovers.iter().next().unwrap().0).unwrap();
        assert!(
            popup.y >= caret.y + caret.h || popup.y + popup.h <= caret.y,
            "caret {caret:?} overlaps menu {popup:?}"
        );
    }
}

#[test]
fn a_command_on_the_continuation_row_leaves_the_code_block_intact() {
    let original = "```rust\nlet x = 1;\n```";
    let mut h = HeadlessHarness::editing(original, original.len());
    let point = h.continuation_point(h.app.focused().unwrap());
    super::mouse_click(&mut h.app, point.x, point.y);
    h.type_text("／");
    h.type_text("待办");
    key(&mut h, Enter);
    h.type_text("评审");
    assert_eq!(
        h.editor.edit_draft_text(),
        format!("{original}\n\n- [ ] 评审")
    );
}

#[test]
fn a_soft_break_preserves_the_rest_of_the_paragraph() {
    let mut h = HeadlessHarness::editing("下一行", 0);
    h.key(
        Enter,
        KeyModifiers {
            shift: true,
            ..Default::default()
        },
    );
    key(&mut h, ArrowUp);
    h.type_text("/table");
    assert!(!h.suggest.open());
    assert_eq!(h.editor.edit_draft_text(), "/table\n下一行");
}
