//! External OAuth account-connection orchestration.
//!
//! Every token is envelope-encrypted under the exact
//! [`TokenEnvelopeAad`] `(account_id, connection_id, provider, purpose)`. The
//! critical reconnect invariant is that the existing row id is read
//! `FOR UPDATE` **before** encrypting, so an upsert never writes tokens bound
//! to a different connection id.

use std::fmt;
use std::sync::Arc;

#[cfg(feature = "postgres")]
use std::sync::{Mutex, PoisonError};

use kit_core::i18n::IsoDateTime;
use kit_core::tenancy::AccountId;
#[cfg(feature = "postgres")]
use kit_core::tenancy::UserId;
use serde_json::Value;
#[cfg(feature = "postgres")]
use {kit_core::extensions::AuditEvent, laravel::http::StatusCode, uuid::Uuid};
#[cfg(feature = "postgres")]
use {kit_core::extensions::AuditRegistry, kit_core::tenancy::with_tenant_tx, laravel::db};

use crate::adapter::{
    AuthorizationRequest, OAuthConnectionProvider, OAuthProviderRegistry, OAuthTokenResponse,
    RefreshTokenRequest, RevokeTokenRequest, TokenExchangeRequest,
};
#[cfg(feature = "postgres")]
use crate::crypto::SecretString;
#[cfg(feature = "postgres")]
use crate::crypto::{
    CryptoError, EnvelopePurpose, OAuthTokenKeyring, TokenEnvelopeAad, generate_pkce_pair,
    generate_state_token, hash_state_token,
};
use crate::dto::{
    ConnectionsSettingsPageProps, OAuthConnectionDto, OAuthConnectionStatusDto, OAuthProviderDto,
};
use crate::error::{OAuthError, OAuthProviderError};
use crate::provider::OAuthConfig;

/// Audit action recorded when a connection attempt starts.
pub const AUDIT_AUTHORIZATION_STARTED: &str = "oauth.connection.authorization_started";
/// Audit action recorded when a connection is stored.
pub const AUDIT_CONNECTED: &str = "oauth.connection.connected";
/// Audit action recorded when a refresh succeeds.
pub const AUDIT_REFRESHED: &str = "oauth.connection.refreshed";
/// Audit action recorded when a refresh fails permanently.
pub const AUDIT_REFRESH_FAILED: &str = "oauth.connection.refresh_failed";
/// Audit action recorded when a connection is revoked and wiped.
pub const AUDIT_REVOKED: &str = "oauth.connection.revoked";
/// Audit action recorded when token envelopes are re-encrypted.
pub const AUDIT_KEYRING_ROTATED: &str = "oauth.keyring.rotated";

/// Outcome of [`OAuthConnectionService::start_authorization`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuthorizationStart {
    /// Provider authorization URL the browser must visit.
    pub authorization_url: String,
    /// Absolute expiry of the stored CSRF state.
    pub expires_at: IsoDateTime,
}

/// Server-only decrypted token set.
///
/// `Debug` redacts every token.
pub struct DecryptedOAuthTokens {
    /// Access token.
    pub access_token: SecretString,
    /// Refresh token, when stored.
    pub refresh_token: Option<SecretString>,
    /// ID token, when stored.
    pub id_token: Option<SecretString>,
    /// Token type, normally `Bearer`.
    pub token_type: String,
    /// Granted scopes.
    pub scopes: Vec<String>,
    /// Absolute access-token expiry.
    pub access_token_expires_at: Option<IsoDateTime>,
    /// Key id that produced the stored envelopes.
    pub key_id: String,
}

impl fmt::Debug for DecryptedOAuthTokens {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DecryptedOAuthTokens")
            .field("access_token", &"[redacted]")
            .field(
                "refresh_token",
                &self.refresh_token.as_ref().map(|_| "[redacted]"),
            )
            .field("id_token", &self.id_token.as_ref().map(|_| "[redacted]"))
            .field("token_type", &self.token_type)
            .field("scopes", &self.scopes)
            .field("access_token_expires_at", &self.access_token_expires_at)
            .field("key_id", &self.key_id)
            .finish()
    }
}

/// Outcome of [`OAuthConnectionService::complete_callback_outcome`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallbackOutcome {
    /// The stored connection metadata.
    pub connection: OAuthConnectionDto,
    /// The validated post-connection return path persisted with the state.
    pub return_to: Option<String>,
}

/// Outcome of [`OAuthConnectionService::revoke_connection`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RevokeOutcome {
    /// The connection after its local tokens were wiped.
    pub connection: OAuthConnectionDto,
    /// Whether the provider acknowledged the remote revocation.
    pub remote_revoked: bool,
}

/// Result of re-encrypting stored token envelopes under the active key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct KeyRotationReport {
    /// Connections examined.
    pub connections_scanned: u64,
    /// Connections whose envelopes were rewritten.
    pub connections_rotated: u64,
    /// Individual token columns rewritten.
    pub tokens_rotated: u64,
}

/// Envelope-encrypted token set ready for the `oauth_connections` row.
#[cfg(feature = "postgres")]
struct EncryptedTokenSet {
    key_id: String,
    access_token: Vec<u8>,
    refresh_token: Option<Vec<u8>>,
    id_token: Option<Vec<u8>>,
}

/// Marker carrying a domain error out of a tenant transaction without leaking
/// it through the database error channel.
#[cfg(feature = "postgres")]
#[derive(Debug, Clone, Default)]
struct TxSignal(Arc<Mutex<Option<OAuthError>>>);

#[cfg(feature = "postgres")]
impl TxSignal {
    fn fail(&self, error: OAuthError) -> laravel::Error {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = Some(error);
        laravel::abort_with(
            StatusCode::INTERNAL_SERVER_ERROR,
            "oauth transaction rolled back",
        )
    }

    fn take(&self) -> Option<OAuthError> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).take()
    }

    fn resolve(&self, error: &laravel::Error) -> OAuthError {
        self.take()
            .unwrap_or_else(|| OAuthError::Database(error.to_string()))
    }
}

/// The OAuth connection service.
///
/// Holds the provider registry, the token keyring, the module configuration,
/// and an optional audit registry. `Debug` never prints key material or
/// tokens.
pub struct OAuthConnectionService {
    registry: OAuthProviderRegistry,
    keyring: Arc<OAuthTokenKeyring>,
    config: OAuthConfig,
    audit: Option<Arc<AuditRegistry>>,
}

impl fmt::Debug for OAuthConnectionService {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OAuthConnectionService")
            .field("registry", &self.registry)
            .field("keyring", &self.keyring)
            .field("config", &self.config)
            .field("audit_registered", &self.audit.is_some())
            .finish()
    }
}

impl OAuthConnectionService {
    /// Build the service around an explicit registry, keyring, and config.
    #[must_use]
    pub fn new(
        registry: OAuthProviderRegistry,
        keyring: Arc<OAuthTokenKeyring>,
        config: OAuthConfig,
    ) -> Self {
        Self {
            registry,
            keyring,
            config,
            audit: None,
        }
    }

    /// Attach the application audit registry.
    #[must_use]
    pub fn with_audit(mut self, audit: Arc<AuditRegistry>) -> Self {
        self.audit = Some(audit);
        self
    }

    /// The provider registry.
    #[must_use]
    pub const fn registry(&self) -> &OAuthProviderRegistry {
        &self.registry
    }

    /// The token keyring.
    #[must_use]
    pub fn keyring(&self) -> &Arc<OAuthTokenKeyring> {
        &self.keyring
    }

    /// The module configuration.
    #[must_use]
    pub const fn config(&self) -> &OAuthConfig {
        &self.config
    }

    /// Whether a non-revoked connection already covers every `required` scope.
    #[must_use]
    pub fn connection_has_scopes(connection: &OAuthConnectionDto, required: &[String]) -> bool {
        required.iter().all(|scope| {
            connection
                .scopes
                .iter()
                .any(|held| held.eq_ignore_ascii_case(scope))
        })
    }
}

