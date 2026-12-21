// TODO(human): Update stale documentation
//! The in-memory set of logs, kept in step with the log directory.

use std::collections::BTreeMap;
use std::ffi::{OsStr, OsString};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::error::{LogStoreError, LogWriteError};
use super::log::Log;

// TODO(human): Update stale documentation
/// Every log in the log directory, keyed by file name.
///
/// The backend's source of truth for the frontend.
#[derive(Debug)]
pub struct LogStore {
    /// The log directory, used to resolve keys back to paths.
    dir: PathBuf,
    logs: BTreeMap<OsString, Log>,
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
    pub fn from_dir(dir: &Path) -> Result<Self, LogStoreError> {
        let dir_error = |source| LogStoreError::from_io(dir, source);

        let mut store = Self {
            dir: dir.to_owned(),
            logs: BTreeMap::new(),
        };
        for entry in fs::read_dir(dir).map_err(dir_error)? {
            let path = entry.map_err(dir_error)?.path();
            if let Ok(log) = Log::from_path(path) {
                store.logs.insert(log.file_name().to_owned(), log);
            }
        }
        Ok(store)
    }

    // TODO(human): Add Documentation
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    // TODO(human): Update stale documentation
    /// Returns every log, sorted by file name.
    pub fn iter(&self) -> impl Iterator<Item = &Log> {
        self.logs.values()
    }

    // TODO(human): Add Documentation
    pub fn len(&self) -> usize {
        self.logs.len()
    }

    // TODO(human): Add Documentation
    pub fn is_empty(&self) -> bool {
        self.logs.is_empty()
    }

    // TODO(human): Update stale documentation
    /// Returns the log keyed by `file_name`, or `None` if there isn't one.
    pub fn get(&self, file_name: impl AsRef<OsStr>) -> Option<&Log> {
        self.logs.get(file_name.as_ref())
    }

    // TODO(human): Update stale documentation
    /// Checks that the log directory still exists, so a vanished directory is rejected instead of emptying the store one log at a time.
    ///
    /// # Errors
    ///
    /// - [`AppError::LogDirMissing`] if the log directory is gone or isn't a directory.
    fn ensure_dir(&self) -> Result<(), LogStoreError> {
        let metadata =
            fs::metadata(&self.dir).map_err(|source| LogStoreError::from_io(&self.dir, source))?;
        if !metadata.is_dir() {
            return Err(LogStoreError::Io {
                path: self.dir.clone(),
                source: io::ErrorKind::NotADirectory.into(),
            });
        }
        Ok(())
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
    pub fn reload(&mut self, file_name: impl AsRef<OsStr>) -> Result<Reload, LogStoreError> {
        self.ensure_dir()?;
        let file_name = file_name.as_ref();
        let path = self.dir.join(file_name);

        let Ok(log) = Log::from_path(path) else {
            return Ok(match self.logs.remove(file_name) {
                Some(_) => Reload::Removed,
                None => Reload::Unchanged,
            });
        };

        if self.get(file_name).is_some_and(|old| old.same_state(&log)) {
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
        file_name: impl AsRef<OsStr>,
        source: String,
        expected: &str,
    ) -> Result<&Log, LogStoreError> {
        self.ensure_dir()?;
        let file_name = file_name.as_ref();
        let log = self
            .logs
            .get_mut(file_name)
            .ok_or_else(|| LogStoreError::NotFound(file_name.to_owned()))?;
        log.save(source, expected)?;
        Ok(log)
    }

    // TODO(human): Add Documentation
    pub fn create(&mut self, title: &str) -> Result<&Log, LogStoreError> {
        let title = title.trim();
        let slug = slugify(title);
        if slug.is_empty() {
            return Err(LogStoreError::InvalidTitle(title.to_owned()));
        }
        self.ensure_dir()?;
        let file_name = OsString::from(format!("{slug}.md"));
        if self.logs.contains_key(&file_name) {
            return Err(LogStoreError::AlreadyExists(file_name));
        }

        let log = match Log::create(self.dir.join(&file_name), title) {
            Ok(log) => log,
            Err(LogWriteError::Io { source, .. })
                if source.kind() == io::ErrorKind::AlreadyExists =>
            {
                return Err(LogStoreError::AlreadyExists(file_name));
            }
            Err(error) => return Err(error.into()),
        };
        Ok(self.logs.entry(file_name).insert_entry(log).into_mut())
    }
}

/// Returns a file slug from a title
fn slugify(title: &str) -> String {
    let mut slug = String::new();

    for ch in deunicode::deunicode(title).chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
        } else if ch == '\'' {
            continue;
        } else if !slug.is_empty() && !slug.ends_with('-') {
            slug.push('-');
        }
    }
    if slug.ends_with('-') {
        slug.pop();
    }

