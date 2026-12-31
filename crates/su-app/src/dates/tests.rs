use super::*;

fn day(value: &str) -> NaiveDate {
    value.parse().unwrap()
}

fn result(input: &str, reference: &str) -> NaiveDate {
    match resolve(input, day(reference)).unwrap_or_else(|| panic!("unrecognized {input}")) {
        Resolution::Day { date, .. } => date,
        Resolution::Range(range) => range.selected,
    }
}

#[test]
fn relative_days_are_local_calendar_days() {
    for (input, expected) in [
        ("today", "2026-12-31"),
        ("明天", "2027-01-01"),
        ("昨天", "2026-12-30"),
        ("YESTERDAY", "2026-12-30"),
        ("dat", "2027-01-02"),
        ("后天", "2027-01-02"),
        ("+3d", "2027-01-03"),
        ("-2D", "2026-12-29"),
        ("＋３d", "2027-01-03"),
        ("＋３天", "2027-01-03"),
        ("+1w", "2027-01-07"),
        ("+1m", "2027-01-31"),
        ("3天后", "2027-01-03"),
        ("两周后", "2027-01-14"),
        ("一星期前", "2026-12-24"),
        ("十天后", "2027-01-10"),
        ("二十一天前", "2026-12-10"),
        ("下月初", "2027-01-01"),
        ("nextmonth", "2027-01-01"),
        ("eom", "2026-12-31"),
        ("nextweek", "2027-01-04"),
        ("2028-02-29", "2028-02-29"),
    ] {
        assert_eq!(result(input, "2026-12-31"), day(expected), "{input}");
    }
}

#[test]
fn calendar_months_clamp_at_the_end_of_month() {
    for (start, expression, expected) in [
        ("2024-01-31", "+1m", "2024-02-29"),
        ("2025-03-31", "-1m", "2025-02-28"),
        ("2024-02-29", "+1y", "2025-02-28"),
        ("2024-02-01", "本月底", "2024-02-29"),
        ("2026-12-31", "两个月后", "2027-02-28"),
        ("2027-01-30", "1个月前", "2026-12-30"),
    ] {
        assert_eq!(result(expression, start), day(expected));
    }
}

#[test]
fn weekdays_distinguish_next_occurrence_from_a_specific_week() {
    for (input, expected) in [
        ("周五", "2027-01-01"),
        ("周四", "2026-12-31"),
        ("周一", "2027-01-04"),
        ("本周一", "2026-12-28"),
        ("下周三", "2027-01-06"),
        ("下周五", "2027-01-08"),
        ("上星期日", "2026-12-27"),
        ("星期天", "2027-01-03"),
        ("fri", "2027-01-01"),
        ("nextfriday", "2027-01-08"),
        ("下下周五", "2027-01-15"),
    ] {
        assert_eq!(result(input, "2026-12-31"), day(expected), "{input}");
    }
}

#[test]
fn periods_offer_individual_days_and_preselect_the_current_or_first_day() {
    for (input, first, last, selected, count) in [
        ("weekend", "2027-01-02", "2027-01-03", "2027-01-03", 2),
        ("下周末", "2027-01-09", "2027-01-10", "2027-01-09", 2),
        ("本周", "2026-12-28", "2027-01-03", "2027-01-03", 7),
        ("下周", "2027-01-04", "2027-01-10", "2027-01-04", 7),
        ("本月", "2027-01-01", "2027-01-31", "2027-01-03", 31),
        ("下月", "2027-02-01", "2027-02-28", "2027-02-01", 28),
    ] {
        let Some(Resolution::Range(range)) = resolve(input, day("2027-01-03")) else {
            panic!("{input}");
        };
        let dates: Vec<_> = range.days().collect();
        assert_eq!(dates.len(), count);
        assert_eq!(dates[0], day(first));
        assert_eq!(dates[count - 1], day(last));
        assert_eq!(range.selected, day(selected));
    }
    assert_eq!(result("weekend", "2026-12-31"), day("2027-01-02"));
    assert_eq!(result("nextweekend", "2026-12-31"), day("2027-01-09"));
}

#[test]
fn invalid_or_incomplete_expressions_preserve_the_query() {
    for expression in [
        "+",
        "-",
        "+3",
        "++2d",
        "--1m",
        "三三天后",
        "一十十天后",
        "2060-13-01",
        "2027-02-29",
        "2027-1-1",
        "+99999999999999999d",
        "+2147483647w",
        "-2147483647m",
        "1.5天后",
        "下周八",
        "周五计划",
        "weekendnotes",
        "2026/12/31",
        "0000-01-01",
    ] {
        assert_eq!(resolve(expression, day("2026-12-31")), None, "{expression}");
    }
}

#[test]
fn picker_grid_includes_leap_day_and_adjacent_months() {
    let grid = calendar_grid(day("2024-02-29"));
    assert_eq!(grid[0][0], day("2024-01-29"));
    assert_eq!(grid[4][3], day("2024-02-29"));
    assert_eq!(grid[5][6], day("2024-03-10"));
    assert_eq!(add_days(day("9999-12-31"), 1), None);
    assert_eq!(add_months(day("0001-01-01"), -1), None);
}
