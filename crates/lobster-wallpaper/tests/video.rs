//! The video background: lobster-video (a separate decoder process) feeds frames to the engine.

use std::time::{Duration, Instant};

use lobster_common::video::VideoStream;

#[test]
fn decoder_announces_frames() {
    // The decoder is looked up next to the running program, else on PATH: from a test binary
    // (in target/debug/deps) that is the target/debug folder, so put it on PATH.
    let debug = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/debug");
    let path = std::env::var_os("PATH").unwrap_or_default();
    let joined = std::env::join_paths(std::iter::once(debug).chain(std::env::split_paths(&path))).unwrap();
    std::env::set_var("PATH", joined);
    let clip = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../examples/wallpapers/video-loop/assets/loop.mp4");
    let mut s = VideoStream::open(&clip, 640, 360, false).expect("decoder starts");
    let deadline = Instant::now() + Duration::from_secs(3);
    let mut got = None;
    while Instant::now() < deadline && got.is_none() {
        s.pump();
        got = s.take_due(Instant::now());
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(got.is_some(), "no frame within 3 s");
}