    slug
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logs::LogState;
    use crate::logs::error::{LogParseError, LogReadError};
    use tempfile::{TempDir, tempdir};

    // TODO(human): Update stale documentation
    /// A store loaded from a fresh dir named after `test`, holding one log written to disk.
    fn store_with(file_name: &str, source: &str) -> (TempDir, LogStore, PathBuf) {
        let tmp = tempdir().unwrap();
        let path = tmp.path().join(file_name);
        fs::write(&path, source).unwrap();
        let store = LogStore::from_dir(tmp.path()).unwrap();
        (tmp, store, path)
    }

    // TODO(human): Add Documentation
    #[test]
    fn from_dir_keys_logs_in_every_state_by_file_name() {
        let tmp = tempdir().unwrap();
        let dir = tmp.path();
        fs::write(dir.join("a.md"), "---\ntitle: A\n---\n").unwrap();
        fs::write(dir.join("broken.md"), "no fence").unwrap();
        fs::write(dir.join("unreadable.md"), b"\xff").unwrap();

        let store = LogStore::from_dir(dir).unwrap();
        let keys: Vec<_> = store.iter().map(Log::file_name).collect();
        assert_eq!(keys, ["a.md", "broken.md", "unreadable.md"]);
        assert_eq!(store.len(), 3);
        assert_eq!(store.get("a.md").unwrap().file_name(), "a.md");
        let state = &store.get("broken.md").unwrap().state;
        assert!(matches!(state, LogState::Unparseable { .. }), "{state:?}");
        let failed: Vec<_> = store
            .iter()
            .filter(|log| log.error().is_some())
            .map(Log::file_name)
            .collect();
        assert_eq!(failed, ["broken.md", "unreadable.md"]);
    }

    // TODO(human): Add Documentation
    #[test]
    fn from_dir_keeps_only_top_level_md_files() {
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

        let store = LogStore::from_dir(dir).unwrap();
        let keys: Vec<_> = store.iter().map(Log::file_name).collect();
        assert_eq!(keys, [".hidden.md", "a.md", "b.md"]);
        assert!(store.iter().all(|log| log.source().is_some()));
    }

    // NOTE: unix only since Windows paths can't be built from raw bytes
    // TODO(human): Add Documentation
    #[cfg(unix)]
    #[test]
    fn from_dir_preserves_non_utf8_file_names() {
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

        let store = LogStore::from_dir(dir).unwrap();
        assert_eq!(store.len(), 2);
        let log = store.get(bad.file_name().unwrap()).unwrap();
        assert_eq!(log.path(), bad);
        assert_eq!(log.source(), Some(""));
    }

    // TODO(human): Add Documentation
    #[test]
    fn from_dir_tracks_an_unreadable_file() {
        let tmp = tempdir().unwrap();
        let dir = tmp.path();
        fs::write(dir.join("a.md"), "---\ntitle: A\n---\n").unwrap();
        fs::write(dir.join("bad.md"), b"\xff").unwrap();

        let store = LogStore::from_dir(dir).unwrap();
        assert!(store.get("a.md").is_some());
        let log = store.get("bad.md").unwrap();
        assert!(matches!(
            log.state,
            LogState::Unreadable(LogReadError::Io { .. })
        ));
        assert!(log.source().is_none());
    }

    // TODO(human): Add Documentation
    #[test]
    fn from_dir_returns_an_empty_store_for_an_empty_directory() {
        let tmp = tempdir().unwrap();
        let dir = tmp.path();
        assert!(LogStore::from_dir(dir).unwrap().is_empty());
    }

    // TODO(human): Add Documentation
    #[test]
    fn from_dir_reports_a_missing_directory() {
        let tmp = tempdir().unwrap();
        let dir = tmp.path().join("nope");
        let error = LogStore::from_dir(&dir).unwrap_err();
        assert!(matches!(error, LogStoreError::DirectoryMissing(path) if path == dir));
    }

    // TODO(human): Add Documentation
    #[test]
    fn from_dir_returns_an_io_error_for_a_file() {
        let tmp = tempdir().unwrap();
        let file = tmp.path().join("file.md");
        fs::write(&file, "").unwrap();
        let error = LogStore::from_dir(&file).unwrap_err();
        assert!(
            matches!(&error, LogStoreError::Io { path, .. } if path == &file),
            "{error:?}"
        );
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
            store.get("save.md").unwrap().content().unwrap().body,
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
                matches!(
                    error,
                    LogStoreError::Write(LogWriteError::InvalidSource(LogParseError(_)))
                ),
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
        assert!(log.content().is_some(), "{:?}", log.state);
        assert_eq!(log.metadata().unwrap().details.rating, None);
        assert_eq!(fs::read_to_string(&path).unwrap(), source);
    }

