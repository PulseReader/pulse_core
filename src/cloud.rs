use std::path::PathBuf;

use crate::{FileInfo, FileSet};

pub const EVERY_FILE: &str = "*";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Provider {
    #[default]
    S3,
    Gcs,
    Azure,
}

impl Provider {
    pub const ALL: [Self; 3] = [Self::S3, Self::Gcs, Self::Azure];

    pub fn scheme(self) -> &'static str {
        match self {
            Self::S3 => "s3",
            Self::Gcs => "gs",
            Self::Azure => "az",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::S3 => "S3",
            Self::Gcs => "Google Cloud Storage",
            Self::Azure => "Azure Blob Storage",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Access {
    #[default]
    Computer,
    Profile(String),
    Key(String),
    KeyFile(PathBuf),
    Public,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Bucket {
    pub name: String,
    pub provider: Provider,
    pub account: String,
    pub container: String,
    pub region: String,
    pub endpoint: String,
    pub access: Access,
}

impl Bucket {
    pub fn address(&self, folder: &str) -> String {
        let mut text = format!("{}://", self.provider.scheme());
        if self.provider == Provider::Azure {
            text.push_str(&self.account);
            text.push('/');
        }
        text.push_str(&self.container);
        if !folder.is_empty() {
            text.push('/');
            text.push_str(folder);
        }
        text
    }

    pub fn default_name(&self) -> String {
        let mut name = self.address("");
        match &self.access {
            Access::Computer => {}
            Access::Profile(profile) => name.push_str(&format!(" as {profile}")),
            Access::Key(id) if !id.is_empty() => name.push_str(&format!(" as {id}")),
            Access::Key(_) => name.push_str(" with a key"),
            Access::KeyFile(path) => {
                let file = path.file_name().unwrap_or(path.as_os_str());
                name.push_str(&format!(" with {}", file.to_string_lossy()));
            }
            Access::Public => name.push_str(" public"),
        }
        let host = self
            .endpoint
            .split_once("://")
            .map_or(self.endpoint.as_str(), |(_, rest)| rest)
            .trim_end_matches('/');
        if !host.is_empty() {
            name.push_str(&format!(" at {host}"));
        }
        name
    }

    pub fn same_place(&self, other: &Self) -> bool {
        Self {
            name: String::new(),
            ..self.clone()
        } == Self {
            name: String::new(),
            ..other.clone()
        }
    }

    pub fn parse(text: &str) -> Option<Result<(Self, String), String>> {
        let text = text.trim();
        let (provider, rest) = if let Some(rest) = text.strip_prefix("s3://") {
            (Provider::S3, rest.to_string())
        } else if let Some(rest) = text.strip_prefix("gs://") {
            (Provider::Gcs, rest.to_string())
        } else if let Some(rest) = text.strip_prefix("az://") {
            (Provider::Azure, rest.to_string())
        } else {
            let rest = text.strip_prefix("https://")?;
            let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
            let account = host.strip_suffix(".blob.core.windows.net")?;
            (Provider::Azure, format!("{account}/{path}"))
        };
        Some(Self::read(provider, &rest).ok_or_else(|| {
            let shape = match provider {
                Provider::S3 => "s3://bucket/folder",
                Provider::Gcs => "gs://bucket/folder",
                Provider::Azure => "az://account/container/folder",
            };
            format!("{text} should look like {shape}.")
        }))
    }

    fn read(provider: Provider, rest: &str) -> Option<(Self, String)> {
        let mut bucket = Self {
            provider,
            ..Self::default()
        };
        let path = match rest.rsplit_once('?') {
            Some((path, options)) if bucket.options(options) => path,
            _ => rest,
        };
        let mut parts = path.trim_end_matches('/').split('/');
        if provider == Provider::Azure {
            bucket.account = parts.next().filter(|name| plain_name(name))?.into();
        }
        bucket.container = parts.next().filter(|name| plain_name(name))?.into();
        let parts: Vec<&str> = parts.collect();
        if parts.iter().any(|part| matches!(*part, "" | "." | "..")) {
            return None;
        }
        bucket.name = bucket.default_name();
        Some((bucket, parts.join("/")))
    }

    fn options(&mut self, options: &str) -> bool {
        let mut read = self.clone();
        for option in options.split('&') {
            let (key, value) = option.split_once('=').unwrap_or((option, ""));
            match key {
                "region" if !value.is_empty() => read.region = value.into(),
                "endpoint" if !value.is_empty() => read.endpoint = value.into(),
                "profile" if !value.is_empty() => read.access = Access::Profile(value.into()),
                "key" => read.access = Access::Key(value.into()),
                "key-file" if !value.is_empty() => read.access = Access::KeyFile(value.into()),
                "public" if value.is_empty() => read.access = Access::Public,
                _ => return false,
            }
        }
        *self = read;
        true
    }
}

fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with(['-', '.'])
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'$'))
}

