//! The Lua API that wallpaper authors call: `draw.*`, `background.*`.
//!
//! Every function records a command in the frame's [`DrawList`]; nothing is drawn here. Arguments
//! are tables with named fields, so calls read well and extra fields are ignored:
//!
//! ```lua
//! draw.circle{ x = 400, y = 300, r = 40, color = "#ffffff", alpha = 0.9, z = 2 }
//! ```
//!
//! Errors (a missing field, a bad colour, a path outside the pack) raise a Lua error, which the
//! sandbox turns into a fault for that frame; the wallpaper keeps running.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use mlua::{Lua, Result as LuaResult, Table, Value};

use crate::draw::{hash01, BackgroundCmd, Command, DrawList, Glitch, Rgba};
use crate::pack::resolve;

type Shared = Rc<RefCell<DrawList>>;

fn lerr(msg: impl Into<String>) -> mlua::Error {
    mlua::Error::RuntimeError(msg.into())
}

fn num(t: &Table, key: &str) -> LuaResult<f32> {
    t.get::<Option<f64>>(key)?.map(|v| v as f32).ok_or_else(|| lerr(format!("missing number '{key}'")))
}

fn opt_num(t: &Table, key: &str, default: f32) -> LuaResult<f32> {
    Ok(t.get::<Option<f64>>(key)?.map(|v| v as f32).unwrap_or(default))
}

fn opt_str(t: &Table, key: &str) -> LuaResult<Option<String>> {
    t.get::<Option<String>>(key)
}

fn colour(t: &Table, default: &str) -> LuaResult<Rgba> {
    let text = opt_str(t, "color")?.unwrap_or_else(|| default.to_string());
    let c = Rgba::parse(&text).map_err(|e| lerr(e.to_string()))?;
    Ok(c.with_alpha(opt_num(t, "alpha", 1.0)?))
}

fn z_of(t: &Table) -> LuaResult<i32> {
    Ok(opt_num(t, "z", 0.0)? as i32)
}

fn asset(root: &Path, t: &Table, key: &str) -> LuaResult<PathBuf> {
    let rel = opt_str(t, key)?.ok_or_else(|| lerr(format!("missing '{key}'")))?;
    resolve(root, &rel).map_err(|e| lerr(e.to_string()))
}

/// The arguments of `draw.eye`. Every field is optional; the defaults are upstream's "blood" eye.
fn eye_params(t: &Table) -> LuaResult<crate::eye::EyeParams> {
    use crate::eye::EyeParams;
    let mut p = EyeParams::default();
    let colour_of = |key: &str, default: Rgba| -> LuaResult<Rgba> {
        match opt_str(t, key)? {
            Some(s) => Rgba::parse(&s).map_err(|e| lerr(e.to_string())),
            None => Ok(default),
        }
    };
    p.cols = opt_num(t, "cols", p.cols as f32)?.clamp(8.0, 400.0) as usize;
    p.rows = opt_num(t, "rows", p.rows as f32)?.clamp(4.0, 200.0) as usize;
    p.cell_aspect = opt_num(t, "cell_aspect", p.cell_aspect)?;
    p.yaw = opt_num(t, "yaw", p.yaw)?;
    p.pitch = opt_num(t, "pitch", p.pitch)?;
    p.pupil_scale = opt_num(t, "pupil", p.pupil_scale)?;
    p.lid_open = opt_num(t, "lid", p.lid_open)?.clamp(0.0, 1.0);
    p.threat = opt_num(t, "threat", p.threat)?;
    p.scale = opt_num(t, "scale", p.scale)?;
    p.off_x = opt_num(t, "off_x", p.off_x)?;
    p.off_y = opt_num(t, "off_y", p.off_y)?;
    p.pattern = (opt_num(t, "pattern", 0.0)? as usize).min(9);
    p.pat_scale = opt_num(t, "pat_scale", p.pat_scale)?;
    p.pat_rot_deg = opt_num(t, "pat_rot", p.pat_rot_deg)?;
    p.pat_gain = opt_num(t, "pat_gain", p.pat_gain)?;
    p.pat_tex = opt_num(t, "pat_tex", p.pat_tex)?;
    p.pat_rim = opt_num(t, "pat_rim", p.pat_rim)?;
    p.pat_col = colour_of("pat_color", p.pat_col)?;
    p.iris = colour_of("iris", p.iris)?;
    p.iris_mix = opt_num(t, "iris_mix", p.iris_mix)?;
    p.sclera = colour_of("sclera", p.sclera)?;
    p.vein_col = colour_of("vein", p.vein_col)?;
    p.vein_amt = opt_num(t, "vein_amt", p.vein_amt)?;
    p.env = colour_of("env", p.env)?;
    p.env_mix = opt_num(t, "env_mix", p.env_mix)?;
    if let Some(r) = opt_str(t, "ramp")? {
        if !r.is_empty() {
            p.ramp = r;
        }
    }
    p.grain = opt_num(t, "grain", p.grain)?;
    p.gamma = opt_num(t, "gamma", p.gamma)?;
    p.vignette = opt_num(t, "vignette", p.vignette)?;
    p.invert = t.get::<Option<bool>>("invert")?.unwrap_or(p.invert);
    p.glitch = opt_num(t, "glitch", 0.0)?.clamp(0.0, 1.0);
    p.glitch_seed = opt_num(t, "glitch_seed", 0.0)?.max(0.0) as u64;
    Ok(p)
}

