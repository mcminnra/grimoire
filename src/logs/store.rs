// TODO(human): Update stale documentation
//! The in-memory set of logs, kept in step with the log directory.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use gpui_kit::{Context, EventEmitter};

use super::dir::{load_logs, validate_key};
use super::log::Log;
use super::watch::LogWatcher;
use crate::atomic_write::write_atomic;
use crate::error::AppError;

// TODO(human): Update stale documentation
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

    /// Checks that the log directory still exists, so a vanished directory is rejected instead of emptying the store one log at a time.
    ///
    /// # Errors
    ///
    /// - [`AppError::LogDirMissing`] if the log directory is gone or isn't a directory.
    fn ensure_dir(&self) -> Result<(), AppError> {
        if self.dir.is_dir() {
            Ok(())
        } else {
            Err(AppError::LogDirMissing(self.dir.clone()))
        }
    }

    /// Re-reads the log keyed by `file_name` from disk and updates the store.
    ///
    /// Works for keys the store has never seen, so a new file is inserted. A file that exists but can't be read stays in the store with an `io` error. Changed means the file's contents differ from the stored log's.
    ///
    /// # Errors
    ///
    /// - [`AppError::InvalidFileName`] if `file_name` isn't a single `.md` file name, see [`validate_key`].
    /// - [`AppError::LogDirMissing`] if the log directory is gone. The store is left as it was.
    /// - [`AppError::Internal`] if the validated key still can't be read back from the path, a broken invariant.
    pub fn reload(&mut self, file_name: &str) -> Result<Reload, AppError> {
        validate_key(file_name)?;
        self.ensure_dir()?;
        let path = self.dir.join(file_name);

        // NOTE: `Log::load` folds read errors into `LogError::Io`, so check for a missing file first
        if !path.is_file() {
            return Ok(match self.logs.remove(file_name) {
                Some(_) => Reload::Removed,
                None => Reload::Unchanged,
            });
        }

        // NOTE: `validate_key` already guarantees a single UTF-8 file name, so a keying failure here is a bug
        let log = Log::load(path).map_err(|e| AppError::Internal(e.to_string()))?;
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
    /// Only writes a source whose metadata can be read, so the app never writes a log it couldn't read back. Bad field values still save, they aren't errors. Only writes if the file on disk still matches `expected`, the source the caller last loaded, so an edit made by another program in the meantime is never overwritten. The write is atomic, see [`write_atomic`].
    ///
    /// # Errors
    ///
    /// - [`AppError::NotFound`] if no log has that file name.
    /// - [`AppError::LogDirMissing`] if the log directory is gone. Nothing is written.
    /// - [`AppError::InvalidLog`] if `source` has a missing or unclosed fence, malformed YAML, or YAML that isn't a mapping. Nothing is written.
    /// - [`AppError::Conflict`] if the file on disk differs from `expected` or is gone. Nothing is written.
    /// - [`AppError::Io`] if the file can't be read for the check or the write fails.
    /// - [`AppError::Internal`] if the log's path can't be keyed again, a broken invariant since the log was keyed when it loaded.
    pub fn save(
        &mut self,
        file_name: &str,
        source: String,
        expected: &str,
    ) -> Result<&Log, AppError> {
        self.ensure_dir()?;
        let log = self
            .logs
            .get_mut(file_name)
            .ok_or_else(|| AppError::NotFound(file_name.to_owned()))?;
        let with_path = |e: io::Error| AppError::Io(format!("{}: {e}", log.path().display()));

        // NOTE: the log was keyed when it loaded, so a keying failure here is a bug, not an IO problem
        let parsed = Log::parse(log.path().to_owned(), source.clone())
            .map_err(|e| AppError::Internal(e.to_string()))?;
        if let Some(error) = parsed.error {
            return Err(AppError::InvalidLog(error));
        }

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
        *log = parsed;
        Ok(log)
    }
}

// TODO(human): Add Documentation
#[derive(Debug, Clone)]
pub enum LogEvent {
    Changed(String),
    Error(AppError),
}

