mod atomic_write;
mod collection;
mod commands;
mod error;
mod state;
#[cfg(test)]
mod test_util;

use collection::{LogStore, log_dir};
use state::AppState;
use tauri::Manager;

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
                match collection::watch(app.handle().clone(), &dir) {
                    Ok(watcher) => {
                        app.manage(watcher);
                    }
                    Err(e) => eprintln!("failed to watch {}: {e}", dir.display()),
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
