// desktop/canvas.rs — driftwm's infinite canvas in the bar
//
// Two parts, both on the bar's `canvas` module (only where driftwm runs):
//   * a badge with the camera position and zoom ("X, Y · 1.0x"); click: back to (0, 0);
//   * a minimap of the canvas: windows, the screen's viewport, widgets, screen-pinned windows
//     and fullscreen windows. Click a window to focus it (`{"Focus": id}`); click empty canvas
//     to pan there (`{"Camera": [x, y]}`).
//
// Coordinates: driftwm's canvas is Y-up, and window positions are centres. The minimap draws Y
// down, so a canvas point (x, y) lands at pixel (ox + (x - x0) * s, oy + (y1 - y) * s), which is
// the same as screen_y = -y up to the offset. Pinned windows are in screen pixels around their
// output's centre, so they are mapped onto the canvas through that output's zoom.

use lobster_common::driftwm::{self, State};

use crate::cairo_backend::*;
use crate::desktop::layout::Rect;

use super::panel::PanelHit;
use super::text::{draw_in_box, measure, Align, TextStyle};
use super::widgets::{Look, Rgba};

/// Space between the badge and the minimap, and the inset of the minimap inside the bar.
const GAP: f64 = 6.0;
const INSET: f64 = 3.0;
/// Minimap width for a bar of thickness `t`: twice its height, the shape of a screen.
const RATIO: f64 = 2.0;
/// Empty space around the content, as a share of its size.
const MARGIN: f64 = 0.12;

/// What a click on the minimap does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Target {
    Focus(u64),
    Pan(f64, f64),
}

/// Canvas bounds mapped onto the minimap's pixels.
#[derive(Clone, Copy, Debug)]
struct Map {
    x0: f64,
    y1: f64,
    scale: f64,
    ox: f64,
    oy: f64,
}

impl Map {
    /// Pixel rectangle (x, y, w, h) of a canvas rectangle given by its centre and size.
    fn rect(&self, cx: f64, cy: f64, w: f64, h: f64) -> (f64, f64, f64, f64) {
        let left = cx - w / 2.0;
        let top = cy + h / 2.0;
        (self.ox + (left - self.x0) * self.scale, self.oy + (self.y1 - top) * self.scale, w * self.scale, h * self.scale)
    }

    /// Canvas point under a pixel of the minimap (inverse of `rect`).
    fn point(&self, px: f64, py: f64) -> (f64, f64) {
        (self.x0 + (px - self.ox) / self.scale, self.y1 - (py - self.oy) / self.scale)
    }
}

/// A canvas rectangle with what it stands for, in the order the minimap paints them.
enum Item {
    Window { id: u64, cx: f64, cy: f64, w: f64, h: f64, focused: bool, widget: bool, suspended: bool },
    Viewport { cx: f64, cy: f64, w: f64, h: f64, active: bool },
    Pinned { id: u64, cx: f64, cy: f64, w: f64, h: f64 },
    Fullscreen { id: u64, cx: f64, cy: f64, w: f64, h: f64 },
    Layer { cx: f64, cy: f64, w: f64, h: f64 },
}

impl Item {
    fn rect(&self) -> (f64, f64, f64, f64) {
        match *self {
            Item::Window { cx, cy, w, h, .. }
            | Item::Viewport { cx, cy, w, h, .. }
            | Item::Pinned { cx, cy, w, h, .. }
            | Item::Fullscreen { cx, cy, w, h, .. }
            | Item::Layer { cx, cy, w, h } => (cx, cy, w, h),
        }
    }
}

