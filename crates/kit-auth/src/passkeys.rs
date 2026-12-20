//! WebAuthn passkey registration and authentication ceremonies backed by
//! `webauthn-rs-core` and the `user_passkeys` table.
//!
//! The relying party is built only from static [`PasskeyConfig`], never from
//! request headers such as `Host` or `X-Forwarded-Host`. User handles are
//! deterministic HMAC-SHA256 values keyed with the application key, so a
//! passkey can be matched back to its owner across key rotation while the
//! handle reveals nothing about the user.

use std::fmt;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use kit_core::{AuditRegistry, IsoDateTime, UserId};
use laravel::auth::{Auth, Authenticated};
use laravel::container::Inject;
use laravel::db::{self, FromRow, Row};
use laravel::http::{Created, Json, NoContent, Request};
use laravel::rate_limit::{self, Limit};
use laravel::routing::Params;
use laravel::session::Session;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use subtle::ConstantTimeEq;
use url::Url;
use uuid::Uuid;
use webauthn_rs_core::error::WebauthnError;
use webauthn_rs_core::proto::{
    AttestationConveyancePreference, AuthenticationState, COSEAlgorithm, Credential,
    PublicKeyCredential, RegisterPublicKeyCredential, RegistrationState, UserVerificationPolicy,
};
use webauthn_rs_core::WebauthnCore;

use crate::audit::{dispatch_audit, dispatch_audit_from_app};
use crate::config::PasskeyConfig;
use crate::dto::{PasskeyDto, PasskeyId};
use crate::error::AuthError;
use crate::permissions::audit_actions;
use crate::user::{AuthUser, all_app_key_bytes, app_key_bytes, hmac_sha256};

/// Session key holding the in-flight registration ceremony state.
pub const PASSKEY_REGISTER_SESSION_KEY: &str = "kit_auth.passkey.register";
/// Session key holding the in-flight authentication ceremony state.
pub const PASSKEY_AUTH_SESSION_KEY: &str = "kit_auth.passkey.authenticate";

/// Domain separator for deterministic passkey user handles.
const USER_HANDLE_DOMAIN: &[u8] = b"kit-auth:passkey-user-handle:";

/// Build the relying party from static configuration.
///
/// [`PasskeyConfig::validate`] runs first and fails closed on an empty or
/// wildcard relying party ID, empty or malformed origins, non-HTTPS origins
/// (unless insecure loopback is explicitly allowed), or a zero timeout. Request
/// headers are never consulted.
///
/// # Errors
///
/// Returns [`AuthError::InvalidConfig`] when the passkey configuration is
/// invalid.
pub fn build_relying_party(config: &PasskeyConfig) -> Result<WebauthnCore, AuthError> {
    config.validate()?;
    let mut origins = Vec::with_capacity(config.allowed_origins.len());
    for origin in &config.allowed_origins {
        let url = Url::parse(origin).map_err(|error| {
            AuthError::InvalidConfig(format!("invalid passkey origin `{origin}`: {error}"))
        })?;
        origins.push(url);
    }

    Ok(WebauthnCore::new_unsafe_experts_only(
        &config.rp_name,
        &config.rp_id,
        origins,
        Duration::from_millis(config.timeout_ms),
        None,
        None,
    ))
}

fn user_handle_payload(user_id: UserId) -> Vec<u8> {
    [USER_HANDLE_DOMAIN, user_id.as_uuid().as_bytes()].concat()
}

/// Compute the deterministic, keyed WebAuthn user handle for `user_id`.
///
/// The handle is `HMAC-SHA256(key, "kit-auth:passkey-user-handle:" || uuid)`.
#[must_use]
pub fn compute_user_handle(key: &[u8], user_id: UserId) -> Vec<u8> {
    let payload = user_handle_payload(user_id);
    hmac_sha256(key, &payload).map_or_else(|_| Vec::new(), |digest| digest.to_vec())
}

/// Verify a presented user handle against every key in `keys`.
///
/// All comparisons run in constant time, and every key is checked so a handle
/// minted under a previous application key still verifies during rotation.
#[must_use]
pub fn verify_user_handle(keys: &[Vec<u8>], user_id: UserId, presented: &[u8]) -> bool {
    let payload = user_handle_payload(user_id);
    let mut matched = false;
    for key in keys {
        if let Ok(expected) = hmac_sha256(key, &payload) {
            matched |= bool::from(expected.as_slice().ct_eq(presented));
        }
    }
    matched
}

/// Whether a signature counter transition is acceptable.
///
/// Synced passkeys (and authenticators that do not implement a counter) report
/// `0` forever, so `0 -> 0` is accepted. In every other case the new counter
/// must strictly exceed the stored one: a regression (`5 -> 4`) or a stuck
/// non-zero counter (`5 -> 5`) is rejected.
#[must_use]
pub const fn is_valid_sign_count_transition(stored_sign_count: u32, new_sign_count: u32) -> bool {
    if stored_sign_count == 0 && new_sign_count == 0 {
        true
    } else {
        new_sign_count > stored_sign_count
    }
}

/// Extract the AAGUID from a CBOR `attestationObject`, formatted as a UUID
/// string.
///
/// Returns the nil UUID when the object cannot be decoded or the authenticated
/// credential data is absent (`AT` flag unset).
#[must_use]
pub fn extract_aaguid(attestation_object: &[u8]) -> String {
    let aaguid = serde_cbor_2::from_slice::<serde_cbor_2::Value>(attestation_object)
        .ok()
        .and_then(|object| match object {
            serde_cbor_2::Value::Map(map) => {
                map.into_iter().find_map(|(key, value)| match (key, value) {
                    (serde_cbor_2::Value::Text(key), serde_cbor_2::Value::Bytes(data))
                        if key == "authData" =>
                    {
                        Some(data)
                    }
                    _ => None,
                })
            }
            _ => None,
        })
        // rpIdHash (32) + flags (1) + signCount (4) precede the attested
        // credential data, whose first 16 bytes are the AAGUID, when the AT
        // flag (0x40) is set.
        .filter(|data| data.len() >= 53 && data[32] & 0x40 != 0)
        .map_or([0u8; 16], |data| {
            let mut aaguid = [0u8; 16];
            aaguid.copy_from_slice(&data[37..53]);
            aaguid
        });

    Uuid::from_bytes(aaguid).to_string()
}

