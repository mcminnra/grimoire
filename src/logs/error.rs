use std::io;
use std::path::PathBuf;

// TODO(human): Add Documentation
#[derive(Debug, thiserror::Error)]
pub enum LoadLogError {
    #[error("not a markdown file: {}", .0.display())]
    NotMarkdown(PathBuf),
    #[error("not a regular file: {}", .0.display())]
    NotAFile(PathBuf),
    #[error("log file name is not valid UTF-8: {}", .0.display())]
    NonUtf8Name(PathBuf),
    #[error("could not read {}: {source}", .path.display())]
    Io { path: PathBuf, source: io::Error },
}

impl LoadLogError {
    // TODO(human): Add Documentation
    pub fn is_not_a_log(&self) -> bool {
        match self {
            Self::NotMarkdown(_) | Self::NotAFile(_) => true,
            Self::NonUtf8Name(_) => false,
            Self::Io { source, .. } => source.kind() == io::ErrorKind::NotFound,
        }
    }
}

// TODO(human): Add Documentation
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct ParseLogError(pub String);
