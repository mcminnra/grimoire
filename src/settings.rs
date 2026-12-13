//! App Settings

use std::path::PathBuf;

use crate::error::AppError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settings {
    pub logs_dir: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SettingsError {
    #[error("Unable to get {field}: {reason}")]
    Get { field: String, reason: String },
    // NOTE: Unused until settings can be written
    #[expect(dead_code)]
    #[error("Unable to set {field}: {reason}")]
    Set { field: String, reason: String },
}

impl Settings {
    pub fn new() -> Result<Self, SettingsError> {
        let logs_dir = logs_dir().map_err(|e| SettingsError::Get {
            field: "logs_dir".into(),
            reason: format!("{e}"),
        })?;

        Ok(Self { logs_dir })
    }
}

// TODO: This is tmp fn to get a hardcoded log file. This will be replaced by a first run experience and logs_dir resolving later
const GAME_LOG_DIR: &str = "tank/sync/logs/games";
/// Returns the game log directory under the user's home directory.
///
/// # Errors
///
/// - [`AppError::Io`] if the home directory is unknown.
fn logs_dir() -> Result<PathBuf, AppError> {
    let home =
        std::env::home_dir().ok_or_else(|| AppError::Io("home directory not found".into()))?;
    Ok(home.join(GAME_LOG_DIR))
}
