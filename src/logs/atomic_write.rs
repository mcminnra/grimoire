//! Atomic file writes, so readers see a file's old contents or its new ones, never half of each.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;

// TODO(human): Update stale documentation
/// Writes `contents` to `path` through a temp file in the same directory, so readers see the old file or the new one, never half of one.
///
/// The temp file is `.<name>.tmp`, which the log directory's `is_log_file` filter rejects, so the loader and watcher skip it. It's synced to disk, given the original's permissions, then renamed over the original. On failure the temp file is removed and the original is untouched.
///
/// Renaming gives the file a new inode, so hard links break and extended attributes like Finder tags aren't carried over.
///
/// # Errors
///
/// - Propagates any [`io::Error`] from creating, writing, syncing, or renaming the temp file.
pub(super) fn write_atomic(path: &Path, contents: &str) -> io::Result<()> {
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "path has no file name"))?;
    let mut tmp_name = OsString::from(".");
    tmp_name.push(name);
    tmp_name.push(".tmp");
    let tmp = path.with_file_name(tmp_name);

    let result = (|| {
        let mut file = File::create(&tmp)?;
        file.write_all(contents.as_bytes())?;
        // NOTE: `sync_all` uses `F_FULLFSYNC` on macOS, so the bytes reach the disk before the rename
        file.sync_all()?;
        if let Ok(meta) = fs::metadata(path) {
            fs::set_permissions(&tmp, meta.permissions())?;
        }
        fs::rename(&tmp, path)
    })();

    if result.is_err()
        && let Err(e) = fs::remove_file(&tmp)
        && e.kind() != io::ErrorKind::NotFound
    {
        eprintln!("failed to remove temp file {}: {e}", tmp.display());
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    #[test]
    fn write_atomic_replaces_a_leftover_temp_file() {
        let tmp = tempdir().unwrap();
        let dir = tmp.path();
        let path = dir.join("a.md");
        fs::write(&path, "old").unwrap();
        fs::write(dir.join(".a.md.tmp"), "stale leftover from a crash").unwrap();

        write_atomic(&path, "new").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "new");
        assert!(!dir.join(".a.md.tmp").exists());
    }

    #[test]
    fn write_atomic_failure_leaves_the_original_and_no_temp_file() {
        let tmp = tempdir().unwrap();
        let dir = tmp.path();
        // NOTE: renaming a file over a non-empty directory fails on every platform
        let path = dir.join("a.md");
        fs::create_dir(&path).unwrap();
        fs::write(path.join("keep"), "").unwrap();

        assert!(write_atomic(&path, "new").is_err());
        assert!(path.join("keep").exists());
        assert!(!dir.join(".a.md.tmp").exists());
    }
}
