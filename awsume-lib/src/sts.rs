use crate::credentials::{AssumeRoleRequest, Credentials, GetSessionTokenRequest};
use crate::errors::{AwsumeError, Result};
use aws_config::meta::region::RegionProviderChain;
use aws_config::BehaviorVersion;
use aws_sdk_sts::config::Region;
use aws_sdk_sts::types::PolicyDescriptorType;
use aws_sdk_sts::Client as StsClient;
use chrono::{DateTime, Utc};

pub struct StsService {
    client: StsClient,
}

impl StsService {
    pub async fn new() -> Result<Self> {
        let config = aws_config::load_defaults(BehaviorVersion::latest()).await;
        let client = StsClient::new(&config);

        Ok(Self { client })
    }

    pub async fn with_region(region: &str) -> Result<Self> {
        let region_provider = RegionProviderChain::first_try(Region::new(region.to_string()))
            .or_default_provider();

        let config = aws_config::defaults(BehaviorVersion::latest())
            .region(region_provider)
            .load()
            .await;

        let client = StsClient::new(&config);

        Ok(Self { client })
    }

    pub async fn with_credentials(
        access_key: &str,
        secret_key: &str,
        session_token: Option<&str>,
        region: Option<&str>,
    ) -> Result<Self> {
        use aws_sdk_sts::config::Credentials as AwsCredentials;

        let creds = AwsCredentials::new(
            access_key,
            secret_key,
            session_token.map(|s| s.to_string()),
            None,
            "awsume",
        );

        let mut config_loader = aws_config::defaults(BehaviorVersion::latest()).credentials_provider(creds);

        if let Some(r) = region {
            config_loader = config_loader.region(Region::new(r.to_string()));
        }

        let config = config_loader.load().await;
        let client = StsClient::new(&config);

        Ok(Self { client })
    }

    pub async fn assume_role(&self, request: AssumeRoleRequest) -> Result<Credentials> {
        let mut assume_role_request = self
            .client
            .assume_role()
            .role_arn(&request.role_arn)
            .role_session_name(&request.session_name);

        if let Some(duration) = request.duration_seconds {
            assume_role_request = assume_role_request.duration_seconds(duration as i32);
        }

        if let Some(external_id) = &request.external_id {
            assume_role_request = assume_role_request.external_id(external_id);
        }

        if let Some(mfa_serial) = &request.mfa_serial {
            assume_role_request = assume_role_request.serial_number(mfa_serial);

            if let Some(mfa_token) = &request.mfa_token {
                assume_role_request = assume_role_request.token_code(mfa_token);
            } else {
                return Err(AwsumeError::MfaRequired);
            }
        }

        if let Some(policy) = &request.session_policy {
            assume_role_request = assume_role_request.policy(policy);
        }

        if let Some(policy_arns) = &request.session_policy_arns {
            for arn in policy_arns {
                let policy_descriptor = PolicyDescriptorType::builder().arn(arn).build();
                assume_role_request = assume_role_request.policy_arns(policy_descriptor);
            }
        }

        let response = assume_role_request.send().await.map_err(|e| {
            AwsumeError::AwsApi(format!("Failed to assume role: {}", e))
        })?;

        let aws_creds = response
            .credentials()
            .ok_or_else(|| AwsumeError::InvalidCredentials("No credentials returned".to_string()))?;

        // Convert AWS SDK DateTime to chrono DateTime
        let expiration_secs = aws_creds.expiration().as_secs_f64();
        let expiration = DateTime::<Utc>::from_timestamp(expiration_secs as i64, 0)
            .ok_or_else(|| AwsumeError::ChronoParse("Invalid expiration timestamp".to_string()))?;

        Ok(Credentials {
            access_key_id: aws_creds.access_key_id().to_string(),
            secret_access_key: aws_creds.secret_access_key().to_string(),
            session_token: Some(aws_creds.session_token().to_string()),
            region: None,
            expiration: Some(expiration),
        })
    }

    pub async fn get_session_token(&self, request: GetSessionTokenRequest) -> Result<Credentials> {
        let mut session_token_request = self.client.get_session_token();

        if let Some(duration) = request.duration_seconds {
            session_token_request = session_token_request.duration_seconds(duration as i32);
        }

        if let Some(mfa_serial) = &request.mfa_serial {
            session_token_request = session_token_request.serial_number(mfa_serial);

            if let Some(mfa_token) = &request.mfa_token {
                session_token_request = session_token_request.token_code(mfa_token);
            } else {
                return Err(AwsumeError::MfaRequired);
            }
        }

        let response = session_token_request.send().await.map_err(|e| {
            AwsumeError::AwsApi(format!("Failed to get session token: {}", e))
        })?;

        let aws_creds = response
            .credentials()
            .ok_or_else(|| AwsumeError::InvalidCredentials("No credentials returned".to_string()))?;

        // Convert AWS SDK DateTime to chrono DateTime
        let expiration_secs = aws_creds.expiration().as_secs_f64();
        let expiration = DateTime::<Utc>::from_timestamp(expiration_secs as i64, 0)
            .ok_or_else(|| AwsumeError::ChronoParse("Invalid expiration timestamp".to_string()))?;

        Ok(Credentials {
            access_key_id: aws_creds.access_key_id().to_string(),
            secret_access_key: aws_creds.secret_access_key().to_string(),
            session_token: Some(aws_creds.session_token().to_string()),
            region: None,
            expiration: Some(expiration),
        })
    }

    pub async fn get_caller_identity(&self) -> Result<(String, String, String)> {
        let response = self.client.get_caller_identity().send().await.map_err(|e| {
            AwsumeError::AwsApi(format!("Failed to get caller identity: {}", e))
        })?;

        Ok((
            response.account().unwrap_or("").to_string(),
            response.user_id().unwrap_or("").to_string(),
            response.arn().unwrap_or("").to_string(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_sts_service_creation() {
        // This test just verifies the service can be created
        // Actual AWS calls would require credentials
        let result = StsService::new().await;
        assert!(result.is_ok());
    }
}
