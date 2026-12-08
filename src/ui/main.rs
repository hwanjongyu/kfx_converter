#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

//! Kindle Studio - Native GPUI Desktop Application
//! Ultra high-performance GPU-accelerated interface for EPUB to KFX conversion and Kindle management.

use gpui::*;

mod app;
mod state;
mod theme;

use app::KindleStudio;

fn main() {
    Application::new().run(|cx: &mut App| {
        let bounds = Bounds::centered(None, size(px(1200.0), px(800.0)), cx);
        if let Err(err) = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("Kindle Studio (GPUI Native)".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            |_window, cx| cx.new(KindleStudio::new),
        ) {
            eprintln!("Failed to open Kindle Studio window: {err}");
            cx.quit();
        }
    });
}