fn remove_nulls(value: &mut Value) {
    match value {
        Value::Object(map) => {
            map.retain(|_, value| !value.is_null());
            map.values_mut().for_each(remove_nulls);
        }
        Value::Array(values) => values.iter_mut().for_each(remove_nulls),
        _ => {}
    }
}

fn strip_allow_credential_transports(value: &mut Value) {
    if let Some(Value::Array(allowed)) = value.get_mut("allowCredentials") {
        for descriptor in allowed {
            if let Some(object) = descriptor.as_object_mut() {
                object.remove("transports");
            }
        }
    }
}

fn browser_options<T: Serialize>(value: &T) -> Result<Value, AuthError> {
    let mut options = serde_json::to_value(value).map_err(|error| {
        AuthError::Internal(format!("failed to serialize passkey options: {error}"))
    })?;
    remove_nulls(&mut options);
    strip_allow_credential_transports(&mut options);
    Ok(options)
}

/// Registration ceremony state stored between the options and verification
/// requests. Debug output redacts the challenge state and user handle.
#[derive(Clone, Serialize, Deserialize)]
pub struct RegistrationSessionState {
    /// WebAuthn registration state (challenge, policy, exclusions).
    pub state: RegistrationState,
    /// Base64url-encoded deterministic user handle.
    pub user_handle: String,
    /// User that started the ceremony.
    pub user_id: UserId,
}

impl fmt::Debug for RegistrationSessionState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RegistrationSessionState")
            .field("state", &"[redacted]")
            .field("user_handle", &"[redacted]")
            .field("user_id", &self.user_id)
            .finish()
    }
}

/// Authentication ceremony state stored between the options and verification
/// requests. Debug output redacts the challenge state.
#[derive(Clone, Serialize, Deserialize)]
pub struct AuthenticationSessionState {
    /// WebAuthn authentication state (challenge, policy, allowed credentials).
    pub state: AuthenticationState,
    /// User that must own the credential, when the ceremony was user-bound.
    pub expected_user_id: Option<UserId>,
}

impl fmt::Debug for AuthenticationSessionState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AuthenticationSessionState")
            .field("state", &"[redacted]")
            .field("expected_user_id", &self.expected_user_id)
            .finish()
    }
}

/// Browser options plus the server-side state for finishing registration.
#[derive(Debug, Clone)]
pub struct RegistrationChallenge {
    /// JSON options for `navigator.credentials.create({ publicKey: ... })`.
    pub options: Value,
    /// State to persist in the session until the browser answers.
    pub session_state: RegistrationSessionState,
}

/// Browser options plus the server-side state for finishing authentication.
#[derive(Debug, Clone)]
pub struct AuthenticationChallenge {
    /// JSON options for `navigator.credentials.get({ publicKey: ... })`.
    pub options: Value,
    /// State to persist in the session until the browser answers.
    pub session_state: AuthenticationSessionState,
}

fn database_error(error: &laravel::Error) -> AuthError {
    AuthError::Database(error.to_string())
}

async fn emit_audit(
    audit: Option<&AuditRegistry>,
    action: &str,
    actor_id: Option<UserId>,
    target_type: Option<&str>,
    target_id: Option<&str>,
    metadata: Value,
) -> Result<(), AuthError> {
    let result = match audit {
        Some(registry) => {
            dispatch_audit(
                registry,
                action,
                actor_id,
                None,
                target_type,
                target_id,
                metadata,
            )
            .await
        }
        None => {
            dispatch_audit_from_app(
                action,
                actor_id,
                None,
                target_type,
                target_id,
                metadata,
            )
            .await
        }
    };
    result.map_err(|error| AuthError::Internal(format!("audit dispatch failed: {error}")))
}

#[derive(Debug)]
struct PasskeyRow {
    id: PasskeyId,
    user_id: UserId,
    name: String,
    credential_id: String,
    user_handle: String,
    aaguid: String,
    credential_json: String,
    sign_count: i64,
    backup_eligible: bool,
    backup_state: bool,
    last_used_at: Option<Timestamp>,
    created_at: Timestamp,
}

impl FromRow for PasskeyRow {
    fn from_row(row: &Row) -> laravel::Result<Self> {
        let id: Uuid = row.try_get("id")?;
        let user_id: Uuid = row.try_get("user_id")?;
        let last_used_at: Option<Timestamp> = row.try_get("last_used_at")?;
        let created_at: Timestamp = row.try_get("created_at")?;
        Ok(Self {
            id: PasskeyId::from_uuid(id),
            user_id: UserId::from_uuid(user_id),
            name: row.try_get("name")?,
            credential_id: row.try_get("credential_id")?,
            user_handle: row.try_get("user_handle")?,
            aaguid: row.try_get("aaguid")?,
            credential_json: row.try_get("credential_json")?,
            sign_count: row.try_get("sign_count")?,
            backup_eligible: row.try_get("backup_eligible")?,
            backup_state: row.try_get("backup_state")?,
            last_used_at,
            created_at,
        })
    }
}

impl PasskeyRow {
    fn into_dto(self) -> Result<PasskeyDto, AuthError> {
        let sign_count = u32::try_from(self.sign_count).map_err(|_| {
            AuthError::Internal("stored passkey sign_count is out of range".to_owned())
        })?;
        Ok(PasskeyDto {
            id: self.id,
            name: self.name,
            aaguid: self.aaguid,
            sign_count,
            backup_eligible: self.backup_eligible,
            backup_state: self.backup_state,
            last_used_at: self.last_used_at.map(IsoDateTime::from_timestamp),
            created_at: IsoDateTime::from_timestamp(self.created_at),
        })
    }
}

#[derive(Debug)]
struct CredentialIdRow {
    credential_id: String,
}

