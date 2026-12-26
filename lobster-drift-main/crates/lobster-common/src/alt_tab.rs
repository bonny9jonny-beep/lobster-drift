//! Does driftwm already use Alt+Tab? Before Lobster Drift's window switcher takes the key,
//! driftwm's config (`~/.config/driftwm/config.toml`) is searched for Alt+Tab bindings,
//! and the user is told which lines to change and what to put there instead.

use std::path::{Path, PathBuf};

use crate::config::expand_home;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Compositor {
    DriftWm,
}

impl Compositor {
    pub fn name(self) -> &'static str {
        match self {
            Compositor::DriftWm => "driftwm",
        }
    }

    /// The running compositor, from the session environment.
    pub fn current() -> Option<Compositor> {
        let desk = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default().to_lowercase();
        if desk.contains("driftwm") || crate::driftwm::available() {
            Some(Compositor::DriftWm)
        } else {
            None
        }
    }

    /// driftwm reads `~/.config/driftwm/config.toml`.
    pub(crate) fn main_config(self) -> PathBuf {
        match self {
            Compositor::DriftWm => {
                let base = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|p| p.is_absolute());
                match base {
                    Some(b) => b.join("driftwm/config.toml"),
                    None => expand_home("~/.config/driftwm/config.toml"),
                }
            }
        }
    }

    /// The lines that make Alt+Tab (and Alt+Shift+Tab) open Lobster Drift's switcher.
    /// Inside driftwm's [keybindings] table. `spawn` (not `exec`) keeps a fullscreen window.
    fn lobster_binds(self) -> &'static str {
        match self {
            Compositor::DriftWm => "[keybindings]\n\"alt+tab\" = \"spawn lobster-ctl switcher next\"\n\"alt+shift+tab\" = \"spawn lobster-ctl switcher prev\"",
        }
    }
}

/// An Alt+Tab binding found in the compositor's config.
#[derive(Clone, Debug, PartialEq)]
pub struct Bind {
    pub file: PathBuf,
    /// 1-based.
    pub line: usize,
    pub text: String,
}

/// driftwm reads one TOML file and has no include.
pub(crate) fn files(c: Compositor) -> Vec<PathBuf> {
    let main = c.main_config();
    vec![main]
}

/// Whether a config line binds Alt+Tab or Alt+Shift+Tab (to something other than Lobster Drift).
pub fn binds_alt_tab(c: Compositor, line: &str) -> bool {
    let l = line.trim();
    if l.starts_with('#') || l.contains("lobster-ctl") {
        return false;
    }
    let lower = l.to_lowercase();
    match c {
        // TOML: `\"alt+tab\" = \"cycle-windows forward\"`. `= \"none\"` unbinds, so it does not clash.
        Compositor::DriftWm => {
            let Some((k, v)) = lower.split_once('=') else { return false };
            if v.trim().trim_matches('\"') == "none" {
                return false;
            }
            let key = k.trim().trim_matches('\"');
            let mut parts: Vec<&str> = key.split('+').map(str::trim).collect();
            let name = parts.pop().unwrap_or("");
            name == "tab" && parts.contains(&"alt") && parts.iter().all(|m| matches!(*m, "alt" | "shift"))
        }
    }
}

/// The compositor and its Alt+Tab bindings that would clash with Lobster Drift's switcher.
pub fn conflicts() -> Option<(Compositor, Vec<Bind>)> {
    let c = Compositor::current()?;
    let mut found = Vec::new();
    for f in files(c) {
        let Ok(text) = std::fs::read_to_string(&f) else { continue };
        for (i, line) in text.lines().enumerate() {
            if binds_alt_tab(c, line) {
                found.push(Bind { file: f.clone(), line: i + 1, text: line.trim().to_string() });
            }
        }
    }
    Some((c, found))
}

/// Whether the compositor already sends Alt+Tab to Lobster Drift.
pub fn lobster_bound() -> bool {
    let Some(c) = Compositor::current() else { return false };
    files(c).iter().filter_map(|f| std::fs::read_to_string(f).ok()).any(|t| t.lines().any(|l| {
        let l = l.trim_start();
        l.contains("lobster-ctl switcher") && !l.starts_with('#')
    }))
}

/// What to tell the user after turning the switcher on (None: nothing to do).
pub fn advice() -> Option<String> {
    let home = std::env::var("HOME").unwrap_or_default();
    let short = |p: &Path| {
        let s = p.display().to_string();
        if !home.is_empty() && s.starts_with(&home) { format!("~{}", &s[home.len()..]) } else { s }
    };
    let Some((c, binds)) = conflicts() else {
        return Some("Bind Alt+Tab to \u{201c}lobster-ctl switcher next\u{201d} (and Alt+Shift+Tab to \u{201c}lobster-ctl switcher prev\u{201d}) in driftwm.".into());
    };
    let add = c.lobster_binds().replace('\n', "   ");
    if binds.is_empty() {
        if lobster_bound() {
            return None;
        }
        return Some(format!("{} does not bind Alt+Tab yet. Add to {}:   {add}", c.name(), short(&c.main_config())));
    }
    let lines: Vec<String> = binds.iter().map(|b| format!("{}:{}  {}", short(&b.file), b.line, b.text)).collect();
    Some(format!(
        "{} already uses Alt+Tab: {}. Comment it out (put # in front), add   {add}   then reload with \u{201c}driftwm msg action reload-config\u{201d}.",
        c.name(),
        lines.join("; ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_alt_tab() {
        assert!(binds_alt_tab(Compositor::DriftWm, r#""alt+tab" = "cycle-windows forward""#));
        assert!(binds_alt_tab(Compositor::DriftWm, r#""alt+shift+tab" = "cycle-windows backward""#));
        assert!(!binds_alt_tab(Compositor::DriftWm, r#""alt+tab" = "none""#));
        assert!(!binds_alt_tab(Compositor::DriftWm, r#""alt+tab" = "spawn lobster-ctl switcher next""#));
        assert!(!binds_alt_tab(Compositor::DriftWm, r#"# "alt+tab" = "cycle-windows forward""#));
        assert!(!binds_alt_tab(Compositor::DriftWm, r#""mod+tab" = "zoom-in""#));
    }
}

#[cfg(test)]
mod live {
    /// Prints what Settings would say on this machine: cargo test advice_live -- --ignored --nocapture
    #[test]
    #[ignore]
    fn advice_live() {
        println!("{:?}", super::advice());
    }
}
