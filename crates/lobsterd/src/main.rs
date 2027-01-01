#![allow(dead_code)]

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

mod battery;
mod bluelight;
mod calendar;
mod config_watch;
mod depth;
mod dimmer;
mod dl;
mod displays;
mod downloads;
mod drives;
mod gamma;
mod goa_watch;
mod idle;
mod mpd;
mod notifd;
mod obex;
mod recording;
mod release_check;
mod wake;

use bluelight::BlueLight;
use lobster_common::apps::{load_all_desktop_apps, search_apps, DesktopApp};
use lobster_common::clipboard::ClipboardStore;
use lobster_common::emoji::EmojiItem;
use lobster_common::ipc::*;
use lobster_common::notifications::{Notification, NotificationStore};
use lobster_common::{Config, Theme};

struct DaemonState {
    config: Config,
    theme: Theme,
    bluelight: BlueLight,
    depth: depth::Depth,
    idle: Option<idle::IdleHandle>,
    apps: Vec<DesktopApp>,
    is_idle: Arc<AtomicBool>,
    clipboard: ClipboardStore,
    notifications: NotificationStore,
    emojis: Vec<EmojiItem>,
    /// Silent mode: notifications are stored but only critical ones pop up.
    silent: bool,
    /// Silent for Focus (screen sharing, fullscreen), set by lobster-ui.
    auto_silent: bool,
}

impl DaemonState {
    /// Popups from this app are held back: silent (by the user, a schedule or game mode, or
    /// Focus) and the app is not on the Focus allow-list.
    fn quiet_for(&self, app: &str, desktop_entry: &str) -> bool {
        if !self.silent && !self.auto_silent {
            return false;
        }
        let allowed = |a: &String| a.eq_ignore_ascii_case(app) || (!desktop_entry.is_empty() && a.eq_ignore_ascii_case(desktop_entry));
        !self.config.focus_allowed_apps.iter().any(allowed)
    }
}

/// The daemon state, also after a thread panicked while holding it: one failed request must not
/// take locking, notifications and every later request down with it.
fn lock_state(state: &Mutex<DaemonState>) -> std::sync::MutexGuard<'_, DaemonState> {
    state.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Caffeinate (idle inhibitor held by lobster-ui). Global so the lobster-ui supervisor can
/// re-apply it when lobster-ui restarts.
static CAFFEINATE: AtomicBool = AtomicBool::new(false);

/// Timer and stopwatch (shown in the Control Centre, `lobster-ctl timer`).
static TIMER: Mutex<lobster_common::ipc::TimerState> = Mutex::new(lobster_common::ipc::TimerState { end_ms: None, paused_ms: None, total_ms: 0, sw_start_ms: None, sw_acc_ms: 0 });
static TIMER_WATCH: std::sync::Once = std::sync::Once::new();

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// Apply a timer action; returns the new state.
fn timer_action(a: lobster_common::ipc::TimerAction) -> lobster_common::ipc::TimerState {
    use lobster_common::ipc::TimerAction as A;
    let now = now_ms();
    let mut t = TIMER.lock().unwrap();
    match a {
        A::Start(secs) => {
            let ms = secs.max(1) as i64 * 1000;
            (t.end_ms, t.paused_ms, t.total_ms) = (Some(now + ms), None, ms);
        }
        A::Add(secs) => {
            let d = secs * 1000;
            if let Some(e) = t.end_ms.as_mut() {
                *e = (*e + d).max(now + 1000);
                t.total_ms = (t.total_ms + d).max(1000);
            } else if let Some(p) = t.paused_ms.as_mut() {
                *p = (*p + d).max(1000);
                t.total_ms = (t.total_ms + d).max(1000);
            } else if d > 0 {
                (t.end_ms, t.total_ms) = (Some(now + d), d);
            }
        }
        A::Pause => {
            if let Some(e) = t.end_ms.take() {
                t.paused_ms = Some((e - now).max(0));
            }
        }
        A::Resume => {
            if let Some(p) = t.paused_ms.take() {
                t.end_ms = Some(now + p);
            }
        }
        A::Cancel => (t.end_ms, t.paused_ms, t.total_ms) = (None, None, 0),
        A::StopwatchToggle => match t.sw_start_ms.take() {
            Some(s) => t.sw_acc_ms += now - s,
            None => t.sw_start_ms = Some(now),
        },
        A::StopwatchReset => (t.sw_start_ms, t.sw_acc_ms) = (None, 0),
        A::State => {}
    }
    let state = *t;
    drop(t);
    TIMER_WATCH.call_once(|| {
        thread::spawn(|| loop {
            thread::sleep(Duration::from_millis(250));
            let fired = {
                let mut t = TIMER.lock().unwrap();
                match t.end_ms {
                    Some(e) if e <= now_ms() => {
                        (t.end_ms, t.paused_ms) = (None, None);
                        Some(t.total_ms)
                    }
                    _ => None,
                }
            };
            if let Some(total) = fired {
                play_notification_sound();
                let body = format!("Your {} timer is done.", lobster_common::ipc::clock_text(total));
                thread::spawn(move || {
                    if let Ok(c) = zbus::blocking::Connection::session() {
                        let mut hints: std::collections::HashMap<&str, zbus::zvariant::Value> = std::collections::HashMap::new();
                        hints.insert("urgency", zbus::zvariant::Value::U8(2));
                        const D: &str = "org.freedesktop.Notifications";
                        let _ = c.call_method(Some(D), "/org/freedesktop/Notifications", Some(D), "Notify", &("Timer", 0u32, "alarm-symbolic", "Time's up", body.as_str(), Vec::<&str>::new(), hints, -1i32));
                    }
                });
            }
        });
    });
    state
}

/// Game mode, and what it changed (silent mode, power profile) to put back afterwards.
static GAME_MODE: AtomicBool = AtomicBool::new(false);
static GAME_RESTORE: Mutex<Option<(bool, Option<String>)>> = Mutex::new(None);

const PPD: &str = "org.freedesktop.UPower.PowerProfiles";
const PPD_PATH: &str = "/org/freedesktop/UPower/PowerProfiles";

pub(crate) fn power_profile() -> Option<String> {
    let c = zbus::blocking::Connection::system().ok()?;
    let p = zbus::blocking::Proxy::new(&c, PPD, PPD_PATH, PPD).ok()?;
    p.get_property::<String>("ActiveProfile").ok()
}

pub(crate) fn set_power_profile(profile: &str) {
    let r = zbus::blocking::Connection::system()
        .and_then(|c| zbus::blocking::Proxy::new(&c, PPD, PPD_PATH, PPD).and_then(|p| p.set_property("ActiveProfile", profile).map_err(zbus::Error::from)));
    if let Err(e) = r {
        eprintln!("[lobsterd] power profile {profile}: {e}");
    }
}

/// Turn game mode on or off: silent notifications (critical ones still show), the performance
/// power profile, and no animations or blur in Lobster Drift. Off puts back what was there before.
fn set_game_mode(state: &Mutex<DaemonState>, on: bool) {
    if GAME_MODE.swap(on, Ordering::SeqCst) == on {
        let _ = send_ui(&lobster_common::UiCommand::GameMode(on));
        return;
    }
    if on {
        let profile = power_profile();
        let silent = {
            let mut st = lock_state(state);
            std::mem::replace(&mut st.silent, true)
        };
        *GAME_RESTORE.lock().unwrap() = Some((silent, profile.clone()));
        if profile.is_some_and(|p| p != "performance") {
            set_power_profile("performance");
        }
    } else if let Some((silent, profile)) = GAME_RESTORE.lock().unwrap().take() {
        lock_state(state).silent = silent;
        if let Some(p) = profile.filter(|p| p != "performance") {
            set_power_profile(&p);
        }
    }
    let _ = send_ui(&lobster_common::UiCommand::GameMode(on));
}

/// Minutes since midnight of "HH:MM".
fn parse_hhmm(s: &str) -> Option<u32> {
    let (h, m) = s.trim().split_once(':')?;
    let (h, m): (u32, u32) = (h.trim().parse().ok()?, m.trim().parse().ok()?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

/// Is `now` (minutes since midnight) inside [start, end)? The window may cross midnight.
fn in_window(now: u32, start: u32, end: u32) -> bool {
    if start <= end { now >= start && now < end } else { now >= start || now < end }
}

/// Silent mode on a schedule (`silent_schedule_*`): turned on when the window starts and off
/// when it ends, only at those moments, so switching it by hand in between sticks.
fn start_silent_schedule(state: Arc<Mutex<DaemonState>>) {
    thread::spawn(move || {
        let mut was_in: Option<bool> = None;
        loop {
            let (on, start, end) = {
                let st = lock_state(&state);
                let c = &st.config;
                (c.silent_schedule_enabled, parse_hhmm(&c.silent_schedule_start), parse_hhmm(&c.silent_schedule_end))
            };
            if let (true, Some(start), Some(end)) = (on, start, end) {
                let now = bluelight::LocalTime::now();
                let inside = in_window(now.minutes as u32, start, end);
                if was_in != Some(inside) {
                    // The first check after start-up only switches on (never forces off).
                    if inside || was_in.is_some() {
                        lock_state(&state).silent = inside;
                        eprintln!("[lobsterd] silent schedule: silent {}", if inside { "on" } else { "off" });
                    }
                    was_in = Some(inside);
                }
            } else {
                was_in = None;
            }
            thread::sleep(Duration::from_secs(30));
        }
    });
}

fn set_caffeinate(on: bool) -> Result<(), String> {
    CAFFEINATE.store(on, Ordering::SeqCst);
    send_ui(&lobster_common::UiCommand::Caffeinate(on)).map(|_| ())
}

pub(crate) fn resolve_sibling_bin(bin_name: &str) -> std::path::PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            let sibling = parent.join(bin_name);
            if sibling.exists() {
                return sibling;
            }
        }
    }
    if let Ok(home) = std::env::var("HOME") {
        let local_bin = std::path::PathBuf::from(home).join(".local/bin").join(bin_name);
        if local_bin.exists() {
            return local_bin;
        }
    }
    std::path::PathBuf::from(bin_name)
}

fn spawn_lobster_ui(args: &[&str]) -> Result<std::process::Child, String> {
    let bin_path = resolve_sibling_bin("lobster-ui");
    let mut cmd = Command::new(&bin_path);
    cmd.args(args);

    // Ensure PATH has ~/.local/bin and standard bin dirs
    if let Ok(curr_path) = std::env::var("PATH") {
        if !curr_path.contains(".local/bin") {
            let home = std::env::var("HOME").unwrap_or_else(|_| "/home/vic".to_string());
            cmd.env("PATH", format!("{}/.local/bin:{}", home, curr_path));
        }
    }

    match cmd.spawn() {
        Ok(child) => {
            eprintln!("[lobsterd] Spawned '{}' with args {:?}", bin_path.display(), args);
            Ok(child)
        }
        Err(e) => {
            let err = format!("Failed to spawn '{}' with args {:?}: {}", bin_path.display(), args, e);
            eprintln!("[lobsterd] ERROR: {}", err);
            Err(err)
        }
    }
}