/// Everything the minimap shows, in canvas coordinates.
fn items(st: &State) -> Vec<Item> {
    let mut out = Vec::new();
    for o in &st.outputs {
        let zoom = if o.zoom > 0.0 { o.zoom } else { 1.0 };
        out.push(Item::Viewport {
            cx: o.camera[0],
            cy: o.camera[1],
            w: o.size[0] / zoom,
            h: o.size[1] / zoom,
            active: o.active,
        });
    }
    for w in &st.windows {
        out.push(Item::Window {
            id: w.id,
            cx: w.position[0],
            cy: w.position[1],
            w: w.size[0],
            h: w.size[1],
            focused: w.is_focused,
            widget: w.is_widget,
            suspended: w.suspended,
        });
    }
    for l in &st.canvas_layers {
        out.push(Item::Layer { cx: l.position[0], cy: l.position[1], w: l.size[0], h: l.size[1] });
    }
    for p in &st.pinned {
        // Pinned windows: screen pixels relative to the output centre, drawn at the camera of
        // that output. One pixel of screen is 1/zoom canvas units.
        let Some(o) = st.outputs.iter().find(|o| o.name == p.output) else { continue };
        let zoom = if o.zoom > 0.0 { o.zoom } else { 1.0 };
        out.push(Item::Pinned {
            id: p.id,
            cx: o.camera[0] + p.position[0] / zoom,
            cy: o.camera[1] + p.position[1] / zoom,
            w: p.size[0] / zoom,
            h: p.size[1] / zoom,
        });
    }
    for f in &st.fullscreen {
        // No geometry in the protocol: a fullscreen window covers its output's viewport.
        let Some(o) = st.outputs.iter().find(|o| o.name == f.output) else { continue };
        let zoom = if o.zoom > 0.0 { o.zoom } else { 1.0 };
        out.push(Item::Fullscreen { id: f.id, cx: o.camera[0], cy: o.camera[1], w: o.size[0] / zoom, h: o.size[1] / zoom });
    }
    out
}

/// Smallest canvas area the minimap shows, so a lone window is not blown up to fill the bar.
const MIN_SPAN: (f64, f64) = (1600.0, 1000.0);

/// The canvas bounds mapped into a `w` x `h` pixel box.
///
/// The bounds come from the canvas content (windows and canvas layers) and the origin only. They
/// do not depend on where the viewport is: otherwise every pan would rescale the minimap and the
/// point under the cursor would move. The viewport and screen-pinned items are drawn clipped to
/// the minimap instead.
fn layout(st: &State, w: f64, h: f64) -> Option<Map> {
    if w <= 0.0 || h <= 0.0 {
        return None;
    }
    let (mut x0, mut y0, mut x1, mut y1) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    for it in items(st).iter().filter(|it| matches!(it, Item::Window { .. } | Item::Layer { .. })) {
        let (cx, cy, iw, ih) = it.rect();
        x0 = x0.min(cx - iw / 2.0);
        x1 = x1.max(cx + iw / 2.0);
        y0 = y0.min(cy - ih / 2.0);
        y1 = y1.max(cy + ih / 2.0);
    }
    let (bw, bh) = ((x1 - x0).max(MIN_SPAN.0), (y1 - y0).max(MIN_SPAN.1));
    let (x0, y0) = ((x0 + x1) / 2.0 - bw / 2.0, (y0 + y1) / 2.0 - bh / 2.0);
    let (mx, my) = (bw * MARGIN, bh * MARGIN);
    let (x0, y0, bw, bh) = (x0 - mx, y0 - my, bw + 2.0 * mx, bh + 2.0 * my);
    let scale = (w / bw).min(h / bh);
    let top = y0 + bh;
    Some(Map { x0, y1: top, scale, ox: (w - bw * scale) / 2.0, oy: (h - bh * scale) / 2.0 })
}

/// The canvas point or window a click at `(px, py)` inside a `w` x `h` minimap means.
pub fn target_at(st: &State, w: f64, h: f64, px: f64, py: f64) -> Option<Target> {
    let map = layout(st, w, h)?;
    let (cx, cy) = map.point(px, py);
    // Front to back: pinned and fullscreen windows sit above the canvas, then focused, then the rest.
    let hit = |it: &Item| {
        let (x, y, iw, ih) = it.rect();
        cx >= x - iw / 2.0 && cx <= x + iw / 2.0 && cy >= y - ih / 2.0 && cy <= y + ih / 2.0
    };
    let items = items(st);
    for it in items.iter().rev() {
        match it {
            Item::Pinned { id, .. } | Item::Fullscreen { id, .. } if hit(it) => return Some(Target::Focus(*id)),
            _ => {}
        }
    }
    let mut windows: Vec<&Item> = items.iter().filter(|it| matches!(it, Item::Window { widget: false, .. })).collect();
    windows.sort_by_key(|it| matches!(it, Item::Window { focused: true, .. }));
    for it in windows.iter().rev() {
        if let Item::Window { id, .. } = it {
            if hit(it) {
                return Some(Target::Focus(*id));
            }
        }
    }
    Some(Target::Pan(cx, cy))
}

