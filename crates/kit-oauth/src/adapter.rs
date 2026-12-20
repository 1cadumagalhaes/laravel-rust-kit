//! OAuth 2.0 connection adapters.
//!
//! [`OAuthConnectionProvider`] is intentionally narrow: it builds an
//! authorization URL, redeems a code, refreshes a grant, and revokes a token.
//! It is **not** a business API client: nothing here reads mail, files, or any
//! other provider resource. Adapters are registered in
//! [`OAuthProviderRegistry`] and injected into
//! [`OAuthConnectionService`](crate::OAuthConnectionService).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use kit_core::i18n::IsoDateTime;
use serde_json::Value;
use url::Url;

use crate::crypto::{SecretString, verify_pkce_s256};
use crate::error::OAuthProviderError;

/// Default connect and request timeout for the standard adapter.
pub const DEFAULT_HTTP_TIMEOUT: Duration = Duration::from_secs(10);

/// Hard cap on a provider response body: 1 MiB, far above any RFC 6749 token,
/// userinfo, or error payload, so a hostile or broken endpoint cannot exhaust
/// memory before the body is rejected.
pub const MAX_RESPONSE_BODY_BYTES: usize = 1_048_576;

/// An authorization request handed to an adapter.
#[derive(Debug, Clone)]
pub struct AuthorizationRequest<'a> {
    /// Opaque CSRF state the adapter must echo back.
    pub state: &'a str,
    /// Absolute redirect URI registered with the provider.
    pub redirect_uri: &'a str,
    /// Scopes to request.
    pub scopes: &'a [String],
    /// PKCE `S256` challenge, when the provider supports PKCE.
    pub code_challenge: Option<&'a str>,
}

/// A code-redemption request handed to an adapter.
#[derive(Debug, Clone)]
pub struct TokenExchangeRequest<'a> {
    /// Authorization code returned by the provider.
    pub code: &'a SecretString,
    /// PKCE verifier matching the challenge sent during authorization.
    pub code_verifier: Option<&'a SecretString>,
    /// The same absolute redirect URI used in the authorization request.
    pub redirect_uri: &'a str,
}

/// A refresh-grant request handed to an adapter.
#[derive(Debug, Clone)]
pub struct RefreshTokenRequest<'a> {
    /// Refresh token previously issued by the provider.
    pub refresh_token: &'a SecretString,
}

/// A revocation request handed to an adapter (RFC 7009).
#[derive(Debug, Clone)]
pub struct RevokeTokenRequest<'a> {
    /// Token to revoke.
    pub token: &'a SecretString,
    /// RFC 7009 hint, `access_token` or `refresh_token`.
    pub token_type_hint: &'a str,
}

/// A token set returned by an adapter.
///
/// `Debug` redacts every secret.
#[derive(Clone)]
pub struct OAuthTokenResponse {
    /// Access token.
    pub access_token: SecretString,
    /// Refresh token, when the provider rotates or issues one.
    pub refresh_token: Option<SecretString>,
    /// OpenID Connect ID token, when requested.
    pub id_token: Option<SecretString>,
    /// Token type, normally `Bearer`.
    pub token_type: String,
    /// Scopes actually granted.
    pub scopes: Vec<String>,
    /// Absolute access-token expiry, when the provider reports `expires_in`.
    pub access_token_expires_at: Option<IsoDateTime>,
    /// Stable provider-side account identifier.
    pub provider_account_id: Option<String>,
    /// Human-readable provider account label.
    pub provider_account_label: Option<String>,
}

impl fmt::Debug for OAuthTokenResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OAuthTokenResponse")
            .field("access_token", &"[redacted]")
            .field(
                "refresh_token",
                &self.refresh_token.as_ref().map(|_| "[redacted]"),
            )
            .field("id_token", &self.id_token.as_ref().map(|_| "[redacted]"))
            .field("token_type", &self.token_type)
            .field("scopes", &self.scopes)
            .field("access_token_expires_at", &self.access_token_expires_at)
            .field("provider_account_id", &self.provider_account_id)
            .field("provider_account_label", &self.provider_account_label)
            .finish()
    }
}

impl OAuthTokenResponse {
    /// Wrap a raw access token with conservative defaults.
    #[must_use]
    pub fn new(access_token: SecretString) -> Self {
        Self {
            access_token,
            refresh_token: None,
            id_token: None,
            token_type: "Bearer".to_owned(),
            scopes: Vec::new(),
            access_token_expires_at: None,
            provider_account_id: None,
            provider_account_label: None,
        }
    }
}

/// One external OAuth 2.0 account-connection adapter.
///
/// Implementations must never log, print, or return token values, client
/// secrets, or PKCE verifiers inside error messages.
#[async_trait]
pub trait OAuthConnectionProvider: Send + Sync {
    /// Canonical provider slug, such as `github`.
    fn provider_id(&self) -> &str;

    /// Human-readable provider name for the settings page.
    fn display_name(&self) -> &str;

    /// Scopes requested when the caller names none.
    fn default_scopes(&self) -> &[String];

    /// Whether the provider supports RFC 7636 PKCE.
    fn supports_pkce(&self) -> bool;