fn spawn_lobster_lock(args: &[&str]) -> Result<std::process::Child, String> {
    let bin_path = resolve_sibling_bin("lobster-lock");
    let mut cmd = Command::new(&bin_path);
    cmd.args(args);
    match cmd.spawn() {
        Ok(child) => {
            eprintln!("[lobsterd] Spawned '{}' with args {:?}", bin_path.display(), args);
            Ok(child)
        }
        Err(e) => {
            let err = format!("Failed to spawn '{}': {}", bin_path.display(), e);
            eprintln!("[lobsterd] ERROR: {}", err);
            Err(err)
        }
    }
}

/// Wait for a fire-and-forget child on a helper thread so it never lingers as a zombie.
/// (Replaces the old global `waitpid(-1)` reaper, which raced with popup tracking and
/// stole exit statuses from children owned by other threads.)
fn reap(child: Child) {
    thread::spawn(move || {
        let mut child = child;
        let _ = child.wait();
    });
}

fn child_running(child: &mut Child) -> bool {
    matches!(child.try_wait(), Ok(None))
}

/// Terminate a child we own and collect its exit status.
fn terminate(mut child: Child) {
    if child_running(&mut child) {
        unsafe {
            libc::kill(child.id() as libc::pid_t, libc::SIGTERM);
        }
    }
    let _ = child.wait();
}

/// Connect to lobster-ui without blocking: a hung lobster-ui with a full listen backlog must not
/// stall the caller, and neither may a write to it.
fn connect_ui(path: &std::path::Path) -> std::io::Result<UnixStream> {
    use std::os::fd::FromRawFd;
    use std::os::unix::ffi::OsStrExt;
    let bytes = path.as_os_str().as_bytes();
    let mut addr: libc::sockaddr_un = unsafe { std::mem::zeroed() };
    if bytes.len() >= addr.sun_path.len() {
        return Err(std::io::ErrorKind::InvalidInput.into());
    }
    addr.sun_family = libc::AF_UNIX as libc::sa_family_t;
    for (d, s) in addr.sun_path.iter_mut().zip(bytes) {
        *d = *s as libc::c_char;
    }
    let fd = unsafe { libc::socket(libc::AF_UNIX, libc::SOCK_STREAM | libc::SOCK_CLOEXEC | libc::SOCK_NONBLOCK, 0) };
    if fd < 0 {
        return Err(std::io::Error::last_os_error());
    }
    let stream = unsafe { UnixStream::from_raw_fd(fd) };
    let len = std::mem::size_of::<libc::sockaddr_un>() as libc::socklen_t;
    if unsafe { libc::connect(fd, &addr as *const libc::sockaddr_un as *const libc::sockaddr, len) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    stream.set_nonblocking(false)?;
    stream.set_write_timeout(Some(Duration::from_millis(500)))?;
    Ok(stream)
}

/// Send a command to the resident `lobster-ui daemon`, starting it if it is not up yet.
fn send_ui(cmd: &lobster_common::UiCommand) -> Result<String, String> {
    let json = serde_json::to_string(cmd).map_err(|e| e.to_string())?;
    let path = lobster_common::get_ui_socket_path();
    for attempt in 0..30 {
        if let Ok(mut stream) = connect_ui(&path) {
            return writeln!(stream, "{}", json).map(|_| "ok".to_string()).map_err(|e| e.to_string());
        }
        if attempt == 0 {
            ensure_ui_daemon();
        }
        thread::sleep(Duration::from_millis(50));
    }
    Err(format!("lobster-ui daemon is not reachable at {}", path.display()))
}

static UI_SUPERVISOR: std::sync::Once = std::sync::Once::new();

/// Whether the Wayland display lobster-ui connects to exists yet. Until the compositor is up there
/// is nothing to start, so the supervisor waits quietly instead of spawning and logging failures.
fn wayland_socket_ready() -> bool {
    let Some(runtime) = std::env::var_os("XDG_RUNTIME_DIR") else { return false };
    let display = std::env::var("WAYLAND_DISPLAY").unwrap_or_else(|_| "wayland-0".into());
    std::path::Path::new(&runtime).join(display).exists()
}

/// Keep exactly one `lobster-ui daemon` running (it hosts every overlay and the desktop widgets);
/// restart it if it exits. The daemon itself refuses to start twice (flock).
/// Show the configured wallpaper pack with `lobster-wallpaper present`. Starts it once the Wayland
/// display exists, restarts it if it exits, and switches packs when `wallpaper_pack` changes.
fn ensure_wallpaper_presenter() {
    static WALL: std::sync::Once = std::sync::Once::new();
    WALL.call_once(|| {
        thread::spawn(|| {
            let mut child: Option<(String, std::process::Child)> = None;
            loop {
                let want = lobster_common::Config::load().wallpaper_pack;
                let running = child.as_ref().map(|(pack, _)| pack.clone());
                let exited = match child.as_mut() {
                    Some((_, c)) => matches!(c.try_wait(), Ok(Some(_))),
                    None => false,
                };
                if exited || (running.is_some() && running.as_deref() != Some(want.as_str())) {
                    if let Some((_, mut c)) = child.take() {
                        let _ = c.kill();
                        let _ = c.wait();
                    }
                }
                if child.is_none() && !want.is_empty() && wayland_socket_ready() {
                    let bin = resolve_sibling_bin("lobster-wallpaper");
                    match Command::new(&bin).args(["present", &want]).spawn() {
                        Ok(c) => child = Some((want.clone(), c)),
                        Err(e) => eprintln!("[lobsterd] wallpaper: cannot start {}: {e}", bin.display()),
                    }
                }
                thread::sleep(Duration::from_secs(2));
            }
        });
    });
}

fn ensure_ui_daemon() {
    ensure_wallpaper_presenter();
    UI_SUPERVISOR.call_once(|| {
        thread::spawn(|| {
            // Consecutive quick exits or spawn errors; the wait before the next try grows with them.
            let mut quick_fails: u32 = 0;
            loop {
                if !wayland_socket_ready() {
                    quick_fails = 0;
                    thread::sleep(Duration::from_secs(5));
                    continue;
                }
                let started = std::time::Instant::now();
                match spawn_lobster_ui(&["daemon"]) {
                    Ok(mut child) => {
                        if GAME_MODE.load(Ordering::SeqCst) {
                            thread::spawn(|| {
                                for _ in 0..20 {
                                    thread::sleep(Duration::from_millis(250));
                                    if send_ui(&lobster_common::UiCommand::GameMode(true)).is_ok() {
                                        break;
                                    }
                                }
                            });
                        }
                        if CAFFEINATE.load(Ordering::SeqCst) {
                            // Re-apply once the new lobster-ui has bound its socket.
                            thread::spawn(|| {
                                for _ in 0..20 {
                                    thread::sleep(Duration::from_millis(250));
                                    if !CAFFEINATE.load(Ordering::SeqCst) || set_caffeinate(true).is_ok() {
                                        break;
                                    }
                                }
                            });
                        }
                        let _ = child.wait();
                    }
                    Err(e) => eprintln!("[lobsterd] {}", e),
                }
                // Back off if it exits immediately (e.g. another daemon already holds the lock):
                // 5, 10, 20, 40, then 60 seconds between tries.
                let quick = started.elapsed() < Duration::from_secs(3);
                quick_fails = if quick { quick_fails.saturating_add(1) } else { 0 };
                let wait = if quick { (5u64 << quick_fails.saturating_sub(1).min(4)).min(60) } else { 1 };
                thread::sleep(Duration::from_secs(wait));
            }
        });
    });
}

fn open_popup(mode_arg: &str) -> Result<String, String> {
    send_ui(&lobster_common::UiCommand::Open(mode_arg.to_string())).map(|_| format!("{}_opened", mode_arg))
}

fn toggle_or_spawn_popup(mode_arg: &str) -> Result<String, String> {
    send_ui(&lobster_common::UiCommand::Toggle(mode_arg.to_string())).map(|_| format!("{}_toggled", mode_arg))
}

fn close_active_popup() -> String {
    match send_ui(&lobster_common::UiCommand::Close) {
        Ok(_) => "popup_closed".to_string(),
        Err(e) => e,
    }
}

fn show_osd(kind: &str, value: &str) {
    let value: f32 = value.parse().unwrap_or(0.0);
    let _ = send_ui(&lobster_common::UiCommand::Osd { kind: kind.to_string(), value });
}

fn send_notif(msg: lobster_common::NotifOverlayMessage) {
    let _ = send_ui(&lobster_common::UiCommand::Notify(msg));
}

/// Clipboard history: watch the selection (ext-data-control) and store text and images, except
/// Lobster Drift's own copies, password-manager secrets and sensitive-looking text.
fn start_clipboard_daemon(state: Arc<Mutex<DaemonState>>) {
    let ok = lobster_common::wlclip::watch(move |sel| {
        if sel.is_self() {
            return;
        }
        let mut st = lock_state(&state);
        match &sel.content {
            lobster_common::wlclip::Content::Text(t) => {
                if !t.trim().is_empty() && !lobster_common::clipboard::ClipboardItem::is_sensitive(t) {
                    st.clipboard.add_text(t.clone());
                }
            }
            lobster_common::wlclip::Content::Png(bytes) => {
                st.clipboard.add_image(bytes);
            }
        }
    });
    if !ok {
        eprintln!("[lobsterd/clipboard] clipboard history unavailable");
    }
}

/// Receives notifications from the notification server (notifd.rs).
struct NotifHandler {
    state: std::sync::Weak<Mutex<DaemonState>>,
}

/// Popup message for a stored notification.
fn popup_for(n: &Notification) -> lobster_common::NotifOverlayMessage {
    lobster_common::NotifOverlayMessage::Add {
        id: n.id,
        app_name: n.app_name.clone(),
        summary: n.summary.clone(),
        body: n.body.clone(),
        timeout_ms: n.timeout_ms as u64,
        icon: n.icon.clone(),
        image: n.image.clone(),
        urgency: n.urgency,
        actions: n.actions.clone(),
        desktop_entry: n.desktop_entry.clone(),
        preview: n.preview,
    }
}

impl notifd::Handler for NotifHandler {
    fn notify(&self, i: notifd::Incoming) -> u32 {
        let Some(state) = self.state.upgrade() else { return 0 };
        let wants_sound = i.wants_sound();
        let mut n = Notification::new(0, i.app_name, i.summary, i.body);
        n.icon = i.icon;
        n.urgency = i.urgency;
        n.timeout_ms = i.timeout_ms;
        n.actions = i.actions;
        n.desktop_entry = i.desktop_entry;
        n.image = i.image;
        n.preview = i.preview;
        n.reply_placeholder = i.reply_placeholder;
        let (popup, silent) = {
            let mut st = lock_state(&state);
            let quiet = st.quiet_for(&n.app_name, &n.desktop_entry);
            if i.transient {
                n.id = if i.replaces_id != 0 { i.replaces_id } else { st.notifications.reserve_id() };
            } else {
                n.id = st.notifications.upsert(i.replaces_id, n.clone());
            }
            (popup_for(&n), quiet)
        };
        if !silent || n.urgency >= 2 {
            let lead = if wants_sound { play_notification_sound() } else { std::time::Duration::ZERO };
            let stored = (!i.transient).then(|| (self.state.clone(), n.id));
            show_popup(popup, lead.min(POPUP_DELAY), stored);
        }
        n.id
    }

    fn close(&self, id: u32) {
        let Some(state) = self.state.upgrade() else { return };
        send_notif(lobster_common::NotifOverlayMessage::Dismiss { id });
        lock_state(&state).notifications.remove(id);
        notifd::emit_closed(id, notifd::CLOSED_BY_CALL);
    }
}

/// Stop the old Python notification bridge (replaced by notifd.rs) if it is still running.
/// Matches only `python* .../lobster-dbus-notif.py` processes of this user (a `pkill -f` pattern
/// would also hit shells or editors that merely mention the file name).
fn stop_python_bridge() {
    let uid = unsafe { libc::getuid() };
    let Ok(dir) = std::fs::read_dir("/proc") else { return };
    for e in dir.flatten() {
        let Some(pid) = e.file_name().to_str().and_then(|s| s.parse::<i32>().ok()) else { continue };
        let owner = std::fs::metadata(e.path()).map(|m| std::os::unix::fs::MetadataExt::uid(&m)).unwrap_or(u32::MAX);
        if owner != uid {
            continue;
        }
        let Ok(cmd) = std::fs::read(e.path().join("cmdline")) else { continue };
        let args: Vec<&[u8]> = cmd.split(|b| *b == 0).filter(|a| !a.is_empty()).collect();
        let is_python = args.first().map(|a| a.rsplit(|b| *b == b'/').next().unwrap_or(a).starts_with(b"python")).unwrap_or(false);
        let is_bridge = args.get(1).map(|a| a.ends_with(b"/lobster-dbus-notif.py") || *a == b"lobster-dbus-notif.py").unwrap_or(false);
        if is_python && is_bridge {
            eprintln!("[lobsterd/notif] stopping the old Python bridge (pid {pid})");
            unsafe { libc::kill(pid, libc::SIGTERM) };
        }
    }
}

fn now_secs() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// Snoozed notifications come back when their time is up (popup and top of the list).
fn start_snooze_waker(state: Arc<Mutex<DaemonState>>) {
    thread::spawn(move || loop {
        let popups: Vec<lobster_common::NotifOverlayMessage> = {
            let mut st = lock_state(&state);
            let ids = st.notifications.wake_snoozed(now_secs());
            ids.iter().filter_map(|id| st.notifications.get(*id)).map(popup_for).collect()
        };
        for p in popups {
            send_notif(p);
        }
        thread::sleep(Duration::from_secs(20));
    });
}

fn start_clipboard_pruner(state: Arc<Mutex<DaemonState>>) {
    thread::spawn(move || {
        loop {
            thread::sleep(Duration::from_secs(900)); // 15 minutes
            lock_state(&state).clipboard.prune_older_than(86400); // 24 hours
        }
    });
}

/// Last `lobster-ctl index rebuild`: (status, message); status is idle, running, success or failed.
static INDEX_STATE: Mutex<(String, String)> = Mutex::new((String::new(), String::new()));

static LOCK_ACTIVE: AtomicBool = AtomicBool::new(false);
/// The screens are dimmed for idle (before the auto-lock).
static IDLE_DIMMED: AtomicBool = AtomicBool::new(false);
/// Idle for the idle timeout while auto-lock is off (nothing dims).
static IDLE_AWAY: AtomicBool = AtomicBool::new(false);

/// Tell lobster-ui whether anyone is watching (not dimmed for idle, not locked), on changes only.
fn update_away() {
    static SENT: std::sync::Mutex<Option<bool>> = std::sync::Mutex::new(None);
    let away = IDLE_DIMMED.load(Ordering::SeqCst) || IDLE_AWAY.load(Ordering::SeqCst) || LOCK_ACTIVE.load(Ordering::SeqCst);
    let mut sent = SENT.lock().unwrap_or_else(|e| e.into_inner());
    if *sent == Some(away) {
        return;
    }
    *sent = Some(away);
    drop(sent);
    // send_ui can wait for a starting lobster-ui; never on the idle or lock thread.
    thread::spawn(move || {
        let _ = send_ui(&lobster_common::UiCommand::Away(away));
    });
}

/// Exists from locking until a clean unlock (in the runtime dir, so it ends with the login).
fn lock_marker() -> std::path::PathBuf {
    get_socket_path().with_file_name("lobster-locked")
}

/// Lock the session. A supervisor thread runs lobster-lock until it exits 0 (unlocked). If it
/// dies any other way the compositor keeps the session locked with nothing on screen, so a
/// new lobster-lock is started to take the lock over. Exit code 3 means the compositor cannot
/// lock at all; that is not retried.
///
/// The marker file outlives lobsterd: restarting the service also ends lobster-lock, and the next
/// lobsterd uses the marker to put a prompt back on the locked session.
fn lock_screen() -> Result<&'static str, String> {
    if LOCK_ACTIVE.swap(true, Ordering::SeqCst) {
        return Ok("already_locked");
    }
    update_away();
    if let Err(e) = fs::write(lock_marker(), b"") {
        eprintln!("[lobsterd] cannot write the lock marker: {e}");
    }
    eprintln!("[lobsterd] Spawning lobster-lock...");
    let mut child = match spawn_lobster_lock(&[]) {
        Ok(c) => c,
        Err(e) => {
            let _ = fs::remove_file(lock_marker());
            LOCK_ACTIVE.store(false, Ordering::SeqCst);
            update_away();
            return Err(e);
        }
    };
    thread::spawn(move || {
        let mut quick_failures = 0;
        loop {
            let started = std::time::Instant::now();
            let status = child.wait();
            let code = status.as_ref().ok().and_then(|s| s.code());
            match code {
                Some(0) => {
                    let _ = fs::remove_file(lock_marker());
                    break;
                }
                Some(3) => {
                    eprintln!("[lobsterd] lobster-lock: compositor cannot lock the session");
                    let _ = fs::remove_file(lock_marker());
                    break;
                }
                _ => {
                    eprintln!("[lobsterd] lobster-lock exited without unlocking ({status:?}); restarting it");
                    quick_failures = if started.elapsed() < Duration::from_secs(5) { quick_failures + 1 } else { 0 };
                    if quick_failures >= 10 {
                        eprintln!("[lobsterd] lobster-lock keeps failing; giving up (unlock from a TTY: run lobster-lock with WAYLAND_DISPLAY set)");
                        break;
                    }
                    thread::sleep(Duration::from_millis(300));
                    match spawn_lobster_lock(&[]) {
                        Ok(c) => child = c,
                        Err(e) => {
                            eprintln!("[lobsterd] cannot restart lobster-lock: {e}");
                            break;
                        }
                    }
                }
            }
        }
        LOCK_ACTIVE.store(false, Ordering::SeqCst);
        update_away();
    });
    Ok("lock_invoked")
}

