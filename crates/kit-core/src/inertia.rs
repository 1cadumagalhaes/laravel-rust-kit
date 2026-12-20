//! Inertia page rendering and the shell's shared TypeScript DTOs.
//!
//! Every shell DTO is camelCase in JSON and exports to a deterministic `.ts`
//! file through [`crate::exports::export_core_types`].

use laravel::inertia::Page;
use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::i18n::IsoDateTime;
use crate::tenancy::{AccountId, AccountKind, AccountMode, AccountRole, UserId};

/// A Rust props type that renders one Inertia page.
///
/// Implementing this next to the props struct keeps the component name in one
/// place, so a module cannot render `Notes/Index` from a type belonging to
/// another page.
pub trait InertiaPage {
    /// The Inertia component this type renders, such as `Notes/Index`.
    const COMPONENT: &'static str;
}

/// Render the page of `P`.
pub fn render_page<P: InertiaPage + Serialize>(props: P) -> Page {
    laravel::inertia::render(P::COMPONENT, props)
}

/// The signed-in actor as the frontend receives it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "AuthUserDto.ts")]
pub struct AuthUserDto {
    /// User identifier.
    pub id: UserId,
    /// Display name.
    pub name: String,
    /// E-mail address.
    pub email: String,
    /// When the e-mail address was verified.
    pub email_verified_at: Option<IsoDateTime>,
    /// Whether the actor is a platform administrator.
    pub is_platform_admin: bool,
    /// Flat permission keys held by the actor.
    pub permissions: Vec<String>,
}

/// An account the actor belongs to, with the actor's role in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "ActiveAccountDto.ts")]
pub struct ActiveAccountDto {
    /// Account identifier.
    pub id: AccountId,
    /// Personal or organization account.
    pub kind: AccountKind,
    /// Display name.
    pub name: String,
    /// URL slug.
    pub slug: String,
    /// The actor's role in this account.
    pub role: AccountRole,
}

/// One navigation entry contributed by an installed module.
///
/// `required_permission` filters the entry per actor, and `order` (ascending,
/// ties broken by `id`) decides its position in the rendered navigation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "NavItemDto.ts")]
pub struct NavItemDto {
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

impl NavItemDto {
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

/// Severity of a one-request flash message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export_to = "FlashLevel.ts")]
pub enum FlashLevel {
    /// Neutral information.
    Info,
    /// Operation succeeded.
    Success,
    /// Operation succeeded with a warning.
    Warning,
    /// Operation failed.
    Error,
}

/// A one-request flash message shown by the shell.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "FlashMessageDto.ts")]
pub struct FlashMessageDto {
    /// Message severity.
    pub level: FlashLevel,
    /// Message text.
    pub message: String,
}

/// The resolved locale contract shared with the frontend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "LocaleDto.ts")]
pub struct LocaleDto {
    /// Active locale.
    pub locale: String,
    /// Fallback locale.
    pub fallback_locale: String,
    /// IANA timezone identifier.
    pub timezone: String,
    /// Locales the application can serve.
    pub available_locales: Vec<String>,
}

/// Props shared with every Inertia page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "ShellProps.ts")]
pub struct ShellProps {
    /// The application's name.
    pub app_name: String,
    /// Account mode the application was generated with.
    pub account_mode: AccountMode,
    /// The signed-in actor, or `None` for an anonymous request.
    pub auth: Option<AuthUserDto>,
    /// The active account for this request.
    pub active_account: Option<ActiveAccountDto>,
    /// Every account the actor belongs to.
    pub accounts: Vec<ActiveAccountDto>,
    /// Navigation entries visible to the actor, already filtered and sorted.
    pub navigation: Vec<NavItemDto>,
    /// Platform admin navigation entries, strictly separate from `navigation`.
    #[serde(default)]
    pub admin_navigation: Vec<NavItemDto>,
    /// One-request flash message.
    pub flash: Option<FlashMessageDto>,
    /// Resolved locale and timezone.
    pub locale: LocaleDto,
    /// Identifiers of the installed modules, in registration order.
    pub installed_modules: Vec<String>,
}
