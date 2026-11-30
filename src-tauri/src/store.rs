use std::collections::BTreeMap;
use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use crate::error::AppError;
use crate::parse::log::Log;
use crate::parse::parse::{is_log_file, load_logs};

/// Every log in the log directory, keyed by file name.
///
/// The backend's source of truth for the frontend.
#[derive(Debug)]
pub struct LogStore {
    /// The log directory, used to resolve keys back to paths.
    dir: PathBuf,
    logs: BTreeMap<String, Log>,
}

/// What [`LogStore::reload`] found on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reload {
    /// The file matches the stored log, or neither exists.
    Unchanged,
    /// The log is new or its contents changed.
    Changed,
    /// The file is gone, so the log was dropped from the store.
    Removed,
}

impl LogStore {
    /// Loads every log from `dir`.
    ///
    /// An empty directory is a store with no logs, not an error.
    ///
    /// # Errors
    ///
    /// - Propagates [`load_logs`] errors.
    pub fn load(dir: &Path) -> Result<Self, AppError> {
        let logs = load_logs(dir)?
            .into_iter()
            .map(|log| (log.file_name().to_owned(), log))
            .collect();
        Ok(Self {
            dir: dir.to_owned(),
            logs,
        })
    }

    /// Returns every log, sorted by file name.
    pub fn logs(&self) -> &BTreeMap<String, Log> {
        &self.logs
    }

    /// Returns the log keyed by `file_name`, or `None` if there isn't one.
    pub fn get(&self, file_name: &str) -> Option<&Log> {
        self.logs.get(file_name)
    }

    /// Re-reads the log keyed by `file_name` from disk and updates the store.
    ///
    /// Works for keys the store has never seen, so a new file is inserted. A file that exists but can't be read stays in the store with an `io` error. Changed means the file's contents differ from the stored log's.
    ///
    /// # Errors
    ///
    /// - [`AppError::InvalidFileName`] if `file_name` isn't a single `.md` file name, see [`validate_key`].
    /// - [`AppError::Io`] if the log's path can't be keyed.
    pub fn reload(&mut self, file_name: &str) -> Result<Reload, AppError> {
        validate_key(file_name)?;
        let path = self.dir.join(file_name);

        // NOTE: `Log::load` folds read errors into `LogError::Io`, so check for a missing file first
        if !path.is_file() {
            return Ok(match self.logs.remove(file_name) {
                Some(_) => Reload::Removed,
                None => Reload::Unchanged,
            });
        }

        let log = Log::load(path)?;
        if self
            .logs
            .get(file_name)
            .is_some_and(|old| old.source == log.source)
        {
            return Ok(Reload::Unchanged);
        }
        self.logs.insert(file_name.to_owned(), log);
        Ok(Reload::Changed)
    }

    /// Writes `source` to the log's file and replaces the log with the re-parsed result.
    ///
    /// Only writes if the file on disk still matches `expected`, the source the caller last loaded, so an edit made by another program in the meantime is never overwritten. The write is atomic, see [`write_atomic`]. Invalid frontmatter still writes, and comes back with [`Log::error`] set.
    ///
    /// # Errors
    ///
    /// - [`AppError::NotFound`] if no log has that file name.
    /// - [`AppError::Conflict`] if the file on disk differs from `expected` or is gone. Nothing is written.
    /// - [`AppError::Io`] if the file can't be read for the check or the write fails.
    pub fn save(
        &mut self,
        file_name: &str,
        source: String,
        expected: &str,
    ) -> Result<&Log, AppError> {
        let log = self
            .logs
            .get_mut(file_name)
            .ok_or_else(|| AppError::NotFound(file_name.to_owned()))?;
        let with_path = |e: io::Error| AppError::Io(format!("{}: {e}", log.path().display()));

        // NOTE: another program can still write between this check and the rename, accepted since editors ignore advisory locks
        let on_disk = match fs::read_to_string(log.path()) {
            Ok(on_disk) => on_disk,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Err(AppError::Conflict(file_name.to_owned()));
            }
            Err(e) => return Err(with_path(e)),
        };
        if on_disk != expected {
            return Err(AppError::Conflict(file_name.to_owned()));
        }

        write_atomic(log.path(), &source).map_err(with_path)?;
        *log = Log::parse(log.path().to_owned(), source)?;
        Ok(log)
    }
}

/// Writes `contents` to `path` through a temp file in the same directory, so readers see the old file or the new one, never half of one.
///
/// The temp file is `.<name>.tmp`, which [`is_log_file`] rejects, so the loader and watcher skip it. It's synced to disk, given the original's permissions, then renamed over the original. On failure the temp file is removed and the original is untouched.
///
/// Renaming gives the file a new inode, so hard links break and extended attributes like Finder tags aren't carried over.
///
/// # Errors
///
/// - Propagates any [`io::Error`] from creating, writing, syncing, or renaming the temp file.
fn write_atomic(path: &Path, contents: &str) -> io::Result<()> {
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no file name"))?;
    let tmp = path.with_file_name(format!(".{}.tmp", name.to_string_lossy()));

    let result = (|| {
        let mut file = File::create(&tmp)?;
        file.write_all(contents.as_bytes())?;
        // NOTE: `sync_all` uses `F_FULLFSYNC` on macOS, so the bytes reach the disk before the rename
        file.sync_all()?;
        if let Ok(meta) = fs::metadata(path) {
            fs::set_permissions(&tmp, meta.permissions())?;
        }
        fs::rename(&tmp, path)
    })();

    if result.is_err()
        && let Err(e) = fs::remove_file(&tmp)
        && e.kind() != io::ErrorKind::NotFound
    {
        eprintln!("failed to remove temp file {}: {e}", tmp.display());
    }
    result
}

