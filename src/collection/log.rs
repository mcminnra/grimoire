//! One game log file: reading it, keying it by file name, and falling back when its frontmatter can't be read.

use std::ffi::OsStr;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::error::LogError;
use super::frontmatter::{parse_metadata, split_frontmatter};
use super::metadata::LogMetadata;

#[derive(Debug, Clone)]
pub struct Log {
    path: PathBuf,
    file_name: String, // NOTE: This is a log's unique key other systems will pin to. e.g. `007-first-light.md`
    /// Full file contents, `None` only when the file couldn't be read.
    pub source: Option<String>,
    /// Parsed frontmatter, or fallback metadata titled after the file stem.
    pub metadata: LogMetadata,
    /// Text after the frontmatter, or the whole file when the frontmatter couldn't be parsed.
    pub body: String,
    pub error: Option<LogError>,
}

impl Log {
    /// Reads and parses the log file at `path`.
    ///
    /// A failed read is recorded on [`Log::error`] instead of returned.
    ///
    /// # Errors
    ///
    /// - [`io::ErrorKind::InvalidData`] if `path` has no file name or it isn't valid UTF-8, see [`Log::file_name`].
    pub fn load(path: PathBuf) -> io::Result<Self> {
        let file_name = Self::key(&path)?;
        Ok(match fs::read_to_string(&path) {
            Ok(source) => Self::from_source(path, file_name, source),
            Err(e) => Self::fallback(
                path,
                file_name,
                None,
                String::new(),
                LogError::Io(e.to_string()),
            ),
        })
    }

    /// Parses `source` as the contents of the log file at `path`.
    ///
    /// # Errors
    ///
    /// - [`io::ErrorKind::InvalidData`] if `path` has no file name or it isn't valid UTF-8, see [`Log::file_name`].
    pub fn parse(path: PathBuf, source: String) -> io::Result<Self> {
        let file_name = Self::key(&path)?;
        Ok(Self::from_source(path, file_name, source))
    }

    /// Returns the full path to the file on disk.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns the log's unique key, the exact UTF-8 file name of [`Log::path`].
    pub fn file_name(&self) -> &str {
        &self.file_name
    }

    /// Returns the file name of `path` as the log's key.
    ///
    /// # Errors
    ///
    /// - [`io::ErrorKind::InvalidData`] if `path` has no file name.
    /// - [`io::ErrorKind::InvalidData`] if the file name isn't valid UTF-8.
    fn key(path: &Path) -> io::Result<String> {
        let invalid = |reason: &str| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{reason}: {}", path.display()),
            )
        };
        let name = path
            .file_name()
            .ok_or_else(|| invalid("log path has no file name"))?;
        name.to_str()
            .map(str::to_owned)
            .ok_or_else(|| invalid("log file name is not valid UTF-8"))
    }

    /// Builds a log whose frontmatter couldn't be used at all, titled after its file stem.
    fn fallback(
        path: PathBuf,
        file_name: String,
        source: Option<String>,
        body: String,
        error: LogError,
    ) -> Self {
        let metadata = LogMetadata::untitled(stem(&file_name));
        Self {
            path,
            file_name,
            source,
            metadata,
            body,
            error: Some(error),
        }
    }

    /// Parses `source` into a log keyed by `file_name`.
    ///
    /// A missing fence or malformed YAML falls back to the file stem as the title and the whole file as the body. Valid YAML keeps every field it can read and the usual body.
    fn from_source(path: PathBuf, file_name: String, source: String) -> Self {
        let parsed = split_frontmatter(&source).and_then(|(frontmatter, body)| {
            let metadata = parse_metadata(&frontmatter, stem(&file_name))?;
            Ok((metadata, body))
        });
        match parsed {
            Ok((metadata, body)) => Self {
                path,
                file_name,
                source: Some(source),
                metadata,
                body,
                error: None,
            },
            Err(error) => {
                let whole = source.clone();
                Self::fallback(path, file_name, Some(source), whole, error)
            }
        }
    }
}

