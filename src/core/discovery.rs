use std::fs;
use std::path::{Path, PathBuf};

use chrono::Local;

use crate::core::CoreError;

pub const BACKUP_DIR_NAME: &str = "niri-backup";
const LEGACY_BACKUP_DIR_NAME: &str = "tool-backup";
const MAX_DIR_DEPTH: usize = 32;

#[derive(Debug, Clone)]
pub struct NiriPaths {
    pub config_dir: PathBuf,
    pub main_config: PathBuf,
}

impl NiriPaths {
    pub fn discover() -> Result<Self, CoreError> {
        let base = dirs::config_dir()
            .or_else(|| dirs::home_dir().map(|h| h.join(".config")))
            .ok_or(CoreError::ConfigDirNotFound)?;
        Self::from_dir(base.join("niri"))
    }

    pub fn from_dir(config_dir: PathBuf) -> Result<Self, CoreError> {
        let main_config = config_dir.join("config.kdl");
        if !main_config.exists() {
            return Err(CoreError::MissingConfigKdl(main_config.display().to_string()));
        }
        Ok(Self { config_dir, main_config })
    }
}

pub fn create_backup(config_dir: &Path) -> Result<(PathBuf, usize), CoreError> {
    let stamp = Local::now().format("%Y%m%d-%H%M%S").to_string();
    let backup_root = config_dir.join(BACKUP_DIR_NAME).join(stamp);
    let count = create_backup_to(config_dir, &backup_root)?;
    Ok((backup_root, count))
}

/// Keeps a single baseline backup under `~/.config/nirikeyboardtool/niri-backup/baseline`.
/// Returns `(backup_dir, verified_count, newly_created)`. Never re-copies once baseline exists.
pub fn ensure_baseline_backup(config_dir: &Path) -> Result<(PathBuf, usize, bool), CoreError> {
    let base = dirs::config_dir()
        .map(|d| d.join("nirikeyboardtool").join(BACKUP_DIR_NAME))
        .unwrap_or_else(|| config_dir.join(BACKUP_DIR_NAME));
    let baseline = base.join("baseline");
    if baseline.exists() {
        return Ok((baseline, 0, false));
    }
    let count = create_backup_to(config_dir, &baseline)?;
    Ok((baseline, count, true))
}

/// Copies `config_dir` into `backup_root` (rejecting recursive self-nesting) and byte-diffs every file.
pub fn create_backup_to(config_dir: &Path, backup_root: &Path) -> Result<usize, CoreError> {
    let src_canon = fs::canonicalize(config_dir)?;
    // Allow standard `config_dir/niri-backup/<stamp>`, reject arbitrary nesting inside `config_dir`.
    let allowed_default = backup_root.starts_with(config_dir.join(BACKUP_DIR_NAME))
        || backup_root.starts_with(src_canon.join(BACKUP_DIR_NAME));
    if !allowed_default {
        if let Ok(dst_canon) = fs::canonicalize(backup_root) {
            if dst_canon == src_canon || dst_canon.starts_with(&src_canon) {
                return Err(CoreError::UnsafePath(
                    "custom backup folder cannot be inside the Niri config directory".into(),
                ));
            }
        } else if backup_root == config_dir || backup_root.starts_with(config_dir) {
            return Err(CoreError::UnsafePath(
                "custom backup folder cannot be inside the Niri config directory".into(),
            ));
        }
    }

    fs::create_dir_all(backup_root)?;
    let dst_canon = fs::canonicalize(backup_root)?;
    copy_dir_skipping_backup(&src_canon, &dst_canon)?;
    verify_backup_diff(&src_canon, &dst_canon)
}

pub fn is_backup_dir_name(name: &std::ffi::OsStr) -> bool {
    name == BACKUP_DIR_NAME || name == LEGACY_BACKUP_DIR_NAME
}

pub fn copy_dir_skipping_backup(src: &Path, dst: &Path) -> Result<(), CoreError> {
    walk_non_backup(src, dst, dst, 0, &mut |s, d| {
        fs::copy(s, d)?;
        Ok(())
    })
    .map(|_| ())
}

pub fn verify_backup_diff(src: &Path, dst: &Path) -> Result<usize, CoreError> {
    walk_non_backup(src, dst, dst, 0, &mut |s, d| {
        if fs::read(s)? != fs::read(d)? {
            return Err(CoreError::Io(std::io::Error::other(format!(
                "backup diff mismatch for {}",
                s.display()
            ))));
        }
        Ok(())
    })
}

fn walk_non_backup(
    src: &Path,
    dst: &Path,
    skip_root: &Path,
    depth: usize,
    on_file: &mut impl FnMut(&Path, &Path) -> Result<(), CoreError>,
) -> Result<usize, CoreError> {
    if depth > MAX_DIR_DEPTH || !src.exists() {
        return Ok(0);
    }
    fs::create_dir_all(dst)?;
    let mut count = 0;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let name = entry.file_name();
        let ftype = entry.file_type()?;
        if is_backup_dir_name(&name) || ftype.is_symlink() {
            continue;
        }
        let (sp, dp) = (entry.path(), dst.join(&name));
        if sp == skip_root {
            continue;
        }
        if ftype.is_dir() {
            count += walk_non_backup(&sp, &dp, skip_root, depth + 1, on_file)?;
        } else if ftype.is_file() {
            on_file(&sp, &dp)?;
            count += 1;
        }
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::create_private_run_dir;

    #[test]
    fn rejects_custom_backup_inside_config_dir() {
        let dir = create_private_run_dir("bak-test").unwrap();
        fs::write(dir.join("config.kdl"), "binds {}\n").unwrap();
        assert!(matches!(create_backup_to(&dir, &dir.join("custom-bak")), Err(CoreError::UnsafePath(_))));
        assert!(matches!(create_backup_to(&dir, &dir), Err(CoreError::UnsafePath(_))));
        let (ok_bak, count) = create_backup(&dir).unwrap();
        assert_eq!(count, 1);
        assert!(ok_bak.join("config.kdl").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
