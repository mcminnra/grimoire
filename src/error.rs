use std::io;
use std::path::PathBuf;

use crate::logs::ParseLogError;

// TODO(human): Add Documentation
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AppError {
    #[error("log directory not found: {}", .0.display())]
    LogDirMissing(PathBuf),
    #[error("no log named {0}")]
    NotFound(String),
    #[error("{0} changed on disk since it was loaded")]
    Conflict(String),
    /// A save was rejected because the new source's metadata can't be read. Nothing was written.
    #[error("{0}")]
    InvalidLog(ParseLogError),
    #[error("{0}")]
    Io(String),
    #[error("title {0:?} has no letters or numbers to name a file with")]
    InvalidTitle(String),
    #[error("a log named {0} already exists")]
    AlreadyExists(String),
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
