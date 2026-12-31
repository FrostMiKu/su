use super::{HeadlessHarness, click_label, mouse_click, snapshot, text_rect, text_rects};
use crate::dates;
use crate::models::SuggestionMenu;
use PhysicalKey::*;
use chrono::{Datelike, Days, Local, Months, NaiveDate};
use mirui::input::event::input::KeyModifiers;
use mirui::prelude::*;
use mirui::ui::widgets::popover::Popover;
use su_core::model::{SuggestItem, SuggestMode};

fn editing() -> HeadlessHarness {
    HeadlessHarness::editing("计划 之前", "计划 ".len())
}

fn render(h: &mut HeadlessHarness) {
    for _ in 0..3 {
        h.app.try_step().unwrap();
    }
    h.app.render().unwrap();
    assert!(h.app.last_text_layout_failure().is_none());
}

fn key(h: &mut HeadlessHarness, key: PhysicalKey) {
    h.key(key, KeyModifiers::default());
}

fn assert_inserted(h: &HeadlessHarness, date: NaiveDate) {
    assert_eq!(h.editor.edit_draft_text(), format!("计划 [[{date}]]之前"));
    assert_eq!(h.editor.cursor_byte(), format!("计划 [[{date}]]").len());
    assert!(!h.suggest.open());
}

#[test]
fn typing_an_offset_incrementally_previews_and_inserts_the_same_day() {
    for (parts, delta) in [
        (["/", "+", "3", "d"], 3),
        (["／", "-", "2", "d"], -2),
        (["/", "两", "周", "后"], 14),
        (["/", "3", "天", "后"], 3),
    ] {
        let mut h = editing();
        let focus = h.app.focused();
        for part in parts {
            h.type_text(part);
        }
        render(&mut h);
        let day = dates::today() + chrono::Duration::days(delta);
        text_rect(&h, &dates::preview(day));
        key(&mut h, Enter);
        assert_inserted(&h, day);
        assert_eq!(h.app.focused(), focus);
        h.key(
            KeyZ,
            KeyModifiers {
                meta: true,
                ..Default::default()
            },
        );
        assert_eq!(
            h.editor.edit_draft_text(),
            format!("计划 {}之前", parts.concat())
        );
    }
}

#[test]
fn weekend_offers_both_dates_and_inserts_only_the_chosen_day() {
    let mut h = editing();
    h.type_text("/weekend");
    render(&mut h);
    snapshot(&mut h, "date-weekend");
    let today = dates::today();
    let monday = today - Days::new(today.weekday().num_days_from_monday() as u64);
    let saturday = monday + Days::new(5);
    let sunday = monday + Days::new(6);
    text_rect(&h, &dates::preview(saturday));
    text_rect(&h, &dates::preview(sunday));
    click_label(&mut h, "本周日");
    assert_inserted(&h, sunday);

    let mut h = editing();
    h.type_text("/nextweekend");
    key(&mut h, ArrowDown);
    key(&mut h, Tab);
    assert_inserted(&h, sunday + Days::new(7));
}

#[test]
fn period_selection_opens_from_the_command_list_then_commits_in_one_edit() {
    let mut h = editing();
    h.type_text("/周末");
    key(&mut h, Escape);
    assert_eq!(h.editor.edit_draft_text(), "计划 /周末之前");
    let mut h = editing();
    h.type_text("/weeke");
    key(&mut h, Enter);
    assert_eq!(h.editor.edit_draft_text(), "计划 /weeke之前");
    render(&mut h);
    click_label(&mut h, "本周六");
    let today = dates::today();
    let saturday = today - Days::new(today.weekday().num_days_from_monday() as u64) + Days::new(5);
    assert_inserted(&h, saturday);
    let mut h = editing();
    h.type_text("/下月");
    render(&mut h);
    snapshot(&mut h, "date-month");
    key(&mut h, ArrowDown);
    key(&mut h, Enter);
    assert_inserted(&h, today.with_day(2).unwrap() + Months::new(1));
}

#[test]
fn calendar_navigation_and_cancel_preserve_the_draft_then_tab_accepts() {
    let mut h = editing();
    let focus = h.app.focused();
    h.type_text("/date");
    key(&mut h, Enter);
    render(&mut h);
    snapshot(&mut h, "date-calendar");
    assert_eq!(h.editor.edit_draft_text(), "计划 /date之前");
    key(&mut h, ArrowDown);
    key(&mut h, ArrowRight);
    let day = dates::today() + Days::new(8);
    render(&mut h);
    text_rect(&h, &dates::preview(day));
    key(&mut h, PageUp);
    assert_eq!(h.suggest.menu().calendar_date(), Some(day - Months::new(1)));
    key(&mut h, Home);
    h.key(
        PageDown,
        KeyModifiers {
            shift: true,
            ..Default::default()
        },
    );
    assert_eq!(
        h.suggest.menu().calendar_date(),
        Some(dates::today() + Months::new(12))
    );
    key(&mut h, Escape);
    assert_eq!(h.editor.edit_draft_text(), "计划 /date之前");
    assert_eq!(h.app.focused(), focus);
    assert!(!h.suggest.open());
    let mut h = editing();
    h.type_text("/日期");
    key(&mut h, Enter);
    key(&mut h, ArrowLeft);
    key(&mut h, ArrowUp);
    key(&mut h, Tab);
    assert_inserted(&h, dates::today() - Days::new(8));
    h.key(
        KeyZ,
        KeyModifiers {
            control: true,
            ..Default::default()
        },
    );
    assert_eq!(h.editor.edit_draft_text(), "计划 /日期之前");
}