fn idle_settings(cfg: &Config) -> idle::IdleSettings {
    idle::IdleSettings { auto_lock: cfg.manage_idle, timeout_mins: cfg.idle_timeout }
}

/// Push `st.config` to the services that follow it live.
/// Blur level last sent to the compositor (0 = none yet).
static BLUR_LEVEL: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

fn apply_blur(cfg: &Config) {
    let level = lobster_common::blur::level(cfg.blur_strength);
    if lobster_common::blur::compositor().is_none() || BLUR_LEVEL.swap(level, Ordering::SeqCst) == level {
        return;
    }
    if let Err(e) = lobster_common::blur::apply(level) {
        eprintln!("[lobsterd] applying blur strength failed: {e}");
    }
}

/// lobster-phoned should run (config `phone_enabled`).
static PHONE_WANTED: AtomicBool = AtomicBool::new(false);
static PHONE_SUPERVISOR: std::sync::Once = std::sync::Once::new();

/// Run lobster-phoned while `phone_enabled` is on: start it, restart it if it exits, stop it when
/// the setting goes off. A running one is told to re-read the config.
fn apply_phone(cfg: &Config) {
    let was = PHONE_WANTED.swap(cfg.phone_enabled, Ordering::SeqCst);
    if was && cfg.phone_enabled {
        thread::spawn(|| {
            let _ = lobster_common::phone::phone_request(&lobster_common::phone::PhoneCommand::ReloadConfig);
        });
    }
    PHONE_SUPERVISOR.call_once(|| {
        thread::spawn(|| {
            let mut child: Option<Child> = None;
            let mut started = std::time::Instant::now();
            loop {
                let wanted = PHONE_WANTED.load(Ordering::SeqCst);
                if let Some(c) = child.as_mut() {
                    if !wanted {
                        let _ = c.kill();
                        let _ = c.wait();
                        child = None;
                        eprintln!("[lobsterd] phone sync stopped");
                    } else if let Ok(Some(status)) = c.try_wait() {
                        eprintln!("[lobsterd] lobster-phoned exited ({status})");
                        child = None;
                        // Back off when it dies at once (e.g. ports taken).
                        if started.elapsed() < Duration::from_secs(5) {
                            thread::sleep(Duration::from_secs(10));
                        }
                    }
                } else if wanted {
                    match Command::new(resolve_sibling_bin("lobster-phoned")).spawn() {
                        Ok(c) => {
                            eprintln!("[lobsterd] phone sync started");
                            started = std::time::Instant::now();
                            child = Some(c);
                        }
                        Err(e) => {
                            eprintln!("[lobsterd] cannot start lobster-phoned: {e}");
                            thread::sleep(Duration::from_secs(10));
                        }
                    }
                }
                thread::sleep(Duration::from_secs(1));
            }
        });
    });
}

