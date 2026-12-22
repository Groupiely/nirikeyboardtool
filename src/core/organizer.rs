use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use crate::core::include_graph::DiscoveredFile;
use crate::core::{parse_kdl_compat, CoreError};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BindCategory {
    Window,
    Workspace,
    Desktop,
    Settings,
    UserDefine,
}

impl BindCategory {
    pub const ALL: [Self; 5] = [Self::Window, Self::Workspace, Self::Desktop, Self::Settings, Self::UserDefine];

    pub fn title(self) -> &'static str {
        match self {
            Self::Window => "Window Management & Movement",
            Self::Workspace => "Workspace Movement",
            Self::Desktop => "Desktop, Monitor & Overview Movement",
            Self::Settings => "Settings & System Controls",
            Self::UserDefine => "User Define (Apps & Scripts)",
        }
    }

    pub fn eli5_summary(self) -> &'static str {
        match self {
            Self::Window => "Moves, resizes, closes, or switches focus between windows and columns.",
            Self::Workspace => "Jumps between virtual desktops (workspaces) or sends windows to another workspace.",
            Self::Desktop => "Moves focus or windows across monitors/outputs and toggles the desktop overview.",
            Self::Settings => "Controls system actions like quit, lock, screenshots, touchpad, or shortcut inhibition.",
            Self::UserDefine => "Launches your own apps, terminals, launchers, and custom shell scripts.",
        }
    }
}

#[derive(Debug, Clone)]
pub struct KeybindEntry {
    pub hotkey: String,
    pub action: String,
    pub args: Vec<String>,
    pub category: BindCategory,
    pub repeat_false: bool,
    pub allow_inhibiting_false: bool,
    pub cooldown_ms: Option<i128>,
    pub hotkey_overlay_title: Option<String>,
    pub source_file: PathBuf,
    pub device_tag: Option<String>,
}

impl KeybindEntry {
    pub fn is_quit_bind(&self) -> bool { self.action == "quit" }

    pub fn eli5_comment(&self) -> String {
        match self.action.as_str() {
            "quit" => "Safely exits Niri (shows confirmation unless skip-confirmation=true).".into(),
            "close-window" => "Closes the currently focused window.".into(),
            "toggle-overview" => "Opens or closes the workspace overview.".into(),
            "toggle-keyboard-shortcuts-inhibit" => "Escape hatch: reclaims shortcuts from a VM or fullscreen app.".into(),
            "spawn" | "spawn-sh" => format!("Runs your command: {}", self.args.join(" ")),
            other => format!("Runs Niri action `{other}`."),
        }
    }
}

pub fn categorize_action(action: &str) -> BindCategory {
    if matches!(action, "spawn" | "spawn-sh") { BindCategory::UserDefine }
    else if action.contains("workspace") { BindCategory::Workspace }
    else if action.contains("monitor") || action == "toggle-overview" { BindCategory::Desktop }
    else if ["window", "column", "fullscreen", "maximize", "floating", "tabbed"].iter().any(|k| action.contains(k)) { BindCategory::Window }
    else { BindCategory::Settings }
}

