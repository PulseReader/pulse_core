use std::collections::HashMap;

use crate::{Bucket, FieldRole, LevelSet, Load, Millis, ProjectId, QueryHistory, Server, SourceId};

pub const ID_BLOCK: u32 = 10_000;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Workspace {
    pub projects: Vec<Project>,
    pub sources: Vec<Source>,
    pub history: QueryHistory,
    pub servers: Vec<Server>,
    pub buckets: Vec<Bucket>,
    pub ids: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Project {
    pub id: ProjectId,
    pub name: String,
    pub levels: LevelSet,
    pub pattern: String,
    pub roles: HashMap<FieldKey, FieldRole>,
    pub created: Option<Millis>,
    pub opened: Option<Millis>,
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
    pub read_as: Option<String>,
    pub connected: Option<Millis>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Location {
    ThisComputer,
    Server(String),
    Cloud(String),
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
    RemoveLocation(ProjectId, Location),
    SetHistory(QueryHistory),
    ForgetServer(String),
    ForgetBucket(String),
}
