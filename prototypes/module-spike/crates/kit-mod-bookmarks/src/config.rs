//! The bookmarks module's configuration section.

/// Configuration of the bookmarks module, set as a default by `BookmarksServiceProvider::config`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BookmarksConfig {
    /// Route prefix the module mounts `GET` and `POST` under.
    pub route_prefix: String,
}

impl Default for BookmarksConfig {
    fn default() -> Self {
        Self {
            route_prefix: "/bookmarks".into(),
        }
    }
}
