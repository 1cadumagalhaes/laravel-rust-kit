//! The notes module's configuration section.

/// Configuration of the notes module, set as a default by `NotesServiceProvider::config`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotesConfig {
    /// Route prefix the module mounts `GET` and `POST` under.
    pub route_prefix: String,
}

impl Default for NotesConfig {
    fn default() -> Self {
        Self {
            route_prefix: "/notes".into(),
        }
    }
}
