use std::cell::Cell;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants};
use gpui_kit::component::dialog::{DialogAction, DialogClose, DialogFooter};
use gpui_kit::component::select::{Select, SelectEvent, SelectState};
use gpui_kit::component::table::{Column, DataTable, TableDelegate, TableEvent, TableState};
use gpui_kit::component::{IndexPath, Sizable, WindowExt, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{
    App, AppContext, ClickEvent, Context, Entity, FontWeight, InteractiveElement, IntoElement,
    ParentElement, Render, StatefulInteractiveElement, Styled, Subscription, Window, div, px,
};

use super::create_log::CreateLog;
use super::display::{log_title, rating_color, status_color, status_label};
use super::log_detail;
use super::log_edit::{LogEdit, LogEditEvent};
use crate::logs::{Log, Logs, Rating, Status};
use crate::theme::{BONE_300, EMBER_100, EMBER_400, INK_700, color};

// TODO(human): Add Documentation
struct Row {
    file_name: String,
    title: String,
    status: Option<Status>,
    rating: Option<Rating>,
}

impl From<&Log> for Row {
    fn from(log: &Log) -> Self {
        let details = log.metadata().map(|metadata| &metadata.details);
        Self {
            file_name: log.file_name().to_owned(),
            title: log_title(log).to_owned(),
            status: details.and_then(|details| details.status),
            rating: details.and_then(|details| details.rating),
        }
    }
}

// TODO(human): Add Documentation
struct GamesTable {
    rows: Vec<Row>,
}

impl TableDelegate for GamesTable {
    fn columns_count(&self, _: &App) -> usize {
        3
    }

    fn rows_count(&self, _: &App) -> usize {
        self.rows.len()
    }

    fn column(&self, col_ix: usize, _: &App) -> Column {
        match col_ix {
            0 => Column::new("title", "Title").width(px(360.)),
            1 => Column::new("status", "Status").width(px(110.)),
            _ => Column::new("rating", "Rating").width(px(70.)),
        }
    }

    fn render_td(
        &mut self,
        row_ix: usize,
        col_ix: usize,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let cell = div().text_xs();
        let Some(row) = self.rows.get(row_ix) else {
            return cell;
        };
        match col_ix {
            0 => cell.child(row.title.clone()),
            1 => cell.when_some(row.status, |cell, status| {
                cell.text_color(status_color(status))
                    .child(status_label(status))
            }),
            _ => cell.when_some(row.rating, |cell, rating| {
                cell.text_color(rating_color(rating))
                    .child(rating.get().to_string())
            }),
        }
    }
}

// TODO(human): Add Documentation
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Filter {
    All,
    NotBacklog,
    Status(Status),
}

impl Filter {
    // TODO(human): Add Documentation
    fn options() -> impl Iterator<Item = Filter> {
        [Filter::All, Filter::NotBacklog]
            .into_iter()
            .chain(Status::ALL.map(Filter::Status))
    }

    // TODO(human): Add Documentation
    fn label(self) -> &'static str {
        match self {
            Filter::All => "All",
            Filter::NotBacklog => "Not Backlog",
            Filter::Status(status) => status_label(status),
        }
    }

    // TODO(human): Add Documentation
    fn matches(self, status: Option<Status>) -> bool {
        match self {
            Filter::All => true,
            Filter::NotBacklog => status.is_some_and(|status| status != Status::Backlog),
            Filter::Status(wanted) => status == Some(wanted),
        }
    }
}

// TODO(human): Add Documentation
enum Pane {
    Detail,
    Failed,
    Edit(Entity<LogEdit>),
}

// TODO(human): Add Documentation
pub struct GamesPage {
    logs: Entity<Logs>,
    table: Entity<TableState<GamesTable>>,
    filter_select: Entity<SelectState<Vec<&'static str>>>,
    filter: Filter,
    selected: Option<String>,
    pane: Pane,
    _subscriptions: Vec<Subscription>,
}

