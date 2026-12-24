use std::{cell::RefCell, collections::HashSet, ops::Range};

use regex::{Regex, RegexBuilder};

use crate::{
    FileId, Filter, Finder, LevelSet, Line, LineId, MatchCount, Selection, Severity, Term,
    parse_query,
};

#[derive(Debug)]
enum Text {
    Empty,
    Plain(Finder, bool),
    Pattern(Regex),
    Broken,
}

#[derive(Debug)]
pub struct Matcher {
    range: Selection,
    hidden_files: HashSet<FileId>,
    hidden_levels: HashSet<String>,
    terms: Vec<Term>,
    text: Text,
    typed: bool,
    only_matches: bool,
    joined: RefCell<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Verdict {
    pub level: Option<usize>,
    pub shown: bool,
    pub hit: bool,
}

impl Matcher {
    pub fn new(filter: &Filter, is_field: impl Fn(&str) -> bool) -> Self {
        let query = parse_query(&filter.text, |name| name == "level" || is_field(name));
        let text = if query.text.is_empty() {
            Text::Empty
        } else if filter.regex {
            RegexBuilder::new(&query.text)
                .case_insensitive(!filter.match_case)
                .build()
                .map_or(Text::Broken, Text::Pattern)
        } else {
            let spans = query.text.contains(['=', ' ']);
            Text::Plain(Finder::new(&query.text, filter.match_case), spans)
        };
        Self {
            range: filter.range,
            hidden_files: filter.hidden_files.clone(),
            hidden_levels: filter.hidden_levels.clone(),
            terms: query.terms,
            text,
            typed: !filter.text.trim().is_empty(),
            only_matches: filter.only_matches,
            joined: RefCell::default(),
        }
    }

    pub fn terms(&self) -> &[Term] {
        &self.terms
    }

    pub fn searches(&self) -> bool {
        self.typed
    }

    pub fn hits_only(&self) -> bool {
        self.only_matches && self.typed && !matches!(self.text, Text::Broken)
    }

    pub fn count(&self, hits: usize) -> MatchCount {
        match self.text {
            Text::Broken => MatchCount::InvalidPattern,
            _ if self.typed => MatchCount::Found(hits),
            _ => MatchCount::None,
        }
    }

    pub fn reads_text(&self) -> bool {
        !self.terms.is_empty() || matches!(self.text, Text::Plain(..) | Text::Pattern(_))
    }

    pub fn judge(&self, line: &Line, levels: &LevelSet) -> Option<Verdict> {
        let severity = line.severity.as_ref();
        self.judge_parts(line.id, severity, &line.message, &line.fields, levels)
    }

    pub fn judge_parts<S: AsRef<str>>(
        &self,
        id: LineId,
        severity: Option<&Severity>,
        message: &str,
        fields: &[(S, S)],
        levels: &LevelSet,
    ) -> Option<Verdict> {
        if !self.range.contains(id.at) || self.hidden_files.contains(&id.file_id()) {
            return None;
        }
        let level = severity.and_then(|severity| levels.resolve(severity));
        let terms_fit = self.terms.iter().all(|term| {
            if term.field == "level" {
                level.is_some_and(|level| level.name.eq_ignore_ascii_case(&term.value))
            } else {
                fields.iter().any(|(name, value)| {
                    name.as_ref() == term.field && value.as_ref().eq_ignore_ascii_case(&term.value)
                })
            }
        });
        if !terms_fit {
            return None;
        }
        let shown = level.is_none_or(|level| !self.hidden_levels.contains(&level.name));
        let hit = shown
            && match &self.text {
                Text::Empty => !self.terms.is_empty(),
                Text::Broken => false,
                _ => self.found(message, fields),
            };
        Some(Verdict {
            level: level.and_then(|found| {
                levels
                    .iter()
                    .position(|level| level.severity == found.severity)
            }),
            shown,
            hit,
        })
    }

    pub fn ranges(&self, text: &str) -> Vec<Range<usize>> {
        match &self.text {
            Text::Plain(finder, _) => finder.find_all(text),
            Text::Pattern(pattern) => pattern
                .find_iter(text)
                .map(|found| found.range())
                .filter(|range| !range.is_empty())
                .collect(),
            _ => Vec::new(),
        }
    }

    fn found<S: AsRef<str>>(&self, message: &str, fields: &[(S, S)]) -> bool {
        let matches = |text: &str| match &self.text {
            Text::Plain(finder, _) => finder.is_match(text),
            Text::Pattern(pattern) => pattern.find_iter(text).any(|found| !found.is_empty()),
            _ => false,
        };
        if matches(message) {
            return true;
        }
        if matches!(self.text, Text::Plain(_, false)) {
            return fields
                .iter()
                .any(|(name, value)| matches(name.as_ref()) || matches(value.as_ref()));
        }
        let mut joined = self.joined.borrow_mut();
        joined.clear();
        for (name, value) in fields {
            if !joined.is_empty() {
                joined.push(' ');
            }
            for part in [name.as_ref(), "=", value.as_ref()] {
                joined.push_str(part);
            }
        }
        matches(&joined)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::SourceId;

    fn line(level: &str, message: &str) -> Line {
        Line {
            id: LineId {
                at: 100,
                source: SourceId(1),
                file: 1,
                offset: 0,
            },
            severity: Some(Severity::Name(level.into())),
            message: message.into(),
            fields: vec![(Arc::from("gateway"), Arc::from("north"))],
            raw: message.into(),
            fits: true,
        }
    }

    fn filter(text: &str) -> Filter {
        Filter {
            text: text.into(),
            match_case: false,
            regex: false,
            only_matches: false,
            range: Selection::everything(0),
            hidden_files: HashSet::new(),
            hidden_levels: HashSet::new(),
        }
    }

    fn judge(filter: &Filter, line: &Line) -> Option<Verdict> {
        Matcher::new(filter, |name| name == "gateway").judge(line, &LevelSet::default())
    }

    #[test]
    fn terms_narrow_and_text_marks() {
        let error = line("error", "Timed out");
        assert!(judge(&filter("level=Error"), &error).unwrap().hit);
        assert!(judge(&filter("level=Warn"), &error).is_none());
        assert!(judge(&filter("gateway=NORTH timed"), &error).unwrap().hit);
        assert!(!judge(&filter("missing"), &error).unwrap().hit);
        assert!(judge(&filter("nort"), &error).unwrap().hit);
        assert!(judge(&filter("way=nor"), &error).unwrap().hit);
    }

    #[test]
    fn a_hidden_level_is_still_counted_and_a_broken_pattern_says_so() {
        let mut hidden = filter("");
        hidden.hidden_levels.insert("Error".into());
        let verdict = judge(&hidden, &line("error", "x")).unwrap();
        assert_eq!((verdict.level, verdict.shown), (Some(3), false));
        let mut broken = filter("(");
        broken.regex = true;
        let matcher = Matcher::new(&broken, |_| false);
        assert_eq!(matcher.count(0), MatchCount::InvalidPattern);
        assert!(!matcher.hits_only());
    }
}
