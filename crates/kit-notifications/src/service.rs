//! Notification dispatch, listing, read state, and preference service.

use std::collections::BTreeMap;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use kit_core::i18n::IsoDateTime;
use kit_core::tenancy::{AccountId, UserId};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::broadcast::{NotificationBroadcastPayload, publish_notification_created};
use crate::channels::{
    CHANNEL_IN_APP, ExternalNotificationChannelRegistry, ExternalNotificationMessage,
    RESERVED_AUTH_MAIL_CHANNEL, is_valid_channel_key,
};
use crate::dto::{
    NotificationCategoryDto, NotificationChannelDto, NotificationDto, NotificationPreferenceDto,
    NotificationsIndexPageProps, NotificationsPageMetaDto, NotificationsPreferencesPageProps,
};
use crate::error::NotificationError;
use crate::provider::NotificationsConfig;

/// Maximum title length in characters (matching the SQL CHECK constraint).
pub const MAX_TITLE_CHARS: usize = 200;
/// Maximum body length in characters (matching the SQL CHECK constraint).
pub const MAX_BODY_CHARS: usize = 4000;
/// Maximum action URL length in characters (matching the SQL CHECK constraint).
pub const MAX_ACTION_URL_CHARS: usize = 2048;
/// Maximum category/kind key length (matching the SQL CHECK constraint).
pub const MAX_KEY_CHARS: usize = 64;
/// Maximum dedup key length.
pub const MAX_DEDUP_KEY_CHARS: usize = 255;

/// Validate a category or kind key against `^[a-z][a-z0-9_.-]{0,63}$`.
#[must_use]
pub fn is_valid_category_key(value: &str) -> bool {
    let mut chars = value.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_lowercase() {
        return false;
    }
    value.len() <= MAX_KEY_CHARS
        && chars.all(|ch| {
            ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_' || ch == '.' || ch == '-'
        })
}

/// Validate an action URL: relative single-slash paths or `http(s)://`, no
/// control characters, no protocol-relative `//`, and no dangerous schemes.
///
/// # Errors
///
/// Returns [`NotificationError::InvalidInput`] when the URL is dangerous or too long.
pub fn validate_action_url(url: &str) -> Result<(), NotificationError> {
    if url.is_empty() || url.chars().count() > MAX_ACTION_URL_CHARS {
        return Err(NotificationError::InvalidInput(format!(
            "action_url must be between 1 and {MAX_ACTION_URL_CHARS} characters"
        )));
    }
    if url
        .chars()
        .any(|ch| ch.is_control() || ch.is_whitespace() || ch == '\\')
    {
        return Err(NotificationError::InvalidInput(
            "action_url contains forbidden characters".to_owned(),
        ));
    }
    let lower = url.to_ascii_lowercase();
    if lower.starts_with("javascript:")
        || lower.starts_with("data:")
        || lower.starts_with("vbscript:")
    {
        return Err(NotificationError::InvalidInput(
            "action_url uses a forbidden scheme".to_owned(),
        ));
    }
    if url.starts_with("//") {
        return Err(NotificationError::InvalidInput(
            "action_url must not be protocol-relative".to_owned(),
        ));
    }
    if url.starts_with('/') {
        return Ok(());
    }
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return Ok(());
    }
    Err(NotificationError::InvalidInput(
        "action_url must be a relative path or an http(s) URL".to_owned(),
    ))
}

fn validate_category(category: &str) -> Result<(), NotificationError> {
    if !is_valid_category_key(category) {
        return Err(NotificationError::InvalidInput(format!(
            "category `{category}` must match ^[a-z][a-z0-9_.-]{{0,63}}$"
        )));
    }
    Ok(())
}

fn validate_kind(kind: &str) -> Result<(), NotificationError> {
    if !is_valid_category_key(kind) {
        return Err(NotificationError::InvalidInput(format!(
            "kind `{kind}` must match ^[a-z][a-z0-9_.-]{{0,63}}$"
        )));
    }
    Ok(())
}

fn validate_preference_channel(channel: &str) -> Result<(), NotificationError> {
    if !is_valid_channel_key(channel) {
        return Err(NotificationError::InvalidInput(format!(
            "channel `{channel}` must match ^[a-z][a-z0-9_-]{{0,63}}$"
        )));
    }
    if channel == RESERVED_AUTH_MAIL_CHANNEL {
        return Err(NotificationError::ChannelConflict(
            "channel `auth_mail` is reserved for transactional auth mail".to_owned(),
        ));
    }
    Ok(())
}

/// Input to [`NotificationsService::dispatch`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DispatchNotificationInput {
    /// Tenant identifier.
    pub account_id: AccountId,
    /// Recipient user identifier.
    pub user_id: UserId,
    /// Notification category.
    pub category: String,
    /// Notification kind.
    pub kind: String,
    /// Title (1..=200 characters).
    pub title: String,
    /// Body (0..=4000 characters).
    #[serde(default)]
    pub body: String,
    /// Optional action URL.
    #[serde(default)]
    pub action_url: Option<String>,
    /// Structured JSON object payload.
    #[serde(default = "default_payload")]
    pub payload: serde_json::Value,
    /// Optional deduplication key scoped to `(account_id, user_id)`.
    #[serde(default)]
    pub dedup_key: Option<String>,
    /// When true, delivers in-app regardless of `in_app` preference.
    #[serde(default)]
    pub bypass_preferences: bool,
}

fn default_payload() -> serde_json::Value {
    serde_json::json!({})
}

