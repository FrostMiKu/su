//! Local calendar arithmetic shared by slash commands, the picker and wiki links.
//! Callers supply the reference date so a preview and its action agree.
mod expression;
#[cfg(test)]
mod tests;

use chrono::{Datelike, Days, Local, Months, NaiveDate};
use su_core::model::{format_journal_day, journal_day};

pub const WEEKDAYS: [&str; 7] = ["一", "二", "三", "四", "五", "六", "日"];

pub fn today() -> NaiveDate {
    Local::now().date_naive()
}

pub fn page(date: NaiveDate) -> String {
    format_journal_day(journal_day(date))
}

pub fn weekday(date: NaiveDate) -> &'static str {
    WEEKDAYS[date.weekday().num_days_from_monday() as usize]
}

pub fn preview(date: NaiveDate) -> String {
    format!("{} 周{}", page(date), weekday(date))
}

pub fn supported(date: NaiveDate) -> bool {
    (1..=9999).contains(&date.year())
}

pub fn add_days(date: NaiveDate, amount: i64) -> Option<NaiveDate> {
    let delta = Days::new(amount.unsigned_abs());
    if amount < 0 {
        date.checked_sub_days(delta)
    } else {
        date.checked_add_days(delta)
    }
    .filter(|d| supported(*d))
}

/// Month offsets clamp to the last valid day of the destination month.
pub fn add_months(date: NaiveDate, amount: i32) -> Option<NaiveDate> {
    let delta = Months::new(amount.unsigned_abs());
    if amount < 0 {
        date.checked_sub_months(delta)
    } else {
        date.checked_add_months(delta)
    }
    .filter(|d| supported(*d))
}

fn monday(date: NaiveDate) -> NaiveDate {
    date - Days::new(date.weekday().num_days_from_monday().into())
}

fn first(date: NaiveDate) -> NaiveDate {
    date.with_day(1).unwrap()
}

fn last(date: NaiveDate) -> NaiveDate {
    first(date) + Months::new(1) - Days::new(1)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Period {
    Week,
    NextWeek,
    Weekend,
    NextWeekend,
    Month,
    NextMonth,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Range {
    pub period: Period,
    start: NaiveDate,
    end: NaiveDate,
    pub selected: NaiveDate,
}

impl Range {
    fn new(period: Period, today: NaiveDate) -> Option<Self> {
        use Period::*;
        let (start, end) = match period {
            Week | NextWeek | Weekend | NextWeekend => {
                let monday = monday(today);
                let start = if matches!(period, NextWeek | NextWeekend) {
                    add_days(monday, 7)?
                } else {
                    monday
                };
                let end = add_days(start, 6)?;
                let start = if matches!(period, Weekend | NextWeekend) {
                    add_days(start, 5)?
                } else {
                    start
                };
                (start, end)
            }
            Month => (first(today), last(today)),
            NextMonth => {
                let start = add_months(first(today), 1)?;
                (start, last(start))
            }
        };
        Some(Self {
            period,
            start,
            end,
            selected: today.clamp(start, end),
        })
    }

    pub fn days(self) -> impl Iterator<Item = NaiveDate> {
        self.start
            .iter_days()
            .take((self.end - self.start).num_days() as usize + 1)
    }

    pub fn day_label(self, date: NaiveDate) -> String {
        use Period::*;
        match self.period {
            Week | Weekend => format!("本周{}", weekday(date)),
            NextWeek | NextWeekend => format!("下周{}", weekday(date)),
            Month | NextMonth => format!("{}月{}日", date.month(), date.day()),
        }
    }

    pub fn hint(self) -> String {
        format!(
            "{}月{}日 – {}月{}日",
            self.start.month(),
            self.start.day(),
            self.end.month(),
            self.end.day()
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Resolution {
    Day { date: NaiveDate, label: String },
    Range(Range),
}

#[derive(Clone, Copy)]
enum Target {
    Offset(i64),
    MonthEnd,
    Start(Period),
    Range(Period),
}

pub struct Preset {
    pub title: &'static str,
    pub aliases: &'static [&'static str],
    target: Target,
}

impl Preset {
    pub fn resolve(&self, today: NaiveDate) -> Option<Resolution> {
        let date = match self.target {
            Target::Offset(n) => add_days(today, n)?,
            Target::MonthEnd => last(today),
            Target::Start(period) => Range::new(period, today)?.start,
            Target::Range(period) => return Range::new(period, today).map(Resolution::Range),
        };
        Some(Resolution::Day {
            date,
            label: self.title.into(),
        })
    }
}

const fn preset(title: &'static str, aliases: &'static [&'static str], target: Target) -> Preset {
    Preset {
        title,
        aliases,
        target,
    }
}

use Target::{MonthEnd, Offset, Start};

pub const PRESETS: &[Preset] = &[
    preset("今天", &["today", "jt"], Offset(0)),
    preset("明天", &["tomorrow", "mt"], Offset(1)),
    preset("昨天", &["yesterday", "zt"], Offset(-1)),
    preset("后天", &["dat", "ht"], Offset(2)),
    preset(
        "本周末",
        &["weekend", "周末", "这周末", "bzm"],
        Target::Range(Period::Weekend),
    ),
    preset(
        "下周末",
        &["nextweekend", "xzm"],
        Target::Range(Period::NextWeekend),
    ),
    preset(
        "下周一",
        &["nextweek", "nextmonday", "xzy"],
        Start(Period::NextWeek),
    ),
    preset("本月底", &["eom", "月底", "月末", "byd"], MonthEnd),
    preset(
        "下月初",
        &["nextmonth", "下月一日", "xyc"],
        Start(Period::NextMonth),
    ),
    preset(
        "本周",
        &["week", "thisweek", "这周"],
        Target::Range(Period::Week),
    ),
    preset(
        "下周",
        &["下星期", "下礼拜"],
        Target::Range(Period::NextWeek),
    ),
    preset(
        "本月",
        &["month", "thismonth", "这个月"],
        Target::Range(Period::Month),
    ),
    preset("下月", &["下个月"], Target::Range(Period::NextMonth)),
];

/// Only exact expressions produce journal suggestions. Command search also
/// offers fuzzy matching against the same preset names and aliases.
pub fn resolve(query: &str, today: NaiveDate) -> Option<Resolution> {
    if query.is_empty() {
        return None;
    }
    if let Some(preset) = PRESETS
        .iter()
        .find(|p| p.title == query || p.aliases.iter().any(|a| a.eq_ignore_ascii_case(query)))
    {
        return preset.resolve(today);
    }
    expression::resolve(query, today)
}

/// Six full weeks keep the picker stable while switching months.
pub fn calendar_grid(date: NaiveDate) -> [[NaiveDate; 7]; 6] {
    let start = monday(first(date));
    std::array::from_fn(|row| std::array::from_fn(|col| start + Days::new((row * 7 + col) as u64)))
}
