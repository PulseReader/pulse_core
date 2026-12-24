use std::collections::HashMap;

use crate::{FieldRole, LevelSet, Load, ProjectId, QueryHistory, SourceId};

#[derive(Clone, Debug, Default)]
pub struct Workspace {
    pub projects: Vec<Project>,
    pub sources: Vec<Source>,
    pub history: QueryHistory,
}

#[derive(Clone, Debug)]
pub struct Project {
    pub id: ProjectId,
    pub name: String,
    pub levels: LevelSet,
    pub pattern: String,
    pub roles: HashMap<FieldKey, FieldRole>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FieldKey {
    pub format: String,
    pub field: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub id: SourceId,
    pub project: ProjectId,
    pub location: Location,
    pub folder: String,
    pub name: String,
    pub format: Option<String>,
    pub filters: Vec<String>,
    pub load: Load,
    pub follow: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Location {
    ThisComputer,
    Server(String),
}

#[derive(Clone, Debug)]
pub enum Change {
    CreateProject(String),
    RenameProject(ProjectId, String),
    DuplicateProject(ProjectId),
    DeleteProject(ProjectId),
    SetLevels(ProjectId, LevelSet),
    SetPattern(ProjectId, String),
    SetRole(ProjectId, FieldKey, FieldRole),
    SetFormat(SourceId, String),
    MoveSource(SourceId, ProjectId),
    RemoveSource(SourceId),
    SetHistory(QueryHistory),
}