/// Install `draw`, `background` and the sandboxed globals into `lua`.
pub fn install(lua: &Lua, draws: Shared, root: PathBuf) -> LuaResult<()> {
    let g = lua.globals();
    let draw = lua.create_table()?;

    {
        let d = draws.clone();
        draw.set("rect", lua.create_function(move |_, t: Table| {
            let c = colour(&t, "#ffffff")?;
            d.borrow_mut().push(z_of(&t)?, Command::Rect {
                x: num(&t, "x")?, y: num(&t, "y")?, w: num(&t, "w")?, h: num(&t, "h")?,
                radius: opt_num(&t, "radius", 0.0)?, color: c,
            });
            Ok(())
        })?)?;
    }
    {
        let d = draws.clone();
        draw.set("circle", lua.create_function(move |_, t: Table| {
            let c = colour(&t, "#ffffff")?;
            d.borrow_mut().push(z_of(&t)?, Command::Circle { x: num(&t, "x")?, y: num(&t, "y")?, r: num(&t, "r")?, color: c });
            Ok(())
        })?)?;
    }
    {
        let d = draws.clone();
        draw.set("text", lua.create_function(move |_, t: Table| {
            let c = colour(&t, "#ffffff")?;
            let text = opt_str(&t, "text")?.ok_or_else(|| lerr("missing 'text'"))?;
            d.borrow_mut().push(z_of(&t)?, Command::Text {
                x: num(&t, "x")?, y: num(&t, "y")?, size: opt_num(&t, "size", 16.0)?, text, color: c,
            });
            Ok(())
        })?)?;
    }
    {
        let d = draws.clone();
        draw.set("ascii", lua.create_function(move |_, t: Table| {
            let c = colour(&t, "#ffffff")?;
            let mut rows = Vec::new();
            let source: Option<Table> = match t.get::<Option<Table>>("rows")? {
                Some(r) => Some(r),
                None => t.get::<Option<Table>>("lines")?,
            };
            if let Some(source) = source {
                for line in source.sequence_values::<String>() {
                    rows.push(line?);
                }
            }
            let glitch = match t.get::<Option<Table>>("glitch")? {
                Some(gt) => Some(Glitch {
                    intensity: opt_num(&gt, "intensity", 0.2)?.clamp(0.0, 1.0),
                    shift: opt_num(&gt, "shift", 4.0)?,
                    split: opt_num(&gt, "split", 0.0)?,
                    seed: opt_num(&gt, "seed", 0.0)? as u32,
                }),
                None => None,
            };
            d.borrow_mut().push(z_of(&t)?, Command::Ascii {
                x: num(&t, "x")?, y: num(&t, "y")?, cell: opt_num(&t, "cell", 14.0)?, rows, color: c, glitch,
            });
            Ok(())
        })?)?;
    }
    {
        let d = draws.clone();
        let root = root.clone();
        draw.set("sprite", lua.create_function(move |_, t: Table| {
            let path = asset(&root, &t, "file")?;
            let w = t.get::<Option<f64>>("w")?.map(|v| v as f32);
            let h = t.get::<Option<f64>>("h")?.map(|v| v as f32);
            d.borrow_mut().push(z_of(&t)?, Command::Sprite {
                path, x: num(&t, "x")?, y: num(&t, "y")?, w, h,
                rot_deg: opt_num(&t, "rot", 0.0)?, scale: opt_num(&t, "scale", 1.0)?,
                alpha: opt_num(&t, "alpha", 1.0)?.clamp(0.0, 1.0),
            });
            Ok(())
        })?)?;
    }
    {
        let d = draws.clone();
        draw.set("eye", lua.create_function(move |_, t: Table| {
            let params = eye_params(&t)?;
            d.borrow_mut().push(z_of(&t)?, Command::Eye {
                x: num(&t, "x")?, y: num(&t, "y")?, w: num(&t, "w")?, h: num(&t, "h")?,
                params: Box::new(params),
            });
            Ok(())
        })?)?;
    }
    draw.set("hash", lua.create_function(|_, (a, b): (f64, f64)| {
        Ok(hash01(a as u32, b as u32) as f64)
    })?)?;
    g.set("draw", draw)?;

    let bg = lua.create_table()?;
    {
        let d = draws.clone();
        bg.set("color", lua.create_function(move |_, c: String| {
            let c = Rgba::parse(&c).map_err(|e| lerr(e.to_string()))?;
            d.borrow_mut().background = Some(BackgroundCmd::Color(c));
            Ok(())
        })?)?;
    }
    {
        let d = draws.clone();
        let root = root.clone();
        bg.set("image", lua.create_function(move |_, t: Table| {
            let p = asset(&root, &t, "file")?;
            d.borrow_mut().background = Some(BackgroundCmd::Image(p));
            Ok(())
        })?)?;
    }
    {
        let d = draws.clone();
        let root = root.clone();
        bg.set("frames", lua.create_function(move |_, t: Table| {
            let dir = asset(&root, &t, "dir")?;
            if !dir.is_dir() {
                return Err(lerr("background.frames: 'dir' is not a folder"));
            }
            let fps = opt_num(&t, "fps", 24.0)?.clamp(1.0, 120.0);
            d.borrow_mut().background = Some(BackgroundCmd::Frames { dir, fps });
            Ok(())
        })?)?;
    }
    {
        let d = draws.clone();
        let root = root.clone();
        bg.set("video", lua.create_function(move |_, t: Table| {
            let p = asset(&root, &t, "file")?;
            d.borrow_mut().background = Some(BackgroundCmd::Video(p));
            Ok(())
        })?)?;
    }
    {
        let d = draws.clone();
        bg.set("pan", lua.create_function(move |_, t: Table| {
            let (x, y) = (opt_num(&t, "x", 0.0)?, opt_num(&t, "y", 0.0)?);
            d.borrow_mut().background = Some(BackgroundCmd::Pan { x, y });
            Ok(())
        })?)?;
    }
    g.set("background", bg)?;

    // The sandbox: no files, no processes, no loading of other code.
    for name in ["dofile", "loadfile", "load", "require", "collectgarbage", "print"] {
        g.set(name, Value::Nil)?;
    }
    Ok(())
}
