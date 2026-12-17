//! Scriptable live wallpapers for Lobster Drift.
//!
//! A wallpaper is a *pack*: a folder with `manifest.toml`, a Lua script and assets. The script
//! describes what to draw each frame through `draw.*` and `background.*`; the engine renders it
//! with tiny-skia and fontdue, reloads it when files change, and contains its faults.
//!
//! * [`pack`]: manifest, asset paths, change detection.
//! * [`script`]: the Lua sandbox (time budget, memory cap, no files, no code loading).
//! * [`api`]: the functions wallpaper authors call.
//! * `render`: pixels.
//! * `eye`: the procedural gothic eye (ported from excepterr/asciieye, MIT).
//! * `cursor`: pointer providers (none, a file, driftwm's IPC).
//! * `engine`: the frame loop tying it together.
//! * `present`: the Wayland presenter (background layer, shared-memory buffers).

pub mod api;
pub mod cursor;
pub mod draw;
pub mod eye;
pub mod engine;
pub mod present;
pub mod pack;
pub mod render;
pub mod script;

pub use engine::Engine;
pub use pack::Pack;