impl GamesPage {
    // TODO(human): Add Documentation
    pub fn new(logs: Entity<Logs>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let table = cx.new(|cx| {
            TableState::new(GamesTable { rows: Vec::new() }, window, cx)
                .col_movable(false)
                .col_resizable(false)
                .sortable(false)
        });
        let items: Vec<&'static str> = Filter::options().map(Filter::label).collect();
        let filter_select =
            cx.new(|cx| SelectState::new(items, Some(IndexPath::new(0)), window, cx));

        let subscriptions = vec![
            cx.observe(&logs, |this, _, cx| this.refresh_rows(cx)),
            cx.subscribe(&table, |this, table, event: &TableEvent, cx| {
                if let TableEvent::SelectRow(ix) = event {
                    let Some(row) = table.read(cx).delegate().rows.get(*ix) else {
                        return;
                    };
                    // NOTE: refreshing rows reselects the current log, which must not close the editor
                    if this.selected.as_ref() == Some(&row.file_name)
                        && !matches!(this.pane, Pane::Failed)
                    {
                        return;
                    }
                    this.selected = Some(row.file_name.clone());
                    this.pane = Pane::Detail;
                    cx.notify();
                }
            }),
            cx.subscribe(
                &filter_select,
                |this, _, event: &SelectEvent<Vec<&'static str>>, cx| {
                    let SelectEvent::Confirm(label) = event;
                    this.filter = label
                        .and_then(|label| Filter::options().find(|filter| filter.label() == label))
                        .unwrap_or(Filter::All);
                    this.refresh_rows(cx);
                },
            ),
        ];

