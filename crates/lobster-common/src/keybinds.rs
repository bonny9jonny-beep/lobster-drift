use serde::{Deserialize, Serialize};
use std::env;
use std::path::PathBuf;
use std::process::Command;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KeybindEntry {
    #[serde(default)]
    pub mods: String,
    pub key: String,
    pub action: String,
    #[serde(alias = "section", alias = "category")]
    pub category: String,
}

impl KeybindEntry {
    pub fn formatted_combo(&self) -> String {
        if self.mods.is_empty() {
            self.key.clone()
        } else {
            format!("{}+{}", self.mods, self.key)
        }
    }
}

/// Load keybindings for the active Wayland compositor
pub fn load_keybinds() -> Vec<KeybindEntry> {
    if crate::alt_tab::Compositor::current() == Some(crate::alt_tab::Compositor::DriftWm) {
        let user = std::fs::read_to_string(crate::alt_tab::Compositor::DriftWm.main_config()).unwrap_or_default();
        let reference = REFERENCE_PATHS.iter().find_map(|p| std::fs::read_to_string(p).ok());
        return parse_driftwm(&user, reference.as_deref());
    }
    let script_path = if env::var("NIRI_SOCKET").is_ok() {
        find_script("scripts/parse-niri-binds.py")
    } else if env::var("HYPRLAND_INSTANCE_SIGNATURE").is_ok() {
        find_script("scripts/parse-hyprland-binds.py")
    } else {
        // MangoWM or default
        find_script("scripts/parse-mango-binds.py")
    };

    if let Some(script) = script_path {
        if let Ok(output) = Command::new("python3").arg(&script).output() {
            if output.status.success() {
                let text = String::from_utf8_lossy(&output.stdout);
                if let Ok(entries) = serde_json::from_str::<Vec<KeybindEntry>>(&text) {
                    if !entries.is_empty() {
                        return entries;
                    }
                } else if let Ok(val) = serde_json::from_str::<serde_json::Value>(&text) {
                    if let Some(arr) = val.as_array() {
                        let parsed: Vec<KeybindEntry> = arr.iter().filter_map(|item| {
                            let key = item.get("key")?.as_str()?.to_string();
                            let action = item.get("action")?.as_str()?.to_string();
                            let category = item.get("section")
                                .or_else(|| item.get("category"))
                                .and_then(|v| v.as_str())
                                .unwrap_or("General")
                                .to_string();
                            let mods = item.get("mods")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string();
                            Some(KeybindEntry { mods, key, action, category })
                        }).collect();
                        if !parsed.is_empty() {
                            return parsed;
                        }
                    }
                }
            }
        }
    }

    fallback_keybinds()
}

pub(crate) fn find_script(rel_path: &str) -> Option<PathBuf> {
    let mut candidates = vec![
        PathBuf::from(rel_path),
        PathBuf::from("..").join(rel_path),
        PathBuf::from("../..").join(rel_path),
    ];

    if let Ok(home) = env::var("HOME") {
        candidates.push(PathBuf::from(&home).join(".local/share/lobster").join(rel_path));
        candidates.push(PathBuf::from(&home).join(".config/quickshell/lobster").join(rel_path));
    }

    if let Ok(exe) = env::current_exe() {
        if let Some(p) = exe.parent() {
            candidates.push(p.join("../share/lobster").join(rel_path));
            candidates.push(p.join(rel_path));
        }
    }

    for p in &candidates {
        if p.exists() {
            return Some(p.clone());
        }
    }
    None
}

/// Where driftwm installs its documented configuration (`make install` puts it in /etc).
/// Its default bindings are listed there as commented-out lines.
const REFERENCE_PATHS: [&str; 2] = ["/etc/driftwm/config.reference.toml", "/usr/share/driftwm/config.reference.toml"];

/// A `"key" = "action"` line of driftwm's `[keybindings]` table. `commented` accepts a
/// commented-out line (the defaults in config.reference.toml); user configs must be active.
fn driftwm_binding(line: &str, commented: bool) -> Option<(String, String)> {
    let mut s = line.trim();
    if commented {
        s = s.strip_prefix('#')?.trim_start();
    }
    let rest = s.strip_prefix('"')?;
    let end = rest.find('"')?;
    let key = rest[..end].to_string();
    let after = rest[end + 1..].trim_start().strip_prefix('=')?.trim_start();
    let value = after.strip_prefix('"')?;
    let action = value[..value.find('"')?].to_string();
    Some((key, action))
}

