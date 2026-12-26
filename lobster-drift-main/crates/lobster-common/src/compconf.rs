//! Stub: compositor config editor is disabled. Only driftwm is supported,
//! and driftwm's config is edited manually (see deploy/lobster-drift.toml).

use crate::alt_tab::Compositor;

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Binding {
    pub mods: String,
    pub key: String,
    pub action: String,
    pub file: std::path::PathBuf,
    pub line: usize,
    pub editable: bool,
    pub flags: String,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Rule {
    pub app_id: String,
    pub title: String,
    pub floating: Option<bool>,
    pub width: String,
    pub height: String,
    pub workspace: String,
    pub opacity: String,
    pub once: bool,
    pub name: String,
    pub lead: String,
    pub indent: String,
    pub other: Vec<String>,
    pub file: std::path::PathBuf,
    pub line: usize,
    pub lines: usize,
    pub editable: bool,
}

/// The compositor whose bindings and window rules this editor can write.
/// Always None: driftwm config is edited manually.
pub fn current() -> Option<Compositor> {
    None
}

pub fn bindings(_c: Compositor) -> Vec<Binding> {
    Vec::new()
}

pub fn rules(_c: Compositor) -> Vec<Rule> {
    Vec::new()
}

pub fn save_rule(_c: Compositor, _old: Option<&Rule>, _new: Option<&Rule>) -> Result<(), String> {
    Err("Compositor config editor is disabled for driftwm".to_string())
}

pub fn save_binding(_c: Compositor, _old: Option<&Binding>, _new: Option<(&str, &str, &str)>) -> Result<(), String> {
    Err("Compositor config editor is disabled for driftwm".to_string())
}

pub fn reload(_c: Compositor) -> Result<(), String> {
    Err("Compositor config editor is disabled for driftwm".to_string())
}