/// Returns `file_name` without its extension, used as the fallback title.
fn stem(file_name: &str) -> &str {
    Path::new(file_name)
        .file_stem()
        .and_then(OsStr::to_str)
        .unwrap_or(file_name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collection::metadata::{Rating, Status};

    /// Parses `frontmatter` between fences with a `body` line after, as `logs/test.md`.
    fn parse(frontmatter: &str) -> Log {
        let source = format!("---\n{frontmatter}---\nbody");
        Log::parse("logs/test.md".into(), source).unwrap()
    }

    /// Returns whether `error` is a [`LogError::Parse`] whose message contains `needle`.
    fn is_parse_error(error: Option<&LogError>, needle: &str) -> bool {
        matches!(error, Some(LogError::Parse(message)) if message.contains(needle))
    }

    /// Parses `frontmatter` and asserts it loaded without an error.
    fn parse_clean(frontmatter: &str) -> Log {
        let log = parse(frontmatter);
        assert!(log.error.is_none(), "{frontmatter:?}: {:?}", log.error);
        log
    }

    #[test]
    fn parses_full_log() {
        let log = parse_clean(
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
        let meta = &log.metadata;

        assert_eq!(log.path, PathBuf::from("logs/test.md"));
        assert_eq!(log.file_name, "test.md");
        assert_eq!(meta.title, "World of Warcraft: Midnight");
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
        assert_eq!(log.body, "body");
    }

    #[test]
    fn nulls_and_unknown_keys_are_fine() {
        let log = parse_clean("title: Foo\ntags: null\ncover: null\nlog:\n  rating: null\n");
        assert_eq!(log.metadata.tags, None);
        assert_eq!(log.metadata.details.rating, None);
    }

    #[test]
    fn valid_logs_keep_exact_scalar_titles() {
        for (yaml, title) in [
            ("1984", "1984"),
            ("1.50", "1.50"),
            ("007", "007"),
            ("true", "true"),
        ] {
            assert_eq!(
                parse_clean(&format!("title: {yaml}\n")).metadata.title,
                title
            );
        }
    }

    #[test]
    fn bad_fields_are_dropped_and_good_ones_kept() {
        let log = parse_clean(
            "title: Foo\nlog:\n  status: beaten\n  rating: 6\n  played_platform: PC\n  hours_played: 12\n",
        );
        let details = &log.metadata.details;
        assert_eq!(log.metadata.title, "Foo");
        assert_eq!(details.status, None);
        assert_eq!(details.rating, None);
        assert_eq!(details.played_platform.as_deref(), Some("PC"));
        assert_eq!(details.hours_played, Some(12.0));
        assert_eq!(log.body, "body");
    }

    #[test]
    fn missing_title_falls_back_to_stem_and_keeps_other_fields() {
        let log = parse_clean("tags: [a]\nlog:\n  rating: 3\n");
        assert_eq!(log.metadata.title, "test");
        assert_eq!(log.metadata.tags.as_deref(), Some(&["a".to_string()][..]));
        assert_eq!(log.metadata.details.rating.map(Rating::get), Some(3));
        assert_eq!(log.body, "body");
    }

    #[test]
    fn empty_frontmatter_falls_back_to_stem() {
        for frontmatter in ["", "# just a comment\n", "\n\n"] {
            let log = parse_clean(frontmatter);
            assert_eq!(log.metadata.title, "test", "{frontmatter:?}");
            assert_eq!(log.body, "body");
        }
    }

    #[test]
    fn bad_title_falls_back_to_stem() {
        assert_eq!(parse_clean("title: [a, b]\n").metadata.title, "test");
    }

    #[test]
    fn non_mapping_block_is_ignored() {
        let log = parse_clean("title: Foo\nlog: 5\nprovider_ids:\n  steam: 1\n");
        assert_eq!(log.metadata.details.rating, None);
        assert_eq!(log.metadata.provider_ids.steam, Some(1));
    }

    #[test]
    fn greedy_tags_keep_scalars_and_drop_the_rest() {
        let log = parse_clean("title: Foo\ntags: [rpg, [nested], 2077]\n");
        assert_eq!(
            log.metadata.tags.as_deref(),
            Some(&["rpg".to_string(), "2077".to_string()][..])
        );
    }

    #[test]
    fn malformed_yaml_falls_back_with_the_whole_file_as_body() {
        let log = parse("title: [unclosed\n");
        let Some(LogError::Parse(message)) = &log.error else {
            panic!("expected parse error, got {:?}", log.error);
        };
        assert!(message.contains("line 2"), "{message}");
        assert_eq!(log.metadata.title, "test");
        assert_eq!(log.body, "---\ntitle: [unclosed\n---\nbody");
    }

    #[test]
    fn non_mapping_frontmatter_is_a_parse_error() {
        let log = parse("- a\n");
        assert!(
            matches!(log.error, Some(LogError::Parse(_))),
            "{:?}",
            log.error
        );
        assert_eq!(log.metadata.title, "test");
        assert_eq!(log.body, "---\n- a\n---\nbody");
    }

    #[test]
    fn missing_fence_falls_back_with_the_whole_file_as_body() {
        let log = Log::parse("logs/a.md".into(), "title: Foo\n".into()).unwrap();
        assert_eq!(log.file_name, "a.md");
        assert!(
            is_parse_error(log.error.as_ref(), "missing frontmatter"),
            "{:?}",
            log.error
        );
        assert_eq!(log.source.as_deref(), Some("title: Foo\n"));
        assert_eq!(log.metadata.title, "a");
        assert_eq!(log.body, "title: Foo\n");
    }

    #[test]
    fn unclosed_fence_falls_back_with_the_whole_file_as_body() {
        let log = Log::parse("logs/a.md".into(), "---\ntitle: Foo\n".into()).unwrap();
        assert!(
            is_parse_error(log.error.as_ref(), "never closed"),
            "{:?}",
            log.error
        );
        assert_eq!(log.metadata.title, "a");
        assert_eq!(log.body, "---\ntitle: Foo\n");
    }

    #[test]
    fn unreadable_file_falls_back_with_an_empty_body() {
        let log = Log::load("/nonexistent/grimoire/a.md".into()).unwrap();
        assert!(
            matches!(log.error, Some(LogError::Io(_))),
            "{:?}",
            log.error
        );
        assert!(log.source.is_none());
        assert_eq!(log.metadata.title, "a");
        assert_eq!(log.body, "");
    }

    #[test]
    fn stem_drops_only_the_extension() {
        assert_eq!(stem("007-first-light.md"), "007-first-light");
        assert_eq!(stem("a.b.md"), "a.b");
        assert_eq!(stem(".hidden.md"), ".hidden");
    }

    #[test]
    fn key_is_exact_file_name() {
        let key = Log::key(Path::new("logs/007-first-light.md")).unwrap();
        assert_eq!(key, "007-first-light.md");
    }

    #[test]
    fn missing_file_name_is_an_error() {
        let error = Log::parse("logs/..".into(), String::new()).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(error.to_string().contains("no file name"), "{error}");
    }

    // NOTE: unix only since Windows paths can't be built from raw bytes
    #[cfg(unix)]
    #[test]
    fn non_utf8_file_name_is_an_error_not_lossy() {
        use std::os::unix::ffi::OsStrExt;
        let path = Path::new("logs").join(OsStr::from_bytes(b"\xff.md"));
        let error = Log::load(path).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(error.to_string().contains("not valid UTF-8"), "{error}");
    }

    // NOTE: unix only since Windows paths can't be built from raw bytes
    #[cfg(unix)]
    #[test]
    fn non_utf8_directory_is_fine() {
        use std::os::unix::ffi::OsStrExt;
        let path = Path::new(OsStr::from_bytes(b"\xff")).join("a.md");
        assert_eq!(Log::key(&path).unwrap(), "a.md");
    }

    #[test]
    #[ignore = "prints error messages for manual inspection"]
    fn print_error_messages() {
        for fm in ["title: [unclosed\n", "title: Foo\n  bad: indent\n", "- a\n"] {
            println!("---- {fm:?}\n{:?}\n", parse(fm).error);
        }
    }
}