/// Checks that `file_name` is safe to join onto the log directory.
///
/// A key must be one path component, so `..`, `a/b.md`, `/a.md` and an empty key are rejected while `a..b.md` is fine. `\` is rejected too since it's a separator on Windows.
///
/// # Errors
///
/// - [`AppError::InvalidFileName`] if `file_name` isn't a single component, contains `\`, or isn't a `.md` file.
fn validate_key(file_name: &str) -> Result<(), AppError> {
    let path = Path::new(file_name);
    let single = path.file_name() == Some(OsStr::new(file_name)) && !file_name.contains('\\');
    if single && is_log_file(path) {
        Ok(())
    } else {
        Err(AppError::InvalidFileName(file_name.to_owned()))
    }
}

#[cfg(test)]
impl LogStore {
    /// Builds a store from logs already in memory, for tests in other modules.
    pub(crate) fn from_logs(dir: PathBuf, logs: BTreeMap<String, Log>) -> Self {
        Self { dir, logs }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::error::LogError;
    use crate::test_util::fresh_dir;

    /// A store loaded from a fresh dir named after `test`, holding one log written to disk.
    fn store_with(test: &str, file_name: &str, source: &str) -> (LogStore, PathBuf) {
        let dir = fresh_dir(test);
        let path = dir.join(file_name);
        fs::write(&path, source).unwrap();
        (LogStore::load(&dir).unwrap(), path)
    }

    #[test]
    fn load_keys_logs_by_file_name() {
        let dir = fresh_dir("store-load");
        fs::write(dir.join("a.md"), "---\ntitle: A\n---\n").unwrap();
        fs::write(dir.join("broken.md"), "no fence").unwrap();

        let store = LogStore::load(&dir).unwrap();
        let keys: Vec<_> = store.logs().keys().map(String::as_str).collect();
        assert_eq!(keys, ["a.md", "broken.md"]);
        let error = &store.get("broken.md").unwrap().error;
        assert!(matches!(error, Some(LogError::Parse(_))), "{error:?}");
    }

    #[test]
    fn save_writes_and_reparses() {
        let (mut store, path) = store_with("store-save", "save.md", "---\ntitle: Old\n---\n");
        let source = "---\ntitle: New\n---\nbody";

        let log = store
            .save("save.md", source.into(), "---\ntitle: Old\n---\n")
            .unwrap();
        assert_eq!(log.metadata.title, "New");
        assert_eq!(fs::read_to_string(&path).unwrap(), source);
        assert_eq!(store.get("save.md").unwrap().body, "body");
    }

    #[test]
    fn save_with_invalid_frontmatter_still_writes() {
        let (mut store, path) =
            store_with("store-save-invalid", "invalid.md", "---\ntitle: Old\n---\n");

        let log = store
            .save("invalid.md", "no fence".into(), "---\ntitle: Old\n---\n")
            .unwrap();
        assert!(
            matches!(log.error, Some(LogError::Parse(_))),
            "{:?}",
            log.error
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), "no fence");
    }

    #[test]
    fn save_unknown_file_name_is_not_found() {
        let (mut store, _) = store_with("store-save-unknown", "known.md", "---\ntitle: Foo\n---\n");
        let error = store.save("unknown.md", String::new(), "").unwrap_err();
        assert_eq!(error, AppError::NotFound("unknown.md".into()));
    }

    #[test]
    fn reload_picks_up_a_change_on_disk() {
        let (mut store, path) = store_with("reload-change", "a.md", "---\ntitle: Old\n---\n");
        fs::write(&path, "---\ntitle: New\n---\n").unwrap();

        assert_eq!(store.reload("a.md").unwrap(), Reload::Changed);
        assert_eq!(store.get("a.md").unwrap().metadata.title, "New");
    }

    #[test]
    fn reload_without_a_change_is_unchanged() {
        let (mut store, _) = store_with("reload-same", "a.md", "---\ntitle: A\n---\n");
        assert_eq!(store.reload("a.md").unwrap(), Reload::Unchanged);
    }

    #[test]
    fn reload_of_a_deleted_file_removes_it() {
        let (mut store, path) = store_with("reload-delete", "a.md", "---\ntitle: A\n---\n");
        fs::remove_file(&path).unwrap();

        assert_eq!(store.reload("a.md").unwrap(), Reload::Removed);
        assert!(store.get("a.md").is_none());
        assert_eq!(store.reload("a.md").unwrap(), Reload::Unchanged);
    }

