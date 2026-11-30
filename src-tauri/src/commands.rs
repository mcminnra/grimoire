//! The Tauri commands the frontend calls.

use tauri::{AppHandle, State};

use crate::collection::{LogView, Reload};
use crate::error::AppError;
use crate::event::AppEvent;
use crate::state::AppState;

/// Returns every log
///
/// # Errors
///
/// - [`AppError::Internal`] if the store lock is poisoned.
#[tauri::command(async)]
pub fn get_logs(state: State<'_, AppState>) -> Result<Vec<LogView>, AppError> {
    state.with_lock(|store| Ok(store.logs().values().map(LogView::from).collect()))
}

/// Returns the log keyed by `file_name`, or `None` if there isn't one.
///
/// # Errors
///
/// - [`AppError::Internal`] if the store lock is poisoned.
#[tauri::command(async)]
pub fn get_log(state: State<'_, AppState>, file_name: String) -> Result<Option<LogView>, AppError> {
    state.with_lock(|store| Ok(store.get(&file_name).map(LogView::from)))
}

/// Writes `source` to the log's file, re-parses it, and emits [`AppEvent::LogChanged`].
///
/// `expected` is the source the editor loaded. The save only goes through if `source`'s metadata can be read and the file on disk still matches `expected`.
///
/// # Errors
///
/// - [`AppError::NotFound`] if no log has that file name.
/// - [`AppError::InvalidLog`] if `source` has a missing or unclosed fence, malformed YAML, or YAML that isn't a mapping. Nothing is written.
/// - [`AppError::Conflict`] if the file on disk changed or was deleted since `expected` was loaded. Nothing is written.
/// - [`AppError::LogDirMissing`] if the log directory is gone. Nothing is written.
/// - [`AppError::Io`] if the file can't be read for the check or the write fails.
/// - [`AppError::Internal`] if the store lock is poisoned, the emit fails, or a store invariant breaks. A failed emit happens after the write, so the file is already saved.
#[tauri::command(async)]
pub fn save_log(
    app: AppHandle,
    state: State<'_, AppState>,
    file_name: String,
    source: String,
    expected: String,
) -> Result<LogView, AppError> {
    let view =
        state.with_lock(|store| Ok(LogView::from(store.save(&file_name, source, &expected)?)))?;
    AppEvent::LogChanged {
        file_name: &file_name,
    }
    .emit(&app)?;
    Ok(view)
}

/// Re-reads one log from disk, updates the store, and emits [`AppEvent::LogChanged`] if it changed.
///
/// # Errors
///
/// - [`AppError::InvalidFileName`] if `file_name` isn't a single `.md` file name.
/// - [`AppError::LogDirMissing`] if the log directory is gone. The store is left as it was.
/// - [`AppError::Internal`] if the store lock is poisoned, the emit fails, or a store invariant breaks. A failed emit happens after the store is updated.
#[tauri::command(async)]
pub fn reload_log(
    app: AppHandle,
    state: State<'_, AppState>,
    file_name: String,
) -> Result<Option<LogView>, AppError> {
    let (view, reload) = state.with_lock(|store| {
        let reload = store.reload(&file_name)?;
        Ok((store.get(&file_name).map(LogView::from), reload))
    })?;
    if reload != Reload::Unchanged {
        AppEvent::LogChanged {
            file_name: &file_name,
        }
        .emit(&app)?;
    }
    Ok(view)
}