pub fn should_default_repeat_false(hotkey: &str, action: &str) -> bool {
    let hk = hotkey.to_lowercase();
    hk.contains("wheelscroll") || hk.contains("touchpadscroll") || hk.contains("alt+tab") || hk.contains("alt+shift+tab")
        || matches!(action, "quit" | "spawn" | "spawn-sh" | "toggle-overview" | "toggle-keyboard-shortcuts-inhibit"
            | "toggle-touchpad" | "toggle-window-floating" | "switch-focus-between-floating-and-tiling"
            | "screenshot" | "screenshot-screen" | "screenshot-window")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ActionPriority { ToBeSet, ShouldBeSet, Optional }

pub fn action_priority(action: &str) -> ActionPriority {
    if matches!(action, "quit" | "close-window" | "toggle-keyboard-shortcuts-inhibit" | "toggle-overview"
        | "focus-column-left" | "focus-column-right" | "focus-workspace-up" | "focus-workspace-down") {
        ActionPriority::ToBeSet
    } else if matches!(action, "fullscreen-window" | "maximize-column" | "move-column-left" | "move-column-right"
        | "move-column-to-workspace-down" | "move-column-to-workspace-up" | "screenshot" | "screenshot-window"
        | "toggle-window-floating" | "switch-focus-between-floating-and-tiling"
        | "consume-or-expel-window-left" | "consume-or-expel-window-right") {
        ActionPriority::ShouldBeSet
    } else {
        ActionPriority::Optional
    }
}

pub fn should_default_allow_inhibiting_false(action: &str, args: &[String]) -> bool {
    matches!(action, "quit" | "toggle-keyboard-shortcuts-inhibit" | "power-off-monitors")
        || (matches!(action, "spawn" | "spawn-sh") && args.iter().any(|a| ["swaylock", "hyprlock", "gtklock"].iter().any(|l| a.contains(l))))
}

pub fn extract_keybinds(files: &[DiscoveredFile]) -> Result<Vec<KeybindEntry>, CoreError> {
    let mut entries = Vec::new();
    for file in files.iter().filter(|f| f.has_binds) {
        let doc = parse_kdl_compat(&file.path, &fs::read_to_string(&file.path)?)?;
        for node in doc.nodes().iter().filter(|n| n.name().value() == "binds") {
            let Some(children) = node.children() else { continue };
            for bind_node in children.nodes() {
                let hotkey = bind_node.name().value().to_string();
                let (mut repeat_false, mut allow_inhibiting_false, mut cooldown_ms, mut hotkey_overlay_title) = (false, false, None, None);
                for prop in bind_node.entries() {
                    match prop.name().map(|n| n.value()) {
                        Some("repeat") if prop.value().as_bool() == Some(false) => repeat_false = true,
                        Some("allow-inhibiting") if prop.value().as_bool() == Some(false) => allow_inhibiting_false = true,
                        Some("cooldown-ms") => cooldown_ms = prop.value().as_integer(),
                        Some("hotkey-overlay-title") => hotkey_overlay_title = prop.value().as_string().map(ToString::to_string),
                        _ => {}
                    }
                }
                let Some(action_node) = bind_node.children().and_then(|c| c.nodes().first()) else { continue };
                let action = action_node.name().value().to_string();
                let args: Vec<String> = action_node.entries().iter().filter(|e| e.name().is_none())
                    .filter_map(|e| e.value().as_string().map(ToString::to_string).or_else(|| e.value().as_integer().map(|i| i.to_string())))
                    .collect();
                repeat_false |= should_default_repeat_false(&hotkey, &action);
                allow_inhibiting_false |= should_default_allow_inhibiting_false(&action, &args);
                entries.push(KeybindEntry {
                    hotkey, category: categorize_action(&action), action, args, repeat_false,
                    allow_inhibiting_false, cooldown_ms, hotkey_overlay_title,
                    source_file: file.path.clone(), device_tag: file.device_tag.clone(),
                });
            }
        }
    }
    Ok(entries)
}

pub fn render_keybinds_kdl(entries: &[KeybindEntry]) -> String {
    let mut out = String::from("// Generated by nirikeyboardtool — safe, categorized Niri keybinds.\n// Full plain-English explanations are stored in KEYBIND-GUIDE.md.\n\nbinds {\n");
    for cat in BindCategory::ALL {
        let group: Vec<_> = entries.iter().filter(|e| e.category == cat).collect();
        if group.is_empty() { continue; }
        let _ = writeln!(out, "    // === {} ===", cat.title());
        for item in group {
            let mut props = Vec::new();
            if item.repeat_false { props.push("repeat=false".into()); }
            if item.allow_inhibiting_false { props.push("allow-inhibiting=false".into()); }
            if let Some(cd) = item.cooldown_ms { props.push(format!("cooldown-ms={cd}")); }
            if let Some(ref t) = item.hotkey_overlay_title { props.push(format!("hotkey-overlay-title=\"{}\"", escape_kdl(t))); }
            let prop_str = if props.is_empty() { String::new() } else { format!(" {}", props.join(" ")) };
            let args_str = if item.args.is_empty() { String::new() } else {
                format!(" {}", item.args.iter().map(|a| if a.parse::<i64>().is_ok() { a.clone() } else { format!("\"{}\"", escape_kdl(a)) }).collect::<Vec<_>>().join(" "))
            };
            let _ = writeln!(out, "    {}{} {{ {}{}; }}", item.hotkey, prop_str, item.action, args_str);
        }
        out.push('\n');
    }
    out.push_str("}\n");
    out
}

pub fn render_comment_result_md(entries: &[KeybindEntry]) -> String {
    let mut out = String::from("# KEYBIND-GUIDE.md — Niri Keybind Guide\n\nPlain-English summary of your reorganized Niri keybinds (`WIP-KB.kdl`).\n\n");
    for cat in BindCategory::ALL {
        let group: Vec<_> = entries.iter().filter(|e| e.category == cat).collect();
        if group.is_empty() { continue; }
        let _ = writeln!(out, "## {}\n{}\n", cat.title(), cat.eli5_summary());
        for item in group {
            let flags: Vec<&str> = [item.repeat_false.then_some("no-repeat"), item.allow_inhibiting_false.then_some("works-in-VM")].into_iter().flatten().collect();
            let flag_note = if flags.is_empty() { String::new() } else { format!(" _[{}]_ ", flags.join(", ")) };
            let dev = item.device_tag.as_deref().map(|d| format!(" [{d}]")).unwrap_or_default();
            let src = item.source_file.file_name().and_then(|n| n.to_str()).unwrap_or("config.kdl");
            let _ = writeln!(out, "- **`{}`**{}{}→ {} _(from `{}`)_", item.hotkey, dev, flag_note, item.eli5_comment(), src);
        }
        out.push('\n');
    }
    out
}

pub fn write_wip_outputs(target_dir: &Path, entries: &[KeybindEntry]) -> Result<(), CoreError> {
    fs::write(target_dir.join("WIP-KB.kdl"), render_keybinds_kdl(entries))?;
    fs::write(target_dir.join("KEYBIND-GUIDE.md"), render_comment_result_md(entries))?;
    Ok(())
}

fn escape_kdl(s: &str) -> String {
    s.replace('\0', "").replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n").replace('\r', "\\r")
}
