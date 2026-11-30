//! Every event the backend emits to the frontend, mirrored by `EVENTS` in `src/lib/event.ts`.

use tauri::{AppHandle, Emitter};

use crate::error::AppError;

/// An event the backend can emit to the frontend
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppEvent<'a> {
    /// A log changed in the store: edited, created, or removed.
    LogChanged { file_name: &'a str },
    /// Background work that failed, e.g. the watcher couldn't reload a log.
    Error { error: &'a AppError },
}

impl AppEvent<'_> {
    /// Returns the event name the frontend listens on.
    pub fn name(&self) -> &'static str {
        match self {
            Self::LogChanged { .. } => "log-changed",
            Self::Error { .. } => "app-error",
        }
    }

    /// Emits the event and its payload to every window.
    ///
    /// # Errors
    ///
    /// - [`AppError::Internal`] if Tauri fails to emit.
    pub fn emit(&self, app: &AppHandle) -> Result<(), AppError> {
        match self {
            Self::LogChanged { file_name } => app.emit(self.name(), file_name)?,
            Self::Error { error } => app.emit(self.name(), error)?,
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn log_changed_uses_the_frontend_event_name() {
        let event = AppEvent::LogChanged { file_name: "a.md" };
        assert_eq!(event.name(), "log-changed");
    }

    #[test]
    fn error_uses_the_frontend_event_name() {
        let error = AppError::Internal("boom".into());
        assert_eq!(AppEvent::Error { error: &error }.name(), "app-error");
    }
}
