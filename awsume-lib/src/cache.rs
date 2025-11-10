use crate::credentials::Credentials;
use crate::errors::{AwsumeError, Result};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Serialize, Deserialize)]
struct CachedCredentials {
    credentials: Credentials,
    cached_at: DateTime<Utc>,
}

pub struct CredentialCache {
    cache_dir: PathBuf,
}

impl CredentialCache {
    pub fn new() -> Result<Self> {
        let cache_dir = Self::get_cache_dir()?;

        // Create cache directory if it doesn't exist
        if !cache_dir.exists() {
            fs::create_dir_all(&cache_dir)?;

            // Set secure permissions on cache directory (0o700)
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let perms = fs::Permissions::from_mode(0o700);
                fs::set_permissions(&cache_dir, perms)?;
            }
        }

        Ok(Self { cache_dir })
    }

    fn get_cache_dir() -> Result<PathBuf> {
        let home = dirs::home_dir().ok_or_else(|| {
            AwsumeError::Configuration("Could not determine home directory".to_string())
        })?;

        Ok(home.join(".awsume").join("cache"))
    }

    fn get_cache_file_path(&self, profile_name: &str) -> PathBuf {
        self.cache_dir.join(format!("{}.json", profile_name))
    }

    pub fn get(&self, profile_name: &str) -> Result<Option<Credentials>> {
        let cache_file = self.get_cache_file_path(profile_name);

        if !cache_file.exists() {
            return Ok(None);
        }

        let contents = fs::read_to_string(&cache_file)?;
        let cached: CachedCredentials = serde_json::from_str(&contents)?;

        // Check if credentials are expired
        if cached.credentials.is_expired() {
            // Delete expired cache
            let _ = fs::remove_file(&cache_file);
            return Ok(None);
        }

        Ok(Some(cached.credentials))
    }

    pub fn set(&self, profile_name: &str, credentials: Credentials) -> Result<()> {
        let cache_file = self.get_cache_file_path(profile_name);

        let cached = CachedCredentials {
            credentials,
            cached_at: Utc::now(),
        };

        let json = serde_json::to_string_pretty(&cached)?;
        fs::write(&cache_file, json)?;

        // Set secure permissions on cache file (0o600)
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let perms = fs::Permissions::from_mode(0o600);
            fs::set_permissions(&cache_file, perms)?;
        }

        Ok(())
    }

    pub fn delete(&self, profile_name: &str) -> Result<()> {
        let cache_file = self.get_cache_file_path(profile_name);

        if cache_file.exists() {
            fs::remove_file(&cache_file)?;
        }

        Ok(())
    }

    pub fn clear_all(&self) -> Result<()> {
        if !self.cache_dir.exists() {
            return Ok(());
        }

        for entry in fs::read_dir(&self.cache_dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_file() && path.extension().and_then(|s| s.to_str()) == Some("json") {
                fs::remove_file(path)?;
            }
        }

        Ok(())
    }

    pub fn list_cached_profiles(&self) -> Result<Vec<String>> {
        if !self.cache_dir.exists() {
            return Ok(Vec::new());
        }

        let mut profiles = Vec::new();

        for entry in fs::read_dir(&self.cache_dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_file() && path.extension().and_then(|s| s.to_str()) == Some("json") {
                if let Some(file_stem) = path.file_stem().and_then(|s| s.to_str()) {
                    profiles.push(file_stem.to_string());
                }
            }
        }

        profiles.sort();
        Ok(profiles)
    }

    pub fn clean_expired(&self) -> Result<Vec<String>> {
        if !self.cache_dir.exists() {
            return Ok(Vec::new());
        }

        let mut removed = Vec::new();

        for entry in fs::read_dir(&self.cache_dir)? {
            let entry = entry?;
            let path = entry.path();
            if path.is_file() && path.extension().and_then(|s| s.to_str()) == Some("json") {
                if let Some(file_stem) = path.file_stem().and_then(|s| s.to_str()) {
                    // Try to load and check expiration
                    if let Ok(contents) = fs::read_to_string(&path) {
                        if let Ok(cached) = serde_json::from_str::<CachedCredentials>(&contents) {
                            if cached.credentials.is_expired() {
                                fs::remove_file(&path)?;
                                removed.push(file_stem.to_string());
                            }
                        }
                    }
                }
            }
        }

        Ok(removed)
    }
}

impl Default for CredentialCache {
    fn default() -> Self {
        Self::new().expect("Failed to initialize CredentialCache")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cache_creation() {
        let cache = CredentialCache::new();
        assert!(cache.is_ok());
    }
}
