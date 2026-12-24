use std::collections::HashMap;

use crate::{
    Change, DEFAULT_PATTERN, LevelSet, Load, Location, Problem, ProblemKind, Project, ProjectId,
    Source, SourceId, Workspace, check_project_name, copy_name,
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
        }
    }
}

impl Change {
    pub fn can_undo(&self) -> bool {
        matches!(
            self,
            Self::DeleteProject(_) | Self::RemoveSource(_) | Self::MoveSource(..)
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

    fn next_project(&self) -> ProjectId {
        ProjectId(self.projects.iter().map(|p| p.id.0).max().unwrap_or(0) + 1)
    }

    fn next_source(&self) -> SourceId {
        SourceId(self.sources.iter().map(|s| s.id.0).max().unwrap_or(0) + 1)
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
            Change::SetFormat(id, format) => self.edit_source(id)?.format = Some(format),
            Change::MoveSource(id, project) => {
                self.project(project).ok_or_else(|| missing("project"))?;
                self.edit_source(id)?.project = project;
            }
            Change::RemoveSource(id) => {
                self.edit_source(id)?;
                self.sources.retain(|s| s.id != id);
            }
            Change::SetHistory(history) => self.history = history,
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
}
