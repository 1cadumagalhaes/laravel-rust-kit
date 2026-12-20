//! External notification channel abstraction, registry, and test channels.
//!
//! Transactional auth mail (`auth_mail`) never goes through this registry: it
//! stays strictly on `kit_core::mail::AuthMailer`. `in_app` is the built-in
//! database channel and is also rejected by the external registry.

use std::collections::BTreeMap;
use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use kit_core::i18n::IsoDateTime;
use kit_core::tenancy::{AccountId, UserId};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::error::NotificationError;

/// Built-in in-app database channel key.
pub const CHANNEL_IN_APP: &str = "in_app";
/// Reserved transactional auth mail channel key (must stay separate).
pub const RESERVED_AUTH_MAIL_CHANNEL: &str = "auth_mail";

/// Maximum channel key length (matching the SQL CHECK constraint).
pub const MAX_CHANNEL_KEY_LEN: usize = 64;

/// Message handed to external notification channels.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalNotificationMessage {
    /// Persisted notification identifier when an in-app row was inserted.
    pub notification_id: Option<Uuid>,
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
    /// Creation timestamp.
    pub created_at: IsoDateTime,
}

/// Errors returned by an [`ExternalNotificationChannel`] adapter.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct ExternalChannelError {
    /// Human-readable failure description.
    pub message: String,
}

impl ExternalChannelError {
    /// Build a channel error from a message.
    #[must_use]
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

/// Adapter for an out-of-app notification transport (email, push, SMS, …).
#[async_trait]
pub trait ExternalNotificationChannel: fmt::Debug + Send + Sync {
    /// Stable key stored in `notification_preferences.channel`.
    fn channel_key(&self) -> &'static str;
    /// User-facing label for settings UI.
    fn display_name(&self) -> &'static str;
    /// Whether the channel is enabled when no preference row exists.
    fn default_enabled(&self) -> bool {
        false
    }
    /// Deliver a notification message.
    ///
    /// # Errors
    ///
    /// Returns [`ExternalChannelError`] when the provider rejects or fails delivery.
    async fn deliver(
        &self,
        message: &ExternalNotificationMessage,
    ) -> Result<(), ExternalChannelError>;
}

/// Validate a channel key. Mirrors the SQL CHECK constraint
/// `^[a-z][a-z0-9_-]{0,63}$`.
#[must_use]
pub fn is_valid_channel_key(value: &str) -> bool {
    let mut chars = value.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !first.is_ascii_lowercase() {
        return false;
    }
    value.len() <= MAX_CHANNEL_KEY_LEN
        && chars.all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '_' || ch == '-')
}

/// Registry of external notification channels.
#[derive(Clone, Default)]
pub struct ExternalNotificationChannelRegistry {
    channels: BTreeMap<String, Arc<dyn ExternalNotificationChannel>>,
}

impl fmt::Debug for ExternalNotificationChannelRegistry {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ExternalNotificationChannelRegistry")
            .field("channels", &self.channels.keys().collect::<Vec<_>>())
            .finish()
    }
}

impl ExternalNotificationChannelRegistry {
    /// Create an empty registry (zero external adapters by default).
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a channel adapter. Reserved keys and duplicates are rejected.
    ///
    /// # Errors
    ///
    /// Returns [`NotificationError::InvalidInput`] for an invalid channel key,
    /// [`NotificationError::ChannelConflict`] for `in_app` / `auth_mail` or a
    /// duplicate key.
    pub fn register(
        &mut self,
        channel: Arc<dyn ExternalNotificationChannel>,
    ) -> Result<(), NotificationError> {
        let key = channel.channel_key().to_owned();
        if !is_valid_channel_key(&key) {
            return Err(NotificationError::InvalidInput(format!(
                "channel key `{key}` must match ^[a-z][a-z0-9_-]{{0,63}}$"
            )));
        }
        if key == CHANNEL_IN_APP {
            return Err(NotificationError::ChannelConflict(
                "channel key `in_app` is reserved for the built-in in-app channel".to_owned(),
            ));
        }
        if key == RESERVED_AUTH_MAIL_CHANNEL {
            return Err(NotificationError::ChannelConflict(
                "channel key `auth_mail` is reserved for transactional auth mail".to_owned(),
            ));
        }
        if self.channels.contains_key(&key) {
            return Err(NotificationError::ChannelConflict(format!(
                "channel key `{key}` is already registered"
            )));
        }
        self.channels.insert(key, channel);
        Ok(())
    }

