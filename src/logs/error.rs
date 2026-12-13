//! Log-specific errors

use std::io;
use std::path::PathBuf;

/// Error that prevents a log from loading into Grimoire
#[derive(Debug, thiserror::Error)]
pub enum LogLoadError {
    #[error("not a markdown file: {}", .0.display())]
    NotMarkdown(PathBuf),
    #[error("not a regular file: {}", .0.display())]
    NotAFile(PathBuf),
    #[error("log file name is not valid UTF-8: {}", .0.display())]
    NonUtf8Name(PathBuf),
    #[error("could not read {}: {source}", .path.display())]
    Io { path: PathBuf, source: io::Error },
}

impl LogLoadError {
    /// Returns whether whether a `LogLoadError` is not a log
    ///
    /// A markdown with a Non-Utf8 name might be a valid log valid in format, but Grimoire doesn't support it it's file name.
    pub fn is_not_a_log(&self) -> bool {
        match self {
            Self::NotMarkdown(_) | Self::NotAFile(_) => true,
            Self::NonUtf8Name(_) => false,
            Self::Io { source, .. } => source.kind() == io::ErrorKind::NotFound,
        }
    }
}

/// Error that prevents a log from being parsed into Grimoire's format
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct LogParseError(pub String);