#[cfg(feature = "postgres")]
impl OAuthConnectionService {
    fn provider(&self, provider_id: &str) -> Result<Arc<dyn OAuthConnectionProvider>, OAuthError> {
        self.registry
            .get(provider_id)
            .ok_or_else(|| OAuthError::ProviderNotRegistered {
                provider: provider_id.to_owned(),
            })
    }

    /// Start an authorization-code flow and persist the CSRF state and
    /// envelope-encrypted PKCE verifier.
    ///
    /// # Errors
    ///
    /// Returns [`OAuthError::ProviderNotRegistered`],
    /// [`OAuthError::InvalidRedirectUri`], [`OAuthError::InvalidReturnTo`],
    /// [`OAuthError::Crypto`], [`OAuthError::Provider`], or
    /// [`OAuthError::Database`].
    pub async fn start_authorization(
        &self,
        account_id: AccountId,
        user_id: UserId,
        provider_id: &str,
        redirect_uri: &str,
        return_to: Option<&str>,
        scopes: Option<&[String]>,
    ) -> Result<AuthorizationStart, OAuthError> {
        let provider = self.provider(provider_id)?;
        validate_redirect_uri(&self.config, redirect_uri)?;
        let return_to = return_to.map(validate_return_to).transpose()?;
        let return_to_audit = return_to.clone();

        let requested_scopes = match scopes {
            Some(scopes) => dedupe_scopes(scopes),
            None => dedupe_scopes(provider.default_scopes()),
        };

        let (raw_state, state_hash) = generate_state_token()?;
        let (verifier, challenge) = generate_pkce_pair()?;
        let state_id = Uuid::now_v7();
        let state_aad = TokenEnvelopeAad::new(
            account_id,
            state_id,
            provider_id.to_owned(),
            EnvelopePurpose::PkceVerifier,
        );
        let verifier_encrypted = self
            .keyring
            .encrypt(&state_aad, verifier.expose_secret().as_bytes())?;
        let key_id = self.keyring.active_key_id().to_owned();
        let expires_at = now_plus_secs(self.config.clamped_state_ttl_secs())?;

        let code_challenge = provider.supports_pkce().then_some(challenge.as_str());
        let authorization_url = provider
            .build_authorization_url(&AuthorizationRequest {
                state: raw_state.expose_secret(),
                redirect_uri,
                scopes: &requested_scopes,
                code_challenge,
            })
            .map_err(OAuthError::Provider)?;

        let account_uuid = account_id.as_uuid();
        let user_uuid = user_id.as_uuid();
        let provider_slug = provider_id.to_owned();
        let redirect = redirect_uri.to_owned();
        let scopes_json = serde_json::json!(requested_scopes);
        let signal = TxSignal::default();
        let inner = signal.clone();
        with_tenant_tx(account_id, async move |tx| {
            db::query!(
                tx,
                "INSERT INTO oauth_states (
                    id, account_id, user_id, provider, state_hash, pkce_verifier_encrypted,
                    pkce_key_id, requested_scopes, redirect_uri, return_to, expires_at
                )
                VALUES (
                    {state_id}, {account_uuid}, {user_uuid}, {provider_slug}, {state_hash},
                    {verifier_encrypted}, {key_id}, {scopes_json}, {redirect}, {return_to},
                    {expires_at}
                )"
            )
            .statement()
            .await
            .map_err(|error| inner.fail(OAuthError::Database(error.to_string())))?;
            Ok(())
        })
        .await
        .map_err(|error| signal.resolve(&error))?;

        self.audit(
            account_id,
            Some(user_id),
            AUDIT_AUTHORIZATION_STARTED,
            None,
            serde_json::json!({
                "provider": provider_id,
                "scopes": requested_scopes,
                "returnTo": return_to_audit,
                "stateExpiresAt": expires_at.to_string(),
            }),
        )
        .await;

