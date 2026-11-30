//! Watches the log directory and reloads logs that change on disk.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use notify_debouncer_full::notify::{self, RecommendedWatcher, RecursiveMode};
use notify_debouncer_full::{DebounceEventResult, Debouncer, RecommendedCache, new_debouncer};
use tauri::{AppHandle, Manager};

use super::dir::is_log_file;
use crate::error::AppError;
use crate::event::AppEvent;
use crate::state::AppState;

/// How long a burst of events on one path has to settle before it's handled (decision 9).
const DEBOUNCE: Duration = Duration::from_millis(500);

/// Keeps the log directory watch alive. Dropping it stops the watcher.
pub struct LogWatcher {
    _debouncer: Debouncer<RecommendedWatcher, RecommendedCache>,
}

/// Starts watching `dir` and reloads every log file that changes in it.
///
/// Each changed log goes through [`crate::commands::reload_log`], so the store updates and the frontend gets [`AppEvent::LogChanged`]. Failures while handling events never stop the watch, they're reported with [`report`].
///
/// # Errors
///
/// - Propagates [`notify::Error`] if the watcher can't be created or `dir` can't be watched.
pub fn watch(app: AppHandle, dir: &Path) -> notify::Result<LogWatcher> {
    // NOTE: FSEvents reports symlink-resolved paths, so match events against both spellings of the dir
    let mut dirs = vec![dir.to_owned()];
    match dir.canonicalize() {
        Ok(canonical) if canonical != dir => dirs.push(canonical),
        Ok(_) => {}
        Err(e) => eprintln!("could not resolve log directory {}: {e}", dir.display()),
    }

    let handler = move |result: DebounceEventResult| match result {
        Ok(events) => {
            let paths = events.iter().flat_map(|event| event.paths.iter());
            // NOTE: the watcher isn't a command, so it looks the state up itself. It's managed before `setup()` starts the watch
            let state = app.state::<AppState>();
            for file_name in log_keys(&dirs, paths) {
                // NOTE: commands take owned handles, and both clones only copy shared references
                if let Err(e) = crate::commands::reload_log(app.clone(), state.clone(), file_name) {
                    report(&app, &e);
                    // NOTE: every other key in the batch would fail the same way, so report the missing dir once
                    if matches!(e, AppError::LogDirMissing(_)) {
                        break;
                    }
                }
            }
        }
        Err(errors) => {
            for e in errors {
                report(&app, &AppError::Io(format!("log watcher: {e}")));
            }
        }
    };

    let mut debouncer = new_debouncer(DEBOUNCE, None, handler)?;
    debouncer.watch(dir, RecursiveMode::NonRecursive)?;
    Ok(LogWatcher {
        _debouncer: debouncer,
    })
}

/// Reports a watcher failure on stderr and to the frontend as [`AppEvent::Error`].
///
/// A failed emit is only printed, since there's nowhere else left to report it.
fn report(app: &AppHandle, error: &AppError) {
    eprintln!("log watcher: {error}");
    if let Err(e) = (AppEvent::Error { error }).emit(app) {
        eprintln!("failed to emit an error event: {e}");
    }
}

/// Returns the key of every log file directly inside one of `dirs` among `paths`, each once.
///
/// Paths in other directories or subdirectories and non-`.md` files are skipped silently. Non-UTF-8 names can't be keyed, so they're skipped and reported on stderr.
fn log_keys<'a>(
    dirs: &[PathBuf],
    paths: impl IntoIterator<Item = &'a PathBuf>,
) -> BTreeSet<String> {
    paths
        .into_iter()
        .filter(|path| {
            path.parent()
                .is_some_and(|parent| dirs.iter().any(|dir| dir == parent))
        })
        .filter(|path| is_log_file(path))
        .filter_map(|path| match path.file_name().and_then(OsStr::to_str) {
            Some(name) => Some(name.to_owned()),
            None => {
                eprintln!(
                    "skipping log with a non-UTF-8 file name: {}",
                    path.display()
                );
                None
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs [`log_keys`] for `/logs` over `paths`.
    fn keys(paths: &[&str]) -> Vec<String> {
        let paths: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
        log_keys(&[PathBuf::from("/logs")], &paths)
            .into_iter()
            .collect()
    }

    #[test]
    fn keeps_md_files_directly_in_the_dir() {
        assert_eq!(keys(&["/logs/a.md", "/logs/B.MD"]), ["B.MD", "a.md"]);
    }

    #[test]
    fn skips_other_dirs_subdirs_and_non_md_files() {
        let skipped = [
            "/other/a.md",
            "/logs/sub/a.md",
            "/logs/notes.txt",
            "/logs/.syncthing.a.md.tmp",
            "/logs",
        ];
        assert!(keys(&skipped).is_empty());
    }

    #[test]
    fn dedupes_a_burst_on_one_file() {
        assert_eq!(keys(&["/logs/a.md", "/logs/a.md", "/logs/a.md"]), ["a.md"]);
    }

    #[test]
    fn keeps_both_sides_of_a_rename() {
        assert_eq!(
            keys(&["/logs/old.md", "/logs/new.md"]),
            ["new.md", "old.md"]
        );
    }

    #[test]
    fn matches_any_of_the_dir_spellings() {
        let dirs = [
            PathBuf::from("/home/me/logs"),
            PathBuf::from("/mnt/tank/logs"),
        ];
        let paths = [
            PathBuf::from("/home/me/logs/a.md"),
            PathBuf::from("/mnt/tank/logs/b.md"),
        ];
        let keys: Vec<_> = log_keys(&dirs, &paths).into_iter().collect();
        assert_eq!(keys, ["a.md", "b.md"]);
    }
}