    /// Whether the provider supports RFC 7009 token revocation.
    fn supports_revocation(&self) -> bool;

    /// Build the provider authorization URL.
    ///
    /// # Errors
    ///
    /// Returns [`OAuthProviderError`] when the request cannot be encoded.
    fn build_authorization_url(
        &self,
        request: &AuthorizationRequest<'_>,
    ) -> Result<String, OAuthProviderError>;

    /// Redeem an authorization code for a token set.
    ///
    /// # Errors
    ///
    /// Returns [`OAuthProviderError`] when the provider rejects or fails the
    /// exchange.
    async fn exchange_code(
        &self,
        request: &TokenExchangeRequest<'_>,
    ) -> Result<OAuthTokenResponse, OAuthProviderError>;

    /// Redeem a refresh token for a rotated token set.
    ///
    /// # Errors
    ///
    /// Returns [`OAuthProviderError`] when the provider rejects or fails the
    /// refresh.
    async fn refresh_token(
        &self,
        request: &RefreshTokenRequest<'_>,
    ) -> Result<OAuthTokenResponse, OAuthProviderError>;

    /// Revoke a token at the provider.
    ///
    /// # Errors
    ///
    /// Returns [`OAuthProviderError`] when the provider rejects or fails the
    /// revocation.
    async fn revoke_token(
        &self,
        request: &RevokeTokenRequest<'_>,
    ) -> Result<(), OAuthProviderError>;
}

/// Configuration for [`StandardOAuth2Provider`].
#[derive(Clone)]
pub struct StandardOAuth2Config {
    /// Canonical provider slug.
    pub provider_id: String,
    /// Human-readable provider name.
    pub display_name: String,
    /// OAuth client id.
    pub client_id: String,
    /// OAuth client secret, redacted by `Debug` and zeroized on drop.
    pub client_secret: SecretString,
    /// Authorization endpoint.
    pub authorization_endpoint: String,
    /// Token endpoint.
    pub token_endpoint: String,
    /// Optional RFC 7009 revocation endpoint.
    pub revocation_endpoint: Option<String>,
    /// Optional userinfo endpoint used to learn the provider account id.
    pub userinfo_endpoint: Option<String>,
    /// Default scopes.
    pub default_scopes: Vec<String>,
    /// Whether to send an RFC 7636 PKCE challenge.
    pub supports_pkce: bool,
    /// Connect and request timeout.
    pub timeout: Duration,
}

impl fmt::Debug for StandardOAuth2Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StandardOAuth2Config")
            .field("provider_id", &self.provider_id)
            .field("display_name", &self.display_name)
            .field("client_id", &self.client_id)
            .field("client_secret", &"[redacted]")
            .field("authorization_endpoint", &self.authorization_endpoint)
            .field("token_endpoint", &self.token_endpoint)
            .field("revocation_endpoint", &self.revocation_endpoint)
            .field("userinfo_endpoint", &self.userinfo_endpoint)
            .field("default_scopes", &self.default_scopes)
            .field("supports_pkce", &self.supports_pkce)
            .field("timeout", &self.timeout)
            .finish()
    }
}

impl StandardOAuth2Config {
    /// Build a minimal configuration for an authorization-code provider.
    #[must_use]
    pub fn new(
        provider_id: impl Into<String>,
        display_name: impl Into<String>,
        client_id: impl Into<String>,
        client_secret: SecretString,
        authorization_endpoint: impl Into<String>,
        token_endpoint: impl Into<String>,
    ) -> Self {
        Self {
            provider_id: provider_id.into(),
            display_name: display_name.into(),
            client_id: client_id.into(),
            client_secret,
            authorization_endpoint: authorization_endpoint.into(),
            token_endpoint: token_endpoint.into(),
            revocation_endpoint: None,
            userinfo_endpoint: None,
            default_scopes: Vec::new(),
            supports_pkce: true,
            timeout: DEFAULT_HTTP_TIMEOUT,
        }
    }

    /// Set the default scopes.
    #[must_use]
    pub fn with_default_scopes(mut self, scopes: Vec<String>) -> Self {
        self.default_scopes = scopes;
        self
    }

    /// Set the RFC 7009 revocation endpoint.
    #[must_use]
    pub fn with_revocation_endpoint(mut self, endpoint: impl Into<String>) -> Self {
        self.revocation_endpoint = Some(endpoint.into());
        self
    }

    /// Set the userinfo endpoint used to resolve the provider account id.
    #[must_use]
    pub fn with_userinfo_endpoint(mut self, endpoint: impl Into<String>) -> Self {
        self.userinfo_endpoint = Some(endpoint.into());
        self
    }

    /// Disable PKCE for providers that reject it.
    #[must_use]
    pub fn without_pkce(mut self) -> Self {
        self.supports_pkce = false;
        self
    }

    /// Override the connect and request timeout.
    #[must_use]
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }
}

/// A standard, pure-Rust OAuth 2.0 authorization-code adapter.
///
/// Implements RFC 6749 code and refresh grants, RFC 7636 PKCE `S256`, RFC 7009
/// revocation, and an optional userinfo lookup for the provider account id.
/// `Debug` redacts the client secret, and no error string echoes a token, a
/// secret, or a verifier.
pub struct StandardOAuth2Provider {
    config: StandardOAuth2Config,
    http: reqwest::Client,
}