// TODO(human): Add Documentation
pub struct Logs {
    store: LogStore,
    watcher: Option<LogWatcher>,
}

impl EventEmitter<LogEvent> for Logs {}

impl Logs {
    // TODO(human): Add Documentation
    pub fn new(store: LogStore) -> Self {
        Self {
            store,
            watcher: None,
        }
    }

    // TODO(human): Add Documentation
    pub fn store(&self) -> &LogStore {
        &self.store
    }

    // TODO(human): Add Documentation
    pub fn set_watcher(&mut self, watcher: LogWatcher) {
        self.watcher = Some(watcher);
    }

    // TODO(human): Add Documentation
    pub fn reload(&mut self, file_name: &str, cx: &mut Context<Self>) -> Result<Reload, AppError> {
        let reload = self.store.reload(file_name)?;
        if reload != Reload::Unchanged {
            cx.emit(LogEvent::Changed(file_name.to_owned()));
            cx.notify();
        }
        Ok(reload)
    }

    // TODO(human): Add Documentation
    pub fn save(
        &mut self,
        file_name: &str,
        source: String,
        expected: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), AppError> {
        self.store.save(file_name, source, expected)?;
        cx.emit(LogEvent::Changed(file_name.to_owned()));
        cx.notify();
        Ok(())
    }

    // TODO(human): Add Documentation
    pub fn report(&mut self, error: AppError, cx: &mut Context<Self>) {
        eprintln!("{error}");
        cx.emit(LogEvent::Error(error));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logs::error::LogError;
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
    fn save_with_unreadable_metadata_is_rejected_and_writes_nothing() {
        let old = "---\ntitle: Old\n---\n";
        let (mut store, path) = store_with("store-save-invalid", "invalid.md", old);

        for source in [
            "no fence",
            "---\ntitle: Old\n",
            "---\ntitle: [unclosed\n---\n",
            "---\n- a\n---\n",
        ] {
            let error = store.save("invalid.md", source.into(), old).unwrap_err();
            assert!(
                matches!(error, AppError::InvalidLog(LogError::Parse(_))),
                "{source:?}: {error:?}"
            );
            assert_eq!(fs::read_to_string(&path).unwrap(), old, "{source:?}");
            assert_eq!(store.get("invalid.md").unwrap().metadata.title, "Old");
        }
    }

    #[test]
    fn save_with_bad_field_values_still_writes() {
        let old = "---\ntitle: Old\n---\n";
        let (mut store, path) = store_with("store-save-bad-fields", "a.md", old);
        let source = "---\ntitle: New\nlog:\n  rating: 6\n---\n";

        let log = store.save("a.md", source.into(), old).unwrap();
        assert!(log.error.is_none(), "{:?}", log.error);
        assert_eq!(log.metadata.details.rating, None);
        assert_eq!(fs::read_to_string(&path).unwrap(), source);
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
    fn reload_with_the_dir_gone_is_rejected_and_keeps_the_store() {
        let (mut store, path) = store_with("reload-dir-gone", "a.md", "---\ntitle: A\n---\n");
        let dir = path.parent().unwrap().to_owned();
        fs::remove_dir_all(&dir).unwrap();

        assert_eq!(
            store.reload("a.md").unwrap_err(),
            AppError::LogDirMissing(dir)
        );
        assert_eq!(store.get("a.md").unwrap().metadata.title, "A");
    }

    #[test]
    fn save_with_the_dir_gone_is_log_dir_missing_not_a_conflict() {
        let (mut store, path) = store_with("save-dir-gone", "a.md", "---\ntitle: A\n---\n");
        let dir = path.parent().unwrap().to_owned();
        fs::remove_dir_all(&dir).unwrap();

        let error = store
            .save(
                "a.md",
                "---\ntitle: B\n---\n".into(),
                "---\ntitle: A\n---\n",
            )
            .unwrap_err();
        assert_eq!(error, AppError::LogDirMissing(dir.clone()));
        assert!(!dir.exists());
    }
}
