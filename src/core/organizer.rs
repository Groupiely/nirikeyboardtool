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
    pub const ALL: [BindCategory; 5] = [
        BindCategory::Window,
        BindCategory::Workspace,
        BindCategory::Desktop,
        BindCategory::Settings,
        BindCategory::UserDefine,
    ];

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
    pub fn is_quit_bind(&self) -> bool {
        self.action == "quit"
    }

    pub fn eli5_comment(&self) -> String {
        match self.action.as_str() {
            "quit" => "Safely exits Niri (shows confirmation unless skip-confirmation=true).".into(),
            "close-window" => "Closes the currently focused window.".into(),
            "toggle-overview" => "Opens or closes the workspace overview.".into(),
            "toggle-keyboard-shortcuts-inhibit" => {
                "Escape hatch: lets you reclaim shortcuts from a VM or fullscreen app.".into()
            }
            "spawn" | "spawn-sh" => {
                format!("Runs your command: {}", self.args.join(" "))
            }
            other => format!("Runs Niri action `{other}`."),
        }
    }
}

pub fn categorize_action(action: &str) -> BindCategory {
    if action == "spawn" || action == "spawn-sh" {
        return BindCategory::UserDefine;
    }
    if action.contains("workspace") {
        return BindCategory::Workspace;
    }
    if action.contains("monitor") || action == "toggle-overview" {
        return BindCategory::Desktop;
    }
    if action.contains("window")
        || action.contains("column")
        || action.contains("fullscreen")
        || action.contains("maximize")
        || action.contains("floating")
        || action.contains("tabbed")
    {
        return BindCategory::Window;
    }
    BindCategory::Settings
}