/// Outcome of delivering one external channel in [`DispatchOutcome`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalChannelDelivery {
    /// Channel key.
    pub channel: String,
    /// Whether delivery succeeded.
    pub delivered: bool,
    /// Failure message when delivery failed.
    pub error: Option<String>,
}

/// Result of [`NotificationsService::dispatch`].
#[derive(Debug, Clone, PartialEq)]
pub struct DispatchOutcome {
    /// Persisted in-app notification, when inserted.
    pub notification: Option<NotificationDto>,
    /// Identifier of the persisted notification, when inserted.
    pub notification_id: Option<Uuid>,
    /// True when a dedup key matched an existing notification.
    pub deduplicated: bool,
    /// Whether the in-app channel was enabled for this dispatch.
    pub in_app_enabled: bool,
    /// Unread count after the dispatch.
    pub unread_count: u32,
    /// True when a `notification.created` broadcast was published.
    pub broadcast: bool,
    /// Broadcast failure message when post-commit broadcast publishing failed.
    pub broadcast_error: Option<String>,
    /// External channel delivery outcomes (failures never roll back in-app rows).
    pub external_deliveries: Vec<ExternalChannelDelivery>,
}

/// Query parameters for listing notifications.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ListNotificationsQuery {
    /// Opaque keyset cursor from a previous page.
    #[serde(default)]
    pub cursor: Option<String>,
    /// Requested page size (clamped to config bounds).
    #[serde(default)]
    pub limit: Option<u32>,
    /// Restrict to unread notifications.
    #[serde(default)]
    pub unread_only: bool,
    /// Restrict to one category.
    #[serde(default)]
    pub category: Option<String>,
}

/// One page of notifications for a user.
#[derive(Debug, Clone, PartialEq)]
pub struct NotificationsPage {
    /// Notifications ordered newest first.
    pub items: Vec<NotificationDto>,
    /// Cursor for the next page when `has_more` is true.
    pub next_cursor: Option<String>,
    /// Whether another page exists.
    pub has_more: bool,
    /// Current unread count for the user.
    pub unread_count: u32,
}

/// Input for upserting one preference.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpsertPreferenceInput {
    /// Notification category.
    pub category: String,
    /// Channel key.
    pub channel: String,
    /// Whether the channel is enabled.
    pub enabled: bool,
}

/// Service coordinating notification persistence, broadcast, external channels,
/// and preferences.
#[derive(Debug, Clone)]
pub struct NotificationsService {
    config: NotificationsConfig,
    channels: ExternalNotificationChannelRegistry,
}

impl NotificationsService {
    /// Build a service from config and an external channel registry.
    #[must_use]
    pub fn new(config: NotificationsConfig, channels: ExternalNotificationChannelRegistry) -> Self {
        Self { config, channels }
    }

    /// Return the module configuration.
    #[must_use]
    pub fn config(&self) -> &NotificationsConfig {
        &self.config
    }

    /// Return the external channel registry.
    #[must_use]
    pub fn channels(&self) -> &ExternalNotificationChannelRegistry {
        &self.channels
    }

