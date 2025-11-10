use awsume_lib::{Awsume, AwsumeError, ConfigManager};
use clap::{ArgAction, Parser, Subcommand};
use colored::*;
use dialoguer::Password;
use eyre::Result;
use std::collections::HashMap;
use tracing::{error, info};
use tracing_subscriber::{fmt, prelude::*, EnvFilter};

#[derive(Parser)]
#[command(name = "awsume")]
#[command(author = "Trek10 Inc")]
#[command(version = "5.0.0")]
#[command(about = "AWS credential management tool", long_about = None)]
struct Cli {
    /// Profile to assume
    profile: Option<String>,

    /// Region to use
    #[arg(short, long)]
    region: Option<String>,

    /// Output profile name
    #[arg(short, long)]
    output_profile: Option<String>,

    /// Role session name
    #[arg(short = 'n', long)]
    session_name: Option<String>,

    /// Role session duration in seconds
    #[arg(short, long)]
    duration: Option<u32>,

    /// MFA token code
    #[arg(short = 't', long)]
    mfa_token: Option<String>,

    /// Don't use cached credentials
    #[arg(long, action = ArgAction::SetTrue)]
    no_cache: bool,

    /// Force refresh credentials
    #[arg(short = 'f', long, action = ArgAction::SetTrue)]
    force_refresh: bool,

    /// List available profiles
    #[arg(short, long, action = ArgAction::SetTrue)]
    list_profiles: bool,

    /// List cached profiles
    #[arg(long, action = ArgAction::SetTrue)]
    list_cache: bool,

    /// Show profile details
    #[arg(long, action = ArgAction::SetTrue)]
    show_details: bool,

    /// Use fuzzy matching for profile names
    #[arg(long, action = ArgAction::SetTrue)]
    fuzzy: bool,

    /// Clean expired cached credentials
    #[arg(long, action = ArgAction::SetTrue)]
    clean_cache: bool,

    /// Clear all cached credentials
    #[arg(long, action = ArgAction::SetTrue)]
    clear_cache: bool,

    /// Refresh the specified profile
    #[arg(long, action = ArgAction::SetTrue)]
    refresh: bool,

    /// Unset AWS environment variables
    #[arg(short, long, action = ArgAction::SetTrue)]
    unset: bool,

    /// Kill autoawsume daemon
    #[arg(long, action = ArgAction::SetTrue)]
    kill: bool,

    /// Enable debug logging
    #[arg(long, action = ArgAction::SetTrue)]
    debug: bool,

    /// Output format: env, json, or shell
    #[arg(long, default_value = "env")]
    output_format: String,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// Manage awsume configuration
    Config {
        #[command(subcommand)]
        action: ConfigAction,
    },
    /// Show version information
    Version,
}

#[derive(Subcommand)]
enum ConfigAction {
    /// Get a configuration value
    Get { key: String },
    /// Set a configuration value
    Set { key: String, value: String },
    /// List all configuration values
    List,
    /// Reset configuration to defaults
    Reset,
    /// Clear configuration
    Clear,
}

#[tokio::main]
async fn main() -> Result<()> {
    let cli = Cli::parse();

    // Setup logging
    let filter = if cli.debug {
        EnvFilter::new("debug")
    } else {
        EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"))
    };

    tracing_subscriber::registry()
        .with(fmt::layer().with_writer(std::io::stderr))
        .with(filter)
        .init();

    // Handle subcommands
    if let Some(command) = cli.command {
        return handle_command(command).await;
    }

    // Handle flags
    if cli.unset {
        println!("Unset");
        return Ok(());
    }

    if cli.kill {
        println!("Kill");
        return Ok(());
    }

    let awsume = Awsume::new()?;

    if cli.list_profiles {
        let profiles = awsume.list_profiles()?;
        println!("Available profiles:");
        println!("{}", awsume.profile_manager().format_profile_list(&profiles, cli.show_details));
        return Ok(());
    }

    if cli.list_cache {
        let cached = awsume.list_cached_profiles()?;
        println!("Cached profiles:");
        for profile in cached {
            println!("  {}", profile);
        }
        return Ok(());
    }

    if cli.clear_cache {
        awsume.clear_cache()?;
        println!("Cache cleared successfully");
        return Ok(());
    }

    if cli.clean_cache {
        let removed = awsume.clean_expired_cache()?;
        if removed.is_empty() {
            println!("No expired credentials found");
        } else {
            println!("Removed expired credentials:");
            for profile in removed {
                println!("  {}", profile);
            }
        }
        return Ok(());
    }

    // Get profile name
    let profile_name = cli.profile.ok_or_else(|| {
        eyre::eyre!("Profile name required. Use --list-profiles to see available profiles.")
    })?;

    // Load config for fuzzy matching
    let config = awsume.config().load()?;
    let use_fuzzy = cli.fuzzy || config.fuzzy_match;

    // Find profile (with fuzzy matching if enabled)
    let profile = if use_fuzzy {
        awsume.profile_manager().find_profile(&profile_name, true)?
    } else {
        awsume.profile_manager().get_profile(&profile_name)?
    };

    info!("Using profile: {}", profile.name);

    // Get MFA token if needed
    let mfa_token = if profile.requires_mfa() && cli.mfa_token.is_none() {
        Some(prompt_mfa_token()?)
    } else {
        cli.mfa_token
    };

    // Get credentials
    let use_cache = !cli.no_cache && !cli.force_refresh;
    let mut credentials = if cli.refresh {
        awsume.refresh_credentials(&profile.name).await?
    } else {
        awsume.get_credentials(&profile.name, use_cache, mfa_token).await?
    };

    // Override region if specified
    if let Some(region) = cli.region {
        credentials.region = Some(region);
    } else if credentials.region.is_none() {
        credentials.region = profile.region.clone();
    }

    // Output credentials
    output_credentials(&credentials, &cli.output_format, &profile.name)?;

    Ok(())
}

