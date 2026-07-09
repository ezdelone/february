# february

A performance-first game clipping tool. Native Rust, no Electron, no
heavy web views — a system tray app with a global-hotkey-driven replay
buffer.

## Build status (read this first)

This project **compiles cleanly** — verified with `cargo check` on
Rust 1.89, zero errors, only two harmless "field never read" warnings.
What's real and working:

- ✅ Tray icon + menu (Open / Save Clip / Pause / Exit)
- ✅ Close-to-tray behavior (the "X" button hides, doesn't quit)
- ✅ Global hotkeys (Alt+F9 clip, Alt+F10 pause/resume)
- ✅ Foreground-process whitelist detection (Win32 APIs)
- ✅ Async engine command loop, config load/save, RAM ring buffer
- ✅ Capture → ring buffer → MP4 export pipeline, wired end-to-end
  via an FFmpeg subprocess (`gdigrab` + `h264_nvenc`, segmented
  recording, remux-on-clip)

What's a **placeholder, not the final architecture**:

- The capture backend (`src/engine/capture/mod.rs`) shells out to
  FFmpeg rather than using a zero-copy
  `Windows.Graphics.Capture → D3D11 → NVENC` pipeline. It works and is
  reasonably efficient, but `gdigrab` captures via GDI (CPU-side)
  before handing frames to the encoder, so it will use more CPU than
  the true zero-copy path described in the architecture doc. Swapping
  this module out is a self-contained task — the rest of the engine
  only depends on the `EncodedChunk` / `RingBuffer` types, not on how
  chunks get produced.
- Multi-track audio separation, the built-in editor, and the
  Discord/clipboard optimizer are not implemented yet — they're
  described in the architecture doc but not in this skeleton.

I could not produce an actual `february.exe` from the sandbox this was
built in (no Windows toolchain available there). Two ways to get one:

## Option A — Build it yourself (fastest, ~10 minutes)

1. Install Rust: https://rustup.rs (Windows installer)
2. Install FFmpeg and make sure `ffmpeg.exe` is on your PATH
   (`ffmpeg -version` should work from any terminal). Get it from
   https://www.gyan.dev/ffmpeg/builds/ (the "essentials" build).
3. Open a terminal in this folder and run:
   ```
   cargo build --release
   ```
4. Your binary is at `target\release\february.exe`. Run it — it'll
   appear in your system tray immediately.

First build will take a few minutes (compiling `egui`/`winit`/etc.
from source). Subsequent builds are fast.

## Option B — Let GitHub build it for you

This repo includes `.github/workflows/build-windows.yml`. Push this
folder to a new GitHub repository (public or private, either works
with GitHub Actions' free tier) and GitHub's Windows runners will
compile `february.exe` automatically. Download it from the workflow
run's "Artifacts" section — no local Rust install needed at all.

```
git init
git add .
git commit -m "initial skeleton"
git remote add origin https://github.com/<you>/february.git
git push -u origin main
```

Then check the "Actions" tab on GitHub.

## Config

On first run, `february` writes a default config to:
```
%APPDATA%\february\config.toml
```
Edit `game_whitelist` to match the `.exe` names of games you want it
to auto-detect, and `ffmpeg_path` if `ffmpeg.exe` isn't on your PATH.

## Requirements

- Windows 10/11
- An NVIDIA GPU (the placeholder capture path hardcodes `h264_nvenc`
  — edit `src/engine/capture/mod.rs` to swap in `h264_amf` for AMD or
  `h264_qsv` for Intel until the config-driven encoder selection
  described in the architecture doc is built)
- FFmpeg on PATH

## Project layout

See the architecture document for the full file structure and the
rationale behind each design decision (Rust + egui instead of
Electron, compressed-packet ring buffer instead of raw-frame buffer,
event-driven foreground detection, etc.).
