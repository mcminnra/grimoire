// TODO(human): Update stale documentation
//! The in-memory set of logs, kept in step with the log directory.

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use gpui_kit::{Context, EventEmitter};

use super::error::LogLoadError;
use super::log::{Log, slugify};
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
    unreadable: BTreeMap<PathBuf, LogLoadError>,
}

// TODO(human): Update stale documentation
/// What [`LogStore::reload`] found on disk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reload {
    /// The file matches the stored log, or neither exists.
    Unchanged,
    /// The log is new or its contents changed.
    Changed,
    /// The file is gone, so the log was dropped from the store.
    Removed,
    Unreadable,
}

impl LogStore {
    // TODO(human): Update stale documentation
    /// Loads every log from `dir`.
    ///
    /// An empty directory is a store with no logs, not an error.
    ///
    /// # Errors
    ///
    /// - Propagates [`load_logs`] errors.
    pub fn load(dir: &Path) -> Result<Self, AppError> {
        let dir_error = |e: io::Error| match e.kind() {
            io::ErrorKind::NotFound => AppError::LogDirMissing(dir.to_owned()),
            _ => AppError::Io(format!("{}: {e}", dir.display())),
        };

        let mut store = Self {
            dir: dir.to_owned(),
            logs: BTreeMap::new(),
            unreadable: BTreeMap::new(),
        };
        for entry in fs::read_dir(dir).map_err(dir_error)? {
            let path = entry.map_err(dir_error)?.path();
            match Log::load(path.clone()) {
                Ok(log) => {
                    store.logs.insert(log.file_name().to_owned(), log);
                }
                Err(e) if e.is_not_a_log() => {}
                Err(e) => store.track_unreadable(path, e),
            }
        }
        Ok(store)
    }

    /// Returns every log, sorted by file name.
    pub fn logs(&self) -> &BTreeMap<String, Log> {
        &self.logs
    }

    /// Returns the log keyed by `file_name`, or `None` if there isn't one.
    pub fn get(&self, file_name: &str) -> Option<&Log> {
        self.logs.get(file_name)
    }

    // TODO(human): Add Documentation
    pub fn unreadable(&self, file_name: &str) -> Option<&LogLoadError> {
        self.unreadable.get(&self.dir.join(file_name))
    }

    // TODO(human): Add Documentation
    fn track_unreadable(&mut self, path: PathBuf, error: LogLoadError) {
        eprintln!("{error}");
        self.unreadable.insert(path, error);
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

    // TODO(human): Update stale documentation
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
        self.ensure_dir()?;
        let path = self.dir.join(file_name);

        let log = match Log::load(path.clone()) {
            Ok(log) => log,
            Err(e) if e.is_not_a_log() => {
                self.unreadable.remove(&path);
                return Ok(match self.logs.remove(file_name) {
                    Some(_) => Reload::Removed,
                    None => Reload::Unchanged,
                });
            }
            Err(e) => {
                self.track_unreadable(path, e);
                return Ok(Reload::Unreadable);
            }
        };
        self.unreadable.remove(&path);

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

    // TODO(human): Update stale documentation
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

        let parsed = log.with_source(source.clone());
        if let Err(error) = parsed.content {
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

    // TODO(human): Add Documentation
    pub fn create(&mut self, title: &str) -> Result<&Log, AppError> {
        let title = title.trim();
        let slug = slugify(title);
        if slug.is_empty() {
            return Err(AppError::InvalidTitle(title.to_owned()));
        }
        self.ensure_dir()?;
        let file_name = format!("{slug}.md");
        let path = self.dir.join(&file_name);
        if self.logs.contains_key(&file_name) || self.unreadable.contains_key(&path) {
            return Err(AppError::AlreadyExists(file_name));
        }

        let source = scaffold(title);
        // NOTE: create_new also catches case-insensitive collisions the store can't see, e.g. Okami.md on APFS
        let mut file = match OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(file) => file,
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                return Err(AppError::AlreadyExists(file_name));
            }
            Err(e) => return Err(AppError::Io(format!("{}: {e}", path.display()))),
        };
        if let Err(e) = file
            .write_all(source.as_bytes())
            .and_then(|()| file.sync_all())
        {
            if let Err(remove) = fs::remove_file(&path) {
                eprintln!("failed to remove partial log {}: {remove}", path.display());
            }
            return Err(AppError::Io(format!("{}: {e}", path.display())));
        }

        let log = Log::load(path.clone()).map_err(|e| AppError::Io(e.to_string()))?;
        Ok(self.logs.entry(file_name).insert_entry(log).into_mut())
    }
}

