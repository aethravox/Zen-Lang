mod actions;
mod highlight;
mod panels;
mod state;
mod ui;

use std::path::PathBuf;

use eframe::egui;

use state::{configure_theme, detect_default_project_dir, ZenIdeApp};

fn main() -> eframe::Result {
    let initial_dir = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(detect_default_project_dir);

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Zen Studio — IDE Nativo (egui -> VGZ)")
            .with_inner_size([1360.0, 840.0])
            .with_min_inner_size([960.0, 600.0]),
        ..Default::default()
    };

    eframe::run_native(
        "Zen Studio",
        options,
        Box::new(move |cc| {
            configure_theme(&cc.egui_ctx);
            Ok(Box::new(ZenIdeApp::new(initial_dir)))
        }),
    )
}
