use std::{collections::HashMap, sync::Arc};

use crate::{
    CUSTOM_PATTERN, Clock, Days, FieldRole, FieldsBuilder, FileInfo, Format, Line, LineFields,
    LineId, Millis, Parsed, SECOND, Severity, SourceId, is_standard_level, leading_clock,
    parse_severity, without_codes,
};

pub const MIXED_FORMATS: &str = "Mixed formats";

#[derive(Clone, Default)]
pub struct Formats {
    preferred: Option<Arc<dyn Format>>,
    others: Vec<Arc<dyn Format>>,
    by_days: bool,
}

impl Formats {
    pub fn new(preferred: Option<Arc<dyn Format>>, mut others: Vec<Arc<dyn Format>>) -> Self {
        if let Some(first) = &preferred {
            others.retain(|other| other.name() != first.name());
        }
        Self {
            preferred,
            others,
            by_days: false,
        }
    }

    pub fn by_days(mut self, by_days: bool) -> Self {
        self.by_days = by_days;
        self
    }

    pub fn preferred(&self) -> Option<&str> {
        self.preferred.as_deref().map(Format::name)
    }

    pub fn read(&self, line: &str, file: &FileInfo) -> Option<(&Arc<dyn Format>, Parsed)> {
        let first = self.preferred.as_ref()?;
        if let Some(parsed) = first.parse(line, file) {
            return Some((first, parsed));
        }
        if line.starts_with([' ', '\t']) {
            return None;
        }
        self.others.iter().find_map(|format| {
            let guessed = format.name() == CUSTOM_PATTERN;
            format
                .parse(line, file)
                .filter(|parsed| {
                    if guessed {
                        sure(parsed)
                    } else {
                        telling(parsed)
                    }
                })
                .map(|parsed| (format, parsed))
        })
    }
}

fn known(severity: &Severity) -> bool {
    match severity {
        Severity::Number(_) => true,
        Severity::Name(name) => is_standard_level(name),
    }
}

fn sure(parsed: &Parsed) -> bool {
    parsed.at.is_some()
        || parsed
            .fields
            .iter()
            .any(|field| field.role == FieldRole::Level && is_standard_level(&field.value))
}

fn telling(parsed: &Parsed) -> bool {
    parsed.at.is_some()
        || parsed
            .fields
            .iter()
            .any(|field| matches!(field.role, FieldRole::Level | FieldRole::Message))
}

#[derive(Clone)]
pub struct Assembler {
    source: SourceId,
    formats: Formats,
    roles: HashMap<String, HashMap<String, FieldRole>>,
    mixed: bool,
    days: HashMap<u32, Days>,
    names: HashMap<String, Arc<str>>,
    parent: Option<(Millis, Option<Severity>)>,
    orphans: Vec<(u32, u64, Arc<str>)>,
    misfits: usize,
}

impl Assembler {
    pub fn new(
        source: SourceId,
        formats: Formats,
        roles: HashMap<String, HashMap<String, FieldRole>>,
    ) -> Self {
        Self {
            source,
            formats,
            roles,
            mixed: false,
            days: HashMap::new(),
            names: HashMap::new(),
            parent: None,
            orphans: Vec::new(),
            misfits: 0,
        }
    }

    pub fn format_name(&self) -> Option<&str> {
        if self.mixed {
            Some(MIXED_FORMATS)
        } else {
            self.formats.preferred()
        }
    }

    pub fn preferred(&self) -> Option<&str> {
        self.formats.preferred()
    }

    pub fn is_undecided(&self) -> bool {
        self.formats.preferred().is_none()
    }

    pub fn counts_days(&self) -> bool {
        self.formats.by_days && self.formats.preferred().is_some()
    }

    pub fn days_from(&self, number: u32) -> Option<u64> {
        self.days.get(&number).map(Days::from)
    }

    pub fn next_begins(&self, number: u32) -> Option<Millis> {
        self.days
            .iter()
            .filter(|(newer, _)| **newer > number)
            .min_by_key(|(newer, _)| **newer)
            .and_then(|(_, days)| days.earliest())
    }

    pub fn days_until(&self, number: u32) -> Option<u64> {
        self.days.get(&number).and_then(Days::until)
    }

    pub fn clock_of(&self, file: &FileInfo, text: &str) -> Option<(Millis, Millis)> {
        let text = without_codes(text);
        let clock = leading_clock(&text)?;
        let at = self.formats.read(&text, file)?.1.at?;
        Some((clock, at))
    }

    pub fn survey(&self, days: &mut Days, file: &FileInfo, offset: u64, text: &str) {
        if let Some((clock, at)) = self.clock_of(file, text) {
            days.note(offset, clock, at);
        }
    }

    pub fn begins_a_record(&self, file: &FileInfo, text: &str) -> bool {
        self.formats
            .read(&without_codes(text), file)
            .is_some_and(|(_, parsed)| parsed.at.is_some())
    }

    pub fn split_off(&mut self) -> Self {
        let mut first = self.clone();
        first.misfits = 0;
        self.orphans.clear();
        first
    }

