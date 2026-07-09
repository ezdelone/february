//! february — entry point.
//! Boots the tray icon, hotkey system, and background engine BEFORE
//! showing any window, so the app is fully functional even if the
//! user never opens the UI. Closing the window hides it; only the
//! tray "Exit" item performs a real shutdown.

mod app_state;
mod config;
mod tray;
mod hotkeys;
mod window_watcher;
mod engine;
mod library;
mod ui;

use std::sync::Arc;
use anyhow::Result;
use tracing::info;

use app_state::AppState;

fn main() -> Result<()> {
    tracing_subscriber::fmt::init();
    info!("february starting");

    let cfg = config::Config::load_or_default()?;
    let state = Arc::new(AppState::new(cfg));

    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;

    let engine_state = Arc::clone(&state);
    let _engine_handle = rt.spawn(async move { engine::run(engine_state).await });

    let _hotkey_mgr = hotkeys::install(Arc::clone(&state))?;

    let watcher_state = Arc::clone(&state);
    let _watcher_handle = std::thread::spawn(move || window_watcher::run(watcher_state));

    let tray = tray::build(Arc::clone(&state))?;

    let native_options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1000.0, 640.0])
            .with_min_inner_size([760.0, 480.0]),
        ..Default::default()
    };

    eframe::run_native(
        "february",
        native_options,
        Box::new(move |cc| Ok(Box::new(ui::MainApp::new(cc, Arc::clone(&state), tray)))),
    )
    .map_err(|e| anyhow::anyhow!("eframe error: {e}"))?;

    // rt is dropped here; spawned tasks are aborted with it. A future
    // improvement is to send an explicit EngineCommand::Shutdown and
    // await a clean flush of the ring buffer before returning.
    Ok(())
}
