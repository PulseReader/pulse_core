use std::{error::Error, fmt};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ProblemKind {
    NotFound,
    NotAllowed,
    Unreadable,
    Unreachable,
    ConnectionLost,
    SignInRefused,
    ServerKeyChanged,
    DiskFull,
    Internal,
}

impl ProblemKind {
    pub fn can_retry(self) -> bool {
        matches!(self, Self::Unreachable | Self::ConnectionLost)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Problem {
    pub kind: ProblemKind,
    pub what: String,
    pub next: String,
}

impl Problem {
    pub fn new(kind: ProblemKind, what: impl Into<String>, next: impl Into<String>) -> Self {
        Self {
            kind,
            what: what.into(),
            next: next.into(),
        }
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.what)?;
        if !self.next.is_empty() {
            write!(f, " {}", self.next)?;
        }
        Ok(())
    }
}

impl Error for Problem {}