fn apply_driftwm_effects(cfg: &Config) {
    let effects = cfg.driftwm_effects.clone();
    thread::spawn(move || {
        if lobster_common::compositor::probe_state()
            == lobster_common::compositor::ProbeState::Unknown
        {
            let _ = lobster_common::compositor::probe();
        }
        let capabilities = lobster_common::compositor::capabilities();
        if !capabilities.any() {
            return;
        }
        let applied = (|| -> Result<(), String> {
            if capabilities.has_color_controls {
                lobster_common::driftwm::set_color(&effects.color)?;
            }
            if capabilities.has_window_physics {
                lobster_common::driftwm::set_physics(&Default::default())?;
            }
            if capabilities.has_shaders {
                lobster_common::driftwm::set_shader(&Default::default())?;
            }
            Ok(())
        })();
        if let Err(e) = applied {
            eprintln!("[lobsterd] applying compositor effects failed: {e}");
        }
    });
}

fn apply_config(st: &DaemonState) {
    apply_blur(&st.config);
    apply_driftwm_effects(&st.config);
    apply_phone(&st.config);
    mpd::apply(&st.config);
    obex::apply(&st.config);
    battery::apply(&st.config);
    drives::apply(&st.config);
    downloads::apply(&st.config);
    release_check::apply(&st.config);
    calendar::apply(&st.config);
    recording::apply_replay(&st.config);
    displays::apply(&st.config);
    st.bluelight.update_config(&st.config);
    st.depth.update_config(&st.config);
    if let Some(idle) = &st.idle {
        idle.update(idle_settings(&st.config));
    }
}

/// Persist a config change made by lobsterd itself (IPC toggles) and apply it. The watcher
/// sees the write too, but finds the config unchanged by then.
fn save_and_apply_config(st: &mut DaemonState) {
    if let Err(e) = st.config.save() {
        eprintln!("[lobsterd] saving config failed: {}", e);
    }
    apply_config(st);
}

/// Clipboard text for `clipboard list`: at most 50 characters.
fn clip_preview(text: &str) -> String {
    if text.chars().count() > 50 {
        format!("{}...", text.chars().take(47).collect::<String>())
    } else {
        text.to_string()
    }
}

