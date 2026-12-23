//! The frame loop: reload on change, sample the cursor, run the script, render, keep going on faults.
//!
//! Failure policy, in order of severity:
//! * a bad manifest or script on reload: the previous good version keeps running; the error is shown
//!   in [`Engine::fault`] and printed once;
//! * a script error or a blown time budget in one frame: that frame draws the background only;
//! * a panic anywhere in the frame: caught; the script is dropped until the next reload.
//!
//! The wallpaper never takes the desktop down with it.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use anyhow::{anyhow, Context, Result};

use crate::cursor::{CursorSource, Pointer};
use crate::draw::{BackgroundCmd, DrawList};
use crate::pack::Pack;
use crate::render::{Background, Renderer};
use crate::script::{chunk_name, CtxData, ScriptHost};

pub struct Engine {
    pub pack: Pack,
    pub renderer: Renderer,
    /// Last problem seen, or `None` when the wallpaper is healthy.
    pub fault: Option<String>,
    /// How many times the pack was reloaded since it was opened.
    pub reloads: u32,
    host: Option<ScriptHost>,
    cursor: Box<dyn CursorSource>,
    stamp: SystemTime,
    last_time: Option<f64>,
    frame: u64,
    width: u32,
    height: u32,
}

impl Engine {
    pub fn open(root: &Path, width: u32, height: u32, cursor: Box<dyn CursorSource>) -> Result<Engine> {
        let pack = Pack::load(root)?;
        let renderer = make_renderer(&pack, width, height)?;
        let stamp = pack.fingerprint();
        let mut e = Engine {
            pack,
            renderer,
            fault: None,
            reloads: 0,
            host: None,
            cursor,
            stamp,
            last_time: None,
            frame: 0,
            width,
            height,
        };
        e.build_host();
        Ok(e)
    }

    fn build_host(&mut self) {
        let limits = self.pack.limits();
        let name = chunk_name(&self.pack.root, &self.pack.manifest.script.entry);
        match ScriptHost::new(
            &self.pack.root,
            &self.pack.script,
            &name,
            &self.pack.manifest.settings,
            Duration::from_millis(limits.frame_budget_ms),
            limits.memory_mb,
        ) {
            Ok(h) => {
                self.host = Some(h);
                self.fault = None;
            }
            Err(e) => {
                self.host = None;
                self.report(format!("{e:#}"));
            }
        }
    }

    /// Record a fault; print it once per distinct message (not every frame).
    fn report(&mut self, msg: String) {
        if self.fault.as_deref() != Some(msg.as_str()) {
            eprintln!("[lobster-wallpaper] {msg}");
        }
        self.fault = Some(msg);
    }

    /// Reload the pack if any of its files changed. Returns true when a reload happened.
    pub fn check_reload(&mut self) -> bool {
        let stamp = self.pack.fingerprint();
        if stamp <= self.stamp {
            return false;
        }
        self.stamp = stamp;
        match Pack::load(&self.pack.root) {
            Ok(pack) => match make_renderer(&pack, self.width, self.height) {
                Ok(renderer) => {
                    self.pack = pack;
                    self.renderer = renderer;
                    self.reloads += 1;
                    self.build_host();
                }
                Err(e) => self.report(format!("assets: {e:#}")),
            },
            // Keep the last good pack and script running; show the error.
            Err(e) => self.report(format!("pack not reloaded: {e:#}")),
        }
        true
    }

    /// The background the manifest asks for, before any script override.
    fn default_background(&self) -> Result<Background> {
        let b = &self.pack.manifest.background;
        Ok(match b.kind.as_str() {
            "image" => {
                let f = b.file.as_deref().ok_or_else(|| anyhow!("[background] image needs 'file'"))?;
                Background::Image(self.pack.asset(f)?)
            }
            "video" => {
                let f = b.file.as_deref().ok_or_else(|| anyhow!("[background] video needs 'file'"))?;
                Background::Video(self.pack.asset(f)?)
            }
            "frames" => {
                let d = b.dir.as_deref().ok_or_else(|| anyhow!("[background] frames needs 'dir'"))?;
                Background::Frames { dir: self.pack.asset(d)?, fps: b.fps.unwrap_or(24.0).clamp(1.0, 120.0) }
            }
            _ => Background::Color(crate::draw::Rgba::parse(b.color.as_deref().unwrap_or("#000000"))?),
        })
    }

    /// Render one frame at `time` seconds since the wallpaper started. Returns `Err` only for a
    /// failure of the renderer itself; script problems are recorded in [`Engine::fault`].
    pub fn tick(&mut self, time: f64) -> Result<()> {
        let dt = self.last_time.map(|t| (time - t).max(0.0)).unwrap_or(0.0);
        self.last_time = Some(time);
        self.frame += 1;

        let cursor = self.cursor.sample().map(|Pointer { x, y }| (x, y));
        let ctx = CtxData {
            time,
            dt,
            frame: self.frame,
            width: self.width as f32,
            height: self.height as f32,
            cursor,
        };

        let list = match self.host.as_mut() {
            None => DrawList::default(),
            Some(host) => match catch_unwind(AssertUnwindSafe(|| host.frame(&ctx))) {
                Ok(Ok(list)) => {
                    if self.fault.is_some() {
                        self.fault = None;
                    }
                    list
                }
                Ok(Err(e)) => {
                    self.report(format!("{e:#}"));
                    DrawList::default()
                }
                Err(_) => {
                    self.report("internal error in the wallpaper script (dropped until reload)".into());
                    self.host = None;
                    DrawList::default()
                }
            },
        };

        let mut bg = match self.default_background() {
            Ok(bg) => bg,
            Err(e) => {
                self.report(format!("{e:#}"));
                Background::Color(crate::draw::Rgba::BLACK)
            }
        };
        if let Some(cmd) = &list.background {
            match cmd {
                BackgroundCmd::Color(c) => bg = Background::Color(*c),
                BackgroundCmd::Image(p) => bg = Background::Image(p.clone()),
                BackgroundCmd::Frames { dir, fps } => bg = Background::Frames { dir: dir.clone(), fps: *fps },
                BackgroundCmd::Video(p) => bg = Background::Video(p.clone()),
                BackgroundCmd::Pan { x, y } => self.renderer.set_pan(*x, *y),
            }
        }
        if let Err(e) = self.renderer.render(&bg, &list, time) {
            // A broken background (missing frame, bad PNG): draw the commands on black instead.
            self.report(format!("{e:#}"));
            self.renderer.render(&Background::Color(crate::draw::Rgba::BLACK), &list, time)?;
        }
        Ok(())
    }

    pub fn canvas_png(&self, path: &Path) -> Result<()> {
        let tmp: PathBuf = path.with_extension("png.tmp");
        self.renderer.canvas().save_png(&tmp).with_context(|| format!("writing {}", tmp.display()))?;
        std::fs::rename(&tmp, path).with_context(|| format!("replacing {}", path.display()))?;
        Ok(())
    }
}

fn make_renderer(pack: &Pack, width: u32, height: u32) -> Result<Renderer> {
    let font = match &pack.manifest.assets.font {
        Some(f) => Some(std::fs::read(pack.asset(f)?).with_context(|| format!("reading font {f}"))?),
        None => None,
    };
    Renderer::new(width, height, font.as_deref(), pack.limits().frame_cache_mb * 1024 * 1024)
}
