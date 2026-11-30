use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use crate::error::AppError;
use crate::parse::log::Log;
use crate::parse::parse::load_logs;

/// Every log in the log directory, keyed by file name.
///
/// The backend's source of truth for the frontend.
#[derive(Debug)]
pub struct LogStore {
    logs: BTreeMap<String, Log>,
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
        Ok(Self { logs })
    }

    /// Returns every log, sorted by file name.
    pub fn logs(&self) -> &BTreeMap<String, Log> {
        &self.logs
    }

    /// Returns the log keyed by `file_name`, or `None` if there isn't one.
    pub fn get(&self, file_name: &str) -> Option<&Log> {
        self.logs.get(file_name)
    }

    /// Writes `source` to the log's file and replaces the log with the re-parsed result.
    ///
    /// Invalid frontmatter still writes, and comes back with [`Log::error`] set.
    ///
    /// # Errors
    ///
    /// - [`AppError::NotFound`] if no log has that file name.
    /// - [`AppError::Io`] if the write fails.
    pub fn save(&mut self, file_name: &str, source: String) -> Result<&Log, AppError> {
        let log = self
            .logs
            .get_mut(file_name)
            .ok_or_else(|| AppError::NotFound(file_name.to_owned()))?;

        // TODO(agent): write to a temp file and rename so a crash mid-write can't truncate the log
        fs::write(log.path(), &source)
            .map_err(|e| AppError::Io(format!("{}: {e}", log.path().display())))?;

        *log = Log::parse(log.path().to_owned(), source)?;
        Ok(log)
    }
}

#[cfg(test)]
impl LogStore {
    /// Builds a store from logs already in memory, for tests in other modules.
    pub(crate) fn from_logs(logs: BTreeMap<String, Log>) -> Self {
        Self { logs }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse::error::LogError;
    use crate::test_util::fresh_dir;
    use std::path::PathBuf;

    /// A store preloaded with one log backed by a fresh file under the OS temp dir.
    fn store_with(file_name: &str, source: &str) -> (LogStore, PathBuf) {
        let dir = std::env::temp_dir().join(format!("grimoire-store-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join(file_name);
        fs::write(&path, source).unwrap();

        let log = Log::parse(path.clone(), source.into()).unwrap();
        let logs = BTreeMap::from([(file_name.to_string(), log)]);
        (LogStore::from_logs(logs), path)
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
        let (mut store, path) = store_with("save.md", "---\ntitle: Old\n---\n");
        let source = "---\ntitle: New\n---\nbody";

        let log = store.save("save.md", source.into()).unwrap();
        assert_eq!(log.metadata.title, "New");
        assert_eq!(fs::read_to_string(&path).unwrap(), source);
        assert_eq!(store.get("save.md").unwrap().body, "body");
    }

    #[test]
    fn save_with_invalid_frontmatter_still_writes() {
        let (mut store, path) = store_with("invalid.md", "---\ntitle: Old\n---\n");

        let log = store.save("invalid.md", "no fence".into()).unwrap();
        assert!(
            matches!(log.error, Some(LogError::Parse(_))),
            "{:?}",
            log.error
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), "no fence");
    }

    #[test]
    fn save_unknown_file_name_is_not_found() {
        let (mut store, _) = store_with("known.md", "---\ntitle: Foo\n---\n");
        let error = store.save("unknown.md", String::new()).unwrap_err();
        assert_eq!(error, AppError::NotFound("unknown.md".into()));
    }
}
