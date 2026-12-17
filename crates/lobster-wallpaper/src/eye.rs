//! The procedural gothic eye, ported from excepterr/asciieye (MIT licence, Copyright (c) 2026
//! excepterr): sphere raycast shading, ten iris patterns, eyelids with an arched shadow, glints,
//! ink-density quantisation into ASCII glyphs, and an ink-glitch pass.
//!
//! What is not ported: the kanji/glyph "seal" (it needs the upstream font pipeline) and the
//! interactive panel. Gaze physics and blinking live in the pack's Lua script, as in upstream's
//! `step_physics`. Everything here is a pure function of [`EyeParams`], so it can be tested and
//! cached.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::OnceLock;

use crate::draw::Rgba;

/// Iris pattern names, in the order of `pattern` (0-based), as upstream lists them.
pub const PATTERN_NAMES: [&str; 10] = [
    "rays", "rings", "squiggles", "craters", "spiral", "cells", "cracks", "waves", "stipple", "vortex",
];

/// Everything that describes one frame of the eye.
#[derive(Clone, Debug, PartialEq)]
pub struct EyeParams {
    pub cols: usize,
    pub rows: usize,
    /// Glyph width / height ratio used for the aspect of the grid.
    pub cell_aspect: f32,
    // Gaze, from the script's physics.
    pub yaw: f32,
    pub pitch: f32,
    pub pupil_scale: f32,
    pub lid_open: f32,
    pub threat: f32,
    // Layout.
    pub scale: f32,
    pub off_x: f32,
    pub off_y: f32,
    // Iris.
    pub pattern: usize,
    pub pat_scale: f32,
    pub pat_rot_deg: f32,
    pub pat_gain: f32,
    pub pat_tex: f32,
    pub pat_rim: f32,
    pub pat_col: Rgba,
    // Colour theme (upstream: blood, emerald, ice, ash, violet, rose).
    pub iris: Rgba,
    pub iris_mix: f32,
    pub sclera: Rgba,
    pub vein_col: Rgba,
    pub vein_amt: f32,
    pub env: Rgba,
    pub env_mix: f32,
    pub bg: Rgba,
    // Output.
    pub ramp: String,
    pub grain: f32,
    pub gamma: f32,
    pub vignette: f32,
    pub invert: bool,
    /// Ink-glitch amount, 0 (off) to 1.
    pub glitch: f32,
    /// Seeds the glitch: change it every frame to make the glitch move.
    pub glitch_seed: u64,
}

impl Default for EyeParams {
    /// Upstream defaults: the "blood" theme, pupil at rest, open eye.
    fn default() -> Self {
        EyeParams {
            cols: 120,
            rows: 60,
            cell_aspect: 0.6,
            yaw: 0.0,
            pitch: 0.0,
            pupil_scale: 1.0,
            lid_open: 0.72,
            threat: 0.0,
            scale: 0.8,
            off_x: 0.0,
            off_y: 0.0,
            pattern: 0,
            pat_scale: 1.0,
            pat_rot_deg: 0.0,
            pat_gain: 0.72,
            pat_tex: 0.88,
            pat_rim: 0.78,
            pat_col: Rgba { r: 1.0, g: 0.95, b: 0.96, a: 1.0 },
            iris: Rgba { r: 1.0, g: 0.12, b: 0.16, a: 1.0 },
            iris_mix: 1.0,
            sclera: Rgba { r: 1.0, g: 1.0, b: 1.0, a: 1.0 },
            vein_col: Rgba { r: 1.0, g: 0.12, b: 0.10, a: 1.0 },
            vein_amt: 1.0,
            env: Rgba { r: 1.0, g: 0.15, b: 0.18, a: 1.0 },
            env_mix: 1.0,
            bg: Rgba { r: 0.012, g: 0.012, b: 0.016, a: 1.0 },
            ramp: " .,:;!/|\\~+-=?*#%@MW&8$".to_string(),
            grain: 1.0,
            gamma: 1.0,
            vignette: 0.25,
            invert: false,
            glitch: 0.0,
            glitch_seed: 0,
        }
    }
}

