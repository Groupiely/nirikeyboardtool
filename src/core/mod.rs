pub mod discovery;
pub mod ext_port;
pub mod include_graph;
pub mod layouts;
pub mod organizer;
pub mod validator;

use thiserror::Error;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("could not locate niri config directory ($XDG_CONFIG_HOME/niri or ~/.config/niri)")]
    ConfigDirNotFound,

    #[error("missing config.kdl at {0}")]
    MissingConfigKdl(String),

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("KDL parse error in {file}: {message}")]
    KdlParse { file: String, message: String },

    #[error("niri validate failed:\n{0}")]
    ValidationFailed(String),
}

/// Parses both KDL v2 (Niri 25.x+) and KDL v1 (legacy Niri `true`/`false`/`null`) documents.
pub fn parse_kdl_compat(file: &std::path::Path, content: &str) -> Result<kdl::KdlDocument, CoreError> {
    if let Ok(doc) = content.parse::<kdl::KdlDocument>() {
        return Ok(doc);
    }
    kdl::KdlDocument::parse_v1(content).map_err(|e| CoreError::KdlParse {
        file: file.display().to_string(),
        message: e.to_string(),
    })
}
