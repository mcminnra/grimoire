use std::ffi::OsString;

use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::v_flex;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled, Window, div,
};

use crate::app::Logs;
use crate::logs::LogStoreError;
use crate::theme::{EMBER_400, color};

// TODO(human): Add Documentation
pub struct CreateLog {
    logs: Entity<Logs>,
    input: Entity<InputState>,
    error: Option<LogStoreError>,
}

impl CreateLog {
    // TODO(human): Add Documentation
    pub fn new(logs: Entity<Logs>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        Self {
            logs,
            input: cx.new(|cx| InputState::new(window, cx).placeholder("Title")),
            error: None,
        }
    }

    // TODO(human): Add Documentation
    pub fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| input.focus(window, cx));
    }

    // TODO(human): Add Documentation
    pub fn submit(&mut self, cx: &mut Context<Self>) -> Option<OsString> {
        let title = self.input.read(cx).value();
        match self.logs.update(cx, |logs, cx| logs.create(&title, cx)) {
            Ok(file_name) => Some(file_name),
            Err(error) => {
                self.error = Some(error);
                cx.notify();
                None
            }
        }
    }
}

impl Render for CreateLog {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        v_flex().gap_2().child(Input::new(&self.input)).when_some(
            self.error.as_ref(),
            |this, error| {
                this.child(
                    div()
                        .text_xs()
                        .text_color(color(EMBER_400))
                        .child(error.to_string()),
                )
            },
        )
    }
}
