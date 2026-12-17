//! The asciieye pack must turn the pointer the way the eye looks: cursor right → pupil right,
//! cursor up → pupil up. The chain under test: driftwm `cursor` (screen pixels, Y down) → the
//! pack's Lua (`main.lua`) → `eye.rs` → the rendered canvas.
//!
//! The pupil is the iris centre, which the eye draws blank: a cell whose pixel is exactly the
//! background colour. We measure the centroid of those pixels near the middle of the screen.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use lobster_wallpaper::cursor::{CursorSource, Pointer};
use lobster_wallpaper::Engine;

const W: u32 = 1280;
const H: u32 = 800;
/// Background of the asciieye pack (`#030305`).
const BG: (u8, u8, u8) = (3, 3, 5);

struct Shared(Arc<Mutex<Option<Pointer>>>);

impl CursorSource for Shared {
    fn sample(&mut self) -> Option<Pointer> {
        *self.0.lock().unwrap()
    }
}

/// A copy of the pack with blinking and the ink glitch switched off, so the measurement is steady.
fn steady_pack(src: &Path, dst: &Path) {
    std::fs::create_dir_all(dst.join("assets")).unwrap();
    for f in ["manifest.toml", "main.lua", "LICENSE.asciieye"] {
        std::fs::copy(src.join(f), dst.join(f)).unwrap();
    }
    std::fs::copy(src.join("assets/DejaVuSansMono.ttf"), dst.join("assets/DejaVuSansMono.ttf")).unwrap();
    let manifest = std::fs::read_to_string(dst.join("manifest.toml")).unwrap().replace("glitch = true", "glitch = false");
    std::fs::write(dst.join("manifest.toml"), manifest).unwrap();
    let lua = std::fs::read_to_string(dst.join("main.lua"))
        .unwrap()
        .replace("s.blink_at = 1.5", "s.blink_at = 1e9");
    std::fs::write(dst.join("main.lua"), lua).unwrap();
}

/// Centroid (x, y) in pixels of the blank cells inside a disc around the screen centre.
fn pupil_centroid(eng: &Engine) -> (f32, f32) {
    let canvas = eng.renderer.canvas();
    let (cx, cy, radius) = (W as f32 / 2.0, H as f32 / 2.0, 110.0f32);
    let (mut sx, mut sy, mut n) = (0.0f64, 0.0f64, 0usize);
    for y in 0..H {
        for x in 0..W {
            let (dx, dy) = (x as f32 - cx, y as f32 - cy);
            if dx * dx + dy * dy > radius * radius {
                continue;
            }
            let p = canvas.pixels()[(y * W + x) as usize];
            if (p.red(), p.green(), p.blue()) == BG {
                sx += x as f64;
                sy += y as f64;
                n += 1;
            }
        }
    }
    assert!(n > 200, "the pupil should be visible in the centre (found {n} blank pixels)");
    ((sx / n as f64) as f32, (sy / n as f64) as f32)
}

/// Run the eye with the pointer held at `at` until the spring has settled, then measure.
fn settled_centroid(pack: &Path, at: Pointer) -> (f32, f32) {
    let slot = Arc::new(Mutex::new(Some(at)));
    let mut eng = Engine::open(pack, W, H, Box::new(Shared(Arc::clone(&slot)))).expect("open the pack");
    for i in 0..150 {
        eng.tick(i as f64 / 30.0).expect("tick");
    }
    assert!(eng.fault.is_none(), "the pack faulted: {:?}", eng.fault);
    pupil_centroid(&eng)
}

#[test]
fn cursor_direction_moves_the_pupil_the_same_way() {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/wallpapers/asciieye");
    let tmp = std::env::temp_dir().join(format!("asciieye-axes-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    steady_pack(&src, &tmp);

    // driftwm reports the pointer in screen pixels with Y pointing down (`driftwm msg cursor`).
    let centre = settled_centroid(&tmp, Pointer { x: W as f32 / 2.0, y: H as f32 / 2.0 });
    let right = settled_centroid(&tmp, Pointer { x: W as f32 * 0.9, y: H as f32 / 2.0 });
    let left = settled_centroid(&tmp, Pointer { x: W as f32 * 0.1, y: H as f32 / 2.0 });
    let up = settled_centroid(&tmp, Pointer { x: W as f32 / 2.0, y: H as f32 * 0.1 });
    let down = settled_centroid(&tmp, Pointer { x: W as f32 / 2.0, y: H as f32 * 0.9 });
    let _ = std::fs::remove_dir_all(&tmp);

    eprintln!("centre {centre:?} right {right:?} left {left:?} up {up:?} down {down:?}");
    assert!(right.0 > centre.0 + 2.0, "cursor right must move the pupil right: {centre:?} -> {right:?}");
    assert!(left.0 < centre.0 - 2.0, "cursor left must move the pupil left: {centre:?} -> {left:?}");
    assert!(up.1 < centre.1 - 2.0, "cursor up must move the pupil up (screen Y grows downward): {centre:?} -> {up:?}");
    assert!(down.1 > centre.1 + 2.0, "cursor down must move the pupil down: {centre:?} -> {down:?}");
}