        Ok(AuthorizationStart {
            authorization_url,
            expires_at: IsoDateTime::from_timestamp(expires_at),
        })
    }

    /// Consume an authorization callback and upsert the encrypted connection.
    ///
    /// The callback is split into three phases: a locked state read that
    /// distinguishes every failure mode, the provider exchange outside any
    /// transaction, and a second locked upsert that reuses the existing
    /// connection id so the AAD always matches.
    ///
    /// # Errors
    ///
    /// Returns [`OAuthError::InvalidState`], [`OAuthError::StateReplayed`],
    /// [`OAuthError::StateExpired`], [`OAuthError::StateMismatch`],
    /// [`OAuthError::Provider`], [`OAuthError::Crypto`], or
    /// [`OAuthError::Database`].
    pub async fn complete_callback(
        &self,
        account_id: AccountId,
        user_id: UserId,
        provider_id: &str,
        raw_state: &str,
        code: &SecretString,
    ) -> Result<OAuthConnectionDto, OAuthError> {
        Ok(self
            .complete_callback_outcome(account_id, user_id, provider_id, raw_state, code)
            .await?
            .connection)
    }

    /// Same as [`Self::complete_callback`], also returning the validated
    /// `return_to` path persisted with the authorization state so an Inertia
    /// redirect can send the browser back where it started.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`Self::complete_callback`].
    pub async fn complete_callback_outcome(
        &self,
        account_id: AccountId,
        user_id: UserId,
        provider_id: &str,
        raw_state: &str,
        code: &SecretString,
    ) -> Result<CallbackOutcome, OAuthError> {
        let provider = self.provider(provider_id)?;
        let state_hash = hash_state_token(raw_state);
        let account_uuid = account_id.as_uuid();
        let user_uuid = user_id.as_uuid();
        let provider_slug = provider_id.to_owned();

        let signal = TxSignal::default();
        let inner = signal.clone();
        let (state_id, verifier_encrypted, redirect_uri, state_provider, return_to) =
            with_tenant_tx(account_id, async move |tx| {
                let rows = db::query!(
                    tx,
                    "SELECT id, user_id, provider, pkce_verifier_encrypted,
                            redirect_uri, return_to, expires_at, consumed_at
                     FROM oauth_states
                     WHERE state_hash = {state_hash} AND account_id = {account_uuid}
                     FOR UPDATE"
                )
                .select_as::<OAuthStateRow>()
                .await
                .map_err(|error| inner.fail(OAuthError::Database(error.to_string())))?;

                let Some(row) = rows.into_iter().next() else {
                    return Err(inner.fail(OAuthError::InvalidState));
                };
                if row.consumed_at.is_some() {
                    return Err(inner.fail(OAuthError::StateReplayed));
                }
                if row.expires_at <= jiff::Timestamp::now() {
                    return Err(inner.fail(OAuthError::StateExpired));
                }
                if row.user_id != user_uuid || row.provider != provider_slug {
                    return Err(inner.fail(OAuthError::StateMismatch));
                }

                let state_row_id = row.id;
                db::query!(
                    tx,
                    "UPDATE oauth_states SET consumed_at = now() WHERE id = {state_row_id}"
                )
                .statement()
                .await
                .map_err(|error| inner.fail(OAuthError::Database(error.to_string())))?;

                Ok((
                    row.id,
                    row.pkce_verifier_encrypted,
                    row.redirect_uri,
                    row.provider,
                    row.return_to,
                ))
            })
            .await
            .map_err(|error| signal.resolve(&error))?;

        let state_aad = TokenEnvelopeAad::new(
            account_id,
            state_id,
            state_provider.as_str(),
            EnvelopePurpose::PkceVerifier,
        );
        let verifier = self.keyring.decrypt(&state_aad, &verifier_encrypted)?;

        let token_response = provider
            .exchange_code(&TokenExchangeRequest {
                code,
                // Only send a PKCE verifier to a provider that advertised PKCE.
                code_verifier: provider.supports_pkce().then_some(&verifier),
                redirect_uri: &redirect_uri,
            })
            .await
            .map_err(OAuthError::Provider)?;

        let provider_account_id = token_response.provider_account_id.clone().ok_or_else(|| {
            OAuthError::Provider(OAuthProviderError::InvalidResponse(
                "token response has no provider account identifier".to_owned(),
            ))
        })?;

        let dto = self
            .upsert_connection(
                account_id,
                Some(user_id),
                provider_id,
                &provider_account_id,
                &token_response,
            )
            .await?;

        self.audit(
            account_id,
            Some(user_id),
            AUDIT_CONNECTED,
            Some(dto.id.clone()),
            serde_json::json!({
                "provider": dto.provider,
                "providerAccountId": dto.provider_account_id,
                "status": dto.status.as_db_str(),
                "scopes": dto.scopes,
            }),
        )
        .await;

        Ok(CallbackOutcome {
            connection: dto,
            return_to,
        })
    }

    async fn upsert_connection(
        &self,
        account_id: AccountId,
        user_id: Option<UserId>,
        provider_id: &str,
        provider_account_id: &str,
        token_response: &OAuthTokenResponse,
    ) -> Result<OAuthConnectionDto, OAuthError> {
        let account_uuid = account_id.as_uuid();
        let user_uuid = user_id.map(|id| id.as_uuid());
        let provider_slug = provider_id.to_owned();
        let provider_account = provider_account_id.to_owned();
        let provider_label = token_response.provider_account_label.clone();
        let token_type = token_response.token_type.clone();
        let scopes = dedupe_scopes(&token_response.scopes);
        let scopes_json = serde_json::json!(scopes);
        let expires_at = token_response
            .access_token_expires_at
            .map(|value| value.as_timestamp());
        let tokens = token_response.clone();
        let keyring = Arc::clone(&self.keyring);

        let signal = TxSignal::default();
        let inner = signal.clone();
        let rows = with_tenant_tx(account_id, async move |tx| {
            // Serialize concurrent first-time upserts for the same provider
            // account before reading (or minting) the connection id: the id is
            // bound into the envelope AAD, so two racing inserters must not
            // encrypt under different ids.
            let lock_key =
                format!("kit_oauth:conn:{account_uuid}:{provider_slug}:{provider_account}");
            db::query!(
                tx,
                "SELECT pg_advisory_xact_lock(
                    hashtextextended(CAST({lock_key} AS text), CAST(0 AS bigint))
                 )"
            )
            .statement()
            .await
            .map_err(|error| inner.fail(OAuthError::Database(error.to_string())))?;

            // Read the existing row id first: the AAD binds the connection id.
            let existing = db::query!(
                tx,
                "SELECT id, refresh_token_encrypted, id_token_encrypted
                 FROM oauth_connections
                 WHERE account_id = {account_uuid}
                   AND provider = {provider_slug}
                   AND provider_account_id = {provider_account}
                 FOR UPDATE"
            )
            .select_as::<ExistingConnectionRow>()
            .await
            .map_err(|error| inner.fail(OAuthError::Database(error.to_string())))?;
            let existing = existing.into_iter().next();
            let connection_id = existing.as_ref().map_or_else(Uuid::now_v7, |row| row.id);

            let mut encrypted =
                encrypt_token_set(&keyring, account_id, connection_id, provider_id, &tokens)
                    .map_err(|error| inner.fail(error))?;

            // A provider that omits the refresh or id token keeps the stored
            // one, so that preserved envelope is re-encrypted under the active
            // key instead of silently outliving a rotation.
            if let Some(existing) = existing.as_ref() {
                let refresh = preserve_token(
                    &keyring,
                    account_id,
                    connection_id,
                    provider_id,
                    EnvelopePurpose::RefreshToken,
                    encrypted.refresh_token.take(),
                    existing.refresh_token_encrypted.as_deref(),
                )
                .map_err(|error| inner.fail(OAuthError::from(error)))?;
                let id_token = preserve_token(
                    &keyring,
                    account_id,
                    connection_id,
                    provider_id,
                    EnvelopePurpose::IdToken,
                    encrypted.id_token.take(),
                    existing.id_token_encrypted.as_deref(),
                )
                .map_err(|error| inner.fail(OAuthError::from(error)))?;
                encrypted.refresh_token = refresh;
                encrypted.id_token = id_token;
            }

            let key_id = encrypted.key_id;
            let access_token = encrypted.access_token;
            let refresh_token = encrypted.refresh_token;
            let id_token = encrypted.id_token;

            let saved_id = db::query!(
                tx,
                "INSERT INTO oauth_connections (
                    id, account_id, connected_by_user_id, provider, provider_account_id,
                    provider_account_label, status, scopes, key_id, access_token_encrypted,
                    refresh_token_encrypted, id_token_encrypted, token_type,
                    access_token_expires_at, last_refreshed_at
                )
                VALUES (
                    {connection_id}, {account_uuid}, {user_uuid}, {provider_slug},
                    {provider_account}, {provider_label}, 'active', {scopes_json},
                    {key_id}, {access_token}, {refresh_token}, {id_token}, {token_type},
                    {expires_at}, now()
                )
                ON CONFLICT (account_id, provider, provider_account_id) DO UPDATE SET
                    provider_account_label = EXCLUDED.provider_account_label,
                    status = 'active',
                    scopes = EXCLUDED.scopes,
                    key_id = EXCLUDED.key_id,
                    access_token_encrypted = EXCLUDED.access_token_encrypted,
                    refresh_token_encrypted = COALESCE(
                        EXCLUDED.refresh_token_encrypted,
                        oauth_connections.refresh_token_encrypted
                    ),
                    id_token_encrypted = COALESCE(
                        EXCLUDED.id_token_encrypted,
                        oauth_connections.id_token_encrypted
                    ),
                    token_type = EXCLUDED.token_type,
                    access_token_expires_at = EXCLUDED.access_token_expires_at,
                    last_refreshed_at = now(),
                    last_error_code = NULL,
                    revoked_at = NULL,
                    connected_by_user_id = COALESCE(
                        oauth_connections.connected_by_user_id,
                        EXCLUDED.connected_by_user_id
                    ),
                    updated_at = now()
                RETURNING id"
            )
            .scalar::<Uuid>()
            .await
            .map_err(|error| inner.fail(OAuthError::Database(error.to_string())))?
            .ok_or_else(|| {
                inner.fail(OAuthError::Database("oauth upsert returned no id".into()))
            })?;

            let rows = db::query!(
                tx,
                "SELECT id, provider, provider_account_id, provider_account_label, status,
                        scopes, token_type, access_token_expires_at, last_refreshed_at,
                        last_error_code, revoked_at, connected_by_user_id, created_at,
                        updated_at,
                        (access_token_encrypted IS NOT NULL) AS has_access_token,
                        (refresh_token_encrypted IS NOT NULL) AS has_refresh_token,
                        (id_token_encrypted IS NOT NULL) AS has_id_token
                 FROM oauth_connections
                 WHERE id = {saved_id} AND account_id = {account_uuid}"
            )
            .select_as::<OAuthConnectionRow>()
            .await
            .map_err(|error| inner.fail(OAuthError::Database(error.to_string())))?;
            Ok(rows)
        })
        .await
        .map_err(|error| signal.resolve(&error))?;

        let Some(row) = rows.into_iter().next() else {
            return Err(OAuthError::Database(
                "oauth upsert returned no row".to_owned(),
            ));
        };
        row.into_dto()
    }

    /// Decrypt the stored token set of one connection (server-only).
    ///
    /// # Errors
    ///
    /// Returns [`OAuthError::NotFound`], [`OAuthError::Revoked`],
    /// [`OAuthError::Crypto`], or [`OAuthError::Database`].
    pub async fn get_decrypted_tokens(
        &self,
        account_id: AccountId,
        connection_id: Uuid,
    ) -> Result<DecryptedOAuthTokens, OAuthError> {
        let row = self.token_row(account_id, connection_id).await?;
        if row.status == OAuthConnectionStatusDto::Revoked.as_db_str() {
            return Err(OAuthError::Revoked);
        }
        let Some(access_encrypted) = row.access_token_encrypted.as_deref() else {
            return Err(OAuthError::NotFound(
                "oauth access token",
                connection_id.to_string(),
            ));
        };
        let access_token = self.keyring.decrypt(
            &TokenEnvelopeAad::new(
                account_id,
                row.id,
                row.provider.clone(),
                EnvelopePurpose::AccessToken,
            ),
            access_encrypted,
        )?;
        let refresh_token = match row.refresh_token_encrypted.as_deref() {
            Some(encrypted) => Some(self.keyring.decrypt(
                &TokenEnvelopeAad::new(
                    account_id,
                    row.id,
                    row.provider.clone(),
                    EnvelopePurpose::RefreshToken,
                ),
                encrypted,
            )?),
            None => None,
        };
        let id_token = match row.id_token_encrypted.as_deref() {
            Some(encrypted) => Some(self.keyring.decrypt(
                &TokenEnvelopeAad::new(
                    account_id,
                    row.id,
                    row.provider.clone(),
                    EnvelopePurpose::IdToken,
                ),
                encrypted,
            )?),
            None => None,
        };

        Ok(DecryptedOAuthTokens {
            access_token,
            refresh_token,
            id_token,
            token_type: row.token_type,
            scopes: scopes_from_json(&row.scopes),
            access_token_expires_at: row.access_token_expires_at.map(IsoDateTime::from_timestamp),
            key_id: row.key_id,
        })
    }

    /// Refresh one connection, updating the encrypted tokens on success.
    ///
    /// A permanent provider failure marks the row `error` with the provider
    /// error code and audits `oauth.connection.refresh_failed`.
    ///
    /// # Errors
    ///
    /// Returns [`OAuthError::NotFound`], [`OAuthError::Revoked`],
    /// [`OAuthError::InvalidRequest`], [`OAuthError::Provider`],
    /// [`OAuthError::Crypto`], or [`OAuthError::Database`].
    pub async fn refresh_connection(
        &self,
        account_id: AccountId,
        connection_id: Uuid,
    ) -> Result<OAuthConnectionDto, OAuthError> {
        let row = self.token_row(account_id, connection_id).await?;
        if row.status == OAuthConnectionStatusDto::Revoked.as_db_str() {
            return Err(OAuthError::Revoked);
        }
        let provider = self.provider(&row.provider)?;
        let Some(refresh_encrypted) = row.refresh_token_encrypted.as_deref() else {
            return Err(OAuthError::InvalidRequest(
                "oauth connection has no refresh token".to_owned(),
            ));
        };
        let refresh_token = self.keyring.decrypt(
            &TokenEnvelopeAad::new(
                account_id,
                row.id,
                row.provider.clone(),
                EnvelopePurpose::RefreshToken,
            ),
            refresh_encrypted,
        )?;

        let tokens = match provider
            .refresh_token(&RefreshTokenRequest {
                refresh_token: &refresh_token,
            })
            .await
        {
            Ok(tokens) => tokens,
            Err(error) => {
                if error.is_permanent() {
                    let code = provider_error_code(&error);
                    self.mark_refresh_failed(account_id, connection_id, &code)
                        .await?;
                    self.audit(
                        account_id,
                        None,
                        AUDIT_REFRESH_FAILED,
                        Some(connection_id.to_string()),
                        serde_json::json!({
                            "provider": row.provider,
                            "errorCode": code,
                        }),
                    )
                    .await;
                }
                return Err(OAuthError::Provider(error));
            }
        };

        let dto = self
            .store_refreshed_tokens(account_id, connection_id, &row, &tokens)
            .await?;

        self.audit(
            account_id,
            None,
            AUDIT_REFRESHED,
            Some(dto.id.clone()),
            serde_json::json!({
                "provider": dto.provider,
                "status": dto.status.as_db_str(),
                "scopes": dto.scopes,
            }),
        )
        .await;

        Ok(dto)
    }

    async fn store_refreshed_tokens(
        &self,
        account_id: AccountId,
        connection_id: Uuid,
        row: &OAuthConnectionTokenRow,
        tokens: &OAuthTokenResponse,
    ) -> Result<OAuthConnectionDto, OAuthError> {
        let mut encrypted = encrypt_token_set(
            &self.keyring,
            account_id,
            connection_id,
            &row.provider,
            tokens,
        )?;
        // A provider that does not rotate the refresh token (or omits the id
        // token) keeps the stored envelope, re-encrypted under the active key
        // when a rotation happened in between.
        encrypted.refresh_token = preserve_token(
            &self.keyring,
            account_id,
            connection_id,
            &row.provider,
            EnvelopePurpose::RefreshToken,
            encrypted.refresh_token.take(),
            row.refresh_token_encrypted.as_deref(),
        )?;
        encrypted.id_token = preserve_token(
            &self.keyring,
            account_id,
            connection_id,
            &row.provider,
            EnvelopePurpose::IdToken,
            encrypted.id_token.take(),
            row.id_token_encrypted.as_deref(),
        )?;
        let account_uuid = account_id.as_uuid();
        let scopes = dedupe_scopes(&tokens.scopes);
        let scopes_json = serde_json::json!(scopes);
        let token_type = tokens.token_type.clone();
        let expires_at = tokens
            .access_token_expires_at
            .map(|value| value.as_timestamp());
        let key_id = encrypted.key_id;
        let access_token = encrypted.access_token;
        let refresh_token = encrypted.refresh_token;
        let id_token = encrypted.id_token;

        let signal = TxSignal::default();
        let inner = signal.clone();
        let rows = with_tenant_tx(account_id, async move |tx| {
            let updated = db::query!(
                tx,
                "UPDATE oauth_connections SET
                    access_token_encrypted = {access_token},
                    refresh_token_encrypted = COALESCE(
                        {refresh_token},
                        refresh_token_encrypted
                    ),
                    id_token_encrypted = COALESCE({id_token}, id_token_encrypted),
                    key_id = {key_id},
                    token_type = {token_type},
                    scopes = {scopes_json},
                    access_token_expires_at = {expires_at},
                    last_refreshed_at = now(),
                    status = 'active',
                    last_error_code = NULL,
                    updated_at = now()
                 WHERE id = {connection_id}
                   AND account_id = {account_uuid}
                   AND status <> 'revoked'"
            )
            .statement()
            .await
            .map_err(|error| inner.fail(OAuthError::Database(error.to_string())))?;
            if updated.rows_affected() == 0 {
                // The row was revoked (and its tokens wiped) after the read, or
                // it no longer exists: never resurrect a revoked connection.
                return Err(inner.fail(OAuthError::Revoked));
            }

            let rows = db::query!(
                tx,
                "SELECT id, provider, provider_account_id, provider_account_label, status,
                        scopes, token_type, access_token_expires_at, last_refreshed_at,
                        last_error_code, revoked_at, connected_by_user_id, created_at,
                        updated_at,
                        (access_token_encrypted IS NOT NULL) AS has_access_token,
                        (refresh_token_encrypted IS NOT NULL) AS has_refresh_token,
                        (id_token_encrypted IS NOT NULL) AS has_id_token
                 FROM oauth_connections
                 WHERE id = {connection_id} AND account_id = {account_uuid}"
            )
            .select_as::<OAuthConnectionRow>()
            .await
            .map_err(|error| inner.fail(OAuthError::Database(error.to_string())))?;
            Ok(rows)
        })
        .await
        .map_err(|error| signal.resolve(&error))?;

        let Some(row) = rows.into_iter().next() else {
            return Err(OAuthError::NotFound(
                "oauth connection",
                connection_id.to_string(),
            ));
        };
        row.into_dto()
    }

    async fn mark_refresh_failed(
        &self,
        account_id: AccountId,
        connection_id: Uuid,
        code: &str,
    ) -> Result<(), OAuthError> {
        let account_uuid = account_id.as_uuid();
        let code = code.to_owned();
        let signal = TxSignal::default();
        let inner = signal.clone();
        with_tenant_tx(account_id, async move |tx| {
            let updated = db::query!(
                tx,
                "UPDATE oauth_connections SET
                    status = 'error', last_error_code = {code}, updated_at = now()
                 WHERE id = {connection_id}
                   AND account_id = {account_uuid}
                   AND status <> 'revoked'"
            )
            .statement()
            .await
            .map_err(|error| inner.fail(OAuthError::Database(error.to_string())))?;
            if updated.rows_affected() == 0 {
                // A concurrent revoke already won: keep the revoked state.
                return Err(inner.fail(OAuthError::Revoked));
            }
            Ok(())
        })
        .await
        .map_err(|error| signal.resolve(&error))?;
        Ok(())
    }

    /// Start an incremental-authorization flow for additional scopes.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`Self::start_authorization`] plus
    /// [`OAuthError::NotFound`].
    pub async fn start_scope_upgrade(
        &self,
        account_id: AccountId,
        user_id: UserId,
        connection_id: Uuid,
        additional_scopes: &[String],
        redirect_uri: &str,
        return_to: Option<&str>,
    ) -> Result<AuthorizationStart, OAuthError> {
        let connection = self.get_connection(account_id, connection_id).await?;
        if connection.status == OAuthConnectionStatusDto::Revoked {
            return Err(OAuthError::Revoked);
        }
        let mut merged = connection.scopes;
        merged.extend(additional_scopes.iter().cloned());
        let merged = dedupe_scopes(&merged);
        self.start_authorization(
            account_id,
            user_id,
            &connection.provider,
            redirect_uri,
            return_to,
            Some(&merged),
        )
        .await
    }

    /// Revoke a connection locally and at the provider.
    ///
    /// Local tokens are wiped even when the remote revocation fails, and the
    /// `oauth_connections` check constraint guarantees the wiped columns are
    /// `NULL` in the same statement.
    ///
    /// # Errors
    ///
    /// Returns [`OAuthError::NotFound`], [`OAuthError::Crypto`], or
    /// [`OAuthError::Database`].
    pub async fn revoke_connection(
        &self,
        account_id: AccountId,
        connection_id: Uuid,
    ) -> Result<RevokeOutcome, OAuthError> {
        let row = self.token_row(account_id, connection_id).await?;
        let provider = self.provider(&row.provider)?;
        let mut remote_revoked = false;

        if row.status != OAuthConnectionStatusDto::Revoked.as_db_str()
            && provider.supports_revocation()
        {
            let candidate = match (
                row.refresh_token_encrypted.as_deref(),
                row.access_token_encrypted.as_deref(),
            ) {
                (Some(encrypted), _) => {
                    Some((EnvelopePurpose::RefreshToken, encrypted, "refresh_token"))
                }
                (None, Some(encrypted)) => {
                    Some((EnvelopePurpose::AccessToken, encrypted, "access_token"))
                }
                (None, None) => None,
            };
            if let Some((purpose, encrypted, hint)) = candidate {
                let aad = TokenEnvelopeAad::new(account_id, row.id, row.provider.clone(), purpose);
                match self.keyring.decrypt(&aad, encrypted) {
                    Ok(token) => {
                        match provider
                            .revoke_token(&RevokeTokenRequest {
                                token: &token,
                                token_type_hint: hint,
                            })
                            .await
                        {
                            Ok(()) => remote_revoked = true,
                            Err(error) => {
                                tracing::warn!(
                                    provider = %row.provider,
                                    %connection_id,
                                    "oauth remote revocation failed: {error}"
                                );
                            }
                        }
                    }
                    Err(error) => {
                        tracing::warn!(
                            provider = %row.provider,
                            %connection_id,
                            "oauth local token could not be decrypted for revocation: {error}"
                        );
                    }
                }
            }
        }

        let account_uuid = account_id.as_uuid();
        let signal = TxSignal::default();
        let inner = signal.clone();
        let rows = with_tenant_tx(account_id, async move |tx| {
            db::query!(
                tx,
                "UPDATE oauth_connections SET
                    status = 'revoked',
                    revoked_at = COALESCE(revoked_at, now()),
                    access_token_encrypted = NULL,
                    refresh_token_encrypted = NULL,
                    id_token_encrypted = NULL,
                    last_error_code = NULL,
                    updated_at = now()
                 WHERE id = {connection_id} AND account_id = {account_uuid}"
            )
            .statement()
            .await
            .map_err(|error| inner.fail(OAuthError::Database(error.to_string())))?;

            let rows = db::query!(
                tx,
                "SELECT id, provider, provider_account_id, provider_account_label, status,
                        scopes, token_type, access_token_expires_at, last_refreshed_at,
                        last_error_code, revoked_at, connected_by_user_id, created_at,
                        updated_at,
                        (access_token_encrypted IS NOT NULL) AS has_access_token,
                        (refresh_token_encrypted IS NOT NULL) AS has_refresh_token,
                        (id_token_encrypted IS NOT NULL) AS has_id_token
                 FROM oauth_connections
                 WHERE id = {connection_id} AND account_id = {account_uuid}"
            )
            .select_as::<OAuthConnectionRow>()
            .await
            .map_err(|error| inner.fail(OAuthError::Database(error.to_string())))?;
            Ok(rows)
        })
        .await
        .map_err(|error| signal.resolve(&error))?;

        let Some(row) = rows.into_iter().next() else {
            return Err(OAuthError::NotFound(
                "oauth connection",
                connection_id.to_string(),
            ));
        };
        let connection = row.into_dto()?;

        self.audit(
            account_id,
            None,
            AUDIT_REVOKED,
            Some(connection.id.clone()),
            serde_json::json!({
                "provider": connection.provider,
                "remoteRevoked": remote_revoked,
            }),
        )
        .await;

        Ok(RevokeOutcome {
            connection,
            remote_revoked,
        })
    }

    /// Re-encrypt every stale envelope of every connection in the account.
    ///
    /// # Errors
    ///
    /// Returns [`OAuthError::Crypto`], [`OAuthError::Database`], or the
    /// underlying decryption error when a stored envelope does not match its
    /// AAD.
    pub async fn rotate_account_keys(
        &self,
        account_id: AccountId,
    ) -> Result<KeyRotationReport, OAuthError> {
        self.rotate_keys(account_id, None).await
    }

    /// Re-encrypt the stale envelopes of exactly one connection.
    ///
    /// # Errors
    ///
    /// Returns [`OAuthError::Crypto`], [`OAuthError::Database`], or the
    /// underlying decryption error when a stored envelope does not match its
    /// AAD.
    pub async fn rotate_connection_key(
        &self,
        account_id: AccountId,
        connection_id: Uuid,
    ) -> Result<KeyRotationReport, OAuthError> {
        self.rotate_keys(account_id, Some(connection_id)).await
    }

    async fn rotate_keys(
        &self,
        account_id: AccountId,
        connection_id: Option<Uuid>,
    ) -> Result<KeyRotationReport, OAuthError> {
        let keyring = Arc::clone(&self.keyring);
        let active_key_id = self.keyring.active_key_id().to_owned();
        let active_key_id_audit = active_key_id.clone();
        let account_uuid = account_id.as_uuid();

        let signal = TxSignal::default();
        let inner = signal.clone();
        let report = with_tenant_tx(account_id, async move |tx| {
            let rows = match connection_id {
                Some(connection_id) => db::query!(
                    tx,
                    "SELECT id, provider, key_id, access_token_encrypted,
                            refresh_token_encrypted, id_token_encrypted
                     FROM oauth_connections
                     WHERE account_id = {account_uuid} AND id = {connection_id}
                     FOR UPDATE"
                )
                .select_as::<RotationRow>()
                .await
                .map_err(|error| inner.fail(OAuthError::Database(error.to_string())))?,
                None => db::query!(
                    tx,
                    "SELECT id, provider, key_id, access_token_encrypted,
                            refresh_token_encrypted, id_token_encrypted
                     FROM oauth_connections
                     WHERE account_id = {account_uuid}
                     ORDER BY created_at ASC
                     FOR UPDATE"
                )
                .select_as::<RotationRow>()
                .await
                .map_err(|error| inner.fail(OAuthError::Database(error.to_string())))?,
            };

            let mut scanned = 0_u64;
            let mut rotated_connections = 0_u64;
            let mut rotated_tokens = 0_u64;

            for row in rows {
                scanned += 1;
                // Never trust the recorded `key_id`: a row can hold a mix of
                // envelopes after a partial failure or a preserved column, so
                // each present column is checked against its own header.
                let access = rotate_column(
                    &keyring,
                    account_id,
                    row.id,
                    &row.provider,
                    EnvelopePurpose::AccessToken,
                    row.access_token_encrypted.as_deref(),
                )
                .map_err(|error| inner.fail(OAuthError::Crypto(error.to_string())))?;
                let refresh = rotate_column(
                    &keyring,
                    account_id,
                    row.id,
                    &row.provider,
                    EnvelopePurpose::RefreshToken,
                    row.refresh_token_encrypted.as_deref(),
                )
                .map_err(|error| inner.fail(OAuthError::Crypto(error.to_string())))?;
                let id_token = rotate_column(
                    &keyring,
                    account_id,
                    row.id,
                    &row.provider,
                    EnvelopePurpose::IdToken,
                    row.id_token_encrypted.as_deref(),
                )
                .map_err(|error| inner.fail(OAuthError::Crypto(error.to_string())))?;

                let rewritten = [&access, &refresh, &id_token]
                    .iter()
                    .filter(|value| value.is_some())
                    .count();
                if rewritten == 0 {
                    // Only the recorded key id is stale (for example a revoked
                    // row whose ciphertext columns were wiped); nothing to say
                    // when it already matches.
                    if row.key_id == active_key_id {
                        continue;
                    }
                    let row_id = row.id;
                    db::query!(
                        tx,
                        "UPDATE oauth_connections SET key_id = {active_key_id}, updated_at = now()
                         WHERE id = {row_id} AND account_id = {account_uuid}"
                    )
                    .statement()
                    .await
                    .map_err(|error| inner.fail(OAuthError::Database(error.to_string())))?;
                    continue;
                }

                let row_id = row.id;
                db::query!(
                    tx,
                    "UPDATE oauth_connections SET
                        key_id = {active_key_id},
                        access_token_encrypted = COALESCE({access}, access_token_encrypted),
                        refresh_token_encrypted = COALESCE(
                            {refresh},
                            refresh_token_encrypted
                        ),
                        id_token_encrypted = COALESCE({id_token}, id_token_encrypted),
                        updated_at = now()
                     WHERE id = {row_id} AND account_id = {account_uuid}"
                )
                .statement()
                .await
                .map_err(|error| inner.fail(OAuthError::Database(error.to_string())))?;

                rotated_connections += 1;
                rotated_tokens += u64::try_from(rewritten).unwrap_or(0);
            }

            Ok(KeyRotationReport {
                connections_scanned: scanned,
                connections_rotated: rotated_connections,
                tokens_rotated: rotated_tokens,
            })
        })
        .await
        .map_err(|error| signal.resolve(&error))?;

        self.audit(
            account_id,
            None,
            AUDIT_KEYRING_ROTATED,
            connection_id.map(|id| id.to_string()),
            serde_json::json!({
                "activeKeyId": active_key_id_audit,
                "connectionsScanned": report.connections_scanned,
                "connectionsRotated": report.connections_rotated,
                "tokensRotated": report.tokens_rotated,
            }),
        )
        .await;

        Ok(report)
    }

    /// List this account's connections in stable provider order.
    ///
    /// # Errors
    ///
    /// Returns [`OAuthError::Database`] on SQL or decode failure.
    pub async fn list_connections(
        &self,
        account_id: AccountId,
    ) -> Result<Vec<OAuthConnectionDto>, OAuthError> {
        let account_uuid = account_id.as_uuid();
        let signal = TxSignal::default();
        let inner = signal.clone();
        let rows = with_tenant_tx(account_id, async move |tx| {
            db::query!(
                tx,
                "SELECT id, provider, provider_account_id, provider_account_label, status,
                        scopes, token_type, access_token_expires_at, last_refreshed_at,
                        last_error_code, revoked_at, connected_by_user_id, created_at,
                        updated_at,
                        (access_token_encrypted IS NOT NULL) AS has_access_token,
                        (refresh_token_encrypted IS NOT NULL) AS has_refresh_token,
                        (id_token_encrypted IS NOT NULL) AS has_id_token
                 FROM oauth_connections
                 WHERE account_id = {account_uuid}
                 ORDER BY provider ASC, created_at ASC"
            )
            .select_as::<OAuthConnectionRow>()
            .await
            .map_err(|error| inner.fail(OAuthError::Database(error.to_string())))
        })
        .await
        .map_err(|error| signal.resolve(&error))?;

        rows.into_iter().map(OAuthConnectionRow::into_dto).collect()
    }

    /// Load one connection's metadata.
    ///
    /// # Errors
    ///
    /// Returns [`OAuthError::NotFound`] or [`OAuthError::Database`].
    pub async fn get_connection(
        &self,
        account_id: AccountId,
        connection_id: Uuid,
    ) -> Result<OAuthConnectionDto, OAuthError> {
        let account_uuid = account_id.as_uuid();
        let signal = TxSignal::default();
        let inner = signal.clone();
        let rows = with_tenant_tx(account_id, async move |tx| {
            db::query!(
                tx,
                "SELECT id, provider, provider_account_id, provider_account_label, status,
                        scopes, token_type, access_token_expires_at, last_refreshed_at,
                        last_error_code, revoked_at, connected_by_user_id, created_at,
                        updated_at,
                        (access_token_encrypted IS NOT NULL) AS has_access_token,
                        (refresh_token_encrypted IS NOT NULL) AS has_refresh_token,
                        (id_token_encrypted IS NOT NULL) AS has_id_token
                 FROM oauth_connections
                 WHERE id = {connection_id} AND account_id = {account_uuid}"
            )
            .select_as::<OAuthConnectionRow>()
            .await
            .map_err(|error| inner.fail(OAuthError::Database(error.to_string())))
        })
        .await
        .map_err(|error| signal.resolve(&error))?;

        match rows.into_iter().next() {
            Some(row) => row.into_dto(),
            None => Err(OAuthError::NotFound(
                "oauth connection",
                connection_id.to_string(),
            )),
        }
    }

    /// Props of the `Settings/Connections` Inertia page.
    ///
    /// # Errors
    ///
    /// Returns [`OAuthError::Database`] when connections cannot be loaded.
    pub async fn settings_page_props(
        &self,
        account_id: AccountId,
        can_manage: bool,
    ) -> Result<ConnectionsSettingsPageProps, OAuthError> {
        let connections = self.list_connections(account_id).await?;
        let adapters = self.registry.all();
        let providers = adapters
            .iter()
            .map(|adapter| {
                let provider_id = adapter.provider_id();
                OAuthProviderDto {
                    provider: provider_id.to_owned(),
                    display_name: adapter.display_name().to_owned(),
                    default_scopes: adapter.default_scopes().to_vec(),
                    supports_pkce: adapter.supports_pkce(),
                    supports_revocation: adapter.supports_revocation(),
                    connected: connections.iter().any(|connection| {
                        connection.provider == provider_id
                            && connection.status != OAuthConnectionStatusDto::Revoked
                    }),
                }
            })
            .collect();

        Ok(ConnectionsSettingsPageProps {
            providers,
            connections,
            can_manage,
        })
    }

    async fn token_row(
        &self,
        account_id: AccountId,
        connection_id: Uuid,
    ) -> Result<OAuthConnectionTokenRow, OAuthError> {
        let account_uuid = account_id.as_uuid();
        let signal = TxSignal::default();
        let inner = signal.clone();
        let rows = with_tenant_tx(account_id, async move |tx| {
            db::query!(
                tx,
                "SELECT id, provider, status, key_id, access_token_encrypted,
                        refresh_token_encrypted, id_token_encrypted, token_type, scopes,
                        access_token_expires_at
                 FROM oauth_connections
                 WHERE id = {connection_id} AND account_id = {account_uuid}
                 FOR UPDATE"
            )
            .select_as::<OAuthConnectionTokenRow>()
            .await
            .map_err(|error| inner.fail(OAuthError::Database(error.to_string())))
        })
        .await
        .map_err(|error| signal.resolve(&error))?;

        rows.into_iter()
            .next()
            .ok_or_else(|| OAuthError::NotFound("oauth connection", connection_id.to_string()))
    }

    async fn audit(
        &self,
        account_id: AccountId,
        actor_id: Option<UserId>,
        action: &str,
        target_id: Option<String>,
        metadata: Value,
    ) {
        let Some(registry) = self.audit.as_ref() else {
            return;
        };
        let mut event = AuditEvent::new(action, metadata);
        event.account_id = Some(account_id);
        event.actor_id = actor_id;
        event.target_type = Some("oauth_connection".to_owned());
        event.target_id = target_id;
        if let Err(error) = registry.dispatch(&event).await {
            tracing::warn!(%account_id, action, "oauth audit dispatch failed: {error}");
        }
    }
}