impl FromRow for CredentialIdRow {
    fn from_row(row: &Row) -> laravel::Result<Self> {
        Ok(Self {
            credential_id: row.try_get("credential_id")?,
        })
    }
}

#[derive(Debug)]
struct CredentialJsonRow {
    credential_json: String,
}

impl FromRow for CredentialJsonRow {
    fn from_row(row: &Row) -> laravel::Result<Self> {
        Ok(Self {
            credential_json: row.try_get("credential_json")?,
        })
    }
}

fn credential_exists_error(error: &laravel::Error) -> bool {
    db::is_unique_violation(error)
}

fn map_registration_error(error: &WebauthnError) -> AuthError {
    match error {
        WebauthnError::InvalidRPOrigin
        | WebauthnError::InvalidRPIDHash
        | WebauthnError::CredentialCrossOrigin => AuthError::PasskeyOriginMismatch,
        WebauthnError::CredentialExcludedFromRequest => AuthError::Conflict,
        _ => AuthError::InvalidPasskey,
    }
}

fn map_authentication_error(error: &WebauthnError) -> (AuthError, &'static str) {
    match error {
        WebauthnError::InvalidRPOrigin
        | WebauthnError::InvalidRPIDHash
        | WebauthnError::CredentialCrossOrigin => {
            (AuthError::PasskeyOriginMismatch, "origin mismatch")
        }
        WebauthnError::CredentialPossibleCompromise
        | WebauthnError::CredentialCounterUpdateFailure => (
            AuthError::PasskeyCounterRegression,
            "signature counter regression",
        ),
        _ => (AuthError::InvalidPasskey, "assertion verification failed"),
    }
}

fn stored_handle_matches(stored_handle: &str, presented: &[u8]) -> bool {
    URL_SAFE_NO_PAD
        .decode(stored_handle.as_bytes())
        .ok()
        .is_some_and(|decoded| bool::from(decoded.as_slice().ct_eq(presented)))
}

fn presented_handle_is_valid(row: &PasskeyRow, presented: &[u8]) -> bool {
    if stored_handle_matches(&row.user_handle, presented) {
        return true;
    }
    all_app_key_bytes()
        .is_ok_and(|keys| verify_user_handle(&keys, row.user_id, presented))
}

enum AuthenticationOutcome {
    Success {
        user: Box<AuthUser>,
        passkey: PasskeyDto,
    },
    Failed {
        error: AuthError,
        actor_id: Option<UserId>,
        target_id: Option<String>,
        reason: &'static str,
    },
}

/// Passkey registration, authentication, listing, and deletion backed by the
/// static [`PasskeyConfig`] relying party.
#[derive(Debug, Clone)]
pub struct PasskeyService {
    config: PasskeyConfig,
}

impl PasskeyService {
    /// Create a passkey service from validated-on-use static configuration.
    #[must_use]
    pub const fn new(config: PasskeyConfig) -> Self {
        Self { config }
    }

    /// Begin a passkey registration ceremony for `user`.
    ///
    /// Existing credentials are excluded, the credential is discoverable
    /// (resident key), user verification is required, and ES256/RS256 are
    /// accepted.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::InvalidConfig`] when the relying party configuration
    /// or application key is invalid, or a database/internal error when the
    /// challenge cannot be persisted or built.
    pub async fn begin_registration(
        &self,
        user: &AuthUser,
    ) -> Result<RegistrationChallenge, AuthError> {
        let relying_party = build_relying_party(&self.config)?;
        let key = app_key_bytes()?;
        let raw_handle = compute_user_handle(&key, user.id);
        let user_handle = URL_SAFE_NO_PAD.encode(&raw_handle);

        let user_id = user.id.as_uuid();
        let excluded_rows = db::query!(
            "SELECT credential_id FROM user_passkeys WHERE user_id = {user_id}"
        )
        .select_as::<CredentialIdRow>()
        .await
        .map_err(|error| database_error(&error))?;
        let exclude_credentials: Vec<Vec<u8>> = excluded_rows
            .into_iter()
            .filter_map(
                |row| match URL_SAFE_NO_PAD.decode(row.credential_id.as_bytes()) {
                    Ok(id) => Some(id),
                    Err(error) => {
                        tracing::warn!(%error, "skipping malformed stored passkey credential id");
                        None
                    }
                },
            )
            .collect();

        let user_name = if user.email.trim().is_empty() {
            user.name.as_str()
        } else {
            user.email.as_str()
        };
        let display_name = if user.name.trim().is_empty() {
            user.email.as_str()
        } else {
            user.name.as_str()
        };

        let builder = relying_party
            .new_challenge_register_builder(&raw_handle, user_name, display_name)
            .map_err(|error| match error {
                WebauthnError::InvalidUsername => AuthError::Validation(
                    "user name is required to register a passkey".to_owned(),
                ),
                other => AuthError::Internal(format!(
                    "passkey registration challenge failed: {other}"
                )),
            })?
            .attestation(AttestationConveyancePreference::None)
            .user_verification_policy(UserVerificationPolicy::Required)
            .exclude_credentials(Some(exclude_credentials))
            .credential_algorithms(vec![COSEAlgorithm::ES256, COSEAlgorithm::RS256])
            .require_resident_key(true);

        let (challenge, state) = relying_party
            .generate_challenge_register(builder)
            .map_err(|error| {
                AuthError::Internal(format!("passkey registration challenge failed: {error}"))
            })?;

        Ok(RegistrationChallenge {
            options: browser_options(&challenge.public_key)?,
            session_state: RegistrationSessionState {
                state,
                user_handle,
                user_id: user.id,
            },
        })
    }

