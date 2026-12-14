use mousecurve_core::ValidationError;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum SettingsError {
    #[error("settings are larger than {0} bytes")]
    TooLarge(usize),
    #[error("settings are not valid TOML: {0}")]
    Syntax(String),
    #[error("settings are not valid JSON: {0}")]
    Json(String),
    #[error("settings format {0} is newer than this version of mousecurve supports")]
    UnsupportedFormat(u32),
    #[error("at least one profile is needed")]
    NoProfiles,
    #[error("at most {0} profiles are allowed")]
    TooManyProfiles(usize),
    #[error("at most {0} device rules are allowed")]
    TooManyDeviceRules(usize),
    #[error("two profiles are named \"{0}\"")]
    DuplicateProfile(String),
    #[error("device rule \"{rule}\" uses unknown profile \"{profile}\"")]
    UnknownProfile { rule: String, profile: String },
    #[error("profile \"{profile}\": {}", join(.errors))]
    InvalidProfile { profile: String, errors: Vec<ValidationError> },
    #[error("device settings \"{device}\": {}", join(.errors))]
    InvalidDevice { device: String, errors: Vec<ValidationError> },
}

fn join(errors: &[ValidationError]) -> String {
    errors.iter().map(ToString::to_string).collect::<Vec<_>>().join("; ")
}