/// Badge text: the active output's camera (Y up, as driftwm reports it) and zoom.
pub fn badge_text(st: &State) -> String {
    let (x, y, zoom) = match st.active_output() {
        Some(o) => (o.camera[0], o.camera[1], o.zoom),
        None => (st.camera[0], st.camera[1], st.zoom),
    };
    // Round first and add +0.0: rounding -0.4 gives -0.0, which would print as "-0".
    let (x, y) = (x.round() + 0.0, y.round() + 0.0);
    format!("{x:.0}, {y:.0} \u{b7} {zoom:.1}x")
}

fn style<'a>(look: &'a Look, px: f64, bold: bool, color: Rgba) -> TextStyle<'a> {
    TextStyle { family: &look.family, px, bold, color }
}

fn window_text<'a>(app_id: &'a str, title: &'a str) -> &'a str {
    if app_id.is_empty() { title } else { app_id }
}

fn draw_window_label(cr: *mut Cairo, r: (f64, f64, f64, f64), text: &str, look: &Look, color: Rgba) {
    let (x, y, w, h) = r;
    if w < 36.0 || h < 14.0 || text.is_empty() {
        return;
    }
    unsafe {
        cairo_save(cr);
        cairo_rectangle(cr, x, y, w, h);
        cairo_clip(cr);
    }
    draw_in_box(cr, text, &style(look, 8.0, true, color), x, y, w, h, Align::Center);
    unsafe {
        cairo_restore(cr);
    }
}

/// Length along the bar of the canvas module (0 when driftwm is not running).
pub fn module_len(cr: *mut Cairo, st: Option<&State>, look: &Look, thickness: f64, vertical: bool) -> f64 {
    let Some(st) = st else { return 0.0 };
    let map = minimap_len(thickness);
    if vertical {
        return map;
    }
    badge_width(cr, st, look) + GAP + map
}

fn minimap_len(thickness: f64) -> f64 {
    ((thickness - 2.0 * INSET) * RATIO).round()
}

/// Widest text the badge can show. The badge is always this wide, so the minimap next to it
/// does not move as the camera's numbers change length.
const BADGE_SAMPLE: &str = "-88888, -88888 \u{b7} 8.8x";

fn badge_width(cr: *mut Cairo, _st: &State, look: &Look) -> f64 {
    measure(cr, BADGE_SAMPLE, &style(look, 13.0, true, look.fg)).0.ceil() + 16.0
}

/// Draw the canvas module in `r` and record its clickable parts in `hits`.
pub fn draw(cr: *mut Cairo, r: Rect, vertical: bool, look: &Look, st: &State, hits: &mut Vec<(PanelHit, Rect)>) {
    let (map_rect, badge) = if vertical {
        (Rect { x: r.x + INSET, y: r.y, w: r.w - 2.0 * INSET, h: r.h }, None)
    } else {
        let bw = badge_width(cr, st, look);
        let badge = Rect { x: r.x, y: r.y, w: bw, h: r.h };
        let map = Rect { x: r.x + bw + GAP, y: r.y + INSET, w: (r.w - bw - GAP).max(0.0), h: r.h - 2.0 * INSET };
        (map, Some(badge))
    };
    if let Some(b) = badge {
        fill_rounded_rect(cr, b.x, b.y + INSET, b.w, b.h - 2.0 * INSET, 6.0, (look.fg.0, look.fg.1, look.fg.2, 0.08));
        draw_in_box(cr, &badge_text(st), &style(look, 13.0, true, look.fg), b.x, b.y, b.w, b.h, Align::Center);
        hits.push((PanelHit::CanvasBadge, b));
    }
    draw_map(cr, map_rect, look, st);
    hits.push((PanelHit::CanvasMap, map_rect));
}

/// The part of a pixel rectangle inside `r`, or None when nothing is left.
fn clip(x: f64, y: f64, w: f64, h: f64, r: Rect) -> Option<(f64, f64, f64, f64)> {
    let (x0, y0) = (x.max(r.x), y.max(r.y));
    let (x1, y1) = ((x + w).min(r.x + r.w), (y + h).min(r.y + r.h));
    (x1 - x0 >= 1.0 && y1 - y0 >= 1.0).then_some((x0, y0, x1 - x0, y1 - y0))
}

