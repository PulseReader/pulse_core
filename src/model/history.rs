#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SavedQuery {
    pub text: String,
    pub match_case: bool,
    pub regex: bool,
}

impl SavedQuery {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            ..Self::default()
        }
    }

    pub fn note(&self) -> String {
        [
            (self.match_case, "Match case"),
            (self.regex, "Regular expression"),
        ]
        .into_iter()
        .filter_map(|(on, name)| on.then_some(name))
        .collect::<Vec<_>>()
        .join(", ")
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct QueryHistory {
    pub saved: Vec<SavedQuery>,
    pub recent: Vec<SavedQuery>,
}

impl QueryHistory {
    pub const RECENT: usize = 8;

    pub fn is_saved(&self, query: &SavedQuery) -> bool {
        self.saved.contains(query)
    }

    pub fn remember(&mut self, query: SavedQuery) {
        if query.text.is_empty() {
            return;
        }
        self.recent.retain(|old| *old != query);
        self.recent.insert(0, query);
        self.recent.truncate(Self::RECENT);
    }

    pub fn save(&mut self, query: SavedQuery) {
        if !query.text.is_empty() && !self.is_saved(&query) {
            self.saved.insert(0, query);
        }
    }

    pub fn unsave(&mut self, query: &SavedQuery) {
        self.saved.retain(|old| old != query);
        self.remember(query.clone());
    }

    pub fn clear_recent(&mut self) {
        self.recent.clear();
    }

    pub fn unsaved_recent(&self) -> impl Iterator<Item = &SavedQuery> {
        self.recent.iter().filter(|query| !self.is_saved(query))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_the_latest_without_repeats() {
        let mut history = QueryHistory::default();
        for n in 0..12 {
            history.remember(SavedQuery::new(n.to_string()));
        }
        history.remember(SavedQuery::new("7"));
        history.remember(SavedQuery::new(""));
        let texts: Vec<_> = history.recent.iter().map(|q| q.text.as_str()).collect();
        assert_eq!(texts, ["7", "11", "10", "9", "8", "6", "5", "4"]);
        let regex = SavedQuery {
            regex: true,
            ..SavedQuery::new("7")
        };
        history.remember(regex.clone());
        assert_eq!(history.recent[..2], [regex, SavedQuery::new("7")]);
    }

    #[test]
    fn saved_searches_leave_and_rejoin_the_recent_list() {
        let mut history = QueryHistory::default();
        let query = SavedQuery::new("level=Error");
        history.remember(query.clone());
        history.save(query.clone());
        history.save(query.clone());
        assert_eq!(history.saved.len(), 1);
        assert_eq!(history.unsaved_recent().count(), 0);
        history.unsave(&query);
        assert_eq!(history.unsaved_recent().collect::<Vec<_>>(), [&query]);
    }
}
