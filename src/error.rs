use std::io;
use std::path::PathBuf;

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
    // TODO(human): Update stale documentation
    /// A bug or broken invariant in the app itself, like a poisoned lock or a failed event emit.
    #[error("{0}")]
    Internal(String),
}

impl From<io::Error> for AppError {
    fn from(error: io::Error) -> Self {
        Self::Io(error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn io_errors_keep_their_message() {
        let error = AppError::from(io::Error::other("disk on fire"));
        assert_eq!(error, AppError::Io("disk on fire".into()));
    }
}