// ---------------------------------------------------------------------------
// Row types and pure helpers
// ---------------------------------------------------------------------------

#[cfg(feature = "postgres")]
#[derive(Debug, db::FromRow)]
struct ExistingConnectionRow {
    id: Uuid,
    refresh_token_encrypted: Option<Vec<u8>>,
    id_token_encrypted: Option<Vec<u8>>,
}

#[cfg(feature = "postgres")]
#[derive(Debug, db::FromRow)]
struct OAuthStateRow {
    id: Uuid,
    user_id: Uuid,
    provider: String,
    pkce_verifier_encrypted: Vec<u8>,
    redirect_uri: String,
    return_to: Option<String>,
    expires_at: jiff::Timestamp,
    consumed_at: Option<jiff::Timestamp>,
}

#[cfg(feature = "postgres")]
#[derive(Debug, db::FromRow)]
struct OAuthConnectionTokenRow {
    id: Uuid,
    provider: String,
    status: String,
    key_id: String,
    access_token_encrypted: Option<Vec<u8>>,
    refresh_token_encrypted: Option<Vec<u8>>,
    id_token_encrypted: Option<Vec<u8>>,
    token_type: String,
    scopes: Value,
    access_token_expires_at: Option<jiff::Timestamp>,
}

#[cfg(feature = "postgres")]
#[derive(Debug, db::FromRow)]
struct RotationRow {
    id: Uuid,
    provider: String,
    key_id: String,
    access_token_encrypted: Option<Vec<u8>>,
    refresh_token_encrypted: Option<Vec<u8>>,
    id_token_encrypted: Option<Vec<u8>>,
}