    /// Verify the browser's registration response and persist the passkey.
    ///
    /// The ceremony state must belong to `user`, the name must be non-empty
    /// after trimming and at most 100 characters, and the credential ID must
    /// not already exist.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::InvalidPasskey`] when the state belongs to another
    /// user, the user handle does not verify, or the credential assertion is
    /// invalid; [`AuthError::PasskeyOriginMismatch`] for a disallowed origin;
    /// [`AuthError::Validation`] for a bad name; [`AuthError::Conflict`] for a
    /// duplicate credential; and configuration, database, or audit errors when
    /// those operations fail.
    pub async fn finish_registration(
        &self,
        user: &AuthUser,
        name: &str,
        credential: &RegisterPublicKeyCredential,
        session_state: &RegistrationSessionState,
        audit: Option<&AuditRegistry>,
    ) -> Result<PasskeyDto, AuthError> {
        if session_state.user_id != user.id {
            return Err(AuthError::InvalidPasskey);
        }

        let name = name.trim();
        if name.is_empty() || name.chars().count() > 100 {
            return Err(AuthError::Validation(
                "passkey name must be between 1 and 100 characters".to_owned(),
            ));
        }

        let handle_bytes = URL_SAFE_NO_PAD
            .decode(session_state.user_handle.as_bytes())
            .map_err(|_| AuthError::InvalidPasskey)?;
        let keys = all_app_key_bytes()?;
        if !verify_user_handle(&keys, user.id, &handle_bytes) {
            return Err(AuthError::InvalidPasskey);
        }

        let relying_party = build_relying_party(&self.config)?;
        let record = relying_party
            .register_credential(credential, &session_state.state, None)
            .map_err(|error| map_registration_error(&error))?;

        let credential_id = URL_SAFE_NO_PAD.encode(&record.cred_id);
        let existing = db::query!(
            "SELECT credential_id FROM user_passkeys WHERE credential_id = {credential_id} LIMIT 1"
        )
        .select_one_as::<CredentialIdRow>()
        .await
        .map_err(|error| database_error(&error))?;
        if existing.is_some() {
            return Err(AuthError::Conflict);
        }

        let aaguid = extract_aaguid(&credential.response.attestation_object);
        let credential_json = serde_json::to_string(&record).map_err(|error| {
            AuthError::Internal(format!("failed to serialize passkey credential: {error}"))
        })?;
        let passkey_id = PasskeyId::new();
        let id = passkey_id.as_uuid();
        let user_uuid = user.id.as_uuid();
        let sign_count = i64::from(record.counter);
        let backup_eligible = record.backup_eligible;
        let backup_state = record.backup_state;
        let user_handle = session_state.user_handle.as_str();

        let result = db::query!(
            "INSERT INTO user_passkeys \
             (id, user_id, name, credential_id, user_handle, aaguid, credential, sign_count, \
              backup_eligible, backup_state) \
             VALUES ({id}, {user_uuid}, {name}, {credential_id}, {user_handle}, {aaguid}, \
                     {credential_json}::jsonb, {sign_count}, {backup_eligible}, {backup_state}) \
             RETURNING id, user_id, name, credential_id, user_handle, aaguid, \
                       credential::text AS credential_json, sign_count, backup_eligible, \
                       backup_state, last_used_at, created_at"
        )
        .insert_returning_as::<PasskeyRow>()
        .await;

        let row = match result {
            Ok(Some(row)) => row,
            Ok(None) => {
                return Err(AuthError::Internal(
                    "passkey insert returned no row".to_owned(),
                ));
            }
            Err(error) if credential_exists_error(&error) => return Err(AuthError::Conflict),
            Err(error) => return Err(database_error(&error)),
        };

        let dto = row.into_dto()?;
        let metadata = json!({
            "passkey_id": dto.id.to_string(),
            "aaguid": dto.aaguid,
            "sign_count": dto.sign_count,
            "backup_eligible": dto.backup_eligible,
            "backup_state": dto.backup_state,
        });
        emit_audit(
            audit,
            audit_actions::PASSKEY_REGISTERED,
            Some(user.id),
            Some("passkey"),
            Some(&dto.id.to_string()),
            metadata,
        )
        .await?;

        Ok(dto)
    }

    /// Begin an authentication ceremony, optionally bound to `user`.
    ///
    /// Without a user, the challenge allows discoverable credentials.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::InvalidConfig`] when the relying party is invalid,
    /// [`AuthError::Internal`] when the challenge cannot be built, or
    /// [`AuthError::Database`] when stored credentials cannot be loaded.
    pub async fn begin_authentication(
        &self,
        user: Option<&AuthUser>,
    ) -> Result<AuthenticationChallenge, AuthError> {
        let relying_party = build_relying_party(&self.config)?;

        let credentials = match user {
            Some(user) => {
                let user_id = user.id.as_uuid();
                let rows = db::query!(
                    "SELECT credential::text AS credential_json \
                     FROM user_passkeys WHERE user_id = {user_id} ORDER BY created_at ASC, id ASC"
                )
                .select_as::<CredentialJsonRow>()
                .await
                .map_err(|error| database_error(&error))?;
                rows.into_iter()
                    .filter_map(|row| match serde_json::from_str::<Credential>(&row.credential_json)
                    {
                        Ok(credential) => Some(credential),
                        Err(error) => {
                            tracing::warn!(%error, "skipping malformed stored passkey credential");
                            None
                        }
                    })
                    .collect()
            }
            None => Vec::new(),
        };

        let builder = relying_party
            .new_challenge_authenticate_builder(credentials, Some(UserVerificationPolicy::Required))
            .map_err(|error| {
                AuthError::Internal(format!("passkey authentication challenge failed: {error}"))
            })?
            .allow_backup_eligible_upgrade(true);

        let (challenge, state) = relying_party
            .generate_challenge_authenticate(builder)
            .map_err(|error| {
                AuthError::Internal(format!("passkey authentication challenge failed: {error}"))
            })?;

        Ok(AuthenticationChallenge {
            options: browser_options(&challenge.public_key)?,
            session_state: AuthenticationSessionState {
                state,
                expected_user_id: user.map(|user| user.id),
            },
        })
    }

