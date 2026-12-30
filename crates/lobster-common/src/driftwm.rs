//! driftwm's IPC (docs/ipc.md in the driftwm repository): line-delimited JSON on a Unix socket.
//!
//! * `state()` asks for one snapshot: camera, zoom, the window list and each output's viewport.
//! * `watch(wake)` keeps a `Subscribe` connection open on a background thread. driftwm then sends
//!   a whole-state snapshot per change, and this module calls `wake` only when the snapshot
//!   differs from the last one, so an idle canvas costs nothing.
//! * `set_camera`, `focus` and `pan_to_activated` send commands on their own short connections.
//!
//! Coordinates are driftwm's: positions are window centres and the camera is a centre, both on a
//! canvas where Y points up. Sizes are the visual frame (client content plus title bar).

use std::env;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, Once};
use std::time::Instant;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ColorSettings {
    pub saturation: f32,
    pub contrast: f32,
    pub gamma: f32,
    pub dither: bool,
    pub sdr_white: f32,
    pub color_space: String,
}

impl Default for ColorSettings {
    fn default() -> Self {
        Self {
            saturation: 1.08,
            contrast: 1.04,
            gamma: 1.0,
            dither: true,
            sdr_white: 1.0,
            color_space: "srgb".into(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct PhysicsSettings {
    pub enabled: bool,
    pub restitution: f32,
    pub damping: f32,
    pub gap: f32,
}

impl Default for PhysicsSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            restitution: 0.35,
            damping: 6.0,
            gap: 8.0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct ShaderSettings {
    pub mode: String,
    pub intensity: f32,
}

impl Default for ShaderSettings {
    fn default() -> Self {
        Self {
            mode: "none".into(),
            intensity: 0.35,
        }
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct EffectsState {
    pub color: ColorSettings,
    pub physics: PhysicsSettings,
    pub shader: ShaderSettings,
}

fn color_request(settings: &ColorSettings) -> Result<String, String> {
    if !matches!(settings.color_space.as_str(), "srgb" | "dci_p3") {
        return Err(format!("unknown driftwm color space: {}", settings.color_space));
    }
    Ok(serde_json::json!({"set_color": settings}).to_string())
}

fn physics_request(settings: &PhysicsSettings) -> String {
    serde_json::json!({"set_physics": settings}).to_string()
}

fn shader_request(settings: &ShaderSettings) -> Result<String, String> {
    if !matches!(settings.mode.as_str(), "none" | "wobbly" | "bubble" | "crisp_sdr") {
        return Err(format!("unknown driftwm shader mode: {}", settings.mode));
    }
    Ok(serde_json::json!({"set_shader": settings}).to_string())
}

pub fn set_color(settings: &ColorSettings) -> Result<(), String> {
    request(&color_request(settings)?).map(|_| ())
}

pub fn set_physics(settings: &PhysicsSettings) -> Result<(), String> {
    request(&physics_request(settings)).map(|_| ())
}

pub fn set_shader(settings: &ShaderSettings) -> Result<(), String> {
    request(&shader_request(settings)?).map(|_| ())
}

fn effect_state_from(v: &Value) -> Option<EffectsState> {
    let state = v.get("effect_state").or_else(|| v.get("Ok").and_then(|ok| ok.get("effect_state")))?;
    serde_json::from_value(state.clone()).ok()
}

pub fn effect_state() -> Result<EffectsState, String> {
    let value = request("\"get_state\"")?;
    effect_state_from(&value).ok_or_else(|| "missing driftwm effect_state".to_string())
}

pub fn apply_effects(settings: &EffectsState) -> Result<(), String> {
    set_color(&settings.color)?;
    set_physics(&settings.physics)?;
    set_shader(&settings.shader)
}

/// One snapshot of the compositor, as `driftwm msg state` reports it.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct State {
    /// Camera of the focused output (centre, Y up).
    pub camera: [f64; 2],
    pub zoom: f64,
    pub windows: Vec<Window>,
    /// Canvas windows only: fullscreen and screen-pinned windows are listed in their own arrays.
    pub fullscreen: Vec<Fullscreen>,
    pub pinned: Vec<Pinned>,
    /// Layer surfaces placed on the canvas (widgets), as rule coordinates.
    pub canvas_layers: Vec<CanvasLayer>,
    pub outputs: Vec<Output>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Window {
    /// Stable per-session handle; pass it to `focus`.
    pub id: u64,
    pub app_id: String,
    pub title: String,
    /// Centre on the canvas (Y up).
    pub position: [f64; 2],
    /// Visual frame size.
    pub size: [f64; 2],
    pub is_focused: bool,
    /// Canvas widgets: fixed to the canvas, not focusable, not part of Alt-Tab.
    pub is_widget: bool,
    /// A stand-in left by `suspend-window`, not a live client.
    pub suspended: bool,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Output {
    pub name: String,
    /// The output's viewport centre (Y up).
    pub camera: [f64; 2],
    pub zoom: f64,
    /// Logical size of the output, in pixels at zoom 1.
    pub size: [f64; 2],
    pub active: bool,
}

/// A fullscreen window: it has no canvas position, it fills one output.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Fullscreen {
    pub id: u64,
    pub output: String,
    pub app_id: String,
    pub title: String,
}

/// A window pinned to the screen. `position` is its centre in rule coordinates: origin at the
/// output's centre, Y up, in screen pixels. It ignores pan and zoom.
#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct Pinned {
    pub id: u64,
    pub output: String,
    pub app_id: String,
    pub title: String,
    pub position: [f64; 2],
    pub size: [f64; 2],
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct CanvasLayer {
    pub app_id: String,
    pub position: [f64; 2],
    pub size: [f64; 2],
}

impl State {
    /// The viewport of the active output, or the camera of the first output if none is marked.
    pub fn active_output(&self) -> Option<&Output> {
        self.outputs.iter().find(|o| o.active).or_else(|| self.outputs.first())
    }
}

/// The socket driftwm listens on: `DRIFTWM_SOCKET`, else `$XDG_RUNTIME_DIR/driftwm/ipc-<WAYLAND_DISPLAY>.sock`.
pub fn socket_path() -> Option<PathBuf> {
    if let Some(p) = env::var_os("DRIFTWM_SOCKET") {
        return Some(PathBuf::from(p));
    }
    let display = env::var("WAYLAND_DISPLAY").ok()?;
    let runtime = env::var_os("XDG_RUNTIME_DIR")?;
    Some(PathBuf::from(runtime).join("driftwm").join(format!("ipc-{display}.sock")))
}

/// Whether a driftwm session is running on this Wayland display.
pub fn available() -> bool {
    socket_path().is_some_and(|p| p.exists())
}

/// Extract a snapshot from a reply (`{"Ok":{"State":...}}`) or a subscription event (`{"State":...}`).
fn state_from(v: &Value) -> Option<State> {
    let state = v.get("State").or_else(|| v.get("Ok").and_then(|ok| ok.get("State")))?;
    serde_json::from_value(state.clone()).ok()
}

/// Send one request and return the `Ok` payload, or driftwm's error message.
fn request(req: &str) -> Result<Value, String> {
    let path = socket_path().ok_or_else(|| "no driftwm socket".to_string())?;
    let mut stream = UnixStream::connect(&path).map_err(|e| e.to_string())?;
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok();
    stream.set_write_timeout(Some(Duration::from_secs(2))).ok();
    writeln!(stream, "{req}").map_err(|e| e.to_string())?;
    let mut line = String::new();
    BufReader::new(stream).read_line(&mut line).map_err(|e| e.to_string())?;
    let v: Value = serde_json::from_str(line.trim()).map_err(|e| e.to_string())?;
    match v.get("Ok") {
        Some(ok) => Ok(ok.clone()),
        None => Err(v.get("Err").and_then(Value::as_str).unwrap_or("bad reply").to_string()),
    }
}

/// One snapshot of the compositor now.
pub fn state() -> Option<State> {
    request("\"State\"").ok().and_then(|v| state_from(&v))
}

/// Pan the viewport so that `(x, y)` (canvas, Y up) is its centre.
pub fn set_camera(x: f64, y: f64) -> Result<(), String> {
    request(&format!("{{\"Camera\":[{x},{y}]}}")).map(|_| ())
}

/// Focus a window by its id. driftwm pans the camera to it unless it is already fully visible.
pub fn focus(id: u64) -> Result<(), String> {
    request(&format!("{{\"Focus\":{id}}}")).map(|_| ())
}

/// Pin or unpin a window to the screen. A pinned window stays where it is on the output and
/// ignores pan and zoom; unpinned, it lives on the canvas.
pub fn set_pinned(id: u64, on: bool) -> Result<(), String> {
    request(&format!("{{\"Pin\":{{\"window\":{id},\"value\":{on}}}}}")).map(|_| ())
}

/// Move a window on the canvas, to the centre `(x, y)` (Y up). Refused for pinned windows.
pub fn move_window(id: u64, x: i32, y: i32) -> Result<(), String> {
    request(&format!("{{\"Move\":{{\"window\":{id},\"to\":[{x},{y}]}}}}")).map(|_| ())
}

pub const ARRANGE_GAP: f64 = 32.0;

pub fn plan_arrangement(st: &State) -> Option<Vec<(u64, i32, i32)>> {
    let out = st.active_output()?;
    let mut windows: Vec<&Window> = st
        .windows
        .iter()
        .filter(|w| !w.is_widget && !w.suspended && w.size[0] > 0.0 && w.size[1] > 0.0)
        .collect();
    windows.sort_by_key(|w| w.id);
    if windows.is_empty() {
        return Some(Vec::new());
    }
    let zoom = if out.zoom > 0.0 { out.zoom } else { 1.0 };
    let viewport_w = (out.size[0] / zoom).max(1.0);
    let max_w = windows.iter().map(|w| w.size[0]).fold(0.0, f64::max);
    let max_h = windows.iter().map(|w| w.size[1]).fold(0.0, f64::max);
    let gap = (ARRANGE_GAP / zoom).max(4.0);
    let cell_w = max_w + gap;
    let cell_h = max_h + gap;
    let columns = (((viewport_w + gap) / cell_w).floor().max(1.0) as usize).min(windows.len()).max(1);
    let rows = (windows.len() + columns - 1) / columns;
    let grid_w = columns as f64 * max_w + (columns - 1) as f64 * gap;
    let grid_h = rows as f64 * max_h + (rows - 1) as f64 * gap;
    let left = out.camera[0] - grid_w / 2.0;
    let top = out.camera[1] + grid_h / 2.0;
    Some(
        windows
            .into_iter()
            .enumerate()
            .map(|(i, w)| {
                let row = i / columns;
                let col = i % columns;
                let x = left + col as f64 * cell_w + max_w / 2.0;
                let y = top - row as f64 * cell_h - max_h / 2.0;
                (w.id, x.round() as i32, y.round() as i32)
            })
            .collect(),
    )
}

pub fn arrange_windows() -> Result<usize, String> {
    let st = state().ok_or_else(|| "no driftwm state".to_string())?;
    let moves = plan_arrangement(&st).ok_or_else(|| "no active output".to_string())?;
    if moves.is_empty() {
        return Ok(0);
    }
    for (id, x, y) in &moves {
        move_window(*id, *x, *y).map_err(|e| format!("window {id}: {e}"))?;
    }
    if let Some(out) = st.active_output() {
        set_camera(out.camera[0], out.camera[1])?;
    }
    Ok(moves.len())
}

/// App id prefix of Lobster Drift's desktop widgets when they are driftwm windows. Such windows are not
/// listed in Alt+Tab, the window list or the dock.
pub const WIDGET_APP_ID_PREFIX: &str = "lobster-widget";

/// Whether a window's app id belongs to a Lobster Drift desktop widget.
pub fn is_widget_app_id(app_id: &str) -> bool {
    app_id.starts_with(WIDGET_APP_ID_PREFIX)
}

/// The id of the focused window in driftwm's current state.
pub fn focused_id() -> Option<u64> {
    state()?.windows.iter().find(|w| w.is_focused).map(|w| w.id)
}

/// The focused window in the last snapshot, without any IPC round trip (safe on the UI thread).
pub fn focused_in_snapshot() -> Option<u64> {
    snapshot()?.windows.iter().find(|w| w.is_focused).map(|w| w.id)
}

/// Newest pan request. Each call takes a number; a pan that is no longer the newest stops without
/// focusing, so a quick second Alt+Tab wins over the first one still settling.
static PAN_SEQ: AtomicU64 = AtomicU64::new(0);

/// How long the focused window must stay the same in the snapshot before we pan to it.
const SETTLE: Duration = Duration::from_millis(40);
/// Upper bound for waiting on a focus change after an activation.
const WAIT: Duration = Duration::from_millis(500);

/// Pan the canvas to the window driftwm focuses after a protocol-level activation.
///
/// The protocol picks the exact window, so duplicates (two `foot`s) cannot be mixed up. This only
/// pans. It reads the subscription snapshot, so it makes no IPC calls while waiting, and it sends
/// one `Focus` at the end. Blocking (sleeps up to `WAIT`): call it from a thread.
pub fn pan_to_activated() -> bool {
    let seq = PAN_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    let newest = || PAN_SEQ.load(Ordering::SeqCst) == seq;
    let initial = focused_in_snapshot();
    let start = Instant::now();
    // The focused window we last saw, and since when it has been the same.
    let mut last: Option<(u64, Instant)> = None;
    while start.elapsed() < WAIT {
        if !newest() {
            return false;
        }
        let now = focused_in_snapshot();
        if now != last.map(|(id, _)| id) {
            last = now.map(|id| (id, Instant::now()));
        }
        if let Some((id, since)) = last {
            if Some(id) != initial && since.elapsed() >= SETTLE {
                return newest() && focus(id).is_ok();
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    // No change: the window that already had focus was selected again. Pan to it, unless the
    // focus moved on its own meanwhile.
    if newest() && focused_in_snapshot() == initial {
        if let Some(id) = initial {
            return focus(id).is_ok();
        }
    }
    false
}

static SNAPSHOT: Mutex<(u64, Option<State>)> = Mutex::new((0, None));
static WATCH: Once = Once::new();

/// The latest snapshot the watcher has seen, if driftwm is running.
pub fn snapshot() -> Option<State> {
    SNAPSHOT.lock().unwrap().1.clone()
}

/// Changes whenever the snapshot changes. Panels compare it to decide when to redraw.
pub fn generation() -> u64 {
    SNAPSHOT.lock().unwrap().0
}

fn publish(next: Option<State>, wake: &dyn Fn()) {
    let mut st = SNAPSHOT.lock().unwrap();
    if st.1 != next {
        st.0 += 1;
        st.1 = next;
        drop(st);
        wake();
    }
}

/// Follow driftwm's state for as long as this process runs. Starts at most once; reconnects
/// after driftwm restarts. `wake` runs on the watcher thread after each change.
pub fn watch(wake: impl Fn() + Send + 'static) {
    WATCH.call_once(move || {
        std::thread::spawn(move || loop {
            match follow(&wake) {
                Follow::Unsupported => poll(&wake),
                Follow::Lost | Follow::NoSocket => {}
            }
            publish(None, &wake);
            std::thread::sleep(Duration::from_secs(3));
        });
    });
}

enum Follow {
    /// The socket is not there (driftwm is not running).
    NoSocket,
    /// The subscription ended (driftwm exited or restarted).
    Lost,
    /// This driftwm does not know `Subscribe`: poll instead.
    Unsupported,
}

/// One subscription, until the socket closes.
fn follow(wake: &dyn Fn()) -> Follow {
    let Some(path) = socket_path() else { return Follow::NoSocket };
    let Ok(mut writer) = UnixStream::connect(&path) else { return Follow::NoSocket };
    let Ok(reader) = writer.try_clone() else { return Follow::Lost };
    if let Some(initial) = state() {
        publish(Some(initial), wake);
    }
    if writeln!(writer, "\"Subscribe\"").is_err() {
        return Follow::Lost;
    }
    let mut lines = BufReader::new(reader).lines();
    // The first reply is the ack, or an error from a driftwm without subscriptions.
    if let Some(Ok(first)) = lines.next() {
        if serde_json::from_str::<Value>(&first).is_ok_and(|v| v.get("Err").is_some()) {
            return Follow::Unsupported;
        }
        if let Ok(v) = serde_json::from_str::<Value>(&first) {
            if let Some(st) = state_from(&v) {
                publish(Some(st), wake);
            }
        }
    }
    for line in lines.map_while(Result::ok) {
        if let Ok(v) = serde_json::from_str::<Value>(&line) {
            if let Some(st) = state_from(&v) {
                publish(Some(st), wake);
            }
        }
    }
    Follow::Lost
}

/// Fallback for a driftwm without subscriptions: read the state twice a second while it runs.
fn poll(wake: &dyn Fn()) {
    while available() {
        if let Some(st) = state() {
            publish(Some(st), wake);
        }
        std::thread::sleep(Duration::from_millis(500));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STATE: &str = r#"{"Ok":{"State":{"camera":[-960.0,-600.0],"zoom":1.0,"layout":"English (US)",
        "layout_short":"us","windows":[
        {"id":3,"app_id":"foot","title":"~","position":[0,0],"size":[800,480],
         "is_focused":true,"is_widget":false,"suspended":false,"mode":"Normal","pid":4242},
        {"id":7,"app_id":"clock","title":"","position":[-400,300],"size":[200,200],
         "is_focused":false,"is_widget":true,"suspended":false}],
        "outputs":[{"name":"DP-1","camera":[-960.0,-600.0],"zoom":1.0,"size":[1920,1080],
         "active":true,"active_bookmark":null}]}}}"#;

    #[test]
    fn parses_state_reply() {
        let v: Value = serde_json::from_str(STATE).unwrap();
        let st = state_from(&v).expect("state");
        assert_eq!(st.camera, [-960.0, -600.0]);
        assert_eq!(st.zoom, 1.0);
        assert_eq!(st.windows.len(), 2);
        assert_eq!(st.windows[0].app_id, "foot");
        assert!(st.windows[0].is_focused);
        assert!(st.windows[1].is_widget);
        assert_eq!(st.outputs[0].size, [1920.0, 1080.0]);
        assert!(st.fullscreen.is_empty() && st.pinned.is_empty());
        assert_eq!(st.active_output().map(|o| o.name.as_str()), Some("DP-1"));
    }

    #[test]
    fn parses_subscription_event() {
        let event = r#"{"State":{"camera":[1.0,2.0],"zoom":0.5,"windows":[],"outputs":[]}}"#;
        let v: Value = serde_json::from_str(event).unwrap();
        let st = state_from(&v).unwrap();
        assert_eq!(st.camera, [1.0, 2.0]);
        assert_eq!(st.zoom, 0.5);
    }

    #[test]
    fn ignores_acks_and_errors() {
        for line in [r#"{"Ok":"Ok"}"#, r#"{"Err":"no focused window"}"#] {
            let v: Value = serde_json::from_str(line).unwrap();
            assert!(state_from(&v).is_none(), "{line}");
        }
    }

    #[test]
    fn effect_defaults_match_the_compositor_contract() {
        let effects = EffectsState::default();
        assert_eq!(effects.color.saturation, 1.08);
        assert_eq!(effects.color.contrast, 1.04);
        assert!(effects.color.dither);
        assert_eq!(effects.color.color_space, "srgb");
        assert_eq!(effects.physics.restitution, 0.35);
        assert!(!effects.physics.enabled);
        assert_eq!(effects.shader.mode, "none");
        assert_eq!(effects.shader.intensity, 0.35);
    }

    #[test]
    fn effect_requests_use_the_contract_names() {
        let effects = EffectsState::default();
        let color: Value = serde_json::from_str(&color_request(&effects.color).unwrap()).unwrap();
        assert!((color["set_color"]["saturation"].as_f64().unwrap() - 1.08).abs() < 0.000001);
        assert_eq!(color["set_color"]["dither"], true);
        assert_eq!(color["set_color"]["color_space"], "srgb");
        let physics: Value = serde_json::from_str(&physics_request(&effects.physics)).unwrap();
        assert!((physics["set_physics"]["restitution"].as_f64().unwrap() - 0.35).abs() < 0.000001);
        let shader: Value = serde_json::from_str(&shader_request(&ShaderSettings { mode: "bubble".into(), intensity: 0.5 }).unwrap()).unwrap();
        assert_eq!(shader["set_shader"]["mode"], "bubble");
        assert_eq!(shader["set_shader"]["intensity"], 0.5);
    }

    #[test]
    fn parses_effect_state_reply() {
        let reply: Value = serde_json::from_str(r#"{"Ok":{"effect_state":{"color":{"saturation":1.2,"contrast":1.1,"gamma":1.0,"dither":true,"sdr_white":1.0},"physics":{"enabled":true,"restitution":0.4,"damping":5.0,"gap":8.0},"shader":{"mode":"crisp_sdr","intensity":0.35}}}}"#).unwrap();
        let effects = effect_state_from(&reply).unwrap();
        assert_eq!(effects.color.saturation, 1.2);
        assert!(effects.physics.enabled);
        assert_eq!(effects.shader.mode, "crisp_sdr");
    }

    #[test]
    fn rejects_unknown_shader_modes() {
        let settings = ShaderSettings { mode: "unknown".into(), intensity: 0.35 };
        assert!(shader_request(&settings).is_err());
        let color = ColorSettings { color_space: "unknown".into(), ..ColorSettings::default() };
        assert!(color_request(&color).is_err());
    }

    /// Live check against a running driftwm: `DRIFTWM_SOCKET=... cargo test -p lobster-common -- --ignored driftwm`.
    #[test]
    #[ignore]
    fn live_state_and_focus() {
        let st = state().expect("driftwm state");
        assert!(st.zoom > 0.0, "zoom {}", st.zoom);
        if let Some(w) = st.windows.iter().find(|w| !w.is_widget && !w.suspended) {
            focus(w.id).expect("focus");
        }
        set_camera(st.camera[0], st.camera[1]).expect("camera");
    }

    #[test]
    fn tolerates_older_compositors() {
        // Older driftwm builds omit `mode`, `pid`, `outputs` and the `zoom` field.
        let old = r#"{"State":{"camera":[0,0],"windows":[{"id":1,"app_id":"a","title":"t","position":[0,0],"size":[1,1]}]}}"#;
        let v: Value = serde_json::from_str(old).unwrap();
        let st = state_from(&v).unwrap();
        assert_eq!(st.windows.len(), 1);
        assert!(st.outputs.is_empty());
        assert_eq!(st.zoom, 0.0);
    }

    #[test]
    fn pin_and_move_wire_format() {
        let pin = format!("{{\"Pin\":{{\"window\":{},\"value\":{}}}}}", 7, true);
        let v: Value = serde_json::from_str(&pin).unwrap();
        assert_eq!(v["Pin"]["window"], 7);
        assert_eq!(v["Pin"]["value"], true);
        let mv = format!("{{\"Move\":{{\"window\":{},\"to\":[{},{}]}}}}", 7, -40, 120);
        let v: Value = serde_json::from_str(&mv).unwrap();
        assert_eq!(v["Move"]["to"], serde_json::json!([-40, 120]));
    }

    #[test]
    fn arrangement_uses_separate_grid_cells() {
        let st = State {
            windows: vec![
                Window { id: 2, position: [0.0, 0.0], size: [300.0, 150.0], ..Default::default() },
                Window { id: 1, position: [0.0, 0.0], size: [200.0, 100.0], ..Default::default() },
                Window { id: 3, is_widget: true, position: [0.0, 0.0], size: [100.0, 100.0], ..Default::default() },
            ],
            outputs: vec![Output {
                name: "DP-1".into(),
                camera: [0.0, 0.0],
                zoom: 1.0,
                size: [1000.0, 800.0],
                active: true,
            }],
            ..Default::default()
        };
        assert_eq!(plan_arrangement(&st), Some(vec![(1, -166, 0), (2, 166, 0)]));
    }

    #[test]
    fn arrangement_stacks_windows_that_do_not_fit_side_by_side() {
        let st = State {
            windows: vec![
                Window { id: 1, size: [900.0, 700.0], ..Default::default() },
                Window { id: 2, size: [900.0, 700.0], ..Default::default() },
            ],
            outputs: vec![Output {
                name: "DP-1".into(),
                camera: [0.0, 0.0],
                zoom: 1.0,
                size: [1000.0, 800.0],
                active: true,
            }],
            ..Default::default()
        };
        let moves = plan_arrangement(&st).unwrap();
        assert_eq!(moves.len(), 2);
        assert_eq!(moves[0].1, moves[1].1);
        assert!(moves[0].2 > moves[1].2);
        assert!(moves[0].2 - moves[1].2 >= 700);
    }

    #[test]
    fn widgets_are_recognised_by_app_id() {
        assert!(is_widget_app_id("lobster-widget-clock"));
        assert!(!is_widget_app_id("foot"));
        assert!(!is_widget_app_id("lobster-bar"));
    }

    /// Live check against a running driftwm with one window focused:
    /// `DRIFTWM_SOCKET=... cargo test -p lobster-common -- --ignored live_pin_and_move`.
    #[test]
    #[ignore]
    fn live_pin_and_move() {
        let st = state().expect("driftwm state");
        let w = st.windows.iter().find(|w| w.is_focused).expect("a focused window");
        set_pinned(w.id, true).expect("pin on");
        assert!(state().unwrap().pinned.iter().any(|p| p.id == w.id));
        set_pinned(w.id, false).expect("pin off");
        move_window(w.id, 100, 200).expect("move");
    }
}
