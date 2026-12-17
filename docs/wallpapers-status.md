# lobster-wallpaper: status

Done and tested:
* the pack format (`manifest.toml`, Lua script, assets) and its validation;
* the Lua sandbox: time budget per frame, memory cap, safe libraries only, no files or code loading;
* the draw API (`draw.*`, `background.*`), layers, glitch, sprites, video frames;
* the frame cache: decoded pictures within a byte budget (`frame_cache_mb`), so a short loop is
  decoded once and then served from memory; the oldest frames are evicted first;
* hot reload, with the last good pack kept on a broken save;
* fault isolation: script errors, time budget, memory cap, panics;
* cursor providers: driftwm IPC, file, fixed; the driftwm mapping was checked live, before and
  after panning the canvas;
* the Wayland presenter: layer-shell surface on the background layer, two `wl_shm` buffers in a
  memfd, the frame copied straight in (format `Xbgr8888`, falling back to `Abgr8888`);
* the Lobster Drift integration: `wallpaper_pack` in the config, `lobsterd` starts and restarts the
  presenter, Lobster Drift's own wallpaper is skipped while a pack is set;
* the `check`, `render`, `run` and `present` commands, three example packs, 17 tests.

Live results (driftwm 0.21.1 nested under Xvfb):
* the `combo` pack shows on the desktop, the Lobster Drift bar and widgets stay on top;
* started through `lobsterd`, the presenter is one process, and Lobster Drift's background layer is absent;
* release build, 1280x800: eye 3.3 ms per frame, ascii-eye 4.2 ms, combo 18 ms with PNG output,
  and about a third of a core for `combo` at 30 fps presented.

Not done / limits:
* one output only; multi-output needs one presenter per output and the output origin in the IPC;
* only driftwm has been tested live; wlroots compositors should work but are unverified;
* frame pacing uses timers, not `wl_surface.frame` callbacks;
* the `combo` cache holds 48 frames at 640x360 (about 44 MB), which is the default budget.
