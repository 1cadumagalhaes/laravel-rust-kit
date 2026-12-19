//! Credentials for the GCS JSON API, and for keyless signing.

use async_trait::async_trait;

use crate::error::{GcsError, Result};

/// A source of OAuth 2.0 access tokens for the GCS JSON API.
///
/// `laravel-rust 0.4.0` has no Google credential chain, and this prototype doesn't invent one:
/// the application supplies the source. A production application wires this to Application
/// Default Credentials (the GCE/GKE/Cloud Run metadata server, or an impersonated service
/// account) and refreshes the token before it expires.
#[async_trait]
pub trait AccessTokenSource: Send + Sync + 'static {
    /// Returns a bearer token, refreshing it when necessary.
    async fn access_token(&self) -> Result<String>;
}

/// A fixed bearer token, for tests and short-lived processes.
#[derive(Debug, Clone)]
pub struct StaticToken(String);

impl StaticToken {
    /// Wraps an already-issued token.
    pub fn new(token: impl Into<String>) -> Self {
        Self(token.into())
    }
}

#[async_trait]
impl AccessTokenSource for StaticToken {
    async fn access_token(&self) -> Result<String> {
        if self.0.is_empty() {
            return Err(GcsError::Unauthorized("the static access token is empty".into()));
        }
        Ok(self.0.clone())
    }
}
