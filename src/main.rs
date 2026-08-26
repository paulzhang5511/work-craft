mod app;
mod config;
mod core;
mod plugins;

use app::WorkCraftApp;
use config::AppConfig;
use eframe::egui;

#[tokio::main]
async fn main() -> eframe::Result {
    tracing_subscriber::fmt::init();
    tracing::info!("Starting WorkCraft Async Core Engine...");

    let config = AppConfig::load();

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([960.0, 600.0])
            .with_title("WorkCraft - Modular ADB Toolkit"),
        ..Default::default()
    };

    eframe::run_native(
        "WorkCraft",
        native_options,
        Box::new(|_cc| Ok(Box::new(WorkCraftApp::new(config)))),
    )
}
