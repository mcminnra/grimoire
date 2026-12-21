use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::{Sizable, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    App, ClickEvent, FontWeight, Hsla, IntoElement, ParentElement, Styled, Window, div, relative,
};

use super::display::{log_title, rating_color, status_color, status_label};
use crate::logs::{Log, LogState};
use crate::theme::{ARCANE_800, BONE_100, BONE_300, color};

// TODO(human): Add Documentation
pub fn render(
    log: &Log,
    on_edit: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let metadata = log.metadata();
    let details = metadata
        .map(|metadata| metadata.details.clone())
        .unwrap_or_default();
    let rows: Vec<(&str, String, Option<Hsla>)> = [
        details.status.map(|status| {
            (
                "Status",
                status_label(status).to_owned(),
                Some(status_color(status)),
            )
        }),
        details.rating.map(|rating| {
            (
                "Rating",
                format!("{} / 5", rating.get()),
                Some(rating_color(rating)),
            )
        }),
        details
            .played_platform
            .clone()
            .map(|platform| ("Platform", platform, None)),
        details
            .started
            .map(|date| ("Started", date.to_string(), None)),
        details
            .finished
            .map(|date| ("Finished", date.to_string(), None)),
        details
            .hours_played
            .map(|hours| ("Hours played", hours.to_string(), None)),
        details
            .achievement_percent
            .map(|percent| ("Achievements", format!("{percent}%"), None)),
        details
            .revisit
            .filter(|revisit| *revisit)
            .map(|_| ("Revisit", "Yes".to_owned(), None)),
    ]
    .into_iter()
    .flatten()
    .collect();
    let text = match &log.state {
        LogState::Valid { content, .. } => content.body.clone(),
        LogState::Unparseable { source, .. } => source.clone(),
        LogState::Unreadable(error) => error.to_string(),
    };
    let tags = metadata
        .and_then(|metadata| metadata.tags.clone())
        .unwrap_or_default();

    v_flex()
        .child(
            h_flex()
                .items_start()
                .justify_between()
                .gap_3()
                .mb_4()
                .child(
                    div()
                        .text_3xl()
                        .font_weight(FontWeight::BOLD)
                        .child(log_title(log)),
                )
                .child(
                    Button::new("edit-log")
                        .ghost()
                        .small()
                        .icon(IconName::Pencil)
                        .tooltip("Edit log")
                        .on_click(on_edit),
                ),
        )
        .when(!rows.is_empty(), |this| {
            this.child(h_flex().flex_wrap().mb_2().children(rows.into_iter().map(
                |(name, value, value_color)| {
                    v_flex()
                        .w_1_2()
                        .gap_0p5()
                        .mb_4()
                        .child(div().text_xs().text_color(color(BONE_300)).child(name))
                        .child(
                            div()
                                .when_some(value_color, |d, c| d.text_color(c))
                                .child(value),
                        )
                },
            )))
        })
        .when(!tags.is_empty(), |this| {
            this.child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .mb_6()
                    .children(tags.into_iter().map(|tag| {
                        div()
                            .px_2()
                            .py_0p5()
                            .text_xs()
                            .bg(color(ARCANE_800))
                            .child(tag)
                    })),
            )
        })
        // TODO: render markdown instead of raw text
        .child(
            div()
                .line_height(relative(1.625))
                .text_color(color(BONE_100))
                .child(text),
        )
}