    /// Whether a channel key is registered.
    #[must_use]
    pub fn contains(&self, key: &str) -> bool {
        self.channels.contains_key(key)
    }

    /// Registered channel keys in alphabetical order.
    #[must_use]
    pub fn keys(&self) -> Vec<String> {
        self.channels.keys().cloned().collect()
    }

    /// All registered channels in alphabetical key order.
    #[must_use]
    pub fn all(&self) -> Vec<Arc<dyn ExternalNotificationChannel>> {
        self.channels.values().cloned().collect()
    }
}

/// No-op external channel useful in tests and examples.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoopExternalChannel {
    key: &'static str,
    display_name: &'static str,
    default_enabled: bool,
}

impl NoopExternalChannel {
    /// Create a no-op channel with a fixed key/name and default state.
    #[must_use]
    pub const fn new(key: &'static str, display_name: &'static str, default_enabled: bool) -> Self {
        Self {
            key,
            display_name,
            default_enabled,
        }
    }
}

#[async_trait]
impl ExternalNotificationChannel for NoopExternalChannel {
    fn channel_key(&self) -> &'static str {
        self.key
    }

    fn display_name(&self) -> &'static str {
        self.display_name
    }

    fn default_enabled(&self) -> bool {
        self.default_enabled
    }

    async fn deliver(
        &self,
        _message: &ExternalNotificationMessage,
    ) -> Result<(), ExternalChannelError> {
        Ok(())
    }
}

/// Thread-safe recording channel with optional failure injection for tests.
#[derive(Clone)]
pub struct RecordingExternalChannel {
    key: &'static str,
    display_name: &'static str,
    default_enabled: bool,
    fail: Arc<Mutex<Option<String>>>,
    deliveries: Arc<Mutex<Vec<ExternalNotificationMessage>>>,
}

impl fmt::Debug for RecordingExternalChannel {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("RecordingExternalChannel")
            .field("key", &self.key)
            .field("display_name", &self.display_name)
            .field("default_enabled", &self.default_enabled)
            .finish_non_exhaustive()
    }
}

impl RecordingExternalChannel {
    /// Create a recording channel (disabled by default unless set).
    #[must_use]
    pub fn new(key: &'static str, display_name: &'static str, default_enabled: bool) -> Self {
        Self {
            key,
            display_name,
            default_enabled,
            fail: Arc::new(Mutex::new(None)),
            deliveries: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// Make `deliver` fail with the given message.
    pub fn set_failure(&self, message: Option<&str>) {
        *self.fail.lock().unwrap_or_else(PoisonError::into_inner) = message.map(str::to_owned);
    }

    /// Return a snapshot of delivered messages.
    #[must_use]
    pub fn deliveries(&self) -> Vec<ExternalNotificationMessage> {
        self.deliveries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Number of recorded deliveries.
    #[must_use]
    pub fn delivery_count(&self) -> usize {
        self.deliveries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len()
    }
}

#[async_trait]
impl ExternalNotificationChannel for RecordingExternalChannel {
    fn channel_key(&self) -> &'static str {
        self.key
    }

    fn display_name(&self) -> &'static str {
        self.display_name
    }

    fn default_enabled(&self) -> bool {
        self.default_enabled
    }

    async fn deliver(
        &self,
        message: &ExternalNotificationMessage,
    ) -> Result<(), ExternalChannelError> {
        if let Some(message) = self
            .fail
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
        {
            return Err(ExternalChannelError::new(message));
        }
        self.deliveries
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(message.clone());
        Ok(())
    }
}
