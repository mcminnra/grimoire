// TODO(human): Update stale documentation
//! Validated frontmatter of a game log, the shape the frontend mirrors in `src/lib/log.ts`.

use jiff::civil::Date;
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct LogMetadata {
    pub title: String,
    pub tags: Option<Vec<String>>,
    #[serde(default, rename(deserialize = "log"))]
    pub details: LogDetails,
    // NOTE: unread until provider lookups land
    #[allow(dead_code)]
    #[serde(default)]
    pub provider_ids: ProviderIds,
}

impl LogMetadata {
    /// Builds metadata with only a title, used when the frontmatter couldn't be parsed.
    pub(super) fn untitled(title: &str) -> Self {
        Self {
            title: title.to_owned(),
            tags: None,
            details: LogDetails::default(),
            provider_ids: ProviderIds::default(),
        }
    }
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
#[serde(rename_all = "lowercase")]
pub enum Status {
    Backlog,
    Playing,
    Played,
    Abandoned,
    Completed,
    #[serde(rename = "completed+")]
    CompletedPlus,
    Mastered,
}

impl Status {
    // TODO(human): Add Documentation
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
