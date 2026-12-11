// TODO(human): Update stale documentation
//! Watches the log directory and reloads logs that change on disk.

use std::collections::BTreeSet;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use futures::StreamExt;
use futures::channel::mpsc;
use gpui_kit::{App, Context, Entity};
use notify_debouncer_full::notify::{self, RecommendedWatcher, RecursiveMode};
use notify_debouncer_full::{DebounceEventResult, Debouncer, RecommendedCache, new_debouncer};

use super::store::Logs;
use crate::error::AppError;

/// How long a burst of events on one path has to settle before it's handled (decision 9).
const DEBOUNCE: Duration = Duration::from_millis(500);

/// Keeps the log directory watch alive. Dropping it stops the watcher.
pub struct LogWatcher {
    _debouncer: Debouncer<RecommendedWatcher, RecommendedCache>,
}

// TODO(human): Update stale documentation
/// Starts watching `dir` and reloads every log file that changes in it.
///
/// Each changed log goes through [`crate::commands::reload_log`], so the store updates and the frontend gets [`AppEvent::LogChanged`]. Failures while handling events never stop the watch, they're reported with [`report`].
///
/// # Errors
///
/// - Propagates [`notify::Error`] if the watcher can't be created or `dir` can't be watched.
pub fn watch(
    dir: &Path,
    on_change: impl Fn(Result<BTreeSet<String>, AppError>) + Send + 'static,
) -> notify::Result<LogWatcher> {
    // NOTE: FSEvents reports symlink-resolved paths, so match events against both spellings of the dir
    let mut dirs = vec![dir.to_owned()];
    match dir.canonicalize() {
        Ok(canonical) if canonical != dir => dirs.push(canonical),
        Ok(_) => {}
        Err(e) => eprintln!("could not resolve log directory {}: {e}", dir.display()),
    }

    let handler = move |result: DebounceEventResult| match result {
        Ok(events) => {
            let file_names =
                changed_file_names(&dirs, events.iter().flat_map(|event| event.paths.iter()));
            if !file_names.is_empty() {
                on_change(Ok(file_names));
            }
        }
        Err(errors) => {
            for e in errors {
                on_change(Err(AppError::Io(format!("log watcher: {e}"))));
            }
        }
    };

    let mut debouncer = new_debouncer(DEBOUNCE, None, handler)?;
    debouncer.watch(dir, RecursiveMode::NonRecursive)?;
    Ok(LogWatcher {
        _debouncer: debouncer,
    })
}

// TODO(human): Update stale documentation
/// Returns the key of every log file directly inside one of `dirs` among `paths`, each once.
///
/// Paths in other directories or subdirectories and non-`.md` files are skipped silently. Non-UTF-8 names can't be keyed, so they're skipped and reported on stderr.
fn changed_file_names<'a>(
    dirs: &[PathBuf],
    paths: impl IntoIterator<Item = &'a PathBuf>,
) -> BTreeSet<String> {
    paths
        .into_iter()
        .filter(|path| {
            path.parent()
                .is_some_and(|parent| dirs.iter().any(|dir| dir == parent))
        })
        .filter_map(|path| match path.file_name().and_then(OsStr::to_str) {
            Some(name) => Some(name.to_owned()),
            None => {
                eprintln!("skipping file with a non-UTF-8 name: {}", path.display());
                None
            }
        })
        .collect()
}

// TODO(human): Add Documentation
pub fn start_watcher(logs: &Entity<Logs>, dir: &Path, cx: &mut App) -> notify::Result<()> {
    let (tx, mut rx) = mpsc::unbounded();
    let watcher = watch(dir, move |batch| {
        // NOTE: the receiver only closes when the app shuts down
        if let Err(e) = tx.unbounded_send(batch) {
            eprintln!("log watcher: app stopped listening: {e}");
        }
    })?;
    logs.update(cx, |logs, _| logs.set_watcher(watcher));

    let weak = logs.downgrade();
    cx.spawn(async move |cx| {
        while let Some(batch) = rx.next().await {
            if weak.update(cx, |logs, cx| apply(logs, batch, cx)).is_err() {
                break;
            }
        }
    })
    .detach();
    Ok(())
}

// TODO(human): Add Documentation
fn apply(logs: &mut Logs, batch: Result<BTreeSet<String>, AppError>, cx: &mut Context<Logs>) {
    let file_names = match batch {
        Ok(file_names) => file_names,
        Err(e) => return logs.report(e, cx),
    };
    for file_name in file_names {
        if let Err(e) = logs.reload(&file_name, cx) {
            // NOTE: every other file in the batch would fail the same way, so report the missing dir once
            let missing = matches!(e, AppError::LogDirMissing(_));
            logs.report(e, cx);
            if missing {
                break;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // TODO(human): Update stale documentation
    /// Runs [`log_keys`] for `/logs` over `paths`.
    fn file_names(paths: &[&str]) -> Vec<String> {
        let paths: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
        changed_file_names(&[PathBuf::from("/logs")], &paths)
            .into_iter()
            .collect()
    }

    // TODO(human): Add Documentation
    #[test]
    fn keeps_files_directly_in_the_dir() {
        assert_eq!(
            file_names(&["/logs/a.md", "/logs/B.MD", "/logs/notes.txt"]),
            ["B.MD", "a.md", "notes.txt"]
        );
    }

    // TODO(human): Add Documentation
    #[test]
    fn skips_other_dirs_and_subdirs() {
        let skipped = ["/other/a.md", "/logs/sub/a.md", "/logs"];
        assert!(file_names(&skipped).is_empty());
    }

    #[test]
    fn dedupes_a_burst_on_one_file() {
        assert_eq!(
            file_names(&["/logs/a.md", "/logs/a.md", "/logs/a.md"]),
            ["a.md"]
        );
    }

    #[test]
    fn keeps_both_sides_of_a_rename() {
        assert_eq!(
            file_names(&["/logs/old.md", "/logs/new.md"]),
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
        let file_names: Vec<_> = changed_file_names(&dirs, &paths).into_iter().collect();
        assert_eq!(file_names, ["a.md", "b.md"]);
    }
}
