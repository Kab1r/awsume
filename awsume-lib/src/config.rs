use crate::errors::{AwsumeError, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AwsumeConfig {
    #[serde(default)]
    pub colors: bool,
    #[serde(default)]
    pub fuzzy_match: bool,
    #[serde(default)]
    pub role_duration: u32,
    #[serde(flatten)]
    pub extra: HashMap<String, serde_yaml::Value>,
}

impl Default for AwsumeConfig {
    fn default() -> Self {
        Self {
            colors: true,
            fuzzy_match: false,
            role_duration: 0,
            extra: HashMap::new(),
        }
    }
}

pub struct ConfigManager {
    config_path: PathBuf,
}

impl ConfigManager {
    pub fn new() -> Result<Self> {
        let config_path = Self::get_config_path()?;

        Ok(Self { config_path })
    }

    fn get_config_path() -> Result<PathBuf> {
        // Try XDG_CONFIG_HOME first
        if let Ok(xdg_config) = std::env::var("XDG_CONFIG_HOME") {
            let path = PathBuf::from(xdg_config).join("awsume").join("config.yaml");
            return Ok(path);
        }

        // Fall back to ~/.awsume/config.yaml
        let home = dirs::home_dir().ok_or_else(|| {
            AwsumeError::Configuration("Could not determine home directory".to_string())
        })?;

        Ok(home.join(".awsume").join("config.yaml"))
    }

    pub fn load(&self) -> Result<AwsumeConfig> {
        if !self.config_path.exists() {
            return Ok(AwsumeConfig::default());
        }

        let contents = fs::read_to_string(&self.config_path)?;
        let config: AwsumeConfig = serde_yaml::from_str(&contents)?;

        Ok(config)
    }

    pub fn save(&self, config: &AwsumeConfig) -> Result<()> {
        // Create config directory if it doesn't exist
        if let Some(parent) = self.config_path.parent() {
            if !parent.exists() {
                fs::create_dir_all(parent)?;

                // Set secure permissions on config directory (0o700)
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let perms = fs::Permissions::from_mode(0o700);
                    fs::set_permissions(parent, perms)?;
                }
            }
        }

        let yaml = serde_yaml::to_string(config)?;
        fs::write(&self.config_path, yaml)?;

        // Set secure permissions on config file (0o600)
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let perms = fs::Permissions::from_mode(0o600);
            fs::set_permissions(&self.config_path, perms)?;
        }

        Ok(())
    }

    pub fn get(&self, key: &str) -> Result<Option<serde_yaml::Value>> {
        let config = self.load()?;

        match key {
            "colors" => Ok(Some(serde_yaml::Value::Bool(config.colors))),
            "fuzzy_match" => Ok(Some(serde_yaml::Value::Bool(config.fuzzy_match))),
            "role_duration" => Ok(Some(serde_yaml::Value::Number(config.role_duration.into()))),
            _ => Ok(config.extra.get(key).cloned()),
        }
    }

    pub fn set(&self, key: &str, value: serde_yaml::Value) -> Result<()> {
        let mut config = self.load()?;

        match key {
            "colors" => {
                if let serde_yaml::Value::Bool(b) = value {
                    config.colors = b;
                } else {
                    return Err(AwsumeError::Configuration(
                        "colors must be a boolean".to_string(),
                    ));
                }
            }
            "fuzzy_match" => {
                if let serde_yaml::Value::Bool(b) = value {
                    config.fuzzy_match = b;
                } else {
                    return Err(AwsumeError::Configuration(
                        "fuzzy_match must be a boolean".to_string(),
                    ));
                }
            }
            "role_duration" => {
                if let serde_yaml::Value::Number(n) = value {
                    config.role_duration = n
                        .as_u64()
                        .ok_or_else(|| {
                            AwsumeError::Configuration("role_duration must be a positive number".to_string())
                        })?
                        as u32;
                } else {
                    return Err(AwsumeError::Configuration(
                        "role_duration must be a number".to_string(),
                    ));
                }
            }
            _ => {
                config.extra.insert(key.to_string(), value);
            }
        }

        self.save(&config)
    }

    pub fn list(&self) -> Result<HashMap<String, serde_yaml::Value>> {
        let config = self.load()?;
        let mut map = HashMap::new();

        map.insert("colors".to_string(), serde_yaml::Value::Bool(config.colors));
        map.insert(
            "fuzzy_match".to_string(),
            serde_yaml::Value::Bool(config.fuzzy_match),
        );
        map.insert(
            "role_duration".to_string(),
            serde_yaml::Value::Number(config.role_duration.into()),
        );

        for (k, v) in config.extra {
            map.insert(k, v);
        }

        Ok(map)
    }

    pub fn reset(&self) -> Result<()> {
        let config = AwsumeConfig::default();
        self.save(&config)
    }

    pub fn clear(&self) -> Result<()> {
        if self.config_path.exists() {
            fs::remove_file(&self.config_path)?;
        }
        Ok(())
    }
}

impl Default for ConfigManager {
    fn default() -> Self {
        Self::new().expect("Failed to initialize ConfigManager")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_config() {
        let config = AwsumeConfig::default();
        assert_eq!(config.colors, true);
        assert_eq!(config.fuzzy_match, false);
        assert_eq!(config.role_duration, 0);
    }
}
