use std::collections::BTreeSet;
use std::path::Path;

use futures::StreamExt;
use futures::channel::mpsc;
use gpui_kit::{App, Context, Entity};
use notify_debouncer_full::notify;

use crate::collection;
use crate::error::AppError;
use crate::store::Logs;

// TODO(human): Add Documentation
pub fn start(logs: &Entity<Logs>, dir: &Path, cx: &mut App) -> notify::Result<()> {
    let (tx, mut rx) = mpsc::unbounded();
    let watcher = collection::watch(dir, move |batch| {
        // NOTE: the receiver only closes when the app shuts down
        if let Err(e) = tx.unbounded_send(batch) {
            eprintln!("log watcher: app stopped listening: {e}");
        }
    })?;
    logs.update(cx, |logs, _| logs.set_watcher(watcher));

    let weak = logs.downgrade();
    cx.spawn(async move |cx| {
        while let Some(batch) = rx.next().await {
            if weak.update(cx, |logs, cx| apply(logs, batch, cx)).is_err() {
                break;
            }
        }
    })
    .detach();
    Ok(())
}

// TODO(human): Add Documentation
fn apply(logs: &mut Logs, batch: Result<BTreeSet<String>, AppError>, cx: &mut Context<Logs>) {
    let keys = match batch {
        Ok(keys) => keys,
        Err(e) => return logs.report(e, cx),
    };
    for file_name in keys {
        if let Err(e) = logs.reload(&file_name, cx) {
            // NOTE: every other key in the batch would fail the same way, so report the missing dir once
            let missing = matches!(e, AppError::LogDirMissing(_));
            logs.report(e, cx);
            if missing {
                break;
            }
        }
    }
}