/// The upstream colour themes (their `apply_theme`): iris, sclera veins, glow, background.
/// Index 0 is blood, the default.
pub fn theme(index: usize) -> (Rgba, Rgba, Rgba, Rgba) {
    let c = |r: f32, g: f32, b: f32| Rgba { r, g, b, a: 1.0 };
    match index {
        1 => (c(0.25, 1.0, 0.45), c(0.20, 0.95, 0.45), c(0.25, 1.0, 0.45), c(0.008, 0.028, 0.018)), // emerald
        2 => (c(0.45, 0.75, 1.0), c(0.45, 0.75, 1.0), c(0.45, 0.75, 1.0), c(0.008, 0.016, 0.035)),  // ice
        3 => (c(0.85, 0.85, 0.88), c(0.80, 0.80, 0.85), c(0.85, 0.85, 0.88), c(0.02, 0.02, 0.022)), // ash
        _ => (c(1.0, 0.12, 0.16), c(1.0, 0.12, 0.10), c(1.0, 0.15, 0.18), c(0.012, 0.012, 0.016)),  // blood
    }
}

#[inline(always)]
fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0 + 1e-8)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline(always)]
fn hash_noise(x: f32, y: f32, seed: f32) -> f32 {
    let n = (x * 2.3 + y * 3.1 + seed).sin() * 0.45
        + (x * 5.7 - y * 4.9 + seed * 1.6).cos() * 0.30
        + (x * 13.1 + y * 11.7 - seed * 2.1).sin() * 0.15
        + (x * 27.3 - y * 23.9 + seed * 0.7).cos() * 0.10;
    0.5 + 0.5 * n
}

#[inline(always)]
fn sign(x: f32) -> f32 {
    if x > 0.0 { 1.0 } else if x < 0.0 { -1.0 } else { 0.0 }
}

/// splitmix64, the same generator upstream uses for its grain and glitch.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    fn uniform(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * ((self.next() >> 40) as f32 / (1u64 << 24) as f32)
    }
    fn int(&mut self, lo: i64, hi: i64) -> i64 {
        lo + (self.next() % (hi - lo) as u64) as i64
    }
}

/// The iris texture (upstream's procedural `Texture`), computed once.
struct Texture {
    size: usize,
    rgb: Vec<[f32; 3]>,
}

impl Texture {
    fn procedural(size: usize) -> Self {
        let mut rgb = vec![[0.0f32; 3]; size * size];
        let inv = (size - 1).max(1) as f32;
        for j in 0..size {
            let v = j as f32 / inv;
            for i in 0..size {
                let u = i as f32 / inv;
                let (du, dv) = (u - 0.5, v - 0.5);
                let rad = (du * du + dv * dv).sqrt();
                let ang = dv.atan2(du);
                let n1 = hash_noise(u * 6.5, v * 6.5, 1.3);
                let n2 = hash_noise(u * 14.0, v * 14.0, 3.7);
                let n3 = hash_noise(u * 29.0, v * 29.0, 7.1);
                let fbm = 0.52 * n1 + 0.32 * n2 + 0.16 * n3;
                let rays = 0.48 * (ang * 8.0 + n1 * 1.4).sin().abs().powi(3)
                    + 0.36 * (ang * 15.0 - rad * 18.0).cos().abs().powi(4)
                    + 0.28 * (ang * 27.0 + (rad * 22.0).sin() * 1.8).sin().abs().powi(2);
                let ip = (0.28 + 0.52 * fbm + 0.42 * rays - 0.38 * (-((rad - 0.17).powi(2)) / 0.008).exp())
                    .clamp(0.0, 1.0);
                let ir = (0.42 + 0.58 * ip).clamp(0.0, 1.0);
                let ig = ((ip - 0.24) * 1.05).clamp(0.0, 1.0);
                let ib = ((ip - 0.22) * 1.08).clamp(0.0, 1.0);
                let cheek = (-(((u - 0.26).powi(2)) / 0.08 + ((v - 0.78).powi(2)) / 0.06)).exp() * 0.42;
                let brow = (-(((u - 0.72).powi(2)) / 0.10 + ((v - 0.22).powi(2)) / 0.05)).exp() * 0.24;
                let sv = (fbm * 0.88 + cheek + brow - 0.16).clamp(0.0, 1.0);
                let sr = (sv * 1.12).clamp(0.0, 1.0);
                let sg = ((sv - 0.28) * 1.25).clamp(0.0, 1.0);
                let sb = ((sv - 0.26) * 1.25).clamp(0.0, 1.0);
                let m = smoothstep(0.38, 0.30, rad);
                rgb[j * size + i] = [ir * m + sr * (1.0 - m), ig * m + sg * (1.0 - m), ib * m + sb * (1.0 - m)];
            }
        }
        Texture { size, rgb }
    }