/// The lines of the `[keybindings]` table, as `(key, action)` pairs in file order.
fn driftwm_table(text: &str, commented: bool) -> Vec<(String, String)> {
    let mut in_table = false;
    let mut out = Vec::new();
    for line in text.lines() {
        let t = line.trim();
        if t == "[keybindings]" {
            in_table = true;
            continue;
        }
        if t.starts_with('[') {
            in_table = false;
            continue;
        }
        if in_table {
            if let Some(b) = driftwm_binding(line, commented) {
                out.push(b);
            }
        }
    }
    out
}

/// A top-level `name = "value"` setting (active, or commented when `commented`).
fn driftwm_setting(text: &str, name: &str, commented: bool) -> Option<String> {
    text.lines().find_map(|line| {
        let mut s = line.trim();
        if commented {
            s = s.strip_prefix('#')?.trim_start();
        }
        let rest = s.strip_prefix(name)?.trim_start().strip_prefix('=')?.trim();
        Some(rest.trim_start_matches('"').split('"').next().unwrap_or("").to_string())
    })
}

/// Whether the user turned off driftwm's default keybindings (`disable_defaults = ["keys"]`).
fn driftwm_drops_default_keys(user: &str) -> bool {
    user.lines().any(|l| {
        let t = l.trim();
        t.starts_with("disable_defaults") && t.contains("\"keys\"") && !t.starts_with('#')
    })
}

/// driftwm's bindings: the defaults from config.reference.toml (when installed), overridden by
/// the user's `[keybindings]`. A binding set to `"none"` is removed. Modifiers are written the way
/// the other compositors' lists write them (`SUPER+SHIFT`), with `mod` replaced by `mod_key`.
pub(crate) fn parse_driftwm(user: &str, reference: Option<&str>) -> Vec<KeybindEntry> {
    let mut merged: Vec<(String, String)> = Vec::new();
    if let Some(r) = reference.filter(|_| !driftwm_drops_default_keys(user)) {
        merged = driftwm_table(r, true);
    }
    for (key, action) in driftwm_table(user, false) {
        merged.retain(|(k, _)| *k != key);
        if action != "none" {
            merged.push((key, action));
        }
    }
    let mod_key = driftwm_setting(user, "mod_key", false)
        .or_else(|| reference.and_then(|r| driftwm_setting(r, "mod_key", true)))
        .unwrap_or_else(|| "super".to_string());
    merged
        .into_iter()
        .map(|(key, action)| {
            let mut parts: Vec<String> = key.split('+').map(|p| p.trim().to_lowercase()).collect();
            let name = parts.pop().unwrap_or_default();
            let mods = parts
                .iter()
                .map(|m| if m == "mod" { mod_key.to_uppercase() } else { m.to_uppercase() })
                .collect::<Vec<_>>()
                .join("+");
            // `q` -> `Q`, `return` -> `Return`, like the other compositors' viewers.
            let name = {
                let mut c = name.chars();
                c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
            };
            KeybindEntry { mods, key: name, category: driftwm_category(&action).into(), action }
        })
        .collect()
}

/// A section for the viewer, by what the action does.
fn driftwm_category(action: &str) -> &'static str {
    let a = action.trim();
    if a.contains("lobster-ctl") {
        "Lobster Drift"
    } else if a.starts_with("exec") || a.starts_with("spawn") {
        "Apps"
    } else if ["zoom", "home-toggle", "go-to-bookmark", "set-bookmark", "move-to-bookmark", "pan-viewport"].iter().any(|p| a.starts_with(p)) {
        "Canvas"
    } else if ["close", "suspend", "relaunch", "focus", "cycle", "fit", "fill", "center", "toggle", "nudge", "move", "grow", "shrink", "resize", "send"].iter().any(|p| a.starts_with(p)) {
        "Windows"
    } else {
        "Session"
    }
}