#[cfg(feature = "postgres")]
#[derive(Debug, db::FromRow)]
struct OAuthConnectionRow {
    id: Uuid,
    provider: String,
    provider_account_id: String,
    provider_account_label: Option<String>,
    status: String,
    scopes: Value,
    token_type: String,
    access_token_expires_at: Option<jiff::Timestamp>,
    last_refreshed_at: Option<jiff::Timestamp>,
    last_error_code: Option<String>,
    revoked_at: Option<jiff::Timestamp>,
    connected_by_user_id: Option<Uuid>,
    created_at: jiff::Timestamp,
    updated_at: jiff::Timestamp,
    has_access_token: bool,
    has_refresh_token: bool,
    has_id_token: bool,
}

#[cfg(feature = "postgres")]
impl OAuthConnectionRow {
    fn into_dto(self) -> Result<OAuthConnectionDto, OAuthError> {
        let status = OAuthConnectionStatusDto::from_db(&self.status).ok_or_else(|| {
            OAuthError::Database(format!("unknown oauth connection status `{}`", self.status))
        })?;
        Ok(OAuthConnectionDto {
            id: self.id.to_string(),
            provider: self.provider,
            provider_account_id: self.provider_account_id,
            provider_account_label: self.provider_account_label,
            status,
            scopes: scopes_from_json(&self.scopes),
            token_type: self.token_type,
            access_token_expires_at: self
                .access_token_expires_at
                .map(IsoDateTime::from_timestamp),
            last_refreshed_at: self.last_refreshed_at.map(IsoDateTime::from_timestamp),
            last_error_code: self.last_error_code,
            revoked_at: self.revoked_at.map(IsoDateTime::from_timestamp),
            connected_by_user_id: self.connected_by_user_id.map(|id| id.to_string()),
            created_at: IsoDateTime::from_timestamp(self.created_at),
            updated_at: IsoDateTime::from_timestamp(self.updated_at),
            has_access_token: self.has_access_token,
            has_refresh_token: self.has_refresh_token,
            has_id_token: self.has_id_token,
        })
    }
}

