use std::sync::atomic::Ordering;
use std::sync::Arc;
use anyhow::Result;
use tray_icon::{
    menu::{Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem},
    Icon, TrayIcon, TrayIconBuilder,
};

use crate::app_state::{AppState, EngineCommand};

pub struct TrayHandle {
    _icon: TrayIcon,
    id_open: MenuId,
    id_pause: MenuId,
    id_clip: MenuId,
    id_exit: MenuId,
}

pub fn build(state: Arc<AppState>) -> Result<TrayHandle> {
    let menu = Menu::new();

    let open_item = MenuItem::new("Open february", true, None);
    let clip_item = MenuItem::new("Save Clip (last 30s)", true, None);
    let pause_item = MenuItem::new("Pause Recording", true, None);
    let sep = PredefinedMenuItem::separator();
    let exit_item = MenuItem::new("Exit", true, None);

    menu.append(&open_item)?;
    menu.append(&clip_item)?;
    menu.append(&pause_item)?;
    menu.append(&sep)?;
    menu.append(&exit_item)?;

    let icon = load_tray_icon()?;

    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("february — idle")
        .with_icon(icon)
        .build()?;

    let id_open = open_item.id().clone();
    let id_pause = pause_item.id().clone();
    let id_clip = clip_item.id().clone();
    let id_exit = exit_item.id().clone();

    // Menu clicks arrive on tray-icon's global receiver. Route them into
    // AppState so the engine (running on the tokio runtime) can react.
    {
        let state = Arc::clone(&state);
        let id_open = id_open.clone();
        let id_pause = id_pause.clone();
        let id_clip = id_clip.clone();
        let id_exit = id_exit.clone();
        std::thread::spawn(move || {
            let receiver = MenuEvent::receiver();
            while let Ok(event) = receiver.recv() {
                if event.id == id_exit {
                    state.request_shutdown();
                    // Give the engine a brief moment to see the shutdown
                    // flag before the process actually exits.
                    std::thread::sleep(std::time::Duration::from_millis(200));
                    std::process::exit(0);
                } else if event.id == id_clip {
                    let seconds = state.config.read().unwrap().default_clip_seconds;
                    let _ = state.cmd_tx.send(EngineCommand::SaveClip { seconds });
                } else if event.id == id_pause {
                    let currently_running = state.buffer_running.load(Ordering::SeqCst);
                    let cmd = if currently_running {
                        EngineCommand::PauseRecording
                    } else {
                        EngineCommand::ResumeRecording
                    };
                    let _ = state.cmd_tx.send(cmd);
                } else if event.id == id_open {
                    state.window_visible.store(true, Ordering::SeqCst);
                }
            }
        });
    }

    Ok(TrayHandle {
        _icon: tray,
        id_open,
        id_pause,
        id_clip,
        id_exit,
    })
}

fn load_tray_icon() -> Result<Icon> {
    let bytes = include_bytes!("../assets/tray_icon.png");
    let img = image::load_from_memory(bytes)?.into_rgba8();
    let (w, h) = img.dimensions();
    Ok(Icon::from_rgba(img.into_raw(), w, h)?)
}
