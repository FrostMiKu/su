mod context;

use crate::dates::{self, Resolution};
use crate::models::{
    ActiveEditorRef, Document, EditorSuggestionRef, completion_marker, format_completion,
};
use crate::widgets::lucide::Lucide;
use chrono::NaiveDate;
use std::borrow::Cow;
use su_core::model::{SuggestMode, format_time_hm, now_millis};
use su_core::parser::BLOCK_BREAK;

pub(crate) use context::{Scope, SlashInput, SlashQuery};

const CODE_FENCE: &str = "```";
const RULE: &str = "---";
const TABLE_ROW: &str = "|  |  |";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Action {
    Prefix(&'static str),
    Code,
    Table,
    Rule,
    Complete(SuggestMode),
    Journal(NaiveDate),
    Period(dates::Range),
    Calendar,
    DateTime,
    Time,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Command {
    action: Action,
    pub title: Cow<'static, str>,
    pub icon: Lucide,
    aliases: &'static [&'static str],
}

impl Command {
    pub fn group(&self) -> &'static str {
        match self.action {
            Action::Prefix(_) => "基础块",
            Action::Code | Action::Table | Action::Rule => "插入",
            Action::Complete(_) => "引用",
            Action::Journal(_)
            | Action::Time
            | Action::DateTime
            | Action::Period(_)
            | Action::Calendar => "日期与时间",
        }
    }

    pub fn hint(&self) -> String {
        match self.action {
            Action::Prefix(prefix) => prefix.trim_end().into(),
            Action::Code => CODE_FENCE.into(),
            Action::Table => TABLE_ROW.into(),
            Action::Rule => RULE.into(),
            Action::Complete(mode) => completion_marker(mode).into(),
            Action::Journal(day) => dates::preview(day),
            Action::Period(period) => period.hint(),
            Action::Calendar => "打开月历".into(),
            Action::Time => format_time_hm(now_millis()),
            Action::DateTime => timestamp(false),
        }
    }

    fn available(&self, scope: Scope) -> bool {
        match self.action {
            Action::Prefix(_) => scope != Scope::Inline,
            Action::Code | Action::Table | Action::Rule => scope == Scope::Empty,
            _ => true,
        }
    }

    fn rank(&self, query: &str) -> Option<u8> {
        std::iter::once(self.title.as_ref())
            .chain(self.aliases.iter().copied())
            .filter_map(|name| {
                if name == query {
                    Some(0)
                } else if name.starts_with(query) {
                    Some(1)
                } else {
                    name.contains(query).then_some(2)
                }
            })
            .min()
    }
}

impl Action {
    /// Submenus retain the original trigger. A final choice makes a single edit.
    fn apply(self, doc: &mut Document, trigger: &SlashQuery, suggest: &EditorSuggestionRef) {
        let replacement = match self {
            Action::Prefix(prefix) => prefix.into(),
            Action::Code => format!("{CODE_FENCE}\n\n{CODE_FENCE}"),
            Action::Table => format!("{TABLE_ROW}\n| --- | --- |\n{TABLE_ROW}"),
            Action::Rule => format!("{RULE}{BLOCK_BREAK}"),
            Action::Complete(mode) => completion_marker(mode).into(),
            Action::Journal(date) => journal_link(date),
            Action::DateTime => timestamp(true),
            Action::Calendar => return suggest.show_calendar(dates::today()),
            Action::Period(range) => return suggest.show_period(range),
            Action::Time => format_time_hm(now_millis()),
        };
        let offset = match self {
            Action::Code => CODE_FENCE.len() + 1,
            Action::Table => "| ".len(),
            _ => replacement.len(),
        };
        let caret = trigger.range.start + offset;
        suggest.close();
        doc.edit(trigger.range.clone(), &replacement, caret);
        doc.suggestion_pending = matches!(self, Action::Complete(_));
    }
}

const fn command(
    action: Action,
    title: &'static str,
    icon: Lucide,
    aliases: &'static [&'static str],
) -> Command {
    Command {
        action,
        title: Cow::Borrowed(title),
        icon,
        aliases,
    }
}

use Action::*;