    /// Deliver one notification, exactly like [`Self::dispatch`].
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`Self::dispatch`].
    pub async fn send(
        &self,
        input: DispatchNotificationInput,
    ) -> Result<DispatchOutcome, NotificationError> {
        self.dispatch(input).await
    }

    /// Dispatch a notification.
    ///
    /// # Errors
    ///
    /// Returns [`NotificationError::InvalidInput`] on invalid fields or
    /// [`NotificationError::Database`] on persistence failure. A post-commit
    /// real-time broadcast failure is reported through
    /// [`DispatchOutcome::broadcast_error`] and does not fail the dispatch.
    pub async fn dispatch(
        &self,
        input: DispatchNotificationInput,
    ) -> Result<DispatchOutcome, NotificationError> {
        validate_category(&input.category)?;
        validate_kind(&input.kind)?;
        let title_len = input.title.chars().count();
        if title_len == 0 || title_len > MAX_TITLE_CHARS {
            return Err(NotificationError::InvalidInput(format!(
                "title must be between 1 and {MAX_TITLE_CHARS} characters"
            )));
        }
        if input.title.chars().any(char::is_control) {
            return Err(NotificationError::InvalidInput(
                "title contains forbidden control characters".to_owned(),
            ));
        }
        if input.body.chars().count() > MAX_BODY_CHARS {
            return Err(NotificationError::InvalidInput(format!(
                "body must be at most {MAX_BODY_CHARS} characters"
            )));
        }
        if input
            .body
            .chars()
            .any(|ch| ch.is_control() && !matches!(ch, '\n' | '\r' | '\t'))
        {
            return Err(NotificationError::InvalidInput(
                "body contains forbidden control characters".to_owned(),
            ));
        }
        if let Some(url) = input.action_url.as_deref() {
            validate_action_url(url)?;
        }
        if !input.payload.is_object() {
            return Err(NotificationError::InvalidInput(
                "payload must be a JSON object".to_owned(),
            ));
        }
        let dedup_key = input
            .dedup_key
            .as_deref()
            .map(str::trim)
            .filter(|key| !key.is_empty())
            .map(str::to_owned);
        if let Some(key) = dedup_key.as_deref()
            && key.chars().count() > MAX_DEDUP_KEY_CHARS
        {
            return Err(NotificationError::InvalidInput(format!(
                "dedup_key must be at most {MAX_DEDUP_KEY_CHARS} characters"
            )));
        }

        #[cfg(feature = "postgres")]
        {
            let account_id = input.account_id;
            let user_id = input.user_id;
            let account_uuid = account_id.as_uuid();
            let user_uuid = user_id.as_uuid();
            let category = input.category.clone();
            let kind = input.kind.clone();
            let title = input.title.clone();
            let body = input.body.clone();
            let action_url = input.action_url.clone();
            let payload = input.payload.clone();
            let insert_id = Uuid::now_v7();
            let bypass_preferences = input.bypass_preferences;

            let (persisted, deduplicated, notification, unread_count, preferences) =
                kit_core::tenancy::with_tenant_tx(account_id, async move |tx| {
                    use laravel::db;

                    #[derive(Debug, db::FromRow)]
                    struct PreferenceEnabledRow {
                        channel: String,
                        enabled: bool,
                    }

                    #[derive(Debug, db::FromRow)]
                    struct NotificationRow {
                        id: Uuid,
                        account_id: Uuid,
                        user_id: Uuid,
                        category: String,
                        kind: String,
                        title: String,
                        body: String,
                        action_url: Option<String>,
                        payload: serde_json::Value,
                        dedup_key: Option<String>,
                        read_at: Option<jiff::Timestamp>,
                        created_at: jiff::Timestamp,
                    }

                    let preference_rows = db::query!(
                        tx,
                        "SELECT channel, enabled
                        FROM notification_preferences
                        WHERE account_id = {account_uuid}
                          AND user_id = {user_uuid}
                          AND category = {category}"
                    )
                    .select_as::<PreferenceEnabledRow>()
                    .await?;
                    let preferences: BTreeMap<String, bool> = preference_rows
                        .into_iter()
                        .map(|row| (row.channel, row.enabled))
                        .collect();

                    let in_app_enabled = bypass_preferences
                        || preferences.get(CHANNEL_IN_APP).copied().unwrap_or(true);

                    let mut persisted = false;
                    let mut deduplicated = false;
                    let mut notification = None;

                    if in_app_enabled {
                        let inserted = db::query!(
                            tx,
                            "INSERT INTO notifications (
                                id, account_id, user_id, category, kind, title, body,
                                action_url, payload, dedup_key
                            ) VALUES (
                                {insert_id}, {account_uuid}, {user_uuid}, {category}, {kind},
                                {title}, {body}, {action_url}, {payload}, {dedup_key}
                            )
                            ON CONFLICT (account_id, user_id, dedup_key)
                                WHERE dedup_key IS NOT NULL
                                DO NOTHING
                            RETURNING id, account_id, user_id, category, kind, title, body,
                                      action_url, payload, dedup_key, read_at, created_at"
                        )
                        .select_one_as::<NotificationRow>()
                        .await?;

                        if let Some(row) = inserted {
                            persisted = true;
                            notification = Some(NotificationRow {
                                id: row.id,
                                account_id: row.account_id,
                                user_id: row.user_id,
                                category: row.category,
                                kind: row.kind,
                                title: row.title,
                                body: row.body,
                                action_url: row.action_url,
                                payload: row.payload,
                                dedup_key: row.dedup_key,
                                read_at: row.read_at,
                                created_at: row.created_at,
                            });
                        } else {
                            deduplicated = true;
                        }
                    }

                    let count = db::query!(
                        tx,
                        "SELECT count(*)
                        FROM notifications
                        WHERE account_id = {account_uuid}
                          AND user_id = {user_uuid}
                          AND read_at IS NULL"
                    )
                    .scalar::<i64>()
                    .await?
                    .unwrap_or(0);
                    let unread_count = u32::try_from(count.max(0)).unwrap_or(u32::MAX);

                    Ok((
                        persisted,
                        deduplicated,
                        notification,
                        unread_count,
                        preferences,
                    ))
                })
                .await
                .map_err(|error| NotificationError::Database(error.to_string()))?;

            let notification = notification.map(|row| NotificationDto {
                id: row.id,
                account_id: AccountId::from_uuid(row.account_id),
                user_id: UserId::from_uuid(row.user_id),
                category: row.category,
                kind: row.kind,
                title: row.title,
                body: row.body,
                action_url: row.action_url,
                payload: row.payload,
                dedup_key: row.dedup_key,
                read_at: row.read_at.map(IsoDateTime::from_timestamp),
                created_at: IsoDateTime::from_timestamp(row.created_at),
            });
            let in_app_enabled = input.bypass_preferences
                || preferences.get(CHANNEL_IN_APP).copied().unwrap_or(true);

            let mut broadcast = false;
            let mut broadcast_error = None;
            if persisted
                && let Some(dto) = notification.as_ref()
                && self.config.broadcast_enabled
                && !deduplicated
            {
                let broadcast_payload = NotificationBroadcastPayload {
                    notification_id: dto.id,
                    account_id,
                    user_id,
                    category: dto.category.clone(),
                    kind: dto.kind.clone(),
                    title: dto.title.clone(),
                    body: dto.body.clone(),
                    action_url: dto.action_url.clone(),
                    payload: dto.payload.clone(),
                    unread_count,
                    created_at: dto.created_at,
                };
                match publish_notification_created(account_id, &broadcast_payload).await {
                    Ok(()) => broadcast = true,
                    Err(error) => {
                        tracing::warn!(
                            notification_id = %dto.id,
                            account_id = %account_id,
                            error = %error,
                            "notification broadcast failed after commit"
                        );
                        broadcast_error = Some(error.to_string());
                    }
                }
            }

            let mut external_deliveries = Vec::new();
            if !deduplicated {
                let created_at = notification
                    .as_ref()
                    .map(|dto| dto.created_at)
                    .unwrap_or_else(IsoDateTime::now);
                for channel in self.channels.all() {
                    let key = channel.channel_key().to_owned();
                    let enabled = preferences
                        .get(&key)
                        .copied()
                        .unwrap_or(channel.default_enabled());
                    if !enabled {
                        continue;
                    }
                    let message = ExternalNotificationMessage {
                        notification_id: notification.as_ref().map(|dto| dto.id),
                        account_id,
                        user_id,
                        category: input.category.clone(),
                        kind: input.kind.clone(),
                        title: input.title.clone(),
                        body: input.body.clone(),
                        action_url: input.action_url.clone(),
                        payload: input.payload.clone(),
                        created_at,
                    };
                    match channel.deliver(&message).await {
                        Ok(()) => external_deliveries.push(ExternalChannelDelivery {
                            channel: key,
                            delivered: true,
                            error: None,
                        }),
                        Err(error) => {
                            tracing::warn!(
                                channel = %key,
                                notification_id = ?message.notification_id,
                                error = %error,
                                "external notification channel delivery failed"
                            );
                            external_deliveries.push(ExternalChannelDelivery {
                                channel: key,
                                delivered: false,
                                error: Some(error.to_string()),
                            });
                        }
                    }
                }
            }

            Ok(DispatchOutcome {
                notification_id: notification.as_ref().map(|dto| dto.id),
                notification,
                deduplicated,
                in_app_enabled,
                unread_count,
                broadcast,
                broadcast_error,
                external_deliveries,
            })
        }
        #[cfg(not(feature = "postgres"))]
        {
            let _ = (&self.config, &self.channels, input, dedup_key);
            Err(NotificationError::Database(
                "postgres feature is disabled".to_owned(),
            ))
        }
    }

    /// List notifications with keyset pagination scoped to `(account_id, user_id)`.
    ///
    /// # Errors
    ///
    /// Returns [`NotificationError::InvalidInput`] for invalid category, limit,
    /// or cursor, or [`NotificationError::Database`] on query failure.
    pub async fn list(
        &self,
        account_id: AccountId,
        user_id: UserId,
        query: ListNotificationsQuery,
    ) -> Result<NotificationsPage, NotificationError> {
        if let Some(category) = query.category.as_deref() {
            validate_category(category)?;
        }
        if query.limit == Some(0) {
            return Err(NotificationError::InvalidInput(
                "limit must be greater than zero".to_owned(),
            ));
        }
        let limit = self.config.effective_page_size(query.limit);
        let (cursor_ts, cursor_id) = match query.cursor.as_deref() {
            Some(cursor) => decode_cursor(cursor)?,
            None => (None, None),
        };

        #[cfg(feature = "postgres")]
        {
            use laravel::db;

            #[derive(Debug, db::FromRow)]
            struct NotificationRow {
                id: Uuid,
                account_id: Uuid,
                user_id: Uuid,
                category: String,
                kind: String,
                title: String,
                body: String,
                action_url: Option<String>,
                payload: serde_json::Value,
                dedup_key: Option<String>,
                read_at: Option<jiff::Timestamp>,
                created_at: jiff::Timestamp,
            }

            let account_uuid = account_id.as_uuid();
            let user_uuid = user_id.as_uuid();
            let unread_only = query.unread_only;
            let category = query.category;
            let fetch_limit = i64::from(limit) + 1;

            let (rows, unread_count) =
                kit_core::tenancy::with_tenant_tx(account_id, async move |tx| {
                    let rows = db::query!(
                        tx,
                        "SELECT id, account_id, user_id, category, kind, title, body,
                                action_url, payload, dedup_key, read_at, created_at
                        FROM notifications
                        WHERE account_id = {account_uuid}
                          AND user_id = {user_uuid}
                          AND (NOT {unread_only} OR read_at IS NULL)
                          AND ({category}::text IS NULL OR category = {category})
                          AND (
                              {cursor_ts}::timestamptz IS NULL
                              OR (created_at, id) < ({cursor_ts}::timestamptz, {cursor_id}::uuid)
                          )
                        ORDER BY created_at DESC, id DESC
                        LIMIT {fetch_limit}"
                    )
                    .select_as::<NotificationRow>()
                    .await?;

                    let count = db::query!(
                        tx,
                        "SELECT count(*)
                        FROM notifications
                        WHERE account_id = {account_uuid}
                          AND user_id = {user_uuid}
                          AND read_at IS NULL"
                    )
                    .scalar::<i64>()
                    .await?
                    .unwrap_or(0);
                    let unread = u32::try_from(count.max(0)).unwrap_or(u32::MAX);
                    Ok((rows, unread))
                })
                .await
                .map_err(|error| NotificationError::Database(error.to_string()))?;

            let has_more = rows.len() > limit as usize;
            let items: Vec<NotificationDto> = rows
                .into_iter()
                .take(limit as usize)
                .map(|row| NotificationDto {
                    id: row.id,
                    account_id: AccountId::from_uuid(row.account_id),
                    user_id: UserId::from_uuid(row.user_id),
                    category: row.category,
                    kind: row.kind,
                    title: row.title,
                    body: row.body,
                    action_url: row.action_url,
                    payload: row.payload,
                    dedup_key: row.dedup_key,
                    read_at: row.read_at.map(IsoDateTime::from_timestamp),
                    created_at: IsoDateTime::from_timestamp(row.created_at),
                })
                .collect();
            let next_cursor = if has_more {
                items
                    .last()
                    .map(|item| encode_cursor(&item.created_at, &item.id))
            } else {
                None
            };
            Ok(NotificationsPage {
                items,
                next_cursor,
                has_more,
                unread_count,
            })
        }
        #[cfg(not(feature = "postgres"))]
        {
            let _ = (
                account_id,
                user_id,
                limit,
                cursor_ts,
                cursor_id,
                query.unread_only,
            );
            Err(NotificationError::Database(
                "postgres feature is disabled".to_owned(),
            ))
        }
    }

    /// Count unread notifications for `(account_id, user_id)`.
    ///
    /// # Errors
    ///
    /// Returns [`NotificationError::Database`] on query failure.
    pub async fn unread_count(
        &self,
        account_id: AccountId,
        user_id: UserId,
    ) -> Result<u32, NotificationError> {
        #[cfg(feature = "postgres")]
        {
            use laravel::db;
            let account_uuid = account_id.as_uuid();
            let user_uuid = user_id.as_uuid();
            let count = kit_core::tenancy::with_tenant_tx(account_id, async move |tx| {
                db::query!(
                    tx,
                    "SELECT count(*)
                    FROM notifications
                    WHERE account_id = {account_uuid}
                      AND user_id = {user_uuid}
                      AND read_at IS NULL"
                )
                .scalar::<i64>()
                .await
            })
            .await
            .map_err(|error| NotificationError::Database(error.to_string()))?;
            let count = count.unwrap_or(0);
            Ok(u32::try_from(count.max(0)).unwrap_or(u32::MAX))
        }
        #[cfg(not(feature = "postgres"))]
        {
            let _ = (account_id, user_id);
            Err(NotificationError::Database(
                "postgres feature is disabled".to_owned(),
            ))
        }
    }

    /// Unread count plus the newest unread notification for
    /// `(account_id, user_id)`.
    ///
    /// # Errors
    ///
    /// Returns [`NotificationError::Database`] on query failure.
    pub async fn unread_summary(
        &self,
        account_id: AccountId,
        user_id: UserId,
    ) -> Result<(u32, Option<NotificationDto>), NotificationError> {
        #[cfg(feature = "postgres")]
        {
            use laravel::db;

            #[derive(Debug, db::FromRow)]
            struct NotificationRow {
                id: Uuid,
                account_id: Uuid,
                user_id: Uuid,
                category: String,
                kind: String,
                title: String,
                body: String,
                action_url: Option<String>,
                payload: serde_json::Value,
                dedup_key: Option<String>,
                read_at: Option<jiff::Timestamp>,
                created_at: jiff::Timestamp,
            }

            let account_uuid = account_id.as_uuid();
            let user_uuid = user_id.as_uuid();
            let (count, row) =
                kit_core::tenancy::with_tenant_tx(account_id, async move |tx| {
                    let count = db::query!(
                        tx,
                        "SELECT count(*)
                        FROM notifications
                        WHERE account_id = {account_uuid}
                          AND user_id = {user_uuid}
                          AND read_at IS NULL"
                    )
                    .scalar::<i64>()
                    .await?
                    .unwrap_or(0);

                    let row = db::query!(
                        tx,
                        "SELECT id, account_id, user_id, category, kind, title, body,
                                action_url, payload, dedup_key, read_at, created_at
                        FROM notifications
                        WHERE account_id = {account_uuid}
                          AND user_id = {user_uuid}
                          AND read_at IS NULL
                        ORDER BY created_at DESC, id DESC
                        LIMIT 1"
                    )
                    .select_one_as::<NotificationRow>()
                    .await?;
                    Ok((count, row))
                })
                .await
                .map_err(|error| NotificationError::Database(error.to_string()))?;

            let count = u32::try_from(count.max(0)).unwrap_or(u32::MAX);
            let latest = row.map(|row| NotificationDto {
                id: row.id,
                account_id: AccountId::from_uuid(row.account_id),
                user_id: UserId::from_uuid(row.user_id),
                category: row.category,
                kind: row.kind,
                title: row.title,
                body: row.body,
                action_url: row.action_url,
                payload: row.payload,
                dedup_key: row.dedup_key,
                read_at: row.read_at.map(IsoDateTime::from_timestamp),
                created_at: IsoDateTime::from_timestamp(row.created_at),
            });
            Ok((count, latest))
        }
        #[cfg(not(feature = "postgres"))]
        {
            let _ = (account_id, user_id);
            Err(NotificationError::Database(
                "postgres feature is disabled".to_owned(),
            ))
        }
    }

    /// Idempotently mark one notification read.
    ///
    /// # Errors
    ///
    /// Returns [`NotificationError::NotFound`] when the notification does not
    /// belong to `(account_id, user_id)`, or [`NotificationError::Database`].
    pub async fn mark_read(
        &self,
        account_id: AccountId,
        user_id: UserId,
        notification_id: Uuid,
    ) -> Result<NotificationDto, NotificationError> {
        #[cfg(feature = "postgres")]
        {
            use laravel::db;

            #[derive(Debug, db::FromRow)]
            struct NotificationRow {
                id: Uuid,
                account_id: Uuid,
                user_id: Uuid,
                category: String,
                kind: String,
                title: String,
                body: String,
                action_url: Option<String>,
                payload: serde_json::Value,
                dedup_key: Option<String>,
                read_at: Option<jiff::Timestamp>,
                created_at: jiff::Timestamp,
            }

            let account_uuid = account_id.as_uuid();
            let user_uuid = user_id.as_uuid();
            let row = kit_core::tenancy::with_tenant_tx(account_id, async move |tx| {
                db::query!(
                    tx,
                    "UPDATE notifications
                    SET read_at = COALESCE(read_at, now())
                    WHERE id = {notification_id}
                      AND account_id = {account_uuid}
                      AND user_id = {user_uuid}
                    RETURNING id, account_id, user_id, category, kind, title, body,
                              action_url, payload, dedup_key, read_at, created_at"
                )
                .select_one_as::<NotificationRow>()
                .await
            })
            .await
            .map_err(|error| NotificationError::Database(error.to_string()))?;
            let Some(row) = row else {
                return Err(NotificationError::NotFound);
            };
            Ok(NotificationDto {
                id: row.id,
                account_id: AccountId::from_uuid(row.account_id),
                user_id: UserId::from_uuid(row.user_id),
                category: row.category,
                kind: row.kind,
                title: row.title,
                body: row.body,
                action_url: row.action_url,
                payload: row.payload,
                dedup_key: row.dedup_key,
                read_at: row.read_at.map(IsoDateTime::from_timestamp),
                created_at: IsoDateTime::from_timestamp(row.created_at),
            })
        }
        #[cfg(not(feature = "postgres"))]
        {
            let _ = (account_id, user_id, notification_id);
            Err(NotificationError::Database(
                "postgres feature is disabled".to_owned(),
            ))
        }
    }

    /// Mark all unread notifications read, optionally within one category.
    /// Returns the number of rows updated.
    ///
    /// # Errors
    ///
    /// Returns [`NotificationError::InvalidInput`] for an invalid category or
    /// [`NotificationError::Database`].
    pub async fn mark_all_read(
        &self,
        account_id: AccountId,
        user_id: UserId,
        category: Option<&str>,
    ) -> Result<u64, NotificationError> {
        if let Some(category) = category {
            validate_category(category)?;
        }
        #[cfg(feature = "postgres")]
        {
            let account_uuid = account_id.as_uuid();
            let user_uuid = user_id.as_uuid();
            let category = category.map(str::to_owned);
            let affected = kit_core::tenancy::with_tenant_tx(account_id, async move |tx| {
                let result = laravel::db::query!(
                    tx,
                    "UPDATE notifications
                    SET read_at = now()
                    WHERE account_id = {account_uuid}
                      AND user_id = {user_uuid}
                      AND read_at IS NULL
                      AND ({category}::text IS NULL OR category = {category})"
                )
                .statement()
                .await?;
                Ok(result.rows_affected())
            })
            .await
            .map_err(|error| NotificationError::Database(error.to_string()))?;
            Ok(affected)
        }
        #[cfg(not(feature = "postgres"))]
        {
            let _ = (account_id, user_id, category);
            Err(NotificationError::Database(
                "postgres feature is disabled".to_owned(),
            ))
        }
    }

    /// List explicit preferences for `(account_id, user_id)`.
    ///
    /// # Errors
    ///
    /// Returns [`NotificationError::Database`] on query failure.
    pub async fn list_preferences(
        &self,
        account_id: AccountId,
        user_id: UserId,
    ) -> Result<Vec<NotificationPreferenceDto>, NotificationError> {
        #[cfg(feature = "postgres")]
        {
            use laravel::db;

            #[derive(Debug, db::FromRow)]
            struct PreferenceRow {
                id: Uuid,
                account_id: Uuid,
                user_id: Uuid,
                category: String,
                channel: String,
                enabled: bool,
                created_at: jiff::Timestamp,
                updated_at: jiff::Timestamp,
            }

            let account_uuid = account_id.as_uuid();
            let user_uuid = user_id.as_uuid();
            let rows = kit_core::tenancy::with_tenant_tx(account_id, async move |tx| {
                db::query!(
                    tx,
                    "SELECT id, account_id, user_id, category, channel, enabled,
                            created_at, updated_at
                    FROM notification_preferences
                    WHERE account_id = {account_uuid} AND user_id = {user_uuid}
                    ORDER BY category ASC, channel ASC"
                )
                .select_as::<PreferenceRow>()
                .await
            })
            .await
            .map_err(|error| NotificationError::Database(error.to_string()))?;
            Ok(rows
                .into_iter()
                .map(|row| NotificationPreferenceDto {
                    id: row.id,
                    account_id: AccountId::from_uuid(row.account_id),
                    user_id: UserId::from_uuid(row.user_id),
                    category: row.category,
                    channel: row.channel,
                    enabled: row.enabled,
                    created_at: IsoDateTime::from_timestamp(row.created_at),
                    updated_at: IsoDateTime::from_timestamp(row.updated_at),
                })
                .collect())
        }
        #[cfg(not(feature = "postgres"))]
        {
            let _ = (account_id, user_id);
            Err(NotificationError::Database(
                "postgres feature is disabled".to_owned(),
            ))
        }
    }

    /// Insert or update one preference for `(account_id, user_id)`.
    ///
    /// # Errors
    ///
    /// Returns [`NotificationError::InvalidInput`] for invalid fields,
    /// [`NotificationError::ChannelConflict`] for `auth_mail`, or
    /// [`NotificationError::Database`].
    pub async fn upsert_preference(
        &self,
        account_id: AccountId,
        user_id: UserId,
        input: UpsertPreferenceInput,
    ) -> Result<NotificationPreferenceDto, NotificationError> {
        validate_category(&input.category)?;
        validate_preference_channel(&input.channel)?;
        #[cfg(feature = "postgres")]
        {
            let preference = upsert_preference_row(account_id, user_id, input).await?;
            Ok(preference)
        }
        #[cfg(not(feature = "postgres"))]
        {
            let _ = (account_id, user_id, input);
            Err(NotificationError::Database(
                "postgres feature is disabled".to_owned(),
            ))
        }
    }

    /// Insert or update a batch of preferences for `(account_id, user_id)`.
    ///
    /// # Errors
    ///
    /// Returns [`NotificationError::InvalidInput`] if any field is invalid,
    /// [`NotificationError::ChannelConflict`] for `auth_mail`, or
    /// [`NotificationError::Database`].
    pub async fn upsert_preferences_batch(
        &self,
        account_id: AccountId,
        user_id: UserId,
        inputs: Vec<UpsertPreferenceInput>,
    ) -> Result<Vec<NotificationPreferenceDto>, NotificationError> {
        for input in &inputs {
            validate_category(&input.category)?;
            validate_preference_channel(&input.channel)?;
        }
        #[cfg(feature = "postgres")]
        {
            let account_uuid = account_id.as_uuid();
            let user_uuid = user_id.as_uuid();
            let rows = kit_core::tenancy::with_tenant_tx(account_id, async move |tx| {
                let mut results = Vec::with_capacity(inputs.len());
                for input in inputs {
                    results
                        .push(upsert_preference_in_tx(tx, account_uuid, user_uuid, input).await?);
                }
                Ok(results)
            })
            .await
            .map_err(|error| NotificationError::Database(error.to_string()))?;
            rows.into_iter()
                .map(|row| {
                    row.ok_or_else(|| {
                        NotificationError::Database("preference upsert returned no row".to_owned())
                    })
                })
                .collect()
        }
        #[cfg(not(feature = "postgres"))]
        {
            let _ = (account_id, user_id, inputs);
            Err(NotificationError::Database(
                "postgres feature is disabled".to_owned(),
            ))
        }
    }

    /// Delete one preference row. Returns whether a row existed.
    ///
    /// # Errors
    ///
    /// Returns [`NotificationError::InvalidInput`] for invalid fields or
    /// [`NotificationError::Database`].
    pub async fn delete_preference(
        &self,
        account_id: AccountId,
        user_id: UserId,
        category: &str,
        channel: &str,
    ) -> Result<bool, NotificationError> {
        validate_category(category)?;
        validate_preference_channel(channel)?;
        #[cfg(feature = "postgres")]
        {
            let account_uuid = account_id.as_uuid();
            let user_uuid = user_id.as_uuid();
            let category = category.to_owned();
            let channel = channel.to_owned();
            let affected = kit_core::tenancy::with_tenant_tx(account_id, async move |tx| {
                let result = laravel::db::query!(
                    tx,
                    "DELETE FROM notification_preferences
                    WHERE account_id = {account_uuid}
                      AND user_id = {user_uuid}
                      AND category = {category}
                      AND channel = {channel}"
                )
                .statement()
                .await?;
                Ok(result.rows_affected())
            })
            .await
            .map_err(|error| NotificationError::Database(error.to_string()))?;
            Ok(affected > 0)
        }
        #[cfg(not(feature = "postgres"))]
        {
            let _ = (account_id, user_id, category, channel);
            Err(NotificationError::Database(
                "postgres feature is disabled".to_owned(),
            ))
        }
    }

    /// Build props for the `Notifications/Index` page.
    ///
    /// # Errors
    ///
    /// Propagates [`NotificationsService::list`] errors.
    pub async fn index_page_props(
        &self,
        account_id: AccountId,
        user_id: UserId,
        query: ListNotificationsQuery,
        can_manage: bool,
    ) -> Result<NotificationsIndexPageProps, NotificationError> {
        let limit = self.config.effective_page_size(query.limit);
        let page = self.list(account_id, user_id, query).await?;
        Ok(NotificationsIndexPageProps {
            notifications: page.items,
            meta: NotificationsPageMetaDto {
                unread_count: page.unread_count,
                has_more: page.has_more,
                next_cursor: page.next_cursor,
                limit,
            },
            categories: self.categories_dto(),
            channels: self.channels_dto(),
            can_manage,
        })
    }

    /// Build props for the `Notifications/Preferences` page.
    ///
    /// # Errors
    ///
    /// Propagates [`NotificationsService::list_preferences`] errors.
    pub async fn preferences_page_props(
        &self,
        account_id: AccountId,
        user_id: UserId,
        can_manage: bool,
    ) -> Result<NotificationsPreferencesPageProps, NotificationError> {
        let preferences = self.list_preferences(account_id, user_id).await?;
        Ok(NotificationsPreferencesPageProps {
            preferences,
            categories: self.categories_dto(),
            channels: self.channels_dto(),
            can_manage,
        })
    }

    fn categories_dto(&self) -> Vec<NotificationCategoryDto> {
        self.config
            .categories
            .iter()
            .map(|category| NotificationCategoryDto {
                key: category.key.clone(),
                label: category.label.clone(),
                description: category.description.clone(),
                default_in_app: category.default_in_app,
            })
            .collect()
    }

    fn channels_dto(&self) -> Vec<NotificationChannelDto> {
        let mut channels = vec![NotificationChannelDto {
            key: CHANNEL_IN_APP.to_owned(),
            display_name: "In-app".to_owned(),
            default_enabled: true,
        }];
        channels.extend(
            self.channels
                .all()
                .into_iter()
                .map(|channel| NotificationChannelDto {
                    key: channel.channel_key().to_owned(),
                    display_name: channel.display_name().to_owned(),
                    default_enabled: channel.default_enabled(),
                }),
        );
        channels
    }
}

