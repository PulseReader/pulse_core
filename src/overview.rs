use crate::{Bin, FileId, Millis, Problem, SourceId};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Overview {
    pub span: Option<(Millis, Millis)>,
    pub has_earlier: bool,
    pub arrived: i64,
    pub bin: Millis,
    pub sources: Vec<SourceOverview>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceOverview {
    pub source: SourceId,
    pub format: Option<String>,
    pub misfits: usize,
    pub files: Vec<FileOverview>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileOverview {
    pub file: FileId,
    pub name: String,
    pub lines: usize,
    pub start: Millis,
    pub end: Millis,
    pub bins: Vec<Bin>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Loading,
    Following,
    Stopped,
    Disconnected,
    Retrying { at: Millis },
    Failed(Problem),
}
