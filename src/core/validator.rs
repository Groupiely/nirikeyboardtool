use std::path::Path;
use std::process::Command;

use crate::core::CoreError;

/// Runs `niri validate -c <config_path>` as a mandatory failsafe gate.
pub fn validate_config(config_path: &Path) -> Result<(), CoreError> {
    let output = Command::new("niri")
        .arg("validate")
        .arg("-c")
        .arg(config_path)
        .output()?;

    if output.status.success() {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&output.stderr).to_string();
        let stdout = String::from_utf8_lossy(&output.stdout).to_string();
        Err(CoreError::ValidationFailed(format!("{stdout}{stderr}")))
    }
}