    pub fn fork(&self) -> Self {
        Self {
            parent: None,
            orphans: Vec::new(),
            misfits: 0,
            ..self.clone()
        }
    }

    pub fn has_orphans(&self) -> bool {
        !self.orphans.is_empty()
    }

    pub fn rejoin(&mut self, part: Self) {
        self.mixed |= part.mixed;
        self.misfits += part.misfits;
        self.parent = part.parent.or(self.parent.take());
        self.orphans.extend(part.orphans);
    }

    pub fn add_days(&mut self, number: u32, days: Days) {
        match self.days.get_mut(&number) {
            Some(held) => held.prepend(days),
            None => {
                self.days.insert(number, days);
            }
        }
    }

    pub fn time_of(&self, file: &FileInfo, number: u32, offset: u64, text: &str) -> Option<Millis> {
        let text = without_codes(text);
        let at = self.formats.read(&text, file)?.1.at?;
        let held = self.days.get(&number).filter(|_| self.counts_days());
        Some(match (held, leading_clock(&text)) {
            (Some(days), Some(clock)) => days.date(offset, clock, at),
            _ => at,
        })
    }

    pub fn misfits(&self) -> usize {
        self.misfits
    }

    pub fn parent(&self) -> Option<(Millis, Option<Severity>)> {
        self.parent.clone()
    }

    pub fn resume(&mut self, parent: Option<(Millis, Option<Severity>)>) {
        self.parent = parent;
    }

    pub fn forget_parent(&mut self) {
        self.parent = None;
    }

    pub fn push(
        &mut self,
        file: &FileInfo,
        number: u32,
        offset: u64,
        text: &str,
        out: &mut Vec<Arc<Line>>,
    ) {
        let text = &*without_codes(text);
        let raw: Arc<str> = text.into();
        let Some((format, mut parsed)) = self.formats.read(text, file) else {
            if self.is_undecided() {
                let at = file.modified.unwrap_or(0);
                out.push(self.line(
                    at,
                    number,
                    offset,
                    None,
                    raw.clone(),
                    LineFields::default(),
                    raw,
                    true,
                ));
                return;
            }
            self.carry_on(number, offset, raw, out);
            return;
        };
        let name = format.name().to_string();
        if self.counts_days()
            && let Some(clock) = leading_clock(text)
            && let Some(at) = parsed.at
        {
            let days = self.days.entry(number).or_default();
            days.note(offset, clock, at);
            parsed.at = Some(days.date(offset, clock, at));
        }
        self.fitting(&name, number, offset, raw, parsed, out);
    }

    fn carry_on(&mut self, number: u32, offset: u64, raw: Arc<str>, out: &mut Vec<Arc<Line>>) {
        self.misfits += 1;
        match &self.parent {
            Some((at, severity)) => {
                let (at, severity) = (*at, severity.clone());
                let message = raw.clone();
                out.push(self.line(
                    at,
                    number,
                    offset,
                    severity,
                    message,
                    LineFields::default(),
                    raw,
                    false,
                ));
            }
            None => self.orphans.push((number, offset, raw)),
        }
    }

    fn fitting(
        &mut self,
        format: &str,
        number: u32,
        offset: u64,
        raw: Arc<str>,
        parsed: Parsed,
        out: &mut Vec<Arc<Line>>,
    ) {
        let mut at = parsed.at;
        let (mut timed, mut severity, mut message) = (false, None, None);
        let mut fields = FieldsBuilder::with_capacity(parsed.fields.len());
        let roles = self.roles.get(format);
        for field in parsed.fields {
            let given = roles.and_then(|roles| roles.get(&field.name)).copied();
            let role = given.unwrap_or(field.role);
            match role {
                FieldRole::Time if !timed => {
                    timed = true;
                    if given.is_some() {
                        at = timestamp(&field.value).or(at);
                    }
                }
                FieldRole::Level if severity.is_none() => {
                    severity = Some(match parse_severity(&field.value) {
                        Some(number) => Severity::Number(number),
                        None => Severity::Name(field.value),
                    });
                }
                FieldRole::Message if message.is_none() => message = Some(Arc::from(field.value)),
                _ => {
                    let name = match self.names.get(&field.name) {
                        Some(name) => name.clone(),
                        None => {
                            let name: Arc<str> = field.name.as_str().into();
                            self.names.insert(field.name, name.clone());
                            name
                        }
                    };
                    fields.add(&raw, name, &field.value, field.range.start);
                }
            }
        }
        let guessed = format == CUSTOM_PATTERN;
        let own = at.is_some()
            || severity
                .as_ref()
                .is_some_and(|severity| !guessed || known(severity));
        let above = self
            .parent
            .as_ref()
            .filter(|(at, severity)| *at != 0 || severity.as_ref().is_some_and(known));
        let joined = above.filter(|_| !own).map(|parent| parent.1.clone());
        if joined.is_some() && guessed {
            return self.carry_on(number, offset, raw, out);
        }
        self.mixed |= self.formats.preferred() != Some(format);
        let at = at
            .or(self.parent.as_ref().map(|parent| parent.0))
            .unwrap_or(0);
        self.release(at, out);
        match joined {
            Some(above) => severity = above,
            None => self.parent = Some((at, severity.clone())),
        }
        let message = message.unwrap_or_else(|| raw.clone());
        let fields = fields.build(raw.clone());
        out.push(self.line(at, number, offset, severity, message, fields, raw, true));
    }

