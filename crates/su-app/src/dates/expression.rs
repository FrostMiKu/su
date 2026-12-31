use super::{Resolution, WEEKDAYS, add_days, add_months, monday, supported};
use chrono::{Datelike, NaiveDate};

pub(super) fn resolve(query: &str, today: NaiveDate) -> Option<Resolution> {
    let normalized: String = query
        .chars()
        .map(|c| match c {
            '０'..='９' => char::from(b'0' + (c as u32 - '０' as u32) as u8),
            '＋' => '+',
            '－' | '−' => '-',
            _ => c.to_ascii_lowercase(),
        })
        .collect();
    let value = normalized.as_str();
    let (date, label) = if let Some(day) = weekday(value, today) {
        (day, query.to_string())
    } else if value.len() == 10 && value.as_bytes()[4] == b'-' && value.as_bytes()[7] == b'-' {
        let date = NaiveDate::parse_from_str(value, "%Y-%m-%d").ok()?;
        if !supported(date) || date.to_string() != value {
            return None;
        }
        (date, "指定日期".into())
    } else {
        offset(value, today)?
    };
    Some(Resolution::Day { date, label })
}

fn weekday(value: &str, today: NaiveDate) -> Option<NaiveDate> {
    let (week, rest) = [
        ("下下", 2),
        ("上上", -2),
        ("下", 1),
        ("上", -1),
        ("本", 0),
        ("这", 0),
        ("next", 1),
        ("last", -1),
        ("this", 0),
    ]
    .into_iter()
    .find_map(|(prefix, n)| Some((Some(n), value.strip_prefix(prefix)?)))
    .unwrap_or((None, value));
    let day = if let Some(suffix) = ["周", "星期", "礼拜"]
        .into_iter()
        .find_map(|p| rest.strip_prefix(p))
    {
        match suffix {
            "天" => 6,
            _ => WEEKDAYS.iter().position(|&d| d == suffix)?,
        }
    } else {
        [
            "monday",
            "tuesday",
            "wednesday",
            "thursday",
            "friday",
            "saturday",
            "sunday",
        ]
        .iter()
        .position(|name| *name == rest || &name[..3] == rest)?
    };
    // An unqualified weekday is today or the next such weekday.
    let week =
        week.unwrap_or_else(|| i64::from(day < today.weekday().num_days_from_monday() as usize));
    add_days(monday(today), week * 7 + day as i64)
}

fn offset(value: &str, today: NaiveDate) -> Option<(NaiveDate, String)> {
    let (body, direction) = if let Some(rest) = value.strip_prefix('+') {
        (rest, 1)
    } else if let Some(rest) = value.strip_prefix('-') {
        (rest, -1)
    } else if let Some(rest) = value.strip_suffix('后') {
        (rest, 1)
    } else {
        (value.strip_suffix('前')?, -1)
    };
    let (unit, amount) = [
        ("天", "天"),
        ("日", "天"),
        ("d", "天"),
        ("周", "周"),
        ("星期", "周"),
        ("w", "周"),
        ("个月", "个月"),
        ("月", "个月"),
        ("m", "个月"),
        ("年", "年"),
        ("y", "年"),
    ]
    .into_iter()
    .find_map(|(suffix, unit)| Some((unit, body.strip_suffix(suffix)?)))?;
    let count = number(amount)?;
    let n = count.checked_mul(direction)?;
    let date = match unit {
        "天" => add_days(today, n.into())?,
        "周" => add_days(today, i64::from(n) * 7)?,
        "个月" => add_months(today, n)?,
        "年" => add_months(today, n.checked_mul(12)?)?,
        _ => return None,
    };
    let suffix = if direction > 0 { "后" } else { "前" };
    Some((date, format!("{count} {unit}{suffix}")))
}

/// Decimal digits and everyday Chinese counts through 九十九.
fn number(value: &str) -> Option<i32> {
    fn digit(value: &str) -> Option<i32> {
        match value {
            "零" | "〇" => Some(0),
            "两" => Some(2),
            _ => ["一", "二", "三", "四", "五", "六", "七", "八", "九"]
                .iter()
                .position(|&n| n == value)
                .map(|i| i as i32 + 1),
        }
    }
    if value.bytes().all(|b| b.is_ascii_digit()) {
        return value.parse().ok();
    }
    if let Some((tens, ones)) = value.split_once('十') {
        let tens = if tens.is_empty() {
            1
        } else {
            digit(tens).filter(|n| *n > 0)?
        };
        let ones = if ones.is_empty() {
            0
        } else {
            digit(ones).filter(|n| *n > 0)?
        };
        return Some(tens * 10 + ones);
    }
    digit(value)
}
