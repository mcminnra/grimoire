use gpui_kit::Hsla;

use crate::logs::{Log, Rating, Status};
use crate::theme::{ARCANE_300, GOLD_300, color};

// TODO(human): Add Documentation
pub fn log_title(log: &Log) -> String {
    log.metadata()
        .and_then(|metadata| metadata.title.clone())
        .unwrap_or_else(|| log.file_name().display().to_string())
}

// TODO(human): Add Documentation
pub fn status_label(status: Status) -> &'static str {
    match status {
        Status::Backlog => "Backlog",
        Status::Playing => "Playing",
        Status::Played => "Played",
        Status::Abandoned => "Abandoned",
        Status::Completed => "Completed",
        Status::CompletedPlus => "Completed+",
        Status::Mastered => "Mastered",
    }
}

// TODO(human): Add Documentation
pub fn status_color(status: Status) -> Hsla {
    // NOTE: hex values are Panda's default palette, which the Svelte app used for statuses
    color(match status {
        Status::Backlog => 0xA1A1AA,
        Status::Playing => 0x06B6D4,
        Status::Played => 0x3B82F6,
        Status::Abandoned => 0xEF4444,
        Status::Completed => 0x22C55E,
        Status::CompletedPlus => ARCANE_300,
        Status::Mastered => GOLD_300,
    })
}

// TODO(human): Add Documentation
pub fn rating_color(rating: Rating) -> Hsla {
    rating_value_color(rating.get())
}

// TODO(human): Add Documentation
pub fn rating_value_color(value: u8) -> Hsla {
    color(match value {
        0 | 1 => 0xFF0A0A,
        2 => 0xFFA500,
        3 => 0xFFEA00,
        4 => 0x85E62C,
        _ => 0x209C05,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use tempfile::tempdir;

    // TODO(human): Add Documentation
    #[test]
    fn log_title_is_the_file_name_when_there_is_no_title() {
        let tmp = tempdir().unwrap();
        let path = tmp.path().join("a.md");
        for frontmatter in ["", "tags: [a]\n", "title: null\n", "title: [a]\n"] {
            fs::write(&path, format!("---\n{frontmatter}---\n")).unwrap();
            let log = Log::from_path(path.clone()).unwrap();
            assert!(log.content().is_some(), "{frontmatter:?}");
            assert_eq!(log_title(&log), "a.md", "{frontmatter:?}");
        }
    }

    // TODO(human): Add Documentation
    #[test]
    fn log_title_is_the_file_name_when_frontmatter_is_broken() {
        let tmp = tempdir().unwrap();
        let path = tmp.path().join("a.md");
        fs::write(&path, "no fence").unwrap();
        let log = Log::from_path(path).unwrap();
        assert_eq!(log_title(&log), "a.md");
        let log = log.with_source("---\ntitle: A\n---\n".into());
        assert_eq!(log_title(&log), "A");
    }
}
