//! Errors raised by `kit-oauth`.
//!
//! No variant and no `Display` string may ever contain a raw access token,
//! refresh token, ID token, `client_secret`, or PKCE `code_verifier`.

/// Errors raised by OAuth adapters.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum OAuthProviderError {
    /// The provider could not be reached or the connection was interrupted.
    #[error("oauth provider request failed: {0}")]
    Transport(String),
    /// The provider answered with a body that could not be interpreted.
    #[error("oauth provider returned a malformed response: {0}")]
    InvalidResponse(String),
    /// The resource owner denied the authorization request.
    #[error("oauth provider denied the authorization request")]
    AuthorizationDenied,
    /// The provider rejected the authorization code or refresh token grant.
    #[error("oauth provider rejected the grant")]
    InvalidGrant,
    /// The token endpoint answered with a non-success status.
    #[error("oauth provider token endpoint returned status {status}")]
    TokenEndpoint {
        /// HTTP status returned by the token endpoint.
        status: u16,
        /// Optional OAuth error code, sanitized to `[A-Za-z0-9_-]`.
        code: Option<String>,
    },
    /// The revocation endpoint answered with a non-success status.
    #[error("oauth provider revocation endpoint returned status {status}")]
    RevocationFailed {
        /// HTTP status returned by the revocation endpoint.
        status: u16,
    },
    /// The presented PKCE verifier does not match the recorded challenge.
    #[error("oauth PKCE verifier does not match the challenge")]
    PkceMismatch,
    /// A deterministic failure injected by a test adapter.
    #[error("oauth provider failure injected: {0}")]
    Injected(String),
}

/// RFC 6749 `error` codes that never succeed on retry, because the grant or
/// the client configuration itself is invalid.
const PERMANENT_TOKEN_ERROR_CODES: [&str; 5] = [
    "invalid_grant",
    "invalid_client",
    "unauthorized_client",
    "access_denied",
    "invalid_scope",
];

impl OAuthProviderError {
    /// Whether retrying the same operation can never succeed.
    ///
    /// Only a closed allowlist of RFC 6749 codes is permanent. Transient codes
    /// such as `server_error`, `temporarily_unavailable`, `slow_down`, and
    /// `invalid_request` stay retryable, so a provider hiccup never marks a
    /// connection permanently broken.
    #[must_use]
    pub fn is_permanent(&self) -> bool {
        match self {
            Self::AuthorizationDenied | Self::InvalidGrant | Self::PkceMismatch => true,
            Self::TokenEndpoint {
                code: Some(code), ..
            } => PERMANENT_TOKEN_ERROR_CODES
                .iter()
                .any(|permanent| permanent.eq_ignore_ascii_case(code)),
            Self::Transport(_)
            | Self::InvalidResponse(_)
            | Self::TokenEndpoint { code: None, .. }
            | Self::RevocationFailed { .. }
            | Self::Injected(_) => false,
        }
    }
}

/// Errors raised by [`OAuthConnectionService`](crate::OAuthConnectionService).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum OAuthError {
    /// No adapter is registered for the requested provider slug.
    #[error("oauth provider `{provider}` is not registered")]
    ProviderNotRegistered {
        /// Provider slug that is not registered.
        provider: String,
    },
    /// Underlying adapter error.
    #[error(transparent)]
    Provider(#[from] OAuthProviderError),
    /// Invalid request parameter or domain invariant violation.
    #[error("invalid oauth operation: {0}")]
    InvalidRequest(String),
    /// The redirect URI is not an absolute HTTP(S) URI or not allowed.
    #[error("invalid oauth redirect uri")]
    InvalidRedirectUri,
    /// The post-connection return path is not a safe relative path.
    #[error("invalid oauth return path")]
    InvalidReturnTo,
    /// The requested entity does not exist in this account.
    #[error("{0} not found: {1}")]
    NotFound(&'static str, String),
    /// The state hash was never issued for this account.
    #[error("oauth authorization state is invalid")]
    InvalidState,
    /// The state was already consumed.
    #[error("oauth authorization state was already consumed")]
    StateReplayed,
    /// The state is older than its configured TTL.
    #[error("oauth authorization state has expired")]
    StateExpired,
    /// The state belongs to another user or another provider.
    #[error("oauth authorization state does not match the requesting user or provider")]
    StateMismatch,
    /// The connection was revoked and its tokens were wiped.
    #[error("oauth connection is revoked")]
    Revoked,
    /// Envelope encryption or decryption failure.
    #[error("oauth token encryption error: {0}")]
    Crypto(String),
    /// Database failure.
    #[error("oauth database error: {0}")]
    Database(String),
}

impl From<laravel::Error> for OAuthError {
    fn from(error: laravel::Error) -> Self {
        Self::Database(error.to_string())
    }
}

impl From<crate::crypto::CryptoError> for OAuthError {
    fn from(error: crate::crypto::CryptoError) -> Self {
        Self::Crypto(error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token_endpoint(code: &str) -> OAuthProviderError {
        OAuthProviderError::TokenEndpoint {
            status: 400,
            code: Some(code.to_owned()),
        }
    }

    #[test]
    fn is_permanent_allowlists_rfc6749_codes() {
        for permanent in [
            OAuthProviderError::AuthorizationDenied,
            OAuthProviderError::InvalidGrant,
            OAuthProviderError::PkceMismatch,
            token_endpoint("invalid_grant"),
            token_endpoint("invalid_client"),
            token_endpoint("unauthorized_client"),
            token_endpoint("access_denied"),
            token_endpoint("invalid_scope"),
        ] {
            assert!(permanent.is_permanent(), "{permanent:?} must be permanent");
        }
    }

    #[test]
    fn is_permanent_leaves_transient_codes_retryable() {
        for transient in [
            token_endpoint("server_error"),
            token_endpoint("temporarily_unavailable"),
            token_endpoint("slow_down"),
            token_endpoint("invalid_request"),
            token_endpoint("unknown_future_code"),
            OAuthProviderError::TokenEndpoint {
                status: 500,
                code: None,
            },
            OAuthProviderError::Transport("connection reset".to_owned()),
            OAuthProviderError::InvalidResponse("token response is not JSON".to_owned()),
            OAuthProviderError::RevocationFailed { status: 503 },
            OAuthProviderError::Injected("transient".to_owned()),
        ] {
            assert!(
                !transient.is_permanent(),
                "{transient:?} must stay retryable"
            );
        }
    }
}
