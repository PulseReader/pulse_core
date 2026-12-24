use std::ops::Range;

use memchr::{memchr2_iter, memmem};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Term {
    pub field: String,
    pub value: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query {
    pub terms: Vec<Term>,
    pub text: String,
}

pub fn parse_query(input: &str, is_field: impl Fn(&str) -> bool) -> Query {
    let mut query = Query::default();
    let mut text = String::new();
    let mut at = 0;
    for (range, word) in words(input) {
        match as_term(word) {
            Some(term) if is_field(&term.field) => {
                text.push_str(&input[at..range.start]);
                query.terms.push(term);
                at = range.end;
            }
            _ => {}
        }
    }
    text.push_str(&input[at..]);
    query.text = text.trim().to_string();
    query
}

pub fn toggle_term(input: &str, field: &str, value: &str) -> String {
    let mut applied = false;
    let mut kept: Vec<&str> = Vec::new();
    for (_, word) in words(input) {
        match as_term(word) {
            Some(term) if term.field == field => applied |= term.value.eq_ignore_ascii_case(value),
            _ => kept.push(word),
        }
    }
    let mut out = kept.join(" ");
    if !applied {
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(&term_text(field, value));
    }
    out
}

pub fn has_term(input: &str, field: &str, value: &str) -> bool {
    words(input)
        .filter_map(|(_, word)| as_term(word))
        .any(|term| term.field == field && term.value.eq_ignore_ascii_case(value))
}

pub fn term_text(field: &str, value: &str) -> String {
    if value.is_empty() || value.contains(|c: char| c.is_whitespace() || c == '"') {
        let value = value.replace('\\', "\\\\").replace('"', "\\\"");
        format!("{field}=\"{value}\"")
    } else {
        format!("{field}={value}")
    }
}

pub fn find_all(haystack: &str, needle: &str, match_case: bool) -> Vec<Range<usize>> {
    Finder::new(needle, match_case).find_all(haystack)
}

#[derive(Clone, Debug)]
pub struct Finder(Needle);

#[derive(Clone, Debug)]
enum Needle {
    Empty,
    Exact(Box<memmem::Finder<'static>>),
    AnyCase {
        chars: Vec<char>,
        ascii: Option<Vec<u8>>,
    },
}

impl Finder {
    pub fn new(needle: &str, match_case: bool) -> Self {
        if needle.is_empty() {
            return Self(Needle::Empty);
        }
        if match_case {
            let finder = memmem::Finder::new(needle).into_owned();
            return Self(Needle::Exact(Box::new(finder)));
        }
        let chars: Vec<char> = needle.chars().flat_map(char::to_lowercase).collect();
        let ascii = chars
            .iter()
            .all(char::is_ascii)
            .then(|| chars.iter().map(|c| *c as u8).collect());
        Self(Needle::AnyCase { chars, ascii })
    }

    pub fn is_match(&self, haystack: &str) -> bool {
        self.matches(haystack).next().is_some()
    }

    pub fn find_all(&self, haystack: &str) -> Vec<Range<usize>> {
        self.matches(haystack).collect()
    }

    pub fn matches<'a>(&'a self, haystack: &'a str) -> impl Iterator<Item = Range<usize>> + 'a {
        let plain = match &self.0 {
            Needle::AnyCase {
                ascii: Some(needle),
                ..
            } => haystack.is_ascii() || !has_lookalike(needle, haystack),
            _ => false,
        };
        let mut at = 0;
        std::iter::from_fn(move || {
            let hit = self.next_match(haystack, at, plain)?;
            at = hit.end;
            Some(hit)
        })
    }

    fn next_match(&self, haystack: &str, from: usize, plain: bool) -> Option<Range<usize>> {
        match &self.0 {
            Needle::Empty => None,
            Needle::Exact(finder) => {
                let start = from + finder.find(&haystack.as_bytes()[from..])?;
                Some(start..start + finder.needle().len())
            }
            Needle::AnyCase {
                ascii: Some(needle),
                ..
            } if plain => {
                let bytes = haystack.as_bytes();
                let starts = bytes.get(from..(bytes.len() + 1).checked_sub(needle.len())?)?;
                memchr2_iter(needle[0], needle[0].to_ascii_uppercase(), starts)
                    .map(|at| from + at)
                    .find(|&at| bytes[at..at + needle.len()].eq_ignore_ascii_case(needle))
                    .map(|at| at..at + needle.len())
            }
            Needle::AnyCase { chars, .. } => {
                haystack[from..].char_indices().find_map(|(offset, _)| {
                    let start = from + offset;
                    let length = lowercase_prefix(&haystack[start..], chars)?;
                    Some(start..start + length)
                })
            }
        }
    }
}

const LOOKALIKES: [(u8, char); 2] = [(b'i', '\u{130}'), (b'k', '\u{212A}')];

fn has_lookalike(needle: &[u8], haystack: &str) -> bool {
    LOOKALIKES
        .iter()
        .any(|&(letter, other)| needle.contains(&letter) && haystack.contains(other))
}

fn lowercase_prefix(text: &str, wanted: &[char]) -> Option<usize> {
    let mut wanted = wanted.iter().peekable();
    let mut length = 0;
    for c in text.chars() {
        if wanted.peek().is_none() {
            break;
        }
        for lower in c.to_lowercase() {
            if wanted.next() != Some(&lower) {
                return None;
            }
        }
        length += c.len_utf8();
    }
    wanted.peek().is_none().then_some(length)
}

fn as_term(word: &str) -> Option<Term> {
    let (field, value) = word.split_once('=')?;
    let ok = !field.is_empty()
        && field
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | '-' | '@'));
    let quoted = value.len() >= 2 && value.starts_with('"') && value.ends_with('"');
    let value = if quoted {
        unescape(&value[1..value.len() - 1])
    } else {
        value.to_string()
    };
    (ok && (quoted || !value.is_empty())).then(|| Term {
        field: field.into(),
        value,
    })
}

fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match chars.peek() {
            Some(&next @ ('"' | '\\')) if c == '\\' => {
                out.push(next);
                chars.next();
            }
            _ => out.push(c),
        }
    }
    out
}

fn words(input: &str) -> impl Iterator<Item = (Range<usize>, &str)> {
    let mut at = 0;
    std::iter::from_fn(move || {
        let start = at + input[at..].find(|c: char| !c.is_whitespace())?;
        let mut quoted = false;
        let mut escaped = false;
        let mut last = ' ';
        let mut end = input.len();
        for (ix, c) in input[start..].char_indices() {
            if escaped {
                escaped = false;
            } else if quoted && c == '\\' {
                escaped = true;
            } else if c == '"' && (quoted || last == '=') {
                quoted = !quoted;
            } else if c.is_whitespace() && !quoted {
                end = start + ix;
                break;
            }
            last = c;
        }
        at = end;
        Some((start..end, &input[start..end]))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_text_from_filters() {
        let q = parse_query("timed out  level=Error a=b", |f| f == "level");
        assert_eq!(
            q.terms,
            [Term {
                field: "level".into(),
                value: "Error".into()
            }]
        );
        assert_eq!(q.text, "timed out   a=b");
        let q = parse_query("host=\"web 02\" up", |_| true);
        assert_eq!(
            (q.terms[0].value.as_str(), q.text.as_str()),
            ("web 02", "up")
        );
        assert_eq!(
            parse_query("say \"hello there\"", |_| true).text,
            "say \"hello there\""
        );
    }

    #[test]
    fn toggling_twice_gets_back() {
        let on = toggle_term("gateway", "level", "Error");
        assert_eq!(on, "gateway level=Error");
        assert!(has_term(&on, "level", "error"));
        assert_eq!(toggle_term(&on, "level", "Error"), "gateway");
        assert_eq!(toggle_term(&on, "level", "Warn"), "gateway level=Warn");
        let spaced = toggle_term("", "job", "two words");
        assert_eq!(spaced, "job=\"two words\"");
        assert_eq!(toggle_term(&spaced, "job", "two words"), "");
    }

    #[test]
    fn values_with_quotes_and_backslashes_toggle_and_read_back() {
        for value in [
            "say \"hi\" now",
            "C:\\my logs\\",
            "a\"b",
            "\\\"",
            r"C:\temp",
        ] {
            let on = toggle_term("timeout", "msg", value);
            assert!(has_term(&on, "msg", value), "{on}");
            assert_eq!(parse_query(&on, |_| true).terms[0].value, value);
            assert_eq!(toggle_term(&on, "msg", value), "timeout");
        }
        assert_eq!(
            parse_query("path=\"C:\\logs\"", |_| true).terms[0].value,
            "C:\\logs"
        );
    }

    #[test]
    fn one_finder_serves_many_lines() {
        let any = Finder::new("GateWay", false);
        assert!(any.is_match("the gateway"));
        assert!(any.is_match("é GATEWAY"));
        assert!(!any.is_match("gatewa"));
        assert_eq!(any.find_all("GATEWAYgateway"), [0..7, 7..14]);
        assert_eq!(find_all("aaaa", "aa", false), [0..2, 2..4]);
        assert_eq!(find_all("ÅNGSTRÖM ångström", "ström", false).len(), 2);
        assert!(!Finder::new("Gate", true).is_match("gate"));
        assert!(!Finder::new("", false).is_match("gate"));
    }

    #[test]
    fn only_listed_characters_lowercase_into_ascii() {
        let found: Vec<char> = ('\u{80}'..=char::MAX)
            .filter(|c| c.to_lowercase().any(|lower| lower.is_ascii()))
            .collect();
        assert_eq!(found, LOOKALIKES.map(|(_, other)| other));
        for (letter, other) in LOOKALIKES {
            assert!(
                other
                    .to_lowercase()
                    .any(|lower| lower == char::from(letter))
            );
        }
        assert_eq!(find_all("“\u{212A}ey” key", "key", false), [3..8, 12..15]);
        assert_eq!(
            find_all("“Key” é", "key", false),
            std::slice::from_ref(&(3..6))
        );
    }

    #[test]
    fn finds_matches_safely() {
        assert_eq!(find_all("Gateway gateway", "gateway", false), [0..7, 8..15]);
        assert_eq!(
            find_all("Gateway gateway", "gateway", true),
            std::slice::from_ref(&(8..15))
        );
        let text = "é É x";
        for hit in find_all(text, "É", false) {
            assert_eq!(text[hit].to_lowercase(), "é");
        }
        assert_eq!(find_all(text, "é", false).len(), 2);
        for hit in find_all("İstanbul", "i", false) {
            let _ = &"İstanbul"[hit];
        }
        assert!(find_all("abc", "", false).is_empty());
    }
}
