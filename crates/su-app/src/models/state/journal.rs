use super::{AppState, JournalPageBundle};

impl AppState {
    pub(super) fn replace_journal(
        &mut self,
        mut days: Vec<JournalPageBundle>,
        draft: Option<&str>,
    ) {
        // Keep a draft in date order, with the new local day at the top.
        if let Some(name) = draft
            && let Some(entry) = self.journal_days.iter().find(|d| d.page.name == name)
            && let Err(index) =
                days.binary_search_by(|d| entry.page.journal_day.cmp(&d.page.journal_day))
            && index > 0
        {
            days.insert(index, entry.clone());
        }
        self.journal_days = days;
    }

    pub(super) fn append_journal(&mut self, days: Vec<JournalPageBundle>) {
        for bundle in days {
            if let Some(existing) = self
                .journal_days
                .iter_mut()
                .find(|d| d.page.name == bundle.page.name)
            {
                *existing = bundle;
            } else {
                self.journal_days.push(bundle);
            }
        }
        self.journal_days
            .sort_by_key(|a| std::cmp::Reverse(a.page.journal_day));
    }

    pub(super) fn journal_revision(&self, day: i32) -> u64 {
        self.journal_reset
            .filter(|&(date, _)| date == day)
            .map_or(0, |(_, revision)| revision)
    }

    pub(super) fn reset_today(&mut self) {
        if let Some(day) = self.journal_today() {
            self.journal_reset = Some((day, self.journal_revision(day).wrapping_add(1)));
        }
    }
}
