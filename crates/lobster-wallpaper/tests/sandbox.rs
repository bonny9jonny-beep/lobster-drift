//! The guarantees authors can rely on, tested end to end: a bad script never takes the engine down.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use lobster_wallpaper::cursor::NoCursor;
use lobster_wallpaper::Engine;

fn make_pack(name: &str, script: &str, extra_manifest: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("pw-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("manifest.toml"), format!("[package]\nname = \"{name}\"\n{extra_manifest}")).unwrap();
    std::fs::write(dir.join("main.lua"), script).unwrap();
    dir
}

fn engine(dir: &Path) -> Engine {
    Engine::open(dir, 64, 48, Box::new(NoCursor)).expect("open pack")
}

#[test]
fn infinite_loop_is_stopped_within_the_budget() {
    let dir = make_pack("loop", "function on_frame(ctx) while true do end end", "[limits]\nframe_budget_ms = 30\n");
    let mut e = engine(&dir);
    let t0 = Instant::now();
    e.tick(0.0).expect("the engine survives");
    let took = t0.elapsed();
    assert!(took < Duration::from_millis(500), "frame took {took:?}");
    assert!(e.fault.as_deref().unwrap_or("").contains("budget"), "fault: {:?}", e.fault);
    // And it keeps running: the next frame is attempted too.
    e.tick(0.1).expect("still alive");
}

#[test]
fn memory_hog_is_stopped_by_the_memory_cap() {
    let dir = make_pack(
        "hog",
        "function on_frame(ctx) local t = {} for i = 1, 1e9 do t[i] = string.rep('x', 1000) end end",
        "[limits]\nmemory_mb = 8\nframe_budget_ms = 2000\n",
    );
    let mut e = engine(&dir);
    e.tick(0.0).expect("engine survives memory exhaustion");
    assert!(e.fault.is_some(), "expected a fault");
}

#[test]
fn script_error_draws_background_and_keeps_going() {
    let dir = make_pack(
        "err",
        "function on_frame(ctx) error('boom') end",
        "[background]\ncolor = \"#102030\"\n",
    );
    let mut e = engine(&dir);
    e.tick(0.0).expect("engine survives a script error");
    assert!(e.fault.as_deref().unwrap_or("").contains("boom"));
    let px = e.renderer.canvas().pixel(5, 5).unwrap();
    assert_eq!((px.red(), px.green(), px.blue()), (0x10, 0x20, 0x30), "background still drawn");
}

#[test]
fn dangerous_globals_are_removed() {
    let dir = make_pack(
        "sandbox",
        "function on_frame(ctx)\n  if io == nil and os == nil and package == nil and dofile == nil and load == nil then\n    draw.rect{x=0,y=0,w=64,h=48,color='#00ff00'}\n  end\nend\n",
        "",
    );
    let mut e = engine(&dir);
    e.tick(0.0).unwrap();
    assert!(e.fault.is_none(), "fault: {:?}", e.fault);
    let px = e.renderer.canvas().pixel(10, 10).unwrap();
    assert_eq!(px.green(), 255, "the script ran and drew");
}

#[test]
fn asset_paths_cannot_leave_the_pack() {
    let dir = make_pack("escape", "function on_frame(ctx) draw.sprite{file='../../etc/passwd', x=0, y=0} end", "");
    let mut e = engine(&dir);
    e.tick(0.0).unwrap();
    assert!(e.fault.as_deref().unwrap_or("").contains("inside the pack"), "fault: {:?}", e.fault);
}

#[test]
fn hot_reload_replaces_a_broken_script_with_a_fixed_one() {
    let dir = make_pack("reload", "function on_frame(ctx) error('v1 broken') end", "");
    let mut e = engine(&dir);
    e.tick(0.0).unwrap();
    assert!(e.fault.is_some());
    // Make sure the new mtime is newer than the stamp the engine remembers.
    std::thread::sleep(Duration::from_millis(1100));
    std::fs::write(dir.join("main.lua"), "function on_frame(ctx) draw.rect{x=0,y=0,w=64,h=48,color='#ff0000'} end").unwrap();
    assert!(e.check_reload(), "reload should be detected");
    e.tick(0.1).unwrap();
    assert!(e.fault.is_none(), "fault after fix: {:?}", e.fault);
    assert_eq!(e.renderer.canvas().pixel(3, 3).unwrap().red(), 255);
}

#[test]
fn broken_reload_keeps_the_last_good_script() {
    let dir = make_pack("keep", "function on_frame(ctx) draw.rect{x=0,y=0,w=64,h=48,color='#0000ff'} end", "");
    let mut e = engine(&dir);
    e.tick(0.0).unwrap();
    std::thread::sleep(Duration::from_millis(1100));
    std::fs::write(dir.join("manifest.toml"), "this is = not [valid toml").unwrap();
    assert!(e.check_reload());
    assert!(e.fault.as_deref().unwrap_or("").contains("not reloaded"));
    e.tick(0.1).unwrap();
    assert_eq!(e.renderer.canvas().pixel(3, 3).unwrap().blue(), 255, "last good frame still drawn");
}