pub fn every_file(mut files: Vec<FileInfo>) -> FileSet {
    files.sort_by(|a, b| {
        a.modified
            .cmp(&b.modified)
            .then_with(|| a.path.cmp(&b.path))
    });
    FileSet {
        name: EVERY_FILE.into(),
        format: None,
        covers: None,
        files,
    }
}

pub fn set_label(name: &str) -> &str {
    if name == EVERY_FILE {
        "All files"
    } else {
        name
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> (Bucket, String) {
        Bucket::parse(text).unwrap().unwrap()
    }

    #[test]
    fn addresses_are_read_for_every_provider() {
        let (bucket, folder) = read("s3://app-logs/prod/api/");
        assert_eq!(
            (bucket.provider, bucket.container.as_str(), folder.as_str()),
            (Provider::S3, "app-logs", "prod/api")
        );
        assert_eq!(bucket.name, "s3://app-logs");
        assert_eq!(bucket.address(&folder), "s3://app-logs/prod/api");

        let (bucket, folder) = read("gs://app_logs");
        assert_eq!(
            (bucket.provider, bucket.container.as_str(), folder.as_str()),
            (Provider::Gcs, "app_logs", "")
        );

        let (bucket, folder) = read("az://acct/$logs/blob/2026");
        assert_eq!(
            (bucket.account.as_str(), bucket.container.as_str()),
            ("acct", "$logs")
        );
        assert_eq!(folder, "blob/2026");
        let (same, _) = read("https://acct.blob.core.windows.net/$logs/blob");
        assert!(same.same_place(&bucket));
    }

    #[test]
    fn options_choose_the_sign_in_and_server() {
        let (bucket, folder) = read("s3://b/f?profile=prod&region=eu-west-1");
        assert_eq!(bucket.access, Access::Profile("prod".into()));
        assert_eq!(
            (bucket.region.as_str(), folder.as_str()),
            ("eu-west-1", "f")
        );
        assert_eq!(bucket.name, "s3://b as prod");

        let (bucket, _) = read("s3://b?key=AKIA1&endpoint=http://localhost:9000/");
        assert_eq!(bucket.access, Access::Key("AKIA1".into()));
        assert_eq!(bucket.name, "s3://b as AKIA1 at localhost:9000");

        let (bucket, _) = read("gs://b?public");
        assert_eq!(bucket.access, Access::Public);

        let (bucket, folder) = read("s3://b/odd?name");
        assert_eq!(
            (bucket.access, folder.as_str()),
            (Access::Computer, "odd?name")
        );
    }

    #[test]
    fn other_text_is_not_an_address() {
        for text in [
            "/var/log",
            "web1:/var/log",
            "https://example.com/x",
            "s4://b",
        ] {
            assert!(Bucket::parse(text).is_none(), "{text}");
        }
        for text in ["s3://", "s3://b/../c", "s3://b//c", "az://acct", "gs://-b"] {
            assert!(matches!(Bucket::parse(text), Some(Err(_))), "{text}");
        }
    }

    #[test]
    fn every_file_is_read_oldest_first() {
        let file = |path: &str, modified| FileInfo {
            name: path.into(),
            path: path.into(),
            size: 1,
            modified: Some(modified),
            identity: None,
            can_read: true,
        };
        let set = every_file(vec![file("b", 2), file("c", 1), file("a", 2)]);
        let order: Vec<_> = set.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(order, ["c", "a", "b"]);
        assert_eq!(set_label(&set.name), "All files");
    }
}
