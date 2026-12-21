use std::ffi::{OsStr, OsString};

use gpui_kit::{App, Context, Entity, EventEmitter};
use notify_debouncer_full::notify;

use super::watch::{LogWatcher, start_watcher};
use crate::logs::{Log, LogReadError, LogState, LogStore, LogStoreError, Reload};

// TODO(human): Add Documentation
#[derive(Debug)]
pub enum LogEvent {
    Changed(OsString),
    StoreError(LogStoreError),
    WatchError(notify::Error),
}

// TODO(human): Add Documentation
pub enum OnDisk<'a> {
    Gone,
    Unreadable(&'a LogReadError),
    Source(&'a str),
}

impl<'a> OnDisk<'a> {
    // TODO(human): Add Documentation
    fn from_store(store: &'a LogStore, file_name: &OsStr) -> Self {
        match store.get(file_name).map(|log| &log.state) {
            None => Self::Gone,
            Some(LogState::Unreadable(error)) => Self::Unreadable(error),
            Some(LogState::Valid { source, .. } | LogState::Unparseable { source, .. }) => {
                Self::Source(source)
            }
        }
    }
}

// TODO(human): Add Documentation
pub struct Logs {
    store: LogStore,
    _watcher: LogWatcher,
}

impl EventEmitter<LogEvent> for Logs {}

impl Logs {
    // TODO(human): Add Documentation
    pub fn new(store: LogStore, cx: &mut Context<Self>) -> notify::Result<Self> {
        let watcher = start_watcher(store.dir(), cx)?;
        Ok(Self {
            store,
            _watcher: watcher,
        })
    }

    // TODO(human): Add Documentation
    pub fn iter(&self) -> impl Iterator<Item = &Log> {
        self.store.iter()
    }

    // TODO(human): Add Documentation
    pub fn get(&self, file_name: &OsStr) -> Option<&Log> {
        self.store.get(file_name)
    }

    // TODO(human): Add Documentation
    pub fn len(&self) -> usize {
        self.store.len()
    }

    // TODO(human): Add Documentation
    pub fn is_empty(&self) -> bool {
        self.store.is_empty()
    }

    // TODO(human): Add Documentation
    pub fn read_disk<'a>(
        logs: &Entity<Self>,
        file_name: &OsStr,
        cx: &'a mut App,
    ) -> Result<OnDisk<'a>, LogStoreError> {
        logs.update(cx, |logs, cx| logs.reload(file_name, cx))?;
        Ok(OnDisk::from_store(&logs.read(cx).store, file_name))
    }

    // TODO(human): Add Documentation
    pub(super) fn reload(
        &mut self,
        file_name: &OsStr,
        cx: &mut Context<Self>,
    ) -> Result<(), LogStoreError> {
        let reload = self.store.reload(file_name)?;
        if matches!(reload, Reload::Changed | Reload::Removed) {
            Self::changed(file_name, cx);
        }
        Ok(())
    }

    // TODO(human): Add Documentation
    pub fn save(
        &mut self,
        file_name: &OsStr,
        source: String,
        expected: &str,
        cx: &mut Context<Self>,
    ) -> Result<(), LogStoreError> {
        self.store.save(file_name, source, expected)?;
        Self::changed(file_name, cx);
        Ok(())
    }

    // TODO(human): Add Documentation
    pub fn create(
        &mut self,
        title: &str,
        cx: &mut Context<Self>,
    ) -> Result<OsString, LogStoreError> {
        let file_name = self.store.create(title)?.file_name().to_owned();
        Self::changed(&file_name, cx);
        Ok(file_name)
    }

    // TODO(human): Add Documentation
    fn changed(file_name: &OsStr, cx: &mut Context<Self>) {
        cx.emit(LogEvent::Changed(file_name.to_owned()));
        cx.notify();
    }
}

// TODO(human): Add Documentation
#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    // TODO(human): Add Documentation
    #[test]
    fn disk_read_tracks_source_then_read_failure_then_deletion() {
        let tmp = tempdir().unwrap();
        let path = tmp.path().join("a.md");
        fs::write(&path, "no frontmatter").unwrap();
        let mut store = LogStore::from_dir(tmp.path()).unwrap();

        assert!(matches!(
            OnDisk::from_store(&store, OsStr::new("a.md")),
            OnDisk::Source("no frontmatter")
        ));

        fs::write(&path, b"\xff").unwrap();
        store.reload("a.md").unwrap();
        assert!(store.get("a.md").unwrap().source().is_none());
        assert!(matches!(
            OnDisk::from_store(&store, OsStr::new("a.md")),
            OnDisk::Unreadable(LogReadError::Io { source, .. }) if source.kind() == std::io::ErrorKind::InvalidData
        ));

        fs::remove_file(&path).unwrap();
        store.reload("a.md").unwrap();
        assert!(matches!(
            OnDisk::from_store(&store, OsStr::new("a.md")),
            OnDisk::Gone
        ));
    }
}
