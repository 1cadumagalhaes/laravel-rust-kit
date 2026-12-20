//! Real-time notification broadcasting and `/broadcasting/auth` channel authorization.

use std::fmt;
use std::sync::Arc;

use async_trait::async_trait;
use kit_core::tenancy::{
    AccountId, ActorContext, TenantContext, UserId, account_private_channel,
    account_private_channel_name,
};
use laravel::broadcast::Channels;
use laravel::http::Request;
use laravel::routing::Params;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::NotificationError;
use crate::provider::PERMISSION_READ;

/// Logical topic segment for account notification broadcasts.
pub const NOTIFICATIONS_CHANNEL_TOPIC: &str = "notifications";
/// Pattern of the logical account notification channel.
pub const BROADCAST_CHANNEL_PATTERN: &str = "account.{account_id}.notifications";
/// Event name emitted when an in-app notification is created.
pub const EVENT_NOTIFICATION_CREATED: &str = "notification.created";

/// Build the private `Channel` for an account's notification topic.
///
/// [`Channel::name`](laravel::broadcast::Channel::name) returns the logical
/// name `account.{account_id}.notifications` without the `private-` prefix.
///
/// # Errors
///
/// Returns a Laravel error when the account id or topic is invalid for the
/// broadcast channel name.
pub fn notifications_channel(
    account_id: AccountId,
) -> laravel::Result<laravel::broadcast::Channel> {
    account_private_channel(account_id, NOTIFICATIONS_CHANNEL_TOPIC)
}

/// Return the private wire channel name `private-account.{account_id}.notifications`.
///
/// # Errors
///
/// Returns [`kit_core::tenancy::TenancyError`] when the account id or topic is invalid.
pub fn notifications_channel_wire_name(
    account_id: AccountId,
) -> Result<String, kit_core::tenancy::TenancyError> {
    account_private_channel_name(account_id, NOTIFICATIONS_CHANNEL_TOPIC)
}

/// Payload broadcast on `notification.created`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationBroadcastPayload {
    /// Notification identifier.
    pub notification_id: Uuid,
    /// Tenant identifier.
    pub account_id: AccountId,
    /// Recipient user identifier.
    pub user_id: UserId,
    /// Notification category.
    pub category: String,
    /// Notification kind.
    pub kind: String,
    /// Notification title.
    pub title: String,
    /// Notification body.
    pub body: String,
    /// Optional validated action URL.
    pub action_url: Option<String>,
    /// Structured payload.
    pub payload: serde_json::Value,
    /// Current unread count for the recipient.
    pub unread_count: u32,
    /// Creation timestamp.
    pub created_at: kit_core::i18n::IsoDateTime,
}

/// Publish a `notification.created` message to the account's private notification channel.
///
/// # Errors
///
/// Returns [`NotificationError::InvalidInput`] when the payload is not a JSON
/// object or [`NotificationError::Broadcast`] when broadcasting fails.
pub async fn publish_notification_created(
    account_id: AccountId,
    payload: &NotificationBroadcastPayload,
) -> Result<(), NotificationError> {
    let channel = notifications_channel(account_id)
        .map_err(|error| NotificationError::Broadcast(error.to_string()))?;
    laravel::broadcast::private(channel.name())
        .send(EVENT_NOTIFICATION_CREATED, payload)
        .await
        .map_err(|error| NotificationError::Broadcast(error.to_string()))
}

/// Membership authorizer used by `/broadcasting/auth` for notification channels.
#[async_trait]
pub trait NotificationChannelAuthorizer: fmt::Debug + Send + Sync {
    /// Return whether `user_id` is a member of `account_id`.
    ///
    /// # Errors
    ///
    /// Returns [`NotificationError::Database`] when the backing lookup fails.
    async fn is_member(
        &self,
        user_id: UserId,
        account_id: AccountId,
    ) -> Result<bool, NotificationError>;
}

