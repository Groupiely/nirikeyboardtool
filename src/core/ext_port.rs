use crate::core::organizer::KeybindEntry;

/// Open extension port for future companion tools / IPC callers.
#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum ToolEvent<'a> {
    BindsLoaded(&'a [KeybindEntry]),
    BindUpdated(&'a KeybindEntry),
    ConfigValidated,
}

pub trait ExternalToolPort {
    fn on_event(&self, event: ToolEvent<'_>);
}

#[derive(Debug, Default)]
pub struct NoopExternalPort;

impl ExternalToolPort for NoopExternalPort {
    fn on_event(&self, _event: ToolEvent<'_>) {}
}
