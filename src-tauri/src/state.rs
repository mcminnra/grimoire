use std::sync::Mutex;

use crate::collection::LogStore;
use crate::error::AppError;

/// The app's single [`LogStore`], behind a lock.
///
/// It always holds a valid store, never an error. Startup either loads one or panics, and every store change is applied whole or rejected. The mutex is private so [`AppState::with_lock`] is the only way in.
#[derive(Debug)]
pub struct AppState(Mutex<LogStore>);

impl AppState {
    /// Wraps a loaded store.
    pub fn new(store: LogStore) -> Self {
        Self(Mutex::new(store))
    }

    /// Runs `f` with the store locked.
    ///
    /// The lock is released when `f` returns, so callers can't hold it across an emit or other slow work.
    ///
    /// # Errors
    ///
    /// - [`AppError::Internal`] if the lock is poisoned, meaning an earlier command panicked mid-update.
    /// - Propagates errors from `f`.
    pub fn with_lock<T>(
        &self,
        f: impl FnOnce(&mut LogStore) -> Result<T, AppError>,
    ) -> Result<T, AppError> {
        let mut guard = self
            .0
            .lock()
            .map_err(|e| AppError::Internal(e.to_string()))?;
        f(&mut guard)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::path::PathBuf;
    use std::sync::Arc;

    /// An [`AppState`] around an empty store.
    fn empty_state() -> AppState {
        AppState::new(LogStore::from_logs(PathBuf::new(), BTreeMap::new()))
    }

    #[test]
    fn with_lock_runs_on_the_store() {
        let count = empty_state()
            .with_lock(|store| Ok(store.logs().len()))
            .unwrap();
        assert_eq!(count, 0);
    }

    #[test]
    fn with_lock_after_a_panic_is_internal() {
        let state = Arc::new(empty_state());
        let poisoner = Arc::clone(&state);
        let panicked = std::thread::spawn(move || {
            let _ = poisoner.with_lock(|_| -> Result<(), AppError> { panic!("mid-update") });
        })
        .join();
        assert!(panicked.is_err());

        let error = state.with_lock(|_| Ok(())).unwrap_err();
        assert!(matches!(error, AppError::Internal(_)), "{error:?}");
    }
}