    #[inline(always)]
    fn sample(&self, u: f32, v: f32) -> [f32; 3] {
        let m = (self.size - 1) as i32;
        let ix = ((u * m as f32) as i32).clamp(0, m) as usize;
        let iy = ((v * m as f32) as i32).clamp(0, m) as usize;
        self.rgb[iy * self.size + ix]
    }
}

const TEX_SIZE: usize = 256;

fn texture() -> &'static Texture {
    static TEX: OnceLock<Texture> = OnceLock::new();
    TEX.get_or_init(|| Texture::procedural(TEX_SIZE))
}

/// Per-cell geometry on the sphere: the screen position and the sphere normal.
struct Grid {
    ax: Vec<f32>,
    ay: Vec<f32>,
    nx: Vec<f32>,
    ny: Vec<f32>,
    nz: Vec<f32>,
    grain: Vec<f32>,
    /// The skin's noise term, `hash_noise(ax * 7, ay * 8, 2.4)`: fixed by the cell, not the gaze.
    skin_noise: Vec<f32>,
    /// The vignette's radial term, clamped to 0..1: fixed by the cell.
    vignette_q: Vec<f32>,
}

/// What a [`Grid`] depends on. Two frames with equal keys share one grid.
#[derive(Clone, Copy, PartialEq, Debug)]
struct GridKey {
    cols: usize,
    rows: usize,
    cell_aspect: u32,
    scale: u32,
    off_x: u32,
    off_y: u32,
}

impl GridKey {
    fn of(p: &EyeParams) -> GridKey {
        GridKey {
            cols: p.cols.max(1),
            rows: p.rows.max(1),
            cell_aspect: p.cell_aspect.to_bits(),
            scale: p.scale.to_bits(),
            off_x: p.off_x.to_bits(),
            off_y: p.off_y.to_bits(),
        }
    }
}

thread_local! {
    /// The grid of the last frame. Frames only change the gaze, so the grid is almost always reused.
    static GRID_CACHE: RefCell<Option<(GridKey, Rc<Grid>)>> = const { RefCell::new(None) };
}

/// The grid for these parameters, built on first use and reused while the layout is unchanged.
fn grid_for(p: &EyeParams) -> Rc<Grid> {
    let key = GridKey::of(p);
    GRID_CACHE.with(|slot| {
        let mut slot = slot.borrow_mut();
        if let Some((k, g)) = slot.as_ref() {
            if *k == key {
                return Rc::clone(g);
            }
        }
        let g = Rc::new(Grid::build(p));
        *slot = Some((key, Rc::clone(&g)));
        g
    })
}