#[cfg(feature = "postgres")]
async fn upsert_preference_in_tx(
    tx: &mut laravel::db::Transaction<'_>,
    account_uuid: Uuid,
    user_uuid: Uuid,
    input: UpsertPreferenceInput,
) -> laravel::Result<Option<NotificationPreferenceDto>> {
    use laravel::db;

    #[derive(Debug, db::FromRow)]
    struct PreferenceRow {
        id: Uuid,
        account_id: Uuid,
        user_id: Uuid,
        category: String,
        channel: String,
        enabled: bool,
        created_at: jiff::Timestamp,
        updated_at: jiff::Timestamp,
    }

    let UpsertPreferenceInput {
        category,
        channel,
        enabled,
    } = input;
    let preference_id = Uuid::now_v7();
    let row = db::query!(
        tx,
        "INSERT INTO notification_preferences (
            id, account_id, user_id, category, channel, enabled, created_at, updated_at
        ) VALUES (
            {preference_id}, {account_uuid}, {user_uuid}, {category}, {channel}, {enabled},
            now(), now()
        )
        ON CONFLICT (account_id, user_id, category, channel)
        DO UPDATE SET enabled = EXCLUDED.enabled, updated_at = now()
        RETURNING id, account_id, user_id, category, channel, enabled,
                  created_at, updated_at"
    )
    .select_one_as::<PreferenceRow>()
    .await?;
    Ok(row.map(|row| NotificationPreferenceDto {
        id: row.id,
        account_id: AccountId::from_uuid(row.account_id),
        user_id: UserId::from_uuid(row.user_id),
        category: row.category,
        channel: row.channel,
        enabled: row.enabled,
        created_at: IsoDateTime::from_timestamp(row.created_at),
        updated_at: IsoDateTime::from_timestamp(row.updated_at),
    }))
}

