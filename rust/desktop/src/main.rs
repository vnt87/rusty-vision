// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod ui;

use std::path::PathBuf;

use gpui_kit::component::TitleBar;
use gpui_kit::*;
use rustyvision::sidecar::DataDirs;

fn main() {
    let home = std::env::var_os("RUSTYVISION_HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
        .expect("USERPROFILE is not set");
    let dirs = DataDirs::under(&home);

    rustyvision::prefs::load(&dirs.root);
    rustyvision::i18n::choose(&rustyvision::i18n::saved(&dirs.root));

    gpui_kit::application()
        .with_assets(gpui_kit::assets::AllAssets)
        .run(move |cx| {
            gpui_kit::init(cx);
            ui::theme::apply(&ui::theme::saved(&dirs.root), cx);
            let options = WindowOptions {
                titlebar: Some(TitlebarOptions {
                    title: Some("RustyVision".into()),
                    ..TitleBar::title_bar_options()
                }),
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1360.), px(860.)),
                    cx,
                ))),
                ..TitleBar::window_options()
            };
            gpui_kit::open_window(options, cx, |window, cx| {
                cx.new(|cx| ui::Shell::new(dirs, window, cx))
            })
            .detach_and_log_err(cx);
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
        });
}
