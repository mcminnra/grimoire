//! Anything to do will loading, parsing, storing, or watching a log.

mod error;
mod frontmatter;
mod log;
mod store;
mod watch;

pub use error::LogParseError;
pub use log::{Log, Rating, Status};
pub use store::{LogEvent, LogStore, Logs};
pub use watch::start_watcher;
