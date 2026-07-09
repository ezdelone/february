use std::sync::atomic::Ordering;
use std::sync::Arc;

use crate::app_state::{AppState, EngineCommand};
use crate::tray::TrayHandle;

pub struct MainApp {
    state: Arc<AppState>,
    _tray: TrayHandle,
    clip_seconds_slider: u32,
}

impl MainApp {
    pub fn new(_cc: &eframe::CreationContext<'_>, state: Arc<AppState>, tray: TrayHandle) -> Self {
        let clip_seconds_slider = state.config.read().unwrap().default_clip_seconds;
        Self {
            state,
            _tray: tray,
            clip_seconds_slider,
        }
    }
}

impl eframe::App for MainApp {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // Intercept the OS close request ("X" button): hide instead of
        // exiting, unless a real shutdown was already requested (tray Exit).
        if ctx.input(|i| i.viewport().close_requested()) {
            if !self.state.shutdown_requested.load(Ordering::SeqCst) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                ctx.send_viewport_cmd(egui::ViewportCommand::Visible(false));
                self.state.window_visible.store(false, Ordering::SeqCst);
            }
        }

        let should_be_visible = self.state.window_visible.load(Ordering::SeqCst);
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(should_be_visible));

        if !should_be_visible {
            // Don't burn CPU redrawing a hidden window.
            ctx.request_repaint_after(std::time::Duration::from_millis(500));
            return;
        }

        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("february");
            ui.add_space(8.0);

            let recording = self.state.recording_active.load(Ordering::SeqCst);
            let paused = !self.state.buffer_running.load(Ordering::SeqCst);
            ui.horizontal(|ui| {
                ui.label("Status:");
                if paused {
                    ui.colored_label(egui::Color32::YELLOW, "Paused");
                } else if recording {
                    ui.colored_label(egui::Color32::from_rgb(80, 220, 100), "Buffering (game detected)");
                } else {
                    ui.colored_label(egui::Color32::GRAY, "Idle (no whitelisted game focused)");
                }
            });

            ui.add_space(12.0);
            ui.label("Clip length (seconds):");
            ui.add(egui::Slider::new(&mut self.clip_seconds_slider, 5..=120));

            if ui.button("Save Clip Now").clicked() {
                let _ = self.state.cmd_tx.send(EngineCommand::SaveClip {
                    seconds: self.clip_seconds_slider,
                });
            }

            if let Some(path) = self.state.last_clip_path.read().unwrap().clone() {
                ui.add_space(8.0);
                ui.label(format!("Last clip: {}", path.display()));
            }

            ui.add_space(16.0);
            ui.separator();
            ui.label("Global hotkeys: Alt+F9 = save clip, Alt+F10 = pause/resume");
            ui.label("Closing this window minimizes to tray. Use the tray menu to exit.");
        });

        // Keep the UI responsive without spinning the CPU at max rate.
        ctx.request_repaint_after(std::time::Duration::from_millis(250));
    }
}
