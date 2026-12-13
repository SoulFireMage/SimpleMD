#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod editor;
mod llm;
mod markdown;
mod math;
mod search;
mod settings;
mod settings_window;
mod taleflare;
mod text_field;
mod theme;
mod viewer;
mod welcome;

use editor::register_editor_keybindings;
use gpui::{
    App, Application, Bounds, TitlebarOptions, WindowBounds, WindowOptions, prelude::*, px, size,
};
use settings::SettingsModel;
use std::path::PathBuf;
use text_field::register_text_field_keybindings;
use viewer::{MarkdownViewer, register_keybindings};

fn main() {
    let initial_path = std::env::args_os().nth(1).map(PathBuf::from);

    Application::new().run(move |cx: &mut App| {
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();

        register_keybindings(cx);
        register_editor_keybindings(cx);
        register_text_field_keybindings(cx);

        let settings = cx.new(|_| SettingsModel::load());

        let bounds = Bounds::centered(None, size(px(1240.0), px(780.0)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(TitlebarOptions {
                title: Some("SimpleMD".into()),
                ..Default::default()
            }),
            ..Default::default()
        };

        let initial_path = initial_path.clone();
        cx.open_window(options, move |window, cx| {
            cx.new(|cx| MarkdownViewer::new(initial_path, settings, window, cx))
        })
        .expect("failed to open SimpleMD window");

        cx.activate(true);
    });
}
