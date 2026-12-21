use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::core::discovery::{copy_dir_skipping_backup, is_backup_dir_name};
use crate::core::{parse_kdl_compat, CoreError};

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

/// Stages the user's niri config into `/tmp/nirikeyboardtool-<pid>/` as `niri-copy.kdl`
/// so all edits and `niri validate` checks happen safely off-site.
pub fn stage_workspace(config_dir: &Path) -> Result<StagedWorkspace, CoreError> {
    let staging_dir = std::env::temp_dir().join(format!("nirikeyboardtool-{}", std::process::id()));
    if staging_dir.exists() {
        fs::remove_dir_all(&staging_dir)?;
    }
    copy_dir_skipping_backup(config_dir, &staging_dir)?;

    let config_kdl = staging_dir.join("config.kdl");
    let niri_copy_kdl = staging_dir.join("niri-copy.kdl");
    if config_kdl.exists() {
        if let Err(e) = fs::copy(&config_kdl, &niri_copy_kdl) {
            let _ = fs::remove_dir_all(&staging_dir);
            return Err(e.into());
        }
    }

    let files = match discover_includes(&niri_copy_kdl, &staging_dir) {
        Ok(f) => f,
        Err(e) => {
            let _ = fs::remove_dir_all(&staging_dir);
            return Err(e);
        }
    };
    Ok(StagedWorkspace {
        staging_dir,
        niri_copy_kdl,
        files,
    })
}

/// Recursively resolves `include` directives starting from `root_kdl`,
/// ordering by root-dir first then user-created subdirectories, alphabetically within each.
pub fn discover_includes(
    root_kdl: &Path,
    config_root: &Path,
) -> Result<Vec<DiscoveredFile>, CoreError> {
    let mut visited = HashSet::new();
    let mut discovered = Vec::new();
    walk_kdl(root_kdl, config_root, &mut visited, &mut discovered, 0)?;

    discovered.sort_by(|a, b| {
        a.is_custom_subdir
            .cmp(&b.is_custom_subdir)
            .then_with(|| a.path.parent().cmp(&b.path.parent()))
            .then_with(|| a.path.file_name().cmp(&b.path.file_name()))
    });

    Ok(discovered)
}

const MAX_INCLUDE_DEPTH: usize = 32;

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
    if !visited.insert(canonical.clone()) {
        return Ok(());
    }
    if canonical
        .components()
        .any(|c| is_backup_dir_name(c.as_os_str()))
    {
        return Ok(());
    }

    let content = fs::read_to_string(file_path)?;
    let doc = parse_kdl_compat(file_path, &content)?;

    let has_binds = doc.nodes().iter().any(|n| n.name().value() == "binds");
    let rel_parent = file_path
        .parent()
        .and_then(|p| p.strip_prefix(config_root).ok())
        .unwrap_or_else(|| Path::new(""));
    let is_custom_subdir = !rel_parent.as_os_str().is_empty();
    let device_tag = detect_device_tag(file_path);

    out.push(DiscoveredFile {
        path: file_path.to_path_buf(),
        is_custom_subdir,
        has_binds,
        device_tag,
    });

    let base_dir = file_path.parent().unwrap_or(config_root);
    for node in doc.nodes() {
        if node.name().value() == "include" {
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
    if p.is_absolute() {
        p
    } else {
        base_dir.join(p)
    }
}

pub fn detect_device_tag(path: &Path) -> Option<String> {
    let stem = path.file_stem()?.to_string_lossy().to_lowercase();
    for tag in ["laptop", "desktop", "pc1", "pc2", "workstation"] {
        if stem.contains(tag) {
            return Some(format!(
                "{}{}",
                tag[..1].to_uppercase(),
                &tag[1..]
            ));
        }
    }
    None
}