    #[test]
    fn save_unknown_file_name_is_not_found() {
        let (_tmp, mut store, _) = store_with("known.md", "---\ntitle: Foo\n---\n");
        let error = store.save("unknown.md", String::new(), "").unwrap_err();
        assert!(matches!(error, LogStoreError::NotFound(name) if name == "unknown.md"));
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

    // TODO(human): Add Documentation
    #[test]
    fn reload_reports_state_changes_once_and_recovers_the_same_source() {
        let source = "---\ntitle: A\n---\n";
        let (_tmp, mut store, path) = store_with("a.md", source);
        fs::write(&path, b"\xff").unwrap();
        assert_eq!(store.reload("a.md").unwrap(), Reload::Changed);
        assert_eq!(store.reload("a.md").unwrap(), Reload::Unchanged);
        assert!(store.get("a.md").unwrap().source().is_none());

        fs::write(&path, "missing frontmatter").unwrap();
        assert_eq!(store.reload("a.md").unwrap(), Reload::Changed);
        let log = store.get("a.md").unwrap();
        assert!(matches!(log.state, LogState::Unparseable { .. }));
        assert_eq!(log.source(), Some("missing frontmatter"));
        assert_eq!(store.reload("a.md").unwrap(), Reload::Unchanged);

        fs::write(&path, source).unwrap();
        assert_eq!(store.reload("a.md").unwrap(), Reload::Changed);
        assert!(matches!(
            store.get("a.md").unwrap().state,
            LogState::Valid { .. }
        ));
    }

    // NOTE: unix only since it relies on file permissions
    // TODO(human): Add Documentation
    #[cfg(unix)]
    #[test]
    fn reload_replaces_previous_source_with_read_error_until_recovery() {
        use std::os::unix::fs::PermissionsExt;
        let (_tmp, mut store, path) = store_with("a.md", "---\ntitle: A\n---\n");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o000)).unwrap();

        let reload = store.reload("a.md");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(reload.unwrap(), Reload::Changed);
        let log = store.get("a.md").unwrap();
        assert!(matches!(
            log.state,
            LogState::Unreadable(LogReadError::Io { .. })
        ));
        assert!(log.source().is_none());
        assert!(log.metadata().is_none());

