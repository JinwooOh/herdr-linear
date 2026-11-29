use std::time::Instant;

use ratatui::widgets::ListState;

use crate::{linear, worker::Job};

/// A Linear fetch for one list of issues, given the Account's API key.
pub type Fetch = fn(&str) -> anyhow::Result<Vec<linear::Issue>>;

/// One list of an Account's issues and everything tracked about loading it.
pub struct IssueList {
    pub issues: Vec<linear::Issue>,
    /// Indices into `issues` of the issues matching the search, in list order.
    pub shown: Vec<usize>,
    /// Indexes `shown`, not `issues`.
    pub selection: ListState,
    /// The lowercased search query; empty shows every issue.
    query: String,
    pub error: Option<String>,
    pub(super) pending: Option<Job<Vec<linear::Issue>>>,
    /// When this list last started or finished a fetch; `None` means a refresh is due now.
    pub(super) refreshed: Option<Instant>,
}

impl Default for IssueList {
    fn default() -> Self {
        Self {
            issues: Vec::new(),
            shown: Vec::new(),
            selection: ListState::default(),
            query: String::new(),
            error: None,
            pending: None,
            refreshed: Some(Instant::now()),
        }
    }
}

impl IssueList {
    /// Starts `fetch` in the background unless a fetch for this list is already running.
    pub(super) fn refresh(&mut self, key: &Result<String, String>, fetch: Fetch) {
        if self.pending.is_some() {
            return;
        }
        self.refreshed = Some(Instant::now());
        let key = match key {
            Ok(key) => key.clone(),
            Err(error) => {
                self.error = Some(error.clone());
                return;
            }
        };
        match Job::spawn(move || fetch(&key)) {
            Ok(job) => self.pending = Some(job),
            Err(error) => self.error = Some(error),
        }
    }

    /// Applies the running fetch's result once it has arrived.
    pub(super) fn poll(&mut self) {
        let Some(job) = &self.pending else { return };
        if let Some(result) = job.poll() {
            self.pending = None;
            self.refreshed = Some(Instant::now());
            match result {
                Ok(issues) => {
                    self.apply_snapshot(issues);
                    self.error = None;
                }
                Err(error) => self.error = Some(error),
            }
        }
    }

    /// Drops the running fetch, whose result may predate a write, and makes a refresh due.
    pub(super) fn drop_fetch(&mut self) {
        self.pending = None;
        self.refreshed = None;
    }

    pub(super) fn apply_snapshot(&mut self, mut issues: Vec<linear::Issue>) {
        let selected_id = self.selected().map(|issue| issue.id.clone());
        let old_index = self.selection.selected().unwrap_or(0);
        // A complete membership snapshot reconciles completed/unassigned/deleted issues.
        // Keep unchanged objects by updatedAt; delta-only queries miss removals.
        let old: std::collections::HashMap<_, _> = std::mem::take(&mut self.issues)
            .into_iter()
            .map(|i| (i.id.clone(), i))
            .collect();
        for issue in &mut issues {
            if let Some(previous) = old
                .get(&issue.id)
                .filter(|old| old.updated_at == issue.updated_at)
            {
                *issue = previous.clone();
            }
        }
        issues.sort_by(|a, b| {
            b.is_in_review()
                .cmp(&a.is_in_review())
                .then(b.updated_at.cmp(&a.updated_at))
                .then(a.id.cmp(&b.id))
        });
        self.issues = issues;
        self.reshow(selected_id, old_index);
    }

    /// Shows only the issues matching `query`. The selected issue stays selected if it
    /// still matches; otherwise the first match is selected.
    pub(super) fn set_query(&mut self, query: &str) {
        let query = query.to_lowercase();
        if query == self.query {
            return;
        }
        let selected_id = self.selected().map(|issue| issue.id.clone());
        self.query = query;
        self.reshow(selected_id, 0);
    }

    /// Rebuilds `shown` and selects `selected_id` if shown, else the shown issue at `fallback`.
    fn reshow(&mut self, selected_id: Option<String>, fallback: usize) {
        self.shown = (0..self.issues.len())
            .filter(|&i| self.issues[i].matches(&self.query))
            .collect();
        let index = selected_id
            .and_then(|id| self.shown.iter().position(|&i| self.issues[i].id == id))
            .unwrap_or(fallback.min(self.shown.len().saturating_sub(1)));
        self.selection.select(if self.shown.is_empty() {
            None
        } else {
            Some(index)
        });
    }

    pub fn selected(&self) -> Option<&linear::Issue> {
        self.selection
            .selected()
            .and_then(|i| self.shown.get(i))
            .and_then(|&i| self.issues.get(i))
    }

    pub fn shown_issues(&self) -> impl Iterator<Item = &linear::Issue> {
        self.shown.iter().map(|&i| &self.issues[i])
    }

    pub fn loading(&self) -> bool {
        self.pending.is_some()
    }
}

#[cfg(test)]
mod tests;