async fn handle_command(command: Commands) -> Result<()> {
    match command {
        Commands::Config { action } => handle_config_command(action).await,
        Commands::Version => {
            println!("awsume {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
    }
}

async fn handle_config_command(action: ConfigAction) -> Result<()> {
    let config_manager = ConfigManager::new()?;

    match action {
        ConfigAction::Get { key } => {
            if let Some(value) = config_manager.get(&key)? {
                println!("{}", serde_yaml::to_string(&value)?);
            } else {
                println!("Key '{}' not found", key);
            }
        }
        ConfigAction::Set { key, value } => {
            let yaml_value: serde_yaml::Value = serde_yaml::from_str(&value)?;
            config_manager.set(&key, yaml_value)?;
            println!("Configuration updated: {} = {}", key, value);
        }
        ConfigAction::List => {
            let all_config = config_manager.list()?;
            println!("Configuration:");
            for (key, value) in all_config {
                println!("  {}: {}", key, serde_yaml::to_string(&value)?.trim());
            }
        }
        ConfigAction::Reset => {
            config_manager.reset()?;
            println!("Configuration reset to defaults");
        }
        ConfigAction::Clear => {
            config_manager.clear()?;
            println!("Configuration cleared");
        }
    }

    Ok(())
}

fn prompt_mfa_token() -> Result<String> {
    Password::new()
        .with_prompt("MFA Token")
        .interact()
        .map_err(|e| eyre::eyre!("Failed to read MFA token: {}", e))
}

fn output_credentials(credentials: &awsume_lib::Credentials, format: &str, profile_name: &str) -> Result<()> {
    match format {
        "json" => {
            let json = serde_json::to_string_pretty(&credentials)?;
            println!("{}", json);
        }
        "env" => {
            // Format for shell wrapper: single line with space-separated values
            // Flag: Awsume
            // Fields: access_key secret_key session_token region awsume_profile aws_profile expiration
            let session_token = credentials.session_token.as_deref().unwrap_or("None");
            let region = credentials.region.as_deref().unwrap_or("None");
            let expiration = credentials
                .expiration
                .as_ref()
                .map(|e| e.to_rfc3339())
                .unwrap_or_else(|| "None".to_string());

            println!(
                "Awsume {} {} {} {} {} {} {}",
                credentials.access_key_id,
                credentials.secret_access_key,
                session_token,
                region,
                profile_name,
                profile_name,
                expiration
            );
        }
        "shell" => {
            // Export statements for shell
            println!("export AWS_ACCESS_KEY_ID=\"{}\"", credentials.access_key_id);
            println!("export AWS_SECRET_ACCESS_KEY=\"{}\"", credentials.secret_access_key);
            if let Some(token) = &credentials.session_token {
                println!("export AWS_SESSION_TOKEN=\"{}\"", token);
                println!("export AWS_SECURITY_TOKEN=\"{}\"", token);
            }
            if let Some(region) = &credentials.region {
                println!("export AWS_DEFAULT_REGION=\"{}\"", region);
                println!("export AWS_REGION=\"{}\"", region);
            }
            println!("export AWSUME_PROFILE=\"{}\"", profile_name);
        }
        _ => {
            return Err(eyre::eyre!("Unknown output format: {}", format));
        }
    }

    Ok(())
}
