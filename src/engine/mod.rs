pub mod ring_buffer;
pub mod capture;
pub mod clip_exporter;

use std::sync::atomic::Ordering;
use std::sync::Arc;
use tracing::{info, warn};

use crate::app_state::{AppState, EngineCommand};
use ring_buffer::RingBuffer;

/// Top-level engine loop. Spawns the capture/encode thread, then
/// processes commands (clip saves, pause/resume, shutdown) coming from
/// hotkeys, the tray menu, or the UI.
pub async fn run(state: Arc<AppState>) {
    let buffer_secs = state.config.read().unwrap().buffer_length_seconds;
    let ring = Arc::new(RingBuffer::new(buffer_secs as u64 * 1000));

    let capture_state = Arc::clone(&state);
    let capture_ring = Arc::clone(&ring);
    std::thread::spawn(move || {
        capture::run_capture_loop(capture_state, capture_ring);
    });

    info!("engine command loop starting");
    loop {
        if state.shutdown_requested.load(Ordering::SeqCst) {
            break;
        }

        while let Ok(cmd) = state.cmd_rx.try_recv() {
            match cmd {
                EngineCommand::SaveClip { seconds } => {
                    let ring = Arc::clone(&ring);
                    let state = Arc::clone(&state);
                    tokio::spawn(async move {
                        match clip_exporter::export_last_n_seconds(&ring, seconds, &state).await {
                            Ok(path) => {
                                info!("clip saved: {}", path.display());
                                *state.last_clip_path.write().unwrap() = Some(path);
                            }
                            Err(e) => warn!("clip export failed: {e:#}"),
                        }
                    });
                }
                EngineCommand::PauseRecording => {
                    state.buffer_running.store(false, Ordering::SeqCst);
                    info!("recording paused");
                }
                EngineCommand::ResumeRecording => {
                    state.buffer_running.store(true, Ordering::SeqCst);
                    info!("recording resumed");
                }
                EngineCommand::Shutdown => {
                    state.shutdown_requested.store(true, Ordering::SeqCst);
                }
            }
        }

        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }

    info!("engine shutting down");
}
