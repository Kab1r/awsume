use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Credentials {
    pub access_key_id: String,
    pub secret_access_key: String,
    pub session_token: Option<String>,
    pub region: Option<String>,
    pub expiration: Option<DateTime<Utc>>,
}

impl Credentials {
    pub fn new(
        access_key_id: String,
        secret_access_key: String,
        session_token: Option<String>,
    ) -> Self {
        Self {
            access_key_id,
            secret_access_key,
            session_token,
            region: None,
            expiration: None,
        }
    }

    pub fn with_region(mut self, region: String) -> Self {
        self.region = Some(region);
        self
    }

    pub fn with_expiration(mut self, expiration: DateTime<Utc>) -> Self {
        self.expiration = Some(expiration);
        self
    }

    pub fn is_expired(&self) -> bool {
        if let Some(expiration) = &self.expiration {
            *expiration <= Utc::now()
        } else {
            false
        }
    }

    pub fn to_env_vars(&self) -> HashMap<String, String> {
        let mut vars = HashMap::new();
        vars.insert("AWS_ACCESS_KEY_ID".to_string(), self.access_key_id.clone());
        vars.insert(
            "AWS_SECRET_ACCESS_KEY".to_string(),
            self.secret_access_key.clone(),
        );
        if let Some(token) = &self.session_token {
            vars.insert("AWS_SESSION_TOKEN".to_string(), token.clone());
            vars.insert("AWS_SECURITY_TOKEN".to_string(), token.clone());
        }
        if let Some(region) = &self.region {
            vars.insert("AWS_DEFAULT_REGION".to_string(), region.clone());
            vars.insert("AWS_REGION".to_string(), region.clone());
        }
        vars
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Profile {
    pub name: String,
    pub source_profile: Option<String>,
    pub role_arn: Option<String>,
    pub mfa_serial: Option<String>,
    pub region: Option<String>,
    pub output: Option<String>,
    pub duration_seconds: Option<u32>,
    pub external_id: Option<String>,
    pub role_session_name: Option<String>,
    pub session_policy: Option<String>,
    pub session_policy_arns: Option<Vec<String>>,
    pub credential_process: Option<String>,
    pub web_identity_token_file: Option<String>,
    pub saml_provider_arn: Option<String>,
    #[serde(flatten)]
    pub extra: HashMap<String, String>,
}

impl Profile {
    pub fn new(name: String) -> Self {
        Self {
            name,
            source_profile: None,
            role_arn: None,
            mfa_serial: None,
            region: None,
            output: None,
            duration_seconds: None,
            external_id: None,
            role_session_name: None,
            session_policy: None,
            session_policy_arns: None,
            credential_process: None,
            web_identity_token_file: None,
            saml_provider_arn: None,
            extra: HashMap::new(),
        }
    }

    pub fn is_role_profile(&self) -> bool {
        self.role_arn.is_some()
    }

    pub fn requires_mfa(&self) -> bool {
        self.mfa_serial.is_some()
    }

    pub fn get_session_name(&self) -> String {
        self.role_session_name
            .clone()
            .unwrap_or_else(|| format!("awsume-session-{}", chrono::Utc::now().timestamp()))
    }
}

#[derive(Debug, Clone)]
pub struct AssumeRoleRequest {
    pub role_arn: String,
    pub session_name: String,
    pub duration_seconds: Option<u32>,
    pub external_id: Option<String>,
    pub mfa_serial: Option<String>,
    pub mfa_token: Option<String>,
    pub session_policy: Option<String>,
    pub session_policy_arns: Option<Vec<String>>,
}

#[derive(Debug, Clone)]
pub struct GetSessionTokenRequest {
    pub duration_seconds: Option<u32>,
    pub mfa_serial: Option<String>,
    pub mfa_token: Option<String>,
}
