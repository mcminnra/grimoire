use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::{Selectable, Sizable, TitleBar, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AppContext, Context, Entity, FontWeight, IntoElement, ParentElement, Render, SharedString,
    Styled, Subscription, Window, div,
};

use super::games::GamesPage;
use super::stats::StatsPage;
use crate::app::{LogEvent, Logs};
use crate::theme::{BONE_50, EMBER_100, EMBER_800, EMBER_900, INK_900, color};

// TODO(human): Add Documentation
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Games,
    Stats,
}

impl Page {
    const ALL: [Page; 2] = [Page::Games, Page::Stats];

    fn label(self) -> &'static str {
        match self {
            Page::Games => "Games",
            Page::Stats => "Stats",
        }
    }
}

// TODO(human): Add Documentation
pub struct Shell {
    page: Page,
    games: Entity<GamesPage>,
    stats: Entity<StatsPage>,
    error: Option<SharedString>,
    _subscription: Subscription,
}

impl Shell {
    // TODO(human): Add Documentation
    pub fn new(logs: Entity<Logs>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let subscription = cx.subscribe(&logs, |this, _, event, cx| {
            let message = match event {
                LogEvent::Changed(_) => return,
                LogEvent::StoreError(error) => error.to_string(),
                LogEvent::WatchError(error) => format!("log watcher: {error}"),
            };
            this.error = Some(message.into());
            cx.notify();
        });
        Self {
            page: Page::Games,
            games: cx.new(|cx| GamesPage::new(logs.clone(), window, cx)),
            stats: cx.new(|cx| StatsPage::new(logs.clone(), window, cx)),
            error: None,
            _subscription: subscription,
        }
    }

    fn render_title_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        TitleBar::new().child(
            h_flex()
                .gap_4()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .child("Grimoire"),
                )
                .child(h_flex().gap_1().children(Page::ALL.map(|page| {
                    Button::new(SharedString::from(page.label()))
                        .ghost()
                        .xsmall()
                        .label(page.label())
                        .selected(self.page == page)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.page = page;
                            cx.notify();
                        }))
                }))),
        )
    }

    fn render_error(&self, cx: &mut Context<Self>) -> Option<impl IntoElement> {
        let error = self.error.as_ref()?;
        Some(
            h_flex()
                .flex_shrink_0()
                .justify_between()
                .gap_2()
                .px_3()
                .py_1()
                .text_xs()
                .bg(color(EMBER_900))
                .text_color(color(EMBER_100))
                .border_b_1()
                .border_color(color(EMBER_800))
                .child(div().child(error.clone()))
                .child(
                    Button::new("dismiss-error")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Close)
                        .tooltip("Dismiss error")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.error = None;
                            cx.notify();
                        })),
                ),
        )
    }
}

impl Render for Shell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        v_flex()
            .size_full()
            .bg(color(INK_900))
            .text_color(color(BONE_50))
            .child(self.render_title_bar(cx))
            .children(self.render_error(cx))
            .child(div().flex_1().min_h_0().p_3().map(|this| match self.page {
                Page::Games => this.child(self.games.clone()),
                Page::Stats => this.child(self.stats.clone()),
            }))
    }
}
