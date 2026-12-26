// desktop/cover.rs — do windows cover the desktop? (Pause Video: "covered")
//
// Uses driftwm's IPC to get window rectangles and output geometry.
// Elsewhere the desktop never counts as covered.

use std::sync::{Mutex, Once};

use lobster_common::driftwm;

use crate::waker::Waker;

/// (x, y, width, height) in the compositor's logical pixels.
pub type Rect = (f64, f64, f64, f64);

/// One screen and the windows showing on it, in the same coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    pub rect: Rect,
    pub windows: Vec<Rect>,
}

/// Every screen is covered by its windows: the rectangles, each grown by 4% of the screen's
/// shorter side (the gaps between tiled windows and a bar along an edge do not count as
/// uncovered), leave no part of it open.
pub fn all_covered(screens: &[Screen]) -> bool {
    !screens.is_empty() && screens.iter().all(covered)
}

pub fn covered(s: &Screen) -> bool {
    let (sx, sy, sw, sh) = s.rect;
    if s.windows.is_empty() || sw <= 0.0 || sh <= 0.0 {
        return false;
    }
    let grow = sw.min(sh) * 0.04;
    let rects: Vec<(f64, f64, f64, f64)> = s.windows.iter().map(|r| (r.0 - grow, r.1 - grow, r.0 + r.2 + grow, r.1 + r.3 + grow)).collect();
    // Sample the screen every 8 pixels (cell centres): every sample must lie in some window.
    const STEP: f64 = 8.0;
    let (cols, rows) = ((sw / STEP).ceil() as usize, (sh / STEP).ceil() as usize);
    (0..rows).all(|j| {
        let y = sy + (j as f64 + 0.5) * STEP;
        (0..cols).all(|i| {
            let x = sx + (i as f64 + 0.5) * STEP;
            rects.iter().any(|r| x >= r.0 && x < r.2 && y >= r.1 && y < r.3)
        })
    })
}

/// The screens as driftwm last described them (None: not known).
static SCREENS: Mutex<Option<Vec<Screen>>> = Mutex::new(None);
static START: Once = Once::new();

/// Windows cover every screen, by driftwm's account.
pub fn desktop_covered(waker: &Waker) -> bool {
    let waker = waker.clone();
    START.call_once(move || {
        std::thread::Builder::new().name("lobster-cover".into()).spawn(move || driftwm_watch(waker)).ok();
    });
    // Worked out once per change of the screens.
    static LAST: Mutex<Option<(Vec<Screen>, bool)>> = Mutex::new(None);
    let Some(screens) = SCREENS.lock().unwrap().clone() else { return false };
    let mut last = LAST.lock().unwrap();
    if let Some((s, v)) = last.as_ref() {
        if *s == screens {
            return *v;
        }
    }
    let v = all_covered(&screens);
    *last = Some((screens, v));
    v
}

fn publish(screens: Option<Vec<Screen>>, waker: &Waker) {
    let mut st = SCREENS.lock().unwrap();
    if *st != screens {
        *st = screens;
        drop(st);
        waker.wake();
    }
}

/// Convert a driftwm State into Screen structs.
fn state_to_screens(st: &driftwm::State) -> Vec<Screen> {
    st.outputs
        .iter()
        .map(|o| {
            let zoom = if o.zoom > 0.0 { o.zoom } else { 1.0 };
            let w = o.size[0] / zoom;
            let h = o.size[1] / zoom;
            // driftwm canvas is Y-up, screen coords are Y-down.
            // Convert window positions from canvas centres to screen rects.
            let windows: Vec<Rect> = st
                .windows
                .iter()
                .filter(|win| !win.is_widget && !win.suspended && win.size[0] > 0.0 && win.size[1] > 0.0)
                .map(|win| {
                    let cx = win.position[0];
                    let cy = win.position[1];
                    let ww = win.size[0];
                    let wh = win.size[1];
                    // Convert canvas centre to screen top-left (Y-down).
                    let sx = cx - ww / 2.0;
                    let sy = o.camera[1] + h / 2.0 - (cy + wh / 2.0);
                    (sx, sy, ww, wh)
                })
                .collect();
            Screen {
                rect: (o.camera[0] - w / 2.0, o.camera[1] - h / 2.0, w, h),
                windows,
            }
        })
        .collect()
}

fn driftwm_watch(waker: Waker) {
    driftwm::watch(move || {
        if let Some(st) = driftwm::snapshot() {
            publish(Some(state_to_screens(&st)), &waker);
        } else {
            publish(None, &waker);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiles_with_gaps_cover_and_half_a_screen_does_not() {
        let screen = |windows| Screen { rect: (0.0, 0.0, 2560.0, 1440.0), windows };
        assert!(covered(&screen(vec![(10.0, 50.0, 1265.0, 1380.0), (1285.0, 50.0, 1265.0, 1380.0)])));
        assert!(!covered(&screen(vec![(641.0, 1.0, 1277.0, 1438.0)])));
        assert!(!covered(&screen(Vec::new())));
    }

    #[test]
    fn driftwm_state_converts_to_screens() {
        let st = driftwm::State {
            outputs: vec![driftwm::Output {
                name: "DP-1".into(),
                camera: [0.0, 0.0],
                zoom: 1.0,
                size: [1920.0, 1080.0],
                active: true,
            }],
            windows: vec![driftwm::Window {
                id: 1,
                app_id: "test".into(),
                title: "Test".into(),
                position: [0.0, 0.0],
                size: [800.0, 600.0],
                is_focused: true,
                is_widget: false,
                suspended: false,
            }],
            ..Default::default()
        };
        let screens = state_to_screens(&st);
        assert_eq!(screens.len(), 1);
        assert_eq!(screens[0].rect, (-960.0, -540.0, 1920.0, 1080.0));
        assert_eq!(screens[0].windows.len(), 1);
    }
}
