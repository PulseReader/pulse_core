use std::collections::HashMap;

use crate::{
    Change, DEFAULT_PATTERN, ID_BLOCK, LevelSet, Load, Location, Millis, Problem, ProblemKind,
    Project, ProjectId, Source, SourceId, Workspace, check_project_name, copy_name,
};

pub const UNMAPPED: ProjectId = ProjectId(0);
const UNMAPPED_NAME: &str = "UnMapped";

impl Project {
    pub fn new(id: ProjectId, name: impl Into<String>) -> Self {
        Self {
            id,
            name: name.into(),
            levels: LevelSet::default(),
            pattern: DEFAULT_PATTERN.into(),
            roles: HashMap::new(),
            created: None,
            opened: None,
        }
    }
}

impl Change {
    pub fn can_undo(&self) -> bool {
        matches!(
            self,
            Self::DeleteProject(_)
                | Self::RemoveSource(_)
                | Self::RemoveLocation(..)
                | Self::MoveSource(..)
        )
    }
}

fn missing(what: &str) -> Problem {
    Problem::new(
        ProblemKind::NotFound,
        format!("That {what} no longer exists."),
        "Pick another one.",
    )
}

fn refused(what: impl Into<String>) -> Problem {
    Problem::new(ProblemKind::NotAllowed, what, "")
}

impl Workspace {
    pub fn settle(&mut self) {
        if self.project(UNMAPPED).is_none() {
            self.projects.push(Project::new(UNMAPPED, UNMAPPED_NAME));
        }
    }

    pub fn project(&self, id: ProjectId) -> Option<&Project> {
        self.projects.iter().find(|project| project.id == id)
    }

    pub fn source(&self, id: SourceId) -> Option<&Source> {
        self.sources.iter().find(|source| source.id == id)
    }

    pub fn sources_of(&self, project: ProjectId) -> impl Iterator<Item = &Source> {
        self.sources
            .iter()
            .filter(move |source| source.project == project)
    }

    pub fn last_connected(&self, project: ProjectId) -> Option<Millis> {
        self.sources_of(project)
            .filter_map(|source| source.connected)
            .max()
    }

    pub fn keep_activity(&mut self, newer: &Workspace) {
        for project in &mut self.projects {
            if let Some(newer) = newer.project(project.id) {
                project.opened = newer.opened;
            }
        }
        for source in &mut self.sources {
            if let Some(newer) = newer.source(source.id) {
                source.read_as.clone_from(&newer.read_as);
                source.connected = newer.connected;
            }
        }
    }

    fn next_project(&self) -> ProjectId {
        ProjectId(self.next_id(self.projects.iter().map(|p| p.id.0)))
    }

    fn next_source(&self) -> SourceId {
        SourceId(self.next_id(self.sources.iter().map(|s| s.id.0)))
    }

    fn next_id(&self, taken: impl Iterator<Item = u32>) -> u32 {
        let Some(from) = self.ids else {
            return taken.max().unwrap_or(0) + 1;
        };
        let block = from..from.saturating_add(ID_BLOCK);
        taken
            .filter(|id| block.contains(id))
            .max()
            .map_or(from.max(1), |last| last + 1)
    }

    pub fn add_source(
        &mut self,
        project: ProjectId,
        location: Location,
        folder: &str,
        name: &str,
        load: Load,
    ) -> Result<SourceId, Problem> {
        self.project(project).ok_or_else(|| missing("project"))?;
        if let Some(held) = self.sources.iter_mut().find(|s| {
            s.project == project && s.location == location && s.folder == folder && s.name == name
        }) {
            held.load = load;
            return Ok(held.id);
        }
        let id = self.next_source();
        self.sources.push(Source {
            id,
            project,
            location,
            folder: folder.into(),
            name: name.into(),
            format: None,
            filters: Vec::new(),
            load,
            follow: true,
            read_as: None,
            connected: None,
        });
        Ok(id)
    }

    fn edit(&mut self, id: ProjectId) -> Result<&mut Project, Problem> {
        self.projects
            .iter_mut()
            .find(|project| project.id == id)
            .ok_or_else(|| missing("project"))
    }

    fn edit_source(&mut self, id: SourceId) -> Result<&mut Source, Problem> {
        self.sources
            .iter_mut()
            .find(|source| source.id == id)
            .ok_or_else(|| missing("source"))
    }

    fn free_name(&self, name: &str, except: Option<ProjectId>) -> Result<String, Problem> {
        let others = self
            .projects
            .iter()
            .filter(|p| Some(p.id) != except)
            .map(|p| p.name.as_str());
        check_project_name(name, others).map_err(refused)
    }