impl Grid {
    fn build(p: &EyeParams) -> Grid {
        let (cols, rows) = (p.cols.max(1), p.rows.max(1));
        let n = cols * rows;
        let aspect = cols as f32 * p.cell_aspect / rows as f32;
        let rs = 1.18f32;
        let s = p.scale.max(0.05);
        let mut g = Grid {
            ax: vec![0.0; n],
            ay: vec![0.0; n],
            nx: vec![0.0; n],
            ny: vec![0.0; n],
            nz: vec![0.0; n],
            grain: vec![0.0; n],
            skin_noise: vec![0.0; n],
            vignette_q: vec![0.0; n],
        };
        let mut rng = Rng(666);
        for r in 0..rows {
            let gy = -1.0 + 2.0 * r as f32 / (rows - 1).max(1) as f32;
            for c in 0..cols {
                let gx = -1.0 + 2.0 * c as f32 / (cols - 1).max(1) as f32;
                let i = r * cols + c;
                let x = (gx - p.off_x) * aspect / s;
                let y = (gy - p.off_y) / s;
                g.ax[i] = x;
                g.ay[i] = y;
                let r2 = x * x + y * y;
                g.nz[i] = (rs * rs - r2).max(0.0).sqrt() / rs;
                g.nx[i] = x / rs;
                g.ny[i] = y / rs;
                g.grain[i] = rng.uniform(-0.06, 0.06);
                g.skin_noise[i] = hash_noise(x * 7.0, y * 8.0, 2.4);
                let vx = x * p.scale / aspect + p.off_x;
                let vy = y * p.scale + p.off_y;
                g.vignette_q[i] = ((vx * vx + vy * vy) * 0.62).clamp(0.0, 1.0);
            }
        }
        g
    }
}