/// Registry order also breaks ties in ranked search.
const COMMANDS: &[Command] = &[
    command(
        Prefix("- [ ] "),
        "待办事项",
        Lucide::SquareCheck,
        &["todo", "task", "db", "dbsx", "任务"],
    ),
    command(
        Prefix("# "),
        "一级标题",
        Lucide::Heading1,
        &["h1", "heading1", "yjbt", "bt1", "标题1"],
    ),
    command(
        Prefix("## "),
        "二级标题",
        Lucide::Heading2,
        &["h2", "heading2", "ejbt", "bt2", "标题2"],
    ),
    command(
        Prefix("### "),
        "三级标题",
        Lucide::Heading3,
        &["h3", "heading3", "sjbt", "bt3", "标题3"],
    ),
    command(
        Prefix("- "),
        "无序列表",
        Lucide::List,
        &["ul", "bullet", "list", "wxlb"],
    ),
    command(
        Prefix("1. "),
        "有序列表",
        Lucide::ListOrdered,
        &["ol", "number", "list", "yxlb"],
    ),
    command(Prefix("> "), "引用", Lucide::Quote, &["quote", "yy"]),
    command(Code, "代码块", Lucide::Code, &["code", "dm", "dmk"]),
    command(Table, "表格", Lucide::Table, &["table", "bg"]),
    command(Rule, "分隔线", Lucide::Minus, &["hr", "divider", "fgx"]),
    command(
        Complete(SuggestMode::WikiLink),
        "页面双链",
        Lucide::Link,
        &["link", "双链", "sl", "ymsl"],
    ),
    command(
        Complete(SuggestMode::Hashtag),
        "标签",
        Lucide::Hash,
        &["tag", "bq"],
    ),
];

const TIME_COMMANDS: &[Command] = &[
    command(
        Calendar,
        "选择日期",
        Lucide::Calendar,
        &["date", "日期", "日历", "rq", "calendar"],
    ),
    command(
        DateTime,
        "当前日期时间",
        Lucide::Clock,
        &["datetime", "日期时间", "rqsj"],
    ),
    command(
        Time,
        "当前时间",
        Lucide::Clock,
        &["time", "now", "sj", "dqsj"],
    ),
];

fn journal_link(date: NaiveDate) -> String {
    format_completion(SuggestMode::WikiLink, &dates::page(date))
}

fn timestamp(link: bool) -> String {
    let now = chrono::Local::now();
    let day = now.date_naive();
    let date = if link {
        journal_link(day)
    } else {
        dates::page(day)
    };
    format!("{date} {}", format_time_hm(now.timestamp_millis()))
}

fn day_command(date: NaiveDate, title: String) -> Command {
    Command {
        action: Journal(date),
        title: Cow::Owned(title),
        icon: Lucide::Calendar,
        aliases: &[],
    }
}

pub struct Choices {
    pub commands: Vec<Command>,
    pub selected: usize,
}

impl Choices {
    pub fn period(range: dates::Range) -> Self {
        let commands = range
            .days()
            .map(|date| day_command(date, range.day_label(date)))
            .collect();
        let selected = range
            .days()
            .position(|day| day == range.selected)
            .unwrap_or_default();
        Self { commands, selected }
    }
}

pub fn search(scope: Scope, query: &str) -> Choices {
    let today = dates::today();
    match dates::resolve(query, today) {
        Some(Resolution::Day { date, label }) => {
            return Choices {
                commands: vec![day_command(date, label)],
                selected: 0,
            };
        }
        Some(Resolution::Range(range)) => return Choices::period(range),
        None => {}
    }
    let query = query.to_ascii_lowercase();
    let dates = dates::PRESETS.iter().filter_map(|preset| {
        let (action, icon) = match preset.resolve(today)? {
            Resolution::Day { date, .. } => (
                Journal(date),
                if date > today {
                    Lucide::CalendarPlus
                } else {
                    Lucide::Calendar
                },
            ),
            Resolution::Range(range) => (Period(range), Lucide::Calendar),
        };
        Some(command(action, preset.title, icon, preset.aliases))
    });
    let mut matches: Vec<_> = COMMANDS
        .iter()
        .cloned()
        .chain(dates)
        .chain(TIME_COMMANDS.iter().cloned())
        .filter(|cmd| cmd.available(scope))
        .filter_map(|cmd| Some((cmd.rank(&query)?, cmd)))
        .collect();
    matches.sort_by_key(|(rank, _)| *rank);
    Choices {
        commands: matches.into_iter().map(|(_, command)| command).collect(),
        selected: 0,
    }
}

/// Both calendar clicks and keyboard confirmation use the original slash range.
pub fn select_date(
    editor: &ActiveEditorRef,
    suggest: &EditorSuggestionRef,
    date: NaiveDate,
) -> bool {
    let Some(trigger) = suggest.calendar_target() else {
        return false;
    };
    dates::supported(date) && apply(editor, suggest, trigger, Journal(date))
}

pub fn execute(editor: &ActiveEditorRef, suggest: &EditorSuggestionRef, command: Command) -> bool {
    let Some(trigger) = suggest.command_target(&command) else {
        return false;
    };
    apply(editor, suggest, trigger, command.action)
}

fn apply(
    editor: &ActiveEditorRef,
    suggest: &EditorSuggestionRef,
    trigger: SlashQuery,
    action: Action,
) -> bool {
    let Some(session) = editor.active() else {
        suggest.close();
        return false;
    };
    let mut doc = session.borrow_mut();
    if !trigger.is_current(&doc) {
        suggest.close();
        return false;
    }
    action.apply(&mut doc, &trigger, suggest);
    true
}