        let mut this = Self {
            logs,
            table,
            filter_select,
            filter: Filter::All,
            selected: None,
            pane: Pane::Detail,
            _subscriptions: subscriptions,
        };
        this.refresh_rows(cx);
        this
    }

    fn refresh_rows(&mut self, cx: &mut Context<Self>) {
        let mut rows: Vec<Row> = self
            .logs
            .read(cx)
            .store()
            .logs()
            .values()
            .map(Row::from)
            .filter(|row| self.filter.matches(row.status))
            .collect();
        // NOTE: approximates the old `localeCompare` with `sensitivity: "base"`
        rows.sort_by_cached_key(|row| row.title.to_lowercase());
        let selected_ix = self
            .selected
            .as_ref()
            .and_then(|selected| rows.iter().position(|row| &row.file_name == selected));

        self.table.update(cx, |table, cx| {
            table.delegate_mut().rows = rows;
            table.refresh(cx);
            match selected_ix {
                Some(ix) => table.set_selected_row(ix, cx),
                None => table.clear_selection(cx),
            }
        });
        cx.notify();
    }

    // TODO(human): Add Documentation
    fn select(&mut self, file_name: String, cx: &mut Context<Self>) {
        self.selected = Some(file_name);
        self.pane = Pane::Detail;
        self.refresh_rows(cx);
    }

    // TODO(human): Add Documentation
    fn open_create_log(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let form = cx.new(|cx| CreateLog::new(self.logs.clone(), window, cx));
        let page = cx.entity().downgrade();
        let initial_focus = Cell::new(true);
        window.open_dialog(cx, move |dialog, window, cx| {
            if initial_focus.replace(false) {
                form.update(cx, |form, cx| form.focus(window, cx));
            }
            let (form_ok, page) = (form.clone(), page.clone());
            dialog
                .title("Create log")
                .child(form.clone())
                .footer(
                    DialogFooter::new()
                        .child(DialogClose::new().trigger(|button| button.ghost().label("Cancel")))
                        .child(
                            DialogAction::new()
                                .child(Button::new("create-log").primary().label("Create")),
                        ),
                )
                .on_ok(move |_, _, cx| {
                    let Some(file_name) = form_ok.update(cx, |form, cx| form.submit(cx)) else {
                        return false;
                    };
                    if let Err(e) = page.update(cx, |page, cx| page.select(file_name, cx)) {
                        eprintln!("failed to select the new log: {e}");
                    }
                    true
                })
        });
    }

    fn open_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(file_name) = self.selected.clone() else {
            return;
        };
        let logs = self.logs.clone();
        let editor = cx.new(|cx| LogEdit::new(logs, file_name, window, cx));
        cx.subscribe(&editor, |this, _, event: &LogEditEvent, cx| match event {
            LogEditEvent::Close => {
                this.pane = Pane::Detail;
                cx.notify();
            }
        })
        .detach();
        self.pane = Pane::Edit(editor);
        cx.notify();
    }

    // TODO(human): Add Documentation
    fn render_toolbar(&self, failed: usize, cx: &mut Context<Self>) -> impl IntoElement {
        let visible = self.table.read(cx).delegate().rows.len();
        let filter = h_flex()
            .flex_1()
            .min_w_0()
            .justify_between()
            .child(
                h_flex()
                    .gap_2()
                    .text_xs()
                    .child(
                        div()
                            .text_color(color(BONE_300))
                            .child(format!("{visible} games")),
                    )
                    .when(failed > 0, |this| {
                        this.child(
                            div()
                                .id("show-failed")
                                .cursor_pointer()
                                .text_color(color(EMBER_400))
                                .child(format!("{failed} failed"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.pane = Pane::Failed;
                                    cx.notify();
                                })),
                        )
                    }),
            )
            // NOTE: Select's root is size_full, so the wrapper sets its width
            .child(
                div()
                    .w(px(144.))
                    .child(Select::new(&self.filter_select).xsmall()),
            );
        // NOTE: mirrors the pane row's two equal columns so the filter lines up with the table
        h_flex().w_full().gap_3().child(filter).child(
            h_flex().flex_1().min_w_0().justify_end().child(
                Button::new("open-create-log")
                    .ghost()
                    .xsmall()
                    .icon(IconName::Plus)
                    .label("Create log")
                    .on_click(cx.listener(|this, _, window, cx| this.open_create_log(window, cx))),
            ),
        )
    }

    fn render_pane(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let on_edit = cx.listener(|this, _: &ClickEvent, window, cx| this.open_editor(window, cx));
        let logs = self.logs.read(cx).store();
        let content = match &self.pane {
            Pane::Edit(editor) => return div().size_full().p_3().child(editor.clone()),
            Pane::Failed => v_flex()
                .child(
                    div()
                        .text_xl()
                        .font_weight(FontWeight::BOLD)
                        .mb_2()
                        .child("Failed logs"),
                )
                .children(logs.logs().values().filter_map(|log| {
                    let error = log.content.as_ref().err()?;
                    Some(
                        v_flex()
                            .mb_4()
                            .child(
                                div()
                                    .font_weight(FontWeight::BOLD)
                                    .child(log.file_name().to_owned()),
                            )
                            .child(
                                div()
                                    .mt_1()
                                    .text_xs()
                                    .text_color(color(EMBER_100))
                                    .child(error.to_string()),
                            ),
                    )
                }))
                .into_any_element(),
            Pane::Detail => match self.selected.as_ref().and_then(|name| logs.get(name)) {
                Some(log) => log_detail::render(log, on_edit).into_any_element(),
                None if logs.logs().is_empty() => div()
                    .text_color(color(BONE_300))
                    .child("No game logs yet. Add a .md file to the log directory.")
                    .into_any_element(),
                None => div()
                    .text_color(color(BONE_300))
                    .child("Select a game to see its log.")
                    .into_any_element(),
            },
        };
        div().size_full().child(
            div()
                .id("log-pane")
                .size_full()
                .overflow_y_scroll()
                .p_3()
                .child(content),
        )
    }
}

impl Render for GamesPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let failed = self
            .logs
            .read(cx)
            .store()
            .logs()
            .values()
            .filter(|log| log.content.is_err())
            .count();
        v_flex()
            .size_full()
            .gap_1p5()
            .child(self.render_toolbar(failed, cx))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .gap_3()
                    // NOTE: min_w_0 stops long body lines from widening a pane past half
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .h_full()
                            .border_1()
                            .border_color(color(INK_700))
                            .child(DataTable::new(&self.table)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .overflow_hidden()
                            .h_full()
                            .border_1()
                            .border_color(color(INK_700))
                            .child(self.render_pane(cx)),
                    ),
            )
    }
}