/// Shade one cell: returns linear RGB in 0..1 (before gamma, grain and the ASCII mapping).
fn shade(p: &EyeParams, tex: &Texture, g: &Grid, i: usize, pre: &Pre) -> [f32; 3] {
    let (ax, ay, nz) = (g.ax[i], g.ay[i], g.nz[i]);
    let (nx, ny) = (g.nx[i], g.ny[i]);
    let x1 = nx * pre.cy + nz * pre.sy;
    let z1 = -nx * pre.sy + nz * pre.cy;
    let y2 = ny * pre.cp - z1 * pre.sp;
    let z2 = ny * pre.sp + z1 * pre.cp;
    let proj = 0.54 / (z2 + 0.50).max(0.35);
    let u = 0.50 + x1 * proj;
    let v = 0.50 + y2 * proj;
    let (du, dv) = (u - 0.50, v - 0.50);
    let rad = (du * du + dv * dv).sqrt();
    let ang = dv.atan2(du);
    let outer = 0.34f32;
    let warp = smoothstep(outer, 0.06, rad);
    let rw = if rad < outer { rad * (1.0 + warp * (pre.pupil_inv - 1.0) * 0.52) } else { rad };
    let t = tex.sample(0.50 + ang.cos() * rw, 0.50 + ang.sin() * rw);
    let rl = 0.30 * t[0] + 0.59 * t[1] + 0.11 * t[2];
    let in_pupil = rad < pre.pupil_r;
    let in_limbal = rad >= outer - 0.032 && rad < outer + 0.014;
    let in_sclera = rad >= outer;

    // Sclera with fine veins and scratches.
    let veins = (ang * 14.0 + (rad * 22.0).sin() * 2.2).sin().abs().powi(9) * smoothstep(outer, outer + 0.20, rad);
    let spl = hash_noise(u * 22.0, v * 22.0, 3.1);
    let scratch = (v * 95.0 + (u * 12.0).cos()).sin().abs() > 0.96 && spl > 0.62;
    let shade_s = (0.95 - (rad - outer) * 1.15 - 0.18 * (1.0 - nz)).clamp(0.22, 1.0);
    let vw = (veins * p.vein_amt).clamp(0.0, 1.0);
    let (sr, sg, sb) = if spl > 0.87 || scratch {
        (0.02, 0.02, 0.02)
    } else {
        (
            (shade_s * (1.0 - vw + vw * p.vein_col.r)).clamp(0.0, 1.0) * p.sclera.r,
            (shade_s * (1.0 - vw + vw * p.vein_col.g)).clamp(0.0, 1.0) * p.sclera.g,
            (shade_s * (1.0 - vw + vw * p.vein_col.b)).clamp(0.0, 1.0) * p.sclera.b,
        )
    };

    // Iris pattern: the ten modes, then mixed with the texture and a rim ring.
    let rim = (-((rad - (outer - 0.055)).powi(2)) / 0.0022).exp() * (0.45 + 0.85 * hash_noise(ang * 4.5, rad * 20.0, 1.7));
    let a2 = ang + p.pat_rot_deg * 0.017_453_292;
    let r2 = rad * p.pat_scale;
    let pn = hash_noise(u * 9.0, v * 9.0, 5.3);
    let base = match p.pattern {
        1 => (r2 * 46.0).sin().abs().powi(6),
        2 => (a2 * 5.0 + (r2 * 26.0).sin() * 3.2 + pn * 5.0).sin().abs().powi(12),
        3 => (-((pn - 0.60).powi(2)) / 0.0035).exp() * (0.45 + 0.85 * hash_noise(u * 21.0, v * 21.0, 9.1)),
        4 => (a2 * 3.0 + r2 * 55.0).sin().abs().powi(8),
        5 => ((a2 * 11.0).cos().abs() * (r2 * 34.0).cos().abs()).powi(3),
        6 => (a2 * 9.0 + pn * 2.4).sin().abs().powi(20) + 0.7 * (a2 * 17.0 - r2 * 9.0).cos().abs().powi(24),
        7 => ((r2 * 52.0 + (a2 * 7.0).sin() * 4.0).sin().abs() * (r2 * 23.0 - a2 * 3.0).cos().abs()).powi(2),
        8 => {
            if hash_noise(u * 38.0, v * 38.0, 2.7) > 0.72 { 1.0 } else { 0.0 }
        }
        9 => (a2 * 5.0 - r2 * 38.0 + pn * 3.0).sin().abs().powi(5) * (0.4 + 0.6 * (r2 * 9.0).cos().abs()),
        _ => (a2 * 7.0 + 0.35).sin().abs().powi(10) * 0.85 + (a2 * 13.0 - 0.8).cos().abs().powi(14) * 0.70
            + (a2 * 23.0 + r2 * 18.0).sin().abs().powi(6) * 0.45,
    };
    let iw = (base * p.pat_gain + (if rl > 0.42 { 1.0 } else { 0.0 }) * p.pat_tex + rim * p.pat_rim).clamp(0.0, 1.0);
    let fib = 0.42 + 0.58 * (ang * 28.0 + (rad * 25.0).sin() * 1.6).sin().abs();
    let ic = ((0.52 + 0.55 * t[0] + 0.38 * fib) * (1.0 + 0.45 * p.threat)).clamp(0.0, 1.0);
    let d = p.iris_mix;
    let mut ir = (ic * d * p.iris.r).max(iw * p.pat_col.r).clamp(0.0, 1.0);
    let mut ig = (ic * d * p.iris.g).max(iw * p.pat_col.g).clamp(0.0, 1.0);
    let mut ib = (ic * d * p.iris.b).max(iw * p.pat_col.b).clamp(0.0, 1.0);
    if in_limbal {
        ir *= 0.20;
        ig *= 0.20;
        ib *= 0.20;
    }

    // Two glints that move with the gaze.
    let s1 = (-((ax + 0.18 - p.yaw * 0.45).powi(2) + (ay + 0.16 - p.pitch * 0.45).powi(2)) / 0.0055).exp();
    let s2 = 0.85 * (-((ax - 0.24 - p.yaw * 0.35).powi(2) + (ay - 0.12 - p.pitch * 0.35).powi(2)) / 0.0025).exp();
    let glint = (s1 + s2).clamp(0.0, 1.0);
    let (mut er, mut eg, mut eb) = if in_sclera {
        (sr, sg, sb)
    } else if in_pupil {
        (0.01, 0.01, 0.01)
    } else {
        (ir, ig, ib)
    };
    er = (er + glint * 0.98).min(1.0);
    eg = (eg + glint * 0.98).min(1.0);
    eb = (eb + glint * 0.98).min(1.0);

    // Eyelids: an arched lid shadow and two lid bars.
    let tx = ax * 0.97 + ay * 0.20;
    let ty = -ax * 0.20 + ay * 0.97;
    let shift = p.pitch * 0.32;
    let arch = (1.0 - (tx / 1.46).powi(2)).clamp(0.0, 1.0).powf(0.70);
    let uy = -p.lid_open * 0.92 * arch + shift * 0.62;
    let ly = p.lid_open * 0.80 * arch + shift * 0.34;
    let inside = ty > uy && ty < ly && tx.abs() < 1.46;
    let shadow = smoothstep(0.0, 0.14, ty - uy) * smoothstep(0.0, 0.06, ly - ty);
    er *= 0.28 + 0.72 * shadow;
    eg *= 0.16 + 0.84 * shadow;
    eb *= 0.16 + 0.84 * shadow;

    // The skin around the eye, from the same texture.
    let ku = 0.50 + ax * 0.34;
    let kv = 0.50 + ay * 0.45 + (0.72 - p.lid_open) * 0.22 * sign(ty - (uy + ly) * 0.5);
    let sref = tex.sample(ku, kv);
    let lum = (0.35 * sref[0] + 0.50 * sref[1] + 0.35 * g.skin_noise[i]).clamp(0.0, 1.0);
    let (mut kr, mut kg, mut kb) = if lum > 0.62 {
        (0.92, 0.88, 0.90)
    } else if lum > 0.22 {
        ((lum * 1.15 * (1.0 + 0.25 * p.threat)).clamp(0.30, 0.85), lum * 0.16, lum * 0.18)
    } else {
        (0.03, 0.02, 0.02)
    };
    let m = p.env_mix;
    if lum > 0.62 {
        let h = m * 0.5;
        kr *= 1.0 - h + h * p.env.r;
        kg *= 1.0 - h + h * p.env.g;
        kb *= 1.0 - h + h * p.env.b;
    } else if lum > 0.22 {
        let base = (lum * 1.25 * (1.0 + 0.20 * p.threat)).clamp(0.25, 0.98);
        kr = kr * (1.0 - m) + base * p.env.r * m;
        kg = kg * (1.0 - m) + base * p.env.g * m;
        kb = kb * (1.0 - m) + base * p.env.b * m;
    }

    // Lash-like black lids, and the rim of each lid.
    let lu = (tx * 24.0 + (ty * 15.0).sin() * 2.1).sin() + 0.6 * (tx * 43.0 - ty * 10.0).cos();
    let mu = ty <= uy + 0.05 && ty > uy - 0.40 && tx.abs() < 1.42 && lu > (0.28 + (uy - ty) * 1.9);
    let ll = (tx * 20.0 - (ty * 13.0).cos() * 1.8).sin() + 0.55 * (tx * 39.0 + ty * 9.0).cos();
    let ml = ty >= ly - 0.04 && ty < ly + 0.32 && tx.abs() < 1.40 && ll > (0.38 + (ty - ly) * 2.2);
    let rim_lid = (ty - uy).abs() < 0.048 || (ty - ly).abs() < 0.036;
    let black = (mu || ml || rim_lid) && tx.abs() < 1.46;
    let (mut r, mut gg, mut b) = if inside { (er, eg, eb) } else { (kr, kg, kb) };
    if black {
        r = 0.02;
        gg = 0.01;
        b = 0.01;
    }
    if p.vignette > 0.0 {
        let vv = 1.0 - p.vignette * g.vignette_q[i];
        r *= vv;
        gg *= vv;
        b *= vv;
    }
    [r.clamp(0.0, 1.0), gg.clamp(0.0, 1.0), b.clamp(0.0, 1.0)]
}

