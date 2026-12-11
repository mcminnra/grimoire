use std::collections::{BTreeMap, BTreeSet};

use gpui_kit::component::h_flex;
use gpui_kit::component::table::{Column, DataTable, TableDelegate, TableState};
use gpui_kit::{
    App, AppContext, Context, Entity, FontWeight, IntoElement, ParentElement, Render, Styled,
    Subscription, Window, div, px,
};

use super::display::{rating_value_color, status_color, status_label};
use crate::logs::{Log, Logs, Status};
use crate::theme::{BONE_300, INK_700, color};

// TODO(human): Add Documentation
#[derive(Debug, Clone, PartialEq)]
pub struct TagRating {
    pub tag: String,
    pub average: f64,
    pub count: usize,
}

// TODO(human): Add Documentation
pub fn status_counts<'a>(logs: impl IntoIterator<Item = &'a Log>) -> Vec<(Option<Status>, usize)> {
    let logs: Vec<&Log> = logs.into_iter().collect();
    let count = |status: Option<Status>| {
        logs.iter()
            .filter(|log| log.metadata().and_then(|metadata| metadata.details.status) == status)
            .count()
    };
    Status::ALL
        .iter()
        .map(|status| Some(*status))
        .chain([None])
        .map(|status| (status, count(status)))
        .collect()
}

// TODO(human): Add Documentation
pub fn average_rating_by_tag<'a>(logs: impl IntoIterator<Item = &'a Log>) -> Vec<TagRating> {
    let mut totals: BTreeMap<&str, (u32, usize)> = BTreeMap::new();
    for log in logs {
        let Some(metadata) = log.metadata() else {
            continue;
        };
        let Some(rating) = metadata.details.rating else {
            continue;
        };
        let tags: BTreeSet<&str> = metadata.tags.iter().flatten().map(String::as_str).collect();
        for tag in tags {
            let total = totals.entry(tag).or_default();
            total.0 += u32::from(rating.get());
            total.1 += 1;
        }
    }
    let mut ratings: Vec<TagRating> = totals
        .into_iter()
        .map(|(tag, (sum, count))| TagRating {
            tag: tag.to_owned(),
            average: f64::from(sum) / count as f64,
            count,
        })
        .collect();
    ratings.sort_by(|a, b| {
        b.average
            .total_cmp(&a.average)
            .then(b.count.cmp(&a.count))
            .then(a.tag.cmp(&b.tag))
    });
    ratings
}

// TODO(human): Add Documentation
fn scrollbar_gutter() -> Column {
    // NOTE: matches gpui-base's scrollbar track width, so the overlay scrollbar never covers a numeric column
    Column::new("gutter", "")
        .width(px(16.))
        .min_width(px(16.))
        .p_0()
        .resizable(false)
        .fixed_right()
}

// TODO(human): Add Documentation
struct StatusTable {
    counts: Vec<(Option<Status>, usize)>,
    total: usize,
}

impl TableDelegate for StatusTable {
    fn columns_count(&self, _: &App) -> usize {
        3
    }

    fn rows_count(&self, _: &App) -> usize {
        // NOTE: DataTable has no footer, so the total is a last row
        self.counts.len() + 1
    }

    fn column(&self, col_ix: usize, _: &App) -> Column {
        match col_ix {
            0 => Column::new("status", "Status").width(px(200.)),
            1 => Column::new("count", "Count")
                .width(px(80.))
                .text_right()
                .fixed_right(),
            _ => scrollbar_gutter(),
        }
    }

    fn render_td(
        &mut self,
        row_ix: usize,
        col_ix: usize,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        // NOTE: full width so the column's text_right alignment has room to apply
        let cell = div().w_full().text_xs();
        let Some((status, count)) = self.counts.get(row_ix) else {
            let total = cell.font_weight(FontWeight::BOLD);
            return match col_ix {
                0 => total.child("Total"),
                1 => total.child(self.total.to_string()),
                _ => total,
            };
        };
        match (col_ix, status) {
            (0, Some(status)) => cell
                .text_color(status_color(*status))
                .child(status_label(*status)),
            (0, None) => cell.text_color(color(BONE_300)).child("No status"),
            (1, _) => cell.child(count.to_string()),
            _ => cell,
        }
    }
}

// TODO(human): Add Documentation
struct TagTable {
    ratings: Vec<TagRating>,
}

impl TableDelegate for TagTable {
    fn columns_count(&self, _: &App) -> usize {
        4
    }

    fn rows_count(&self, _: &App) -> usize {
        self.ratings.len()
    }

    fn column(&self, col_ix: usize, _: &App) -> Column {
        match col_ix {
            0 => Column::new("tag", "Tag").width(px(240.)),
            1 => Column::new("avg", "Avg")
                .width(px(80.))
                .text_right()
                .fixed_right(),
            2 => Column::new("rated", "Rated")
                .width(px(80.))
                .text_right()
                .fixed_right(),
            _ => scrollbar_gutter(),
        }
    }

