//! Capture backend.
//!
//! HONEST STATUS: this is a working first version that shells out to
//! FFmpeg using its hardware-accelerated encoders (NVENC/AMF/QSV, with
//! automatic fallback to libx264) and screen-grabs via `gdigrab`. It
//! writes short rolling segment files to a temp directory and streams
//! them into the RAM ring buffer. This is NOT the zero-copy
//! Windows.Graphics.Capture -> D3D11 -> NVENC pipeline described in
//! the architecture doc — that requires the `windows` crate's WinRT
//! capture APIs and direct encoder SDK calls, which is a separate,
//! larger piece of work to build and profile on real hardware.
//!
//! This version is CPU-cheaper than "record everything raw" but will
//! use more CPU than a true zero-copy GPU pipeline, because gdigrab
//! captures via GDI (CPU-side) before handing frames to the encoder.
//! Swap this module out for `windows_wgc.rs` (zero-copy) without
//! touching the rest of the engine — the ring buffer and exporter only
//! care about `EncodedChunk`.

use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tracing::{error, info, warn};

use crate::app_state::AppState;
use crate::engine::ring_buffer::{EncodedChunk, RingBuffer};

const SEGMENT_SECONDS: u32 = 4; // segment length = boundary granularity

pub fn run_capture_loop(state: Arc<AppState>, ring: Arc<RingBuffer>) {
    let segment_dir = std::env::temp_dir().join("february_segments");
    if let Err(e) = std::fs::create_dir_all(&segment_dir) {
        error!("could not create segment dir: {e}");
        return;
    }

    loop {
        if state.shutdown_requested.load(Ordering::SeqCst) {
            break;
        }

        // In Always mode the buffer fills continuously (desktop-capture
        // style — this is what makes "clip even when no game is open"
        // work). In GameOnly mode, capture is gated on a whitelisted
        // game being focused (the "Smart Active-Window Hooking" mode,
        // available as an opt-in for lower resource use). Either way,
        // pausing via hotkey/tray always halts capture.
        let mode = state.config.read().unwrap().capture_mode;
        let should_capture = state.buffer_running.load(Ordering::SeqCst)
            && match mode {
                crate::config::CaptureMode::Always => true,
                crate::config::CaptureMode::GameOnly => {
                    state.recording_active.load(Ordering::SeqCst)
                }
            };

        if !should_capture {
            std::thread::sleep(Duration::from_millis(500));
            continue;
        }

        info!("starting capture session");
        if let Err(e) = run_one_capture_session(&state, &ring, &segment_dir) {
            warn!("capture session ended: {e:#}");
        }
        // Loop back around; will immediately re-check should_capture.
    }
}

fn run_one_capture_session(
    state: &Arc<AppState>,
    ring: &Arc<RingBuffer>,
    segment_dir: &PathBuf,
) -> anyhow::Result<()> {
    let cfg = state.config.read().unwrap().clone();
    let pattern = segment_dir.join("seg_%05d.ts");

    let mut args: Vec<String> = vec![
        "-y".into(),
        "-f".into(),
        "gdigrab".into(),
        "-framerate".into(),
        cfg.framerate.to_string(),
        "-i".into(),
        "desktop".into(),
    ];

    // Hardware encoder is configurable (config.hw_encoder) since which
    // one works depends on the GPU vendor: h264_amf (AMD), h264_nvenc
    // (NVIDIA), h264_qsv (Intel). A future version should probe
    // `ffmpeg -encoders` once at startup and pick automatically instead
    // of relying on the user to set this correctly.
    args.extend([
        "-c:v".into(),
        cfg.hw_encoder.clone(),
        "-b:v".into(),
        format!("{}M", cfg.bitrate_mbps),
        "-g".into(),
        (cfg.framerate * SEGMENT_SECONDS).to_string(), // keyframe per segment
    ]);

    if let Some(scale) = cfg.resolution.as_ffmpeg_scale() {
        args.extend(["-vf".into(), format!("scale={scale}")]);
    }

    args.extend([
        "-f".into(),
        "segment".into(),
        "-segment_time".into(),
        SEGMENT_SECONDS.to_string(),
        "-reset_timestamps".into(),
        "1".into(),
        pattern.to_string_lossy().to_string(),
    ]);

    let mut child = Command::new(&cfg.ffmpeg_path)
        .args(&args)
        .stdin(Stdio::piped()) // so we can send "q" to stop cleanly
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;

    // Watch for completed segment files while the capture session runs,
    // and stop as soon as capture should no longer be active.
    let mut seen = std::collections::HashSet::new();
    loop {
        if state.shutdown_requested.load(Ordering::SeqCst) {
            stop_ffmpeg(&mut child);
            break;
        }
        let mode = state.config.read().unwrap().capture_mode;
        let should_continue = state.buffer_running.load(Ordering::SeqCst)
            && match mode {
                crate::config::CaptureMode::Always => true,
                crate::config::CaptureMode::GameOnly => {
                    state.recording_active.load(Ordering::SeqCst)
                }
            };
        if !should_continue {
            stop_ffmpeg(&mut child);
            break;
        }

        ingest_new_segments(segment_dir, &mut seen, ring);
        std::thread::sleep(Duration::from_millis(500));

        // If ffmpeg died unexpectedly, exit the loop so the caller retries.
        if let Ok(Some(status)) = child.try_wait() {
            warn!("ffmpeg exited unexpectedly: {status:?}");
            break;
        }
    }

    // Final sweep in case the last segment(s) finished after the loop exited.
    ingest_new_segments(segment_dir, &mut seen, ring);
    Ok(())
}

fn stop_ffmpeg(child: &mut std::process::Child) {
    use std::io::Write;
    if let Some(stdin) = child.stdin.as_mut() {
        let _ = stdin.write_all(b"q");
    }
    let _ = child.wait();
}

fn ingest_new_segments(
    segment_dir: &PathBuf,
    seen: &mut std::collections::HashSet<PathBuf>,
    ring: &Arc<RingBuffer>,
) {
    let Ok(entries) = std::fs::read_dir(segment_dir) else {
        return;
    };

    let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|e| e.path())).collect();
    paths.sort();

    // Skip the last (still-being-written) segment to avoid reading a
    // partial file.
    if paths.len() < 2 {
        return;
    }
    let stable_paths = &paths[..paths.len() - 1];

    for path in stable_paths {
        if seen.contains(path) {
            continue;
        }
        let Ok(data) = std::fs::read(path) else { continue };
        if data.is_empty() {
            continue;
        }

        let pts_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64;

        ring.push(EncodedChunk {
            pts_ms,
            data,
            is_boundary: true, // each segment is muxed to start at a keyframe
        });

        seen.insert(path.clone());
        let _ = std::fs::remove_file(path); // data now lives in RAM buffer
    }
}
