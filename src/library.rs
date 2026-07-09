//! Scans the output directory for saved clips and manages a thumbnail
//! cache (one PNG per clip, generated on demand via ffmpeg) so the
//! Library view can show a grid instead of a bare file list.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::SystemTime;

#[derive(Debug, Clone)]
pub struct ClipEntry {
    pub video_path: PathBuf,
    pub name: String,
    pub modified: SystemTime,
}

/// Lists .mp4 files in `output_dir`, newest first. Cheap — just a
/// directory read and a sort, safe to call every time the Library tab
/// is drawn.
pub fn list_clips(output_dir: &Path) -> Vec<ClipEntry> {
    let Ok(entries) = std::fs::read_dir(output_dir) else {
        return Vec::new();
    };

    let mut clips: Vec<ClipEntry> = entries
        .filter_map(|e| e.ok())
        .filter(|e| {
            e.path()
                .extension()
                .map(|ext| ext.eq_ignore_ascii_case("mp4"))
                .unwrap_or(false)
        })
        .filter_map(|e| {
            let path = e.path();
            let modified = e.metadata().ok()?.modified().ok()?;
            let name = path.file_stem()?.to_string_lossy().to_string();
            Some(ClipEntry {
                video_path: path,
                name,
                modified,
            })
        })
        .collect();

    clips.sort_by(|a, b| b.modified.cmp(&a.modified));
    clips
}

/// Where cached thumbnails live, independent of the clips output dir
/// so we never accidentally ship thumbnail files alongside clips.
pub fn thumbnail_cache_dir() -> PathBuf {
    let dir = dirs::cache_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("february")
        .join("thumbnails");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

pub fn thumbnail_path_for(video_path: &Path) -> PathBuf {
    // Hash-free, human-debuggable: reuse the clip's file stem. Clip
    // filenames already contain a timestamp so collisions aren't a
    // practical concern here.
    let stem = video_path
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_else(|| "clip".to_string());
    thumbnail_cache_dir().join(format!("{stem}.png"))
}

/// Blocking — grabs one frame ~1s into the clip via ffmpeg and writes
/// it as a PNG. Meant to be called from a background thread, never
/// from the UI thread (a single call can take ~100-300ms).
pub fn generate_thumbnail(ffmpeg_path: &str, video_path: &Path, out_path: &Path) -> bool {
    if let Some(parent) = out_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }

    let status = Command::new(ffmpeg_path)
        .args([
            "-y",
            "-ss",
            "00:00:01",
            "-i",
            &video_path.to_string_lossy(),
            "-frames:v",
            "1",
            &out_path.to_string_lossy(),
        ])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();

    matches!(status, Ok(s) if s.success()) && out_path.exists()
}

/// Opens a clip with the OS default video player.
pub fn open_with_default_player(path: &Path) {
    #[cfg(windows)]
    {
        let _ = Command::new("cmd")
            .args(["/C", "start", "", &path.to_string_lossy()])
            .spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new("xdg-open").arg(path).spawn();
    }
}

/// Opens the folder containing clips in the OS file explorer.
pub fn open_containing_folder(dir: &Path) {
    #[cfg(windows)]
    {
        let _ = Command::new("explorer").arg(dir).spawn();
    }
    #[cfg(not(windows))]
    {
        let _ = Command::new("xdg-open").arg(dir).spawn();
    }
}
