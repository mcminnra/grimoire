//! Helpers shared by tests across modules.

use std::fs;
use std::path::PathBuf;

/// Returns an empty directory under the OS temp dir, unique to `name` and this test process.
///
/// Anything left from an earlier run with the same `name` and process ID is removed first.
pub fn fresh_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("grimoire-{name}-{}", std::process::id()));
    if dir.exists() {
        fs::remove_dir_all(&dir).unwrap();
    }
    fs::create_dir_all(&dir).unwrap();
    dir
}