#[test]
fn calendar_clicks_change_month_then_pick_a_day_in_dark_mode() {
    let mut h = editing();
    h.prefs.set_dark_mode(true);
    let focused = h.app.focused();
    h.type_text("/date");
    render(&mut h);
    click_label(&mut h, "选择日期");
    render(&mut h);
    let popup = h.app.world.query::<Popover>().iter().next().unwrap().0;
    let bounds = h.app.rect_of(popup).unwrap();
    let today = dates::today();
    let label = text_rect(&h, &format!("{}年{}月", today.year(), today.month()));
    mouse_click(
        &mut h.app,
        bounds.x + bounds.w - Fixed::from_int(50),
        label.y + label.h / 2,
    );
    render(&mut h);
    snapshot(&mut h, "date-calendar-dark");
    let next = today.with_day(15).unwrap() + Months::new(1);
    text_rect(&h, &format!("{}年{}月", next.year(), next.month()));
    click_label(&mut h, "15");
    assert_inserted(&h, next);
    assert_eq!(h.app.focused(), focused);
}

#[test]
fn natural_wikilinks_keep_the_literal_page_and_ignore_late_duplicates() {
    let mut h = editing();
    h.type_text("[[下周五");
    let today = dates::today();
    let friday = today - Days::new(today.weekday().num_days_from_monday() as u64) + Days::new(11);
    let item = SuggestItem {
        page_id: 1,
        page_name: friday.to_string(),
        matched_alias: None,
        backlink_count: 3,
        pinned: false,
    };
    h.suggest.set_results(
        h.suggest.latest_request_id(),
        SuggestMode::WikiLink,
        vec![item],
    );
    render(&mut h);
    snapshot(&mut h, "date-link");
    assert_eq!(text_rects(&h, &friday.to_string()).len(), 1);
    key(&mut h, Enter);
    assert_inserted(&h, friday);

    let mut h = editing();
    h.type_text("【【下周五");
    key(&mut h, ArrowDown);
    key(&mut h, Enter);
    assert_eq!(h.editor.edit_draft_text(), "计划 [[下周五]]之前");
    let mut h = editing();
    h.type_text("#明天");
    assert_eq!(h.suggest.menu(), SuggestionMenu::Link(SuggestMode::Hashtag));
    key(&mut h, Enter);
    assert_eq!(h.editor.edit_draft_text(), "计划 #明天 之前");
}

#[test]
fn timestamp_is_a_journal_reference_followed_by_local_time() {
    let mut h = editing();
    h.type_text("/datetime");
    let expected = || {
        Local::now()
            .format("计划 [[%Y-%m-%d]] %H:%M之前")
            .to_string()
    };
    let before = expected();
    key(&mut h, Enter);
    assert!([before, expected()].contains(&h.editor.edit_draft_text()));
}

#[test]
fn a_weekday_can_refine_a_range_and_absolute_dates_can_be_typed_in_parts() {
    let mut h = editing();
    h.type_text("/下周");
    render(&mut h);
    h.type_text("三");
    render(&mut h);
    key(&mut h, Enter);
    let today = dates::today();
    let next_wednesday =
        today - Days::new(today.weekday().num_days_from_monday() as u64) + Days::new(9);
    assert_inserted(&h, next_wednesday);

    let mut h = editing();
    for part in ["/", "2028", "-", "02", "-", "29"] {
        h.type_text(part);
    }
    key(&mut h, Enter);
    assert_inserted(&h, NaiveDate::from_ymd_opt(2028, 2, 29).unwrap());
}

#[test]
fn date_links_respect_code_and_paired_brackets() {
    let mut h = HeadlessHarness::editing("行内 `内容 `", "行内 `内容 ".len());
    h.type_text("[[下周五");
    assert!(!h.suggest.open());
    assert_eq!(h.editor.edit_draft_text(), "行内 `内容 [[下周五`");
    let mut h = HeadlessHarness::editing("计划 ]]之前", "计划 ".len());
    h.type_text("[[两周后");
    key(&mut h, Enter);
    assert_inserted(&h, dates::today() + Days::new(14));
}

#[test]
fn calendar_confirmation_uses_the_highlighted_day_and_retains_focus() {
    let mut h = editing();
    let focus = h.app.focused();
    h.type_text("/date");
    key(&mut h, Enter);
    key(&mut h, ArrowRight);
    render(&mut h);
    click_label(&mut h, "插入");
    assert_inserted(&h, dates::today() + Days::new(1));
    assert_eq!(h.app.focused(), focus);
}

#[test]
fn invalid_dates_keep_the_whole_expression_as_text() {
    for literal in ["/2027-02-29", "/+9999999999999999w", "/-x", "/3天后见"] {
        let mut h = editing();
        h.type_text(literal);
        assert!(!h.suggest.open(), "{literal}");
        assert_eq!(h.editor.edit_draft_text(), format!("计划 {literal}之前"));
    }
}