fn fallback_keybinds() -> Vec<KeybindEntry> {
    vec![
        KeybindEntry {
            mods: "Super".to_string(),
            key: "Space".to_string(),
            action: "Open App Launcher".to_string(),
            category: "Launcher".to_string(),
        },
        KeybindEntry {
            mods: "Super".to_string(),
            key: "L".to_string(),
            action: "Lock Session".to_string(),
            category: "Session".to_string(),
        },
        KeybindEntry {
            mods: "Super".to_string(),
            key: "V".to_string(),
            action: "Clipboard History".to_string(),
            category: "Tools".to_string(),
        },
        KeybindEntry {
            mods: "Super".to_string(),
            key: "Period".to_string(),
            action: "Emoji Picker".to_string(),
            category: "Tools".to_string(),
        },
        KeybindEntry {
            mods: "Super".to_string(),
            key: "P".to_string(),
            action: "Color Picker".to_string(),
            category: "Tools".to_string(),
        },
        KeybindEntry {
            mods: "Super+Shift".to_string(),
            key: "E".to_string(),
            action: "Power Menu".to_string(),
            category: "Session".to_string(),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fallback_keybinds() {
        let binds = fallback_keybinds();
        assert!(!binds.is_empty());
        assert_eq!(binds[0].category, "Launcher");
    }

    /// Needs a running MangoWM session with its config (the parser script reads it).
    #[test]
    #[ignore]
    fn test_load_keybinds_live() {
        let binds = load_keybinds();
        assert!(binds.len() > 10, "Expected >10 keybinds, got {}", binds.len());
    }

    #[test]
    fn driftwm_defaults_and_overrides() {
        let reference = "# [keybindings]\n[keybindings]\n# # description\n# \"mod+return\" = \"exec-terminal\"   # comment\n# \"alt+tab\" = \"cycle-windows forward\"\n# \"mod+d\" = \"exec-launcher\"\n[mouse]\n# \"alt+left\" = \"move-window\"\n";
        let user = "mod_key = \"alt\"\n[keybindings]\n\"mod+d\" = \"spawn lobster-ctl launcher toggle\"\n\"alt+tab\" = \"none\"\n\"mod+shift+q\" = \"close-window\"\n# \"mod+x\" = \"commented out\"\n";
        let entries = parse_driftwm(user, Some(reference));
        let find = |k: &str| entries.iter().find(|e| e.key == k || e.formatted_combo() == k).cloned();
        // The default is kept, with `mod` written as the configured modifier.
        assert_eq!(find("ALT+Return").map(|e| e.action), Some("exec-terminal".into()));
        // The user replaces a default.
        let d = entries.iter().find(|e| e.key == "D").expect("D");
        assert_eq!(d.action, "spawn lobster-ctl launcher toggle");
        assert_eq!(d.category, "Lobster Drift");
        // `none` removes a default.
        assert!(entries.iter().all(|e| e.key != "Tab"));
        // A user-only binding.
        let q = entries.iter().find(|e| e.key == "Q").expect("Q");
        assert_eq!(q.mods, "ALT+SHIFT");
        assert_eq!(q.category, "Windows");
        // Commented user lines and table headers are not bindings.
        assert!(entries.iter().all(|e| e.key != "X"));
        assert!(entries.iter().all(|e| e.action != "move-window"));
    }

    #[test]
    fn driftwm_without_reference() {
        let user = "[keybindings]\n\"mod+c\" = \"center-window\"\n";
        let e = parse_driftwm(user, None);
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].mods, "SUPER");
        assert_eq!(e[0].key, "C");
        assert_eq!(e[0].category, "Windows");
    }

    #[test]
    fn driftwm_disable_defaults_keeps_only_user_keys() {
        let reference = "[keybindings]\n# \"mod+q\" = \"close-window\"\n";
        let user = "[bindings]\ndisable_defaults = [\"keys\"]\n[keybindings]\n\"mod+t\" = \"toggle-pin-to-screen\"\n";
        let e = parse_driftwm(user, Some(reference));
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].key, "T");
    }

    #[test]
    fn driftwm_template_parses() {
        // The shipped template must load through the viewer's parser: the same file users copy.
        let template = include_str!("../../../deploy/lobster-drift.toml");
        let entries = parse_driftwm(template, None);
        assert!(entries.iter().any(|e| e.action == "spawn lobster-ctl launcher toggle" && e.mods == "SUPER" && e.key == "Space"));
        assert!(entries.iter().any(|e| e.key == "Print" && e.category == "Lobster Drift"));
        assert!(entries.iter().all(|e| e.action != "spawn lobster-ctl switcher next"), "switcher stays commented out");
    }
}
