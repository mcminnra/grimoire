use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AnyElement, Context, Entity, FontWeight, InteractiveElement, IntoElement, ParentElement,
    Render, StatefulInteractiveElement, Styled, Subscription, Window, div,
};

use super::display::{rating_value_color, status_color, status_label};
use crate::stats::{average_rating_by_tag, status_counts};
use crate::store::Logs;
use crate::theme::{BONE_300, INK_700, INK_800, color};

// TODO(human): Add Documentation
pub struct StatsPage {
    logs: Entity<Logs>,
    _subscription: Subscription,
}

impl StatsPage {
    // TODO(human): Add Documentation
    pub fn new(logs: Entity<Logs>, cx: &mut Context<Self>) -> Self {
        let subscription = cx.observe(&logs, |_, _, cx| cx.notify());
        Self {
            logs,
            _subscription: subscription,
        }
    }
}

// TODO(human): Add Documentation
fn panel(id: &'static str, title: &'static str) -> gpui_kit::Stateful<gpui_kit::Div> {
    div()
        .id(id)
        .flex_1()
        .max_h_full()
        .overflow_y_scroll()
        .border_1()
        .border_color(color(INK_700))
        .child(
            div()
                .px_2()
                .py_1()
                .font_weight(FontWeight::BOLD)
                .text_color(color(BONE_300))
                .bg(color(INK_800))
                .border_b_1()
                .border_color(color(INK_700))
                .child(title),
        )
}

// TODO(human): Add Documentation
fn row(cells: Vec<AnyElement>) -> impl IntoElement {
    let mut cells = cells.into_iter();
    h_flex()
        .px_2()
        .py_0p5()
        .border_t_1()
        .border_color(color(INK_800))
        .children(cells.next().map(|first| div().flex_1().child(first)))
        .children(cells.map(|cell| h_flex().w_16().justify_end().child(cell)))
}

impl Render for StatsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let store = self.logs.read(cx).store();
        let total = store.logs().len();
        let statuses = status_counts(store.logs().values());
        let tag_ratings = average_rating_by_tag(store.logs().values());

        let status_panel = panel("status-panel", "Status")
            .children(statuses.into_iter().map(|(status, count)| {
                let label = match status {
                    Some(status) => div()
                        .text_color(status_color(status))
                        .child(status_label(status)),
                    None => div().text_color(color(BONE_300)).child("No status"),
                };
                row(vec![label.into_any_element(), count.to_string().into_any_element()])
            }))
            .child(
                div().font_weight(FontWeight::BOLD).child(row(vec![
                    "Total".into_any_element(),
                    total.to_string().into_any_element(),
                ])),
            );

        let tag_panel = panel("tag-panel", "Average rating by tag")
            .when(tag_ratings.is_empty(), |this| {
                this.child(
                    div()
                        .p_2()
                        .text_color(color(BONE_300))
                        .child("No rated logs with tags yet."),
                )
            })
            .when(!tag_ratings.is_empty(), |this| {
                this.child(div().text_color(color(BONE_300)).child(row(vec![
                    "Tag".into_any_element(),
                    "Avg".into_any_element(),
                    "Rated".into_any_element(),
                ])))
            })
            .children(tag_ratings.into_iter().map(|rating| {
                let rounded = rating.average.round() as u8;
                row(vec![
                    rating.tag.into_any_element(),
                    div()
                        .text_color(rating_value_color(rounded))
                        .child(format!("{:.2}", rating.average))
                        .into_any_element(),
                    rating.count.to_string().into_any_element(),
                ])
            }));

        v_flex().size_full().text_xs().child(
            h_flex()
                .items_start()
                .gap_3()
                .size_full()
                .child(status_panel)
                .child(tag_panel),
        )
    }
}