fn handle_client(mut stream: UnixStream, state: Arc<Mutex<DaemonState>>) {
    let mut reader = BufReader::new(stream.try_clone().expect("Failed to clone socket"));
    let mut line = String::new();

    while let Ok(n) = reader.read_line(&mut line) {
        if n == 0 {
            break;
        }

        let cmd: Result<IpcCommand, _> = serde_json::from_str(&line);
        let resp = match cmd {
            Ok(IpcCommand::Ping) => IpcResponse::Ok(Some("pong".to_string())),
            Ok(IpcCommand::Phone(cmd)) => match lobster_common::phone::phone_request(&cmd) {
                Ok(lobster_common::phone::PhoneReply::Ok { message }) => IpcResponse::Ok(message),
                Ok(lobster_common::phone::PhoneReply::Error { message }) => IpcResponse::Error(message),
                Ok(lobster_common::phone::PhoneReply::State { state }) => IpcResponse::Ok(serde_json::to_string(&state).ok()),
                Err(e) => IpcResponse::Error(e),
            },
            Ok(IpcCommand::Capture(action)) => {
                use lobster_common::ipc::CaptureAction as A;
                match action {
                    A::Start(job) => match recording::start(job) {
                        Ok(path) => IpcResponse::Ok(Some(path)),
                        Err(e) => IpcResponse::Error(e),
                    },
                    A::Stop => match recording::stop() {
                        true => IpcResponse::Ok(Some("stopping".into())),
                        false => IpcResponse::Error("not recording".into()),
                    },
                    A::Status => IpcResponse::Ok(serde_json::to_string(&recording::status()).ok()),
                    A::Replay(what) => match what.as_str() {
                        "save" => match recording::save_replay() {
                            true => IpcResponse::Ok(Some("saving".into())),
                            false => IpcResponse::Error("the replay buffer is off (lobster-ctl screenshot replay on)".into()),
                        },
                        "on" | "off" | "toggle" => {
                            let mut cfg = Config::load();
                            cfg.replay_enabled = match what.as_str() {
                                "on" => true,
                                "off" => false,
                                _ => !cfg.replay_enabled,
                            };
                            match cfg.save() {
                                Ok(()) => IpcResponse::Ok(Some(format!("replay:{}", cfg.replay_enabled))),
                                Err(e) => IpcResponse::Error(e.to_string()),
                            }
                        }
                        other => IpcResponse::Error(format!("unknown replay action '{other}'")),
                    },
                    // Record toggles: stop a running recording, else open the overlay in record mode.
                    A::Record if recording::stop() => IpcResponse::Ok(Some("stopping".into())),
                    a => match send_ui(&lobster_common::UiCommand::Capture(a)) {
                        Ok(_) => IpcResponse::Ok(None),
                        Err(e) => IpcResponse::Error(e),
                    },
                }
            }
            Ok(IpcCommand::Switcher(action)) => match send_ui(&lobster_common::UiCommand::Switcher(action)) {
                Ok(_) => IpcResponse::Ok(None),
                Err(e) => IpcResponse::Error(e),
            },
            Ok(IpcCommand::Canvas(CanvasAction::Arrange)) => match lobster_common::driftwm::arrange_windows() {
                Ok(n) if n == 0 => IpcResponse::Ok(Some("no windows to arrange".to_string())),
                Ok(n) => IpcResponse::Ok(Some(format!("arranged {n} windows"))),
                Err(e) => IpcResponse::Error(e),
            },
            Ok(IpcCommand::DriftWmEffects(effects)) => {
                let mut st = lock_state(&state);
                st.config.driftwm_effects = effects;
                save_and_apply_config(&mut st);
                IpcResponse::Ok(None)
            }
            Ok(IpcCommand::Timer(action)) => {
                let t = timer_action(action);
                IpcResponse::Ok(serde_json::to_string(&t).ok())
            }
            Ok(IpcCommand::Download(action)) => {
                use lobster_common::ipc::DownloadAction as D;
                let ok = |r: Result<(), String>| match r {
                    Ok(()) => IpcResponse::Ok(None),
                    Err(e) => IpcResponse::Error(e),
                };
                match action {
                    D::Add(req) => match dl::add(req) {
                        Ok(id) => IpcResponse::Ok(Some(id.to_string())),
                        Err(e) => IpcResponse::Error(e),
                    },
                    D::Start { id, name, dir } => ok(dl::start(id, name, dir)),
                    D::Decline(id) => ok(dl::decline(id)),
                    D::Pause(id) => ok(dl::pause(id)),
                    D::Open(id) => ok(dl::open(id, false)),
                    D::Card(how) => {
                        let cmd = match how.as_str() {
                            "open" => lobster_common::UiCommand::Open("downloads".into()),
                            "close" => lobster_common::UiCommand::Close,
                            _ => lobster_common::UiCommand::Toggle("downloads".into()),
                        };
                        match send_ui(&cmd) {
                            Ok(_) => IpcResponse::Ok(None),
                            Err(e) => IpcResponse::Error(e),
                        }
                    }
                    D::Show(id) => ok(dl::open(id, true)),
                    D::Resume(id) => ok(dl::resume(id)),
                    D::Cancel(id) => ok(dl::cancel(id, false)),
                    D::Remove(id) => ok(dl::cancel(id, true)),
                    D::Clear => {
                        dl::clear();
                        IpcResponse::Ok(None)
                    }
                    D::List => IpcResponse::Ok(serde_json::to_string(&dl::list()).ok()),
                    D::Inspect(req) => match dl::inspect(req) {
                        Ok(v) => IpcResponse::Ok(Some(v.to_string())),
                        Err(e) => IpcResponse::Error(e),
                    },
                }
            }
            Ok(IpcCommand::Setup) => match open_popup("setup") {
                Ok(msg) => IpcResponse::Ok(Some(msg)),
                Err(e) => IpcResponse::Error(e),
            },
            Ok(IpcCommand::Notes(action)) => {
                let cmd = match action.as_str() {
                    "open" => lobster_common::UiCommand::Open("notes".into()),
                    "close" => lobster_common::UiCommand::Close,
                    _ => lobster_common::UiCommand::Toggle("notes".into()),
                };
                match send_ui(&cmd) {
                    Ok(_) => IpcResponse::Ok(None),
                    Err(e) => IpcResponse::Error(e),
                }
            }
            Ok(IpcCommand::PhoneCard(action)) => {
                let cmd = match action.as_str() {
                    "open" => lobster_common::UiCommand::Open("phone".into()),
                    "close" => lobster_common::UiCommand::Close,
                    _ => lobster_common::UiCommand::Toggle("phone".into()),
                };
                match send_ui(&cmd) {
                    Ok(_) => IpcResponse::Ok(None),
                    Err(e) => IpcResponse::Error(e),
                }
            }
            Ok(IpcCommand::Help) => IpcResponse::Ok(Some("Lobster Drift IPC server active".to_string())),

            Ok(IpcCommand::Lock(LockAction::Status)) => {
                // Never waits for the state: remote input asks this with a short timeout.
                let idle = state.try_lock().map(|st| st.is_idle.load(Ordering::SeqCst)).unwrap_or(false);
                let locked = if LOCK_ACTIVE.load(Ordering::SeqCst) { "locked" } else { "unlocked" };
                IpcResponse::Ok(Some(format!("{locked}, idle={}", idle)))
            }
            Ok(IpcCommand::Lock(LockAction::Lock)) => {
                match lock_screen() {
                    Ok(msg) => IpcResponse::Ok(Some(msg.to_string())),
                    Err(e) => IpcResponse::Error(e),
                }
            }

            Ok(IpcCommand::Launcher(LauncherAction::Query(query))) => {
                let st = lock_state(&state);
                let matches = search_apps(&st.apps, &query);
                let count = matches.len();
                let summary: Vec<String> = matches
                    .into_iter()
                    .take(10)
                    .map(|a| format!("{} ({})", a.name, a.id))
                    .collect();
                IpcResponse::Ok(Some(format!("Matches ({} total):\n{}", count, summary.join("\n"))))
            }

            Ok(IpcCommand::Launcher(LauncherAction::List)) => {
                let st = lock_state(&state);
                let count = st.apps.len();
                let summary: Vec<String> = st.apps
                    .iter()
                    .take(15)
                    .map(|a| format!("{} [{}]", a.name, a.id))
                    .collect();
                IpcResponse::Ok(Some(format!("Installed apps ({} total):\n{}", count, summary.join("\n"))))
            }

            Ok(IpcCommand::Launcher(LauncherAction::Run(id))) => {
                let st = lock_state(&state);
                if let Some(app) = st.apps.iter().find(|a| a.id.eq_ignore_ascii_case(&id)) {
                    match app.launch() {
                        Ok(_) => IpcResponse::Ok(Some(format!("Launched {}", app.name))),
                        Err(e) => IpcResponse::Error(format!("Failed to launch {}: {}", app.name, e)),
                    }
                } else {
                    IpcResponse::Error(format!("No desktop application found with id '{}'", id))
                }
            }

            Ok(IpcCommand::Clipboard(ClipboardAction::List)) => {
                let st = lock_state(&state);
                let count = st.clipboard.items.len();
                let summary: Vec<String> = st.clipboard
                    .items
                    .iter()
                    .take(10)
                    .enumerate()
                    .map(|(i, item)| {
                        let preview = clip_preview(&item.content);
                        format!("[{}] {}", i, preview.replace('\n', " "))
                    })
                    .collect();
                IpcResponse::Ok(Some(format!("Clipboard history ({} items):\n{}", count, summary.join("\n"))))
            }

            Ok(IpcCommand::Clipboard(ClipboardAction::Get(idx))) => {
                let st = lock_state(&state);
                if let Some(item) = st.clipboard.items.get(idx) {
                    IpcResponse::Ok(Some(item.content.clone()))
                } else {
                    IpcResponse::Error(format!("No clipboard entry at index {}", idx))
                }
            }

            Ok(IpcCommand::Clipboard(ClipboardAction::Add(text))) => {
                let mut st = lock_state(&state);
                if st.clipboard.add_text(text) {
                    IpcResponse::Ok(Some("added".to_string()))
                } else {
                    IpcResponse::Ok(Some("filtered_or_duplicate".to_string()))
                }
            }
            Ok(IpcCommand::Clipboard(ClipboardAction::AddImage(bytes))) => {
                let mut st = lock_state(&state);
                if st.clipboard.add_image(&bytes) {
                    IpcResponse::Ok(Some("image_added".to_string()))
                } else {
                    IpcResponse::Ok(Some("image_failed".to_string()))
                }
            }

            Ok(IpcCommand::Clipboard(ClipboardAction::Copy(idx))) => {
                let st = lock_state(&state);
                match st.clipboard.items.get(idx) {
                    Some(item) if item.is_image => {
                        let local = item.image_path.as_deref().unwrap_or("").trim_start_matches("file://").to_string();
                        match std::fs::read(&local) {
                            Ok(bytes) if std::path::Path::new(&local).starts_with(lobster_common::clipboard::get_image_cache_dir()) => {
                                lobster_common::wlclip::copy(&["image/png"], bytes, false);
                                IpcResponse::Ok(Some("copied".to_string()))
                            }
                            _ => IpcResponse::Error(format!("cannot read image {local}")),
                        }
                    }
                    Some(item) => {
                        lobster_common::wlclip::copy_text(&item.content, false);
                        IpcResponse::Ok(Some("copied".to_string()))
                    }
                    None => IpcResponse::Error(format!("No clipboard entry at index {}", idx)),
                }
            }

            Ok(IpcCommand::Clipboard(ClipboardAction::Pin(id, pinned))) => {
                let mut st = lock_state(&state);
                if st.clipboard.set_pinned(&id, pinned) {
                    IpcResponse::Ok(Some(if pinned { "pinned" } else { "unpinned" }.to_string()))
                } else {
                    IpcResponse::Error(format!("No clipboard entry {id}"))
                }
            }
            Ok(IpcCommand::Clipboard(ClipboardAction::Remove(id))) => {
                let mut st = lock_state(&state);
                if st.clipboard.remove(&id) {
                    IpcResponse::Ok(Some("removed".to_string()))
                } else {
                    IpcResponse::Error(format!("No clipboard entry {id}"))
                }
            }
            Ok(IpcCommand::Clipboard(ClipboardAction::Clear)) => {
                let mut st = lock_state(&state);
                st.clipboard.clear();
                IpcResponse::Ok(Some("cleared".to_string()))
            }
            Ok(IpcCommand::Clipboard(ClipboardAction::Toggle)) => {
                match toggle_or_spawn_popup("clipboard") {
                    Ok(msg) => IpcResponse::Ok(Some(msg)),
                    Err(e) => IpcResponse::Error(e),
                }
            }
            Ok(IpcCommand::Clipboard(ClipboardAction::Open)) => {
                match open_popup("clipboard") {
                    Ok(msg) => IpcResponse::Ok(Some(msg)),
                    Err(e) => IpcResponse::Error(e),
                }
            }
            Ok(IpcCommand::Clipboard(ClipboardAction::Close)) => {
                let msg = close_active_popup();
                IpcResponse::Ok(Some(msg))
            }

            Ok(IpcCommand::Wallpaper(WallpaperAction::Toggle)) => {
                match toggle_or_spawn_popup("wallpaper") {
                    Ok(msg) => IpcResponse::Ok(Some(msg)),
                    Err(e) => IpcResponse::Error(e),
                }
            }
            Ok(IpcCommand::Wallpaper(WallpaperAction::Open)) => {
                match open_popup("wallpaper") {
                    Ok(msg) => IpcResponse::Ok(Some(msg)),
                    Err(e) => IpcResponse::Error(e),
                }
            }
            Ok(IpcCommand::Wallpaper(WallpaperAction::Close)) => {
                let msg = close_active_popup();
                IpcResponse::Ok(Some(msg))
            }
            Ok(IpcCommand::Wallpaper(WallpaperAction::Set { path, scheme, mode })) => {
                let daemon = lock_state(&state).config.wallpaper_daemon.clone();
                if daemon == "lobster" && path.exists() {
                    let _ = send_ui(&lobster_common::UiCommand::Wallpaper(path.clone()));
                }
                match lobster_common::wallpaper::set_wallpaper(&path, Some(&daemon), scheme.as_deref(), mode.as_deref()) {
                    Ok(_) => {
                        let mut st = lock_state(&state);
                        st.theme = Theme::load();
                        IpcResponse::Ok(Some(format!("Wallpaper set: {}", path.display())))
                    }
                    Err(e) => IpcResponse::Error(format!("Failed to set wallpaper: {}", e)),
                }
            }
            Ok(IpcCommand::BluetoothSend { address, files }) => {
                obex::send(address, files);
                IpcResponse::Ok(Some("sending".to_string()))
            }
            Ok(IpcCommand::Wallpaper(WallpaperAction::Get)) => {
                if let Some(wp) = lobster_common::wallpaper::get_current_wallpaper() {
                    IpcResponse::Ok(Some(wp.display().to_string()))
                } else {
                    IpcResponse::Ok(Some("No wallpaper recorded".to_string()))
                }
            }
            Ok(IpcCommand::Theme(ThemeAction::Reload)) => {
                let mut st = lock_state(&state);
                st.theme = Theme::load();
                IpcResponse::Ok(Some("Theme palette reloaded".to_string()))
            }
            Ok(IpcCommand::Theme(ThemeAction::GetPalette)) => {
                let st = lock_state(&state);
                let json = serde_json::to_string_pretty(&st.theme).unwrap_or_default();
                IpcResponse::Ok(Some(json))
            }

            Ok(IpcCommand::Media(MediaAction::Status)) => {
                if let Some(track) = lobster_common::media::query_current_media() {
                    IpcResponse::Ok(Some(format!(
                        "[{}] {} - {} ({})",
                        track.status, track.artist, track.title, track.player
                    )))
                } else {
                    IpcResponse::Ok(Some("No active media playback".to_string()))
                }
            }
            Ok(IpcCommand::Media(MediaAction::PlayPause)) => {
                match lobster_common::media::play_pause() {
                    Ok(_) => IpcResponse::Ok(Some("Toggled playback".to_string())),
                    Err(e) => IpcResponse::Error(e),
                }
            }
            Ok(IpcCommand::Media(MediaAction::Next)) => {
                match lobster_common::media::next() {
                    Ok(_) => IpcResponse::Ok(Some("Skipped to next track".to_string())),
                    Err(e) => IpcResponse::Error(e),
                }
            }
            Ok(IpcCommand::Media(MediaAction::Previous)) => {
                match lobster_common::media::previous() {
                    Ok(_) => IpcResponse::Ok(Some("Skipped to previous track".to_string())),
                    Err(e) => IpcResponse::Error(e),
                }
            }
            Ok(IpcCommand::Media(MediaAction::Stop)) => {
                match lobster_common::media::stop() {
                    Ok(_) => IpcResponse::Ok(Some("Stopped playback".to_string())),
                    Err(e) => IpcResponse::Error(e),
                }
            }

            Ok(IpcCommand::Launcher(LauncherAction::Toggle)) => {
                match toggle_or_spawn_popup("launcher") {
                    Ok(msg) => IpcResponse::Ok(Some(msg)),
                    Err(e) => IpcResponse::Error(e),
                }
            }
            Ok(IpcCommand::Launcher(LauncherAction::Open)) => {
                match open_popup("launcher") {
                    Ok(msg) => IpcResponse::Ok(Some(msg)),
                    Err(e) => IpcResponse::Error(e),
                }
            }
            Ok(IpcCommand::Launcher(LauncherAction::Close)) => {
                let msg = close_active_popup();
                IpcResponse::Ok(Some(msg))
            }

            Ok(IpcCommand::Search(SearchAction::Toggle)) => {
                match toggle_or_spawn_popup("search") {
                    Ok(msg) => IpcResponse::Ok(Some(msg)),
                    Err(e) => IpcResponse::Error(e),
                }
            }
            Ok(IpcCommand::Search(SearchAction::Open)) => {
                match open_popup("search") {
                    Ok(msg) => IpcResponse::Ok(Some(msg)),
                    Err(e) => IpcResponse::Error(e),
                }
            }
            Ok(IpcCommand::Search(SearchAction::Close)) => {
                let msg = close_active_popup();
                IpcResponse::Ok(Some(msg))
            }

            Ok(IpcCommand::Search(SearchAction::SetQuery(query))) => match send_ui(&lobster_common::UiCommand::Search(query)) {
                Ok(_) => IpcResponse::Ok(Some("search_opened".into())),
                Err(e) => IpcResponse::Error(e),
            },
            Ok(IpcCommand::Search(SearchAction::GetResults(query))) => {
                let st = lock_state(&state);
                let app_matches = search_apps(&st.apps, &query);
                let file_matches = lobster_common::search_files(&query, 10);

                let mut sections = Vec::new();
                if !app_matches.is_empty() {
                    sections.push("== Applications ==".to_string());
                    for a in app_matches.iter().take(5) {
                        sections.push(format!("  • {} ({})", a.name, a.id));
                    }
                }
                if !file_matches.is_empty() {
                    sections.push("== Files & Folders ==".to_string());
                    for f in file_matches.iter().take(8) {
                        let kind = if f.is_dir { "[DIR]" } else { "[FILE]" };
                        sections.push(format!("  • {} {} ({})", kind, f.name, f.path));
                    }
                }

                if sections.is_empty() {
                    IpcResponse::Ok(Some(format!("No results for '{}'", query)))
                } else {
                    IpcResponse::Ok(Some(sections.join("\n")))
                }
            }

            Ok(IpcCommand::Notif(NotifAction::Toggle)) => {
                match toggle_or_spawn_popup("notif-center") {
                    Ok(msg) => IpcResponse::Ok(Some(msg)),
                    Err(e) => IpcResponse::Error(e),
                }
            }
            Ok(IpcCommand::Notif(NotifAction::Open)) => {
                match open_popup("notif-center") {
                    Ok(msg) => IpcResponse::Ok(Some(msg)),
                    Err(e) => IpcResponse::Error(e),
                }
            }
            Ok(IpcCommand::Notif(NotifAction::Close)) => {
                let msg = close_active_popup();
                IpcResponse::Ok(Some(msg))
            }
            Ok(IpcCommand::Notif(NotifAction::Send { app_name, summary, body })) => {
                let mut notif = Notification::new(0, app_name, summary, body);
                let silent = {
                    let mut st = lock_state(&state);
                    notif.id = st.notifications.add(notif.clone());
                    st.quiet_for(&notif.app_name, "")
                };
                let id = notif.id;
                if !silent {
                    send_notif(popup_for(&notif));
                }
                IpcResponse::Ok(Some(format!("notification_id:{}", id)))
            }
            Ok(IpcCommand::Notif(NotifAction::List)) => {
                let st = lock_state(&state);
                if st.notifications.notifications.is_empty() {
                    IpcResponse::Ok(Some("No notifications in history".to_string()))
                } else {
                    let mut lines = Vec::new();
                    for n in st.notifications.notifications.iter().take(20) {
                        lines.push(format!("[#{}] [{}] {} - {}", n.id, n.app_name, n.summary, n.body));
                    }
                    IpcResponse::Ok(Some(lines.join("\n")))
                }
            }
            Ok(IpcCommand::Notif(NotifAction::Clear)) => {
                send_notif(lobster_common::NotifOverlayMessage::Dismiss { id: 0 });
                let mut st = lock_state(&state);
                let ids: Vec<u32> = st.notifications.notifications.iter().map(|n| n.id).collect();
                st.notifications.clear();
                drop(st);
                for id in ids {
                    notifd::emit_closed(id, notifd::CLOSED_DISMISSED);
                }
                IpcResponse::Ok(Some("Notifications cleared".to_string()))
            }
            Ok(IpcCommand::Notif(NotifAction::Silent(want))) => {
                let mut st = lock_state(&state);
                st.silent = want.unwrap_or(!st.silent);
                IpcResponse::Ok(Some(format!("silent:{}", st.silent)))
            }
            Ok(IpcCommand::Notif(NotifAction::ClearApp(app))) => {
                let key = app.to_lowercase();
                let ids: Vec<u32> = {
                    let mut st = lock_state(&state);
                    let ids: Vec<u32> = st.notifications.notifications.iter().filter(|n| n.app_name.to_lowercase() == key).map(|n| n.id).collect();
                    for id in &ids {
                        st.notifications.remove(*id);
                    }
                    ids
                };
                for id in &ids {
                    send_notif(lobster_common::NotifOverlayMessage::Dismiss { id: *id });
                    notifd::emit_closed(*id, notifd::CLOSED_DISMISSED);
                }
                IpcResponse::Ok(Some(format!("cleared:{}", ids.len())))
            }
            Ok(IpcCommand::Notif(NotifAction::Reply { id, text })) => {
                // Inline reply: the app gets the text, then the notification closes.
                notifd::emit_replied(id, &text);
                send_notif(lobster_common::NotifOverlayMessage::Dismiss { id });
                lock_state(&state).notifications.remove(id);
                notifd::emit_closed(id, notifd::CLOSED_DISMISSED);
                IpcResponse::Ok(Some(format!("replied:{id}")))
            }
            Ok(IpcCommand::Notif(NotifAction::Invoke { id, action })) => {
                // Tell the app, then close the notification (spec: unless "resident").
                notifd::emit_action(id, &action);
                send_notif(lobster_common::NotifOverlayMessage::Dismiss { id });
                lock_state(&state).notifications.remove(id);
                notifd::emit_closed(id, notifd::CLOSED_DISMISSED);
                IpcResponse::Ok(Some(format!("invoked:{id}:{action}")))
            }
            Ok(IpcCommand::Notif(NotifAction::State)) => {
                let st = lock_state(&state);
                let flags = lobster_common::ipc::DaemonFlags { silent: st.silent, auto_silent: st.auto_silent, caffeinate: CAFFEINATE.load(Ordering::SeqCst), game_mode: GAME_MODE.load(Ordering::SeqCst), timer: *TIMER.lock().unwrap() };
                IpcResponse::Ok(serde_json::to_string(&flags).ok())
            }
            Ok(IpcCommand::Calendar(action)) => {
                let cmd = match action.as_str() {
                    "open" => lobster_common::UiCommand::Open("calendar".into()),
                    "close" => lobster_common::UiCommand::Close,
                    _ => lobster_common::UiCommand::Toggle("calendar".into()),
                };
                match send_ui(&cmd) {
                    Ok(_) => IpcResponse::Ok(None),
                    Err(e) => IpcResponse::Error(e),
                }
            }
            Ok(IpcCommand::CalendarRefresh) => {
                calendar::refresh_eds();
                IpcResponse::Ok(None)
            }
            Ok(IpcCommand::GameMode(want)) => {
                let on = want.unwrap_or(!GAME_MODE.load(Ordering::SeqCst));
                set_game_mode(&state, on);
                IpcResponse::Ok(Some(format!("game_mode:{on}")))
            }
            Ok(IpcCommand::Caffeinate(want)) => {
                let on = want.unwrap_or(!CAFFEINATE.load(Ordering::SeqCst));
                match set_caffeinate(on) {
                    Ok(()) => IpcResponse::Ok(Some(format!("caffeinate:{}", on))),
                    Err(e) => IpcResponse::Error(e),
                }
            }
            Ok(IpcCommand::Notif(NotifAction::AutoSilent(on))) => {
                let mut st = lock_state(&state);
                if st.auto_silent != on {
                    eprintln!("[lobsterd] focus: auto silent {}", if on { "on" } else { "off" });
                }
                st.auto_silent = on;
                IpcResponse::Ok(Some(format!("auto_silent:{on}")))
            }
            Ok(IpcCommand::Notif(NotifAction::Snooze { id, secs })) => {
                send_notif(lobster_common::NotifOverlayMessage::Dismiss { id });
                let until = now_secs() + secs.max(60);
                if lock_state(&state).notifications.snooze(id, until) {
                    IpcResponse::Ok(Some(format!("Snoozed notification #{id}")))
                } else {
                    IpcResponse::Error(format!("Notification #{} not found", id))
                }
            }
            Ok(IpcCommand::Notif(NotifAction::Dismiss(id))) => {
                send_notif(lobster_common::NotifOverlayMessage::Dismiss { id });
                let removed = lock_state(&state).notifications.remove(id);
                if removed {
                    notifd::emit_closed(id, notifd::CLOSED_DISMISSED);
                    IpcResponse::Ok(Some(format!("Dismissed notification #{}", id)))
                } else {
                    IpcResponse::Error(format!("Notification #{} not found", id))
                }
            }

            Ok(IpcCommand::Osd(OsdAction::VolumeDelta(delta))) => {
                match lobster_common::hardware::change_volume(delta) {
                    Ok(new_vol) => {
                        show_osd("volume", &new_vol.to_string());
                        IpcResponse::Ok(Some(format!("volume:{}%", new_vol)))
                    }
                    Err(e) => IpcResponse::Error(e),
                }
            }
            Ok(IpcCommand::Osd(OsdAction::VolumeMute)) => {
                match lobster_common::hardware::toggle_mute() {
                    Ok(muted) => {
                        let (vol, _) = lobster_common::hardware::get_volume().unwrap_or((0, false));
                        let display_vol = if muted { 0 } else { vol };
                        show_osd("volume", &display_vol.to_string());
                        IpcResponse::Ok(Some(format!("muted:{}", muted)))
                    }
                    Err(e) => IpcResponse::Error(e),
                }
            }
            Ok(IpcCommand::Osd(OsdAction::Volume(val))) => {
                if let Ok(pct) = val.parse::<u32>() {
                    let _ = lobster_common::hardware::set_volume(pct);
                }
                eprintln!("[lobsterd] Showing Volume OSD: {}", val);
                show_osd("volume", &val);
                IpcResponse::Ok(Some(format!("osd_volume:{}", val)))
            }
            Ok(IpcCommand::Osd(OsdAction::BrightnessDelta(delta))) => {
                match lobster_common::hardware::change_brightness(delta) {
                    Ok(new_bri) => {
                        show_osd("brightness", &new_bri.to_string());
                        IpcResponse::Ok(Some(format!("brightness:{}%", new_bri)))
                    }
                    Err(e) => IpcResponse::Error(e),
                }
            }
            Ok(IpcCommand::Osd(OsdAction::Brightness(val))) => {
                if let Ok(pct) = val.parse::<u32>() {
                    let _ = lobster_common::hardware::set_brightness(pct);
                }
                eprintln!("[lobsterd] Showing Brightness OSD: {}", val);
                show_osd("brightness", &val);
                IpcResponse::Ok(Some(format!("osd_brightness:{}", val)))
            }

            Ok(IpcCommand::BlueLight(BlueLightAction::Toggle)) => {
                let mut st = lock_state(&state);
                st.config.blue_light_enabled = !st.config.blue_light_enabled;
                let enabled = st.config.blue_light_enabled;
                save_and_apply_config(&mut st);
                IpcResponse::Ok(Some(format!("enabled:{}", enabled)))
            }
            Ok(IpcCommand::BlueLight(BlueLightAction::ManualToggle)) => {
                let mut st = lock_state(&state);
                st.config.blue_light_manual_on = !st.config.blue_light_manual_on;
                let manual_on = st.config.blue_light_manual_on;
                save_and_apply_config(&mut st);
                IpcResponse::Ok(Some(format!("manual_on:{}", manual_on)))
            }
            Ok(IpcCommand::BlueLight(BlueLightAction::Dump)) => {
                let st = lock_state(&state);
                let data = serde_json::to_string(&st.bluelight.status()).unwrap_or_default();
                IpcResponse::Ok(Some(data))
            }

            Ok(IpcCommand::ColorPicker(action)) => {
                // The picker overlay lives in lobster-ui (picker.rs); it copies the colour itself.
                let what = match action {
                    ColorPickerAction::Close => "close",
                    ColorPickerAction::Toggle => "toggle",
                    ColorPickerAction::Open | ColorPickerAction::Pick => "open",
                };
                match send_ui(&lobster_common::UiCommand::ColorPicker(what.to_string())) {
                    Ok(_) => IpcResponse::Ok(Some(format!("colorpicker_{what}"))),
                    Err(e) => IpcResponse::Error(e),
                }
            }

            Ok(IpcCommand::Emoji(EmojiAction::Search(q))) => {
                let st = lock_state(&state);
                let matches = lobster_common::search_emojis(&st.emojis, &q, None, 10);
                if matches.is_empty() {
                    IpcResponse::Ok(Some(format!("No emojis found for '{}'", q)))
                } else {
                    let mut lines = Vec::new();
                    for m in matches {
                        lines.push(format!("{}  {} ({})", m.emoji, m.name, m.category));
                    }
                    IpcResponse::Ok(Some(lines.join("\n")))
                }
            }
            Ok(IpcCommand::Emoji(EmojiAction::Copy(glyph))) => {
                let mut st = lock_state(&state);
                st.clipboard.add_text(glyph.clone());
                IpcResponse::Ok(Some(format!("Copied '{}' to clipboard", glyph)))
            }
            Ok(IpcCommand::Emoji(EmojiAction::List)) => {
                let st = lock_state(&state);
                let mut lines = Vec::new();
                for m in st.emojis.iter().take(20) {
                    lines.push(format!("{}  {}", m.emoji, m.name));
                }
                IpcResponse::Ok(Some(lines.join("\n")))
            }
            Ok(IpcCommand::Emoji(EmojiAction::Toggle)) => {
                match toggle_or_spawn_popup("emoji") {
                    Ok(msg) => IpcResponse::Ok(Some(msg)),
                    Err(e) => IpcResponse::Error(e),
                }
            }

            Ok(IpcCommand::Power(PowerAction::Toggle)) => {
                match toggle_or_spawn_popup("power") {
                    Ok(msg) => IpcResponse::Ok(Some(msg)),
                    Err(e) => IpcResponse::Error(e),
                }
            }
            Ok(IpcCommand::Power(PowerAction::Open)) => {
                match open_popup("power") {
                    Ok(msg) => IpcResponse::Ok(Some(msg)),
                    Err(e) => IpcResponse::Error(e),
                }
            }
            Ok(IpcCommand::Power(PowerAction::Close)) => {
                let msg = close_active_popup();
                IpcResponse::Ok(Some(msg))
            }
            Ok(IpcCommand::Power(act)) => {
                match lobster_common::power::execute_power(act) {
                    Ok(msg) => IpcResponse::Ok(Some(msg)),
                    Err(e) => IpcResponse::Error(e),
                }
            }

            Ok(IpcCommand::Settings(SettingsAction::Toggle)) => {
                match toggle_or_spawn_popup("settings") {
                    Ok(msg) => IpcResponse::Ok(Some(msg)),
                    Err(e) => IpcResponse::Error(e),
                }
            }
            Ok(IpcCommand::Settings(SettingsAction::OpenTab(tab))) => match send_ui(&lobster_common::UiCommand::SettingsTab(tab as usize)) {
                Ok(_) => IpcResponse::Ok(Some("settings_opened".into())),
                Err(e) => IpcResponse::Error(e),
            },
            Ok(IpcCommand::Settings(SettingsAction::Open)) => {
                match open_popup("settings") {
                    Ok(msg) => IpcResponse::Ok(Some(msg)),
                    Err(e) => IpcResponse::Error(e),
                }
            }
            Ok(IpcCommand::Settings(SettingsAction::Close)) => {
                let msg = close_active_popup();
                IpcResponse::Ok(Some(msg))
            }

            Ok(IpcCommand::DesktopEdit(DesktopEditAction::Toggle)) => {
                match send_ui(&lobster_common::UiCommand::EditMode("toggle".into())) {
                    Ok(msg) => IpcResponse::Ok(Some(msg)),
                    Err(e) => IpcResponse::Error(e),
                }
            }
            Ok(IpcCommand::DesktopEdit(DesktopEditAction::Open)) => {
                match send_ui(&lobster_common::UiCommand::EditMode("open".into())) {
                    Ok(msg) => IpcResponse::Ok(Some(msg)),
                    Err(e) => IpcResponse::Error(e),
                }
            }
            Ok(IpcCommand::DesktopEdit(DesktopEditAction::Close) | IpcCommand::DesktopEdit(DesktopEditAction::Discard)) => {
                match send_ui(&lobster_common::UiCommand::EditMode("close".into())) {
                    Ok(_) => IpcResponse::Ok(Some("edit_mode_closed".to_string())),
                    Err(e) => IpcResponse::Error(e),
                }
            }
            Ok(IpcCommand::DesktopEdit(DesktopEditAction::Status)) => {
                IpcResponse::Ok(Some("edit mode state is owned by lobster-ui".to_string()))
            }
            Ok(IpcCommand::DesktopEdit(DesktopEditAction::Reset)) => {
                let mut cfg = lobster_common::Config::load();
                cfg.desktop_layout = lobster_common::config::DesktopLayoutConfig::default();
                let _ = cfg.save();
                IpcResponse::Ok(Some("desktop_layout_reset".to_string()))
            }
            Ok(IpcCommand::DesktopEdit(DesktopEditAction::Save)) => {
                IpcResponse::Ok(Some("saved".to_string()))
            }

            Ok(IpcCommand::Network(NetworkAction::Status)) => {
                let st = lobster_common::network::get_network_status();
                if st.connected {
                    IpcResponse::Ok(Some(format!(
                        "Connected via {} (SSID: {}, Signal: {}%, IP: {})",
                        st.kind,
                        st.ssid.unwrap_or_else(|| "N/A".to_string()),
                        st.signal,
                        st.ip.unwrap_or_else(|| "N/A".to_string())
                    )))
                } else {
                    IpcResponse::Ok(Some("Network disconnected".to_string()))
                }
            }
            Ok(IpcCommand::Network(NetworkAction::ToggleWifi)) => {
                match lobster_common::network::toggle_wifi() {
                    Ok(enabled) => IpcResponse::Ok(Some(format!("wifi_enabled:{}", enabled))),
                    Err(e) => IpcResponse::Error(e),
                }
            }

            Ok(IpcCommand::Bluetooth(BluetoothAction::Status)) => {
                let st = lobster_common::network::get_bluetooth_status();
                if st.connected {
                    IpcResponse::Ok(Some(format!(
                        "Connected: {} (Battery: {:?}%)",
                        st.name.unwrap_or_else(|| "Device".to_string()),
                        st.battery.unwrap_or(0)
                    )))
                } else {
                    IpcResponse::Ok(Some("Bluetooth disconnected".to_string()))
                }
            }
            Ok(IpcCommand::Bluetooth(BluetoothAction::Toggle)) => {
                match lobster_common::network::toggle_bluetooth() {
                    Ok(powered) => IpcResponse::Ok(Some(format!("bluetooth_powered:{}", powered))),
                    Err(e) => IpcResponse::Error(e),
                }
            }

            Ok(IpcCommand::Keybinds(KeybindsAction::List)) => {
                let binds = lobster_common::keybinds::load_keybinds();
                let mut lines = Vec::new();
                for b in binds {
                    lines.push(format!("[{}] {} + {} -> {}", b.category, b.mods, b.key, b.action));
                }
                IpcResponse::Ok(Some(lines.join("\n")))
            }
            Ok(IpcCommand::Keybinds(KeybindsAction::Toggle)) => {
                match toggle_or_spawn_popup("keybinds") {
                    Ok(msg) => IpcResponse::Ok(Some(msg)),
                    Err(e) => IpcResponse::Error(e),
                }
            }
            Ok(IpcCommand::Keybinds(KeybindsAction::Open)) => {
                match open_popup("keybinds") {
                    Ok(msg) => IpcResponse::Ok(Some(msg)),
                    Err(e) => IpcResponse::Error(e),
                }
            }
            Ok(IpcCommand::Keybinds(KeybindsAction::Edit(rules))) => {
                let name = if rules { "window-rules" } else { "shortcuts" };
                match send_ui(&lobster_common::UiCommand::Open(name.into())) {
                    Ok(_) => IpcResponse::Ok(None),
                    Err(e) => IpcResponse::Error(e),
                }
            }
            Ok(IpcCommand::Keybinds(KeybindsAction::Close)) => {
                let msg = close_active_popup();
                IpcResponse::Ok(Some(msg))
            }

            Ok(IpcCommand::Index(action)) => {
                use lobster_common::ipc::IndexAction;
                let (mut status, message) = INDEX_STATE.lock().unwrap().clone();
                if status.is_empty() {
                    status = "idle".into();
                }
                match action {
                    IndexAction::Rebuild if status == "running" => IpcResponse::Error("Index rebuild already running".into()),
                    IndexAction::Rebuild => {
                        *INDEX_STATE.lock().unwrap() = ("running".into(), "Rebuilding index".into());
                        std::thread::spawn(|| {
                            let r = lobster_common::files::rebuild_index(|| {});
                            *INDEX_STATE.lock().unwrap() = match r {
                                Ok(()) => ("success".into(), "Index updated".into()),
                                Err(e) => ("failed".into(), e),
                            };
                        });
                        IpcResponse::Ok(Some("Index rebuild started".into()))
                    }
                    IndexAction::Status => IpcResponse::Ok(Some(format!(
                        "status={status}, last_indexed={}",
                        lobster_common::files::last_indexed().unwrap_or_else(|| "never".into())
                    ))),
                    IndexAction::Message => IpcResponse::Ok(Some(message)),
                    IndexAction::LastIndexed => IpcResponse::Ok(lobster_common::files::last_indexed()),
                    IndexAction::LastError => IpcResponse::Ok(Some(if status == "failed" { message } else { String::new() })),
                }
            }
            Ok(IpcCommand::Depth(DepthAction::Status)) => {
                let st = lobster_common::depth::get_depth_status();
                IpcResponse::Ok(Some(format!(
                    "model_available={}, mask_available={}, mask_path={:?}",
                    st.has_model, st.has_mask, st.mask_path
                )))
            }
            Ok(IpcCommand::Depth(DepthAction::Generate)) => {
                let st = lock_state(&state);
                if !st.config.depth_enabled {
                    IpcResponse::Error("The depth effect is turned off".to_string())
                } else if lobster_common::wallpaper::get_current_wallpaper().is_none() {
                    IpcResponse::Error("No wallpaper recorded to generate depth for".to_string())
                } else {
                    // Slow on a cache miss: the worker publishes the mask when it is ready.
                    st.depth.generate();
                    IpcResponse::Ok(Some("Generating depth mask".to_string()))
                }
            }
            Ok(IpcCommand::Depth(DepthAction::Clear)) => {
                match lobster_common::depth::clear_depth() {
                    Ok(_) => IpcResponse::Ok(Some("Depth masks cleared".to_string())),
                    Err(e) => IpcResponse::Error(e),
                }
            }

            Ok(cmd) => {
                eprintln!("[lobsterd] Received command: {:?}", cmd);
                IpcResponse::Ok(Some("dispatched".to_string()))
            }
            Err(e) => IpcResponse::Error(format!("Invalid command: {}", e)),
        };

        if let Ok(mut payload) = serde_json::to_string(&resp) {
            payload.push('\n');
            let _ = stream.write_all(payload.as_bytes());
        }
        line.clear();
    }
}

