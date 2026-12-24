use regex::Regex;

use crate::{FieldRole, FileInfo, Format, Parsed, ParsedField, timestamp};

pub const CUSTOM_PATTERN: &str = "Custom pattern";
pub const DEFAULT_PATTERN: &str =
    r"^(?<time>\S+ \S+) \[(?<thread>[^\]]+)\] (?<level>\w+) (?<message>.*)$";

pub struct PatternFormat {
    pattern: Regex,
}

impl PatternFormat {
    pub fn new(pattern: &str) -> Result<Self, String> {
        Regex::new(pattern)
            .map(|pattern| Self { pattern })
            .map_err(|error| error.to_string())
    }
}

impl Format for PatternFormat {
    fn name(&self) -> &str {
        CUSTOM_PATTERN
    }

    fn parse(&self, line: &str, _: &FileInfo) -> Option<Parsed> {
        let found = self.pattern.captures(line)?;
        let mut parsed = Parsed::default();
        for name in self.pattern.capture_names().flatten() {
            let Some(value) = found.name(name) else {
                continue;
            };
            let role = FieldRole::guess(name);
            if role == FieldRole::Time {
                parsed.at = parsed.at.or_else(|| timestamp(value.as_str()));
            }
            parsed.fields.push(ParsedField {
                name: name.into(),
                value: value.as_str().into(),
                range: value.range(),
                role,
            });
        }
        (!parsed.fields.is_empty()).then_some(parsed)
    }
}
