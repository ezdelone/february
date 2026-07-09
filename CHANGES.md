# What changed in this update

1. **Records even with no game open.** New `capture_mode` setting,
   default `Always` — the buffer fills continuously like EaseUS/Medal's
   desktop-capture mode. `GameOnly` mode (the old behavior) is still
   available as a toggle in the Capture tab if you ever want the lower
   resource use of only recording while a whitelisted game is focused.

2. **No black bars, unchanged.** This was already correct: capture uses
   `gdigrab`, which grabs the literal desktop framebuffer *after* your
   AMD panel scaling has been applied — i.e. exactly what your monitor
   shows. Nothing needed to change here.

3. **Default encoder switched to AMD (`h264_amf`)** since you're on
   AMD, not NVIDIA. Configurable via `hw_encoder` in config.toml if
   you ever change hardware.

4. **New sidebar UI** — Capture / My Library navigation, dark theme,
   status dot, styled cards, closer to the EaseUS RecExperts look you
   pointed to.

5. **New Library tab** — scans your output folder for saved clips,
   generates a thumbnail per clip via ffmpeg (cached, generated on a
   background thread so the UI never freezes), shows them in a grid,
   click "Play" to open with your default video player, "Open Folder"
   jumps to the folder in Explorer.

## Still not implemented (from the original architecture doc)
Built-in editor (trim/cut/speed ramps/crop), multi-track audio
separation, Discord/clipboard one-click share, and the zero-copy
GPU capture pipeline (still using the FFmpeg/gdigrab placeholder).
