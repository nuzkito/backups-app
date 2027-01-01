// In release builds, do not open a console next to the window on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod config;
mod engine;
mod ui;

use eframe::egui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size(ui::WINDOW_SIZE)
            .with_min_inner_size([480.0, 560.0])
            // Without an icon, eframe shows the egui logo in the title bar and the taskbar.
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"))
                    .expect("invalid assets/icon.png"),
            ),
        ..Default::default()
    };

    eframe::run_native(
        "Backups App",
        options,
        Box::new(|creation_context| {
            ui::apply_theme(&creation_context.egui_ctx);
            Ok(Box::new(ui::BackupsApp::new()))
        }),
    )
}

/// Each test must use a different `name`.
#[cfg(test)]
fn test_dir(name: &str) -> std::path::PathBuf {
    let path = std::env::temp_dir().join(format!("backups-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    path
}
