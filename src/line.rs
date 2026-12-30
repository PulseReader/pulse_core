use std::{fmt, sync::Arc};

use crate::{LineId, Severity};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub id: LineId,
    pub severity: Option<Severity>,
    pub message: Arc<str>,
    pub fields: LineFields,
    pub raw: Arc<str>,
    pub fits: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    Line { line: Arc<Line>, hit: bool },
    Marker { after: LineId, text: Arc<str> },
}

const APART: u32 = 1 << 31;

#[derive(Clone)]
struct Held {
    name: Arc<str>,
    start: u32,
    length: u32,
}

#[derive(Clone, Default)]
pub struct LineFields {
    raw: Arc<str>,
    apart: Box<str>,
    held: Box<[Held]>,
}

#[derive(Default)]
pub struct FieldsBuilder {
    apart: String,
    held: Vec<Held>,
}

impl FieldsBuilder {
    pub fn with_capacity(fields: usize) -> Self {
        Self {
            apart: String::new(),
            held: Vec::with_capacity(fields),
        }
    }

    pub fn add(&mut self, raw: &str, name: Arc<str>, value: &str, near: usize) {
        let found = [near, near.saturating_add(1)]
            .into_iter()
            .find(|at| raw.get(*at..at.saturating_add(value.len())) == Some(value))
            .and_then(|at| u32::try_from(at).ok())
            .filter(|at| at & APART == 0);
        let start = found.unwrap_or_else(|| {
            let at = self.apart.len() as u32 | APART;
            self.apart.push_str(value);
            at
        });
        self.held.push(Held {
            name,
            start,
            length: value.len() as u32,
        });
    }

    pub fn build(self, raw: Arc<str>) -> LineFields {
        LineFields {
            raw,
            apart: self.apart.into_boxed_str(),
            held: self.held.into_boxed_slice(),
        }
    }
}

impl LineFields {
    pub fn len(&self) -> usize {
        self.held.len()
    }

    pub fn is_empty(&self) -> bool {
        self.held.is_empty()
    }

    pub fn iter(&self) -> FieldValues<'_> {
        FieldValues {
            of: self,
            next: self.held.iter(),
        }
    }

    pub fn placed(&self) -> impl Iterator<Item = (&Arc<str>, &str, Option<usize>)> {
        self.held.iter().map(|held| {
            let at = (held.start & APART == 0).then_some(held.start as usize);
            (&held.name, self.value(held), at)
        })
    }

    fn value(&self, held: &Held) -> &str {
        let from = if held.start & APART == 0 {
            &*self.raw
        } else {
            &*self.apart
        };
        let start = (held.start & !APART) as usize;
        from.get(start..start + held.length as usize)
            .unwrap_or_default()
    }
}

pub struct FieldValues<'a> {
    of: &'a LineFields,
    next: std::slice::Iter<'a, Held>,
}

impl<'a> Iterator for FieldValues<'a> {
    type Item = (&'a Arc<str>, &'a str);

    fn next(&mut self) -> Option<Self::Item> {
        let held = self.next.next()?;
        Some((&held.name, self.of.value(held)))
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.next.size_hint()
    }
}

impl ExactSizeIterator for FieldValues<'_> {}

impl<'a> IntoIterator for &'a LineFields {
    type Item = (&'a Arc<str>, &'a str);
    type IntoIter = FieldValues<'a>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

impl From<Vec<(Arc<str>, Arc<str>)>> for LineFields {
    fn from(pairs: Vec<(Arc<str>, Arc<str>)>) -> Self {
        let mut fields = FieldsBuilder::with_capacity(pairs.len());
        for (name, value) in pairs {
            fields.add("", name, &value, 0);
        }
        fields.build(Arc::default())
    }
}

impl PartialEq for LineFields {
    fn eq(&self, other: &Self) -> bool {
        self.len() == other.len() && self.iter().eq(other.iter())
    }
}

impl Eq for LineFields {}

impl fmt::Debug for LineFields {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        out.debug_list().entries(self.iter()).finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_are_read_back_whether_or_not_they_are_in_the_line() {
        let raw: Arc<str> = r#"{"a":"one","b":2,"c":"x\ny"}"#.into();
        let mut fields = FieldsBuilder::default();
        fields.add(&raw, "a".into(), "one", 5);
        fields.add(&raw, "b".into(), "2", 15);
        fields.add(&raw, "c".into(), "x\ny", 23);
        fields.add(&raw, "d".into(), "elsewhere", 9_999);
        let fields = fields.build(raw);
        let found: Vec<_> = fields
            .iter()
            .map(|(name, value)| (&**name, value))
            .collect();
        assert_eq!(
            found,
            [("a", "one"), ("b", "2"), ("c", "x\ny"), ("d", "elsewhere")]
        );
        let in_line: Vec<_> = fields.placed().map(|(_, _, at)| at.is_some()).collect();
        assert_eq!(in_line, [true, true, false, false]);
        let apart = LineFields::from(vec![("a".into(), "one".into())]);
        let pairs = vec![("a".into(), "one".into())];
        assert_eq!(apart, LineFields::from(pairs));
    }
}
