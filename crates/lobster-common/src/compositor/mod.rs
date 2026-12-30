use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

use crate::{alt_tab, driftwm};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CapabilityFlags {
    pub has_window_physics: bool,
    pub has_shaders: bool,
    pub has_color_controls: bool,
}

impl CapabilityFlags {
    pub const fn all() -> Self {
        Self {
            has_window_physics: true,
            has_shaders: true,
            has_color_controls: true,
        }
    }

    pub fn any(self) -> bool {
        self.has_window_physics || self.has_shaders || self.has_color_controls
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProbeState {
    Unknown,
    Ready,
    Unavailable,
}

pub trait CompositorBackend: Send + Sync {
    fn name(&self) -> &'static str;
    fn capabilities(&self) -> CapabilityFlags;
    fn probe_state(&self) -> ProbeState;
    fn probe(&self) -> Result<CapabilityFlags, String>;

    fn has_window_physics(&self) -> bool {
        self.capabilities().has_window_physics
    }

    fn has_shaders(&self) -> bool {
        self.capabilities().has_shaders
    }

    fn has_color_controls(&self) -> bool {
        self.capabilities().has_color_controls
    }
}

struct DriftwmState {
    flags: CapabilityFlags,
    probe: ProbeState,
}

pub struct DriftwmBackend {
    state: Mutex<DriftwmState>,
}

impl DriftwmBackend {
    pub const fn new() -> Self {
        Self {
            state: Mutex::new(DriftwmState {
                flags: CapabilityFlags {
                    has_window_physics: false,
                    has_shaders: false,
                    has_color_controls: false,
                },
                probe: ProbeState::Unknown,
            }),
        }
    }
}

impl Default for DriftwmBackend {
    fn default() -> Self {
        Self::new()
    }
}

impl CompositorBackend for DriftwmBackend {
    fn name(&self) -> &'static str {
        "driftwm"
    }

    fn capabilities(&self) -> CapabilityFlags {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).flags
    }

    fn probe_state(&self) -> ProbeState {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).probe
    }

    fn probe(&self) -> Result<CapabilityFlags, String> {
        let result = if driftwm::available() {
            driftwm::effect_state().map(|_| CapabilityFlags::all())
        } else {
            Err("driftwm is not running".to_string())
        };
        self.finish_probe(result)
    }
}

impl DriftwmBackend {
    fn finish_probe(&self, result: Result<CapabilityFlags, String>) -> Result<CapabilityFlags, String> {
        let (flags, probe) = match &result {
            Ok(flags) => (*flags, ProbeState::Ready),
            Err(_) => (CapabilityFlags::default(), ProbeState::Unavailable),
        };
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        state.flags = flags;
        state.probe = probe;
        result
    }
}

pub struct GenericBackend;

impl CompositorBackend for GenericBackend {
    fn name(&self) -> &'static str {
        "generic"
    }

    fn capabilities(&self) -> CapabilityFlags {
        CapabilityFlags::default()
    }

    fn probe_state(&self) -> ProbeState {
        ProbeState::Ready
    }

    fn probe(&self) -> Result<CapabilityFlags, String> {
        Ok(CapabilityFlags::default())
    }
}

static DRIFTWM: DriftwmBackend = DriftwmBackend::new();
static GENERIC: GenericBackend = GenericBackend;
static GENERATION: AtomicU64 = AtomicU64::new(0);

pub fn active_backend() -> &'static dyn CompositorBackend {
    if matches!(alt_tab::Compositor::current(), Some(alt_tab::Compositor::DriftWm)) {
        &DRIFTWM
    } else {
        &GENERIC
    }
}

pub fn capabilities() -> CapabilityFlags {
    active_backend().capabilities()
}

pub fn probe_state() -> ProbeState {
    active_backend().probe_state()
}

pub fn generation() -> u64 {
    GENERATION.load(Ordering::SeqCst)
}

pub fn probe() -> Result<CapabilityFlags, String> {
    let backend = active_backend();
    let result = backend.probe();
    GENERATION.fetch_add(1, Ordering::SeqCst);
    result
}

pub fn ensure_probed() -> CapabilityFlags {
    if probe_state() == ProbeState::Unknown {
        let _ = probe();
    }
    capabilities()
}

pub fn probe_async(wake: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        let _ = probe();
        wake();
    });
}

pub fn window_effects_available() -> bool {
    capabilities().any()
}

pub fn window_effects_note() -> Option<&'static str> {
    if !driftwm::available() {
        return None;
    }
    match probe_state() {
        ProbeState::Unknown => Some("Checking compositor window effects…"),
        ProbeState::Unavailable => {
            Some("Compositor window effects are unavailable; shell effects remain active.")
        }
        ProbeState::Ready if !window_effects_available() => {
            Some("This compositor does not expose window effects.")
        }
        ProbeState::Ready => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct FakeBackend {
        flags: CapabilityFlags,
    }

    impl CompositorBackend for FakeBackend {
        fn name(&self) -> &'static str {
            "fake"
        }

        fn capabilities(&self) -> CapabilityFlags {
            self.flags
        }

        fn probe_state(&self) -> ProbeState {
            ProbeState::Ready
        }

        fn probe(&self) -> Result<CapabilityFlags, String> {
            Ok(self.flags)
        }
    }

    #[test]
    fn capability_flags_are_independent() {
        let backend = FakeBackend {
            flags: CapabilityFlags {
                has_window_physics: true,
                has_shaders: false,
                has_color_controls: true,
            },
        };
        assert!(backend.has_window_physics());
        assert!(!backend.has_shaders());
        assert!(backend.has_color_controls());
        assert!(backend.capabilities().any());
    }

    #[test]
    fn driftwm_probe_fails_closed_and_caches_success() {
        let backend = DriftwmBackend::new();
        assert_eq!(backend.probe_state(), ProbeState::Unknown);
        assert!(backend.finish_probe(Err("unsupported".to_string())).is_err());
        assert_eq!(backend.probe_state(), ProbeState::Unavailable);
        assert!(!backend.capabilities().any());

        let backend = DriftwmBackend::new();
        assert!(backend.finish_probe(Ok(CapabilityFlags::all())).is_ok());
        assert_eq!(backend.probe_state(), ProbeState::Ready);
        assert!(backend.has_window_physics());
        assert!(backend.has_shaders());
        assert!(backend.has_color_controls());
    }

    #[test]
    fn generic_backend_never_exposes_window_effects() {
        assert!(!GENERIC.capabilities().any());
        assert_eq!(GENERIC.probe_state(), ProbeState::Ready);
        assert!(GENERIC.probe().is_ok());
    }
}
