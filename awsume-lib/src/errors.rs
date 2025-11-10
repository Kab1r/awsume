use thiserror::Error;

#[derive(Error, Debug)]
pub enum AwsumeError {
    #[error("Profile '{0}' not found")]
    ProfileNotFound(String),

    #[error("Invalid profile: {0}")]
    InvalidProfile(String),

    #[error("User authentication error: {0}")]
    UserAuthentication(String),

    #[error("Role authentication error: {0}")]
    RoleAuthentication(String),

    #[error("Invalid SAML response: {0}")]
    InvalidSaml(String),

    #[error("SAML assertion expired")]
    SamlExpired,

    #[error("Configuration error: {0}")]
    Configuration(String),

    #[error("Cache error: {0}")]
    Cache(String),

    #[error("Invalid credentials: {0}")]
    InvalidCredentials(String),

    #[error("MFA required but not provided")]
    MfaRequired,

    #[error("Invalid MFA token")]
    InvalidMfaToken,

    #[error("Session expired")]
    SessionExpired,

    #[error("AWS API error: {0}")]
    AwsApi(String),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Parse error: {0}")]
    Parse(String),

    #[error("INI parse error: {0}")]
    IniParse(#[from] ini::Error),

    #[error("YAML error: {0}")]
    Yaml(#[from] serde_yaml::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("XML error: {0}")]
    Xml(String),

    #[error("Base64 decode error: {0}")]
    Base64Decode(#[from] base64::DecodeError),

    #[error("Chrono parse error: {0}")]
    ChronoParse(String),

    #[error("{0}")]
    Other(String),
}

pub type Result<T> = std::result::Result<T, AwsumeError>;