#[cfg(feature = "postgres")]
async fn upsert_preference_row(
    account_id: AccountId,
    user_id: UserId,
    input: UpsertPreferenceInput,
) -> Result<NotificationPreferenceDto, NotificationError> {
    let account_uuid = account_id.as_uuid();
    let user_uuid = user_id.as_uuid();
    let row = kit_core::tenancy::with_tenant_tx(account_id, async move |tx| {
        upsert_preference_in_tx(tx, account_uuid, user_uuid, input).await
    })
    .await
    .map_err(|error| NotificationError::Database(error.to_string()))?;
    row.ok_or_else(|| NotificationError::Database("preference upsert returned no row".to_owned()))
}

fn encode_cursor(created_at: &IsoDateTime, id: &Uuid) -> String {
    let raw = format!("{}|{}", created_at.to_rfc3339(), id);
    URL_SAFE_NO_PAD.encode(raw)
}

fn decode_cursor(cursor: &str) -> Result<(Option<String>, Option<String>), NotificationError> {
    let bytes = URL_SAFE_NO_PAD
        .decode(cursor)
        .map_err(|_| NotificationError::InvalidInput("invalid cursor".to_owned()))?;
    let raw = String::from_utf8(bytes)
        .map_err(|_| NotificationError::InvalidInput("invalid cursor".to_owned()))?;
    let (timestamp, id) = raw
        .split_once('|')
        .ok_or_else(|| NotificationError::InvalidInput("invalid cursor".to_owned()))?;
    let parsed_ts = timestamp
        .parse::<jiff::Timestamp>()
        .map_err(|_| NotificationError::InvalidInput("invalid cursor".to_owned()))?;
    let parsed_id = Uuid::parse_str(id)
        .map_err(|_| NotificationError::InvalidInput("invalid cursor".to_owned()))?;
    Ok((Some(parsed_ts.to_string()), Some(parsed_id.to_string())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn action_url_validation_rejects_dangerous_schemes_and_allows_safe_urls() {
        assert!(validate_action_url("/account/billing").is_ok());
        assert!(validate_action_url("https://example.test/x?y=1").is_ok());
        assert!(validate_action_url("http://example.test").is_ok());
        for bad in [
            "javascript:alert(1)",
            "JaVaScRiPt:alert(1)",
            "data:text/html,<script>",
            "vbscript:msgbox(1)",
            "//evil.test/path",
            "/bad\npath",
            "ftp://example.test",
            "not-a-url",
            "",
        ] {
            assert!(
                validate_action_url(bad).is_err(),
                "{bad:?} must be rejected"
            );
        }
    }

    #[test]
    fn category_and_channel_validation() {
        for good in ["system", "account.security", "billing_v2", "a", "a-b"] {
            assert!(is_valid_category_key(good), "{good} should be valid");
        }
        for bad in ["", "Upper", "1abc", "a b", "a/b", &"a".repeat(65)] {
            assert!(!is_valid_category_key(bad), "{bad:?} should be invalid");
        }
    }

    #[test]
    fn cursor_roundtrip_and_rejection() {
        let created = IsoDateTime::now();
        let id = Uuid::now_v7();
        let cursor = encode_cursor(&created, &id);
        let (ts, parsed_id) = decode_cursor(&cursor).expect("valid cursor");
        assert_eq!(ts.expect("ts"), created.to_rfc3339());
        assert_eq!(parsed_id.expect("id"), id.to_string());
        assert!(decode_cursor("not base64!").is_err());
        assert!(decode_cursor(&URL_SAFE_NO_PAD.encode("nonsense")).is_err());
    }
}
