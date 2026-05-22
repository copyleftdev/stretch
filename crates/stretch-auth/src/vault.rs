use crate::error::{Error, Result};
use std::collections::HashMap;
use tokio::sync::RwLock;

/// In-process secret store. Production deployments should back this with
/// HashiCorp Vault, AWS Secrets Manager, or GCP Secret Manager via the
/// Anthropic Managed Agents vaults API.
pub struct SecretVault {
    secrets: RwLock<HashMap<String, String>>,
}

impl SecretVault {
    pub fn new() -> Self {
        Self {
            secrets: RwLock::new(HashMap::new()),
        }
    }

    /// Load secrets from environment — useful for development and CI.
    pub fn from_env(keys: &[&str]) -> Self {
        let vault = Self::new();
        let mut map = HashMap::new();
        for &key in keys {
            if let Ok(val) = std::env::var(key) {
                map.insert(key.to_owned(), val);
            }
        }
        // Safety: we're in `from_env` which is called before any async code
        *vault.secrets.try_write().expect("fresh lock") = map;
        vault
    }

    pub async fn get(&self, key: &str) -> Result<String> {
        self.secrets
            .read()
            .await
            .get(key)
            .cloned()
            .ok_or_else(|| Error::SecretNotFound { key: key.to_owned() })
    }

    pub async fn set(&self, key: impl Into<String>, value: impl Into<String>) {
        self.secrets.write().await.insert(key.into(), value.into());
    }

    pub async fn delete(&self, key: &str) -> bool {
        self.secrets.write().await.remove(key).is_some()
    }
}

impl Default for SecretVault {
    fn default() -> Self {
        Self::new()
    }
}
