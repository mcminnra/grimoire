mod atomic_write;
mod collection;
mod commands;
mod error;
mod event;
mod state;
#[cfg(test)]
mod test_util;

use collection::{LogStore, log_dir};
use state::AppState;
use tauri::Manager;

/// Builds and runs the Tauri application.
///
/// Loads the log store before the window opens, then watches the log directory.
///
/// # Panics
///
/// - Panics if the log directory can't be resolved or loaded
/// - Panics if the log store can't be loaded
/// - Panics if the log directory can't be watched, since the store would drift from disk unnoticed.
/// - Panics if the Tauri application fails to start.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Load log dir
    // TODO: We should handle this via settings eventually and have fallback for poorly created settings. For now, we hard fail on it.
    let log_dir = match log_dir() {
        Ok(dir) => dir,
        Err(e) => {
            panic!("failed to log directory: {e}")
        }
    };

    // Init log store
    let store = match LogStore::load(&log_dir) {
        Ok(store) => store,
        Err(e) => {
            panic!("failed to load log store: {e}")
        }
    };

    // Build tauri
    tauri::Builder::default()
        .manage(AppState::new(store))
        .setup(move |app| {
            // TODO: Recover from a failed watch more gracefully. For now the store would drift from disk unnoticed, so we hard fail on it.
            match collection::watch(app.handle().clone(), &log_dir) {
                Ok(watcher) => {
                    app.manage(watcher);
                }
                Err(e) => {
                    panic!("failed to watch {}: {e}", log_dir.display())
                }
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_logs,
            commands::get_log,
            commands::reload_log,
            commands::save_log,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
