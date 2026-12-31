use std::{cell::RefCell, collections::HashSet, ops::Range};

use regex::{Regex, RegexBuilder};

use crate::{
    FileId, Filter, Finder, Level, LevelSet, Line, LineId, MatchCount, OTHER_LEVEL, Op, Selection,
    Severity, Term, about_message, parse_query, parse_severity, phrase,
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
    in_message: Vec<(Finder, Op)>,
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
        let mut query = parse_query(&filter.text, |name| {
            name == "level" || about_message(name) || is_field(name)
        });
        let mut in_message = Vec::new();
        query.terms.retain(|term| {
            let apart = about_message(&term.field) && !is_field(&term.field);
            if apart && !term.op.compares() {
                let finder = Finder::new(&term.value, filter.match_case);
                in_message.push((finder, term.op));
                return false;
            }
            true
        });
        if !filter.regex {
            query.text = phrase(&query.text).into_owned();
        }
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
            in_message,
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

    pub fn reads_message(&self) -> bool {
        !self.in_message.is_empty() || matches!(self.text, Text::Plain(..) | Text::Pattern(_))
    }

    pub fn field_terms(&self) -> impl Iterator<Item = &Term> {
        self.terms.iter().filter(|term| term.field != "level")
    }

    pub fn reads_text(&self) -> bool {
        !self.terms.is_empty()
            || !self.in_message.is_empty()
            || matches!(self.text, Text::Plain(..) | Text::Pattern(_))
    }

    pub fn judge(&self, line: &Line, levels: &LevelSet) -> Option<Verdict> {
        let severity = line.severity.as_ref();
        let fields: Vec<(&str, &str)> = line
            .fields
            .iter()
            .map(|(name, value)| (&**name, value))
            .collect();
        self.judge_parts(line.id, severity, &line.message, &fields, levels)
    }

    pub fn judge_parts<S: AsRef<str>>(
        &self,
        id: LineId,
        severity: Option<&Severity>,
        message: &str,
        fields: &[(S, S)],
        levels: &LevelSet,
    ) -> Option<Verdict> {
        self.verdict(id, severity, message, Some(fields), levels)
    }

    pub fn judge_indexed(
        &self,
        id: LineId,
        severity: Option<&Severity>,
        levels: &LevelSet,
    ) -> Option<Verdict> {
        self.verdict::<&str>(id, severity, "", None, levels)
    }

    fn verdict<S: AsRef<str>>(
        &self,
        id: LineId,
        severity: Option<&Severity>,
        message: &str,
        fields: Option<&[(S, S)]>,
        levels: &LevelSet,
    ) -> Option<Verdict> {
        if !self.range.contains(id.at) || self.hidden_files.contains(&id.file_id()) {
            return None;
        }
        let level = severity.and_then(|severity| levels.resolve(severity));
        let terms_fit = self.terms.iter().all(|term| {
            if term.field == "level" {
                level.is_some_and(|level| level_fits(term, level, levels))
            } else {
                fields.is_none_or(|fields| {
                    fields.iter().any(|(name, value)| {
                        name.as_ref() == term.field && term.fits(value.as_ref())
                    })
                })
            }
        });
        let message_fits = self
            .in_message
            .iter()
            .all(|(wanted, op)| wanted.is_match(message) == (*op == Op::Is));
        if !terms_fit || !message_fits {
            return None;
        }
        let name = level.map_or(OTHER_LEVEL, |level| &level.name);
        let shown = !self.hidden_levels.contains(name);
        let hit = shown
            && match &self.text {
                Text::Empty => !self.terms.is_empty() || !self.in_message.is_empty(),
                Text::Broken => false,
                _ => self.found(message, fields.unwrap_or_default()),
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
        if matches(&joined) {
            return true;
        }
        joined.clear();
        joined.push_str(message);
        for (name, value) in fields {
            for part in [" · ", name.as_ref(), ": ", value.as_ref()] {
                joined.push_str(part);
            }
        }
        matches(&joined)
    }
}

fn level_fits(term: &Term, level: &Level, levels: &LevelSet) -> bool {
    let named = level.name.eq_ignore_ascii_case(&term.value);
    match term.op {
        Op::Is => named,
        Op::Not => !named,
        op => parse_severity(&term.value)
            .or_else(|| {
                let name = Severity::Name(term.value.clone());
                levels.resolve(&name).map(|wanted| wanted.severity)
            })
            .is_some_and(|wanted| op.allows(level.severity.cmp(&wanted))),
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
            fields: vec![(Arc::from("gateway"), Arc::from("north"))].into(),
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
            only_unfit: false,
            range: Selection::everything(0),
            hidden_files: HashSet::new(),
            hidden_levels: HashSet::new(),
        }
    }

    fn judge(filter: &Filter, line: &Line) -> Option<Verdict> {
        Matcher::new(filter, |name| name == "gateway" || name == "ms")
            .judge(line, &LevelSet::default())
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
    fn levels_and_numbers_compare() {
        let mut slow = line("warn", "slow");
        slow.fields = vec![
            (Arc::from("gateway"), Arc::from("north")),
            (Arc::from("ms"), Arc::from("900")),
        ]
        .into();
        let shown = |text: &str| judge(&filter(text), &slow).is_some();
        assert!(shown("level>=warn") && shown("level>=Warning") && shown("level<error"));
        assert!(!shown("level>warn") && !shown("level<=info") && shown("level!=info"));
        assert!(!shown("level>loud"));
        assert!(shown("ms>500 ms<1000") && !shown("ms>900"));
        assert!(shown("gateway!=north2") && !shown("gateway!=north"));
        assert!(shown("message=slow") && shown("msg=\"low\"") && !shown("message=north"));
        assert!(shown("message!=north") && !shown("message!=SLOW"));
        let hit = |text: &str| judge(&filter(text), &slow).unwrap().hit;
        assert!(hit("\"slow\"") && hit("\"slow") && hit("message=slow"));
        assert!(hit("\"slow\" ms>5") && !hit("\"slow ms\""));
        assert!(hit("slow · gateway: north") && hit("ms: 900") && !hit("ms: 901"));
    }

    #[test]
    fn a_hidden_level_is_still_counted_and_a_broken_pattern_says_so() {
        let mut hidden = filter("");
        hidden.hidden_levels.insert("Error".into());
        let verdict = judge(&hidden, &line("error", "x")).unwrap();
        assert_eq!((verdict.level, verdict.shown), (Some(3), false));
        let unknown = line("fail ?", "x");
        assert!(judge(&hidden, &unknown).unwrap().shown);
        hidden.hidden_levels.insert(OTHER_LEVEL.into());
        let verdict = judge(&hidden, &unknown).unwrap();
        assert_eq!((verdict.level, verdict.shown), (None, false));
        let mut broken = filter("(");
        broken.regex = true;
        let matcher = Matcher::new(&broken, |_| false);
        assert_eq!(matcher.count(0), MatchCount::InvalidPattern);
        assert!(!matcher.hits_only());
    }
}