/// Values that are the same for every cell of a frame.
struct Pre {
    cy: f32,
    sy: f32,
    cp: f32,
    sp: f32,
    pupil_r: f32,
    pupil_inv: f32,
}

impl Pre {
    fn new(p: &EyeParams) -> Pre {
        Pre {
            cy: (-p.yaw).cos(),
            sy: (-p.yaw).sin(),
            cp: p.pitch.cos(),
            sp: p.pitch.sin(),
            pupil_r: 0.135 * p.pupil_scale,
            pupil_inv: 1.0 / p.pupil_scale.max(0.48),
        }
    }
}

/// The ASCII picture of one frame: one glyph and one colour per cell (`b' '` for empty).
#[derive(Clone, Debug, PartialEq)]
pub struct Picture {
    pub cols: usize,
    pub rows: usize,
    pub chars: Vec<u8>,
    pub colors: Vec<[u8; 3]>,
}

/// Render the eye to a [`Picture`]. Pure: the same params give the same picture.
pub fn render(p: &EyeParams) -> Picture {
    let (cols, rows) = (p.cols.max(1), p.rows.max(1));
    let n = cols * rows;
    let tex = texture();
    let grid = grid_for(p);
    let pre = Pre::new(p);

    let mut br = vec![0.0f32; n];
    let mut bg = vec![0.0f32; n];
    let mut bb = vec![0.0f32; n];
    for i in 0..n {
        let c = shade(p, tex, &grid, i, &pre);
        br[i] = c[0];
        bg[i] = c[1];
        bb[i] = c[2];
    }

    if p.glitch > 0.05 {
        glitch(&mut br, &mut bg, &mut bb, cols, rows, p.glitch, p.glitch_seed);
    }

    let ramp: Vec<u8> = if p.ramp.is_empty() { b" ".to_vec() } else { p.ramp.bytes().collect() };
    let last = ramp.len().saturating_sub(1);
    let ig = 1.0 / p.gamma.max(0.05);
    let apply_gamma = (p.gamma - 1.0).abs() > 0.01;
    let mut chars = vec![b' '; n];
    let mut colors = vec![[0u8; 3]; n];
    for i in 0..n {
        let (mut r, mut g, mut b) = (br[i], bg[i], bb[i]);
        if apply_gamma {
            r = r.powf(ig);
            g = g.powf(ig);
            b = b.powf(ig);
        }
        let dens = (r.max(g).max(b) + grid.grain[i] * p.grain * 0.6).clamp(0.0, 1.0);
        if dens > 0.10 && last > 0 {
            let d = if p.invert { 1.0 - dens } else { dens };
            let idx = ((d * last as f32) as usize).min(last);
            chars[i] = ramp[idx];
            colors[i] = [
                (r * 255.0).clamp(0.0, 255.0) as u8,
                (g * 255.0).clamp(0.0, 255.0) as u8,
                (b * 255.0).clamp(0.0, 255.0) as u8,
            ];
        }
    }
    Picture { cols, rows, chars, colors }
}

