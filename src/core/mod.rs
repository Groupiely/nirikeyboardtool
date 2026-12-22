pub mod discovery;
pub mod include_graph;
pub mod layouts;
pub mod organizer;

use std::fs::{self, File, OpenOptions};
use std::io::{Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

use thiserror::Error;

use crate::core::organizer::KeybindEntry;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("could not locate niri config directory ($XDG_CONFIG_HOME/niri or ~/.config/niri)")]
    ConfigDirNotFound,
    #[error("missing config.kdl at {0}")]
    MissingConfigKdl(String),
    #[error("invalid path or unsafe operation: {0}")]
    UnsafePath(String),
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("KDL parse error in {file}: {message}")]
    KdlParse { file: String, message: String },
    #[error("niri validate failed:\n{0}")]
    ValidationFailed(String),
}

/// Extension hook reserved for future companion tools / IPC callers.
#[allow(dead_code)]
pub trait ToolHook {
    fn on_binds_changed(&self, _entries: &[KeybindEntry]) {}
}

/// Reads a regular, non-symlink file up to `max_bytes` to prevent OOM or `/dev/zero` hangs.
pub fn read_regular_capped(path: &Path, max_bytes: u64) -> Result<String, CoreError> {
    let meta = fs::symlink_metadata(path)?;
    if !meta.file_type().is_file() || meta.len() > max_bytes {
        return Err(CoreError::UnsafePath(format!(
            "{} must be a regular file <= {} bytes",
            path.display(),
            max_bytes
        )));
    }
    let file = File::open(path)?;
    if !file.metadata()?.file_type().is_file() {
        return Err(CoreError::UnsafePath(format!("{} is not a regular file", path.display())));
    }
    let mut buf = Vec::new();
    file.take(max_bytes + 1).read_to_end(&mut buf)?;
    if buf.len() as u64 > max_bytes {
        return Err(CoreError::UnsafePath(format!("{} exceeds {} bytes", path.display(), max_bytes)));
    }
    String::from_utf8(buf).map_err(|e| CoreError::UnsafePath(format!("invalid UTF-8 in {}: {e}", path.display())))
}

/// Creates a private `0o700` per-operation runtime directory under `$XDG_RUNTIME_DIR`
/// (falling back to `~/.cache/nirikeyboardtool/run`) — never world-writable `/tmp`.
pub fn create_private_run_dir(prefix: &str) -> Result<PathBuf, CoreError> {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let base = dirs::runtime_dir()
        .or_else(|| dirs::cache_dir().map(|c| c.join("nirikeyboardtool")))
        .unwrap_or_else(std::env::temp_dir);
    let parent = base.join("nirikeyboardtool-run");
    fs::DirBuilder::new()
        .recursive(true)
        .mode(0o700)
        .create(&parent)?;

    let pid = std::process::id();
    for _ in 0..32 {
        let n = SEQ.fetch_add(1, Ordering::Relaxed);
        let dir = parent.join(format!("{prefix}-{pid}-{n}"));
        match fs::DirBuilder::new().mode(0o700).create(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.into()),
        }
    }
    Err(CoreError::UnsafePath("could not allocate unique private run directory".into()))
}

/// Creates a private `0o600` file exclusively (`O_CREAT | O_EXCL`) to prevent symlink races.
pub fn write_private_file(path: &Path, content: &str) -> Result<(), CoreError> {
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    f.write_all(content.as_bytes())?;
    Ok(())
}

/// Parses both KDL v2 (Niri 25.x+) and KDL v1 (legacy Niri `true`/`false`/`null`) documents.
pub fn parse_kdl_compat(file: &Path, content: &str) -> Result<kdl::KdlDocument, CoreError> {
    content
        .parse::<kdl::KdlDocument>()
        .or_else(|_| kdl::KdlDocument::parse_v1(content))
        .map_err(|e| CoreError::KdlParse {
            file: file.display().to_string(),
            message: e.to_string(),
        })
}

/// Runs `niri validate -c <config_path>` as a mandatory failsafe gate.
pub fn validate_config(config_path: &Path) -> Result<(), CoreError> {
    let out = Command::new("niri")
        .args(["validate", "-c"])
        .arg(config_path)
        .output()?;
    if out.status.success() {
        Ok(())
    } else {
        Err(CoreError::ValidationFailed(format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{symlink, PermissionsExt};

    #[test]
    fn capped_read_rejects_symlink_and_oversize_and_private_fs_modes() {
        let dir = create_private_run_dir("unit").unwrap();
        assert_eq!(fs::metadata(&dir).unwrap().permissions().mode() & 0o777, 0o700);
        let f = dir.join("secret.txt");
        write_private_file(&f, "hello").unwrap();
        assert_eq!(fs::metadata(&f).unwrap().permissions().mode() & 0o777, 0o600);
        assert!(write_private_file(&f, "overwrite").is_err());
        assert_eq!(read_regular_capped(&f, 16).unwrap(), "hello");
        assert!(read_regular_capped(&f, 4).is_err());
        let link = dir.join("sym.txt");
        symlink(&f, &link).unwrap();
        assert!(read_regular_capped(&link, 16).is_err());
        let _ = fs::remove_dir_all(&dir);
    }
}