    pub fn apply(&mut self, change: Change) -> Result<(), Problem> {
        match change {
            Change::CreateProject(name) => {
                let name = self.free_name(&name, None)?;
                let project = Project::new(self.next_project(), name);
                self.projects.insert(0, project);
            }
            Change::RenameProject(id, name) => {
                let name = self.free_name(&name, Some(id))?;
                self.edit(id)?.name = name;
            }
            Change::DuplicateProject(id) => {
                let original = self.project(id).ok_or_else(|| missing("project"))?;
                let names = self.projects.iter().map(|p| p.name.as_str());
                let copy = Project {
                    id: self.next_project(),
                    name: copy_name(&original.name, names),
                    created: None,
                    opened: None,
                    ..original.clone()
                };
                let sources: Vec<_> = self.sources_of(id).cloned().collect();
                let new = copy.id;
                self.projects.insert(0, copy);
                for source in sources {
                    let id = self.next_source();
                    self.sources.push(Source {
                        id,
                        project: new,
                        connected: None,
                        ..source
                    });
                }
            }
            Change::DeleteProject(id) => {
                if id == UNMAPPED {
                    return Err(refused("UnMapped can’t be deleted."));
                }
                self.project(id).ok_or_else(|| missing("project"))?;
                self.projects.retain(|p| p.id != id);
                for source in self.sources.iter_mut().filter(|s| s.project == id) {
                    source.project = UNMAPPED;
                }
            }
            Change::SetLevels(id, levels) => self.edit(id)?.levels = levels,
            Change::SetPattern(id, pattern) => self.edit(id)?.pattern = pattern,
            Change::SetRole(id, field, role) => {
                self.edit(id)?.roles.insert(field, role);
            }
            Change::SetFormat(id, format) => {
                let source = self.edit_source(id)?;
                source.format = Some(format);
                source.read_as = None;
            }
            Change::MoveSource(id, project) => {
                self.project(project).ok_or_else(|| missing("project"))?;
                self.edit_source(id)?.project = project;
            }
            Change::RemoveSource(id) => {
                self.edit_source(id)?;
                self.sources.retain(|s| s.id != id);
            }
            Change::RemoveLocation(id, location) => {
                self.project(id).ok_or_else(|| missing("project"))?;
                let held = self.sources.len();
                self.sources
                    .retain(|s| s.project != id || s.location != location);
                if self.sources.len() == held {
                    return Err(missing("source"));
                }
            }
            Change::SetHistory(history) => self.history = history,
            Change::ForgetServer(name) => {
                if !self.servers.iter().any(|server| server.name == name) {
                    return Err(missing("server"));
                }
                self.servers.retain(|server| server.name != name);
            }
            Change::ForgetBucket(name) => {
                if !self.buckets.iter().any(|bucket| bucket.name == name) {
                    return Err(missing("bucket"));
                }
                let location = Location::Cloud(name.clone());
                if self
                    .sources
                    .iter()
                    .any(|source| source.location == location)
                {
                    return Err(refused("A project still reads from this bucket."));
                }
                self.buckets.retain(|bucket| bucket.name != name);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_ids_stay_inside_the_reserved_block() {
        let mut workspace = Workspace {
            ids: Some(20_001),
            ..Workspace::default()
        };
        workspace.settle();
        let add = |workspace: &mut Workspace, name: &str| {
            workspace
                .add_source(
                    UNMAPPED,
                    Location::ThisComputer,
                    "/l",
                    name,
                    Load::Everything,
                )
                .unwrap()
                .0
        };
        assert_eq!(add(&mut workspace, "a"), 20_001);
        workspace.sources.push(Source {
            id: SourceId(40_001),
            ..workspace.sources[0].clone()
        });
        assert_eq!(add(&mut workspace, "b"), 20_002);
        workspace
            .apply(Change::CreateProject("Launch".into()))
            .unwrap();
        assert_eq!(workspace.projects[0].id, ProjectId(20_001));
    }

    #[test]
    fn deleting_a_project_moves_its_sources_to_unmapped() {
        let mut workspace = Workspace::default();
        workspace.settle();
        workspace
            .apply(Change::CreateProject("Launch".into()))
            .unwrap();
        let project = workspace.projects[0].id;
        let source = workspace
            .add_source(
                project,
                Location::ThisComputer,
                "/l",
                "a.log",
                Load::Everything,
            )
            .unwrap();
        workspace.apply(Change::DuplicateProject(project)).unwrap();
        assert_eq!(workspace.projects[0].name, "Launch copy");
        assert_eq!(workspace.sources.len(), 2);
        workspace.apply(Change::DeleteProject(project)).unwrap();
        assert_eq!(workspace.source(source).unwrap().project, UNMAPPED);
        assert!(workspace.apply(Change::DeleteProject(UNMAPPED)).is_err());
        assert!(
            workspace
                .apply(Change::CreateProject("unmapped".into()))
                .is_err()
        );
    }

    #[test]
    fn removing_a_location_takes_its_logs_from_that_project_only() {
        let mut workspace = Workspace::default();
        workspace.settle();
        workspace
            .apply(Change::CreateProject("Launch".into()))
            .unwrap();
        let launch = workspace.projects[0].id;
        let web = Location::Server("web".into());
        for (project, location, name) in [
            (launch, web.clone(), "a.log"),
            (launch, web.clone(), "b.log"),
            (launch, Location::ThisComputer, "c.log"),
            (UNMAPPED, web.clone(), "d.log"),
        ] {
            workspace
                .add_source(project, location, "/l", name, Load::Everything)
                .unwrap();
        }
        let remove = Change::RemoveLocation(launch, web);
        assert!(remove.can_undo());
        workspace.apply(remove.clone()).unwrap();
        let left: Vec<_> = workspace.sources.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(left, ["c.log", "d.log"]);
        assert!(workspace.apply(remove).is_err());
    }

    #[test]
    fn a_copy_starts_without_history_and_a_new_format_forgets_the_old_reading() {
        let mut workspace = Workspace::default();
        workspace.settle();
        let id = workspace
            .add_source(
                UNMAPPED,
                Location::ThisComputer,
                "/l",
                "a.log",
                Load::Everything,
            )
            .unwrap();
        workspace.projects[0].opened = Some(1);
        workspace.sources[0].connected = Some(2);
        workspace.sources[0].read_as = Some("Logfmt".into());
        workspace.apply(Change::DuplicateProject(UNMAPPED)).unwrap();
        let copy = workspace.projects[0].clone();
        assert_eq!((copy.created, copy.opened), (None, None));
        assert_eq!(workspace.last_connected(copy.id), None);
        assert_eq!(workspace.last_connected(UNMAPPED), Some(2));
        workspace
            .apply(Change::SetFormat(id, "JSON lines".into()))
            .unwrap();
        assert_eq!(workspace.source(id).unwrap().read_as, None);
    }
}
