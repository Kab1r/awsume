use awsume_lib::{Awsume, AwsFiles};
use chrono::{DateTime, Duration, Utc};
use eyre::Result;
use std::collections::HashMap;
use tokio::time::{sleep, Duration as TokioDuration};
use tracing::{error, info, warn};
use tracing_subscriber::{fmt, prelude::*, EnvFilter};

const CHECK_INTERVAL_SECONDS: u64 = 60;
const REFRESH_THRESHOLD_MINUTES: i64 = 10;

#[derive(Debug, Clone)]
struct AutoRefreshProfile {
    name: String,
    expiration: DateTime<Utc>,
}

#[tokio::main]
async fn main() -> Result<()> {
    // Setup logging
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));

    tracing_subscriber::registry()
        .with(fmt::layer())
        .with(filter)
        .init();

    info!("Starting autoawsume daemon");

    let awsume = Awsume::new()?;

    loop {
        match check_and_refresh_profiles(&awsume).await {
            Ok(_) => {}
            Err(e) => {
                error!("Error checking profiles: {}", e);
            }
        }

        sleep(TokioDuration::from_secs(CHECK_INTERVAL_SECONDS)).await;
    }
}

async fn check_and_refresh_profiles(awsume: &Awsume) -> Result<()> {
    let profiles = find_auto_refresh_profiles()?;

    if profiles.is_empty() {
        return Ok(());
    }

    info!("Found {} auto-refresh profiles", profiles.len());

    let now = Utc::now();

    for profile in profiles {
        let time_until_expiration = profile.expiration - now;

        if time_until_expiration <= Duration::minutes(REFRESH_THRESHOLD_MINUTES) {
            if time_until_expiration.num_seconds() < 0 {
                info!("Profile '{}' has expired, removing", profile.name);
                // Delete expired profile
                if let Err(e) = delete_expired_profile(&profile.name) {
                    error!("Failed to delete expired profile '{}': {}", profile.name, e);
                }
            } else {
                info!(
                    "Refreshing profile '{}' (expires in {} minutes)",
                    profile.name,
                    time_until_expiration.num_minutes()
                );

                match awsume.refresh_credentials(&profile.name).await {
                    Ok(credentials) => {
                        // Write refreshed credentials back to credentials file
                        let aws_files = AwsFiles::new()?;
                        if let Err(e) = aws_files.write_credentials(&profile.name, &credentials) {
                            error!("Failed to write refreshed credentials for '{}': {}", profile.name, e);
                        } else {
                            info!("Successfully refreshed profile '{}'", profile.name);
                        }
                    }
                    Err(e) => {
                        error!("Failed to refresh profile '{}': {}", profile.name, e);
                    }
                }
            }
        }
    }

    Ok(())
}

fn find_auto_refresh_profiles() -> Result<Vec<AutoRefreshProfile>> {
    use ini::Ini;

    let home = dirs::home_dir().ok_or_else(|| eyre::eyre!("Could not determine home directory"))?;

    let credentials_path = home.join(".aws").join("credentials");

    if !credentials_path.exists() {
        return Ok(Vec::new());
    }

    let ini = Ini::load_from_file(&credentials_path)?;
    let mut profiles = Vec::new();

    for (section_name, properties) in ini.iter() {
        if let Some(name) = section_name {
            // Check if this profile has an awsume_expiration field
            if let Some(expiration_str) = properties.get("awsume_expiration") {
                match expiration_str.parse::<DateTime<Utc>>() {
                    Ok(expiration) => {
                        // Check if profile name contains "auto-refresh" or similar marker
                        // In the Python version, this was controlled by the `autoawsume` command
                        // For now, we'll auto-refresh any profile with an expiration
                        profiles.push(AutoRefreshProfile {
                            name: name.to_string(),
                            expiration,
                        });
                    }
                    Err(e) => {
                        warn!("Failed to parse expiration for profile '{}': {}", name, e);
                    }
                }
            }
        }
    }

    Ok(profiles)
}

fn delete_expired_profile(profile_name: &str) -> Result<()> {
    let aws_files = AwsFiles::new()?;
    aws_files.delete_profile(profile_name)?;
    Ok(())
}
