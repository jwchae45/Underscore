//! The user's own OpenAlex and Semantic Scholar keys, in the OS keychain by default.

use crate::error::CoreError;
use crate::secret::Secret;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Mutex;

pub const KEYCHAIN_SERVICE: &str = "com.jwchae.underscore";
pub const OPENALEX_ACCOUNT: &str = "openalex";
pub const SEMANTIC_SCHOLAR_ACCOUNT: &str = "semantic_scholar";

/// A pasted key without the blanks around it. Refuses an empty one.
pub(crate) fn pasted_key<'a>(key: &'a str, service: &str) -> Result<&'a str, CoreError> {
    match key.trim() {
        "" => Err(CoreError::InvalidInput(format!("the {service} key is empty"))),
        key => Ok(key),
    }
}

pub trait CredentialStore: Send + Sync {
    fn get(&self, account: &str) -> Result<Option<Secret<String>>, CoreError>;
    fn set(&self, account: &str, value: &str) -> Result<(), CoreError>;
    fn delete(&self, account: &str) -> Result<(), CoreError>;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CredentialBackend {
    /// The OS keychain (Secret Service, Windows Credential Manager, macOS Keychain).
    Keyring,
    /// A JSON file the caller names. Plaintext on disk; for machines with no keychain.
    File {
        path: PathBuf,
    },
    Memory,
}

impl CredentialBackend {
    pub(crate) fn open(&self) -> Box<dyn CredentialStore> {
        match self {
            CredentialBackend::Keyring => Box::new(KeyringStore),
            CredentialBackend::File { path } => Box::new(FileStore { path: path.clone() }),
            CredentialBackend::Memory => Box::new(MemoryStore::default()),
        }
    }
}

pub struct KeyringStore;

impl KeyringStore {
    fn entry(account: &str) -> Result<keyring::Entry, CoreError> {
        keyring::Entry::new(KEYCHAIN_SERVICE, account)
            .map_err(|e| CoreError::Credential(format!("the OS keychain refused the entry: {e}")))
    }
}

impl CredentialStore for KeyringStore {
    fn get(&self, account: &str) -> Result<Option<Secret<String>>, CoreError> {
        match Self::entry(account)?.get_password() {
            Ok(value) => Ok(Some(Secret::new(value))),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(CoreError::Credential(format!(
                "the OS keychain could not be read: {e}"
            ))),
        }
    }

    fn set(&self, account: &str, value: &str) -> Result<(), CoreError> {
        Self::entry(account)?.set_password(value).map_err(|e| {
            CoreError::Credential(format!("the OS keychain could not be written: {e}"))
        })
    }

    fn delete(&self, account: &str) -> Result<(), CoreError> {
        match Self::entry(account)?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(CoreError::Credential(format!(
                "the OS keychain could not delete the entry: {e}"
            ))),
        }
    }
}

pub struct FileStore {
    path: PathBuf,
}

impl FileStore {
    fn read(&self) -> Result<BTreeMap<String, String>, CoreError> {
        match std::fs::read(&self.path) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|e| {
                CoreError::Credential(format!(
                    "the credential file {} is not readable: {e}",
                    self.path.display()
                ))
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
            Err(e) => Err(CoreError::Credential(format!(
                "{}: {e}",
                self.path.display()
            ))),
        }
    }

    fn write(&self, map: &BTreeMap<String, String>) -> Result<(), CoreError> {
        let bytes =
            serde_json::to_vec_pretty(map).map_err(|e| CoreError::Credential(e.to_string()))?;
        crate::papers::fs::atomic_write(&self.path, &bytes)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&self.path, std::fs::Permissions::from_mode(0o600));
        }
        Ok(())
    }
}

impl CredentialStore for FileStore {
    fn get(&self, account: &str) -> Result<Option<Secret<String>>, CoreError> {
        Ok(self.read()?.remove(account).map(Secret::new))
    }

    fn set(&self, account: &str, value: &str) -> Result<(), CoreError> {
        let mut map = self.read()?;
        map.insert(account.to_owned(), value.to_owned());
        self.write(&map)
    }

    fn delete(&self, account: &str) -> Result<(), CoreError> {
        let mut map = self.read()?;
        if map.remove(account).is_some() {
            self.write(&map)?;
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct MemoryStore {
    map: Mutex<BTreeMap<String, String>>,
}

impl CredentialStore for MemoryStore {
    fn get(&self, account: &str) -> Result<Option<Secret<String>>, CoreError> {
        Ok(self
            .map
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(account)
            .cloned()
            .map(Secret::new))
    }

    fn set(&self, account: &str, value: &str) -> Result<(), CoreError> {
        self.map
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .insert(account.to_owned(), value.to_owned());
        Ok(())
    }

    fn delete(&self, account: &str) -> Result<(), CoreError> {
        self.map
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .remove(account);
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyStatus {
    pub configured: bool,
    pub fault: Option<String>,
}

pub struct Credentials<'a> {
    core: &'a crate::facade::Core,
}

impl crate::facade::Core {
    pub fn credentials(&self) -> Credentials<'_> {
        Credentials { core: self }
    }
}

impl Credentials<'_> {
    fn status_of(&self, account: &str) -> KeyStatus {
        match self.core.credential_store().get(account) {
            Ok(key) => KeyStatus {
                configured: key.is_some(),
                fault: None,
            },
            Err(e) => KeyStatus {
                configured: false,
                fault: Some(e.to_string()),
            },
        }
    }

    pub fn openalex_key_status(&self) -> KeyStatus {
        self.status_of(OPENALEX_ACCOUNT)
    }

    pub fn semantic_scholar_key_status(&self) -> KeyStatus {
        self.status_of(SEMANTIC_SCHOLAR_ACCOUNT)
    }

    pub fn set_semantic_scholar_key(&self, key: &str) -> Result<(), CoreError> {
        let key = pasted_key(key, "Semantic Scholar")?;
        self.core
            .credential_store()
            .set(SEMANTIC_SCHOLAR_ACCOUNT, key)
    }

    /// Asks Semantic Scholar whether it accepts a key, without storing it. Fails with
    /// `KeyRejected` when it does not.
    pub async fn check_semantic_scholar_key(&self, key: &str) -> Result<(), CoreError> {
        let key = pasted_key(key, "Semantic Scholar")?;
        self.core
            .check_semantic_scholar(&Secret::new(key.to_owned()))
            .await
    }

    pub fn clear_semantic_scholar_key(&self) -> Result<(), CoreError> {
        self.core.credential_store().delete(SEMANTIC_SCHOLAR_ACCOUNT)
    }

    pub(crate) fn semantic_scholar_key(&self) -> Result<Option<Secret<String>>, CoreError> {
        self.core.credential_store().get(SEMANTIC_SCHOLAR_ACCOUNT)
    }
}