impl fmt::Debug for StandardOAuth2Provider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StandardOAuth2Provider")
            .field("config", &self.config)
            .finish()
    }
}

impl StandardOAuth2Provider {
    /// Validate `config` and build the adapter.
    ///
    /// No network request is made until an operation runs.
    ///
    /// # Errors
    ///
    /// Returns [`OAuthProviderError::InvalidResponse`] when the configuration
    /// is unusable, such as an empty client id or a non-HTTP endpoint.
    pub fn new(config: StandardOAuth2Config) -> Result<Self, OAuthProviderError> {
        validate_config(&config)?;
        let http = reqwest::Client::builder()
            .timeout(config.timeout)
            .connect_timeout(config.timeout.min(DEFAULT_HTTP_TIMEOUT))
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|error| {
                OAuthProviderError::InvalidResponse(format!(
                    "failed to build the oauth HTTP client: {}",
                    redact_secret(&error.to_string(), config.client_secret.expose_secret())
                ))
            })?;
        Ok(Self { config, http })
    }

    /// The validated adapter configuration.
    #[must_use]
    pub const fn config(&self) -> &StandardOAuth2Config {
        &self.config
    }

    async fn post_form(
        &self,
        endpoint: &str,
        form: &[(&str, String)],
    ) -> Result<(u16, Vec<u8>), OAuthProviderError> {
        let pairs: Vec<(&str, &str)> = form
            .iter()
            .map(|(key, value)| (*key, value.as_str()))
            .collect();
        let body = url::form_urlencoded::Serializer::new(String::new())
            .extend_pairs(pairs.iter().map(|(key, value)| (key, value)))
            .finish();
        let mut response = self
            .http
            .post(endpoint)
            .header(reqwest::header::ACCEPT, "application/json")
            .header(
                reqwest::header::CONTENT_TYPE,
                "application/x-www-form-urlencoded",
            )
            .body(body)
            .send()
            .await
            .map_err(|error| {
                OAuthProviderError::Transport(redact_secret(
                    &error.to_string(),
                    self.config.client_secret.expose_secret(),
                ))
            })?;
        let status = response.status().as_u16();
        let bytes = read_body_capped(&mut response, &self.config.client_secret).await?;
        Ok((status, bytes))
    }

    async fn token_request(
        &self,
        form: &[(&str, String)],
    ) -> Result<OAuthTokenResponse, OAuthProviderError> {
        let (status, body) = self.post_form(&self.config.token_endpoint, form).await?;
        let parsed: Option<Value> = serde_json::from_slice(&body).ok();
        if !(200..300).contains(&status) {
            let code = parsed
                .as_ref()
                .and_then(|value| value.get("error"))
                .and_then(Value::as_str)
                .and_then(sanitize_code);
            if code.as_deref() == Some("invalid_grant") {
                return Err(OAuthProviderError::InvalidGrant);
            }
            if code.as_deref() == Some("access_denied") {
                return Err(OAuthProviderError::AuthorizationDenied);
            }
            return Err(OAuthProviderError::TokenEndpoint { status, code });
        }
        let value = parsed.ok_or_else(|| {
            OAuthProviderError::InvalidResponse("token response is not JSON".to_owned())
        })?;
        self.token_response_from_json(&value).await
    }

    async fn token_response_from_json(
        &self,
        value: &Value,
    ) -> Result<OAuthTokenResponse, OAuthProviderError> {
        let access_token = value
            .get("access_token")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|token| !token.is_empty())
            .ok_or_else(|| {
                OAuthProviderError::InvalidResponse("token response has no access_token".to_owned())
            })?;

        let mut response = OAuthTokenResponse::new(SecretString::new(access_token));
        response.refresh_token = optional_secret(value, "refresh_token");
        response.id_token = optional_secret(value, "id_token");
        if let Some(token_type) = value.get("token_type").and_then(Value::as_str) {
            let trimmed = token_type.trim();
            if !trimmed.is_empty() {
                response.token_type = trimmed.to_owned();
            }
        }
        response.scopes = value
            .get("scope")
            .and_then(Value::as_str)
            .map(|scope| {
                scope
                    .split_whitespace()
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        response.access_token_expires_at = value
            .get("expires_in")
            .and_then(value_as_u64)
            .and_then(expiry_after);

        response.provider_account_id = value
            .get("sub")
            .or_else(|| value.get("account_id"))
            .and_then(value_as_account_id);
        if let Some(label) = value.get("account_label").and_then(Value::as_str) {
            response.provider_account_label = Some(label.to_owned());
        }

        if response.provider_account_id.is_none()
            && let Some(endpoint) = self.config.userinfo_endpoint.as_deref()
        {
            let (id, label) = self
                .fetch_userinfo(endpoint, &response.access_token)
                .await?;
            response.provider_account_id = Some(id);
            if response.provider_account_label.is_none() {
                response.provider_account_label = label;
            }
        }

        Ok(response)
    }

    async fn fetch_userinfo(
        &self,
        endpoint: &str,
        access_token: &SecretString,
    ) -> Result<(String, Option<String>), OAuthProviderError> {
        let mut response = self
            .http
            .get(endpoint)
            .header(reqwest::header::ACCEPT, "application/json")
            .bearer_auth(access_token.expose_secret())
            .send()
            .await
            .map_err(|error| {
                OAuthProviderError::Transport(redact_secret(
                    &error.to_string(),
                    self.config.client_secret.expose_secret(),
                ))
            })?;
        let status = response.status().as_u16();
        if !(200..300).contains(&status) {
            return Err(OAuthProviderError::TokenEndpoint { status, code: None });
        }
        let body = read_body_capped(&mut response, &self.config.client_secret).await?;
        let value: Value = serde_json::from_slice(&body).map_err(|_| {
            OAuthProviderError::InvalidResponse("userinfo response is not JSON".to_owned())
        })?;
        let id = value
            .get("sub")
            .or_else(|| value.get("id"))
            .or_else(|| value.get("user_id"))
            .and_then(value_as_account_id)
            .ok_or_else(|| {
                OAuthProviderError::InvalidResponse(
                    "userinfo response has no account identifier".to_owned(),
                )
            })?;
        let label = value
            .get("name")
            .or_else(|| value.get("login"))
            .or_else(|| value.get("email"))
            .or_else(|| value.get("username"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|label| !label.is_empty())
            .map(str::to_owned);
        Ok((id, label))
    }
}

#[async_trait]
impl OAuthConnectionProvider for StandardOAuth2Provider {
    fn provider_id(&self) -> &str {
        &self.config.provider_id
    }

    fn display_name(&self) -> &str {
        &self.config.display_name
    }

    fn default_scopes(&self) -> &[String] {
        &self.config.default_scopes
    }

    fn supports_pkce(&self) -> bool {
        self.config.supports_pkce
    }

    fn supports_revocation(&self) -> bool {
        self.config.revocation_endpoint.is_some()
    }

    fn build_authorization_url(
        &self,
        request: &AuthorizationRequest<'_>,
    ) -> Result<String, OAuthProviderError> {
        let mut url = Url::parse(&self.config.authorization_endpoint).map_err(|_| {
            OAuthProviderError::InvalidResponse(
                "authorization endpoint is not a valid URL".to_owned(),
            )
        })?;
        {
            let mut query = url.query_pairs_mut();
            query
                .append_pair("response_type", "code")
                .append_pair("client_id", &self.config.client_id)
                .append_pair("redirect_uri", request.redirect_uri)
                .append_pair("state", request.state);
            if !request.scopes.is_empty() {
                query.append_pair("scope", &request.scopes.join(" "));
            }
            if let Some(challenge) = request.code_challenge {
                query
                    .append_pair("code_challenge", challenge)
                    .append_pair("code_challenge_method", "S256");
            }
        }
        Ok(url.to_string())
    }

    async fn exchange_code(
        &self,
        request: &TokenExchangeRequest<'_>,
    ) -> Result<OAuthTokenResponse, OAuthProviderError> {
        let mut form = vec![
            ("grant_type", "authorization_code".to_owned()),
            ("code", request.code.expose_secret().to_owned()),
            ("redirect_uri", request.redirect_uri.to_owned()),
            ("client_id", self.config.client_id.clone()),
            (
                "client_secret",
                self.config.client_secret.expose_secret().to_owned(),
            ),
        ];
        if let Some(verifier) = request.code_verifier {
            form.push(("code_verifier", verifier.expose_secret().to_owned()));
        }
        self.token_request(&form).await
    }

    async fn refresh_token(
        &self,
        request: &RefreshTokenRequest<'_>,
    ) -> Result<OAuthTokenResponse, OAuthProviderError> {
        let form = vec![
            ("grant_type", "refresh_token".to_owned()),
            (
                "refresh_token",
                request.refresh_token.expose_secret().to_owned(),
            ),
            ("client_id", self.config.client_id.clone()),
            (
                "client_secret",
                self.config.client_secret.expose_secret().to_owned(),
            ),
        ];
        self.token_request(&form).await
    }

    async fn revoke_token(
        &self,
        request: &RevokeTokenRequest<'_>,
    ) -> Result<(), OAuthProviderError> {
        let Some(endpoint) = self.config.revocation_endpoint.as_deref() else {
            return Ok(());
        };
        let form = vec![
            ("token", request.token.expose_secret().to_owned()),
            ("token_type_hint", request.token_type_hint.to_owned()),
            ("client_id", self.config.client_id.clone()),
            (
                "client_secret",
                self.config.client_secret.expose_secret().to_owned(),
            ),
        ];
        let (status, _body) = self.post_form(endpoint, &form).await?;
        if (200..300).contains(&status) {
            Ok(())
        } else {
            Err(OAuthProviderError::RevocationFailed { status })
        }
    }
}

fn validate_config(config: &StandardOAuth2Config) -> Result<(), OAuthProviderError> {
    if config.provider_id.trim().is_empty() {
        return Err(OAuthProviderError::InvalidResponse(
            "oauth provider id is required".to_owned(),
        ));
    }
    if config.client_id.trim().is_empty() {
        return Err(OAuthProviderError::InvalidResponse(
            "oauth client id is required".to_owned(),
        ));
    }
    for (label, endpoint) in [
        ("authorization", Some(&config.authorization_endpoint)),
        ("token", Some(&config.token_endpoint)),
        ("revocation", config.revocation_endpoint.as_ref()),
        ("userinfo", config.userinfo_endpoint.as_ref()),
    ] {
        let Some(endpoint) = endpoint else {
            continue;
        };
        let Ok(url) = Url::parse(endpoint) else {
            return Err(OAuthProviderError::InvalidResponse(format!(
                "{label} endpoint is not a valid URL"
            )));
        };
        if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
            return Err(OAuthProviderError::InvalidResponse(format!(
                "{label} endpoint must be an absolute HTTP(S) URL"
            )));
        }
    }
    Ok(())
}

