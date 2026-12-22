use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use crate::core::include_graph::{stage_workspace, DiscoveredFile};
use crate::core::{parse_kdl_compat, read_regular_capped, validate_config, CoreError};

const MAX_KDL_BYTES: u64 = 2 * 1024 * 1024;
pub const NKB_REL_PATH: &str = "nkb/nirikbconfig.kdl";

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
    pub action_props: Vec<(String, String)>,
    pub category: BindCategory,
    pub repeat_false: bool,
    pub allow_inhibiting_false: bool,
    pub allow_when_locked: bool,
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
    ["wheelscroll", "touchpadscroll", "alt+tab", "alt+shift+tab"].iter().any(|k| hk.contains(k))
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
        let doc = parse_kdl_compat(&file.path, &read_regular_capped(&file.path, MAX_KDL_BYTES)?)?;
        for node in doc.nodes().iter().filter(|n| n.name().value() == "binds") {
            let Some(children) = node.children() else { continue };
            for bind_node in children.nodes() {
                let hotkey = sanitize_ident(bind_node.name().value());
                if hotkey.is_empty() { continue; }
                let (mut repeat_false, mut allow_inhibiting_false, mut allow_when_locked, mut cooldown_ms, mut title) = (false, false, false, None, None);
                for prop in bind_node.entries() {
                    match prop.name().map(|n| n.value()) {
                        Some("repeat") if prop.value().as_bool() == Some(false) => repeat_false = true,
                        Some("allow-inhibiting") if prop.value().as_bool() == Some(false) => allow_inhibiting_false = true,
                        Some("allow-when-locked") if prop.value().as_bool() == Some(true) => allow_when_locked = true,
                        Some("cooldown-ms") => cooldown_ms = prop.value().as_integer(),
                        Some("hotkey-overlay-title") => title = prop.value().as_string().map(ToString::to_string),
                        _ => {}
                    }
                }
                let Some(action_node) = bind_node.children().and_then(|c| c.nodes().first()) else { continue };
                let action = sanitize_ident(action_node.name().value());
                if action.is_empty() { continue; }
                let args: Vec<String> = action_node.entries().iter().filter(|e| e.name().is_none())
                    .filter_map(|e| e.value().as_string().map(ToString::to_string).or_else(|| e.value().as_integer().map(|i| i.to_string())))
                    .collect();
                let action_props: Vec<(String, String)> = action_node.entries().iter().filter_map(|e| {
                    let k = sanitize_ident(e.name()?.value());
                    let v = format_kdl_val(e.value())?;
                    (!k.is_empty()).then_some((k, v))
                }).collect();
                repeat_false |= should_default_repeat_false(&hotkey, &action);
                allow_inhibiting_false |= should_default_allow_inhibiting_false(&action, &args);
                entries.push(KeybindEntry {
                    hotkey, category: categorize_action(&action), action, args, action_props,
                    repeat_false, allow_inhibiting_false, allow_when_locked, cooldown_ms,
                    hotkey_overlay_title: title, source_file: file.path.clone(), device_tag: file.device_tag.clone(),
                });
            }
        }
    }
    Ok(entries)
}

