# Wallpaper packs: write your own live wallpaper

A wallpaper is a folder. It has a manifest, a Lua script, and any assets the script uses.
You do not need Rust or a rebuild: save the folder, and the running wallpaper reloads it.

```
my-wallpaper/
  manifest.toml      what the pack is, its settings, background and limits
  main.lua           on_init(ctx) once, on_frame(ctx) every frame
  assets/            PNG sprites, PNG frame folders, TTF fonts
```

Try the examples in `examples/wallpapers/`:

```sh
lobster-wallpaper check  examples/wallpapers/eye --size 1920x1080
lobster-wallpaper render examples/wallpapers/combo --size 1280x800 --frames 60 --out-dir /tmp/frames --cursor 900,300
lobster-wallpaper run    examples/wallpapers/ascii-eye --size 1920x1080 --out-file /tmp/wallpaper.png --driftwm
```

`run` keeps going and rewrites `--out-file` each frame. It reloads the pack when any file in the
folder changes, so you can edit `main.lua` and watch the result.

## manifest.toml

```toml
[package]                 # required
name = "my-wallpaper"
version = "1.0.0"
author = "you"
description = "What it does"

[script]
entry = "main.lua"        # default

[background]              # default background; the script may change it per frame
kind = "color"            # "color" (default), "image" or "frames"
color = "#0a0a12"         # for "color"
file = "assets/bg.png"    # for "image"
dir = "assets/frames"     # for "frames": a folder of PNGs, played in name order
fps = 24                  # for "frames"

[assets]
font = "assets/DejaVuSansMono.ttf"   # needed for draw.text and draw.ascii

[settings]                # your own values; the user can change them; see ctx.settings
radius = 150
glitch = true

[limits]                  # clamped to safe ranges by the engine
fps = 30                  # 1..60: how often to render
frame_budget_ms = 50      # 1..200: time one on_frame may take
memory_mb = 32            # 4..256: Lua heap cap
```

All asset paths are relative to the pack folder. Absolute paths, `..`, and symlinks that point
outside the folder are refused.

## main.lua

```lua
function on_init(ctx)          -- optional, runs once before the first frame
  ctx.state.count = 0
end

function on_frame(ctx)         -- runs every frame
  ctx.state.count = ctx.state.count + 1
  draw.circle{ x = ctx.width / 2, y = ctx.height / 2, r = 40, color = "#ffffff" }
end
```

### ctx

| field | meaning |
| --- | --- |
| `ctx.time` | seconds since the wallpaper started |
| `ctx.dt` | seconds since the last frame |
| `ctx.frame` | frame counter |
| `ctx.width`, `ctx.height` | size of the wallpaper in pixels |
| `ctx.cursor.x`, `ctx.cursor.y` | pointer position in wallpaper pixels |
| `ctx.cursor.visible` | `false` when the pointer position is unknown |
| `ctx.state` | a table kept between frames (reset on reload) |
| `ctx.settings` | the `[settings]` table from the manifest |

### Colours

Strings: `"#rgb"`, `"#rrggbb"`, `"#rrggbbaa"`. Every drawing call also takes `alpha` (0 to 1).

### draw: shapes and text

Every call takes `z` (default 0): higher layers draw on top. Equal layers draw in call order.

| call | arguments |
| --- | --- |
| `draw.rect{x, y, w, h, radius?, color?, alpha?, z?}` | rounded rectangle |
| `draw.circle{x, y, r, color?, alpha?, z?}` | disc |
| `draw.text{x, y, text, size?, color?, alpha?, z?}` | proportional text, `size` in pixels |
| `draw.ascii{x, y, cell?, rows, color?, glitch?, z?}` | monospace text grid; `rows` is a table of strings |
| `draw.sprite{file, x, y, w?, h?, rot?, scale?, alpha?, z?}` | PNG centred on `(x, y)`; `rot` in degrees |
| `draw.hash(a, b)` | deterministic number in 0..1 for the same integers |

`draw.ascii` glitch: `glitch = { intensity = 0.2, shift = 4, split = 0, seed = 0 }`.
`intensity` is the fraction of rows that shift (0..1), `shift` the maximum shift in pixels,
`split` the red/blue chromatic offset. Change `seed` over time to move the glitch.