fn optional_secret(value: &Value, key: &str) -> Option<SecretString> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|token| !token.is_empty())
        .map(SecretString::new)
}

fn value_as_u64(value: &Value) -> Option<u64> {
    match value {
        Value::Number(number) => number.as_u64(),
        Value::String(text) => text.trim().parse::<u64>().ok(),
        _ => None,
    }
}

fn value_as_account_id(value: &Value) -> Option<String> {
    let text = match value {
        Value::String(text) => text.trim().to_owned(),
        Value::Number(number) => number.to_string(),
        _ => return None,
    };
    if text.is_empty() || text.chars().count() > 255 {
        None
    } else {
        Some(text)
    }
}

fn expiry_after(seconds: u64) -> Option<IsoDateTime> {
    let seconds = i64::try_from(seconds).ok()?;
    jiff::Timestamp::now()
        .checked_add(jiff::SignedDuration::from_secs(seconds))
        .ok()
        .map(IsoDateTime::from_timestamp)
}

/// Read a provider response body, refusing anything above
/// [`MAX_RESPONSE_BODY_BYTES`].
///
/// The declared `Content-Length` is checked first so an oversized body is
/// rejected before a single byte is read, and every streamed chunk is counted
/// so a chunked response cannot bypass the cap.
async fn read_body_capped(
    response: &mut reqwest::Response,
    client_secret: &SecretString,
) -> Result<Vec<u8>, OAuthProviderError> {
    let over_cap = OAuthProviderError::InvalidResponse(format!(
        "oauth provider response body exceeds {MAX_RESPONSE_BODY_BYTES} bytes"
    ));
    if response
        .content_length()
        .is_some_and(|len| len > u64::try_from(MAX_RESPONSE_BODY_BYTES).unwrap_or(u64::MAX))
    {
        return Err(over_cap);
    }

    let mut body: Vec<u8> = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|error| {
        OAuthProviderError::Transport(redact_secret(
            &error.to_string(),
            client_secret.expose_secret(),
        ))
    })? {
        if body.len().saturating_add(chunk.len()) > MAX_RESPONSE_BODY_BYTES {
            return Err(over_cap);
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

fn sanitize_code(code: &str) -> Option<String> {
    let trimmed: String = code
        .trim()
        .chars()
        .take(64)
        .filter(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-'))
        .collect();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

fn redact_secret(message: &str, secret: &str) -> String {
    if secret.is_empty() || !message.contains(secret) {
        return message.to_owned();
    }
    message.replace(secret, "[redacted]")
}

/// A deterministic, in-memory OAuth provider for tests and local development.
///
/// It validates PKCE `S256`, issues and rotates tokens, records revocations, and
/// can inject transient or permanent failures.
#[derive(Debug, Clone)]
pub struct FakeOAuthProvider {
    provider_id: String,
    display_name: String,
    default_scopes: Vec<String>,
    supports_pkce: bool,
    supports_revocation: bool,
    state: Arc<Mutex<FakeState>>,
}

#[derive(Debug, Default)]
struct FakeState {
    counter: u64,
    codes: HashMap<String, FakeCode>,
    refresh_tokens: HashMap<String, FakeRefreshGrant>,
    revoked: BTreeSet<String>,
    fail_next_exchange: bool,
    fail_next_refresh: bool,
    permanent_refresh_failure: bool,
    omit_next_refresh_token: bool,
}

#[derive(Debug, Clone)]
struct FakeCode {
    challenge: Option<String>,
    provider_account_id: String,
    provider_account_label: Option<String>,
    scopes: Vec<String>,
}

#[derive(Debug, Clone)]
struct FakeRefreshGrant {
    provider_account_id: String,
    provider_account_label: Option<String>,
    scopes: Vec<String>,
}

impl FakeOAuthProvider {
    /// Build a deterministic provider with the canonical slug `provider_id`.
    #[must_use]
    pub fn new(provider_id: impl Into<String>) -> Self {
        let provider_id = provider_id.into();
        let display_name = format!("Fake {}", provider_id.to_uppercase());
        Self {
            provider_id,
            display_name,
            default_scopes: vec!["read".to_owned()],
            supports_pkce: true,
            supports_revocation: true,
            state: Arc::new(Mutex::new(FakeState::default())),
        }
    }

    /// Set the default scopes returned by [`OAuthConnectionProvider::default_scopes`].
    #[must_use]
    pub fn with_default_scopes(mut self, scopes: Vec<String>) -> Self {
        self.default_scopes = scopes;
        self
    }

    /// Mark the provider as not supporting PKCE.
    #[must_use]
    pub fn without_pkce(mut self) -> Self {
        self.supports_pkce = false;
        self
    }

    /// Mark the provider as not supporting RFC 7009 revocation.
    #[must_use]
    pub fn without_revocation(mut self) -> Self {
        self.supports_revocation = false;
        self
    }

    /// Issue an authorization code that accepts any verifier.
    #[must_use]
    pub fn issue_code(&self) -> String {
        self.issue_code_with(Some("account-1"), None, &["read".to_owned()])
    }

    /// Issue a code bound to a PKCE challenge.
    #[must_use]
    pub fn issue_code_for_challenge(&self, challenge: &str) -> String {
        self.issue_code_with(Some("account-1"), Some(challenge), &["read".to_owned()])
    }

    /// Issue a code for a specific provider account and scopes.
    #[must_use]
    pub fn issue_code_with(
        &self,
        provider_account_id: Option<&str>,
        challenge: Option<&str>,
        scopes: &[String],
    ) -> String {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.counter += 1;
        let counter = state.counter;
        let code = format!("fake-code-{counter}");
        state.codes.insert(
            code.clone(),
            FakeCode {
                challenge: challenge.map(str::to_owned),
                provider_account_id: provider_account_id
                    .map(str::to_owned)
                    .unwrap_or_else(|| format!("fake-{}-account", self.provider_id)),
                provider_account_label: Some("Fake Account".to_owned()),
                scopes: scopes.to_vec(),
            },
        );
        code
    }

    /// Make the next code exchange fail with a transient transport error.
    pub fn inject_exchange_failure(&self) {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .fail_next_exchange = true;
    }

    /// Make the next refresh fail with a transient transport error.
    pub fn inject_refresh_failure(&self) {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .fail_next_refresh = true;
    }

    /// Make every refresh fail with `invalid_grant`.
    pub fn inject_permanent_refresh_failure(&self) {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .permanent_refresh_failure = true;
    }

    /// Clear every injected failure.
    pub fn clear_failures(&self) {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state.fail_next_exchange = false;
        state.fail_next_refresh = false;
        state.permanent_refresh_failure = false;
    }

    /// Make the next successful refresh omit `refresh_token`, the way providers
    /// that do not rotate refresh tokens answer.
    pub fn omit_refresh_token_on_next_refresh(&self) {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .omit_next_refresh_token = true;
    }

    /// Tokens revoked through the adapter, in insertion order.
    #[must_use]
    pub fn revoked_tokens(&self) -> Vec<String> {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .revoked
            .iter()
            .cloned()
            .collect()
    }

    /// Number of codes still unredeemed.
    #[must_use]
    pub fn pending_codes(&self) -> usize {
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .codes
            .len()
    }

    fn issue_response(&self, grant: &FakeRefreshGrant, counter: u64) -> OAuthTokenResponse {
        let mut response = OAuthTokenResponse::new(SecretString::new(format!(
            "fake-access-{}-{counter}",
            self.provider_id
        )));
        response.refresh_token = Some(SecretString::new(format!(
            "fake-refresh-{}-{counter}",
            self.provider_id
        )));
        response.id_token = Some(SecretString::new(format!(
            "fake-id-{}-{counter}",
            self.provider_id
        )));
        response.token_type = "Bearer".to_owned();
        response.scopes = grant.scopes.clone();
        response.access_token_expires_at = expiry_after(3600);
        response.provider_account_id = Some(grant.provider_account_id.clone());
        response.provider_account_label = grant.provider_account_label.clone();
        response
    }
}

#[async_trait]
impl OAuthConnectionProvider for FakeOAuthProvider {
    fn provider_id(&self) -> &str {
        &self.provider_id
    }

    fn display_name(&self) -> &str {
        &self.display_name
    }

    fn default_scopes(&self) -> &[String] {
        &self.default_scopes
    }

    fn supports_pkce(&self) -> bool {
        self.supports_pkce
    }

    fn supports_revocation(&self) -> bool {
        self.supports_revocation
    }

    fn build_authorization_url(
        &self,
        request: &AuthorizationRequest<'_>,
    ) -> Result<String, OAuthProviderError> {
        let mut url = Url::parse(&format!(
            "https://fake-oauth.invalid/{}/authorize",
            self.provider_id
        ))
        .map_err(|_| {
            OAuthProviderError::InvalidResponse("fake authorization endpoint is invalid".to_owned())
        })?;
        {
            let mut query = url.query_pairs_mut();
            query
                .append_pair("response_type", "code")
                .append_pair("state", request.state)
                .append_pair("redirect_uri", request.redirect_uri);
            if !request.scopes.is_empty() {
                query.append_pair("scope", &request.scopes.join(" "));
            }
            if let Some(challenge) = request.code_challenge {
                query
                    .append_pair("code_challenge", challenge)
                    .append_pair("code_challenge_method", "S256");
            }
        }
        Ok(url.to_string())
    }

    async fn exchange_code(
        &self,
        request: &TokenExchangeRequest<'_>,
    ) -> Result<OAuthTokenResponse, OAuthProviderError> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if state.fail_next_exchange {
            state.fail_next_exchange = false;
            return Err(OAuthProviderError::Injected(
                "code exchange transport failure".to_owned(),
            ));
        }
        let Some(code) = state.codes.remove(request.code.expose_secret()) else {
            return Err(OAuthProviderError::InvalidGrant);
        };
        if let Some(challenge) = code.challenge.as_deref() {
            let Some(verifier) = request.code_verifier else {
                return Err(OAuthProviderError::PkceMismatch);
            };
            if !verify_pkce_s256(verifier.expose_secret(), challenge) {
                return Err(OAuthProviderError::PkceMismatch);
            }
        }
        state.counter += 1;
        let counter = state.counter;
        let grant = FakeRefreshGrant {
            provider_account_id: code.provider_account_id,
            provider_account_label: code.provider_account_label,
            scopes: code.scopes,
        };
        let response = self.issue_response(&grant, counter);
        if let Some(refresh) = response.refresh_token.as_ref() {
            state
                .refresh_tokens
                .insert(refresh.expose_secret().to_owned(), grant);
        }
        Ok(response)
    }

    async fn refresh_token(
        &self,
        request: &RefreshTokenRequest<'_>,
    ) -> Result<OAuthTokenResponse, OAuthProviderError> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if state.fail_next_refresh {
            state.fail_next_refresh = false;
            return Err(OAuthProviderError::Injected(
                "refresh transport failure".to_owned(),
            ));
        }
        if state.permanent_refresh_failure {
            return Err(OAuthProviderError::InvalidGrant);
        }
        let Some(grant) = state
            .refresh_tokens
            .remove(request.refresh_token.expose_secret())
        else {
            return Err(OAuthProviderError::InvalidGrant);
        };
        let omit_refresh_token = state.omit_next_refresh_token;
        state.omit_next_refresh_token = false;
        state.counter += 1;
        let counter = state.counter;
        let mut response = self.issue_response(&grant, counter);
        if omit_refresh_token {
            response.refresh_token = None;
        } else if let Some(refresh) = response.refresh_token.as_ref() {
            state
                .refresh_tokens
                .insert(refresh.expose_secret().to_owned(), grant);
        }
        Ok(response)
    }

    async fn revoke_token(
        &self,
        request: &RevokeTokenRequest<'_>,
    ) -> Result<(), OAuthProviderError> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        state
            .revoked
            .insert(request.token.expose_secret().to_owned());
        state.refresh_tokens.remove(request.token.expose_secret());
        Ok(())
    }
}

/// The adapters registered for this application, keyed by provider slug.
#[derive(Clone, Default)]
pub struct OAuthProviderRegistry {
    providers: BTreeMap<String, Arc<dyn OAuthConnectionProvider>>,
}

impl fmt::Debug for OAuthProviderRegistry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OAuthProviderRegistry")
            .field("provider_ids", &self.providers.keys().collect::<Vec<_>>())
            .finish()
    }
}

