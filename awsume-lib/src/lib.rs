pub mod aws_files;
pub mod cache;
pub mod config;
pub mod credentials;
pub mod errors;
pub mod profile;
pub mod sts;

pub use aws_files::AwsFiles;
pub use cache::CredentialCache;
pub use config::{AwsumeConfig, ConfigManager};
pub use credentials::{AssumeRoleRequest, Credentials, GetSessionTokenRequest, Profile};
pub use errors::{AwsumeError, Result};
pub use profile::{ArnComponents, ProfileManager};
pub use sts::StsService;

use tracing::info;

/// Core Awsume service that orchestrates credential retrieval
pub struct Awsume {
    profile_manager: ProfileManager,
    cache: CredentialCache,
    config: ConfigManager,
}

impl Awsume {
    pub fn new() -> Result<Self> {
        Ok(Self {
            profile_manager: ProfileManager::new()?,
            cache: CredentialCache::new()?,
            config: ConfigManager::new()?,
        })
    }

    pub fn profile_manager(&self) -> &ProfileManager {
        &self.profile_manager
    }

    pub fn cache(&self) -> &CredentialCache {
        &self.cache
    }

    pub fn config(&self) -> &ConfigManager {
        &self.config
    }

    pub async fn get_credentials(
        &self,
        profile_name: &str,
        use_cache: bool,
        mfa_token: Option<String>,
    ) -> Result<Credentials> {
        // Check cache first if enabled
        if use_cache {
            if let Some(cached_creds) = self.cache.get(profile_name)? {
                info!("Using cached credentials for profile: {}", profile_name);
                return Ok(cached_creds);
            }
        }

        // Load profile
        let profile = self.profile_manager.get_profile(profile_name)?;

        // Get credentials based on profile type
        let credentials = if profile.is_role_profile() {
            self.get_role_credentials(&profile, mfa_token).await?
        } else {
            self.get_source_credentials(&profile, mfa_token).await?
        };

        // Cache credentials if they have an expiration
        if use_cache && credentials.expiration.is_some() {
            self.cache.set(profile_name, credentials.clone())?;
        }

        Ok(credentials)
    }

    async fn get_source_credentials(
        &self,
        profile: &Profile,
        mfa_token: Option<String>,
    ) -> Result<Credentials> {
        // Get base credentials from AWS credentials file
        let base_creds = self.read_credentials_from_file(profile)?;

        // If MFA is required, get session token
        if profile.requires_mfa() {
            let sts = StsService::with_credentials(
                &base_creds.access_key_id,
                &base_creds.secret_access_key,
                base_creds.session_token.as_deref(),
                profile.region.as_deref(),
            )
            .await?;

            let request = GetSessionTokenRequest {
                duration_seconds: profile.duration_seconds,
                mfa_serial: profile.mfa_serial.clone(),
                mfa_token,
            };

            let mut creds = sts.get_session_token(request).await?;
            creds.region = profile.region.clone();
            Ok(creds)
        } else {
            Ok(base_creds.with_region(profile.region.clone().unwrap_or_default()))
        }
    }

    async fn get_role_credentials(
        &self,
        profile: &Profile,
        mfa_token: Option<String>,
    ) -> Result<Credentials> {
        // Resolve the profile chain
        let chain = self.profile_manager.resolve_profile_chain(&profile.name)?;

        let mut current_creds: Option<Credentials> = None;

        for (idx, profile_in_chain) in chain.iter().enumerate() {
            if idx == 0 {
                // First profile in chain - get base credentials
                current_creds = Some(self.get_source_credentials(profile_in_chain, mfa_token.clone()).await?);
            } else {
                // Subsequent profiles - assume role using previous credentials
                let prev_creds = current_creds.as_ref().unwrap();

                let sts = StsService::with_credentials(
                    &prev_creds.access_key_id,
                    &prev_creds.secret_access_key,
                    prev_creds.session_token.as_deref(),
                    profile_in_chain.region.as_deref(),
                )
                .await?;

                let request = AssumeRoleRequest {
                    role_arn: profile_in_chain
                        .role_arn
                        .clone()
                        .ok_or_else(|| AwsumeError::InvalidProfile("Role ARN not specified".to_string()))?,
                    session_name: profile_in_chain.get_session_name(),
                    duration_seconds: profile_in_chain.duration_seconds,
                    external_id: profile_in_chain.external_id.clone(),
                    mfa_serial: profile_in_chain.mfa_serial.clone(),
                    mfa_token: mfa_token.clone(),
                    session_policy: profile_in_chain.session_policy.clone(),
                    session_policy_arns: profile_in_chain.session_policy_arns.clone(),
                };

                let mut creds = sts.assume_role(request).await?;
                creds.region = profile_in_chain.region.clone();
                current_creds = Some(creds);
            }
        }

        current_creds.ok_or_else(|| AwsumeError::InvalidProfile("No credentials obtained".to_string()))
    }

    fn read_credentials_from_file(&self, profile: &Profile) -> Result<Credentials> {
        use ini::Ini;

        let home = dirs::home_dir()
            .ok_or_else(|| AwsumeError::Configuration("Could not determine home directory".to_string()))?;

        let creds_path = home.join(".aws").join("credentials");

        if !creds_path.exists() {
            return Err(AwsumeError::InvalidCredentials(format!(
                "Credentials file not found for profile: {}",
                profile.name
            )));
        }

        let ini = Ini::load_from_file(&creds_path)?;
        let section = ini
            .section(Some(&profile.name))
            .ok_or_else(|| AwsumeError::InvalidCredentials(format!("Profile {} not found in credentials file", profile.name)))?;

        let access_key = section
            .get("aws_access_key_id")
            .ok_or_else(|| AwsumeError::InvalidCredentials("aws_access_key_id not found".to_string()))?;

        let secret_key = section
            .get("aws_secret_access_key")
            .ok_or_else(|| AwsumeError::InvalidCredentials("aws_secret_access_key not found".to_string()))?;

        let session_token = section.get("aws_session_token").map(|s| s.to_string());

        Ok(Credentials::new(
            access_key.to_string(),
            secret_key.to_string(),
            session_token,
        ))
    }

    pub async fn refresh_credentials(&self, profile_name: &str) -> Result<Credentials> {
        // Force refresh by ignoring cache
        self.get_credentials(profile_name, false, None).await
    }

    pub fn list_profiles(&self) -> Result<Vec<Profile>> {
        self.profile_manager.list_profiles()
    }

    pub fn list_cached_profiles(&self) -> Result<Vec<String>> {
        self.cache.list_cached_profiles()
    }

    pub fn clear_cache(&self) -> Result<()> {
        self.cache.clear_all()
    }

    pub fn clean_expired_cache(&self) -> Result<Vec<String>> {
        self.cache.clean_expired()
    }
}

impl Default for Awsume {
    fn default() -> Self {
        Self::new().expect("Failed to initialize Awsume")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_awsume_creation() {
        let awsume = Awsume::new();
        assert!(awsume.is_ok());
    }
}