    pub fn end(&mut self, file: &FileInfo, out: &mut Vec<Arc<Line>>) {
        self.release(file.modified.unwrap_or(0), out);
    }

    pub fn release(&mut self, at: Millis, out: &mut Vec<Arc<Line>>) {
        for (number, offset, raw) in std::mem::take(&mut self.orphans) {
            let message = raw.clone();
            out.push(self.line(
                at,
                number,
                offset,
                None,
                message,
                LineFields::default(),
                raw,
                false,
            ));
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn line(
        &self,
        at: Millis,
        file: u32,
        offset: u64,
        severity: Option<Severity>,
        message: Arc<str>,
        fields: LineFields,
        raw: Arc<str>,
        fits: bool,
    ) -> Arc<Line> {
        Arc::new(Line {
            id: LineId {
                at,
                source: self.source,
                file,
                offset,
            },
            severity,
            message,
            fields,
            raw,
            fits,
        })
    }
}

pub fn timestamp(text: &str) -> Option<Millis> {
    let text = text.trim();
    if !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit()) {
        let number: Millis = text.parse().ok()?;
        return match text.len() {
            10 => Some(number * SECOND),
            13 => Some(number),
            _ => None,
        };
    }
    let (date, rest) = text.split_once(['T', ' '])?;
    let (rest, zone) = match rest.strip_suffix(['Z', 'z']) {
        Some(rest) => (rest, 0),
        None => match rest.rfind(['+', '-']) {
            Some(at) => (&rest[..at], zone(&rest[at..])?),
            None => (rest, 0),
        },
    };
    let (time, fraction) = rest.split_once(['.', ',']).unwrap_or((rest, ""));
    if !fraction.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let millis = fraction
        .bytes()
        .chain(std::iter::repeat(b'0'))
        .take(3)
        .fold(0, |sum, digit| sum * 10 + Millis::from(digit - b'0'));
    let at = Clock::UTC.parse(&format!("{date} {}", time.trim()), 0)?;
    Some(at + millis - zone)
}

fn zone(text: &str) -> Option<Millis> {
    let sign = if text.starts_with('-') { -1 } else { 1 };
    let digits: String = text[1..].chars().filter(|c| *c != ':').collect();
    if !matches!(digits.len(), 2 | 4) || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let number: i64 = digits.parse().ok()?;
    let (hours, minutes) = if digits.len() == 2 {
        (number, 0)
    } else {
        (number / 100, number % 100)
    };
    Some(sign * (hours * 60 + minutes) * 60 * SECOND)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{DEFAULT_PATTERN, PatternFormat};

    struct Never;

    impl Format for Never {
        fn name(&self) -> &str {
            "Never"
        }

        fn parse(&self, _: &str, _: &FileInfo) -> Option<Parsed> {
            None
        }
    }

    #[test]
    fn a_line_read_by_guesswork_needs_a_real_time_or_a_standard_level() {
        let pattern: Arc<dyn Format> = Arc::new(PatternFormat::new(DEFAULT_PATTERN).unwrap());
        let file = FileInfo {
            name: "app.log".into(),
            path: "app.log".into(),
            size: 0,
            modified: None,
            identity: None,
            can_read: true,
        };
        let fallback = Formats::new(Some(Arc::new(Never)), vec![pattern.clone()]);
        for line in ["ARRAY JOIN [4] AS lvl", "SELECT name [1] FROM t"] {
            assert!(fallback.read(line, &file).is_none(), "{line}");
        }
        for line in [
            "2026-12-22 14:10:47,118 [worker-3] AUDIT queue",
            "some when [worker-3] warning queue",
            "some when [worker-3] 40 queue",
        ] {
            assert!(fallback.read(line, &file).is_some(), "{line}");
        }
        let chosen = Formats::new(Some(pattern), Vec::new());
        assert!(chosen.read("ARRAY JOIN [4] AS lvl", &file).is_some());
    }

    #[test]
    fn reads_common_timestamps() {
        let at = 1_797_948_545_000;
        for text in [
            "2026-12-22T14:09:05Z",
            "2026-12-22 14:09:05",
            "2026-12-22T19:39:05+05:30",
            "2026-12-22T19:39:05+0530",
            "1797948545",
            "1797948545000",
        ] {
            assert_eq!(timestamp(text), Some(at), "{text}");
        }
        assert_eq!(timestamp("2026-12-22T14:09:05.25Z"), Some(at + 250));
        assert_eq!(timestamp("2026-12-22 14:09:05,007-00:00"), Some(at + 7));
        for bad in ["", "now", "12", "2026-12-22", "2026-12-22T14:09:05.xZ"] {
            assert_eq!(timestamp(bad), None, "{bad}");
        }
    }
}