impl OAuthProviderRegistry {
    /// An empty registry.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Register `provider`, replacing any adapter with the same slug.
    pub fn register(&mut self, provider: Arc<dyn OAuthConnectionProvider>) -> &mut Self {
        self.providers
            .insert(provider.provider_id().to_owned(), provider);
        self
    }

    /// Look up an adapter by slug.
    #[must_use]
    pub fn get(&self, provider_id: &str) -> Option<Arc<dyn OAuthConnectionProvider>> {
        self.providers.get(provider_id).cloned()
    }

    /// Whether an adapter is registered for `provider_id`.
    #[must_use]
    pub fn contains(&self, provider_id: &str) -> bool {
        self.providers.contains_key(provider_id)
    }

    /// Registered provider slugs in ascending order.
    #[must_use]
    pub fn ids(&self) -> Vec<String> {
        self.providers.keys().cloned().collect()
    }

    /// All registered adapters in ascending slug order.
    #[must_use]
    pub fn all(&self) -> Vec<Arc<dyn OAuthConnectionProvider>> {
        self.providers.values().cloned().collect()
    }

    /// Number of registered adapters.
    #[must_use]
    pub fn len(&self) -> usize {
        self.providers.len()
    }

    /// Whether no adapter is registered.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.providers.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crypto::generate_pkce_pair;