fn draw_map(cr: *mut Cairo, r: Rect, look: &Look, st: &State) {
    fill_rounded_rect(cr, r.x, r.y, r.w, r.h, 4.0, (look.card.0, look.card.1, look.card.2, 0.9));
    let Some(map) = layout(st, r.w, r.h) else { return };
    // Canvas rectangles as pixel rectangles clipped to the minimap; None when fully outside.
    let to_px = |cx: f64, cy: f64, w: f64, h: f64| {
        let (x, y, w, h) = map.rect(cx, cy, w, h);
        clip(r.x + x, r.y + y, w.max(1.0), h.max(1.0), r)
    };
    let fg = look.fg;
    let faint = (fg.0, fg.1, fg.2, 0.22);
    let accent = look.primary;

    // Viewports first, so windows draw on top of them.
    for it in items(st) {
        match it {
            Item::Viewport { cx, cy, w, h, active } => {
                let Some((x, y, w, h)) = to_px(cx, cy, w, h) else { continue };
                let c = if active { accent } else { (fg.0, fg.1, fg.2, 0.35) };
                fill_rounded_rect(cr, x, y, w, h, 2.0, (c.0, c.1, c.2, if active { 0.10 } else { 0.04 }));
                stroke_rounded_rect(cr, x, y, w, h, 2.0, c, if active { 1.5 } else { 1.0 });
            }
            Item::Fullscreen { id, cx, cy, w, h, .. } => {
                let Some((x, y, w, h)) = to_px(cx, cy, w, h) else { continue };
                fill_rounded_rect(cr, x, y, w, h, 2.0, (accent.0, accent.1, accent.2, 0.35));
                if let Some(window) = st.fullscreen.iter().find(|window| window.id == id) {
                    draw_window_label(cr, (x, y, w, h), window_text(&window.app_id, &window.title), look, look.background);
                }
            }
            Item::Layer { cx, cy, w, h } => {
                let Some((x, y, w, h)) = to_px(cx, cy, w, h) else { continue };
                stroke_rounded_rect(cr, x, y, w, h, 1.0, faint, 1.0);
            }
            _ => {}
        }
    }
    for it in items(st) {
        match it {
            Item::Window { id, cx, cy, w, h, focused, widget, suspended, .. } => {
                let Some((x, y, w, h)) = to_px(cx, cy, w, h) else { continue };
                if widget {
                    stroke_rounded_rect(cr, x, y, w, h, 1.0, faint, 1.0);
                } else if suspended {
                    stroke_rounded_rect(cr, x, y, w, h, 1.0, (fg.0, fg.1, fg.2, 0.5), 1.0);
                } else if focused {
                    fill_rounded_rect(cr, x, y, w, h, 1.5, accent);
                } else {
                    fill_rounded_rect(cr, x, y, w, h, 1.5, (fg.0, fg.1, fg.2, 0.45));
                }
                if !widget && !suspended {
                    if let Some(window) = st.windows.iter().find(|window| window.id == id) {
                        let color = if focused { look.background } else { look.card };
                        draw_window_label(cr, (x, y, w, h), window_text(&window.app_id, &window.title), look, color);
                    }
                }
            }
            Item::Pinned { id, cx, cy, w, h, .. } => {
                let Some((x, y, w, h)) = to_px(cx, cy, w, h) else { continue };
                stroke_rounded_rect(cr, x, y, w, h, 1.5, look.secondary, 1.5);
                if let Some(window) = st.pinned.iter().find(|window| window.id == id) {
                    draw_window_label(cr, (x, y, w, h), window_text(&window.app_id, &window.title), look, look.fg);
                }
            }
            _ => {}
        }
    }
}

/// Act on a click at `(px, py)` inside the minimap at `r` (screen pixels). Runs the IPC call on
/// a short-lived thread so a slow compositor cannot stall the bar.
pub fn click(r: Rect, px: f64, py: f64) {
    let Some(st) = driftwm::snapshot() else { return };
    let Some(target) = target_at(&st, r.w, r.h, px - r.x, py - r.y) else { return };
    std::thread::spawn(move || {
        let _ = match target {
            Target::Focus(id) => driftwm::focus(id),
            Target::Pan(x, y) => driftwm::set_camera(x, y),
        };
    });
}

