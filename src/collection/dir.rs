//! Where the log directory is, which files in it are logs, and which keys are safe to resolve inside it.

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::log::Log;
use crate::error::AppError;

// TODO: This should exist in settings once that feature exists
const GAME_LOG_DIR: &str = "tank/sync/logs/games";

// TODO: eventually we'll want this function to read settings, but for now it's hardcoded path
/// Returns the game log directory under the user's home directory.
///
/// # Errors
///
/// - [`AppError::Io`] if the home directory is unknown.
pub fn log_dir() -> Result<PathBuf, AppError> {
    let home =
        std::env::home_dir().ok_or_else(|| AppError::Io("home directory not found".into()))?;
    Ok(home.join(GAME_LOG_DIR))
}

/// Returns whether `path` names a log file, meaning it has a `.md` extension in any case.
///
/// Only looks at the path, never the filesystem, so the watcher can also check a path that was just deleted. The loader and the watcher both use this so they agree on what a log is.
pub fn is_log_file(path: &Path) -> bool {
    path.extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
}

/// Loads game logs from `dir`, one [`Log`] per log file, sorted by path.
///
/// Only regular files at the top level of `dir` that pass [`is_log_file`] are loaded. Per-file failures are recorded on [`Log::error`] instead of failing the whole load. A file whose name isn't valid UTF-8 can't be keyed, so it's skipped and reported on stderr.
///
/// # Errors
///
/// - [`AppError::LogDirMissing`] if `dir` doesn't exist.
/// - [`AppError::Io`] if `dir` isn't a directory or can't be listed.
pub fn load_logs(dir: &Path) -> Result<Vec<Log>, AppError> {
    // Ensure log dir
    match fs::metadata(dir) {
        Ok(meta) if meta.is_dir() => {}
        Ok(_) => {
            return Err(io::Error::new(
                io::ErrorKind::NotADirectory,
                format!("log path is not a directory: {}", dir.display()),
            )
            .into());
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {
            return Err(AppError::LogDirMissing(dir.to_owned()));
        }
        Err(e) => return Err(AppError::Io(format!("{}: {e}", dir.display()))),
    }

    // Collect log files
    let mut paths: Vec<PathBuf> = Vec::new();
    let with_path = |e: io::Error| io::Error::new(e.kind(), format!("{}: {e}", dir.display()));
    for entry in fs::read_dir(dir).map_err(with_path)? {
        let path = entry.map_err(with_path)?.path();
        if !is_log_file(&path) || !path.is_file() {
            continue;
        }
        if path.file_name().and_then(OsStr::to_str).is_none() {
            eprintln!(
                "skipping log with a non-UTF-8 file name: {}",
                path.display()
            );
            continue;
        }
        paths.push(path);
    }
    paths.sort();

    // Parse logs
    Ok(paths
        .into_iter()
        .map(Log::load)
        .collect::<io::Result<_>>()?)
}

/// Checks that `file_name` is safe to join onto the log directory.
///
/// A key must be one path component, so `..`, `a/b.md`, `/a.md` and an empty key are rejected while `a..b.md` is fine. `\` is rejected too since it's a separator on Windows.
///
/// # Errors
///
/// - [`AppError::InvalidFileName`] if `file_name` isn't a single component, contains `\`, or isn't a `.md` file.
pub fn validate_key(file_name: &str) -> Result<(), AppError> {
    let path = Path::new(file_name);
    let single = path.file_name() == Some(OsStr::new(file_name)) && !file_name.contains('\\');
    if single && is_log_file(path) {
        Ok(())
    } else {
        Err(AppError::InvalidFileName(file_name.to_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::fresh_dir;

    #[test]
    fn log_files_are_md_paths() {
        for path in [
            "a.md",
            "A.MD",
            "a.Md",
            "logs/007-first-light.md",
            ".hidden.md",
            "a.sync-conflict-1.md",
        ] {
            assert!(is_log_file(Path::new(path)), "{path} should be a log");
        }
        for path in ["a.txt", "a.md.tmp", ".syncthing.a.md.tmp", "md", ""] {
            assert!(!is_log_file(Path::new(path)), "{path} should not be a log");
        }
    }

    #[test]
    fn load_logs_loads_only_top_level_md_files_in_order() {
        let dir = fresh_dir("load-filter");
        for name in [
            "b.md",
            "a.md",
            ".hidden.md",
            "notes.txt",
            ".syncthing.a.md.tmp",
        ] {
            fs::write(dir.join(name), "---\ntitle: Foo\n---\n").unwrap();
        }
        fs::create_dir(dir.join("dir.md")).unwrap();
        fs::create_dir(dir.join("sub")).unwrap();
        fs::write(dir.join("sub/c.md"), "---\ntitle: Foo\n---\n").unwrap();

        let logs = load_logs(&dir).unwrap();
        let names: Vec<_> = logs.iter().map(Log::file_name).collect();
        assert_eq!(names, [".hidden.md", "a.md", "b.md"]);
    }

    // NOTE: unix only since Windows paths can't be built from raw bytes
    #[cfg(unix)]
    #[test]
    fn load_logs_skips_non_utf8_file_names() {
        use std::os::unix::ffi::OsStrExt;
        let dir = fresh_dir("load-non-utf8");
        fs::write(dir.join("a.md"), "---\ntitle: A\n---\n").unwrap();
        let bad = dir.join(OsStr::from_bytes(b"\xff.md"));
        if let Err(e) = fs::write(&bad, "") {
            // NOTE: APFS on macOS rejects non-UTF-8 names, so this case can only happen on Linux
            eprintln!("skipping test, filesystem rejects non-UTF-8 names: {e}");
            return;
        }

        let logs = load_logs(&dir).unwrap();
        let names: Vec<_> = logs.iter().map(Log::file_name).collect();
        assert_eq!(names, ["a.md"]);
    }

    #[test]
    fn load_logs_from_empty_dir_is_empty() {
        let dir = fresh_dir("load-empty");
        assert!(load_logs(&dir).unwrap().is_empty());
    }

    #[test]
    fn load_logs_from_missing_dir_is_log_dir_missing() {
        let dir = fresh_dir("load-missing").join("nope");
        assert_eq!(load_logs(&dir).unwrap_err(), AppError::LogDirMissing(dir));
    }

    #[test]
    fn load_logs_from_a_file_is_io() {
        let file = fresh_dir("load-file").join("file.md");
        fs::write(&file, "").unwrap();
        let error = load_logs(&file).unwrap_err();
        assert!(matches!(error, AppError::Io(_)), "{error:?}");
    }
}
