//! A wallpaper pack: a folder with `manifest.toml`, a script and optional assets.
//!
//! ```text
//! my-wallpaper/
//!   manifest.toml        name, script entry, settings, background, limits
//!   main.lua             on_init(ctx) and on_frame(ctx)
//!   assets/              sprites (.png), fonts (.ttf), frame folders, anything the script loads
//! ```

use std::path::{Component, Path, PathBuf};
use std::time::SystemTime;

use anyhow::{anyhow, bail, Context, Result};
use serde::Deserialize;

/// The manifest, as written by the pack's author. Every table is optional except `[package]`.
#[derive(Clone, Debug, Deserialize)]
pub struct Manifest {
    pub package: Package,
    #[serde(default)]
    pub script: ScriptCfg,
    /// Values the user can change; exposed to the script as `ctx.settings`.
    #[serde(default)]
    pub settings: toml::Table,
    #[serde(default)]
    pub background: BackgroundCfg,
    #[serde(default)]
    pub assets: AssetsCfg,
    #[serde(default)]
    pub limits: Limits,
}

#[derive(Clone, Debug, Deserialize)]
pub struct Package {
    pub name: String,
    #[serde(default = "default_version")]
    pub version: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub description: String,
}

fn default_version() -> String {
    "0.1.0".into()
}

#[derive(Clone, Debug, Deserialize)]
pub struct ScriptCfg {
    #[serde(default = "default_entry")]
    pub entry: String,
}

impl Default for ScriptCfg {
    fn default() -> Self {
        ScriptCfg { entry: default_entry() }
    }
}

fn default_entry() -> String {
    "main.lua".into()
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct BackgroundCfg {
    /// `"color"` (default), `"image"` or `"frames"`.
    #[serde(default)]
    pub kind: String,
    pub color: Option<String>,
    pub file: Option<String>,
    pub dir: Option<String>,
    pub fps: Option<f32>,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct AssetsCfg {
    /// Monospace or proportional TTF used by `draw.text` and `draw.ascii`.
    pub font: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default)]
pub struct Limits {
    /// How often the scene is rendered, at most.
    pub fps: f32,
    /// Wall-clock budget for one `on_frame` call; a script that runs longer is stopped.
    pub frame_budget_ms: u64,
    /// Memory cap for the script's Lua heap.
    pub memory_mb: usize,
    /// Memory for decoded background pictures and video frames (a short loop fits entirely).
    pub frame_cache_mb: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Limits { fps: 30.0, frame_budget_ms: 50, memory_mb: 32, frame_cache_mb: 64 }
    }
}

impl Limits {
    /// Hard ceilings: a pack cannot ask for more than these, whatever its manifest says.
    pub fn clamped(&self) -> Limits {
        Limits {
            fps: self.fps.clamp(1.0, 60.0),
            frame_budget_ms: self.frame_budget_ms.clamp(1, 200),
            memory_mb: self.memory_mb.clamp(4, 256),
            frame_cache_mb: self.frame_cache_mb.clamp(8, 512),
        }
    }
}

/// A loaded pack: the manifest and the script source. Re-read with [`Pack::reload`].
#[derive(Clone, Debug)]
pub struct Pack {
    pub root: PathBuf,
    pub manifest: Manifest,
    pub script: String,
}

impl Pack {
    pub fn load(root: impl AsRef<Path>) -> Result<Pack> {
        let root = root.as_ref().canonicalize().with_context(|| format!("pack folder {:?}", root.as_ref()))?;
        let text = std::fs::read_to_string(root.join("manifest.toml")).context("reading manifest.toml")?;
        let manifest: Manifest = toml::from_str(&text).context("manifest.toml")?;
        if manifest.package.name.trim().is_empty() {
            bail!("manifest.toml: [package] name is empty");
        }
        let entry = resolve(&root, &manifest.script.entry).context("script.entry")?;
        let script = std::fs::read_to_string(&entry).with_context(|| format!("reading {}", manifest.script.entry))?;
        Ok(Pack { root, manifest, script })
    }

    /// Resolve a path written in the pack (relative to its folder) to an absolute path inside it.
    /// Rejects absolute paths, `..`, and symlinks that point outside the folder.
    pub fn asset(&self, rel: &str) -> Result<PathBuf> {
        resolve(&self.root, rel)
    }

    /// Newest modification time under the pack folder: changes when any file is saved.
    pub fn fingerprint(&self) -> SystemTime {
        newest(&self.root, 0)
    }

    pub fn limits(&self) -> Limits {
        self.manifest.limits.clamped()
    }
}

/// Join `rel` to `root` after checking that it stays inside `root`.
pub fn resolve(root: &Path, rel: &str) -> Result<PathBuf> {
    let p = Path::new(rel);
    if p.is_absolute() || p.components().any(|c| matches!(c, Component::ParentDir | Component::Prefix(_))) {
        return Err(anyhow!("'{rel}' must be a path inside the pack (no '..', no absolute paths)"));
    }
    let full = root.join(p);
    let real = full.canonicalize().with_context(|| format!("'{rel}' not found in the pack"))?;
    if !real.starts_with(root) {
        return Err(anyhow!("'{rel}' points outside the pack"));
    }
    Ok(real)
}

fn newest(dir: &Path, depth: u32) -> SystemTime {
    let mut best = SystemTime::UNIX_EPOCH;
    if depth > 6 {
        return best;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return best };
    for e in rd.flatten() {
        let path = e.path();
        let Ok(meta) = e.metadata() else { continue };
        if let Ok(t) = meta.modified() {
            best = best.max(t);
        }
        if meta.is_dir() {
            best = best.max(newest(&path, depth + 1));
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_pack(files: &[(&str, &str)]) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("pw-test-{}-{}", std::process::id(), rand_id()));
        for (name, body) in files {
            let p = dir.join(name);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, body).unwrap();
        }
        dir
    }

    fn rand_id() -> u128 {
        SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_nanos()
    }

    #[test]
    fn loads_minimal_pack_with_defaults() {
        let dir = temp_pack(&[("manifest.toml", "[package]\nname = \"demo\"\n"), ("main.lua", "function on_frame(ctx) end")]);
        let pack = Pack::load(&dir).unwrap();
        assert_eq!(pack.manifest.package.name, "demo");
        assert_eq!(pack.manifest.script.entry, "main.lua");
        assert!(pack.script.contains("on_frame"));
    }

    #[test]
    fn rejects_paths_outside_the_pack() {
        let dir = temp_pack(&[("manifest.toml", "[package]\nname = \"demo\"\n"), ("main.lua", "")]);
        let pack = Pack::load(&dir).unwrap();
        assert!(pack.asset("../etc/passwd").is_err());
        assert!(pack.asset("/etc/passwd").is_err());
        assert!(pack.asset("missing.png").is_err());
    }

    #[test]
    fn limits_are_clamped() {
        let l = Limits { fps: 1000.0, frame_budget_ms: 10_000, memory_mb: 10_000, frame_cache_mb: 1 }.clamped();
        assert_eq!((l.fps, l.frame_budget_ms, l.memory_mb, l.frame_cache_mb), (60.0, 200, 256, 8));
    }
}
