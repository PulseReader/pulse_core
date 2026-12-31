use std::{fmt, path::PathBuf};

use zeroize::Zeroizing;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Server {
    pub name: String,
    pub host: String,
    pub port: u16,
    pub user: String,
    pub sign_in: SignIn,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum SignIn {
    #[default]
    Agent,
    KeyFile(PathBuf),
    Password,
}

pub struct Secret(Zeroizing<String>);

impl Secret {
    pub fn new(text: String) -> Self {
        Self(Zeroizing::new(text))
    }

    pub fn reveal(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Question {
    TrustServer {
        server: String,
        key_type: String,
        fingerprint: String,
    },
    Password {
        server: String,
        user: String,
    },
    Passphrase {
        key: PathBuf,
    },
    SecretKey {
        bucket: String,
        id: String,
    },
}

#[derive(Debug)]
pub enum Answer {
    Trust,
    Secret(Secret),
    Cancel,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secrets_are_never_printed() {
        let answer = Answer::Secret(Secret::new("open sesame".into()));
        assert_eq!(format!("{answer:?}"), "Secret(Secret)");
        let Answer::Secret(secret) = answer else {
            unreachable!()
        };
        assert_eq!(secret.reveal(), "open sesame");
    }
}
