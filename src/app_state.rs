use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::RwLock;
use crossbeam_channel::{unbounded, Sender, Receiver};

use crate::config::Config;

/// Central shared state. Atomics for hot-path flags read from multiple
/// threads (capture loop, hotkey thread, window watcher, UI), RwLock
/// for settings that change infrequently.
pub struct AppState {
    pub config: RwLock<Config>,
    pub recording_active: AtomicBool,
    pub buffer_running: AtomicBool,
    pub shutdown_requested: AtomicBool,
    pub window_visible: AtomicBool,
    pub last_clip_path: RwLock<Option<std::path::PathBuf>>,

    pub cmd_tx: Sender<EngineCommand>,
    pub cmd_rx: Receiver<EngineCommand>,
}

#[derive(Debug, Clone)]
pub enum EngineCommand {
    SaveClip { seconds: u32 },
    PauseRecording,
    ResumeRecording,
    Shutdown,
}

impl AppState {
    pub fn new(config: Config) -> Self {
        let (cmd_tx, cmd_rx) = unbounded();
        Self {
            config: RwLock::new(config),
            recording_active: AtomicBool::new(false),
            buffer_running: AtomicBool::new(true),
            shutdown_requested: AtomicBool::new(false),
            window_visible: AtomicBool::new(true),
            last_clip_path: RwLock::new(None),
            cmd_tx,
            cmd_rx,
        }
    }

    pub fn request_shutdown(&self) {
        self.shutdown_requested.store(true, Ordering::SeqCst);
        let _ = self.cmd_tx.send(EngineCommand::Shutdown);
    }
}