pub fn render_keybinds_kdl(entries: &[KeybindEntry]) -> String {
    let mut last_idx_for_hotkey: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
    for (i, item) in entries.iter().enumerate() {
        last_idx_for_hotkey.insert(sanitize_ident(&item.hotkey).to_lowercase(), i);
    }

    let mut out = String::from("// Generated by Niri Keybind Tool — safe, categorized Niri keybinds.\n// Full plain-English explanations are stored in KEYBIND-GUIDE.md.\n\nbinds {\n");
    for cat in BindCategory::ALL {
        let group: Vec<_> = entries.iter().enumerate().filter(|(_, e)| e.category == cat).collect();
        if group.is_empty() { continue; }
        let _ = writeln!(out, "    // === {} ===", cat.title());
        for (idx, item) in group {
            let mut props = Vec::new();
            if item.repeat_false { props.push("repeat=false".into()); }
            if item.allow_inhibiting_false { props.push("allow-inhibiting=false".into()); }
            if item.allow_when_locked { props.push("allow-when-locked=true".into()); }
            if let Some(cd) = item.cooldown_ms { props.push(format!("cooldown-ms={cd}")); }
            if let Some(ref t) = item.hotkey_overlay_title { props.push(format!("hotkey-overlay-title=\"{}\"", escape_kdl(t))); }
            let prop_str = if props.is_empty() { String::new() } else { format!(" {}", props.join(" ")) };

            let force_quote = matches!(item.action.as_str(), "spawn" | "spawn-sh");
            let mut action_parts: Vec<String> = item.args.iter().map(|a| {
                if !force_quote && a.parse::<i64>().is_ok() { a.clone() } else { format!("\"{}\"", escape_kdl(a)) }
            }).collect();
            for (k, v) in &item.action_props {
                action_parts.push(format!("{k}={v}"));
            }
            let args_str = if action_parts.is_empty() { String::new() } else { format!(" {}", action_parts.join(" ")) };
            let hk = sanitize_ident(&item.hotkey);
            let is_overridden = last_idx_for_hotkey.get(&hk.to_lowercase()).copied() != Some(idx);
            let prefix = if is_overridden { "// [DUPLICATE OVERRIDDEN] " } else { "" };
            let added_tag = if item.source_file == Path::new("WIP-KB.kdl") { " [nkt-added]" } else { "" };
            let _ = writeln!(out, "    // {}{}", item.eli5_comment(), added_tag);
            let _ = writeln!(out, "    {prefix}{hk}{prop_str} {{ {}{args_str}; }}", sanitize_ident(&item.action));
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

pub fn unified_diff_lines(before: &str, after: &str) -> String {
    use std::collections::HashMap;
    let mut counts: HashMap<&str, isize> = HashMap::new();
    for line in before.lines().filter(|l| !l.trim().is_empty()) {
        *counts.entry(line).or_default() -= 1;
    }
    for line in after.lines().filter(|l| !l.trim().is_empty()) {
        *counts.entry(line).or_default() += 1;
    }
    let mut out = String::new();
    for line in before.lines() {
        if let Some(c) = counts.get_mut(line) {
            if *c < 0 {
                let _ = writeln!(out, "- {line} // [nkt-change]");
                *c += 1;
            }
        }
    }
    for line in after.lines() {
        if let Some(c) = counts.get_mut(line) {
            if *c > 0 {
                let _ = writeln!(out, "+ {line} // [nkt-change]");
                *c -= 1;
            }
        }
    }
    if out.is_empty() {
        out.push_str("(no keybind changes vs original)\n");
    }
    out
}

pub fn write_wip_outputs(target_dir: &Path, entries: &[KeybindEntry]) -> Result<(), CoreError> {
    fs::write(target_dir.join("WIP-KB.kdl"), render_keybinds_kdl(entries))?;
    fs::write(target_dir.join("KEYBIND-GUIDE.md"), render_comment_result_md(entries))?;
    Ok(())
}

/// Consolidates general keybinds into `config_dir/nkb/nirikbconfig.kdl` and keeps per-device
/// binds separate under `config_dir/nkb/<device>.kdl` (each with helpful comments and `[nkt-added]`
/// tags). Comments out old `binds { ... }` blocks elsewhere (`// [nkt-moved-to-nkb]`), adds
/// removable `include` lines to `config.kdl`, and validates in a private stage before writing.
/// Returns `(total_binds, added_count)`.
pub fn apply_niri_changes(config_dir: &Path, entries: &[KeybindEntry]) -> Result<(usize, usize), CoreError> {
    use std::collections::BTreeMap;
    let staged = stage_workspace(config_dir)?;
    let added_count = entries.iter().filter(|e| e.source_file == Path::new("WIP-KB.kdl")).count();

    // Partition general binds vs per-device binds
    let mut general: Vec<KeybindEntry> = Vec::new();
    let mut by_device: BTreeMap<String, Vec<KeybindEntry>> = BTreeMap::new();
    for e in entries {
        if let Some(ref tag) = e.device_tag {
            let slug: String = tag.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
            if !slug.is_empty() {
                by_device.entry(slug).or_default().push(e.clone());
                continue;
            }
        }
        general.push(e.clone());
    }

    let mut outputs: Vec<(String, String)> = Vec::new();
    if !general.is_empty() {
        outputs.push((NKB_REL_PATH.to_string(), render_keybinds_kdl(&general)));
    }
    for (slug, dev_entries) in &by_device {
        outputs.push((format!("nkb/{slug}.kdl"), render_keybinds_kdl(dev_entries)));
    }

    for (rel, rendered) in &outputs {
        let p = staged.staging_dir.join(rel);
        if let Some(parent) = p.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(&p, rendered)?;
    }

    // Comment out old binds {} blocks in all other discovered files (reversibly)
    let mut commented_files: Vec<(PathBuf, String)> = Vec::new();
    for f in &staged.files {
        if !f.has_binds {
            continue;
        }
        let Ok(rel) = f.path.strip_prefix(&staged.staging_dir) else { continue };
        let rel = if rel == Path::new("niri-copy.kdl") {
            PathBuf::from("config.kdl")
        } else {
            rel.to_path_buf()
        };
        if rel.starts_with("nkb") {
            continue;
        }
        let staged_file = staged.staging_dir.join(&rel);
        let raw = read_regular_capped(&staged_file, MAX_KDL_BYTES)?;
        let (updated, changed) = comment_out_binds_blocks(&raw);
        if changed {
            fs::write(&staged_file, &updated)?;
            commented_files.push((rel, updated));
        }
    }

    let main_staged = staged.staging_dir.join("config.kdl");
    let mut main_text = read_regular_capped(&main_staged, MAX_KDL_BYTES)?;
    let mut includes_to_add: Vec<String> = Vec::new();
    for (rel, _) in &outputs {
        if !main_text.contains(rel.as_str()) {
            let line = format!("include \"./{rel}\" // [nkt-change]");
            includes_to_add.push(line);
        }
    }
    if !includes_to_add.is_empty() {
        main_text = format!("{}\n\n{}\n", main_text.trim_end(), includes_to_add.join("\n"));
        fs::write(&main_staged, &main_text)?;
    }

    // Mandatory failsafe validation before touching ~/.config/niri/
    validate_config(&main_staged)?;

    for (rel, rendered) in outputs {
        let dst = config_dir.join(rel);
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(dst, rendered)?;
    }
    for (rel, content) in commented_files {
        fs::write(config_dir.join(rel), content)?;
    }
    if !includes_to_add.is_empty() {
        let main_dst = config_dir.join("config.kdl");
        let dst_text = read_regular_capped(&main_dst, MAX_KDL_BYTES)?;
        fs::write(main_dst, format!("{}\n\n{}\n", dst_text.trim_end(), includes_to_add.join("\n")))?;
    }

    Ok((entries.len(), added_count))
}

fn comment_out_binds_blocks(input: &str) -> (String, bool) {
    let mut out = String::with_capacity(input.len() + 64);
    let mut in_binds = false;
    let mut depth: i32 = 0;
    let mut changed = false;

    for line in input.lines() {
        let trimmed = line.trim_start();
        if !in_binds {
            if !trimmed.starts_with("//")
                && (trimmed.starts_with("binds ") || trimmed.starts_with("binds{") || trimmed == "binds")
            {
                in_binds = true;
                changed = true;
                depth = brace_delta(trimmed);
                let _ = writeln!(out, "// [nkt-moved-to-nkb] {line}");
                if depth <= 0 && trimmed.contains('{') {
                    in_binds = false;
                    depth = 0;
                }
                continue;
            }
            let _ = writeln!(out, "{line}");
        } else {
            depth += brace_delta(trimmed);
            let _ = writeln!(out, "// [nkt-moved-to-nkb] {line}");
            if depth <= 0 {
                in_binds = false;
                depth = 0;
            }
        }
    }
    (out, changed)
}

fn brace_delta(line: &str) -> i32 {
    let mut delta = 0;
    let mut in_str = false;
    let mut escape = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        if escape {
            escape = false;
            continue;
        }
        if in_str {
            if c == '\\' { escape = true; }
            else if c == '"' { in_str = false; }
            continue;
        }
        if c == '/' && chars.peek() == Some(&'/') {
            break;
        }
        match c {
            '"' => in_str = true,
            '{' => delta += 1,
            '}' => delta -= 1,
            _ => {}
        }
    }
    delta
}

fn format_kdl_val(v: &kdl::KdlValue) -> Option<String> {
    if let Some(b) = v.as_bool() { Some(b.to_string()) }
    else if let Some(i) = v.as_integer() { Some(i.to_string()) }
    else { v.as_string().map(|s| format!("\"{}\"", escape_kdl(s))) }
}

fn sanitize_ident(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '_' | '.'))
        .collect()
}