    fn render_td(
        &mut self,
        row_ix: usize,
        col_ix: usize,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        // NOTE: full width so the column's text_right alignment has room to apply
        let cell = div().w_full().text_xs();
        let Some(rating) = self.ratings.get(row_ix) else {
            return cell;
        };
        match col_ix {
            0 => cell.child(rating.tag.clone()),
            1 => cell
                .text_color(rating_value_color(rating.average.round() as u8))
                .child(format!("{:.2}", rating.average)),
            2 => cell.child(rating.count.to_string()),
            _ => cell,
        }
    }

    fn render_empty(
        &mut self,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        div()
            .p_2()
            .text_xs()
            .text_color(color(BONE_300))
            .child("No rated logs with tags yet.")
    }
}

// TODO(human): Add Documentation
pub struct StatsPage {
    logs: Entity<Logs>,
    statuses: Entity<TableState<StatusTable>>,
    tags: Entity<TableState<TagTable>>,
    _subscription: Subscription,
}

impl StatsPage {
    // TODO(human): Add Documentation
    pub fn new(logs: Entity<Logs>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let statuses = cx.new(|cx| {
            TableState::new(
                StatusTable {
                    counts: Vec::new(),
                    total: 0,
                },
                window,
                cx,
            )
            .col_movable(false)
            .col_resizable(false)
            .sortable(false)
            .row_selectable(false)
        });
        let tags = cx.new(|cx| {
            TableState::new(
                TagTable {
                    ratings: Vec::new(),
                },
                window,
                cx,
            )
            .col_movable(false)
            .col_resizable(false)
            .sortable(false)
            .row_selectable(false)
        });
        let subscription = cx.observe(&logs, |this, _, cx| this.refresh(cx));
        let mut this = Self {
            logs,
            statuses,
            tags,
            _subscription: subscription,
        };
        this.refresh(cx);
        this
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let store = self.logs.read(cx).store();
        let total = store.logs().len();
        let counts = status_counts(store.logs().values());
        let ratings = average_rating_by_tag(store.logs().values());
        self.statuses.update(cx, |table, cx| {
            *table.delegate_mut() = StatusTable { counts, total };
            table.refresh(cx);
        });
        self.tags.update(cx, |table, cx| {
            table.delegate_mut().ratings = ratings;
            table.refresh(cx);
        });
        cx.notify();
    }
}

// TODO(human): Add Documentation
fn panel(table: impl IntoElement) -> impl IntoElement {
    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .border_1()
        .border_color(color(INK_700))
        .child(table)
}

impl Render for StatsPage {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .size_full()
            .items_start()
            .gap_3()
            // NOTE: right-fixed numeric columns pin to the table's right edge, the border would split them off
            .child(panel(
                DataTable::new(&self.statuses).fixed_cols_border(false),
            ))
            .child(panel(DataTable::new(&self.tags).fixed_cols_border(false)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_util::fresh_dir;
    use std::fs;

    // TODO(human): Add Documentation
    fn load_logs(test: &str, files: &[(&str, &str)]) -> Vec<Log> {
        let dir = fresh_dir(test);
        files
            .iter()
            .map(|(name, frontmatter)| {
                let path = dir.join(name);
                fs::write(&path, format!("---\ntitle: {name}\n{frontmatter}---\n")).unwrap();
                Log::load(path).unwrap()
            })
            .collect()
    }

    #[test]
    fn status_counts_follow_status_order_with_none_last() {
        let logs = load_logs(
            "stats-status-counts",
            &[
                ("a.md", "log:\n  status: mastered\n"),
                ("b.md", "log:\n  status: backlog\n"),
                ("c.md", "log:\n  status: backlog\n"),
                ("d.md", ""),
            ],
        );
        let counts = status_counts(&logs);
        assert_eq!(counts.len(), Status::ALL.len() + 1);
        assert_eq!(counts[0], (Some(Status::Backlog), 2));
        assert_eq!(counts[1], (Some(Status::Playing), 0));
        assert_eq!(counts[6], (Some(Status::Mastered), 1));
        assert_eq!(counts[7], (None, 1));
    }

    #[test]
    fn average_rating_by_tag_skips_unrated_and_sorts() {
        let logs = load_logs(
            "stats-tag-ratings",
            &[
                ("a.md", "tags: [rpg, indie]\nlog:\n  rating: 5\n"),
                ("b.md", "tags: [rpg]\nlog:\n  rating: 3\n"),
                ("c.md", "tags: [rpg, rpg]\nlog:\n  rating: 4\n"),
                ("d.md", "tags: [indie]\n"),
            ],
        );
        let ratings = average_rating_by_tag(&logs);
        assert_eq!(
            ratings,
            [
                TagRating {
                    tag: "indie".into(),
                    average: 5.0,
                    count: 1
                },
                TagRating {
                    tag: "rpg".into(),
                    average: 4.0,
                    count: 3
                },
            ]
        );
    }

    #[test]
    fn average_rating_ties_break_on_count_then_name() {
        let logs = load_logs(
            "stats-tag-ties",
            &[
                ("a.md", "tags: [b, a]\nlog:\n  rating: 4\n"),
                ("b.md", "tags: [c]\nlog:\n  rating: 4\n"),
                ("c.md", "tags: [c]\nlog:\n  rating: 4\n"),
            ],
        );
        let tags: Vec<_> = average_rating_by_tag(&logs)
            .into_iter()
            .map(|r| r.tag)
            .collect();
        assert_eq!(tags, ["c", "a", "b"]);
    }
}