    /// Verify an authentication assertion, advance the signature counter, and
    /// return the owning user and passkey.
    ///
    /// The credential row is locked with `FOR UPDATE` inside a transaction so
    /// concurrent assertions cannot reuse a counter. Origin/RP-ID failures map
    /// to [`AuthError::PasskeyOriginMismatch`]; a non-increasing counter or a
    /// stored credential that moved backwards maps to
    /// [`AuthError::PasskeyCounterRegression`]. Audit failures for rejected
    /// assertions never mask the authentication error.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::InvalidPasskey`] when the credential does not
    /// exist, does not belong to the expected user, its stored data is invalid,
    /// its user handle mismatches, or the assertion does not verify;
    /// [`AuthError::PasskeyOriginMismatch`] or
    /// [`AuthError::PasskeyCounterRegression`] for those specific assertion
    /// failures; [`AuthError::InvalidConfig`] for relying party/key
    /// configuration errors; and database or audit errors when persistence or
    /// auditing fails.
    pub async fn finish_authentication(
        &self,
        credential: &PublicKeyCredential,
        session_state: &AuthenticationSessionState,
        audit: Option<&AuditRegistry>,
    ) -> Result<(AuthUser, PasskeyDto), AuthError> {
        let relying_party = build_relying_party(&self.config)?;
        let credential_id = URL_SAFE_NO_PAD.encode(credential.get_credential_id());
        let expected_user = session_state.expected_user_id;

        let outcome = db::transaction(async move |tx| {
            let row = db::query!(
                tx,
                "SELECT id, user_id, name, credential_id, user_handle, aaguid, \
                        credential::text AS credential_json, sign_count, backup_eligible, \
                        backup_state, last_used_at, created_at \
                 FROM user_passkeys WHERE credential_id = {credential_id} FOR UPDATE"
            )
            .select_one_as::<PasskeyRow>()
            .await?;

            let Some(row) = row else {
                return Ok(AuthenticationOutcome::Failed {
                    error: AuthError::InvalidPasskey,
                    actor_id: expected_user,
                    target_id: None,
                    reason: "passkey not found",
                });
            };

            if let Some(expected) = expected_user
                && row.user_id != expected
            {
                return Ok(AuthenticationOutcome::Failed {
                    error: AuthError::InvalidPasskey,
                    actor_id: Some(expected),
                    target_id: Some(row.id.to_string()),
                    reason: "passkey does not belong to expected user",
                });
            }

            let owner_id = row.user_id.as_uuid();
            let owner = db::query!(
                tx,
                "SELECT id, name, email, password_hash, remember_token, email_verified_at, \
                        two_factor_secret, two_factor_confirmed_at, locale, timezone, \
                        is_platform_admin, anonymized_at \
                 FROM users WHERE id = {owner_id} AND anonymized_at IS NULL"
            )
            .select_one_as::<AuthUser>()
            .await?;

            let Some(owner) = owner else {
                return Ok(AuthenticationOutcome::Failed {
                    error: AuthError::InvalidPasskey,
                    actor_id: Some(row.user_id),
                    target_id: Some(row.id.to_string()),
                    reason: "passkey owner is missing or anonymized",
                });
            };

            let mut stored: Credential = match serde_json::from_str(&row.credential_json) {
                Ok(stored) => stored,
                Err(_) => {
                    return Ok(AuthenticationOutcome::Failed {
                        error: AuthError::InvalidPasskey,
                        actor_id: Some(row.user_id),
                        target_id: Some(row.id.to_string()),
                        reason: "stored credential is invalid",
                    });
                }
            };

            if let Some(handle) = credential.get_user_unique_id()
                && !presented_handle_is_valid(&row, handle)
            {
                return Ok(AuthenticationOutcome::Failed {
                    error: AuthError::InvalidPasskey,
                    actor_id: Some(row.user_id),
                    target_id: Some(row.id.to_string()),
                    reason: "user handle mismatch",
                });
            }

            let result = match relying_party.authenticate_single_credential(
                credential,
                &session_state.state,
                &stored,
            ) {
                Ok(result) => result,
                Err(error) => {
                    let (auth_error, reason) = map_authentication_error(&error);
                    return Ok(AuthenticationOutcome::Failed {
                        error: auth_error,
                        actor_id: Some(row.user_id),
                        target_id: Some(row.id.to_string()),
                        reason,
                    });
                }
            };

            let stored_sign_count = match u32::try_from(row.sign_count) {
                Ok(count) => count,
                Err(_) => {
                    return Ok(AuthenticationOutcome::Failed {
                        error: AuthError::PasskeyCounterRegression,
                        actor_id: Some(row.user_id),
                        target_id: Some(row.id.to_string()),
                        reason: "stored signature counter is out of range",
                    });
                }
            };
            let new_sign_count = result.counter();
            if !is_valid_sign_count_transition(stored_sign_count, new_sign_count) {
                return Ok(AuthenticationOutcome::Failed {
                    error: AuthError::PasskeyCounterRegression,
                    actor_id: Some(row.user_id),
                    target_id: Some(row.id.to_string()),
                    reason: "signature counter regression",
                });
            }

            stored.counter = new_sign_count;
            stored.backup_state = result.backup_state();
            stored.backup_eligible = result.backup_eligible();
            let credential_json = match serde_json::to_string(&stored) {
                Ok(json) => json,
                Err(_) => {
                    return Ok(AuthenticationOutcome::Failed {
                        error: AuthError::Internal(
                            "failed to serialize updated passkey credential".to_owned(),
                        ),
                        actor_id: Some(row.user_id),
                        target_id: Some(row.id.to_string()),
                        reason: "credential serialization failed",
                    });
                }
            };
            let backup_state = result.backup_state();
            let backup_eligible = result.backup_eligible();
            let row_id = row.id.as_uuid();
            let stored_credential_id = row.credential_id.as_str();
            let new_sign_count_i64 = i64::from(new_sign_count);

            let updated = db::query!(
                tx,
                "UPDATE user_passkeys SET credential = {credential_json}::jsonb, \
                        sign_count = {new_sign_count_i64}, backup_eligible = {backup_eligible}, \
                        backup_state = {backup_state}, last_used_at = now(), updated_at = now() \
                 WHERE id = {row_id} AND credential_id = {stored_credential_id} \
                 RETURNING id, user_id, name, credential_id, user_handle, aaguid, \
                           credential::text AS credential_json, sign_count, backup_eligible, \
                           backup_state, last_used_at, created_at"
            )
            .update_returning_as::<PasskeyRow>()
            .await?;

            let Some(updated) = updated else {
                return Ok(AuthenticationOutcome::Failed {
                    error: AuthError::InvalidPasskey,
                    actor_id: Some(row.user_id),
                    target_id: Some(row.id.to_string()),
                    reason: "passkey update matched no row",
                });
            };

            let passkey = match updated.into_dto() {
                Ok(passkey) => passkey,
                Err(error) => {
                    return Ok(AuthenticationOutcome::Failed {
                        error,
                        actor_id: Some(row.user_id),
                        target_id: Some(row.id.to_string()),
                        reason: "stored passkey row is invalid",
                    });
                }
            };

            Ok(AuthenticationOutcome::Success {
                user: Box::new(owner),
                passkey,
            })
        })
        .await
        .map_err(|error| database_error(&error))?;

        match outcome {
            AuthenticationOutcome::Success { user, passkey } => {
                let metadata = json!({
                    "passkey_id": passkey.id.to_string(),
                    "aaguid": passkey.aaguid,
                    "sign_count": passkey.sign_count,
                    "backup_eligible": passkey.backup_eligible,
                    "backup_state": passkey.backup_state,
                });
                emit_audit(
                    audit,
                    audit_actions::PASSKEY_AUTHENTICATED,
                    Some(user.id),
                    Some("passkey"),
                    Some(&passkey.id.to_string()),
                    metadata,
                )
                .await?;
                Ok((*user, passkey))
            }
            AuthenticationOutcome::Failed {
                error,
                actor_id,
                target_id,
                reason,
            } => {
                let metadata = json!({ "reason": reason });
                let _ = emit_audit(
                    audit,
                    audit_actions::PASSKEY_FAILED,
                    actor_id,
                    Some("passkey"),
                    target_id.as_deref(),
                    metadata,
                )
                .await;
                Err(error)
            }
        }
    }

