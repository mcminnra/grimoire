use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::input::{Textarea, TextareaState};
use gpui_kit::component::{ActiveTheme, Disableable, Sizable, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AppContext, Context, Entity, EventEmitter, InteractiveElement, IntoElement, ParentElement,
    Render, Styled, Subscription, Window, actions, div,
};

use crate::error::AppError;
use crate::logs::{LogEvent, Logs};
use crate::theme::{BONE_300, EMBER_100, EMBER_900, color};

actions!(grimoire, [Save]);

// TODO(human): Add Documentation
pub enum LogEditEvent {
    Close,
}

// TODO(human): Add Documentation
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Ready,
    Unreadable,
    Gone,
    Failed,
}

// TODO(human): Add Documentation
enum OnDisk {
    Gone,
    Unreadable(String),
    Source(String),
}

// TODO(human): Add Documentation
pub struct LogEdit {
    logs: Entity<Logs>,
    file_name: String,
    phase: Phase,
    loaded: String,
    textarea: Entity<TextareaState>,
    message: Option<String>,
    stale: bool,
    _subscription: Subscription,
}

impl EventEmitter<LogEditEvent> for LogEdit {}

impl LogEdit {
    // TODO(human): Add Documentation
    pub fn new(
        logs: Entity<Logs>,
        file_name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let textarea = cx.new(|cx| TextareaState::new(window, cx));
        let subscription = cx.subscribe_in(&logs, window, |this, _, event, window, cx| {
            if let LogEvent::Changed(changed) = event
                && *changed == this.file_name
            {
                this.on_disk_change(window, cx);
            }
        });
        let mut this = Self {
            logs,
            file_name,
            phase: Phase::Failed,
            loaded: String::new(),
            textarea,
            message: None,
            stale: false,
            _subscription: subscription,
        };
        this.load(window, cx);
        this
    }

    fn dirty(&self, cx: &Context<Self>) -> bool {
        self.textarea.read(cx).value().as_ref() != self.loaded
    }

    // TODO(human): Add Documentation
    fn read_disk(&mut self, cx: &mut Context<Self>) -> Result<OnDisk, AppError> {
        let file_name = self.file_name.clone();
        self.logs
            .update(cx, |logs, cx| logs.reload(&file_name, cx))?;
        Ok(match self.logs.read(cx).store().get(&file_name) {
            None => OnDisk::Gone,
            Some(log) => match &log.source {
                Some(source) => OnDisk::Source(source.clone()),
                None => OnDisk::Unreadable(
                    log.error
                        .as_ref()
                        .map_or_else(|| "could not read file".to_owned(), ToString::to_string),
                ),
            },
        })
    }

    // TODO(human): Add Documentation
    fn load(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.stale = false;
        self.message = None;
        match self.read_disk(cx) {
            Err(e) => {
                self.phase = Phase::Failed;
                self.message = Some(e.to_string());
            }
            Ok(OnDisk::Gone) => self.phase = Phase::Gone,
            Ok(OnDisk::Unreadable(error)) => {
                self.phase = Phase::Unreadable;
                self.message = Some(error);
            }
            Ok(OnDisk::Source(source)) => {
                self.loaded = source.clone();
                self.textarea.update(cx, |textarea, cx| {
                    textarea.set_value(source, window, cx);
                    textarea.focus(window, cx);
                });
                self.phase = Phase::Ready;
            }
        }
        cx.notify();
    }

    // TODO(human): Add Documentation
    fn on_disk_change(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.phase != Phase::Ready {
            return;
        }
        match self.read_disk(cx) {
            Ok(OnDisk::Source(source)) if source == self.loaded => {}
            Ok(_) if self.dirty(cx) => {
                self.stale = true;
                cx.notify();
            }
            Ok(_) => self.load(window, cx),
            Err(e) => {
                self.message = Some(e.to_string());
                cx.notify();
            }
        }
    }

    // TODO(human): Add Documentation
    fn save(&mut self, cx: &mut Context<Self>) {
        if self.phase != Phase::Ready {
            return;
        }
        self.message = None;
        let source = self.textarea.read(cx).value().to_string();
        let file_name = self.file_name.clone();
        let expected = self.loaded.clone();
        match self.logs.update(cx, |logs, cx| {
            logs.save(&file_name, source.clone(), &expected, cx)
        }) {
            Ok(()) => {
                self.loaded = source;
                cx.emit(LogEditEvent::Close);
            }
            // NOTE: `InvalidLog` lands in `message` with the YAML error, the draft stays so it can be fixed
            Err(AppError::Conflict(_)) => self.stale = true,
            Err(e) => self.message = Some(e.to_string()),
        }
        cx.notify();
    }

    fn render_stale_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .justify_between()
            .gap_2()
            .px_2()
            .py_1()
            .text_xs()
            .bg(color(EMBER_900))
            .text_color(color(EMBER_100))
            .child(format!(
                "{} changed on disk. Reload to see it and discard your edits.",
                self.file_name
            ))
            .child(
                Button::new("reload")
                    .xsmall()
                    .label("Reload")
                    .on_click(cx.listener(|this, _, window, cx| this.load(window, cx))),
            )
    }
}

impl Render for LogEdit {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let notice = |text: String| {
            div()
                .text_color(color(BONE_300))
                .child(text)
                .into_any_element()
        };
        let body = match self.phase {
            Phase::Ready => Textarea::new(&self.textarea)
                .flex_1()
                .min_h_0()
                .font_family(cx.theme().mono_font_family.clone())
                .text_sm()
                .into_any_element(),
            Phase::Gone => notice(format!("{} was deleted on disk.", self.file_name)),
            Phase::Unreadable => notice(format!("{} can't be read.", self.file_name)),
            Phase::Failed => notice(format!("Could not load {}.", self.file_name)),
        };
        let ready = self.phase == Phase::Ready;

        v_flex()
            .key_context("LogEdit")
            .on_action(cx.listener(|this, _: &Save, _, cx| this.save(cx)))
            .size_full()
            .gap_2()
            .when(self.stale, |this| this.child(self.render_stale_bar(cx)))
            .child(body)
            .child(
                h_flex()
                    .justify_between()
                    .gap_2()
                    .child(
                        Button::new("close")
                            .xsmall()
                            .label(if ready { "Cancel" } else { "Close" })
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(LogEditEvent::Close))),
                    )
                    .child(
                        Button::new("save")
                            .primary()
                            .xsmall()
                            .label("Save")
                            .disabled(!ready)
                            .on_click(cx.listener(|this, _, _, cx| this.save(cx))),
                    ),
            )
            .when_some(self.message.clone(), |this, message| {
                this.child(div().text_xs().text_color(color(EMBER_100)).child(message))
            })
    }
}
