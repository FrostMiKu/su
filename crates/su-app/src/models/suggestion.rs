use super::Document;
use crate::dates::{self, Resolution};
use crate::widgets::block_editor::commands::{self, Command, SlashInput, SlashQuery};
use chrono::NaiveDate;
use mirui::prelude::*;
use std::ops::Range;
use su_core::model::{SuggestItem, SuggestMode};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SuggestionMenu {
    #[default]
    Closed,
    Link(SuggestMode),
    Slash,
    Calendar(NaiveDate),
}

impl SuggestionMenu {
    pub fn calendar_date(self) -> Option<NaiveDate> {
        match self {
            Self::Calendar(date) => Some(date),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LinkChoice {
    pub page_name: String,
    pub detail: String,
    pub alias: Option<String>,
}

impl From<SuggestItem> for LinkChoice {
    fn from(item: SuggestItem) -> Self {
        Self {
            page_name: item.page_name,
            detail: item.backlink_count.to_string(),
            alias: item.matched_alias,
        }
    }
}

fn journal_choices(query: &str) -> Vec<LinkChoice> {
    // Short pinyin aliases are useful for commands and often literal page names.
    if query.is_ascii() && query.len() <= 2 {
        return vec![];
    }
    let days = match dates::resolve(query, dates::today()) {
        Some(Resolution::Day { date, .. }) => vec![date],
        Some(Resolution::Range(range)) => {
            let mut days = vec![range.selected];
            if matches!(
                range.period,
                dates::Period::Weekend | dates::Period::NextWeekend
            ) {
                days.extend(range.days().filter(|&date| date != range.selected));
            }
            days
        }
        None => return vec![],
    };
    let mut choices: Vec<_> = days
        .into_iter()
        .map(|date| LinkChoice {
            page_name: dates::page(date),
            detail: format!("周{} · 日记", dates::weekday(date)),
            alias: None,
        })
        .collect();
    if !choices.iter().any(|item| item.page_name == query) {
        choices.push(LinkChoice {
            page_name: query.into(),
            detail: "页面".into(),
            alias: None,
        });
    }
    choices
}

pub const LINK_LIMIT: usize = 8;

#[model]
#[derive(Default)]
pub struct EditorSuggestion {
    #[observe]
    pub menu: SuggestionMenu,
    #[observe]
    pub selected_idx: usize,
    #[observe]
    pub query: String,
    #[observe]
    pub items: Vec<LinkChoice>,
    local_choices: usize,
    #[observe]
    pub commands: Vec<Command>,
    link_range: Range<usize>,
    latest_request_id: u64,
    slash: Option<SlashQuery>,
    reveal: bool,
}

#[model]
impl EditorSuggestion {
    pub fn open(&self) -> bool {
        self.menu != SuggestionMenu::Closed
    }

    pub fn begin_query(
        &mut self,
        mode: SuggestMode,
        trigger_start: usize,
        trigger_end: usize,
        query: String,
    ) {
        self.close();
        self.latest_request_id = self.latest_request_id.wrapping_add(1);
        self.menu = SuggestionMenu::Link(mode);
        self.link_range = trigger_start..trigger_end;
        if mode == SuggestMode::WikiLink {
            self.items = journal_choices(&query);
        }
        self.local_choices = self.items.len();
        self.query = query;
    }

    pub fn latest_request_id(&self) -> u64 {
        self.latest_request_id
    }

    pub fn link_target(&self) -> Option<(SuggestMode, Range<usize>)> {
        match self.menu {
            SuggestionMenu::Link(mode) => Some((mode, self.link_range.clone())),
            _ => None,
        }
    }

    pub fn set_results(&mut self, request_id: u64, mode: SuggestMode, items: Vec<SuggestItem>) {
        if request_id != self.latest_request_id || self.menu != SuggestionMenu::Link(mode) {
            return;
        }
        self.items.truncate(self.local_choices);
        for item in items {
            if self.items.len() >= LINK_LIMIT {
                break;
            }
            if !self.items.iter().any(|row| row.page_name == item.page_name) {
                self.items.push(item.into());
            }
        }
        if self.selected_idx >= self.items.len() {
            self.selected_idx = 0;
        }
    }

    /// A fresh trigger must come from typed text. Esc, paste and cursor movement
    /// drop the tracked range, even when it still looks like a valid command.
    #[native(skip)]
    pub fn update_slash(&mut self, doc: &Document, typed: Option<SlashInput>) {
        if typed.is_none() && self.slash.is_none() && !self.open() {
            return;
        }
        let trigger = match typed {
            Some(input) => input.query(doc),
            None => self.slash.as_ref().and_then(|q| q.resume(doc)),
        };
        self.close();
        if let Some(trigger) = trigger {
            self.set_choices(commands::search(trigger.scope, &trigger.text));
            self.slash = Some(trigger);
        }
    }

    pub fn selected_command(&self) -> Option<Command> {
        self.commands.get(self.selected_idx).cloned()
    }

    pub fn show_period(&mut self, range: dates::Range) {
        self.set_choices(commands::Choices::period(range));
    }

    pub fn show_calendar(&mut self, day: NaiveDate) {
        if self.slash.is_some() {
            self.suspend();
            self.menu = SuggestionMenu::Calendar(day);
        }
    }

    pub fn calendar_target(&self) -> Option<SlashQuery> {
        match self.menu {
            SuggestionMenu::Calendar(_) => self.slash.clone(),
            _ => None,
        }
    }

    pub fn command_target(&self, command: &Command) -> Option<SlashQuery> {
        if self.menu != SuggestionMenu::Slash || !self.commands.contains(command) {
            return None;
        }
        self.slash.clone()
    }

    pub fn pending_reveal(&self) -> Option<Command> {
        self.reveal.then(|| self.selected_command()).flatten()
    }

    pub fn revealed(&mut self) {
        self.reveal = false;
    }

    /// Temporarily yield the keys and caret to an input method.
    pub fn suspend(&mut self) {
        self.menu = SuggestionMenu::Closed;
        self.items.clear();
        self.commands.clear();
        self.selected_idx = 0;
        self.reveal = false;
    }

    pub fn close(&mut self) {
        self.suspend();
        self.slash = None;
    }

    pub fn move_up(&mut self) {
        self.step(true);
    }

    pub fn move_down(&mut self) {
        self.step(false);
    }

    /// Link completion can also create a page from a non-empty query.
    pub fn active_completion_target(&self) -> Option<String> {
        self.link_target()?;
        if let Some(item) = self.items.get(self.selected_idx) {
            return Some(item.page_name.clone());
        }
        let query = self.query.trim();
        (!query.is_empty()).then(|| query.to_string())
    }
}

impl EditorSuggestion {
    fn set_choices(&mut self, choices: commands::Choices) {
        self.commands = choices.commands;
        self.selected_idx = choices.selected;
        if !self.commands.is_empty() {
            self.menu = SuggestionMenu::Slash;
            self.reveal = true;
        }
    }

    fn step(&mut self, back: bool) {
        let len = match self.menu {
            SuggestionMenu::Closed | SuggestionMenu::Calendar(_) => 0,
            SuggestionMenu::Link(_) => self.items.len(),
            SuggestionMenu::Slash => self.commands.len(),
        };
        if len > 0 {
            self.selected_idx = (self.selected_idx + if back { len - 1 } else { 1 }) % len;
            self.reveal = self.menu == SuggestionMenu::Slash;
        }
    }
}