        assert_eq!(store.reload("a.md").unwrap(), Reload::Changed);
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
    fn reload_of_a_deleted_unreadable_file_stops_tracking_it() {
        let tmp = tempdir().unwrap();
        let dir = tmp.path();
        let path = dir.join("bad.md");
        fs::write(&path, b"\xff").unwrap();
        let mut store = LogStore::from_dir(dir).unwrap();
        assert!(matches!(
            store.get("bad.md").unwrap().state,
            LogState::Unreadable(_)
        ));

        fs::remove_file(&path).unwrap();
        assert_eq!(store.reload("bad.md").unwrap(), Reload::Removed);
        assert!(store.get("bad.md").is_none());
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
        assert_eq!(store.len(), 1);
        assert!(store.iter().all(|log| log.source().is_some()));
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
        assert!(
            matches!(error, LogStoreError::Write(LogWriteError::Conflict(name)) if name == "a.md")
        );
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "---\ntitle: Edited elsewhere\n---\n"
        );
    }

    // TODO(human): Add Documentation
    #[test]
    fn save_after_reload_checks_the_editors_original_source() {
        let original = "---\ntitle: A\n---\n";
        let (_tmp, mut store, path) = store_with("a.md", original);
        let external = "---\ntitle: Edited elsewhere\n---\n";
        fs::write(&path, external).unwrap();
        assert_eq!(store.reload("a.md").unwrap(), Reload::Changed);

        let error = store
            .save("a.md", "---\ntitle: Mine\n---\n".into(), original)
            .unwrap_err();

        assert!(
            matches!(error, LogStoreError::Write(LogWriteError::Conflict(name)) if name == "a.md")
        );
        assert_eq!(store.get("a.md").unwrap().source(), Some(external));
        assert_eq!(fs::read_to_string(path).unwrap(), external);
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
        assert!(
            matches!(error, LogStoreError::Write(LogWriteError::Conflict(name)) if name == "a.md")
        );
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

    // TODO(human): Add Documentation
    #[test]
    fn reload_distinguishes_a_replaced_directory_from_a_missing_one() {
        let tmp = tempdir().unwrap();
        let dir = tmp.path().join("games");
        fs::create_dir(&dir).unwrap();
        fs::write(dir.join("a.md"), "original").unwrap();
        let mut store = LogStore::from_dir(&dir).unwrap();
        fs::rename(&dir, tmp.path().join("moved")).unwrap();
        fs::write(&dir, "").unwrap();

        let error = store.reload("a.md").unwrap_err();
        assert!(matches!(error, LogStoreError::Io { path, source }
            if path == dir && source.kind() == io::ErrorKind::NotADirectory));
        assert_eq!(store.get("a.md").unwrap().source(), Some("original"));
    }

    #[test]
    fn reload_with_the_dir_gone_is_rejected_and_keeps_the_store() {
        let (_tmp, mut store, path) = store_with("a.md", "---\ntitle: A\n---\n");
        let dir = path.parent().unwrap().to_owned();
        fs::remove_dir_all(&dir).unwrap();

        let error = store.reload("a.md").unwrap_err();
        assert!(matches!(error, LogStoreError::DirectoryMissing(path) if path == dir));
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
    fn create_trims_the_title_and_indexes_the_log_by_slug() {
        let tmp = tempdir().unwrap();
        let dir = tmp.path();
        let mut store = LogStore::from_dir(dir).unwrap();

        let log = store.create("  Ōkami: \"HD\" Edition ").unwrap();
        assert_eq!(log.file_name(), "okami-hd-edition.md");
        let meta = log.metadata().unwrap();
        assert_eq!(meta.title.as_deref(), Some("Ōkami: \"HD\" Edition"));
        assert!(dir.join("okami-hd-edition.md").is_file());
        assert!(store.get("okami-hd-edition.md").is_some());
    }

    // TODO(human): Add Documentation
    #[test]
    fn create_then_reload_is_unchanged() {
        let tmp = tempdir().unwrap();
        let dir = tmp.path();
        let mut store = LogStore::from_dir(dir).unwrap();
        store.create("Hades").unwrap();
        assert_eq!(store.reload("hades.md").unwrap(), Reload::Unchanged);
    }

    // TODO(human): Add Documentation
    #[test]
    fn create_with_an_existing_slug_is_rejected_and_writes_nothing() {
        let (_tmp, mut store, path) = store_with("hades.md", "---\ntitle: Mine\n---\n");

        let error = store.create("HADES!").unwrap_err();
        assert!(matches!(error, LogStoreError::AlreadyExists(name) if name == "hades.md"));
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
        let mut store = LogStore::from_dir(dir).unwrap();
        fs::write(dir.join("hades.md"), "written elsewhere").unwrap();

        let error = store.create("Hades").unwrap_err();
        assert!(matches!(error, LogStoreError::AlreadyExists(name) if name == "hades.md"));
        assert!(store.is_empty());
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
        let mut store = LogStore::from_dir(dir).unwrap();

        for title in ["", "   ", "?!"] {
            let error = store.create(title).unwrap_err();
            assert!(
                matches!(error, LogStoreError::InvalidTitle(value) if value == title.trim()),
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
        let mut store = LogStore::from_dir(dir).unwrap();
        fs::remove_dir_all(dir).unwrap();

        let error = store.create("Hades").unwrap_err();
        assert!(matches!(error, LogStoreError::DirectoryMissing(path) if path == dir));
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
        assert!(matches!(error, LogStoreError::DirectoryMissing(path) if path == dir));
        assert!(!dir.exists());
    }

    // slugify

    #[test]
    fn slugify_lowercases_and_joins_words_with_dashes() {
        assert_eq!(slugify("Hollow Knight"), "hollow-knight");
        assert_eq!(slugify("007 First Light"), "007-first-light");
    }

    #[test]
    fn slugify_collapses_punctuation_and_trims_dashes() {
        assert_eq!(
            slugify("  World of Warcraft: Midnight!! "),
            "world-of-warcraft-midnight"
        );
        assert_eq!(
            slugify("Half-Life 2 -- Episode One"),
            "half-life-2-episode-one"
        );
    }

    #[test]
    fn slugify_drops_apostrophes() {
        assert_eq!(slugify("Assassin's Creed"), "assassins-creed");
        assert_eq!(slugify("Baldur\u{2019}s Gate 3"), "baldurs-gate-3");
    }

    #[test]
    fn slugify_transliterates_non_ascii() {
        assert_eq!(slugify("Ōkami"), "okami");
        assert_eq!(slugify("Pokémon Café"), "pokemon-cafe");
    }

    #[test]
    fn slugify_of_only_punctuation_is_empty() {
        assert_eq!(slugify(""), "");
        assert_eq!(slugify(" !?- "), "");
    }
}
