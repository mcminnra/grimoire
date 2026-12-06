use std::collections::{BTreeMap, BTreeSet};

use crate::collection::{Log, Status};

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
            .filter(|log| log.metadata.details.status == status)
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
        let Some(rating) = log.metadata.details.rating else {
            continue;
        };
        let tags: BTreeSet<&str> = log.metadata.tags.iter().flatten().map(String::as_str).collect();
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn log(name: &str, frontmatter: &str) -> Log {
        Log::parse(
            PathBuf::from(format!("/logs/{name}")),
            format!("---\ntitle: {name}\n{frontmatter}---\n"),
        )
        .unwrap()
    }

    #[test]
    fn status_counts_follow_status_order_with_none_last() {
        let logs = [
            log("a.md", "log:\n  status: mastered\n"),
            log("b.md", "log:\n  status: backlog\n"),
            log("c.md", "log:\n  status: backlog\n"),
            log("d.md", ""),
        ];
        let counts = status_counts(&logs);
        assert_eq!(counts.len(), Status::ALL.len() + 1);
        assert_eq!(counts[0], (Some(Status::Backlog), 2));
        assert_eq!(counts[1], (Some(Status::Playing), 0));
        assert_eq!(counts[6], (Some(Status::Mastered), 1));
        assert_eq!(counts[7], (None, 1));
    }

    #[test]
    fn average_rating_by_tag_skips_unrated_and_sorts() {
        let logs = [
            log("a.md", "tags: [rpg, indie]\nlog:\n  rating: 5\n"),
            log("b.md", "tags: [rpg]\nlog:\n  rating: 3\n"),
            log("c.md", "tags: [rpg, rpg]\nlog:\n  rating: 4\n"),
            log("d.md", "tags: [indie]\n"),
        ];
        let ratings = average_rating_by_tag(&logs);
        assert_eq!(
            ratings,
            [
                TagRating { tag: "indie".into(), average: 5.0, count: 1 },
                TagRating { tag: "rpg".into(), average: 4.0, count: 3 },
            ]
        );
    }

    #[test]
    fn average_rating_ties_break_on_count_then_name() {
        let logs = [
            log("a.md", "tags: [b, a]\nlog:\n  rating: 4\n"),
            log("b.md", "tags: [c]\nlog:\n  rating: 4\n"),
            log("c.md", "tags: [c]\nlog:\n  rating: 4\n"),
        ];
        let tags: Vec<_> = average_rating_by_tag(&logs).into_iter().map(|r| r.tag).collect();
        assert_eq!(tags, ["c", "a", "b"]);
    }
}
