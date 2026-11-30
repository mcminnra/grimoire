use std::sync::Mutex;

use crate::collection::LogStore;
use crate::error::AppError;

/// The store, or the error from loading it at startup.
///
/// A failed load is kept instead of crashing so every command can report it to the frontend. Recovery is restarting the app. The mutex is private so [`AppState::with_lock`] is the only way in.
#[derive(Debug)]
pub struct AppState(Mutex<Result<LogStore, AppError>>);

impl AppState {
    /// Wraps the result of [`LogStore::load`].
    pub fn new(store: Result<LogStore, AppError>) -> Self {
        Self(Mutex::new(store))
    }

    /// Runs `f` with the store locked.
    ///
    /// The lock is released when `f` returns, so callers can't hold it across an emit or other slow work.
    ///
    /// # Errors
    ///
    /// - [`AppError::Internal`] if the lock is poisoned, meaning an earlier command panicked mid-update.
    /// - The error from loading the store at startup, if it failed.
    /// - Propagates errors from `f`.
    pub fn with_lock<T>(
        &self,
        f: impl FnOnce(&mut LogStore) -> Result<T, AppError>,
    ) -> Result<T, AppError> {
        let mut guard = self
            .0
            .lock()
            .map_err(|e| AppError::Internal(e.to_string()))?;
        let store = guard.as_mut().map_err(|e| e.clone())?;
        f(store)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    #[test]
    fn with_lock_runs_on_a_loaded_store() {
        let state = AppState::new(Ok(LogStore::from_logs(PathBuf::new(), BTreeMap::new())));
        let count = state.with_lock(|store| Ok(store.logs().len())).unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn with_lock_returns_the_load_error() {
        let missing = AppError::LogDirMissing("/nowhere".into());
        let state = AppState::new(Err(missing.clone()));
        let error = state.with_lock(|_| Ok(())).unwrap_err();
        assert_eq!(error, missing);
    }
}