/// The notification sound, once for a burst of notifications arriving together. Returns how
/// long until the sound is heard.
fn play_notification_sound() -> std::time::Duration {
    static LAST: std::sync::Mutex<Option<std::time::Instant>> = std::sync::Mutex::new(None);
    let cfg = lobster_common::Config::load();
    if !cfg.notification_sound {
        return std::time::Duration::ZERO;
    }
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if last.is_some_and(|t| t.elapsed() < std::time::Duration::from_millis(400)) {
        return std::time::Duration::ZERO;
    }
    *last = Some(std::time::Instant::now());
    lobster_common::sound::play(&cfg.notification_sound_file)
}

/// A popup waits this long at most for a sound that has to wake the speaker first.
const POPUP_DELAY: std::time::Duration = std::time::Duration::from_millis(500);

struct QueuedPopup {
    due: std::time::Instant,
    message: lobster_common::NotifOverlayMessage,
    /// The stored notification it shows: nothing is shown if that was closed meanwhile.
    stored: Option<(std::sync::Weak<Mutex<DaemonState>>, u32)>,
}

/// Show a popup after `delay`. Popups always appear in the order they arrived.
fn show_popup(message: lobster_common::NotifOverlayMessage, delay: std::time::Duration, stored: Option<(std::sync::Weak<Mutex<DaemonState>>, u32)>) {
    static QUEUE: std::sync::OnceLock<std::sync::mpsc::Sender<QueuedPopup>> = std::sync::OnceLock::new();
    let queue = QUEUE.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<QueuedPopup>();
        std::thread::spawn(move || {
            for popup in rx {
                std::thread::sleep(popup.due.saturating_duration_since(std::time::Instant::now()));
                let closed = popup.stored.is_some_and(|(state, id)| state.upgrade().is_none_or(|s| lock_state(&s).notifications.get(id).is_none()));
                if !closed {
                    send_notif(popup.message);
                }
            }
        });
        tx
    });
    let _ = queue.send(QueuedPopup { due: std::time::Instant::now() + delay, message, stored });
}

