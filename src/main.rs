mod atomic_write;
mod collection;
mod error;
mod settings;
mod stats;
mod store;
#[cfg(test)]
mod test_util;
mod theme;
mod ui;
mod watcher;

use gpui_kit::component::TitleBar;
use gpui_kit::{
    AppContext, Bounds, KeyBinding, Menu, MenuItem, WindowBounds, WindowOptions, actions, px, size,
};

use collection::LogStore;
use settings::Settings;
use store::Logs;
use ui::{Save, Shell};

actions!(grimoire, [Quit]);

fn main() {
    // Init settings and store
    // TODO: Eventially settings need a first run experience here
    let settings = Settings::new().unwrap_or_else(|e| panic!("failed to fetch settings: {e}"));
    let store = LogStore::load(&settings.logs_dir)
        .unwrap_or_else(|e| panic!("failed to load log store: {e}"));

    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            theme::apply(cx);

            let (quit, save) = if cfg!(target_os = "macos") {
                ("cmd-q", "cmd-s")
            } else {
                ("ctrl-q", "ctrl-s")
            };
            cx.bind_keys([
                KeyBinding::new(quit, Quit, None),
                KeyBinding::new(save, Save, Some("LogEdit")),
            ]);
            cx.on_action(|_: &Quit, cx| cx.quit());
            cx.set_menus(vec![Menu {
                name: "Grimoire".into(),
                items: vec![MenuItem::action("Quit Grimoire", Quit)],
                disabled: false,
            }]);
            // NOTE: matches Tauri, which quit when its only window closed
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();

            let logs = cx.new(|_| Logs::new(store));
            // TODO: Recover from a failed watch more gracefully. For now the store would drift from disk unnoticed, so we hard fail on it.
            if let Err(e) = watcher::start(&logs, &settings.logs_dir, cx) {
                panic!("failed to watch {}: {e}", settings.logs_dir.display());
            }

            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1400.), px(1000.)),
                    cx,
                ))),
                ..TitleBar::window_options()
            };
            gpui_kit::open_window(options, cx, |window, cx| {
                cx.new(|cx| Shell::new(logs, window, cx))
            })
            .unwrap_or_else(|e| panic!("failed to open window: {e}"));
            cx.activate(true);
        });
}