#[cfg(feature = "postgres")]
fn encrypt_token_set(
    keyring: &OAuthTokenKeyring,
    account_id: AccountId,
    connection_id: Uuid,
    provider: &str,
    tokens: &OAuthTokenResponse,
) -> Result<EncryptedTokenSet, OAuthError> {
    let aad = |purpose| TokenEnvelopeAad::new(account_id, connection_id, provider, purpose);
    Ok(EncryptedTokenSet {
        key_id: keyring.active_key_id().to_owned(),
        access_token: keyring.encrypt(
            &aad(EnvelopePurpose::AccessToken),
            tokens.access_token.expose_secret().as_bytes(),
        )?,
        refresh_token: tokens
            .refresh_token
            .as_ref()
            .map(|token| {
                keyring.encrypt(
                    &aad(EnvelopePurpose::RefreshToken),
                    token.expose_secret().as_bytes(),
                )
            })
            .transpose()?,
        id_token: tokens
            .id_token
            .as_ref()
            .map(|token| {
                keyring.encrypt(
                    &aad(EnvelopePurpose::IdToken),
                    token.expose_secret().as_bytes(),
                )
            })
            .transpose()?,
    })
}

#[cfg(feature = "postgres")]
/// Pick the ciphertext to store for one token column.
///
/// A freshly issued token always wins. When the provider omitted the token, the
/// stored envelope is reused as-is if it already uses the active key, and is
/// otherwise decrypted and re-encrypted under the active key so a preserved
/// column can never keep an old key id alive after a rotation.
fn preserve_token(
    keyring: &OAuthTokenKeyring,
    account_id: AccountId,
    connection_id: Uuid,
    provider: &str,
    purpose: EnvelopePurpose,
    fresh: Option<Vec<u8>>,
    existing: Option<&[u8]>,
) -> Result<Option<Vec<u8>>, CryptoError> {
    if fresh.is_some() {
        return Ok(fresh);
    }
    let Some(existing) = existing else {
        return Ok(None);
    };
    let aad = TokenEnvelopeAad::new(account_id, connection_id, provider, purpose);
    if keyring.needs_rotation(existing)? {
        return keyring.reencrypt_if_needed(&aad, existing);
    }
    Ok(Some(existing.to_vec()))
}

