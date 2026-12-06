use gpui_kit::{Context, EventEmitter};

use crate::collection::{LogStore, LogWatcher, Reload};
use crate::error::AppError;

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