pub fn should_default_repeat_false(hotkey: &str, action: &str) -> bool {
    let hk = hotkey.to_lowercase();
    if hk.contains("wheelscroll") || hk.contains("touchpadscroll") {
        return true;
    }
    if hk.contains("alt+tab") || hk.contains("alt+shift+tab") {
        return true;
    }
    matches!(
        action,
        "quit"
            | "spawn"
            | "spawn-sh"
            | "toggle-overview"
            | "toggle-keyboard-shortcuts-inhibit"
            | "toggle-touchpad"
            | "toggle-window-floating"
            | "switch-focus-between-floating-and-tiling"
            | "screenshot"
            | "screenshot-screen"
            | "screenshot-window"
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ActionPriority {
    ToBeSet,
    ShouldBeSet,
    Optional,
}

pub fn action_priority(action: &str) -> ActionPriority {
    if matches!(
        action,
        "quit"
            | "close-window"
            | "toggle-keyboard-shortcuts-inhibit"
            | "toggle-overview"
            | "focus-column-left"
            | "focus-column-right"
            | "focus-workspace-up"
            | "focus-workspace-down"
    ) {
        ActionPriority::ToBeSet
    } else if matches!(
        action,
        "fullscreen-window"
            | "maximize-column"
            | "move-column-left"
            | "move-column-right"
            | "move-column-to-workspace-down"
            | "move-column-to-workspace-up"
            | "screenshot"
            | "screenshot-window"
            | "toggle-window-floating"
            | "switch-focus-between-floating-and-tiling"
            | "consume-or-expel-window-left"
            | "consume-or-expel-window-right"
    ) {
        ActionPriority::ShouldBeSet
    } else {
        ActionPriority::Optional
    }
}

pub fn should_default_allow_inhibiting_false(action: &str, args: &[String]) -> bool {
    if matches!(action, "quit" | "toggle-keyboard-shortcuts-inhibit" | "power-off-monitors") {
        return true;
    }
    if (action == "spawn" || action == "spawn-sh")
        && args
            .iter()
            .any(|a| a.contains("swaylock") || a.contains("hyprlock") || a.contains("gtklock"))
    {
        return true;
    }
    false
}

/// Extracts all keybinds from discovered KDL files and applies safety defaults.
pub fn extract_keybinds(files: &[DiscoveredFile]) -> Result<Vec<KeybindEntry>, CoreError> {
    let mut entries = Vec::new();
    for file in files {
        if !file.has_binds {
            continue;
        }
        let content = fs::read_to_string(&file.path)?;
        let doc = parse_kdl_compat(&file.path, &content)?;

        for node in doc.nodes().iter().filter(|n| n.name().value() == "binds") {
            let Some(children) = node.children() else {
                continue;
            };
            for bind_node in children.nodes() {
                let hotkey = bind_node.name().value().to_string();
                let mut repeat_false = false;
                let mut allow_inhibiting_false = false;
                let mut cooldown_ms = None;
                let mut hotkey_overlay_title = None;

                for prop in bind_node.entries() {
                    match prop.name().map(|n| n.value()) {
                        Some("repeat") if prop.value().as_bool() == Some(false) => {
                            repeat_false = true;
                        }
                        Some("allow-inhibiting") if prop.value().as_bool() == Some(false) => {
                            allow_inhibiting_false = true;
                        }
                        Some("cooldown-ms") => {
                            cooldown_ms = prop.value().as_integer();
                        }
                        Some("hotkey-overlay-title") => {
                            hotkey_overlay_title = prop.value().as_string().map(ToString::to_string);
                        }
                        _ => {}
                    }
                }

                let Some(action_doc) = bind_node.children() else {
                    continue;
                };
                let Some(action_node) = action_doc.nodes().first() else {
                    continue;
                };

                let action = action_node.name().value().to_string();
                let args: Vec<String> = action_node
                    .entries()
                    .iter()
                    .filter(|e| e.name().is_none())
                    .filter_map(|e| {
                        e.value()
                            .as_string()
                            .map(ToString::to_string)
                            .or_else(|| e.value().as_integer().map(|i| i.to_string()))
                    })
                    .collect();

                if should_default_repeat_false(&hotkey, &action) {
                    repeat_false = true;
                }
                if should_default_allow_inhibiting_false(&action, &args) {
                    allow_inhibiting_false = true;
                }

                entries.push(KeybindEntry {
                    hotkey,
                    category: categorize_action(&action),
                    action,
                    args,
                    repeat_false,
                    allow_inhibiting_false,
                    cooldown_ms,
                    hotkey_overlay_title,
                    source_file: file.path.clone(),
                    device_tag: file.device_tag.clone(),
                });
            }
        }
    }
    Ok(entries)
}

/// Renders clean, Niri-valid `WIP-KB.kdl` / `keybinds.kdl` content.
pub fn render_keybinds_kdl(entries: &[KeybindEntry]) -> String {
    let mut out = String::new();
    writeln!(
        out,
        "// Generated by nirikeyboardtool — safe, categorized Niri keybinds."
    )
    .ok();
    writeln!(
        out,
        "// Full plain-English explanations are stored in KEYBIND-GUIDE.md.\n"
    )
    .ok();
    writeln!(out, "binds {{").ok();

    for cat in BindCategory::ALL {
        let group: Vec<&KeybindEntry> = entries.iter().filter(|e| e.category == cat).collect();
        if group.is_empty() {
            continue;
        }
        writeln!(out, "    // === {} ===", cat.title()).ok();
        for item in group {
            let mut props = Vec::new();
            if item.repeat_false {
                props.push("repeat=false".to_string());
            }
            if item.allow_inhibiting_false {
                props.push("allow-inhibiting=false".to_string());
            }
            if let Some(cd) = item.cooldown_ms {
                props.push(format!("cooldown-ms={cd}"));
            }
            if let Some(ref title) = item.hotkey_overlay_title {
                props.push(format!("hotkey-overlay-title=\"{}\"", escape_kdl(title)));
            }
            let prop_str = if props.is_empty() {
                String::new()
            } else {
                format!(" {}", props.join(" "))
            };
            let args_str = if item.args.is_empty() {
                String::new()
            } else {
                let formatted: Vec<String> = item
                    .args
                    .iter()
                    .map(|a| {
                        if a.parse::<i64>().is_ok() {
                            a.clone()
                        } else {
                            format!("\"{}\"", escape_kdl(a))
                        }
                    })
                    .collect();
                format!(" {}", formatted.join(" "))
            };
            writeln!(
                out,
                "    {}{} {{ {}{}; }}",
                item.hotkey, prop_str, item.action, args_str
            )
            .ok();
        }
        writeln!(out).ok();
    }

    writeln!(out, "}}").ok();
    out
}

/// Renders `KEYBIND-GUIDE.md` with ELI5/ELI8 explanations for every bind.
pub fn render_comment_result_md(entries: &[KeybindEntry]) -> String {
    let mut out = String::new();
    writeln!(out, "# KEYBIND-GUIDE.md — Niri Keybind Guide\n").ok();
    writeln!(
        out,
        "Plain-English summary of your reorganized Niri keybinds (`WIP-KB.kdl`).\n"
    )
    .ok();

    for cat in BindCategory::ALL {
        let group: Vec<&KeybindEntry> = entries.iter().filter(|e| e.category == cat).collect();
        if group.is_empty() {
            continue;
        }
        writeln!(out, "## {}", cat.title()).ok();
        writeln!(out, "{}\n", cat.eli5_summary()).ok();
        for item in group {
            let mut flags = Vec::new();
            if item.repeat_false {
                flags.push("no-repeat");
            }
            if item.allow_inhibiting_false {
                flags.push("works-in-VM");
            }
            let flag_note = if flags.is_empty() {
                String::new()
            } else {
                format!(" _[{}]_ ", flags.join(", "))
            };
            let device_note = item
                .device_tag
                .as_deref()
                .map(|d| format!(" [{d}]"))
                .unwrap_or_default();
            let src_name = item
                .source_file
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("config.kdl");
            writeln!(
                out,
                "- **`{}`**{}{}→ {} _(from `{}`)_",
                item.hotkey,
                device_note,
                flag_note,
                item.eli5_comment(),
                src_name
            )
            .ok();
        }
        writeln!(out).ok();
    }
    out
}

/// Writes `WIP-KB.kdl` and `KEYBIND-GUIDE.md` into `target_dir`.
pub fn write_wip_outputs(target_dir: &Path, entries: &[KeybindEntry]) -> Result<(), CoreError> {
    fs::write(target_dir.join("WIP-KB.kdl"), render_keybinds_kdl(entries))?;
    fs::write(
        target_dir.join("KEYBIND-GUIDE.md"),
        render_comment_result_md(entries),
    )?;
    Ok(())
}

fn escape_kdl(s: &str) -> String {
    s.replace('\0', "")
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}