// TODO(human): Add Documentation
fn scaffold(title: &str) -> String {
    // NOTE: a JSON string is a valid YAML double-quoted scalar, so this escapes colons and quotes in titles
    let title = serde_json::to_string(title).expect("serializing a str can't fail");
    format!(
        "---
title: {title}
tags:

log:
  status: Backlog
  rating:
  played_platform:
  started:
  finished:
  achievement_percent:
  hours_played:
  revisit:

provider_ids:
  steam:
  igdb:
---
"
    )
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
        if matches!(reload, Reload::Changed | Reload::Removed) {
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
    pub fn create(&mut self, title: &str, cx: &mut Context<Self>) -> Result<String, AppError> {
        let file_name = self.store.create(title)?.file_name().to_owned();
        cx.emit(LogEvent::Changed(file_name.clone()));
        cx.notify();
        Ok(file_name)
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
    use crate::logs::Status;
    use crate::logs::error::LogParseError;
    use tempfile::{TempDir, tempdir};

    // TODO(human): Update stale documentation
    /// A store loaded from a fresh dir named after `test`, holding one log written to disk.
    fn store_with(file_name: &str, source: &str) -> (TempDir, LogStore, PathBuf) {
        let tmp = tempdir().unwrap();
        let path = tmp.path().join(file_name);
        fs::write(&path, source).unwrap();
        let store = LogStore::load(tmp.path()).unwrap();
        (tmp, store, path)
    }

    #[test]
    fn load_keys_logs_by_file_name() {
        let tmp = tempdir().unwrap();
        let dir = tmp.path();
        fs::write(dir.join("a.md"), "---\ntitle: A\n---\n").unwrap();
        fs::write(dir.join("broken.md"), "no fence").unwrap();

        let store = LogStore::load(dir).unwrap();
        let keys: Vec<_> = store.logs().keys().map(String::as_str).collect();
        assert_eq!(keys, ["a.md", "broken.md"]);
        let content = &store.get("broken.md").unwrap().content;
        assert!(matches!(content, Err(LogParseError(_))), "{content:?}");
    }

    // TODO(human): Add Documentation
    #[test]
    fn load_keeps_only_top_level_md_files() {
        let tmp = tempdir().unwrap();
        let dir = tmp.path();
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

        let store = LogStore::load(dir).unwrap();
        let keys: Vec<_> = store.logs().keys().map(String::as_str).collect();
        assert_eq!(keys, [".hidden.md", "a.md", "b.md"]);
        assert!(store.unreadable.is_empty(), "{:?}", store.unreadable);
    }

    // NOTE: unix only since Windows paths can't be built from raw bytes
    // TODO(human): Add Documentation
    #[cfg(unix)]
    #[test]
    fn load_tracks_non_utf8_file_names_as_unreadable() {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;
        let tmp = tempdir().unwrap();
        let dir = tmp.path();
        fs::write(dir.join("a.md"), "---\ntitle: A\n---\n").unwrap();
        let bad = dir.join(OsStr::from_bytes(b"\xff.md"));
        if let Err(e) = fs::write(&bad, "") {
            // NOTE: APFS on macOS rejects non-UTF-8 names, so this case can only happen on Linux
            eprintln!("skipping test, filesystem rejects non-UTF-8 names: {e}");
            return;
        }

        let store = LogStore::load(dir).unwrap();
        let keys: Vec<_> = store.logs().keys().map(String::as_str).collect();
        assert_eq!(keys, ["a.md"]);
        assert!(matches!(
            store.unreadable.get(&bad),
            Some(LogLoadError::NonUtf8Name(_))
        ));
    }

    // TODO(human): Add Documentation
    #[test]
    fn load_tracks_an_unreadable_file() {
        let tmp = tempdir().unwrap();
        let dir = tmp.path();
        fs::write(dir.join("a.md"), "---\ntitle: A\n---\n").unwrap();
        fs::write(dir.join("bad.md"), b"\xff").unwrap();

        let store = LogStore::load(dir).unwrap();
        assert!(store.get("a.md").is_some());
        assert!(store.get("bad.md").is_none());
        assert!(matches!(
            store.unreadable("bad.md"),
            Some(LogLoadError::Io { .. })
        ));
    }

    // TODO(human): Add Documentation
    #[test]
    fn load_from_empty_dir_is_empty() {
        let tmp = tempdir().unwrap();
        let dir = tmp.path();
        assert!(LogStore::load(dir).unwrap().logs().is_empty());
    }

    // TODO(human): Add Documentation
    #[test]
    fn load_from_missing_dir_is_log_dir_missing() {
        let tmp = tempdir().unwrap();
        let dir = tmp.path().join("nope");
        assert_eq!(
            LogStore::load(&dir).unwrap_err(),
            AppError::LogDirMissing(dir)
        );
    }

    // TODO(human): Add Documentation
    #[test]
    fn load_from_a_file_is_io() {
        let tmp = tempdir().unwrap();
        let file = tmp.path().join("file.md");
        fs::write(&file, "").unwrap();
        let error = LogStore::load(&file).unwrap_err();
        assert!(matches!(error, AppError::Io(_)), "{error:?}");
    }

    #[test]
    fn save_writes_and_reparses() {
        let (_tmp, mut store, path) = store_with("save.md", "---\ntitle: Old\n---\n");
        let source = "---\ntitle: New\n---\nbody";

        let log = store
            .save("save.md", source.into(), "---\ntitle: Old\n---\n")
            .unwrap();
        assert_eq!(log.metadata().unwrap().title.as_deref(), Some("New"));
        assert_eq!(fs::read_to_string(&path).unwrap(), source);
        assert_eq!(
            store.get("save.md").unwrap().content.as_ref().unwrap().body,
            "body"
        );
    }

    #[test]
    fn save_with_unreadable_metadata_is_rejected_and_writes_nothing() {
        let old = "---\ntitle: Old\n---\n";
        let (_tmp, mut store, path) = store_with("invalid.md", old);

        for source in [
            "no fence",
            "---\ntitle: Old\n",
            "---\ntitle: [unclosed\n---\n",
            "---\n- a\n---\n",
        ] {
            let error = store.save("invalid.md", source.into(), old).unwrap_err();
            assert!(
                matches!(error, AppError::InvalidLog(LogParseError(_))),
                "{source:?}: {error:?}"
            );
            assert_eq!(fs::read_to_string(&path).unwrap(), old, "{source:?}");
            assert_eq!(
                store
                    .get("invalid.md")
                    .unwrap()
                    .metadata()
                    .unwrap()
                    .title
                    .as_deref(),
                Some("Old")
            );
        }
    }

    #[test]
    fn save_with_bad_field_values_still_writes() {
        let old = "---\ntitle: Old\n---\n";
        let (_tmp, mut store, path) = store_with("a.md", old);
        let source = "---\ntitle: New\nlog:\n  rating: 6\n---\n";

        let log = store.save("a.md", source.into(), old).unwrap();
        assert!(log.content.is_ok(), "{:?}", log.content);
        assert_eq!(log.metadata().unwrap().details.rating, None);
        assert_eq!(fs::read_to_string(&path).unwrap(), source);
    }

    #[test]
    fn save_unknown_file_name_is_not_found() {
        let (_tmp, mut store, _) = store_with("known.md", "---\ntitle: Foo\n---\n");
        let error = store.save("unknown.md", String::new(), "").unwrap_err();
        assert_eq!(error, AppError::NotFound("unknown.md".into()));
    }

    #[test]
    fn reload_picks_up_a_change_on_disk() {
        let (_tmp, mut store, path) = store_with("a.md", "---\ntitle: Old\n---\n");
        fs::write(&path, "---\ntitle: New\n---\n").unwrap();

        assert_eq!(store.reload("a.md").unwrap(), Reload::Changed);
        assert_eq!(
            store
                .get("a.md")
                .unwrap()
                .metadata()
                .unwrap()
                .title
                .as_deref(),
            Some("New")
        );
    }

    #[test]
    fn reload_without_a_change_is_unchanged() {
        let (_tmp, mut store, _) = store_with("a.md", "---\ntitle: A\n---\n");
        assert_eq!(store.reload("a.md").unwrap(), Reload::Unchanged);
    }

    #[test]
    fn reload_of_a_deleted_file_removes_it() {
        let (_tmp, mut store, path) = store_with("a.md", "---\ntitle: A\n---\n");
        fs::remove_file(&path).unwrap();

        assert_eq!(store.reload("a.md").unwrap(), Reload::Removed);
        assert!(store.get("a.md").is_none());
        assert_eq!(store.reload("a.md").unwrap(), Reload::Unchanged);
    }

    #[test]
    fn reload_of_a_new_file_inserts_it() {
        let (_tmp, mut store, path) = store_with("a.md", "---\ntitle: A\n---\n");
        fs::write(path.with_file_name("b.md"), "---\ntitle: B\n---\n").unwrap();

        assert_eq!(store.reload("b.md").unwrap(), Reload::Changed);
        assert_eq!(
            store
                .get("b.md")
                .unwrap()
                .metadata()
                .unwrap()
                .title
                .as_deref(),
            Some("B")
        );
    }

    #[test]
    fn reload_of_a_missing_unknown_file_is_unchanged() {
        let (_tmp, mut store, _) = store_with("a.md", "---\ntitle: A\n---\n");
        assert_eq!(store.reload("a..b.md").unwrap(), Reload::Unchanged);
        assert!(store.get("a..b.md").is_none());
    }

    // NOTE: unix only since it relies on file permissions
    // TODO(human): Add Documentation
    #[cfg(unix)]
    #[test]
    fn reload_of_an_unreadable_file_keeps_the_old_log_and_tracks_it() {
        use std::os::unix::fs::PermissionsExt;
        let (_tmp, mut store, path) = store_with("a.md", "---\ntitle: A\n---\n");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();

        let reload = store.reload("a.md");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(reload.unwrap(), Reload::Unreadable);
        assert_eq!(
            store
                .get("a.md")
                .unwrap()
                .metadata()
                .unwrap()
                .title
                .as_deref(),
            Some("A")
        );
        assert!(matches!(
            store.unreadable("a.md"),
            Some(LogLoadError::Io { .. })
        ));

        assert_eq!(store.reload("a.md").unwrap(), Reload::Unchanged);
        assert!(store.unreadable("a.md").is_none());
    }

    // TODO(human): Add Documentation
    #[test]
    fn reload_of_a_deleted_unreadable_file_stops_tracking_it() {
        let tmp = tempdir().unwrap();
        let dir = tmp.path();
        let path = dir.join("bad.md");
        fs::write(&path, b"\xff").unwrap();
        let mut store = LogStore::load(dir).unwrap();
        assert!(store.unreadable("bad.md").is_some());

        fs::remove_file(&path).unwrap();
        assert_eq!(store.reload("bad.md").unwrap(), Reload::Unchanged);
        assert!(store.unreadable("bad.md").is_none());
    }

    // TODO(human): Add Documentation
    #[test]
    fn reload_ignores_files_that_are_not_logs() {
        let (_tmp, mut store, path) = store_with("a.md", "---\ntitle: A\n---\n");
        fs::write(path.with_file_name("notes.txt"), "").unwrap();
        fs::create_dir(path.with_file_name("dir.md")).unwrap();

        for name in ["notes.txt", "dir.md", ".a.md.tmp"] {
            assert_eq!(store.reload(name).unwrap(), Reload::Unchanged, "{name}");
        }
        assert_eq!(store.logs().len(), 1);
        assert!(store.unreadable.is_empty(), "{:?}", store.unreadable);
    }

    #[test]
    fn save_with_a_stale_expected_is_a_conflict_and_writes_nothing() {
        let (_tmp, mut store, path) = store_with("a.md", "---\ntitle: A\n---\n");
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
        let (_tmp, mut store, path) = store_with("a.md", "---\ntitle: A\n---\n");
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
        let (_tmp, mut store, path) = store_with("a.md", "---\ntitle: A\n---\n");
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
        let (_tmp, mut store, path) = store_with("a.md", "---\ntitle: A\n---\n");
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
        let (_tmp, mut store, path) = store_with("a.md", "---\ntitle: A\n---\n");
        let dir = path.parent().unwrap().to_owned();
        fs::remove_dir_all(&dir).unwrap();

        assert_eq!(
            store.reload("a.md").unwrap_err(),
            AppError::LogDirMissing(dir)
        );
        assert_eq!(
            store
                .get("a.md")
                .unwrap()
                .metadata()
                .unwrap()
                .title
                .as_deref(),
            Some("A")
        );
    }

    // TODO(human): Add Documentation
    #[test]
    fn create_writes_a_backlog_scaffold_named_after_the_title() {
        let tmp = tempdir().unwrap();
        let dir = tmp.path();
        let mut store = LogStore::load(dir).unwrap();

        let log = store.create("  Ōkami: \"HD\" Edition ").unwrap();
        assert_eq!(log.file_name(), "okami-hd-edition.md");
        let meta = log.metadata().unwrap();
        assert_eq!(meta.title.as_deref(), Some("Ōkami: \"HD\" Edition"));
        assert_eq!(meta.details.status, Some(Status::Backlog));
        assert_eq!(meta.details.rating, None);
        assert_eq!(meta.tags, None);

        let on_disk = fs::read_to_string(dir.join("okami-hd-edition.md")).unwrap();
        assert_eq!(on_disk, log.source);
        assert!(on_disk.contains("\n  status: Backlog\n"), "{on_disk}");
        assert!(store.get("okami-hd-edition.md").is_some());
    }

    // TODO(human): Add Documentation
    #[test]
    fn create_then_reload_is_unchanged() {
        let tmp = tempdir().unwrap();
        let dir = tmp.path();
        let mut store = LogStore::load(dir).unwrap();
        store.create("Hades").unwrap();
        assert_eq!(store.reload("hades.md").unwrap(), Reload::Unchanged);
    }

    // TODO(human): Add Documentation
    #[test]
    fn create_with_an_existing_slug_is_rejected_and_writes_nothing() {
        let (_tmp, mut store, path) = store_with("hades.md", "---\ntitle: Mine\n---\n");

        let error = store.create("HADES!").unwrap_err();
        assert_eq!(error, AppError::AlreadyExists("hades.md".into()));
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "---\ntitle: Mine\n---\n"
        );
    }

    // TODO(human): Add Documentation
    #[test]
    fn create_over_a_file_the_store_does_not_know_is_rejected() {
        let tmp = tempdir().unwrap();
        let dir = tmp.path();
        let mut store = LogStore::load(dir).unwrap();
        fs::write(dir.join("hades.md"), "written elsewhere").unwrap();

        let error = store.create("Hades").unwrap_err();
        assert_eq!(error, AppError::AlreadyExists("hades.md".into()));
        assert_eq!(
            fs::read_to_string(dir.join("hades.md")).unwrap(),
            "written elsewhere"
        );
    }

    // TODO(human): Add Documentation
    #[test]
    fn create_with_an_unsluggable_title_is_invalid() {
        let tmp = tempdir().unwrap();
        let dir = tmp.path();
        let mut store = LogStore::load(dir).unwrap();

        for title in ["", "   ", "?!"] {
            let error = store.create(title).unwrap_err();
            assert_eq!(
                error,
                AppError::InvalidTitle(title.trim().into()),
                "{title:?}"
            );
        }
        assert_eq!(fs::read_dir(dir).unwrap().count(), 0);
    }

    // TODO(human): Add Documentation
    #[test]
    fn create_with_the_dir_gone_is_log_dir_missing() {
        let tmp = tempdir().unwrap();
        let dir = tmp.path();
        let mut store = LogStore::load(dir).unwrap();
        fs::remove_dir_all(dir).unwrap();

        assert_eq!(
            store.create("Hades").unwrap_err(),
            AppError::LogDirMissing(dir.to_path_buf())
        );
        assert!(!dir.exists());
    }

    #[test]
    fn save_with_the_dir_gone_is_log_dir_missing_not_a_conflict() {
        let (_tmp, mut store, path) = store_with("a.md", "---\ntitle: A\n---\n");
        let dir = path.parent().unwrap().to_owned();
        fs::remove_dir_all(&dir).unwrap();

        let error = store
            .save(
                "a.md",
                "---\ntitle: B\n---\n".into(),
                "---\ntitle: A\n---\n",
            )
            .unwrap_err();
        assert_eq!(error, AppError::LogDirMissing(dir.to_path_buf()));
        assert!(!dir.exists());
    }
}
