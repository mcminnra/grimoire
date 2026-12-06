use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::{App, Hsla, SharedString, px, rgb};

mod palette;

pub use palette::*;

// TODO(human): Add Documentation
pub fn color(hex: u32) -> Hsla {
    rgb(hex).into()
}

// TODO(human): Add Documentation
pub fn apply(cx: &mut App) {
    Theme::change(ThemeMode::Dark, None, cx);
    // NOTE: Theme::update keeps derived design tokens in sync, global_mut does not
    Theme::update(cx, |theme| {
        theme.radius = px(0.);
        theme.radius_lg = px(0.);
        theme.mono_font_family = SharedString::from(if cfg!(target_os = "macos") {
            "Menlo"
        } else {
            "DejaVu Sans Mono"
        });

        theme.background = color(INK_900);
        theme.foreground = color(BONE_50);
        theme.border = color(INK_700);
        theme.muted = color(INK_800);
        theme.muted_foreground = color(BONE_300);
        theme.accent = color(INK_700);
        theme.accent_foreground = color(BONE_50);
        theme.primary = color(ARCANE_700);
        theme.primary_hover = color(ARCANE_600);
        theme.primary_active = color(ARCANE_800);
        theme.primary_foreground = color(BONE_50);
        theme.secondary = color(INK_800);
        theme.secondary_hover = color(INK_700);
        theme.secondary_active = color(INK_600);
        theme.secondary_foreground = color(BONE_50);
        theme.danger = color(EMBER_700);
        theme.danger_foreground = color(EMBER_100);
        theme.ring = color(ARCANE_300);
        theme.selection = color(ARCANE_800);
        theme.caret = color(BONE_50);
        theme.input = color(INK_700);
        theme.popover = color(INK_800);
        theme.popover_foreground = color(BONE_50);
        theme.colors.list = color(INK_900);
        theme.list_hover = color(INK_700);
        theme.list_active = color(ARCANE_800);
        theme.list_active_border = color(ARCANE_800);
        theme.title_bar = color(INK_800);
        theme.title_bar_border = color(INK_700);
        theme.table = color(INK_900);
        theme.table_head = color(INK_800);
        theme.table_head_foreground = color(BONE_300);
        theme.table_hover = color(INK_800);
        theme.table_active = color(ARCANE_800);
        theme.table_active_border = color(ARCANE_800);
        theme.table_even = color(INK_900);
        theme.table_row_border = color(INK_800);
        theme.scrollbar = color(INK_800);
        theme.scrollbar_thumb = color(INK_600);
        theme.scrollbar_thumb_hover = color(INK_500);
        theme.window_border = color(INK_700);
    });
}
