//! The frame cache: a looping video is decoded once, and the byte budget evicts the oldest frames.

use std::path::PathBuf;

use lobster_wallpaper::cursor::NoCursor;
use lobster_wallpaper::Engine;

fn combo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/wallpapers/combo")
}

/// Render one pass over the video at 12 frames per second.
fn one_pass(e: &mut Engine, frames: usize) {
    for i in 0..frames {
        e.tick(i as f64 / 12.0).expect("frame");
    }
}

#[test]
fn short_loop_stays_in_memory_after_first_pass() {
    let mut e = Engine::open(&combo(), 320, 200, Box::new(NoCursor)).unwrap();
    one_pass(&mut e, 48);
    assert_eq!(e.renderer.cache_len(), 48, "all 48 frames cached");
    let before = e.renderer.cache_bytes();
    one_pass(&mut e, 48); // second pass: nothing new to decode, the cache does not grow
    assert_eq!(e.renderer.cache_len(), 48);
    assert_eq!(e.renderer.cache_bytes(), before);
}

#[test]
fn budget_evicts_the_oldest_frames() {
    // A pack asking for an 8 MB cache (the minimum) cannot hold 48 frames at 640x360.
    let dir = std::env::temp_dir().join(format!("pw-cache-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::create_dir_all(dir.join("assets")).unwrap();
    std::fs::copy(combo().join("manifest.toml"), dir.join("manifest.toml")).unwrap();
    std::fs::write(dir.join("manifest.toml"), std::fs::read_to_string(combo().join("manifest.toml")).unwrap()
        .replace("fps = 30", "fps = 30\nframe_cache_mb = 8")).unwrap();
    std::fs::write(dir.join("main.lua"), "function on_frame(ctx) end").unwrap();
    std::fs::copy(combo().join("assets/DejaVuSansMono.ttf"), dir.join("assets/DejaVuSansMono.ttf")).unwrap();
    let frames = dir.join("assets/frames");
    std::fs::create_dir_all(&frames).unwrap();
    for e in std::fs::read_dir(combo().join("assets/frames")).unwrap().flatten() {
        std::fs::copy(e.path(), frames.join(e.file_name())).unwrap();
    }
    let mut e = Engine::open(&dir, 320, 200, Box::new(NoCursor)).unwrap();
    one_pass(&mut e, 48);
    assert!(e.renderer.cache_bytes() <= 8 * 1024 * 1024 + 320 * 200 * 4 * 16, "budget respected: {}", e.renderer.cache_bytes());
    assert!(e.renderer.cache_len() < 48, "old frames were evicted: {}", e.renderer.cache_len());
}
