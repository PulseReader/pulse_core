use std::collections::BTreeMap;

use crate::{FileInfo, FileSet, age, first_number, rotation};

pub fn group_files(files: Vec<FileInfo>) -> Vec<FileSet> {
    let mut sets: BTreeMap<String, Vec<FileInfo>> = BTreeMap::new();
    for file in files {
        let base = rotation(&file.name).0.to_string();
        sets.entry(base).or_default().push(file);
    }
    sets.into_iter()
        .map(|(name, mut files)| {
            let first = first_number(files.iter().map(|file| file.name.as_str()));
            files.sort_by_key(|file| std::cmp::Reverse(age(&file.name, first)));
            FileSet {
                name,
                format: None,
                covers: None,
                files,
            }
        })
        .collect()
}