    #[test]
    fn reload_of_a_new_file_inserts_it() {
        let (mut store, path) = store_with("reload-new", "a.md", "---\ntitle: A\n---\n");
        fs::write(path.with_file_name("b.md"), "---\ntitle: B\n---\n").unwrap();

        assert_eq!(store.reload("b.md").unwrap(), Reload::Changed);
        assert_eq!(store.get("b.md").unwrap().metadata.title, "B");
    }

    #[test]
    fn reload_of_a_missing_unknown_file_is_unchanged() {
        let (mut store, _) = store_with("reload-missing", "a.md", "---\ntitle: A\n---\n");
        assert_eq!(store.reload("a..b.md").unwrap(), Reload::Unchanged);
        assert!(store.get("a..b.md").is_none());
    }

    // NOTE: unix only since it relies on file permissions
    #[cfg(unix)]
    #[test]
    fn reload_of_an_unreadable_file_keeps_it_with_an_io_error() {
        use std::os::unix::fs::PermissionsExt;
        let (mut store, path) = store_with("reload-unreadable", "a.md", "---\ntitle: A\n---\n");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();

        let reload = store.reload("a.md");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(reload.unwrap(), Reload::Changed);
        let log = store.get("a.md").unwrap();
        assert!(
            matches!(log.error, Some(LogError::Io(_))),
            "{:?}",
            log.error
        );
        assert_eq!(log.metadata.title, "a");
    }

    #[test]
    fn reload_rejects_keys_that_are_not_one_md_file_name() {
        let (mut store, _) = store_with("reload-invalid", "a.md", "---\ntitle: A\n---\n");
        for key in [
            "", ".", "..", "../a.md", "a/b.md", "/a.md", "a\\b.md", "a.txt", "a.md/",
        ] {
            assert_eq!(
                store.reload(key).unwrap_err(),
                AppError::InvalidFileName(key.into()),
                "{key:?}"
            );
        }
    }

    #[test]
    fn save_with_a_stale_expected_is_a_conflict_and_writes_nothing() {
        let (mut store, path) = store_with("save-conflict", "a.md", "---\ntitle: A\n---\n");
        fs::write(&path, "---\ntitle: Edited elsewhere\n---\n").unwrap();

        let error = store
            .save(
                "a.md",
                "---\ntitle: Mine\n---\n".into(),
                "---\ntitle: A\n---\n",
            )
            .unwrap_err();
        assert_eq!(error, AppError::Conflict("a.md".into()));
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "---\ntitle: Edited elsewhere\n---\n"
        );
    }

    #[test]
    fn save_of_a_deleted_file_is_a_conflict_and_does_not_recreate_it() {
        let (mut store, path) = store_with("save-deleted", "a.md", "---\ntitle: A\n---\n");
        fs::remove_file(&path).unwrap();

        let error = store
            .save(
                "a.md",
                "---\ntitle: Mine\n---\n".into(),
                "---\ntitle: A\n---\n",
            )
            .unwrap_err();
        assert_eq!(error, AppError::Conflict("a.md".into()));
        assert!(!path.exists());
    }

    #[test]
    fn save_leaves_no_temp_file_behind() {
        let (mut store, path) = store_with("save-no-tmp", "a.md", "---\ntitle: A\n---\n");
        store
            .save(
                "a.md",
                "---\ntitle: B\n---\n".into(),
                "---\ntitle: A\n---\n",
            )
            .unwrap();

        let names: Vec<_> = fs::read_dir(path.parent().unwrap())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(names, ["a.md"]);
    }

    // NOTE: unix only since it checks the permission mode bits
    #[cfg(unix)]
    #[test]
    fn save_keeps_the_original_permissions() {
        use std::os::unix::fs::PermissionsExt;
        let (mut store, path) = store_with("save-perms", "a.md", "---\ntitle: A\n---\n");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();

        store
            .save(
                "a.md",
                "---\ntitle: B\n---\n".into(),
                "---\ntitle: A\n---\n",
            )
            .unwrap();
        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
    }

    #[test]
    fn write_atomic_replaces_a_leftover_temp_file() {
        let dir = fresh_dir("write-atomic-leftover");
        let path = dir.join("a.md");
        fs::write(&path, "old").unwrap();
        fs::write(dir.join(".a.md.tmp"), "stale leftover from a crash").unwrap();

        write_atomic(&path, "new").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "new");
        assert!(!dir.join(".a.md.tmp").exists());
    }

    #[test]
    fn write_atomic_failure_leaves_the_original_and_no_temp_file() {
        let dir = fresh_dir("write-atomic-fail");
        // NOTE: renaming a file over a non-empty directory fails on every platform
        let path = dir.join("a.md");
        fs::create_dir(&path).unwrap();
        fs::write(path.join("keep"), "").unwrap();

        assert!(write_atomic(&path, "new").is_err());
        assert!(path.join("keep").exists());
        assert!(!dir.join(".a.md.tmp").exists());
    }
}
