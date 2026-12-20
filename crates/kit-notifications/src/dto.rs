//! TypeScript-exported Inertia DTOs for `kit-notifications`.
//!
//! All structs serialize as `camelCase` JSON and export deterministic `.ts`
//! files via [`crate::exports::export_notifications_types`]. No exported field
//! uses a TypeScript `bigint`, so DTOs remain JSON-safe.

use kit_core::i18n::IsoDateTime;
use kit_core::inertia::InertiaPage;
use kit_core::tenancy::{AccountId, UserId};
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use uuid::Uuid;

/// A notification row scoped to the current tenant and user.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "NotificationDto.ts")]
pub struct NotificationDto {
    /// Notification identifier.
    #[ts(type = "string")]
    pub id: Uuid,
    /// Tenant identifier.
    pub account_id: AccountId,
    /// Recipient user identifier.
    pub user_id: UserId,
    /// Notification category.
    pub category: String,
    /// Notification kind.
    pub kind: String,
    /// Title.
    pub title: String,
    /// Body text.
    pub body: String,
    /// Optional validated action URL.
    pub action_url: Option<String>,
    /// Structured payload.
    #[ts(type = "Record<string, unknown>")]
    pub payload: serde_json::Value,
    /// Deduplication key when provided at dispatch time.
    pub dedup_key: Option<String>,
    /// Read timestamp, if read.
    pub read_at: Option<IsoDateTime>,
    /// Creation timestamp.
    pub created_at: IsoDateTime,
}

/// A notification channel preference row scoped to the current tenant and user.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "NotificationPreferenceDto.ts")]
pub struct NotificationPreferenceDto {
    /// Preference identifier.
    #[ts(type = "string")]
    pub id: Uuid,
    /// Tenant identifier.
    pub account_id: AccountId,
    /// User identifier.
    pub user_id: UserId,
    /// Notification category.
    pub category: String,
    /// Channel key (`in_app` or a registered external channel).
    pub channel: String,
    /// Whether delivery on this channel is enabled.
    pub enabled: bool,
    /// Creation timestamp.
    pub created_at: IsoDateTime,
    /// Last update timestamp.
    pub updated_at: IsoDateTime,
}

/// A configured notification category.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "NotificationCategoryDto.ts")]
pub struct NotificationCategoryDto {
    /// Category key.
    pub key: String,
    /// Display label.
    pub label: String,
    /// Optional description.
    pub description: Option<String>,
    /// Whether the in-app channel defaults to enabled for this category.
    pub default_in_app: bool,
}

/// A notification delivery channel.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "NotificationChannelDto.ts")]
pub struct NotificationChannelDto {
    /// Channel key.
    pub key: String,
    /// Display label.
    pub display_name: String,
    /// Whether the channel is enabled when no preference row exists.
    pub default_enabled: bool,
}

/// Pagination and unread metadata for notifications.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "NotificationsPageMetaDto.ts")]
pub struct NotificationsPageMetaDto {
    /// Current unread count.
    #[ts(type = "number")]
    pub unread_count: u32,
    /// Whether more rows exist after this page.
    pub has_more: bool,
    /// Opaque keyset cursor for the next page.
    pub next_cursor: Option<String>,
    /// Effective page size.
    #[ts(type = "number")]
    pub limit: u32,
}

/// Props for the `Notifications/Index` Inertia page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "NotificationsIndexPageProps.ts")]
pub struct NotificationsIndexPageProps {
    /// Notifications for this page, newest first.
    pub notifications: Vec<NotificationDto>,
    /// Pagination and unread metadata.
    pub meta: NotificationsPageMetaDto,
    /// Configured categories.
    pub categories: Vec<NotificationCategoryDto>,
    /// Available channels.
    pub channels: Vec<NotificationChannelDto>,
    /// Whether the caller may manage notifications.
    pub can_manage: bool,
}

impl InertiaPage for NotificationsIndexPageProps {
    const COMPONENT: &'static str = "Notifications/Index";
}

/// Props for the `Notifications/Preferences` Inertia page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "NotificationsPreferencesPageProps.ts")]
pub struct NotificationsPreferencesPageProps {
    /// Explicit preferences for this user.
    pub preferences: Vec<NotificationPreferenceDto>,
    /// Configured categories.
    pub categories: Vec<NotificationCategoryDto>,
    /// Available channels.
    pub channels: Vec<NotificationChannelDto>,
    /// Whether the caller may manage notifications.
    pub can_manage: bool,
}

impl InertiaPage for NotificationsPreferencesPageProps {
    const COMPONENT: &'static str = "Notifications/Preferences";
}
