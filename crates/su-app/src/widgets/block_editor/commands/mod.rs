mod context;

use crate::models::{
    ActiveEditorRef, Document, EditorSuggestionRef, completion_marker, format_completion,
};
use crate::widgets::lucide::Lucide;
use su_core::model::{
    SuggestMode, format_journal_day, format_time_hm, now_millis, shift_journal_day,
    today_journal_day,
};
use su_core::parser::BLOCK_BREAK;

pub(crate) use context::{Scope, SlashInput, SlashQuery};

const CODE_FENCE: &str = "```";
const RULE: &str = "---";
const TABLE_ROW: &str = "|  |  |";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Prefix(&'static str),
    Code,
    Table,
    Rule,
    Complete(SuggestMode),
    Journal(i64),
    Time,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Command {
    action: Action,
    pub title: &'static str,
    pub icon: Lucide,
    aliases: &'static [&'static str],
}

impl Command {
    pub fn group(self) -> &'static str {
        match self.action {
            Action::Prefix(_) => "基础块",
            Action::Code | Action::Table | Action::Rule => "插入",
            Action::Complete(_) => "引用",
            Action::Journal(_) | Action::Time => "日期与时间",
        }
    }

    pub fn hint(self) -> &'static str {
        match self.action {
            Action::Prefix(prefix) => prefix.trim_end(),
            Action::Code => CODE_FENCE,
            Action::Table => TABLE_ROW,
            Action::Rule => RULE,
            Action::Complete(mode) => completion_marker(mode),
            Action::Journal(_) | Action::Time => self.aliases[0],
        }
    }

    fn available(self, scope: Scope) -> bool {
        match self.action {
            Action::Prefix(_) => scope != Scope::Inline,
            Action::Code | Action::Table | Action::Rule => scope == Scope::Empty,
            Action::Complete(_) | Action::Journal(_) | Action::Time => true,
        }
    }

    fn rank(self, query: &str) -> Option<u8> {
        std::iter::once(self.title)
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

    /// Produce the entire replacement and its caret before touching the document.
    fn apply(self, doc: &mut Document, trigger: &SlashQuery) {
        let replacement = match self.action {
            Action::Prefix(prefix) => prefix.into(),
            Action::Code => format!("{CODE_FENCE}\n\n{CODE_FENCE}"),
            Action::Table => format!("{TABLE_ROW}\n| --- | --- |\n{TABLE_ROW}"),
            Action::Rule => format!("{RULE}{BLOCK_BREAK}"),
            Action::Complete(mode) => completion_marker(mode).into(),
            Action::Journal(offset) => {
                let day = shift_journal_day(today_journal_day(), offset);
                format_completion(SuggestMode::WikiLink, &format_journal_day(day))
            }
            Action::Time => format_time_hm(now_millis()),
        };
        let offset = match self.action {
            Action::Code => CODE_FENCE.len() + 1,
            Action::Table => "| ".len(),
            _ => replacement.len(),
        };
        let caret = trigger.range.start + offset;
        doc.edit(trigger.range.clone(), &replacement, caret);
        doc.suggestion_pending = matches!(self.action, Action::Complete(_));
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
        title,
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
    command(Journal(0), "今天", Lucide::Calendar, &["today", "jt"]),
    command(
        Journal(1),
        "明天",
        Lucide::CalendarPlus,
        &["tomorrow", "mt"],
    ),
    command(
        Time,
        "当前时间",
        Lucide::Clock,
        &["time", "now", "sj", "dqsj"],
    ),
];

pub fn search(scope: Scope, query: &str) -> Vec<Command> {
    let query = query.to_ascii_lowercase();
    let mut matches: Vec<_> = COMMANDS
        .iter()
        .copied()
        .filter(|cmd| cmd.available(scope))
        .filter_map(|cmd| Some((cmd.rank(&query)?, cmd)))
        .collect();
    matches.sort_by_key(|(rank, _)| *rank);
    matches.into_iter().map(|(_, command)| command).collect()
}

/// Keyboard and pointer acceptance share the same guard against stale menu events.
pub fn execute(editor: &ActiveEditorRef, suggest: &EditorSuggestionRef, command: Command) -> bool {
    let Some(trigger) = suggest.command_target(command) else {
        return false;
    };
    suggest.close();
    let Some(session) = editor.active() else {
        return false;
    };
    let mut doc = session.borrow_mut();
    if !trigger.is_current(&doc) {
        return false;
    }
    command.apply(&mut doc, &trigger);
    true
}
