use std::{sync::Arc, time::Duration};

use crate::{
    Answer, Bucket, IndexRequest, Kept, Millis, Offer, Parsed, Problem, Question, Server, Workspace,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileInfo {
    pub name: String,
    pub path: String,
    pub size: u64,
    pub modified: Option<Millis>,
    pub identity: Option<u64>,
    pub can_read: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileSet {
    pub name: String,
    pub format: Option<String>,
    pub covers: Option<(Millis, Millis)>,
    pub files: Vec<FileInfo>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Load {
    LastLines(usize),
    Last(Millis),
    Everything,
}

impl Default for Load {
    fn default() -> Self {
        Self::LastLines(10_000)
    }
}

pub trait Reader: Send {
    fn files(&mut self) -> Result<Vec<FileInfo>, Problem>;
    fn read(&mut self, file: &FileInfo, from: u64, into: &mut [u8]) -> Result<usize, Problem>;
    fn wait(&mut self, longest: Duration);
    fn hold(&mut self, _: &FileInfo) -> Result<Option<Arc<dyn Kept>>, Problem> {
        Ok(None)
    }
    fn index(&mut self, _: &FileInfo, _: &IndexRequest) -> Result<Offer, Problem> {
        Ok(Offer::No)
    }
    fn unpacked_size(&mut self, _: &FileInfo) -> Result<Option<u64>, Problem> {
        Ok(None)
    }
}

pub struct Listed {
    pub folders: Vec<String>,
    pub files: Vec<FileInfo>,
}

pub trait Place: Send + Sync {
    fn list(&self, folder: &str) -> Result<Vec<FileInfo>, Problem>;
    fn reader(&self, set: &FileSet) -> Result<Box<dyn Reader>, Problem>;

    fn browse(&self, folder: &str) -> Result<Listed, Problem> {
        Ok(Listed {
            folders: Vec::new(),
            files: self.list(folder)?,
        })
    }

    fn list_all(&self, folder: &str) -> Result<Vec<FileInfo>, Problem> {
        self.list(folder)
    }

    fn reader_in(&self, _folder: &str, set: &FileSet) -> Result<Box<dyn Reader>, Problem> {
        self.reader(set)
    }
}

pub trait Servers: Send + Sync {
    fn known(&self) -> Vec<Server>;
    fn connect(&self, server: &Server, ask: &dyn Ask) -> Result<Arc<dyn Place>, Problem>;
}

pub trait Clouds: Send + Sync {
    fn connect(&self, bucket: &Bucket, ask: &dyn Ask) -> Result<Arc<dyn Place>, Problem>;

    fn forget(&self, _: &Bucket) -> Result<(), Problem> {
        Ok(())
    }
}

pub trait Ask: Send + Sync {
    fn ask(&self, question: Question) -> Option<Answer>;
    fn tell(&self, _: Problem) {}
}

pub trait Format: Send + Sync {
    fn name(&self) -> &str;
    fn parse(&self, line: &str, file: &FileInfo) -> Option<Parsed>;
}

pub trait Keeper: Send {
    fn load(&mut self) -> Result<Workspace, Problem>;
    fn save(&mut self, workspace: &Workspace) -> Result<(), Problem>;
    fn reload(&mut self) -> Result<Option<Workspace>, Problem> {
        Ok(None)
    }
}
