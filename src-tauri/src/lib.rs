mod parse {
    pub mod error;
    pub mod log;
    pub mod parse;
}
mod error;
mod store;

use error::AppError;
use parse::log::LogView;
use store::AppState;
use tauri::{AppHandle, Emitter, State};

/// Event emitted with a log's `file_name` as payload whenever that log changes in state.
const LOG_CHANGED: &str = "log-changed";

/// Returns every log, sorted by file name.
///
/// The first call loads the log directory.
///
/// # Errors
///
/// - [`AppError::LogDirMissing`] if the log directory doesn't exist.
/// - [`AppError::Io`] if the log directory can't be loaded.
/// - [`AppError::Internal`] if the store lock is poisoned.
#[tauri::command(async)]
fn get_logs(state: State<'_, AppState>) -> Result<Vec<LogView>, AppError> {
    let mut store = store::lock(&state)?;
    let logs = store.logs()?;
    Ok(logs.values().map(LogView::from).collect())
}

/// Returns the log keyed by `file_name`, or `None` if there isn't one.
///
/// # Errors
///
/// - [`AppError::LogDirMissing`] if the log directory doesn't exist.
/// - [`AppError::Io`] if the log directory can't be loaded.
/// - [`AppError::Internal`] if the store lock is poisoned.
#[tauri::command(async)]
fn get_log(state: State<'_, AppState>, file_name: String) -> Result<Option<LogView>, AppError> {
    let mut store = store::lock(&state)?;
    let log = store.get(&file_name)?;
    Ok(log.map(LogView::from))
}

/// Writes `source` to the log's file, re-parses it, and emits [`LOG_CHANGED`].
///
/// # Errors
///
/// - [`AppError::NotFound`] if no log has that file name.
/// - [`AppError::Io`] if the log directory can't be loaded or the write fails.
/// - [`AppError::Internal`] if the store lock is poisoned or the emit fails. A failed emit happens after the write, so the file is already saved.
#[tauri::command(async)]
fn save_log(
    app: AppHandle,
    state: State<'_, AppState>,
    file_name: String,
    source: String,
) -> Result<LogView, AppError> {
    let view = {
        let mut store = store::lock(&state)?;
        let log = store.save(&file_name, source)?;
        LogView::from(log)
    };
    app.emit(LOG_CHANGED, &file_name)?;
    Ok(view)
}

/// Builds and runs the Tauri application.
///
/// # Panics
///
/// Panics if the Tauri application fails to start.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .manage(AppState::default())
        .invoke_handler(tauri::generate_handler![get_logs, get_log, save_log])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
