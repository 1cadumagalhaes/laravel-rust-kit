//! The TypeScript contract of the kit shell: navigation, authentication, and shared props.

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// One navigation entry contributed by an installed module.
///
/// `required_permission` filters the entry per actor, and `order` (ascending, ties
/// broken by `id`) decides its position in the rendered navigation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "NavItem.ts")]
pub struct NavItem {
    /// Stable identifier, unique across every installed module.
    pub id: String,
    /// The module that contributed this entry.
    pub module_id: String,
    /// Human-readable label.
    pub label: String,
    /// Where the entry links to.
    pub href: String,
    /// Icon name understood by the frontend shell.
    pub icon: String,
    /// Permission an actor needs to see the entry, or `None` when it is public.
    pub required_permission: Option<String>,
    /// Ascending sort weight.
    pub order: i32,
}

impl NavItem {
    /// Build a navigation entry.
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        module_id: impl Into<String>,
        label: impl Into<String>,
        href: impl Into<String>,
        icon: impl Into<String>,
        required_permission: Option<String>,
        order: i32,
    ) -> Self {
        Self {
            id: id.into(),
            module_id: module_id.into(),
            label: label.into(),
            href: href.into(),
            icon: icon.into(),
            required_permission,
            order,
        }
    }
}

/// The signed-in actor as the frontend receives it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "AuthUserProps.ts")]
pub struct AuthUserProps {
    /// Actor identifier.
    pub id: String,
    /// Display name.
    pub name: String,
    /// E-mail address, empty when the actor has none.
    pub email: String,
    /// Permissions the actor holds, as flat keys such as `notes.view`.
    pub permissions: Vec<String>,
}

/// Props shared with every Inertia page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "SharedProps.ts")]
pub struct SharedProps {
    /// The application's name.
    pub app_name: String,
    /// The signed-in actor, or `None` for an anonymous request.
    pub auth: Option<AuthUserProps>,
    /// Navigation entries visible to the actor, already filtered and sorted.
    pub navigation: Vec<NavItem>,
    /// Identifiers of the installed modules, in registration order.
    pub installed_modules: Vec<String>,
}