### background: the picture behind everything

| call | effect |
| --- | --- |
| `background.color("#101018")` | solid colour |
| `background.image{file = "assets/bg.png"}` | a picture, covering the screen |
| `background.frames{dir = "assets/frames", fps = 24}` | a looping folder of PNG frames (the video) |
| `background.pan{x = 10, y = 0}` | move the background picture, in pixels, from now on |

Frames are decoded one at a time, so a long video does not hold every frame in memory.

### Sandbox

The script runs in Lua 5.4 with only the table, string, math, coroutine and utf8 libraries.
There is no `io`, `os`, `package`, `require`, `load`, `dofile`, or `print`. Files are reached only
through the asset calls above.

## What happens when something goes wrong

| problem | what you see |
| --- | --- |
| a Lua error in `on_frame` | that frame draws only the background; the error is printed once; the wallpaper keeps running |
| an infinite loop or a slow frame | stopped after `frame_budget_ms`; the next frame runs as usual |
| too much memory | stopped at `memory_mb`; a Lua error as above |
| a broken `manifest.toml` on save | the last good pack keeps running; the error is printed |
| a missing asset | a Lua error or a background error, as above |

Nothing a pack does can take the desktop down: a panic inside the frame is caught, and the script
is dropped until its next save.

## Cursor

Wallpapers sit in the background layer, which does not receive pointer events. The pointer comes
from a provider:

* `--driftwm`: driftwm's IPC (`Cursor` request), in screen pixels. Works while the canvas is
  panned and zoomed, because the pointer is reported on the output.
* `--cursor-file FILE`: a file holding `x y 1` (visible) or `x y 0` (hidden), written by any tool.
* `--cursor X,Y`: a fixed position, for rendering tests.

With no provider, `ctx.cursor.visible` is false. Scripts should handle that case, as the examples do.

## Examples

* **eye**: a procedural eye. The iris follows the pointer and the lids blink. No assets.
* **ascii-eye**: an ASCII eye built each frame from the pointer. Fast movement and bursts make the
  rows shift and split. Uses a font from `assets/`.
* **combo**: a looping video (48 PNG frames), a gentle sway of the background, a breathing glow with
  transparency, an ASCII eye on top, and a caption.

## Working on a pack

1. `lobster-wallpaper check <pack>`: loads the pack, runs one frame, reports the first fault.
2. `lobster-wallpaper render <pack> --frames 60 --out-dir /tmp/f --cursor 900,300`: writes PNG frames
   you can inspect.
3. `lobster-wallpaper run <pack> --out-file /tmp/w.png`: keeps running and reloads on save.

## Using a pack in Lobster Drift

Set the pack folder in `~/.config/lobster/config.json` (absolute path):

```json
{ "wallpaper_pack": "/home/you/wallpapers/ascii-eye" }
```

`lobsterd` starts `lobster-wallpaper present` with it and switches packs when the setting changes
(within about two seconds). Lobster Drift's own wallpaper layer is not created while a pack is set; restart
`lobsterd` once after you first set the path. On driftwm, the compositor's built-in dot grid hides the
background layer, so `deploy/lobster-drift.toml` sets `[background] type = "none"`.

The presenter puts the frame on the background layer (`wlr-layer-shell`) through two shared-memory
buffers. Each frame is copied straight into a free buffer, with no PNG in between.

Under driftwm the pointer is reported in screen pixels (the wallpaper is fixed to the screen), and
that stays true when the canvas is panned: the `Cursor` reply was checked against the physical
pointer before and after a camera move.

## Status

Done and tested: the pack format, the sandbox, the draw API, hot reload, fault isolation, the
frame cache (a short loop stays in memory), the Wayland presenter, and the Lobster Drift integration. Run
`lobster-wallpaper check` and `render` to iterate without a desktop, `present` to show a pack.

Measured on this virtual machine (one vCPU): the `combo` pack at 30 frames a second takes about a
third of a core. Lower `fps` in `[limits]` for video-heavy packs.

Limits: one output (the compositor picks it); the pointer origin of a second output is not part of
driftwm's IPC yet; only driftwm has been tested live. See `docs/wallpapers-status.md`.
