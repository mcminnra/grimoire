// TODO(human): Add Documentation
mod app;
mod atomic_write;
mod logs;
mod settings;
mod theme;
mod ui;

use gpui_kit::component::TitleBar;
use gpui_kit::{
    AppContext, Bounds, KeyBinding, Menu, MenuItem, WindowBounds, WindowOptions, actions, px, size,
};

use app::Logs;
use logs::LogStore;
use settings::Settings;
use ui::{Save, Shell};

actions!(grimoire, [Quit]);

fn main() {
    // Init settings and store
    // TODO: Eventially settings need a first run experience here
    let settings = Settings::new().unwrap_or_else(|e| panic!("failed to fetch settings: {e}"));
    let store = LogStore::from_dir(&settings.logs_dir)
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

            // TODO: Recover from a failed watch more gracefully. For now the store would drift from disk unnoticed, so we hard fail on it.
            let logs = cx.new(|cx| {
                Logs::new(store, cx).unwrap_or_else(|e| {
                    panic!("failed to watch {}: {e}", settings.logs_dir.display())
                })
            });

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
