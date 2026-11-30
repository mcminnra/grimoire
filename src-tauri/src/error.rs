use std::io;
use std::path::PathBuf;

use serde::Serialize;
use serde::ser::{SerializeStruct, Serializer};

use crate::collection::LogError;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AppError {
    #[error("log directory not found: {}", .0.display())]
    LogDirMissing(PathBuf),
    #[error("no log named {0}")]
    NotFound(String),
    #[error("invalid log file name: {0:?}")]
    InvalidFileName(String),
    #[error("{0} changed on disk since it was loaded")]
    Conflict(String),
    /// A save was rejected because the new source's metadata can't be read. Nothing was written.
    #[error("{0}")]
    InvalidLog(LogError),
    #[error("{0}")]
    Io(String),
    /// A bug or broken invariant in the app itself, like a poisoned lock or a failed event emit.
    #[error("{0}")]
    Internal(String),
}

impl AppError {
    /// Returns the stable camelCase name of the variant for the frontend.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::LogDirMissing(_) => "logDirMissing",
            Self::NotFound(_) => "notFound",
            Self::InvalidFileName(_) => "invalidFileName",
            Self::InvalidLog(_) => "invalidLog",
            Self::Conflict(_) => "conflict",
            Self::Io(_) => "io",
            Self::Internal(_) => "internal",
        }
    }
}

impl From<io::Error> for AppError {
    fn from(error: io::Error) -> Self {
        Self::Io(error.to_string())
    }
}

impl From<tauri::Error> for AppError {
    fn from(error: tauri::Error) -> Self {
        Self::Internal(error.to_string())
    }
}

impl Serialize for AppError {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut state = serializer.serialize_struct("AppError", 2)?;
        state.serialize_field("kind", self.kind())?;
        state.serialize_field("message", &self.to_string())?;
        state.end()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_as_kind_and_message() {
        let error = AppError::NotFound("a.md".into());
        let json = serde_json::to_value(&error).unwrap();
        assert_eq!(
            json,
            serde_json::json!({ "kind": "notFound", "message": "no log named a.md" })
        );
    }

    #[test]
    fn io_errors_keep_their_message() {
        let error = AppError::from(io::Error::other("disk on fire"));
        assert_eq!(error, AppError::Io("disk on fire".into()));
    }
}
