use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::core::discovery::{copy_dir_skipping_backup, is_backup_dir_name};
use crate::core::{create_private_run_dir, parse_kdl_compat, read_regular_capped, CoreError};

const MAX_INCLUDE_DEPTH: usize = 32;
const MAX_KDL_BYTES: u64 = 2 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiscoveredFile {
    pub path: PathBuf,
    pub is_custom_subdir: bool,
    pub has_binds: bool,
    pub device_tag: Option<String>,
}

#[derive(Debug, Clone)]
pub struct StagedWorkspace {
    pub staging_dir: PathBuf,
    pub niri_copy_kdl: PathBuf,
    pub files: Vec<DiscoveredFile>,
}

impl Drop for StagedWorkspace {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.staging_dir);
    }
}

/// Stages the user's Niri config into a private `0o700` runtime directory so all edits
/// and `niri validate -c` checks happen off-site with automatic Drop cleanup.
pub fn stage_workspace(config_dir: &Path) -> Result<StagedWorkspace, CoreError> {
    let staging_dir = create_private_run_dir("stage")?;
    let mut ws = StagedWorkspace {
        niri_copy_kdl: staging_dir.join("niri-copy.kdl"),
        staging_dir,
        files: Vec::new(),
    };
    copy_dir_skipping_backup(config_dir, &ws.staging_dir)?;
    let config_kdl = ws.staging_dir.join("config.kdl");
    if config_kdl.exists() {
        fs::copy(&config_kdl, &ws.niri_copy_kdl)?;
    }
    ws.files = discover_includes(&ws.niri_copy_kdl, &ws.staging_dir)?;
    Ok(ws)
}

pub fn discover_includes(root_kdl: &Path, config_root: &Path) -> Result<Vec<DiscoveredFile>, CoreError> {
    let (mut visited, mut out) = (HashSet::new(), Vec::new());
    walk_kdl(root_kdl, config_root, &mut visited, &mut out, 0)?;
    out.sort_by(|a, b| {
        a.is_custom_subdir
            .cmp(&b.is_custom_subdir)
            .then_with(|| a.path.parent().cmp(&b.path.parent()))
            .then_with(|| a.path.file_name().cmp(&b.path.file_name()))
    });
    Ok(out)
}

fn walk_kdl(
    file_path: &Path,
    config_root: &Path,
    visited: &mut HashSet<PathBuf>,
    out: &mut Vec<DiscoveredFile>,
    depth: usize,
) -> Result<(), CoreError> {
    if depth > MAX_INCLUDE_DEPTH {
        return Ok(());
    }
    let canonical = fs::canonicalize(file_path).unwrap_or_else(|_| file_path.to_path_buf());
    if !visited.insert(canonical.clone()) || canonical.components().any(|c| is_backup_dir_name(c.as_os_str())) {
        return Ok(());
    }

    let content = read_regular_capped(file_path, MAX_KDL_BYTES)?;
    let doc = parse_kdl_compat(file_path, &content)?;
    let has_binds = doc.nodes().iter().any(|n| n.name().value() == "binds");
    let is_custom_subdir = file_path
        .parent()
        .and_then(|p| p.strip_prefix(config_root).ok())
        .is_some_and(|p| !p.as_os_str().is_empty());

    out.push(DiscoveredFile {
        path: file_path.to_path_buf(),
        is_custom_subdir,
        has_binds,
        device_tag: detect_device_tag(file_path),
    });

    let base_dir = file_path.parent().unwrap_or(config_root);
    for node in doc.nodes().iter().filter(|n| n.name().value() == "include") {
        let is_optional = node
            .entries()
            .iter()
            .any(|e| e.name().map(|n| n.value()) == Some("optional") && e.value().as_bool() == Some(true));
        if let Some(inc_str) = node.entries().iter().find(|e| e.name().is_none()).and_then(|e| e.value().as_string()) {
            let target = resolve_include_path(base_dir, inc_str);
            if target.exists() {
                walk_kdl(&target, config_root, visited, out, depth + 1)?;
            } else if !is_optional {
                return Err(CoreError::MissingConfigKdl(target.display().to_string()));
            }
        }
    }
    Ok(())
}

fn resolve_include_path(base_dir: &Path, raw: &str) -> PathBuf {
    if let Some(stripped) = raw.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(stripped);
        }
    }
    let p = PathBuf::from(raw);
    if p.is_absolute() { p } else { base_dir.join(p) }
}

pub fn detect_device_tag(path: &Path) -> Option<String> {
    let stem = path.file_stem()?.to_string_lossy().to_lowercase();
    ["laptop", "desktop", "pc1", "pc2", "workstation"]
        .into_iter()
        .find(|t| stem.contains(t))
        .map(|t| format!("{}{}", t[..1].to_uppercase(), &t[1..]))
}
