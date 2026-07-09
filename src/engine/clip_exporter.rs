use std::path::PathBuf;
use std::sync::Arc;
use anyhow::{Context, Result};
use chrono::Local;
use tokio::process::Command;

use crate::app_state::AppState;
use crate::engine::ring_buffer::RingBuffer;

/// Pulls the last `seconds` of buffered segments, concatenates them,
/// and remuxes into a standalone MP4 via FFmpeg's concat demuxer.
/// Segments are stored as MPEG-TS chunks specifically because TS
/// concatenates cleanly at the byte level for this simple pipeline;
/// a production version would concat properly aligned encoder output
/// instead of round-tripping through disk.
pub async fn export_last_n_seconds(
    ring: &Arc<RingBuffer>,
    seconds: u32,
    state: &Arc<AppState>,
) -> Result<PathBuf> {
    let chunks = ring.snapshot_last(seconds);
    if chunks.is_empty() {
        anyhow::bail!("replay buffer is empty — nothing to clip yet");
    }

    let cfg = state.config.read().unwrap().clone();
    std::fs::create_dir_all(&cfg.output_dir)?;

    let work_dir = std::env::temp_dir().join(format!(
        "february_export_{}",
        Local::now().format("%Y%m%d_%H%M%S_%f")
    ));
    std::fs::create_dir_all(&work_dir)?;

    // Write the raw TS chunks to disk and concatenate them into one
    // intermediate .ts file (simple byte concatenation is valid for TS).
    let concat_path = work_dir.join("combined.ts");
    {
        use std::io::Write;
        let mut out = std::fs::File::create(&concat_path)?;
        for chunk in &chunks {
            out.write_all(&chunk.data)?;
        }
    }

    let filename = format!("clip_{}.mp4", Local::now().format("%Y-%m-%d_%H-%M-%S"));
    let output_path = cfg.output_dir.join(&filename);

    // Remux (no re-encode) into MP4 — fast, lossless, cheap on CPU.
    let status = Command::new(&cfg.ffmpeg_path)
        .args([
            "-y",
            "-i",
            concat_path.to_str().context("bad path encoding")?,
            "-c",
            "copy",
            output_path.to_str().context("bad path encoding")?,
        ])
        .status()
        .await
        .context("failed to launch ffmpeg for clip export")?;

    let _ = std::fs::remove_dir_all(&work_dir);

    if !status.success() {
        anyhow::bail!("ffmpeg exited with failure while exporting clip");
    }

    Ok(output_path)
}
