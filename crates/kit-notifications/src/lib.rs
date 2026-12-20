//! Notifications domain crate for `laravel-rust-kit`.
//!
//! Provides tenant-scoped in-app notifications with PostgreSQL 17 RLS,
//! deduplication, keyset pagination, per-category channel preferences,
//! optional external delivery channels, Reverb broadcasting with channel
//! authorization, privacy export/anonymize/delete hooks, and Inertia/JSON HTTP
//! routes.
#![forbid(unsafe_code)]

pub mod broadcast;
pub mod channels;
pub mod dto;
pub mod error;
pub mod exports;
pub mod hooks;
pub mod http;
pub mod provider;
pub mod service;

pub use broadcast::{
    BROADCAST_CHANNEL_PATTERN, ChannelAuthorizerService, EVENT_NOTIFICATION_CREATED,
    NOTIFICATIONS_CHANNEL_TOPIC, NotificationBroadcastPayload, NotificationChannelAuthorizer,
    authorize_notifications_channel, notifications_channel, notifications_channel_wire_name,
    publish_notification_created, register_broadcast_channels,
};
pub use channels::{
    CHANNEL_IN_APP, ExternalChannelError, ExternalNotificationChannel,
    ExternalNotificationChannelRegistry, ExternalNotificationMessage, NoopExternalChannel,
    RESERVED_AUTH_MAIL_CHANNEL, RecordingExternalChannel, is_valid_channel_key,
};
pub use dto::{
    NotificationCategoryDto, NotificationChannelDto, NotificationDto, NotificationPreferenceDto,
    NotificationsIndexPageProps, NotificationsPageMetaDto, NotificationsPreferencesPageProps,
};
pub use error::NotificationError;
pub use exports::{NOTIFICATIONS_TYPE_FILES, export_notifications_types};
pub use hooks::NotificationsPrivacyHook;
pub use http::register_web_routes;
pub use provider::{
    DEFAULT_PAGE_SIZE, DEFAULT_ROUTE_PREFIX, MAX_PAGE_SIZE, MODULE_ID, NotificationCategoryDef,
    NotificationsConfig, NotificationsServiceProvider, PERMISSION_MANAGE, PERMISSION_READ,
};
pub use service::{
    DispatchNotificationInput, DispatchOutcome, ExternalChannelDelivery, ListNotificationsQuery,
    NotificationsPage, NotificationsService, UpsertPreferenceInput, is_valid_category_key,
    validate_action_url,
};

#[cfg(feature = "postgres")]
pub use broadcast::PostgresMembershipAuthorizer;
#[cfg(feature = "postgres")]
pub use provider::migrations;
