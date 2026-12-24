use std::collections::HashSet;

use crate::{FileId, Level, Selection};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Filter {
    pub text: String,
    pub match_case: bool,
    pub regex: bool,
    pub only_matches: bool,
    pub range: Selection,
    pub hidden_files: HashSet<FileId>,
    pub hidden_levels: HashSet<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MatchCount {
    #[default]
    None,
    Found(usize),
    InvalidPattern,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub matches: MatchCount,
    pub levels: Vec<(Level, usize)>,
}