fn escape_kdl(s: &str) -> String {
    s.replace('\0', "").replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n").replace('\r', "\\r")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::create_private_run_dir;

    #[test]
    fn preserves_props_quotes_spawn_numbers_and_sanitizes_idents() {
        let dir = create_private_run_dir("org-test").unwrap();
        let kdl = dir.join("config.kdl");
        fs::write(
            &kdl,
            "binds {\n  Mod+Return { spawn \"notify-send\" \"123\"; }\n  Mod+1 { focus-workspace 1; }\n  Mod+L allow-when-locked=true { spawn \"swaylock\"; }\n  Mod+Q { quit skip-confirmation=true; }\n}\n",
        )
        .unwrap();
        let files = vec![DiscoveredFile { path: kdl, is_custom_subdir: false, has_binds: true, device_tag: None }];
        let entries = extract_keybinds(&files).unwrap();
        let rendered = render_keybinds_kdl(&entries);
        assert!(rendered.contains("spawn \"notify-send\" \"123\""));
        assert!(rendered.contains("focus-workspace 1;"));
        assert!(rendered.contains("allow-when-locked=true"));
        assert!(rendered.contains("quit skip-confirmation=true;"));
        assert_eq!(sanitize_ident("Mod+Q { evil; }"), "Mod+Qevil");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn comments_out_earlier_duplicate_hotkeys() {
        let mk = |action: &str| KeybindEntry {
            hotkey: "Mod+C".into(),
            action: action.into(),
            args: Vec::new(),
            action_props: Vec::new(),
            category: BindCategory::Window,
            repeat_false: false,
            allow_inhibiting_false: false,
            allow_when_locked: false,
            cooldown_ms: None,
            hotkey_overlay_title: None,
            source_file: PathBuf::from("config.kdl"),
            device_tag: None,
        };
        let rendered = render_keybinds_kdl(&[mk("center-column"), mk("close-window")]);
        assert!(rendered.contains("// [DUPLICATE OVERRIDDEN] Mod+C { center-column; }"));
        assert!(rendered.contains("    Mod+C { close-window; }"));
    }

    #[test]
    fn computes_plus_minus_diff_lines() {
        let diff = unified_diff_lines("a\nb\n", "a\nc\n");
        assert!(diff.contains("- b"));
        assert!(diff.contains("+ c"));
        assert!(!diff.contains("- a"));
        assert!(!diff.contains("+ a"));
    }

    #[test]
    fn applies_only_new_binds_to_nkb_and_edits_existing_in_place() {
        let dir = crate::core::create_private_run_dir("apply-test").unwrap();
        fs::write(
            dir.join("config.kdl"),
            "binds {\n    Mod+T { close-window; }\n}\n",
        )
        .unwrap();
        let staged = stage_workspace(&dir).unwrap();
        let mut entries = extract_keybinds(&staged.files).unwrap();
        entries[0].hotkey = "Mod+Q".into();
        entries.push(KeybindEntry {
            hotkey: "Mod+B".into(),
            action: "toggle-overview".into(),
            args: Vec::new(),
            action_props: Vec::new(),
            category: BindCategory::Desktop,
            repeat_false: true,
            allow_inhibiting_false: false,
            allow_when_locked: false,
            cooldown_ms: None,
            hotkey_overlay_title: None,
            source_file: PathBuf::from("WIP-KB.kdl"),
            device_tag: None,
        });
        let (total, added) = apply_niri_changes(&dir, &entries).unwrap();
        assert_eq!((total, added), (2, 1));
        let main = fs::read_to_string(dir.join("config.kdl")).unwrap();
        assert!(main.contains("// [nkt-moved-to-nkb] binds {"));
        assert!(main.contains("include \"./nkb/nirikbconfig.kdl\" // [nkt-change]"));
        let nkb = fs::read_to_string(dir.join(NKB_REL_PATH)).unwrap();
        assert!(nkb.contains("Mod+Q { close-window; }"));
        assert!(nkb.contains("[nkt-added]"));
        assert!(nkb.contains("Mod+B repeat=false { toggle-overview; }"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn keeps_per_device_binds_in_separate_nkb_files() {
        let dir = crate::core::create_private_run_dir("apply-dev-test").unwrap();
        fs::create_dir_all(dir.join("custom")).unwrap();
        fs::write(dir.join("config.kdl"), "include \"custom/laptop.kdl\"\nbinds {\n    Mod+T { close-window; }\n}\n").unwrap();
        fs::write(dir.join("custom/laptop.kdl"), "binds {\n    Mod+O { toggle-overview; }\n}\n").unwrap();
        let staged = stage_workspace(&dir).unwrap();
        let entries = extract_keybinds(&staged.files).unwrap();
        let (total, added) = apply_niri_changes(&dir, &entries).unwrap();
        assert_eq!((total, added), (2, 0));
        let main = fs::read_to_string(dir.join("config.kdl")).unwrap();
        assert!(main.contains("include \"./nkb/nirikbconfig.kdl\" // [nkt-change]"));
        assert!(main.contains("include \"./nkb/laptop.kdl\" // [nkt-change]"));
        let gen_kdl = fs::read_to_string(dir.join(NKB_REL_PATH)).unwrap();
        assert!(gen_kdl.contains("close-window"));
        assert!(!gen_kdl.contains("toggle-overview"));
        let dev_kdl = fs::read_to_string(dir.join("nkb/laptop.kdl")).unwrap();
        assert!(dev_kdl.contains("toggle-overview"));
        assert!(!dev_kdl.contains("close-window"));
        let _ = fs::remove_dir_all(&dir);
    }
}