/// Settings, their snapshots and the calendar cache are owner-only (older versions wrote them
/// readable by every user).
fn tighten_private_files() {
    use std::os::unix::fs::PermissionsExt;
    let cfg = Config::config_path();
    for (p, mode) in [(cfg.parent().map(std::path::Path::to_path_buf), 0o700), (Some(cfg.clone()), 0o600), (Some(lobster_common::calendar::cache_path()), 0o600)] {
        if let Some(p) = p.filter(|p| p.exists()) {
            let _ = std::fs::set_permissions(&p, std::fs::Permissions::from_mode(mode));
        }
    }
    lobster_common::config_history::tighten();
}

fn main() {
    println!("Starting Lobster Drift Daemon (lobsterd)...");

    // Claim the IPC socket before starting anything else. A second lobsterd (e.g. started by
    // both systemd and the compositor) must exit here without spawning desktop widgets,
    // clipboard watchers or the D-Bus bridge, otherwise those children are orphaned.
    let socket_path = get_socket_path();
    if socket_path.exists() {
        // Probe if another instance is actively responding
        if UnixStream::connect(&socket_path).is_ok() {
            eprintln!("[lobsterd] Another active lobsterd instance is already running on '{}'. Exiting.", socket_path.display());
            std::process::exit(0);
        }
        // Stale socket from crash/reboot: safely remove
        let _ = fs::remove_file(&socket_path);
    }

    if let Some(parent) = socket_path.parent() {
        let _ = fs::create_dir_all(parent);
    }

    let listener = match UnixListener::bind(&socket_path) {
        Ok(l) => l,
        Err(e) => {
            eprintln!("Failed to bind IPC socket at '{}': {}", socket_path.display(), e);
            std::process::exit(1);
        }
    };

    let cfg = Config::load();
    let theme = Theme::load();
    println!("Loaded config (idle timeout: {}m, blur: {})", cfg.idle_timeout, cfg.blur_enabled);
    println!("Loaded theme background: {}", theme.background);

    let gamma = gamma::start();
    let bluelight = BlueLight::start(&cfg, gamma.clone());
    let depth = depth::Depth::start(&cfg);
    let apps = load_all_desktop_apps();
    println!("Loaded {} desktop application entries.", apps.len());

    // Lobster Drift's cache holds clipboard and notification history: owner-only.
    if let Ok(home) = std::env::var("HOME") {
        let _ = lobster_common::clipboard::private_dir(&std::path::PathBuf::from(home).join(".cache/lobster"));
    }
    let mut clipboard = ClipboardStore::load();
    // Re-apply the sensitivity filter to stored history and tighten file permissions.
    let purged = clipboard.purge_sensitive();
    if purged > 0 {
        eprintln!("[lobsterd/clipboard] removed {purged} stored entries that look sensitive");
    }
    let _ = clipboard.save();
    println!("Loaded {} clipboard history entries.", clipboard.items.len());

    let notifications = NotificationStore::load();
    notifications.save(); // rewrite with owner-only permissions
    println!("Loaded {} notification entries.", notifications.notifications.len());

    let emojis = lobster_common::load_emojis();
    println!("Loaded {} emoji entries.", emojis.len());

    let is_idle = Arc::new(AtomicBool::new(false));
    let idle_start = idle_settings(&cfg);

    apply_blur(&cfg);
    apply_driftwm_effects(&cfg);
    apply_phone(&cfg);
    mpd::apply(&cfg);
    obex::apply(&cfg);
    battery::apply(&cfg);
    drives::apply(&cfg);
    downloads::apply(&cfg);
    release_check::apply(&cfg);
    dl::init();
    tighten_private_files();
    calendar::apply(&cfg);
    goa_watch::start();
    recording::apply_replay(&cfg);
    displays::apply(&cfg);
    let state = Arc::new(Mutex::new(DaemonState {
        config: cfg,
        theme,
        bluelight,
        depth,
        idle: None,
        apps,
        is_idle: Arc::clone(&is_idle),
        clipboard,
        notifications,
        emojis,
        silent: false,
        auto_silent: false,
    }));
    start_silent_schedule(Arc::clone(&state));
    start_snooze_waker(Arc::clone(&state));

    let dimmer = dimmer::Dimmer::start(gamma.clone());
    let idle = idle::start_idle_monitor(
        idle_start,
        is_idle,
        Box::new(move || {
            if let Err(e) = lock_screen() {
                eprintln!("[lobsterd/idle] lock failed: {}", e);
            }
        }),
        // 30 s before the lock the brightness fades to half (dimmer.rs).
        Box::new(move |dim| {
            dimmer.dim(dim);
            IDLE_DIMMED.store(dim, Ordering::SeqCst);
            update_away();
        }),
        Box::new(|away| {
            IDLE_AWAY.store(away, Ordering::SeqCst);
            update_away();
        }),
    );
    {
        let mut st = lock_state(&state);
        st.idle = idle;
        let watch_state = Arc::clone(&state);
        config_watch::start(&st.config, move |cfg| {
            let mut st = lock_state(&watch_state);
            st.config = cfg;
            apply_config(&st);
        });
    }

    // Autostart persistent desktop widgets layer surface if Wayland environment is active
    if std::env::var("WAYLAND_DISPLAY").is_ok() || std::env::var("WAYLAND_SOCKET").is_ok() {
        // One resident lobster-ui hosts the desktop widgets and every overlay.
        // First start: Lobster Drift's own wallpaper (and colours from it) before the background shows.
        let default_cfg = lock_state(&state).config.clone();
        if let Some(wp) = lobster_common::wallpaper::apply_default_if_unset(&default_cfg) {
            eprintln!("[lobsterd] No wallpaper yet: showing {}", wp.display());
            lock_state(&state).theme = Theme::load();
        }
        eprintln!("[lobsterd] Starting resident lobster-ui daemon...");
        ensure_ui_daemon();
        start_clipboard_daemon(Arc::clone(&state));
        start_clipboard_pruner(Arc::clone(&state));
        stop_python_bridge();
        notifd::start(Arc::new(NotifHandler { state: Arc::downgrade(&state) }));
        if lock_marker().exists() {
            eprintln!("[lobsterd] the session was locked when lobsterd stopped; restoring the lock screen");
            if let Err(e) = lock_screen() {
                eprintln!("[lobsterd] restoring the lock screen failed: {e}");
            }
        }
    }

    println!("Lobster Drift IPC listening on '{}'", socket_path.display());

    for stream in listener.incoming() {
        match stream {
            Ok(s) => {
                let st = Arc::clone(&state);
                std::thread::spawn(move || {
                    handle_client(s, st);
                });
            }
            Err(e) => eprintln!("Error accepting IPC connection: {}", e),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clipboard_preview_cuts_on_characters() {
        let text = format!("{}😀 and more text after the emoji", "a".repeat(46));
        assert_eq!(clip_preview(&text), format!("{}😀...", "a".repeat(46)));
        assert_eq!(clip_preview("short"), "short");
        assert_eq!(clip_preview(&"é".repeat(50)), "é".repeat(50));
    }
}

#[cfg(test)]
mod schedule_tests {
    use super::*;

    #[test]
    fn windows_cross_midnight() {
        let (s, e) = (parse_hhmm("23:00").unwrap(), parse_hhmm("07:00").unwrap());
        assert!(in_window(23 * 60 + 30, s, e));
        assert!(in_window(3 * 60, s, e));
        assert!(!in_window(12 * 60, s, e));
        assert!(!in_window(7 * 60, s, e));
        assert!(in_window(13 * 60, parse_hhmm("12:00").unwrap(), parse_hhmm("14:00").unwrap()));
        assert_eq!(parse_hhmm("25:00"), None);
    }
}
