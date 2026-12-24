use std::{cmp::Reverse, collections::BTreeMap};

use crate::{FileInfo, FileSet, age, base_name, dated, first_number, unpacked_name};

pub fn group_files(files: Vec<FileInfo>) -> Vec<FileSet> {
    let mut sets: BTreeMap<String, Vec<FileInfo>> = BTreeMap::new();
    for file in files {
        sets.entry(base_name(&file.name)).or_default().push(file);
    }
    sets.into_iter()
        .map(|(name, mut files)| {
            let first = first_number(files.iter().map(|file| file.name.as_str()));
            files.sort_by_cached_key(|file| match dated(&file.name) {
                Some(found) => (0, found.order, Reverse(0)),
                None if file.name == name => (2, Vec::new(), Reverse(0)),
                None => (1, Vec::new(), Reverse(age(&file.name, first))),
            });
            FileSet {
                name,
                format: None,
                covers: None,
                files,
            }
        })
        .collect()
}

pub fn live_file<'a>(files: &'a [FileInfo], name: &str) -> Option<&'a FileInfo> {
    files.iter().find(|file| file.name == name).or_else(|| {
        files
            .iter()
            .filter(|file| unpacked_name(&file.name) == file.name)
            .filter_map(|file| {
                let found = dated(&file.name)?;
                (found.before_extension && found.base == name).then_some((found.order, file))
            })
            .max_by(|a, b| a.0.cmp(&b.0))
            .map(|(_, file)| file)
    })
}
