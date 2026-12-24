use std::ops::Range;

use crate::Millis;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FieldRole {
    Time,
    Level,
    Message,
    #[default]
    Extra,
}

impl FieldRole {
    pub const ALL: [Self; 4] = [Self::Time, Self::Level, Self::Message, Self::Extra];

    pub fn name(self) -> &'static str {
        match self {
            Self::Time => "Time",
            Self::Level => "Level",
            Self::Message => "Message",
            Self::Extra => "Extra field",
        }
    }

    pub fn guess(name: &str) -> Self {
        match name.to_ascii_lowercase().as_str() {
            "ts" | "time" | "timestamp" | "@timestamp" | "date" => Self::Time,
            "level" | "lvl" | "severity" | "status" | "priority" => Self::Level,
            "msg" | "message" | "request" => Self::Message,
            _ => Self::Extra,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedField {
    pub name: String,
    pub value: String,
    pub range: Range<usize>,
    pub role: FieldRole,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Parsed {
    pub at: Option<Millis>,
    pub fields: Vec<ParsedField>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Sample {
    Fits(Parsed),
    DoesNotFit,
    BrokenPattern(String),
}