    #[test]
    fn registry_is_slug_ordered_and_debug_shows_ids_only() {
        let mut registry = OAuthProviderRegistry::new();
        assert!(registry.is_empty());
        registry.register(Arc::new(FakeOAuthProvider::new("zeta")));
        registry.register(Arc::new(FakeOAuthProvider::new("alpha")));
        assert_eq!(registry.len(), 2);
        assert_eq!(registry.ids(), vec!["alpha".to_owned(), "zeta".to_owned()]);
        assert!(registry.contains("alpha"));
        assert!(registry.get("missing").is_none());
        assert_eq!(registry.all().len(), 2);
        let debug = format!("{registry:?}");
        assert!(debug.contains("alpha"), "{debug}");
        assert!(!debug.contains("fake-access"), "{debug}");
    }

    #[tokio::test]
    async fn oversized_provider_body_is_rejected_by_length_and_by_streaming() {
        // Declared `Content-Length` above the cap: rejected before reading.
        let url = spawn_raw_response(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 1048577\r\nConnection: close\r\n\r\n",
            false,
        )
        .await;
        let mut response = reqwest::Client::new()
            .get(&url)
            .send()
            .await
            .expect("declared-length response");
        let error = read_body_capped(&mut response, &SecretString::new("client-secret"))
            .await
            .expect_err("declared oversize must fail");
        assert!(matches!(error, OAuthProviderError::InvalidResponse(_)));
        assert!(error.to_string().contains("1048576"), "{error}");
        assert!(!error.to_string().contains("client-secret"), "{error}");

        // Chunked response with no `Content-Length`: the streaming counter caps
        // it even though the declared length is unknown.
        let url = spawn_raw_response(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n",
            true,
        )
        .await;
        let mut response = reqwest::Client::new()
            .get(&url)
            .send()
            .await
            .expect("chunked response");
        assert!(
            response.content_length().is_none(),
            "the chunked case must not declare a length"
        );
        let error = read_body_capped(&mut response, &SecretString::new("client-secret"))
            .await
            .expect_err("streamed oversize must fail");
        assert!(matches!(error, OAuthProviderError::InvalidResponse(_)));
        assert!(error.to_string().contains("1048576"), "{error}");
    }

