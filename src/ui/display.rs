use gpui_kit::Hsla;

use crate::collection::{Rating, Status};
use crate::theme::{ARCANE_300, GOLD_300, color};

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