    /// List a user's registered passkeys in creation order.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::Database`] when the query fails or a stored row
    /// cannot be mapped to a DTO.
    pub async fn list_for_user(&self, user_id: UserId) -> Result<Vec<PasskeyDto>, AuthError> {
        let user_id = user_id.as_uuid();
        let rows = db::query!(
            "SELECT id, user_id, name, credential_id, user_handle, aaguid, \
                    credential::text AS credential_json, sign_count, backup_eligible, \
                    backup_state, last_used_at, created_at \
             FROM user_passkeys WHERE user_id = {user_id} ORDER BY created_at ASC, id ASC"
        )
        .select_as::<PasskeyRow>()
        .await
        .map_err(|error| database_error(&error))?;

        rows.into_iter()
            .map(PasskeyRow::into_dto)
            .collect::<Result<Vec<_>, _>>()
    }

    /// Delete a passkey owned by `user_id`.
    ///
    /// Ownership is enforced in SQL (`WHERE id = ... AND user_id = ...`), so a
    /// passkey belonging to another user is reported as not found and never
    /// removed. Emits `PASSKEY_DELETED` only when a row was deleted.
    ///
    /// # Errors
    ///
    /// Returns [`AuthError::Database`] when the delete fails or
    /// [`AuthError::Internal`] when the audit event cannot be dispatched.
    pub async fn delete_passkey(
        &self,
        user_id: UserId,
        passkey_id: PasskeyId,
        audit: Option<&AuditRegistry>,
    ) -> Result<bool, AuthError> {
        let user_uuid = user_id.as_uuid();
        let passkey_uuid = passkey_id.as_uuid();
        let deleted = db::query!(
            "DELETE FROM user_passkeys WHERE id = {passkey_uuid} AND user_id = {user_uuid}"
        )
        .delete()
        .await
        .map_err(|error| database_error(&error))?;

        if deleted == 0 {
            return Ok(false);
        }

        let metadata = json!({ "passkey_id": passkey_id.to_string() });
        emit_audit(
            audit,
            audit_actions::PASSKEY_DELETED,
            Some(user_id),
            Some("passkey"),
            Some(&passkey_id.to_string()),
            metadata,
        )
        .await?;

        Ok(true)
    }
}

async fn current_audit_registry() -> Option<AuditRegistry> {
    laravel::resolve::<AuditRegistry>()
        .await
        .ok()
        .map(|registry| (*registry).clone())
}

/// `POST /user/passkeys/options` — begin passkey registration for the signed-in
/// user and store the ceremony state in the session.
///
/// # Errors
///
/// Returns the mapped auth error when the user is unauthenticated, the feature
/// is misconfigured, or the challenge cannot be generated.
pub async fn registration_options(
    user: Authenticated<AuthUser>,
    session: Session,
    service: Inject<PasskeyService>,
) -> laravel::Result<Json<Value>> {
    let challenge = service
        .begin_registration(&user.0)
        .await
        .map_err(AuthError::into_laravel)?;
    session.put(PASSKEY_REGISTER_SESSION_KEY, &challenge.session_state);
    Ok(Json(challenge.options))
}

/// `POST /user/passkeys` — verify a registration response with a single-use
/// session ceremony state and store the new passkey.
///
/// Expects a JSON body `{ "name": "...", "credential": <RegisterPublicKeyCredential> }`.
///
/// # Errors
///
/// Returns the mapped auth error when the user is unauthenticated, the session
/// ceremony state is missing, the body is malformed, or registration fails.
pub async fn store_passkey(
    user: Authenticated<AuthUser>,
    session: Session,
    service: Inject<PasskeyService>,
    request: Request,
) -> laravel::Result<Created<PasskeyDto>> {
    let session_state: RegistrationSessionState = session
        .pull(PASSKEY_REGISTER_SESSION_KEY)
        .ok_or_else(|| AuthError::InvalidPasskey.into_laravel())?;
    let body: Value = request.json()?;
    let name = body
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| AuthError::Validation("passkey name is required".to_owned()).into_laravel())?;
    let credential_value = body
        .get("credential")
        .cloned()
        .ok_or_else(|| AuthError::InvalidPasskey.into_laravel())?;
    let credential: RegisterPublicKeyCredential = serde_json::from_value(credential_value)
        .map_err(|_| AuthError::InvalidPasskey.into_laravel())?;

    let registry = current_audit_registry().await;
    let dto = service
        .finish_registration(
            &user.0,
            name,
            &credential,
            &session_state,
            registry.as_ref(),
        )
        .await
        .map_err(AuthError::into_laravel)?;
    Ok(Created(dto))
}

