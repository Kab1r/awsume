use crate::credentials::Profile;
use crate::errors::{AwsumeError, Result};
use ini::Ini;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

pub struct AwsFiles {
    config_path: PathBuf,
    credentials_path: PathBuf,
}

impl AwsFiles {
    pub fn new() -> Result<Self> {
        let home = dirs::home_dir().ok_or_else(|| {
            AwsumeError::Configuration("Could not determine home directory".to_string())
        })?;

        let aws_dir = home.join(".aws");

        Ok(Self {
            config_path: aws_dir.join("config"),
            credentials_path: aws_dir.join("credentials"),
        })
    }

    pub fn with_paths(config_path: PathBuf, credentials_path: PathBuf) -> Self {
        Self {
            config_path,
            credentials_path,
        }
    }

    pub fn load_profiles(&self) -> Result<HashMap<String, Profile>> {
        let mut profiles = HashMap::new();

        // Load from credentials file
        if self.credentials_path.exists() {
            let creds = Ini::load_from_file(&self.credentials_path)?;
            for (section_name, properties) in creds.iter() {
                if let Some(name) = section_name {
                    let mut profile = Profile::new(name.to_string());
                    for (key, value) in properties.iter() {
                        match key {
                            "aws_access_key_id" => {}
                            "aws_secret_access_key" => {}
                            "aws_session_token" => {}
                            _ => {
                                profile.extra.insert(key.to_string(), value.to_string());
                            }
                        }
                    }
                    profiles.insert(name.to_string(), profile);
                }
            }
        }

        // Load from config file
        if self.config_path.exists() {
            let config = Ini::load_from_file(&self.config_path)?;
            for (section_name, properties) in config.iter() {
                if let Some(section) = section_name {
                    let name = if section.starts_with("profile ") {
                        section.strip_prefix("profile ").unwrap().to_string()
                    } else {
                        section.to_string()
                    };

                    let mut profile = profiles.remove(&name).unwrap_or_else(|| Profile::new(name.clone()));

                    for (key, value) in properties.iter() {
                        match key {
                            "source_profile" => profile.source_profile = Some(value.to_string()),
                            "role_arn" => profile.role_arn = Some(value.to_string()),
                            "mfa_serial" => profile.mfa_serial = Some(value.to_string()),
                            "region" => profile.region = Some(value.to_string()),
                            "output" => profile.output = Some(value.to_string()),
                            "duration_seconds" => {
                                profile.duration_seconds = value.parse().ok();
                            }
                            "external_id" => profile.external_id = Some(value.to_string()),
                            "role_session_name" => profile.role_session_name = Some(value.to_string()),
                            "credential_process" => profile.credential_process = Some(value.to_string()),
                            "web_identity_token_file" => {
                                profile.web_identity_token_file = Some(value.to_string())
                            }
                            _ => {
                                profile.extra.insert(key.to_string(), value.to_string());
                            }
                        }
                    }

                    profiles.insert(name, profile);
                }
            }
        }

        Ok(profiles)
    }

    pub fn get_profile(&self, name: &str) -> Result<Profile> {
        let profiles = self.load_profiles()?;
        profiles
            .get(name)
            .cloned()
            .ok_or_else(|| AwsumeError::ProfileNotFound(name.to_string()))
    }

    pub fn write_credentials(&self, profile_name: &str, creds: &crate::credentials::Credentials) -> Result<()> {
        let mut ini = if self.credentials_path.exists() {
            Ini::load_from_file(&self.credentials_path)?
        } else {
            // Create .aws directory if it doesn't exist
            if let Some(parent) = self.credentials_path.parent() {
                fs::create_dir_all(parent)?;
            }
            Ini::new()
        };

        ini.with_section(Some(profile_name))
            .set("aws_access_key_id", &creds.access_key_id)
            .set("aws_secret_access_key", &creds.secret_access_key);

        if let Some(token) = &creds.session_token {
            ini.with_section(Some(profile_name))
                .set("aws_session_token", token);
        }

        if let Some(region) = &creds.region {
            ini.with_section(Some(profile_name)).set("region", region);
        }

        if let Some(expiration) = &creds.expiration {
            ini.with_section(Some(profile_name))
                .set("awsume_expiration", &expiration.to_rfc3339());
        }

        ini.write_to_file(&self.credentials_path)?;

        // Set secure permissions on credentials file (0o600)
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let perms = fs::Permissions::from_mode(0o600);
            fs::set_permissions(&self.credentials_path, perms)?;
        }

        Ok(())
    }

    pub fn delete_profile(&self, profile_name: &str) -> Result<()> {
        if !self.credentials_path.exists() {
            return Ok(());
        }

        let mut ini = Ini::load_from_file(&self.credentials_path)?;
        ini.delete(Some(profile_name));
        ini.write_to_file(&self.credentials_path)?;

        Ok(())
    }

    pub fn list_profile_names(&self) -> Result<Vec<String>> {
        let profiles = self.load_profiles()?;
        let mut names: Vec<String> = profiles.keys().cloned().collect();
        names.sort();
        Ok(names)
    }
}

impl Default for AwsFiles {
    fn default() -> Self {
        Self::new().expect("Failed to initialize AwsFiles")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_profile_loading() {
        // This is a basic structure test
        let files = AwsFiles::new();
        assert!(files.is_ok());
    }
}
