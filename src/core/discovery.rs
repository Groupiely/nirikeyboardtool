use std::fs;
use std::path::{Path, PathBuf};

use chrono::Local;

use crate::core::CoreError;

pub const BACKUP_DIR_NAME: &str = "niri-backup";
const LEGACY_BACKUP_DIR_NAME: &str = "tool-backup";

#[derive(Debug, Clone)]
pub struct NiriPaths {
    pub config_dir: PathBuf,
    pub main_config: PathBuf,
}

impl NiriPaths {
    /// Rootless discovery via $XDG_CONFIG_HOME/niri or $HOME/.config/niri.
    pub fn discover() -> Result<Self, CoreError> {
        let base = dirs::config_dir()
            .or_else(|| dirs::home_dir().map(|h| h.join(".config")))
            .ok_or(CoreError::ConfigDirNotFound)?;
        Self::from_dir(base.join("niri"))
    }

    pub fn from_dir(config_dir: PathBuf) -> Result<Self, CoreError> {
        let main_config = config_dir.join("config.kdl");
        if !main_config.exists() {
            return Err(CoreError::MissingConfigKdl(
                main_config.display().to_string(),
            ));
        }
        Ok(Self {
            config_dir,
            main_config,
        })
    }
}

/// Copies all files in `config_dir` (excluding backup dirs) into
/// `config_dir/niri-backup/<timestamp>/` and verifies 100% byte-for-byte match.
pub fn create_backup(config_dir: &Path) -> Result<(PathBuf, usize), CoreError> {
    let stamp = Local::now().format("%Y%m%d-%H%M%S").to_string();
    let backup_root = config_dir.join(BACKUP_DIR_NAME).join(stamp);
    let verified_count = create_backup_to(config_dir, &backup_root)?;
    Ok((backup_root, verified_count))
}

/// Copies all files in `config_dir` into `backup_root` and diffs every file for 100% safety.
pub fn create_backup_to(config_dir: &Path, backup_root: &Path) -> Result<usize, CoreError> {
    fs::create_dir_all(backup_root)?;
    copy_dir_skipping_backup(config_dir, backup_root)?;
    verify_backup_diff(config_dir, backup_root)
}

pub fn is_backup_dir_name(name: &std::ffi::OsStr) -> bool {
    name == BACKUP_DIR_NAME || name == LEGACY_BACKUP_DIR_NAME
}

pub fn copy_dir_skipping_backup(src: &Path, dst: &Path) -> Result<(), CoreError> {
    copy_dir_bounded(src, dst, 0)
}

const MAX_DIR_DEPTH: usize = 32;

fn copy_dir_bounded(src: &Path, dst: &Path, depth: usize) -> Result<(), CoreError> {
    if depth > MAX_DIR_DEPTH || !src.exists() {
        return Ok(());
    }
    fs::create_dir_all(dst)?;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let name = entry.file_name();
        if is_backup_dir_name(&name) {
            continue;
        }
        let ftype = entry.file_type()?;
        if ftype.is_symlink() {
            continue;
        }
        let src_path = entry.path();
        let dst_path = dst.join(&name);
        if ftype.is_dir() {
            copy_dir_bounded(&src_path, &dst_path, depth + 1)?;
        } else if ftype.is_file() {
            fs::copy(&src_path, &dst_path)?;
        }
    }
    Ok(())
}

/// Verifies that every non-backup regular file in `src` exists in `dst` with identical bytes.
pub fn verify_backup_diff(src: &Path, dst: &Path) -> Result<usize, CoreError> {
    verify_backup_bounded(src, dst, 0)
}

fn verify_backup_bounded(src: &Path, dst: &Path, depth: usize) -> Result<usize, CoreError> {
    if depth > MAX_DIR_DEPTH {
        return Ok(0);
    }
    let mut count = 0;
    for entry in fs::read_dir(src)? {
        let entry = entry?;
        let name = entry.file_name();
        if is_backup_dir_name(&name) {
            continue;
        }
        let ftype = entry.file_type()?;
        if ftype.is_symlink() {
            continue;
        }
        let src_path = entry.path();
        let dst_path = dst.join(&name);
        if ftype.is_dir() {
            count += verify_backup_bounded(&src_path, &dst_path, depth + 1)?;
        } else if ftype.is_file() {
            let src_bytes = fs::read(&src_path)?;
            let dst_bytes = fs::read(&dst_path)?;
            if src_bytes != dst_bytes {
                return Err(CoreError::Io(std::io::Error::other(format!(
                    "backup diff mismatch for {}",
                    src_path.display()
                ))));
            }
            count += 1;
        }
    }
    Ok(count)
}
