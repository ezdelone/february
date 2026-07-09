use std::sync::Arc;
use anyhow::Result;
use global_hotkey::{
    hotkey::{Code, HotKey, Modifiers},
    GlobalHotKeyEvent, GlobalHotKeyManager,
};

use crate::app_state::{AppState, EngineCommand};

/// Kept alive for the lifetime of the app — dropping it unregisters
/// the hotkeys, so this must be held in a variable in main(), not
/// discarded with `let _ =`.
pub struct HotkeyHandles {
    _manager: GlobalHotKeyManager,
}

pub fn install(state: Arc<AppState>) -> Result<HotkeyHandles> {
    let manager = GlobalHotKeyManager::new()?;

    // TODO: load these from Config instead of hardcoding, and expose
    // a "re-register" path when the user changes them in Settings.
    let clip_hotkey = HotKey::new(Some(Modifiers::ALT), Code::F9);
    let pause_hotkey = HotKey::new(Some(Modifiers::ALT), Code::F10);

    manager.register(clip_hotkey)?;
    manager.register(pause_hotkey)?;

    let clip_id = clip_hotkey.id();
    let pause_id = pause_hotkey.id();

    std::thread::spawn(move || {
        let receiver = GlobalHotKeyEvent::receiver();
        while let Ok(event) = receiver.recv() {
            // Only react on key press, not release, to avoid double-firing.
            if event.state != global_hotkey::HotKeyState::Pressed {
                continue;
            }
            if event.id == clip_id {
                let seconds = state.config.read().unwrap().default_clip_seconds;
                let _ = state.cmd_tx.send(EngineCommand::SaveClip { seconds });
            } else if event.id == pause_id {
                let _ = state.cmd_tx.send(EngineCommand::PauseRecording);
            }
        }
    });

    Ok(HotkeyHandles { _manager: manager })
}