/// Container-resolvable wrapper around a [`NotificationChannelAuthorizer`].
#[derive(Clone)]
pub struct ChannelAuthorizerService {
    inner: Arc<dyn NotificationChannelAuthorizer>,
}

impl fmt::Debug for ChannelAuthorizerService {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ChannelAuthorizerService")
            .finish_non_exhaustive()
    }
}

impl ChannelAuthorizerService {
    /// Wrap an authorizer implementation.
    #[must_use]
    pub fn new(inner: Arc<dyn NotificationChannelAuthorizer>) -> Self {
        Self { inner }
    }

    /// Wrap a concrete authorizer in an `Arc`.
    #[must_use]
    pub fn from_authorizer<A: NotificationChannelAuthorizer + 'static>(authorizer: A) -> Self {
        Self {
            inner: Arc::new(authorizer),
        }
    }

    /// Delegate membership lookup to the wrapped authorizer.
    ///
    /// # Errors
    ///
    /// Propagates errors from the wrapped authorizer.
    pub async fn is_member(
        &self,
        user_id: UserId,
        account_id: AccountId,
    ) -> Result<bool, NotificationError> {
        self.inner.is_member(user_id, account_id).await
    }
}

/// PostgreSQL-backed membership authorizer using `app_account_role`.
#[cfg(feature = "postgres")]
#[derive(Debug, Clone, Copy, Default)]
pub struct PostgresMembershipAuthorizer;

#[cfg(feature = "postgres")]
#[async_trait]
impl NotificationChannelAuthorizer for PostgresMembershipAuthorizer {
    async fn is_member(
        &self,
        user_id: UserId,
        account_id: AccountId,
    ) -> Result<bool, NotificationError> {
        let user_uuid = user_id.as_uuid();
        let account_uuid = account_id.as_uuid();
        let role = laravel::db::query!(
            "SELECT COALESCE(app_account_role({user_uuid}, {account_uuid}), '')"
        )
        .scalar::<String>()
        .await
        .map_err(|error| NotificationError::Database(error.to_string()))?
        .unwrap_or_default();
        Ok(!role.is_empty())
    }
}

/// Authorize a subscription to `private-account.{account_id}.notifications`.
///
/// Fails closed (`Ok(false)`) for malformed ids, unauthenticated requests,
/// callers lacking [`PERMISSION_READ`], mismatched tenant context, non-members,
/// or when the membership authorizer is unavailable or fails.
///
/// # Errors
///
/// Never returns an error: authorizer resolution and lookup failures are logged
/// and denied (`Ok(false)`).
pub async fn authorize_notifications_channel(
    Params(account_id): Params<String>,
    request: Request,
) -> laravel::Result<bool> {
    let Ok(target_account_id) = AccountId::parse(&account_id) else {
        return Ok(false);
    };

    let Some(actor) = request.extension::<ActorContext>() else {
        return Ok(false);
    };
    if !actor.is_authenticated() || !actor.has_permission(PERMISSION_READ) {
        return Ok(false);
    }
    let Some(user_id) = actor.user_id else {
        return Ok(false);
    };

    if let Some(tenant) = request.extension::<TenantContext>()
        && (tenant.account_id != target_account_id || tenant.user_id != user_id)
    {
        return Ok(false);
    }

    let authorizer = match laravel::resolve::<ChannelAuthorizerService>().await {
        Ok(authorizer) => authorizer,
        Err(error) => {
            tracing::warn!(
                account_id = %account_id,
                error = %error,
                "notification channel authorizer unavailable; denying subscription"
            );
            return Ok(false);
        }
    };
    match authorizer.is_member(user_id, target_account_id).await {
        Ok(is_member) => Ok(is_member),
        Err(error) => {
            tracing::warn!(
                account_id = %account_id,
                error = %error,
                "notification channel membership lookup failed; denying subscription"
            );
            Ok(false)
        }
    }
}

/// Register the notification broadcast channel authorization pattern.
pub fn register_broadcast_channels(channels: &mut Channels) {
    channels.private(BROADCAST_CHANNEL_PATTERN, authorize_notifications_channel);
}
