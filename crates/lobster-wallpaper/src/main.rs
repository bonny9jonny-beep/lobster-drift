//! `lobster-wallpaper`: run, render or check a wallpaper pack.
//!
//! ```text
//! lobster-wallpaper check  <pack> [--size WxH]
//! lobster-wallpaper render <pack> --out-dir DIR [--size WxH] [--frames N] [--fps F] [--cursor X,Y | --cursor-file P | --driftwm]
//! lobster-wallpaper run    <pack> --out-file PATH [--size WxH] [--fps F] [--cursor-file P | --driftwm]
//! lobster-wallpaper present <pack> [--cursor-file P | --driftwm]    (puts the pack on the desktop)
//! ```

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::{Duration, Instant};

use anyhow::{anyhow, bail, Context, Result};
use lobster_wallpaper::cursor::{CursorSource, DriftwmCursor, FileCursor, NoCursor, Pointer};
use lobster_wallpaper::Engine;

struct Fixed(Pointer);

impl CursorSource for Fixed {
    fn sample(&mut self) -> Option<Pointer> {
        Some(self.0)
    }
}

struct Opts {
    pack: PathBuf,
    size: (u32, u32),
    fps: f32,
    frames: u32,
    out_dir: Option<PathBuf>,
    out_file: Option<PathBuf>,
    cursor: Option<Box<dyn CursorSource>>,
}

fn parse(args: &[String]) -> Result<Opts> {
    let mut it = args.iter();
    let pack = PathBuf::from(it.next().ok_or_else(|| anyhow!("missing <pack> folder"))?);
    let mut o = Opts { pack, size: (1280, 800), fps: 30.0, frames: 1, out_dir: None, out_file: None, cursor: None };
    while let Some(flag) = it.next() {
        let mut value = || it.next().cloned().ok_or_else(|| anyhow!("{flag} needs a value"));
        match flag.as_str() {
            "--size" => {
                let v = value()?;
                let (w, h) = v.split_once('x').ok_or_else(|| anyhow!("--size wants WxH"))?;
                o.size = (w.parse()?, h.parse()?);
            }
            "--fps" => o.fps = value()?.parse()?,
            "--frames" => o.frames = value()?.parse()?,
            "--out-dir" => o.out_dir = Some(PathBuf::from(value()?)),
            "--out-file" => o.out_file = Some(PathBuf::from(value()?)),
            "--cursor" => {
                let v = value()?;
                let (x, y) = v.split_once(',').ok_or_else(|| anyhow!("--cursor wants X,Y"))?;
                o.cursor = Some(Box::new(Fixed(Pointer { x: x.parse()?, y: y.parse()? })));
            }
            "--cursor-file" => o.cursor = Some(Box::new(FileCursor { path: PathBuf::from(value()?) })),
            "--driftwm" => {
                o.cursor = match DriftwmCursor::connect_default() {
                    Some(c) => Some(Box::new(c)),
                    None => bail!("--driftwm: no running driftwm found"),
                }
            }
            other => bail!("unknown option {other}"),
        }
    }
    Ok(o)
}

/// The pointer source: the one asked for, else driftwm if it is running, else none.
fn cursor_or_default(c: Option<Box<dyn CursorSource>>) -> Box<dyn CursorSource> {
    c.or_else(|| DriftwmCursor::connect_default().map(|d| Box::new(d) as Box<dyn CursorSource>))
        .unwrap_or_else(|| Box::new(NoCursor))
}

fn run() -> Result<ExitCode> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (cmd, rest) = args.split_first().ok_or_else(|| anyhow!("usage: lobster-wallpaper <check|render|run> <pack> [options]"))?;
    let o = parse(rest)?;
    match cmd.as_str() {
        "present" => {
            let cursor = cursor_or_default(o.cursor);
            lobster_wallpaper::present::run(&o.pack, cursor)?;
            Ok(ExitCode::SUCCESS)
        }
        "check" => {
            let mut eng = Engine::open(&o.pack, o.size.0, o.size.1, cursor_or_default(o.cursor))?;
            eng.tick(0.0)?;
            match &eng.fault {
                None => {
                    println!("ok: {} {} ({} settings)", eng.pack.manifest.package.name, eng.pack.manifest.package.version, eng.pack.manifest.settings.len());
                    Ok(ExitCode::SUCCESS)
                }
                Some(f) => {
                    println!("fault: {f}");
                    Ok(ExitCode::FAILURE)
                }
            }
        }
        "render" => {
            let dir = o.out_dir.clone().ok_or_else(|| anyhow!("render needs --out-dir"))?;
            std::fs::create_dir_all(&dir)?;
            let mut eng = Engine::open(&o.pack, o.size.0, o.size.1, cursor_or_default(o.cursor))?;
            let step = 1.0 / o.fps as f64;
            let started = Instant::now();
            for i in 0..o.frames {
                eng.tick(i as f64 * step)?;
                eng.canvas_png(&dir.join(format!("frame_{i:04}.png")))?;
            }
            println!("rendered {} frames in {:.0} ms, last fault: {:?}", o.frames, started.elapsed().as_secs_f64() * 1000.0, eng.fault);
            Ok(ExitCode::SUCCESS)
        }
        "run" => {
            let out = o.out_file.clone().ok_or_else(|| anyhow!("run needs --out-file"))?;
            let mut eng = Engine::open(&o.pack, o.size.0, o.size.1, cursor_or_default(o.cursor))?;
            let frame_time = Duration::from_secs_f64(1.0 / o.fps as f64);
            let started = Instant::now();
            let mut last_check = Instant::now();
            loop {
                let t0 = Instant::now();
                // Looking for changes walks the pack folder: do it twice a second, not every frame.
                if last_check.elapsed() >= Duration::from_millis(500) {
                    eng.check_reload();
                    last_check = Instant::now();
                }
                eng.tick(started.elapsed().as_secs_f64())?;
                eng.canvas_png(&out)?;
                if let Some(rest) = frame_time.checked_sub(t0.elapsed()) {
                    std::thread::sleep(rest);
                }
            }
        }
        other => Err(anyhow!("unknown command '{other}' (check, render, run)")).context("usage"),
    }
}

fn main() -> ExitCode {
    match run() {
        Ok(code) => code,
        Err(e) => {
            eprintln!("lobster-wallpaper: {e:#}");
            ExitCode::FAILURE
        }
    }
}
