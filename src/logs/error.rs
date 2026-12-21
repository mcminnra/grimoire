//! Log and LogStore errors

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};

/// Error that prevents a log from loading source text
#[derive(Debug, thiserror::Error)]
pub enum LogReadError {
    #[error("log file not found: {}", .0.display())]
    NotFound(PathBuf),
    #[error("not a regular file: {}", .0.display())]
    NotAFile(PathBuf),
    #[error("not a markdown file: {}", .0.display())]
    NotMarkdown(PathBuf),
    #[error("could not read {}: {source}", .path.display())]
    Io { path: PathBuf, source: io::Error },
}

/// Error that prevents source text from being parsed
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct LogParseError(pub String);

/// Error that prevents a log from writing source
#[derive(Debug, thiserror::Error)]
pub enum LogWriteError {
    #[error("{} changed on disk since it was loaded", .0.display())]
    Conflict(OsString),
    /// A save was rejected because the new source's metadata can't be parsed. We don't write invalid logs.
    #[error("{0}")]
    InvalidSource(#[source] LogParseError),
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
}

/// Error from store performing operations on the collection
#[derive(Debug, thiserror::Error)]
pub enum LogStoreError {
    #[error("log directory not found: {}", .0.display())]
    DirectoryMissing(PathBuf),
    #[error("no log named {}", .0.display())]
    NotFound(OsString),
    #[error("a log named {} already exists", .0.display())]
    AlreadyExists(OsString),
    #[error("title {0:?} has no letters or numbers to name a file with")]
    InvalidTitle(String),
    #[error("{0}")]
    Write(#[from] LogWriteError),
    #[error("{}: {source}", path.display())]
    Io { path: PathBuf, source: io::Error },
}

impl LogStoreError {
    /// Map `io` errors to more specific `LogStoreError`
    pub(super) fn from_io(path: &Path, source: io::Error) -> Self {
        match source.kind() {
            io::ErrorKind::NotFound => Self::DirectoryMissing(path.to_owned()),
            _ => Self::Io {
                path: path.to_owned(),
                source,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn io_errors_keep_their_message() {
        let path = Path::new("games");
        let source = io::Error::new(io::ErrorKind::PermissionDenied, "disk on fire");
        let error = LogStoreError::from_io(path, source);
        assert_eq!(error.to_string(), "games: disk on fire");
        assert!(matches!(error, LogStoreError::Io { path: dir, source }
            if dir == path && source.kind() == io::ErrorKind::PermissionDenied));
    }
}