/// `DELETE /user/passkeys/{id}` — delete a passkey owned by the signed-in user.
///
/// # Errors
///
/// Returns `404` when the passkey does not exist or is owned by another user,
/// or the mapped auth error when the delete or audit fails.
pub async fn delete_passkey_handler(
    user: Authenticated<AuthUser>,
    Params(passkey_id): Params<PasskeyId>,
    service: Inject<PasskeyService>,
) -> laravel::Result<NoContent> {
    let registry = current_audit_registry().await;
    let deleted = service
        .delete_passkey(user.id, passkey_id, registry.as_ref())
        .await
        .map_err(AuthError::into_laravel)?;
    if deleted {
        Ok(NoContent)
    } else {
        Err(AuthError::NotFound.into_laravel())
    }
}

/// `POST /passkeys/login/options` — begin passkey authentication, bound to the
/// signed-in user when present or discoverable otherwise.
///
/// # Errors
///
/// Returns the mapped auth error when the challenge cannot be generated.
pub async fn login_options(
    user: Option<Authenticated<AuthUser>>,
    session: Session,
    service: Inject<PasskeyService>,
) -> laravel::Result<Json<Value>> {
    let challenge = service
        .begin_authentication(user.as_ref().map(|authenticated| &authenticated.0))
        .await
        .map_err(AuthError::into_laravel)?;
    session.put(PASSKEY_AUTH_SESSION_KEY, &challenge.session_state);
    Ok(Json(challenge.options))
}

