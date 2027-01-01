use std::sync::{LazyLock, Mutex, Once};

use crate::nc::dbus::Bus;
use crate::nc::model::{BtState, NetState};
use crate::waker::Waker;

#[derive(Clone, Debug, Default)]
pub struct PanelStatus {
    pub net: NetState,
    pub bt: BtState,
}

static STATE: LazyLock<Mutex<(u64, PanelStatus)>> = LazyLock::new(|| Mutex::new((0, PanelStatus::default())));
static START: Once = Once::new();

pub fn start(waker: Waker) {
    START.call_once(|| {
        std::thread::Builder::new()
            .name("lobster-panel-status".into())
            .spawn(move || run(waker))
            .ok();
    });
}

pub fn snapshot() -> PanelStatus {
    STATE.lock().unwrap().1.clone()
}

pub fn generation() -> u64 {
    STATE.lock().unwrap().0
}

fn refresh(bus: &Bus) {
    let mut status = PanelStatus::default();
    bus.refresh_network(&mut status.net);
    bus.refresh_bluetooth(&mut status.bt);
    let mut state = STATE.lock().unwrap();
    state.0 = state.0.wrapping_add(1);
    state.1 = status;
    drop(state);
}

fn run(waker: Waker) {
    let Some(bus) = Bus::system() else {
        eprintln!("[lobster-ui/panel-status] no system D-Bus: network and Bluetooth unavailable");
        return;
    };
    let (tx, rx) = std::sync::mpsc::channel();
    Bus::watch(move || tx.send(()).is_ok());
    refresh(&bus);
    waker.wake();
    while rx.recv().is_ok() {
        refresh(&bus);
        waker.wake();
    }
}
