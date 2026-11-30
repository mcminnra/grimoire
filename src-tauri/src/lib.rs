mod parse {
    pub mod error;
    pub mod log;
    pub mod parse;
}
mod error;
mod state;
mod store;
#[cfg(test)]
mod test_util;
mod watch;

use error::AppError;
use parse::log::LogView;
use parse::parse::log_dir;
use state::AppState;
use store::{LogStore, Reload};
use tauri::{AppHandle, Emitter, Manager, State};

/// Event emitted with a log's `file_name` as payload whenever that log changes in state.
const LOG_CHANGED: &str = "log-changed";

/// Returns every log, sorted by file name.
///
/// # Errors
///
/// - [`AppError::LogDirMissing`] if the log directory was missing at startup.
/// - [`AppError::Io`] if the log directory couldn't be loaded at startup.
/// - [`AppError::Internal`] if the store lock is poisoned.
#[tauri::command(async)]
fn get_logs(state: State<'_, AppState>) -> Result<Vec<LogView>, AppError> {
    state.with_lock(|store| Ok(store.logs().values().map(LogView::from).collect()))
}

/// Returns the log keyed by `file_name`, or `None` if there isn't one.
///
/// # Errors
///
/// - [`AppError::LogDirMissing`] if the log directory was missing at startup.
/// - [`AppError::Io`] if the log directory couldn't be loaded at startup.
/// - [`AppError::Internal`] if the store lock is poisoned.
#[tauri::command(async)]
fn get_log(state: State<'_, AppState>, file_name: String) -> Result<Option<LogView>, AppError> {
    state.with_lock(|store| Ok(store.get(&file_name).map(LogView::from)))
}

/// Writes `source` to the log's file, re-parses it, and emits [`LOG_CHANGED`].
///
/// `expected` is the source the editor loaded. The save only goes through if the file on disk still matches it.
///
/// # Errors
///
/// - [`AppError::NotFound`] if no log has that file name.
/// - [`AppError::Conflict`] if the file on disk changed or was deleted since `expected` was loaded. Nothing is written.
/// - [`AppError::LogDirMissing`] if the log directory was missing at startup.
/// - [`AppError::Io`] if the log directory couldn't be loaded at startup or the write fails.
/// - [`AppError::Internal`] if the store lock is poisoned or the emit fails. A failed emit happens after the write, so the file is already saved.
#[tauri::command(async)]
fn save_log(
    app: AppHandle,
    state: State<'_, AppState>,
    file_name: String,
    source: String,
    expected: String,
) -> Result<LogView, AppError> {
    let view =
        state.with_lock(|store| Ok(LogView::from(store.save(&file_name, source, &expected)?)))?;
    app.emit(LOG_CHANGED, &file_name)?;
    Ok(view)
}

/// Re-reads one log from disk, updates the store, and emits [`LOG_CHANGED`] if it changed.
///
/// Returns the log as it is on disk now, or `None` if the file is gone.
///
/// # Errors
///
/// - [`AppError::InvalidFileName`] if `file_name` isn't a single `.md` file name.
/// - [`AppError::LogDirMissing`] if the log directory was missing at startup.
/// - [`AppError::Io`] if the log directory couldn't be loaded at startup.
/// - [`AppError::Internal`] if the store lock is poisoned or the emit fails. A failed emit happens after the store is updated.
#[tauri::command(async)]
fn reload_log(app: AppHandle, file_name: String) -> Result<Option<LogView>, AppError> {
    reload_and_emit(&app, &file_name)
}

/// Reloads one log from disk and emits [`LOG_CHANGED`] if it changed, released from the lock before the emit.
///
/// Shared by [`reload_log`] and the file watcher so both follow the same lock-then-emit rule.
///
/// # Errors
///
/// - Propagates [`AppState::with_lock`] and [`LogStore::reload`] errors.
/// - [`AppError::Internal`] if the emit fails.
fn reload_and_emit(app: &AppHandle, file_name: &str) -> Result<Option<LogView>, AppError> {
    let (view, reload) = app.state::<AppState>().with_lock(|store| {
        let reload = store.reload(file_name)?;
        Ok((store.get(file_name).map(LogView::from), reload))
    })?;
    if reload != Reload::Unchanged {
        app.emit(LOG_CHANGED, file_name)?;
    }
    Ok(view)
}

/// Builds and runs the Tauri application.
///
/// Loads the log directory before the window opens. A failed load doesn't stop startup, every command returns the error instead. Once the app is set up, the log directory is watched for changes, but only if it loaded.
///
/// # Panics
///
/// Panics if the Tauri application fails to start.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let (watch_dir, store) =
        match log_dir().and_then(|dir| LogStore::load(&dir).map(|store| (dir, store))) {
            Ok((dir, store)) => (Some(dir), Ok(store)),
            Err(e) => {
                eprintln!("failed to load game logs: {e}");
                (None, Err(e))
            }
        };

    tauri::Builder::default()
        .manage(AppState::new(store))
        .setup(move |app| {
            if let Some(dir) = watch_dir {
                match watch::watch(app.handle().clone(), &dir) {
                    Ok(watcher) => {
                        app.manage(watcher);
                    }
                    Err(e) => eprintln!("failed to watch {}: {e}", dir.display()),
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_logs, get_log, reload_log, save_log
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