/// `POST /passkeys/login` — verify a passkey assertion from a single-use
/// session ceremony state, log the user in, and regenerate the session.
///
/// Expects a JSON body containing the browser's `PublicKeyCredential`.
///
/// # Errors
///
/// Returns the mapped auth error when the session ceremony state is missing,
/// the assertion is invalid or does not verify, the user cannot be logged in,
/// or the session cannot be regenerated.
pub async fn login_passkey(
    auth: Auth<AuthUser>,
    session: Session,
    service: Inject<PasskeyService>,
    request: Request,
) -> laravel::Result<Json<Value>> {
    let rate_key = format!("kit_auth:passkey:login:ip:{}", request.ip());
    match rate_limit::attempt(&rate_key, Limit::per_minute(10)).await {
        Ok(Ok(_)) => {}
        Ok(Err(_)) => return Err(AuthError::RateLimited.into_laravel()),
        Err(error) => return Err(AuthError::Internal(error.to_string()).into_laravel()),
    }

    let session_state: AuthenticationSessionState = session
        .pull(PASSKEY_AUTH_SESSION_KEY)
        .ok_or_else(|| AuthError::InvalidPasskey.into_laravel())?;
    let body: Value = request.json()?;
    let credential: PublicKeyCredential = serde_json::from_value(body)
        .map_err(|_| AuthError::InvalidPasskey.into_laravel())?;

    let registry = current_audit_registry().await;
    let (user, passkey) = service
        .finish_authentication(&credential, &session_state, registry.as_ref())
        .await
        .map_err(AuthError::into_laravel)?;

    auth.login(&user).await?;
    session.regenerate()?;

    Ok(Json(json!({
        "authenticated": true,
        "userId": user.id,
        "passkey": passkey,
    })))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    fn test_config(
        rp_id: &str,
        origins: &[&str],
        allow_insecure_localhost: bool,
    ) -> PasskeyConfig {
        PasskeyConfig {
            rp_id: rp_id.to_owned(),
            rp_name: "Example".to_owned(),
            allowed_origins: origins.iter().map(|origin| (*origin).to_owned()).collect(),
            timeout_ms: 60_000,
            allow_insecure_localhost,
        }
    }

    #[test]
    fn build_relying_party_fails_closed_on_invalid_config() {
        assert!(matches!(
            build_relying_party(&PasskeyConfig::default()),
            Err(AuthError::InvalidConfig(_))
        ));

        let empty_rp = test_config("", &["https://example.com"], false);
        assert!(matches!(
            build_relying_party(&empty_rp),
            Err(AuthError::InvalidConfig(_))
        ));

        let wildcard_rp = test_config("*.example.com", &["https://example.com"], false);
        assert!(matches!(
            build_relying_party(&wildcard_rp),
            Err(AuthError::InvalidConfig(_))
        ));

        let no_origins = test_config("example.com", &[], false);
        assert!(matches!(
            build_relying_party(&no_origins),
            Err(AuthError::InvalidConfig(_))
        ));

        let wildcard_origin = test_config("example.com", &["https://*.example.com"], false);
        assert!(matches!(
            build_relying_party(&wildcard_origin),
            Err(AuthError::InvalidConfig(_))
        ));

        let http_remote = test_config("example.com", &["http://example.com"], false);
        assert!(matches!(
            build_relying_party(&http_remote),
            Err(AuthError::InvalidConfig(_))
        ));

        for origin in [
            "https://example.com/app",
            "https://example.com/?a=1",
            "https://example.com/#section",
        ] {
            let config = test_config("example.com", &[origin], false);
            assert!(
                matches!(build_relying_party(&config), Err(AuthError::InvalidConfig(_))),
                "{origin} should be rejected"
            );
        }

        let http_localhost = test_config("localhost", &["http://localhost:3000"], false);
        assert!(matches!(
            build_relying_party(&http_localhost),
            Err(AuthError::InvalidConfig(_))
        ));
    }

    #[test]
    fn build_relying_party_accepts_https_and_allowed_loopback() {
        let https = test_config("example.com", &["https://example.com"], false);
        let rp = build_relying_party(&https).expect("https config builds");
        assert_eq!(rp.rp_name(), "Example");
        assert_eq!(rp.get_allowed_origins().len(), 1);

        for origin in [
            "http://localhost:3000",
            "http://127.0.0.1:8080",
            "http://[::1]:5173",
        ] {
            let loopback = test_config("localhost", &[origin], true);
            let rp = build_relying_party(&loopback).expect("allowed loopback builds");
            assert_eq!(rp.get_allowed_origins().len(), 1);
        }
    }

    #[test]
    fn user_handle_is_deterministic_keyed_and_rotation_safe() {
        let user_one = UserId::new();
        let user_two = UserId::new();
        let key_one = b"first-application-key".to_vec();
        let key_two = b"rotated-application-key".to_vec();

        let handle_one = compute_user_handle(&key_one, user_one);
        assert_eq!(handle_one.len(), 32);
        assert_eq!(handle_one, compute_user_handle(&key_one, user_one));
        assert_ne!(handle_one, compute_user_handle(&key_one, user_two));
        assert_ne!(handle_one, compute_user_handle(&key_two, user_one));

        assert!(verify_user_handle(
            std::slice::from_ref(&key_one),
            user_one,
            &handle_one
        ));
        assert!(!verify_user_handle(std::slice::from_ref(&key_one), user_two, &handle_one));
        assert!(!verify_user_handle(std::slice::from_ref(&key_two), user_one, &handle_one));
        assert!(!verify_user_handle(std::slice::from_ref(&key_one), user_one, &[0u8; 32]));

        // Rotation: the active key changed, but the old key is still accepted.
        let keys = vec![key_two, key_one];
        assert!(verify_user_handle(&keys, user_one, &handle_one));
    }

    #[test]
    fn sign_count_transitions_reject_regressions_and_stuck_counters() {
        assert!(is_valid_sign_count_transition(0, 0));
        assert!(is_valid_sign_count_transition(0, 1));
        assert!(is_valid_sign_count_transition(1, 2));
        assert!(is_valid_sign_count_transition(5, 6));
        assert!(!is_valid_sign_count_transition(5, 5));
        assert!(!is_valid_sign_count_transition(5, 4));
        assert!(!is_valid_sign_count_transition(1, 0));
    }

    fn cbor_attestation_object(auth_data: Vec<u8>) -> Vec<u8> {
        let mut map = BTreeMap::new();
        map.insert(
            serde_cbor_2::Value::Text("authData".to_owned()),
            serde_cbor_2::Value::Bytes(auth_data),
        );
        serde_cbor_2::to_vec(&serde_cbor_2::Value::Map(map)).expect("cbor map serializes")
    }

    #[test]
    fn extract_aaguid_reads_attested_credential_data() {
        let mut auth_data = vec![0u8; 37];
        auth_data[32] = 0x40;
        let aaguid = [
            0x01, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0a, 0x0b, 0x0c, 0x0d, 0x0e,
            0x0f, 0x10,
        ];
        auth_data.extend_from_slice(&aaguid);
        let object = cbor_attestation_object(auth_data);
        assert_eq!(
            extract_aaguid(&object),
            "01020304-0506-0708-090a-0b0c0d0e0f10"
        );

        let nil_uuid = "00000000-0000-0000-0000-000000000000";

        // Missing AT flag.
        let mut no_attestation = vec![0u8; 37];
        no_attestation[32] = 0x01;
        no_attestation.extend_from_slice(&aaguid);
        assert_eq!(
            extract_aaguid(&cbor_attestation_object(no_attestation)),
            nil_uuid
        );

        // Truncated authData and invalid CBOR.
        assert_eq!(
            extract_aaguid(&cbor_attestation_object(vec![0u8; 20])),
            nil_uuid
        );
        assert_eq!(extract_aaguid(&[]), nil_uuid);
        assert_eq!(extract_aaguid(&[0xff, 0x00, 0x01]), nil_uuid);
    }

    #[test]
    fn session_state_debug_redacts_challenge_and_handle() {
        let config = test_config("example.com", &["https://example.com"], false);
        let rp = build_relying_party(&config).expect("valid config");

        let register_builder = rp
            .new_challenge_register_builder(b"raw-handle", "user@example.com", "Test User")
            .expect("register builder");
        let (_, registration_state) = rp
            .generate_challenge_register(register_builder)
            .expect("registration challenge");
        let registration = RegistrationSessionState {
            state: registration_state,
            user_handle: "secret-user-handle".to_owned(),
            user_id: UserId::new(),
        };
        let debug = format!("{registration:?}");
        assert!(debug.contains("RegistrationSessionState"));
        assert!(debug.contains("[redacted]"));
        assert!(!debug.contains("secret-user-handle"));

        let authenticate_builder = rp
            .new_challenge_authenticate_builder(
                Vec::new(),
                Some(UserVerificationPolicy::Required),
            )
            .expect("authenticate builder")
            .allow_backup_eligible_upgrade(true);
        let (_, authentication_state) = rp
            .generate_challenge_authenticate(authenticate_builder)
            .expect("authentication challenge");
        let authentication = AuthenticationSessionState {
            state: authentication_state,
            expected_user_id: Some(UserId::new()),
        };
        let debug = format!("{authentication:?}");
        assert!(debug.contains("AuthenticationSessionState"));
        assert!(debug.contains("[redacted]"));
        assert!(!debug.contains("challenge"));
    }

    #[test]
    fn browser_options_strip_nulls_and_transports() {
        let mut options = json!({
            "rp": { "id": "example.com", "name": "Example" },
            "hints": null,
            "allowCredentials": [
                { "type": "public-key", "id": "abc", "transports": ["usb"] },
                { "type": "public-key", "id": "def", "transports": null }
            ],
            "extensions": { "appid": null, "credentialProtectionPolicy": "userVerificationOptional" }
        });
        remove_nulls(&mut options);
        strip_allow_credential_transports(&mut options);

        assert!(options.get("hints").is_none());
        assert!(options["extensions"].get("appid").is_none());
        for descriptor in options["allowCredentials"]
            .as_array()
            .expect("allowCredentials array")
        {
            assert!(descriptor.get("transports").is_none());
        }
    }
}
