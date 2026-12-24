use std::sync::Arc;

use crate::{LineId, Severity};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub id: LineId,
    pub severity: Option<Severity>,
    pub message: Arc<str>,
    pub fields: Vec<(Arc<str>, Arc<str>)>,
    pub raw: Arc<str>,
    pub fits: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Row {
    Line { line: Arc<Line>, hit: bool },
    Marker { after: LineId, text: Arc<str> },
}
