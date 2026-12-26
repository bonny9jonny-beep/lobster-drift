//! The script sandbox: one Lua state per pack, with a time budget per frame and a memory cap.
//!
//! * Each call to `on_frame` gets `budget` of wall-clock time. A Lua hook checks the clock every
//!   1000 VM instructions, so `while true do end` stops with an error instead of freezing the desktop.
//! * The Lua heap is capped (`memory_mb`); an allocation past the cap is a Lua error.
//! * Only the safe standard libraries are loaded, and file or code-loading functions are removed.
//!
//! Errors never escape as panics: the caller gets `Err` and keeps the last good frame.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{anyhow, Context, Result};
use mlua::{HookTriggers, Lua, LuaOptions, StdLib, Table, Value, VmState};

use crate::api;
use crate::draw::DrawList;

/// What the script sees about this frame, as `ctx`.
#[derive(Clone, Debug)]
pub struct CtxData {
    pub time: f64,
    pub dt: f64,
    pub frame: u64,
    pub width: f32,
    pub height: f32,
    /// Pointer position in wallpaper pixels, or `None` when unknown.
    pub cursor: Option<(f32, f32)>,
}

pub struct ScriptHost {
    lua: Lua,
    draws: Rc<RefCell<DrawList>>,
    deadline: Arc<Mutex<Option<Instant>>>,
    budget: Duration,
    /// Persistent table `ctx.state`; survives frames, reset on reload.
    state: Table,
    settings: Table,
    has_init: bool,
    initialised: bool,
}

pub fn lua_value(lua: &Lua, v: &toml::Value) -> mlua::Result<Value> {
    Ok(match v {
        toml::Value::String(s) => Value::String(lua.create_string(s)?),
        toml::Value::Integer(i) => Value::Integer(*i),
        toml::Value::Float(f) => Value::Number(*f),
        toml::Value::Boolean(b) => Value::Boolean(*b),
        toml::Value::Datetime(d) => Value::String(lua.create_string(d.to_string())?),
        toml::Value::Array(items) => {
            let t = lua.create_table()?;
            for (i, item) in items.iter().enumerate() {
                t.set(i + 1, lua_value(lua, item)?)?;
            }
            Value::Table(t)
        }
        toml::Value::Table(map) => {
            let t = lua.create_table()?;
            for (k, item) in map {
                t.set(k.as_str(), lua_value(lua, item)?)?;
            }
            Value::Table(t)
        }
    })
}

impl ScriptHost {
    /// Build a sandbox for `source` (the pack's script), rooted at `pack_root`.
    pub fn new(pack_root: &Path, source: &str, name: &str, settings: &toml::Table, budget: Duration, memory_mb: usize) -> Result<ScriptHost> {
        let lua = Lua::new_with(
            StdLib::TABLE | StdLib::STRING | StdLib::MATH | StdLib::COROUTINE | StdLib::UTF8,
            LuaOptions::new(),
        )
        .map_err(|e| anyhow!("creating Lua: {e}"))?;
        lua.set_memory_limit(memory_mb * 1024 * 1024).map_err(|e| anyhow!("memory limit: {e}"))?;

        let deadline: Arc<Mutex<Option<Instant>>> = Arc::new(Mutex::new(None));
        let dl = deadline.clone();
        lua.set_hook(HookTriggers::new().every_nth_instruction(1000), move |_lua, _dbg| {
            if let Some(t) = *dl.lock().unwrap() {
                if Instant::now() > t {
                    return Err(mlua::Error::RuntimeError("frame time budget exceeded (infinite loop?)".into()));
                }
            }
            Ok(VmState::Continue)
        });

        let draws = Rc::new(RefCell::new(DrawList::default()));
        api::install(&lua, draws.clone(), pack_root.to_path_buf()).map_err(|e| anyhow!("API: {e}"))?;

        let state = lua.create_table().map_err(|e| anyhow!("{e}"))?;
        let settings_lua = lua.create_table().map_err(|e| anyhow!("{e}"))?;
        for (k, v) in settings {
            settings_lua.set(k.as_str(), lua_value(&lua, v).map_err(|e| anyhow!("{e}"))?).map_err(|e| anyhow!("{e}"))?;
        }

        let mut host = ScriptHost {
            lua,
            draws,
            deadline,
            budget,
            state,
            settings: settings_lua,
            has_init: false,
            initialised: false,
        };
        host.run_chunk(source, name)?;
        let g = host.lua.globals();
        host.has_init = matches!(g.get::<Value>("on_init"), Ok(Value::Function(_)));
        Ok(host)
    }

    fn run_chunk(&mut self, source: &str, name: &str) -> Result<()> {
        self.arm();
        let res = self.lua.load(source).set_name(name).exec().map_err(|e| anyhow!("{name}: {e}"));
        self.disarm();
        res
    }

    fn arm(&self) {
        *self.deadline.lock().unwrap() = Some(Instant::now() + self.budget);
    }

    fn disarm(&self) {
        *self.deadline.lock().unwrap() = None;
    }

    fn make_ctx(&self, c: &CtxData) -> mlua::Result<Table> {
        let t = self.lua.create_table()?;
        t.set("time", c.time)?;
        t.set("dt", c.dt)?;
        t.set("frame", c.frame)?;
        t.set("width", c.width)?;
        t.set("height", c.height)?;
        t.set("state", self.state.clone())?;
        t.set("settings", self.settings.clone())?;
        let cur = self.lua.create_table()?;
        match c.cursor {
            Some((x, y)) => {
                cur.set("x", x)?;
                cur.set("y", y)?;
                cur.set("visible", true)?;
            }
            None => {
                cur.set("x", 0.0)?;
                cur.set("y", 0.0)?;
                cur.set("visible", false)?;
            }
        }
        t.set("cursor", cur)?;
        Ok(t)
    }

    /// Run `on_init(ctx)` once (if the script defines it).
    fn init(&mut self, c: &CtxData) -> Result<()> {
        if self.initialised || !self.has_init {
            self.initialised = true;
            return Ok(());
        }
        let ctx = self.make_ctx(c).map_err(|e| anyhow!("{e}"))?;
        self.arm();
        let f: mlua::Function = self.lua.globals().get("on_init").map_err(|e| anyhow!("{e}"))?;
        let res = f.call::<()>(ctx).map_err(|e| anyhow!("on_init: {e}"));
        self.disarm();
        self.initialised = true;
        res
    }

    /// Run one `on_frame(ctx)` and return what it drew. Clears the list first, so a script that
    /// returns early draws nothing (a fault gives an empty frame, not a stale one).
    pub fn frame(&mut self, c: &CtxData) -> Result<DrawList> {
        self.draws.borrow_mut().clear();
        self.init(c)?;
        let ctx = self.make_ctx(c).map_err(|e| anyhow!("{e}"))?;
        let f: Option<mlua::Function> = match self.lua.globals().get::<Value>("on_frame") {
            Ok(Value::Function(f)) => Some(f),
            _ => None,
        };
        if let Some(f) = f {
            self.arm();
            let res = f.call::<()>(ctx).map_err(|e| anyhow!("on_frame: {e}"));
            self.disarm();
            res.context("script error")?;
        }
        Ok(self.draws.borrow().clone())
    }
}

/// Where a pack's script lives, for error messages.
pub fn chunk_name(pack_root: &Path, entry: &str) -> String {
    let p: PathBuf = pack_root.join(entry);
    p.display().to_string()
}