/// The badge: back to the origin of the canvas.
pub fn home() {
    std::thread::spawn(|| {
        let _ = driftwm::set_camera(0.0, 0.0);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state() -> State {
        State {
            camera: [0.0, 0.0],
            zoom: 1.0,
            windows: vec![
                driftwm::Window { id: 1, app_id: "a".into(), position: [-400.0, 0.0], size: [200.0, 100.0], ..Default::default() },
                driftwm::Window { id: 2, app_id: "b".into(), position: [400.0, 0.0], size: [200.0, 100.0], is_focused: true, ..Default::default() },
                driftwm::Window { id: 3, app_id: "w".into(), position: [0.0, 300.0], size: [100.0, 100.0], is_widget: true, ..Default::default() },
            ],
            outputs: vec![driftwm::Output { name: "DP-1".into(), camera: [0.0, 0.0], zoom: 1.0, size: [1920.0, 1080.0], active: true }],
            ..Default::default()
        }
    }

    #[test]
    fn badge_shows_camera_and_zoom() {
        assert_eq!(badge_text(&state()), "0, 0 \u{b7} 1.0x");
    }

    #[test]
    fn badge_sample_is_wider_than_real_values() {
        // The fixed-width sample must not be shorter than the values it has to hold.
        assert!(BADGE_SAMPLE.len() >= "-1312, -802 \u{b7} 0.1x".len());
    }

    #[test]
    fn badge_has_no_negative_zero() {
        let mut st = state();
        st.outputs[0].camera = [-0.4, -0.2];
        assert_eq!(badge_text(&st), "0, 0 \u{b7} 1.0x");
    }

    #[test]
    fn clicking_a_window_focuses_it() {
        let st = state();
        let (w, h) = (300.0, 60.0);
        let map = layout(&st, w, h).unwrap();
        // Centre of window 2 on the minimap.
        let (x, y, iw, ih) = map.rect(400.0, 0.0, 200.0, 100.0);
        let target = target_at(&st, w, h, x + iw / 2.0, y + ih / 2.0);
        assert_eq!(target, Some(Target::Focus(2)));
    }

    #[test]
    fn clicking_empty_canvas_pans_there() {
        let st = state();
        let (w, h) = (300.0, 60.0);
        let map = layout(&st, w, h).unwrap();
        let (px, py) = (map.ox + (0.0 - map.x0) * map.scale, map.oy + (map.y1 - 0.0) * map.scale);
        match target_at(&st, w, h, px, py) {
            Some(Target::Pan(x, y)) => {
                assert!(x.abs() < 1e-6 && y.abs() < 1e-6, "{x} {y}");
            }
            other => panic!("expected pan, got {other:?}"),
        }
    }

    #[test]
    fn y_is_up_on_the_minimap() {
        // A window above the origin must be drawn higher (smaller pixel y) than one below it.
        let st = state();
        let map = layout(&st, 300.0, 60.0).unwrap();
        let (_, above, _, _) = map.rect(0.0, 300.0, 100.0, 100.0);
        let (_, below, _, _) = map.rect(0.0, -300.0, 100.0, 100.0);
        assert!(above < below);
    }

    #[test]
    fn pinned_windows_map_through_zoom() {
        let mut st = state();
        st.outputs[0].zoom = 0.5;
        st.pinned.push(driftwm::Pinned { id: 9, output: "DP-1".into(), position: [0.0, 0.0], size: [100.0, 100.0], ..Default::default() });
        let items = items(&st);
        let pinned = items.iter().find_map(|it| match it {
            Item::Pinned { id: 9, w, .. } => Some(*w),
            _ => None,
        });
        // 100 screen px at zoom 0.5 cover 200 canvas units.
        assert_eq!(pinned, Some(200.0));
    }

    #[test]
    fn empty_canvas_still_maps_the_origin() {
        assert!(layout(&State::default(), 100.0, 40.0).is_some());
    }

    #[test]
    fn panning_does_not_rescale_the_minimap() {
        // Only the camera moves: the mapping of every window must stay put.
        let a = state();
        let mut b = state();
        b.outputs[0].camera = [-3000.0, 500.0];
        let (ma, mb) = (layout(&a, 300.0, 60.0).unwrap(), layout(&b, 300.0, 60.0).unwrap());
        assert_eq!(ma.rect(400.0, 0.0, 200.0, 100.0), mb.rect(400.0, 0.0, 200.0, 100.0));
    }
}
