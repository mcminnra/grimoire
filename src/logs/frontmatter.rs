//! Splits a log file into frontmatter and body, and reads the frontmatter into [`LogMetadata`].

use serde::de::DeserializeOwned;
use serde_json::Value;

use super::error::ParseLogError;
use super::log::{LogDetails, LogMetadata, ProviderIds};

const DELIMITER: &str = "---";

// TODO(human): Update stale documentation
/// Splits `source` on the leading `---` frontmatter fences into owned `(frontmatter, body)`.
///
/// The first line must be `---`. The frontmatter runs until the next line that is exactly `---`. Everything after that line is the body.
///
/// # Errors
///
/// - [`LogError::Parse`] if the opening fence is missing.
/// - [`LogError::Parse`] if the closing fence is missing.
pub(super) fn split_frontmatter(source: &str) -> Result<(String, String), ParseLogError> {
    let source = source.strip_prefix('\u{feff}').unwrap_or(source);
    let mut lines = source.split_inclusive('\n');

    let opening = lines.next().unwrap_or_default();
    if opening.trim_end() != DELIMITER {
        return Err(ParseLogError(
            "missing frontmatter, file must start with `---`".into(),
        ));
    }

    let mut frontmatter = String::new();
    for line in lines.by_ref() {
        if line.trim_end() == DELIMITER {
            let body = lines.collect::<String>().trim_start().to_string();
            return Ok((frontmatter, body));
        }
        frontmatter.push_str(line);
    }

    Err(ParseLogError(
        "frontmatter is never closed with `---`".into(),
    ))
}

// TODO(human): Update stale documentation
/// Deserializes frontmatter YAML into [`LogMetadata`], keeping whatever fields it can.
///
/// A fully valid frontmatter is parsed directly. Otherwise every known field that reads cleanly is kept and the rest are left empty, see [`read_greedy`]. A missing or unreadable `title` falls back to `fallback_title`.
///
/// # Errors
///
/// - [`LogError::Parse`] if the frontmatter is malformed YAML or isn't a mapping.
pub(super) fn parse_frontmatter(frontmatter: &str) -> Result<LogMetadata, ParseLogError> {
    // NOTE: re-adding the `---` fence keeps YAML error line numbers equal to file line numbers
    let yaml = format!("---\n{frontmatter}");
    if let Ok(metadata) = serde_saphyr::from_str::<LogMetadata>(&yaml) {
        return Ok(metadata);
    }

    // NOTE: the typed parse fails on both bad syntax and bad fields, an untyped parse tells them apart
    let value = serde_saphyr::from_str::<Option<Value>>(&yaml)
        .map_err(|e| ParseLogError(e.to_string()))?
        .unwrap_or(Value::Null);
    if !(value.is_object() || value.is_null()) {
        return Err(ParseLogError("frontmatter must be a mapping".into()));
    }
    Ok(read_greedy(&value))
}

/// Reads every known field of `frontmatter` that fits its type, leaving the rest empty.
///
/// Used only when the typed parse failed, so valid logs keep exact YAML typing. String fields here accept numbers and booleans by their JSON spelling, so `title: 1.50` reads as `1.5`.
fn read_greedy(frontmatter: &Value) -> LogMetadata {
    let log = frontmatter.get("log");
    let ids = frontmatter.get("provider_ids");
    LogMetadata {
        title: frontmatter.get("title").and_then(scalar_string),
        tags: frontmatter
            .get("tags")
            .and_then(Value::as_array)
            .map(|tags| tags.iter().filter_map(scalar_string).collect()),
        details: LogDetails {
            status: field(log, "status"),
            rating: field(log, "rating"),
            played_platform: log
                .and_then(|log| log.get("played_platform"))
                .and_then(scalar_string),
            started: field(log, "started"),
            finished: field(log, "finished"),
            achievement_percent: field(log, "achievement_percent"),
            hours_played: field(log, "hours_played"),
            revisit: field(log, "revisit"),
        },
        provider_ids: ProviderIds {
            steam: field(ids, "steam"),
            igdb: field(ids, "igdb"),
        },
    }
}

/// Returns `parent[key]` as `T`, or `None` if either is missing or the value doesn't fit `T`.
fn field<T: DeserializeOwned>(parent: Option<&Value>, key: &str) -> Option<T> {
    serde_json::from_value(parent?.get(key)?.clone()).ok()
}

/// Returns a scalar as a string, or `None` for null, lists, and mappings.
fn scalar_string(value: &Value) -> Option<String> {
    match value {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Bool(b) => Some(b.to_string()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // TODO(human): Update stale documentation
    /// Returns whether `error` is a [`LogError::Parse`] whose message contains `needle`.
    fn is_parse_error(error: Option<&ParseLogError>, needle: &str) -> bool {
        matches!(error, Some(ParseLogError(message)) if message.contains(needle))
    }

    #[test]
    fn splits_frontmatter_and_body() {
        let (frontmatter, body) =
            split_frontmatter("---\ntitle: Foo\n---\n\nReview text\n").unwrap();
        assert_eq!(frontmatter, "title: Foo\n");
        assert_eq!(body, "Review text\n");
    }

    #[test]
    fn handles_crlf() {
        let (frontmatter, body) = split_frontmatter("---\r\ntitle: Foo\r\n---\r\nBody").unwrap();
        assert_eq!(frontmatter, "title: Foo\r\n");
        assert_eq!(body, "Body");
    }

    #[test]
    fn rejects_missing_opening_fence() {
        let error = split_frontmatter("title: Foo\n---\n").unwrap_err();
        assert!(
            is_parse_error(Some(&error), "missing frontmatter"),
            "{error:?}"
        );
    }

    #[test]
    fn rejects_unclosed_frontmatter() {
        let error = split_frontmatter("---\ntitle: Foo\n").unwrap_err();
        assert!(is_parse_error(Some(&error), "never closed"), "{error:?}");
    }
}