#[cfg(feature = "postgres")]
fn rotate_column(
    keyring: &OAuthTokenKeyring,
    account_id: AccountId,
    connection_id: Uuid,
    provider: &str,
    purpose: EnvelopePurpose,
    encrypted: Option<&[u8]>,
) -> Result<Option<Vec<u8>>, CryptoError> {
    let Some(encrypted) = encrypted else {
        return Ok(None);
    };
    let aad = TokenEnvelopeAad::new(account_id, connection_id, provider, purpose);
    keyring.reencrypt_if_needed(&aad, encrypted)
}

#[cfg(feature = "postgres")]
fn now_plus_secs(seconds: u64) -> Result<jiff::Timestamp, OAuthError> {
    let seconds = i64::try_from(seconds)
        .map_err(|_| OAuthError::InvalidRequest("state ttl overflows i64".to_owned()))?;
    jiff::Timestamp::now()
        .checked_add(jiff::SignedDuration::from_secs(seconds))
        .map_err(|_| OAuthError::InvalidRequest("state expiry overflow".to_owned()))
}

fn provider_error_code(error: &OAuthProviderError) -> String {
    match error {
        OAuthProviderError::AuthorizationDenied => "access_denied".to_owned(),
        OAuthProviderError::InvalidGrant => "invalid_grant".to_owned(),
        OAuthProviderError::PkceMismatch => "pkce_mismatch".to_owned(),
        OAuthProviderError::TokenEndpoint { code, .. } => code
            .clone()
            .unwrap_or_else(|| "token_endpoint_error".to_owned()),
        OAuthProviderError::RevocationFailed { .. } => "revocation_failed".to_owned(),
        OAuthProviderError::Transport(_) => "transport_error".to_owned(),
        OAuthProviderError::InvalidResponse(_) => "invalid_response".to_owned(),
        OAuthProviderError::Injected(_) => "injected_failure".to_owned(),
    }
}