/// The ink glitch: rows slide sideways, a few rows brighten, and the red channel slides everywhere.
fn glitch(br: &mut [f32], bg: &mut [f32], bb: &mut [f32], cols: usize, rows: usize, amount: f32, seed: u64) {
    let mut rng = Rng(seed.wrapping_mul(48));
    let mut tmp = vec![0.0f32; cols];
    let bursts = (6.0 + amount * 16.0) as usize;
    if rows > 6 {
        for _ in 0..bursts {
            let rr = rng.int(3, rows as i64 - 3) as usize;
            let sh = rng.int(-16, 17);
            let base = rr * cols;
            roll(br, base, cols, sh, &mut tmp);
            roll(bg, base, cols, sh, &mut tmp);
            roll(bb, base, cols, sh, &mut tmp);
            if rr.is_multiple_of(3) {
                for k in 0..cols {
                    br[base + k] = (br[base + k] + 0.5 * amount).min(1.0);
                }
            }
        }
    }
    for r in 0..rows {
        roll(br, r * cols, cols, 3, &mut tmp);
    }
}

/// Shift one row cyclically by `sh` cells.
fn roll(buf: &mut [f32], base: usize, cols: usize, sh: i64, tmp: &mut [f32]) {
    for (c, t) in tmp.iter_mut().enumerate().take(cols) {
        let src = ((c as i64 - sh).rem_euclid(cols as i64)) as usize;
        *t = buf[base + src];
    }
    buf[base..base + cols].copy_from_slice(&tmp[..cols]);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luma(p: &Picture, c: usize, r: usize) -> u8 {
        let i = r * p.cols + c;
        p.colors[i].iter().map(|&v| v as u32).sum::<u32>().min(255) as u8
    }

    #[test]
    fn default_eye_shows_iris_and_sclera_but_not_the_pupil() {
        // Upstream renders the pupil as near-black, below the ink threshold, so it stays blank.
        let pic = render(&EyeParams::default());
        let (cx, cy) = (pic.cols / 2, pic.rows / 2);
        assert_eq!(pic.chars[cy * pic.cols + cx], b' ', "the pupil is empty");
        // A ring of iris around the centre is drawn.
        let ring = (0..pic.cols).any(|c| pic.chars[cy * pic.cols + c] != b' ');
        assert!(ring, "the eye has visible cells on its middle row");
        // The skin around the eye fills the frame (as upstream); the vignette keeps the corners dark.
        let corner = pic.colors[0];
        let centre = pic.colors[(pic.rows / 2) * pic.cols + pic.cols / 2 + 10];
        assert!(corner.iter().map(|&v| v as u32).sum::<u32>() < centre.iter().map(|&v| v as u32).sum::<u32>() + 200);
    }

    #[test]
    fn gaze_moves_the_iris() {
        let base = render(&EyeParams::default());
        let right = render(&EyeParams { yaw: 0.4, ..EyeParams::default() });
        assert_ne!(base.colors, right.colors, "looking right changes the picture");
    }

    #[test]
    fn closed_lids_hide_the_white_of_the_eye() {
        // Bright (sclera-coloured) cells disappear when the lids close: the skin takes their place.
        let bright = |p: &Picture| {
            p.colors.iter().zip(&p.chars).filter(|(c, &ch)| ch != b' ' && c.iter().all(|&v| v > 200)).count()
        };
        let open = render(&EyeParams::default());
        let shut = render(&EyeParams { lid_open: 0.02, ..EyeParams::default() });
        assert!(bright(&shut) < bright(&open), "{} < {}", bright(&shut), bright(&open));
    }

    #[test]
    fn every_pattern_renders_something() {
        for pattern in 0..PATTERN_NAMES.len() {
            let pic = render(&EyeParams { pattern, cols: 60, rows: 30, ..EyeParams::default() });
            assert!(pic.chars.iter().any(|&c| c != b' '), "pattern {pattern} is blank");
        }
    }

    #[test]
    fn rendering_is_deterministic() {
        let p = EyeParams { yaw: 0.2, pitch: -0.1, glitch: 0.5, glitch_seed: 7, ..EyeParams::default() };
        assert_eq!(render(&p), render(&p));
    }

    #[test]
    fn themes_change_the_colour() {
        let blood = render(&EyeParams::default());
        let (iris, vein, env, bg) = theme(1);
        let green = render(&EyeParams { iris, vein_col: vein, env, bg, ..EyeParams::default() });
        assert_ne!(blood.colors, green.colors);
        let _ = luma(&green, 0, 0);
    }
}