    /// Serve one raw HTTP response, chunked when `chunked`, on an ephemeral
    /// loopback port. Write failures are ignored: the client is expected to
    /// hang up as soon as the cap is exceeded.
    async fn spawn_raw_response(head: &'static str, chunked: bool) -> String {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

        let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
            .await
            .expect("bind loopback");
        let addr = listener.local_addr().expect("loopback addr");
        tokio::spawn(async move {
            let Ok((mut socket, _)) = listener.accept().await else {
                return;
            };
            let mut request = [0_u8; 2048];
            let _ = socket.read(&mut request).await;
            if socket.write_all(head.as_bytes()).await.is_err() {
                return;
            }
            if chunked {
                let payload = vec![b'a'; 65_536];
                for _ in 0..32_u32 {
                    let frame = format!("{:x}\r\n", payload.len());
                    if socket.write_all(frame.as_bytes()).await.is_err()
                        || socket.write_all(&payload).await.is_err()
                        || socket.write_all(b"\r\n").await.is_err()
                    {
                        return;
                    }
                }
                let _ = socket.write_all(b"0\r\n\r\n").await;
            }
            let _ = socket.shutdown().await;
        });
        format!("http://{addr}/oauth/token")
    }

    #[tokio::test]
    async fn fake_adapter_builds_authorization_url_and_redeems_code() {
        let provider = FakeOAuthProvider::new("fake");
        let url = provider
            .build_authorization_url(&AuthorizationRequest {
                state: "state-1",
                redirect_uri: "https://app.example.test/oauth/callback",
                scopes: &["read".to_owned(), "write".to_owned()],
                code_challenge: Some("challenge-1"),
            })
            .expect("authorization url");
        assert!(url.starts_with("https://fake-oauth.invalid/fake/authorize?"));
        assert!(url.contains("state=state-1"));
        assert!(url.contains("code_challenge_method=S256"));
        assert!(url.contains("scope=read+write"), "{url}");

        let (verifier, challenge) = generate_pkce_pair().unwrap();
        let code = provider.issue_code_for_challenge(&challenge);
        let response = provider
            .exchange_code(&TokenExchangeRequest {
                code: &SecretString::new(code),
                code_verifier: Some(&verifier),
                redirect_uri: "https://app.example.test/oauth/callback",
            })
            .await
            .expect("exchange");
        assert_eq!(response.token_type, "Bearer");
        assert_eq!(response.provider_account_id.as_deref(), Some("account-1"));
        assert!(
            response
                .access_token
                .expose_secret()
                .starts_with("fake-access-")
        );
        let debug = format!("{response:?}");
        assert!(
            !debug.contains(response.access_token.expose_secret()),
            "{debug}"
        );
        assert!(debug.contains("[redacted]"), "{debug}");
    }

    #[test]
    fn standard_provider_rejects_invalid_endpoints_and_redacts_secret() {
        let config = StandardOAuth2Config::new(
            "github",
            "GitHub",
            "client-id",
            SecretString::new("client-secret-value"),
            "not-a-url",
            "https://example.test/token",
        );
        assert!(StandardOAuth2Provider::new(config).is_err());

        let config = StandardOAuth2Config::new(
            "github",
            "GitHub",
            "client-id",
            SecretString::new("client-secret-value"),
            "https://example.test/authorize",
            "https://example.test/token",
        );
        let provider = StandardOAuth2Provider::new(config).expect("provider");
        let debug = format!("{provider:?}");
        assert!(!debug.contains("client-secret-value"), "{debug}");
        assert!(debug.contains("[redacted]"), "{debug}");
        assert!(provider.supports_pkce());
        assert!(!provider.supports_revocation());
    }
}