fn dedupe_scopes(scopes: &[String]) -> Vec<String> {
    let mut out: Vec<String> = Vec::with_capacity(scopes.len());
    for scope in scopes {
        let trimmed = scope.trim();
        if trimmed.is_empty() {
            continue;
        }
        if !out.iter().any(|held| held.eq_ignore_ascii_case(trimmed)) {
            out.push(trimmed.to_owned());
        }
    }
    out
}

fn scopes_from_json(value: &Value) -> Vec<String> {
    value
        .as_array()
        .map(|items| {
            items
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

fn validate_redirect_uri(config: &OAuthConfig, redirect_uri: &str) -> Result<(), OAuthError> {
    let trimmed = redirect_uri.trim();
    let Ok(url) = url::Url::parse(trimmed) else {
        return Err(OAuthError::InvalidRedirectUri);
    };
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err(OAuthError::InvalidRedirectUri);
    }
    if url.username() != "" || url.password().is_some() {
        return Err(OAuthError::InvalidRedirectUri);
    }
    // Fail closed: an unconfigured allowlist accepts nothing, so a deployment
    // can never silently forward authorization codes to an arbitrary origin.
    if config.allowed_redirect_origins.is_empty() {
        return Err(OAuthError::InvalidRedirectUri);
    }
    let origin = url.origin().ascii_serialization();
    let allowed = config
        .allowed_redirect_origins
        .iter()
        .any(|allowed| allowed.trim().trim_end_matches('/') == origin.trim_end_matches('/'));
    if !allowed {
        return Err(OAuthError::InvalidRedirectUri);
    }
    Ok(())
}

fn validate_return_to(return_to: &str) -> Result<String, OAuthError> {
    let trimmed = return_to.trim();
    if trimmed.is_empty()
        || !trimmed.starts_with('/')
        || trimmed.starts_with("//")
        || trimmed.starts_with("/\\")
        || trimmed.chars().any(char::is_control)
        || trimmed.len() > 2048
    {
        return Err(OAuthError::InvalidReturnTo);
    }
    let lowered = trimmed.to_ascii_lowercase();
    if lowered.starts_with("javascript:") || lowered.starts_with("data:") {
        return Err(OAuthError::InvalidReturnTo);
    }
    Ok(trimmed.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn connection_with_scopes(scopes: &[&str]) -> OAuthConnectionDto {
        OAuthConnectionDto {
            id: Uuid::now_v7().to_string(),
            provider: "github".to_owned(),
            provider_account_id: "42".to_owned(),
            provider_account_label: None,
            status: OAuthConnectionStatusDto::Active,
            scopes: scopes.iter().map(|scope| (*scope).to_owned()).collect(),
            token_type: "Bearer".to_owned(),
            access_token_expires_at: None,
            last_refreshed_at: None,
            last_error_code: None,
            revoked_at: None,
            connected_by_user_id: None,
            created_at: IsoDateTime::now(),
            updated_at: IsoDateTime::now(),
            has_access_token: true,
            has_refresh_token: false,
            has_id_token: false,
        }
    }

    #[test]
    fn redirect_uri_validation_is_fail_closed() {
        let config = OAuthConfig {
            allowed_redirect_origins: vec![
                "https://app.example.test".to_owned(),
                "http://127.0.0.1:8080".to_owned(),
            ],
            ..OAuthConfig::default()
        };
        for ok in [
            "https://app.example.test/oauth/connections/github/callback",
            "https://app.example.test/callback?x=1",
            "http://127.0.0.1:8080/callback",
        ] {
            assert!(validate_redirect_uri(&config, ok).is_ok(), "{ok}");
        }
        for bad in [
            "",
            "/relative/callback",
            "ftp://app.example.test/callback",
            "javascript:alert(1)",
            "https://user:pass@app.example.test/callback",
            "http://127.0.0.1:9999/callback",
            "https://evil.example.test/callback",
        ] {
            assert_eq!(
                validate_redirect_uri(&config, bad),
                Err(OAuthError::InvalidRedirectUri),
                "{bad}"
            );
        }

        let restricted = OAuthConfig {
            allowed_redirect_origins: vec!["https://app.example.test".to_owned()],
            ..OAuthConfig::default()
        };
        assert!(validate_redirect_uri(&restricted, "https://app.example.test/cb").is_ok());
        assert_eq!(
            validate_redirect_uri(&restricted, "https://evil.example.test/cb"),
            Err(OAuthError::InvalidRedirectUri)
        );
    }

    #[test]
    fn empty_redirect_allowlist_rejects_every_redirect_uri() {
        let unconfigured = OAuthConfig::default();
        assert!(unconfigured.allowed_redirect_origins.is_empty());
        for uri in [
            "https://app.example.test/oauth/connections/github/callback",
            "http://localhost:3000/callback",
            "http://127.0.0.1:8080/callback",
        ] {
            assert_eq!(
                validate_redirect_uri(&unconfigured, uri),
                Err(OAuthError::InvalidRedirectUri),
                "an empty allowlist must fail closed for {uri}"
            );
        }
    }

    #[test]
    fn return_to_validation_accepts_only_safe_relative_paths() {
        assert_eq!(
            validate_return_to(" /settings/connections?tab=github "),
            Ok("/settings/connections?tab=github".to_owned())
        );
        for bad in [
            "",
            "https://evil.example.test",
            "//evil.example.test",
            "/\\evil.example.test",
            "javascript:alert(1)",
            "data:text/html,<script>",
            "/bad\u{0000}path",
        ] {
            assert_eq!(
                validate_return_to(bad),
                Err(OAuthError::InvalidReturnTo),
                "{bad}"
            );
        }
    }

    #[test]
    fn connection_scope_check_is_case_insensitive_and_complete() {
        let connection = connection_with_scopes(&["Read", "write"]);
        assert!(OAuthConnectionService::connection_has_scopes(
            &connection,
            &["read".to_owned()]
        ));
        assert!(OAuthConnectionService::connection_has_scopes(
            &connection,
            &["read".to_owned(), "WRITE".to_owned()]
        ));
        assert!(!OAuthConnectionService::connection_has_scopes(
            &connection,
            &["admin".to_owned()]
        ));
        assert!(OAuthConnectionService::connection_has_scopes(
            &connection,
            &[]
        ));
    }

    #[test]
    fn provider_error_codes_are_static_and_secret_free() {
        assert_eq!(
            provider_error_code(&OAuthProviderError::InvalidGrant),
            "invalid_grant"
        );
        assert_eq!(
            provider_error_code(&OAuthProviderError::TokenEndpoint {
                status: 400,
                code: Some("invalid_scope".to_owned()),
            }),
            "invalid_scope"
        );
        assert_eq!(
            provider_error_code(&OAuthProviderError::TokenEndpoint {
                status: 500,
                code: None,
            }),
            "token_endpoint_error"
        );
    }

    #[test]
    fn scopes_helpers_trim_dedupe_and_parse() {
        let scopes = dedupe_scopes(&[
            " read ".to_owned(),
            "READ".to_owned(),
            String::new(),
            "write".to_owned(),
        ]);
        assert_eq!(scopes, vec!["read".to_owned(), "write".to_owned()]);
        assert_eq!(
            scopes_from_json(&serde_json::json!(["read", 1, "write"])),
            vec!["read".to_owned(), "write".to_owned()]
        );
        assert!(scopes_from_json(&serde_json::json!({})).is_empty());
    }
}
