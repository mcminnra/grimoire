// TODO(human): Update stale documentation
//! The collection of game logs: one markdown file per game in the log directory.
//!
//! A file is read into a [`Log`](log::Log), held in a [`LogStore`] keyed by file name, and kept in step with disk by [`watch()`].

mod dir;
mod error;
mod frontmatter;
mod log;
mod metadata;
mod store;
mod watch;

pub use error::LogError;
pub use log::Log;
pub use metadata::{Rating, Status};
pub use store::{LogEvent, LogStore, Logs};
pub use watch::start_watcher;
