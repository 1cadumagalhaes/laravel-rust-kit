//! Reverb channel naming and authorization helpers.

use laravel::broadcast::{Channel, Channels};
use uuid::Uuid;

use crate::http::authorize_account_notifications;

/// Logical channel name for tenant notifications:
/// `account.{account_id}.notifications`.
pub fn account_notifications_channel_name(account_id: Uuid) -> String {
    format!("account.{account_id}.notifications")
}

/// Build a private [`Channel`] for tenant notifications.
pub fn account_notifications_channel(account_id: Uuid) -> laravel::Result<Channel> {
    Channel::private(account_notifications_channel_name(account_id))
}

/// `Channels` registry authorizing `account.{account_id}.notifications` backed
/// by `account_memberships` through `app_account_role`.
pub fn account_channels() -> Channels {
    let mut channels = Channels::default();
    channels.private(
        "account.{account_id}.notifications",
        authorize_account_notifications,
    );
    channels
}
