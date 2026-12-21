//! Game Logs

use std::ffi::OsStr;
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use jiff::civil::Date;
use serde::Deserialize;

use super::atomic_write::write_atomic;
use super::error::{LogParseError, LogReadError, LogWriteError};
use super::frontmatter::{parse_frontmatter, split_frontmatter};

#[derive(Debug)]
pub struct Log {
    path: PathBuf,
    pub state: LogState,
}

#[derive(Debug)]
pub enum LogState {
    Unreadable(LogReadError),
    Unparseable {
        source: String,
        error: LogParseError,
    },
    Valid {
        source: String,
        content: LogContent,
    },
}

impl Log {

    // Read

    /// Reads and parses the log at `path`.
    ///
    /// # Errors
    ///
    /// - [`LogReadError::NotMarkdown`] if the file name lacks a `.md` extension.
    /// - [`LogReadError::NotAFile`] if `path` points to something other than a regular file.
    /// - [`LogReadError::NotFound`] if unable to find file
    /// - [`LogReadError::Io`] if some other `io` error happens during read
    pub fn from_path(path: PathBuf) -> Result<Self, LogReadError> {
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
        {
            return Err(LogReadError::NotMarkdown(path));
        }

        let read = match fs::metadata(&path) {
            Err(error) => Err(error),
            Ok(meta) if !meta.is_file() => return Err(LogReadError::NotAFile(path)),
            Ok(_) => fs::read_to_string(&path),
        };

        match read {
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                Err(LogReadError::NotFound(path))
            }
            Err(error) => {
                let error = LogReadError::Io {
                    path: path.clone(),
                    source: error,
                };
                Ok(Self {
                    path,
                    state: LogState::Unreadable(error),
                })
            }
            Ok(source) => Ok(Self::from_source(path, source)),
        }
    }

    /// Returns a new log with the same path and freshly parsed `source`.
    pub fn with_source(&self, source: String) -> Self {
        Self::from_source(self.path.clone(), source)
    }

    // Write

    /// Creates a new log at `path` with the given `title` and backlog status.
    ///
    /// # Errors
    ///
    /// - [`LogWriteError::Io`] if `path` already exists or the file can't be created, written, or synced.
    pub(super) fn create(path: PathBuf, title: &str) -> Result<Self, LogWriteError> {
        let source = scaffold(title);
        // NOTE: create_new also catches case-insensitive collisions the store can't see, e.g. Okami.md on APFS
        let mut file = fs::File::create_new(&path).map_err(|source| LogWriteError::Io {
            path: path.clone(),
            source,
        })?;
        if let Err(error) = file
            .write_all(source.as_bytes())
            .and_then(|()| file.sync_all())
        {
            if let Err(remove) = fs::remove_file(&path) {
                eprintln!("failed to remove partial log {}: {remove}", path.display());
            }
            return Err(LogWriteError::Io {
                path,
                source: error,
            });
        }

        Ok(Self::from_source(path, source))
    }

    /// Saves `source` and updates the log after checking that the file still matches `expected`.
    ///
    /// # Errors
    ///
    /// - [`LogWriteError::InvalidSource`] if the frontmatter in `source` can't be parsed.
    /// - [`LogWriteError::Conflict`] if the file is missing or its contents differ from `expected`.
    /// - [`LogWriteError::Io`] if the file can't otherwise be read or [`write_atomic`] fails.
    pub fn save(&mut self, source: String, expected: &str) -> Result<(), LogWriteError> {
        let parsed = self.with_source(source.clone());
        if let LogState::Unparseable { error, .. } = parsed.state {
            return Err(LogWriteError::InvalidSource(error));
        }

        let with_path = |source| LogWriteError::Io {
            path: self.path().to_owned(),
            source,
        };

        // NOTE: another program can still write between this check and the rename, accepted since editors ignore advisory locks
        let on_disk = match fs::read_to_string(self.path()) {
            Ok(on_disk) => on_disk,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                return Err(LogWriteError::Conflict(self.file_name().to_owned()));
            }
            Err(e) => return Err(with_path(e)),
        };
        if on_disk != expected {
            return Err(LogWriteError::Conflict(self.file_name().to_owned()));
        }

        write_atomic(self.path(), &source).map_err(with_path)?;
        *self = parsed;
        Ok(())
    }

    // Parse

    /// Parses `source` into a log at `path`
    fn from_source(path: PathBuf, source: String) -> Self {
        let content = split_frontmatter(&source).and_then(|(frontmatter, body)| {
            let metadata = parse_frontmatter(&frontmatter)?;
            Ok(LogContent { metadata, body })
        });
        let state = match content {
            Ok(content) => LogState::Valid { source, content },
            Err(error) => LogState::Unparseable { source, error },
        };
        Self { path, state }
    }

    // Getters

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn file_name(&self) -> &OsStr {
        self.path
            .file_name()
            .expect("a markdown path has a file name")
    }

    pub fn source(&self) -> Option<&str> {
        match &self.state {
            LogState::Unreadable(_) => None,
            LogState::Unparseable { source, .. } | LogState::Valid { source, .. } => Some(source),
        }
    }

    pub fn content(&self) -> Option<&LogContent> {
        match &self.state {
            LogState::Valid { content, .. } => Some(content),
            _ => None,
        }
    }

    pub fn metadata(&self) -> Option<&LogMetadata> {
        self.content().map(|content| &content.metadata)
    }

    // Helpers

    // Checks to see if this log is in the same state as other
    pub(super) fn same_state(&self, other: &Self) -> bool {
        match (&self.state, &other.state) {
            (
                LogState::Unreadable(LogReadError::Io { source: a, .. }),
                LogState::Unreadable(LogReadError::Io { source: b, .. }),
            ) => a.kind() == b.kind() && a.raw_os_error() == b.raw_os_error(),
            _ => self.source() == other.source(),
        }
    }

    // Gets error if it exists
    pub fn error(&self) -> Option<&dyn std::error::Error> {
        match &self.state {
            LogState::Unreadable(error) => Some(error),
            LogState::Unparseable { error, .. } => Some(error),
            LogState::Valid { .. } => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct LogContent {
    /// Parsed frontmatter
    pub metadata: LogMetadata,
    /// Text after the frontmatter
    pub body: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct LogMetadata {
    pub title: Option<String>,
    pub tags: Option<Vec<String>>,
    #[serde(default, rename(deserialize = "log"))]
    pub details: LogDetails,
    // NOTE: unread until provider lookups land
    #[allow(dead_code)]
    #[serde(default)]
    pub provider_ids: ProviderIds,
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct LogDetails {
    pub status: Option<Status>,
    pub rating: Option<Rating>,
    pub played_platform: Option<String>,
    pub started: Option<Date>,
    pub finished: Option<Date>,
    pub achievement_percent: Option<f64>,
    pub hours_played: Option<f64>,
    pub revisit: Option<bool>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub enum Status {
    Backlog,
    Playing,
    Played,
    Abandoned,
    Completed,
    CompletedPlus,
    Mastered,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("unknown status: {0}")]
pub struct InvalidStatus(String);

impl TryFrom<String> for Status {
    type Error = InvalidStatus;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        match value.to_ascii_lowercase().as_str() {
            "backlog" => Ok(Self::Backlog),
            "playing" => Ok(Self::Playing),
            "played" => Ok(Self::Played),
            "abandoned" => Ok(Self::Abandoned),
            "completed" => Ok(Self::Completed),
            "completed+" => Ok(Self::CompletedPlus),
            "mastered" => Ok(Self::Mastered),
            _ => Err(InvalidStatus(value)),
        }
    }
}

impl Status {
    pub const ALL: [Status; 7] = [
        Status::Backlog,
        Status::Playing,
        Status::Played,
        Status::Abandoned,
        Status::Completed,
        Status::CompletedPlus,
        Status::Mastered,
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(try_from = "u8")]
pub struct Rating(u8);

/// A rating outside 1 to 5.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("rating must be 1 to 5, found {0}")]
pub struct InvalidRating(u8);

impl Rating {
    pub const MIN: u8 = 1;
    pub const MAX: u8 = 5;

    /// Returns the rating as a plain number.
    pub fn get(self) -> u8 {
        self.0
    }
}

impl TryFrom<u8> for Rating {
    type Error = InvalidRating;

    /// Accepts only `Rating::MIN..=Rating::MAX`.
    fn try_from(value: u8) -> Result<Self, Self::Error> {
        if (Self::MIN..=Self::MAX).contains(&value) {
            Ok(Self(value))
        } else {
            Err(InvalidRating(value))
        }
    }
}

impl From<Rating> for u8 {
    fn from(rating: Rating) -> Self {
        rating.0
    }
}

// NOTE: unread until provider lookups land
#[allow(dead_code)]
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ProviderIds {
    pub steam: Option<u64>,
    pub igdb: Option<u64>,
}

/// Scaffolds out a new log with given `title`
fn scaffold(title: &str) -> String {
    // NOTE: a JSON string is a valid YAML double-quoted scalar, so this escapes colons and quotes in titles
    let title = serde_json::to_string(title).expect("serializing a str can't fail");
    format!(
        "---
title: {title}
tags:

log:
  status: Backlog
  rating:
  played_platform:
  started:
  finished:
  achievement_percent:
  hours_played:
  revisit:

provider_ids:
  steam:
  igdb:
---
"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::tempdir;

    // Helpers

    /// Creates dummy log with supplied `frontmatter`.
    fn parse(frontmatter: &str) -> Log {
        let source = format!("---\n{frontmatter}---\nbody");
        Log::from_source("logs/test.md".into(), source)
    }

    /// Creates dummy log with supplied `frontmatter` and asserts it loaded without an error.
    fn parse_ok(frontmatter: &str) -> Log {
        let log = parse(frontmatter);
        assert!(
            matches!(log.state, LogState::Valid { .. }),
            "{frontmatter:?}: {:?}",
            log.state
        );
        log
    }

    // Checks to ensure parse error matches `check_message`
    fn is_parse_error(state: &LogState, check_message: &str) -> bool {
        matches!(state, LogState::Unparseable { error: LogParseError(message), .. } if message.contains(check_message))
    }

    // Log loading

    #[test]
    fn log_from_path_reads_and_parses_a_file() {
        let tmp = tempdir().unwrap();
        let path = tmp.path().join("hollow-knight.md");
        let source = "---
title: Hollow Knight
tags: [metroidvania, team-cherry]
log:
  status: completed
  rating: 5
  played_platform: Switch
  started: 2026-01-04
  finished: 2026-02-15
  hours_played: 42.5
---

Hallownest is a sprawling ruin that rewards patience. The Mantis Lords fight alone is worth the price.
";
        fs::write(&path, source).unwrap();

        let log = Log::from_path(path.clone()).unwrap();
        assert_eq!(log.path(), path);
        assert_eq!(log.file_name(), "hollow-knight.md");
        assert_eq!(log.source(), Some(source));

        let meta = log.metadata().unwrap();
        assert_eq!(meta.title.as_deref(), Some("Hollow Knight"));
        assert_eq!(meta.details.status, Some(Status::Completed));
        assert_eq!(meta.details.rating.map(Rating::get), Some(5));
        assert_eq!(meta.details.finished, Some(jiff::civil::date(2026, 2, 15)));
        assert_eq!(
            log.content().unwrap().body,
            "Hallownest is a sprawling ruin that rewards patience. The Mantis Lords fight alone is worth the price.\n"
        );
    }

    #[test]
    fn log_with_source_keeps_the_path_and_reparses() {
        let log = parse("title: Old\n").with_source("---\ntitle: New\n---\n".into());
        assert_eq!(log.path(), Path::new("logs/test.md"));
        assert_eq!(log.file_name(), "test.md");
        assert_eq!(log.metadata().unwrap().title.as_deref(), Some("New"));
    }

    #[test]
    fn log_from_path_reports_the_missing_path() {
        let tmp = tempdir().unwrap();
        let path = tmp.path().join("missing.md");
        let error = Log::from_path(path.clone()).unwrap_err();
        assert!(matches!(error, LogReadError::NotFound(missing) if missing == path));
    }

    #[test]
    fn log_from_path_preserves_the_read_error_for_non_utf8_contents() {
        let tmp = tempdir().unwrap();
        let path = tmp.path().join("a.md");
        fs::write(&path, b"\xff").unwrap();
        let log = Log::from_path(path.clone()).unwrap();
        assert_eq!(log.path(), path);
        assert!(log.source().is_none());
        assert!(log.metadata().is_none());
        assert!(
            matches!(&log.state, LogState::Unreadable(LogReadError::Io { source, .. }) if source.kind() == io::ErrorKind::InvalidData)
        );
    }

    #[test]
    fn log_from_path_of_a_directory_is_not_a_file() {
        let tmp = tempdir().unwrap();
        let path = tmp.path().join("dir.md");
        fs::create_dir(&path).unwrap();
        let error = Log::from_path(path).unwrap_err();
        assert!(matches!(error, LogReadError::NotAFile(_)), "{error:?}");
    }

    #[test]
    fn log_from_path_accepts_markdown_file_names() {
        let tmp = tempdir().unwrap();
        for name in [
            "a.md",
            "A.MD",
            "a.Md",
            "007-first-light.md",
            ".hidden.md",
            "a.sync-conflict-1.md",
        ] {
            let path = tmp.path().join(name);
            fs::write(&path, "---\ntitle: A\n---\n").unwrap();
            let log = Log::from_path(path).unwrap();
            assert_eq!(log.file_name(), name);
        }
    }

    #[test]
    fn log_from_path_rejects_non_markdown_names_before_reading() {
        for name in [
            "a.txt",
            "a.md.tmp",
            ".syncthing.a.md.tmp",
            ".md",
            "md",
            "",
            "logs/..",
        ] {
            let error = Log::from_path(name.into()).unwrap_err();
            assert!(
                matches!(&error, LogReadError::NotMarkdown(path) if path == Path::new(name)),
                "{name}: {error:?}"
            );
        }
    }

    #[cfg(unix)]
    #[test]
    fn log_from_path_preserves_non_utf8_file_names() {
        use std::os::unix::ffi::OsStrExt;
        let tmp = tempdir().unwrap();
        let name = OsStr::from_bytes(b"\xff.md");
        let path = tmp.path().join(name);
        match Log::from_path(path) {
            Ok(log) => assert_eq!(log.file_name(), name),
            Err(LogReadError::NotFound(path)) => assert_eq!(path.file_name(), Some(name)),
            Err(error) => panic!("{error}"),
        }
    }

    #[cfg(unix)]
    #[test]
    fn log_from_path_accepts_non_utf8_directory_names() {
        use std::os::unix::ffi::OsStrExt;
        let tmp = tempdir().unwrap();
        let path = tmp.path().join(OsStr::from_bytes(b"\xff")).join("a.md");
        match Log::from_path(path.clone()) {
            Ok(log) => assert_eq!(log.path(), path),
            Err(LogReadError::NotFound(original)) => assert_eq!(original, path),
            Err(error) => panic!("{error}"),
        }
    }

    #[test]
    fn create_writes_a_backlog_scaffold_at_the_supplied_path() {
        let tmp = tempdir().unwrap();
        let path = tmp.path().join("custom.md");
        let title = "Ōkami: \"HD\" Edition";

        let log = Log::create(path.clone(), title).unwrap();

        assert_eq!(log.path(), path);
        let meta = log.metadata().unwrap();
        assert_eq!(meta.title.as_deref(), Some(title));
        assert_eq!(meta.details.status, Some(Status::Backlog));
        assert_eq!(meta.details.rating, None);
        assert_eq!(meta.tags, None);

        let on_disk = fs::read_to_string(path).unwrap();
        assert_eq!(Some(on_disk.as_str()), log.source());
        assert!(on_disk.contains("\n  status: Backlog\n"), "{on_disk}");
    }

    #[test]
    fn save_repairs_an_unparseable_log() {
        let tmp = tempdir().unwrap();
        let path = tmp.path().join("a.md");
        let original = "no frontmatter";
        fs::write(&path, original).unwrap();
        let mut log = Log::from_path(path.clone()).unwrap();
        assert!(matches!(log.state, LogState::Unparseable { .. }));

        let edited = "---\ntitle: A\n---\nbody";
        log.save(edited.into(), original).unwrap();

        assert_eq!(log.source(), Some(edited));
        assert_eq!(log.content().unwrap().body, "body");
        assert_eq!(fs::read_to_string(path).unwrap(), edited);
    }

    #[test]
    fn save_preserves_the_log_when_the_disk_check_fails() {
        let tmp = tempdir().unwrap();
        let path = tmp.path().join("a.md");
        let original = "---\ntitle: A\n---\n";
        fs::write(&path, original).unwrap();
        let mut log = Log::from_path(path.clone()).unwrap();
        fs::write(&path, b"\xff").unwrap();

        let error = log
            .save("---\ntitle: B\n---\n".into(), original)
            .unwrap_err();

        assert!(matches!(error, LogWriteError::Io { path: failed, source }
            if failed == path && source.kind() == io::ErrorKind::InvalidData));
        assert_eq!(log.source(), Some(original));
        assert_eq!(fs::read(path).unwrap(), b"\xff");
    }

    // Log parsing

    #[test]
    fn log_parse_full() {
        let log = parse_ok(
            r#"title: 'World of Warcraft: Midnight'
tags: [mmo, blizzard]
log:
    status: completed+
    rating: 4
    played_platform: PC
    started: 2026-03-02
    finished: 2026-04-10
    achievement_percent: 42.5
    hours_played: 120
    revisit: true
provider_ids:
    steam: 12345
    igdb: 678
"#,
        );
        let meta = log.metadata().unwrap();

        assert_eq!(log.path, PathBuf::from("logs/test.md"));
        assert_eq!(log.file_name(), "test.md");
        assert_eq!(meta.title.as_deref(), Some("World of Warcraft: Midnight"));
        assert_eq!(
            meta.tags.as_deref(),
            Some(&["mmo".to_string(), "blizzard".to_string()][..])
        );
        assert_eq!(meta.details.status, Some(Status::CompletedPlus));
        assert_eq!(meta.details.rating.map(Rating::get), Some(4));
        assert_eq!(meta.details.started, Some(jiff::civil::date(2026, 3, 2)));
        assert_eq!(meta.details.hours_played, Some(120.0));
        assert_eq!(meta.details.revisit, Some(true));
        assert_eq!(meta.provider_ids.steam, Some(12345));
        assert_eq!(log.content().unwrap().body, "body");
    }

    #[test]
    fn log_parse_nulls_are_fine() {
        let log = parse_ok("title: Foo\ntags: null\ncover: null\nlog:\n  rating: null\n");
        assert_eq!(log.metadata().unwrap().tags, None);
        assert_eq!(log.metadata().unwrap().details.rating, None);
    }

    #[test]
    fn log_parse_missing_keys_are_fine() {
        let log = parse_ok("title: Foo\ntags:\n\nlog:\n  rating: null\n");
        assert_eq!(log.metadata().unwrap().tags, None);
        assert_eq!(log.metadata().unwrap().details.rating, None);
    }

    #[test]
    fn log_parse_valid_titles_keep() {
        for (yaml, title) in [
            ("1984", "1984"),
            ("1.50", "1.50"),
            ("007", "007"),
            ("true", "true"),
        ] {
            assert_eq!(
                parse_ok(&format!("title: {yaml}\n"))
                    .metadata()
                    .unwrap()
                    .title
                    .as_deref(),
                Some(title)
            );
        }
    }

    #[test]
    fn log_parse_bad_fields_are_dropped_and_good_ones_kept() {
        let log = parse_ok(
            "title: Foo\nlog:\n  status: beaten\n  rating: 6\n  played_platform: PC\n  hours_played: 12\n",
        );
        let details = &log.metadata().unwrap().details;
        assert_eq!(log.metadata().unwrap().title.as_deref(), Some("Foo"));
        assert_eq!(details.status, None);
        assert_eq!(details.rating, None);
        assert_eq!(details.played_platform.as_deref(), Some("PC"));
        assert_eq!(details.hours_played, Some(12.0));
        assert_eq!(log.content().unwrap().body, "body");
    }

    #[test]
    fn log_parse_missing_title_is_none_and_keeps_other_fields() {
        let log = parse_ok("tags: [a]\nlog:\n  rating: 3\n");
        assert_eq!(log.metadata().unwrap().title, None);
        assert_eq!(
            log.metadata().unwrap().tags.as_deref(),
            Some(&["a".to_string()][..])
        );
        assert_eq!(
            log.metadata().unwrap().details.rating.map(Rating::get),
            Some(3)
        );
        assert_eq!(log.content().unwrap().body, "body");
    }

    #[test]
    fn log_parse_empty_frontmatter_has_no_title() {
        for frontmatter in ["", "# just a comment\n", "\n\n"] {
            let log = parse_ok(frontmatter);
            assert_eq!(log.metadata().unwrap().title, None, "{frontmatter:?}");
            assert_eq!(log.content().unwrap().body, "body");
        }
    }

    #[test]
    fn log_parse_bad_title_is_none() {
        assert_eq!(parse_ok("title: [a, b]\n").metadata().unwrap().title, None);
    }

    #[test]
    fn log_parse_non_mapping_block_is_ignored() {
        let log = parse_ok("title: Foo\nlog: 5\nprovider_ids:\n  steam: 1\n");
        assert_eq!(log.metadata().unwrap().details.rating, None);
        assert_eq!(log.metadata().unwrap().provider_ids.steam, Some(1));
    }

    #[test]
    fn log_parse_greedy_tags_keep_scalars_and_drop_the_rest() {
        let log = parse_ok("title: Foo\ntags: [rpg, [nested], 2077]\n");
        assert_eq!(
            log.metadata().unwrap().tags.as_deref(),
            Some(&["rpg".to_string(), "2077".to_string()][..])
        );
    }

    #[test]
    fn log_parse_error_malformed_yaml_has_no_body() {
        let log = parse("title: [unclosed\n");
        let LogState::Unparseable {
            error: LogParseError(message),
            ..
        } = &log.state
        else {
            panic!("expected parse error, got {:?}", log.state);
        };
        assert!(message.contains("line 2"), "{message}");
    }

    #[test]
    fn log_parse_error_non_mapping_frontmatter() {
        let log = parse("- a\n");
        assert!(
            matches!(log.state, LogState::Unparseable { .. }),
            "{:?}",
            log.state
        );
    }

    #[test]
    fn log_parse_error_missing_fence_has_no_body() {
        let log = Log::from_source("logs/a.md".into(), "title: Foo\n".into());
        assert!(
            is_parse_error(&log.state, "missing frontmatter"),
            "{:?}",
            log.state
        );
        assert_eq!(log.source(), Some("title: Foo\n"));
    }

    #[test]
    fn log_parse_error_unclosed_fence_has_no_body() {
        let log = Log::from_source("logs/a.md".into(), "---\ntitle: Foo\n".into());
        assert!(
            is_parse_error(&log.state, "never closed"),
            "{:?}",
            log.state
        );
    }

    // LogDetails

    #[test]
    fn log_details_status_parse_ignores_case() {
        for (yaml, status) in [
            ("completed", Status::Completed),
            ("Completed", Status::Completed),
            ("COMPLETED", Status::Completed),
            ("cOmPleTed", Status::Completed),
            ("Completed+", Status::CompletedPlus),
            ("BACKLOG", Status::Backlog),
            ("Playing", Status::Playing),
            ("played", Status::Played),
            ("Abandoned", Status::Abandoned),
            ("MaStErEd", Status::Mastered),
        ] {
            let log = parse_ok(&format!("log:\n  status: {yaml}\n"));
            assert_eq!(
                log.metadata().unwrap().details.status,
                Some(status),
                "{yaml}"
            );
        }
    }

    #[test]
    fn log_details_status_parse_drops_unknown_values() {
        for yaml in ["beaten", "completed++", "complete", "1", "''"] {
            let log = parse_ok(&format!("log:\n  status: {yaml}\n"));
            assert_eq!(log.metadata().unwrap().details.status, None, "{yaml}");
        }
    }

    #[test]
    fn log_details_rating_try_from_accepts_only_min_to_max() {
        for value in [Rating::MIN, 3, Rating::MAX] {
            assert_eq!(Rating::try_from(value).map(Rating::get), Ok(value));
        }
        for value in [Rating::MIN - 1, Rating::MAX + 1, u8::MAX] {
            assert_eq!(Rating::try_from(value), Err(InvalidRating(value)));
        }
    }

    #[test]
    fn log_details_rating_parse_keeps_in_range_integers() {
        for (yaml, rating) in [("1", 1), ("5", 5)] {
            let log = parse_ok(&format!("log:\n  rating: {yaml}\n"));
            assert_eq!(
                log.metadata().unwrap().details.rating.map(Rating::get),
                Some(rating),
                "{yaml}"
            );
        }
    }

    #[test]
    fn log_details_rating_parse_drops_out_of_range_and_decimals() {
        for yaml in ["0", "6", "-1", "256", "4.5", "4.0", "1e0"] {
            let log = parse_ok(&format!("log:\n  rating: {yaml}\n"));
            assert_eq!(log.metadata().unwrap().details.rating, None, "{yaml}");
        }
    }
}
