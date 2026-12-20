//! Key-rotation-safe AES-256-GCM envelope encryption for OAuth tokens, plus
//! PKCE (RFC 7636) and CSRF state helpers.

use std::collections::BTreeMap;
use std::fmt;

use aes_gcm::aead::{Aead, Payload};
use aes_gcm::{Aes256Gcm, Key, KeyInit, Nonce};
use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD as BASE64_STANDARD, URL_SAFE_NO_PAD};
use kit_core::tenancy::AccountId;
use laravel::config::Env;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use uuid::Uuid;
use zeroize::{Zeroize, Zeroizing};

const ENVELOPE_PREFIX: &[u8] = b"v1:";
const NONCE_LEN: usize = 12;
const TAG_LEN: usize = 16;
const KEY_LEN: usize = 32;
const AAD_DOMAIN: &str = "kit-oauth-v1";
const PKCE_VERIFIER_BYTES: usize = 32;
const STATE_TOKEN_BYTES: usize = 32;

/// Errors raised by [`OAuthTokenKeyring`] and the PKCE/state helpers.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CryptoError {
    /// A key identifier is empty or contains characters outside `[A-Za-z0-9._-]`.
    #[error("invalid encryption key id `{0}`: expected 1-64 characters of [A-Za-z0-9._-]")]
    InvalidKeyId(String),
    /// A base64-encoded key could not be decoded or did not decode to 32 bytes.
    #[error("invalid base64 key `{label}`: expected 32 decoded bytes")]
    InvalidKeyMaterial {
        /// Human-readable label for the key that failed validation.
        label: &'static str,
    },
    /// System randomness failed while generating a nonce, verifier, or state.
    #[error("failed to generate secure randomness")]
    RandomnessFailed,
    /// AEAD encryption failed.
    #[error("failed to encrypt oauth token material")]
    EncryptionFailed,
    /// Envelope framing is invalid.
    #[error("malformed encrypted oauth token envelope")]
    MalformedEnvelope,
    /// The envelope references an unknown key id.
    #[error("unknown encryption key id `{0}`")]
    UnknownKeyId(String),
    /// AEAD decryption, tag verification, or AAD binding failed.
    #[error("failed to decrypt oauth token material")]
    DecryptionFailed,
    /// Decrypted bytes were not valid UTF-8 token text.
    #[error("decrypted oauth token material is not valid UTF-8")]
    InvalidPlaintext,
}

/// A secret string that zeroizes on drop and never prints or serializes its
/// value.
///
/// There is intentionally no `Display` and no `Serialize` implementation:
/// accidental logging requires an explicit [`SecretString::expose_secret`]
/// call, which is easy to grep for in review.
#[derive(Clone, Default)]
pub struct SecretString(String);

impl SecretString {
    /// Wrap `value`.
    #[must_use]
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    /// Borrow the secret value.
    #[must_use]
    pub fn expose_secret(&self) -> &str {
        &self.0
    }

    /// Whether the secret is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Number of bytes in the secret.
    #[must_use]
    pub fn len(&self) -> usize {
        self.0.len()
    }
}

/// Constant-time comparison so equality checks never leak timing.
impl PartialEq for SecretString {
    fn eq(&self, other: &Self) -> bool {
        use subtle::ConstantTimeEq;

        self.0.len() == other.0.len() && bool::from(self.0.as_bytes().ct_eq(other.0.as_bytes()))
    }
}

impl Eq for SecretString {}

impl fmt::Debug for SecretString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("\"[redacted]\"")
    }
}

impl Drop for SecretString {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

/// The kind of secret an envelope protects, authenticated as AAD.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EnvelopePurpose {
    /// OAuth access token.
    AccessToken,
    /// OAuth refresh token.
    RefreshToken,
    /// OpenID Connect ID token.
    IdToken,
    /// PKCE code verifier stored on `oauth_states`.
    PkceVerifier,
}

impl EnvelopePurpose {
    /// Stable AAD label for this purpose.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::AccessToken => "access_token",
            Self::RefreshToken => "refresh_token",
            Self::IdToken => "id_token",
            Self::PkceVerifier => "pkce_verifier",
        }
    }
}

/// The associated data bound to one encrypted OAuth secret.
///
/// The canonical encoding is length-prefixed (`u32_be(len) || bytes`) over the
/// domain label, the encrypting key id, the account, the connection (or state)
/// id, the provider, and the purpose. Moving a ciphertext to another account,
/// connection, provider, purpose, or key id therefore fails to decrypt.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenEnvelopeAad {
    /// Account that owns the secret.
    pub account_id: AccountId,
    /// Connection row id, or state row id for a PKCE verifier.
    pub connection_id: Uuid,
    /// Provider slug the secret belongs to.
    pub provider: String,
    /// Which secret this envelope protects.
    pub purpose: EnvelopePurpose,
}

impl TokenEnvelopeAad {
    /// Build one AAD context.
    #[must_use]
    pub fn new(
        account_id: AccountId,
        connection_id: Uuid,
        provider: impl Into<String>,
        purpose: EnvelopePurpose,
    ) -> Self {
        Self {
            account_id,
            connection_id,
            provider: provider.into(),
            purpose,
        }
    }

    /// Canonical AAD bytes for `key_id`.
    #[must_use]
    pub fn to_bytes(&self, key_id: &str) -> Vec<u8> {
        let account = self.account_id.to_string();
        let connection = self.connection_id.to_string();
        let mut out = Vec::with_capacity(96);
        for field in [
            AAD_DOMAIN,
            key_id,
            account.as_str(),
            connection.as_str(),
            self.provider.as_str(),
            self.purpose.as_str(),
        ] {
            let len = u32::try_from(field.len()).unwrap_or(u32::MAX);
            out.extend_from_slice(&len.to_be_bytes());
            out.extend_from_slice(field.as_bytes());
        }
        out
    }
}

/// Key-rotation-safe AES-256-GCM envelope cipher for OAuth token material.
///
/// Wire format:
/// `b"v1:" + key_id + b":" + 12-byte random nonce + ciphertext_with_16-byte_tag`.
/// The key id is authenticated inside the AAD, so a rewritten key-id prefix
/// fails to decrypt even when the referenced key is still present.
///
/// `Debug` prints only the active key id and the known key ids.
#[derive(Clone)]
pub struct OAuthTokenKeyring {
    active_key_id: String,
    active_key: [u8; KEY_LEN],
    previous_keys: BTreeMap<String, [u8; KEY_LEN]>,
}

impl fmt::Debug for OAuthTokenKeyring {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("OAuthTokenKeyring")
            .field("active_key_id", &self.active_key_id)
            .field("key_ids", &self.previous_keys.keys().collect::<Vec<_>>())
            .field("key_material", &"[redacted]")
            .finish()
    }
}

impl Drop for OAuthTokenKeyring {
    fn drop(&mut self) {
        self.active_key.zeroize();
        for key in self.previous_keys.values_mut() {
            key.zeroize();
        }
    }
}

impl OAuthTokenKeyring {
    /// Build a keyring around the active 256-bit key.
    ///
    /// # Errors
    ///
    /// Returns [`CryptoError::InvalidKeyId`] when `active_key_id` is not 1-64
    /// characters of `[A-Za-z0-9._-]`.
    pub fn new(
        active_key_id: impl Into<String>,
        active_key: [u8; KEY_LEN],
    ) -> Result<Self, CryptoError> {
        let active_key_id = active_key_id.into();
        validate_key_id(&active_key_id)?;
        Ok(Self {
            active_key_id,
            active_key,
            previous_keys: BTreeMap::new(),
        })
    }

    /// Build a keyring from a standard base64-encoded 32-byte active key.
    ///
    /// # Errors
    ///
    /// Returns [`CryptoError::InvalidKeyMaterial`] when the key does not decode
    /// to exactly 32 bytes, or [`CryptoError::InvalidKeyId`] when the key id is
    /// invalid.
    pub fn from_base64(
        active_key_id: impl Into<String>,
        active_key_b64: &str,
    ) -> Result<Self, CryptoError> {
        let key = decode_key_32(active_key_b64, "OAUTH_ENCRYPTION_KEY")?;
        Self::new(active_key_id, key)
    }

    /// Register a previous 256-bit key so pre-rotation envelopes stay readable.
    ///
    /// # Errors
    ///
    /// Returns [`CryptoError::InvalidKeyId`] when `key_id` is invalid or equals
    /// the active key id (a collision would make the active key shadow the
    /// previous one, silently losing the ability to decrypt old envelopes).
    pub fn with_previous_key(
        mut self,
        key_id: impl Into<String>,
        key: [u8; KEY_LEN],
    ) -> Result<Self, CryptoError> {
        let key_id = key_id.into();
        validate_key_id(&key_id)?;
        if key_id == self.active_key_id {
            return Err(CryptoError::InvalidKeyId(key_id));
        }
        self.previous_keys.insert(key_id, key);
        Ok(self)
    }

    /// Register a previous key from a standard base64-encoded 32-byte value.
    ///
    /// # Errors
    ///
    /// Returns [`CryptoError::InvalidKeyMaterial`] when the key does not decode
    /// to exactly 32 bytes, or [`CryptoError::InvalidKeyId`] when the key id is
    /// invalid.
    pub fn with_previous_base64_key(
        self,
        key_id: impl Into<String>,
        key_b64: &str,
    ) -> Result<Self, CryptoError> {
        let key = decode_key_32(key_b64, "OAUTH_ENCRYPTION_PREVIOUS_KEYS")?;
        self.with_previous_key(key_id, key)
    }

    /// The key id used for new envelopes.
    #[must_use]
    pub fn active_key_id(&self) -> &str {
        &self.active_key_id
    }

    /// Every key id the keyring can decrypt, active one first.
    #[must_use]
    pub fn key_ids(&self) -> Vec<String> {
        let mut ids = Vec::with_capacity(self.previous_keys.len() + 1);
        ids.push(self.active_key_id.clone());
        ids.extend(self.previous_keys.keys().cloned());
        ids
    }

    /// Encrypt `plaintext` under the active key with a fresh random nonce.
    ///
    /// # Errors
    ///
    /// Returns [`CryptoError::RandomnessFailed`] when the OS RNG fails or
    /// [`CryptoError::EncryptionFailed`] when the AEAD refuses the plaintext.
    pub fn encrypt(
        &self,
        aad: &TokenEnvelopeAad,
        plaintext: &[u8],
    ) -> Result<Vec<u8>, CryptoError> {
        let mut nonce_bytes = [0_u8; NONCE_LEN];
        getrandom::fill(&mut nonce_bytes).map_err(|_| CryptoError::RandomnessFailed)?;

        let header = build_header(&self.active_key_id);
        let associated = aad.to_bytes(&self.active_key_id);
        let cipher = Aes256Gcm::new(&Key::<Aes256Gcm>::from(self.active_key));
        let ciphertext = cipher
            .encrypt(
                &Nonce::from(nonce_bytes),
                Payload {
                    msg: plaintext,
                    aad: &associated,
                },
            )
            .map_err(|_| CryptoError::EncryptionFailed)?;

        let mut out = Vec::with_capacity(header.len() + NONCE_LEN + ciphertext.len());
        out.extend_from_slice(&header);
        out.extend_from_slice(&nonce_bytes);
        out.extend_from_slice(&ciphertext);
        Ok(out)
    }

    /// Decrypt an envelope produced by [`Self::encrypt`].
    ///
    /// # Errors
    ///
    /// Returns [`CryptoError::MalformedEnvelope`], [`CryptoError::UnknownKeyId`],
    /// or [`CryptoError::DecryptionFailed`] (which also covers AAD mismatch).
    pub fn decrypt(
        &self,
        aad: &TokenEnvelopeAad,
        envelope: &[u8],
    ) -> Result<SecretString, CryptoError> {
        let key_id = self.envelope_key_id(envelope)?;
        let header_len = ENVELOPE_PREFIX.len() + key_id.len() + 1;
        let payload = envelope
            .get(header_len..)
            .ok_or(CryptoError::MalformedEnvelope)?;
        if payload.len() < NONCE_LEN + TAG_LEN {
            return Err(CryptoError::MalformedEnvelope);
        }

        let key_bytes = if key_id == self.active_key_id {
            &self.active_key
        } else {
            self.previous_keys
                .get(key_id)
                .ok_or_else(|| CryptoError::UnknownKeyId(key_id.to_owned()))?
        };

        let nonce_bytes: [u8; NONCE_LEN] = payload[..NONCE_LEN]
            .try_into()
            .map_err(|_| CryptoError::MalformedEnvelope)?;
        let ciphertext = &payload[NONCE_LEN..];
        let associated = aad.to_bytes(key_id);

        let cipher = Aes256Gcm::new(&Key::<Aes256Gcm>::from(*key_bytes));
        let plaintext = Zeroizing::new(
            cipher
                .decrypt(
                    &Nonce::from(nonce_bytes),
                    Payload {
                        msg: ciphertext,
                        aad: &associated,
                    },
                )
                .map_err(|_| CryptoError::DecryptionFailed)?,
        );

        let text = std::str::from_utf8(&plaintext)
            .map_err(|_| CryptoError::InvalidPlaintext)?
            .to_owned();
        Ok(SecretString::new(text))
    }

    /// The key id recorded in the envelope header.
    ///
    /// # Errors
    ///
    /// Returns [`CryptoError::MalformedEnvelope`] when the framing is invalid.
    pub fn envelope_key_id<'a>(&self, envelope: &'a [u8]) -> Result<&'a str, CryptoError> {
        let rest = envelope
            .strip_prefix(ENVELOPE_PREFIX)
            .ok_or(CryptoError::MalformedEnvelope)?;
        let sep = rest
            .iter()
            .position(|byte| *byte == b':')
            .ok_or(CryptoError::MalformedEnvelope)?;
        let key_id_bytes = &rest[..sep];
        if key_id_bytes.is_empty() {
            return Err(CryptoError::MalformedEnvelope);
        }
        let key_id =
            std::str::from_utf8(key_id_bytes).map_err(|_| CryptoError::MalformedEnvelope)?;
        // A malformed or oversized key id is a framing error, never an
        // `UnknownKeyId` carrying attacker-controlled text.
        validate_key_id(key_id).map_err(|_| CryptoError::MalformedEnvelope)?;
        Ok(key_id)
    }

    /// Whether the envelope was produced by a non-active key.
    ///
    /// # Errors
    ///
    /// Returns [`CryptoError::MalformedEnvelope`] when the framing is invalid.
    pub fn needs_rotation(&self, envelope: &[u8]) -> Result<bool, CryptoError> {
        Ok(self.envelope_key_id(envelope)? != self.active_key_id)
    }

    /// Re-encrypt `envelope` under the active key when it is stale.
    ///
    /// Returns `Ok(None)` when the envelope already uses the active key.
    ///
    /// # Errors
    ///
    /// Returns the same errors as [`Self::decrypt`] plus [`Self::encrypt`].
    pub fn reencrypt_if_needed(
        &self,
        aad: &TokenEnvelopeAad,
        envelope: &[u8],
    ) -> Result<Option<Vec<u8>>, CryptoError> {
        if !self.needs_rotation(envelope)? {
            return Ok(None);
        }
        let plaintext = self.decrypt(aad, envelope)?;
        self.encrypt(aad, plaintext.expose_secret().as_bytes())
            .map(Some)
    }
}

/// Build a keyring from the process environment.
///
/// - `OAUTH_ENCRYPTION_KEY`: standard base64-encoded 32-byte active key.
/// - `OAUTH_ENCRYPTION_KEY_ID`: optional key id (defaults to `"k1"`).
/// - `OAUTH_ENCRYPTION_PREVIOUS_KEYS`: optional comma-separated `key_id:base64`
///   pairs kept for decrypting pre-rotation envelopes.
///
/// Returns `Ok(None)` only when none of the three variables is set. Any
/// partial configuration fails closed: a key id or previous key without the
/// active key never silently degrades into an unencrypted or mis-keyed service.
///
/// Error messages never echo the configured secret material.
///
/// # Errors
///
/// Returns [`CryptoError::InvalidKeyMaterial`] for malformed base64, wrong key
/// length, a previous-key entry without `key_id:base64`, or an active key id
/// without an active key; and [`CryptoError::InvalidKeyId`] for an invalid or
/// colliding key id.
pub fn build_keyring_from_env(env: &Env) -> Result<Option<OAuthTokenKeyring>, CryptoError> {
    let active_key = non_empty_env(env, "OAUTH_ENCRYPTION_KEY");
    let configured_key_id = non_empty_env(env, "OAUTH_ENCRYPTION_KEY_ID");
    let previous_raw = non_empty_env(env, "OAUTH_ENCRYPTION_PREVIOUS_KEYS");

    let Some(active_key) = active_key else {
        if configured_key_id.is_some() || previous_raw.is_some() {
            return Err(CryptoError::InvalidKeyMaterial {
                label: "OAUTH_ENCRYPTION_KEY",
            });
        }
        return Ok(None);
    };

    let key_id = configured_key_id.unwrap_or_else(|| "k1".to_owned());
    let mut keyring = OAuthTokenKeyring::from_base64(key_id, &active_key)?;

    if let Some(previous_raw) = previous_raw {
        for entry in previous_raw.split(',') {
            let trimmed = entry.trim();
            if trimmed.is_empty() {
                continue;
            }
            let Some((previous_id, previous_b64)) = trimmed.split_once(':') else {
                // Never echo `trimmed`: it may hold raw key material.
                return Err(CryptoError::InvalidKeyMaterial {
                    label: "OAUTH_ENCRYPTION_PREVIOUS_KEYS",
                });
            };
            keyring = keyring.with_previous_base64_key(previous_id.trim(), previous_b64)?;
        }
    }

    Ok(Some(keyring))
}

/// Generate a PKCE verifier and its S256 challenge.
///
/// The verifier is 32 random bytes encoded as unpadded base64url (43
/// characters, inside RFC 7636's `43..=128` range); the challenge is
/// unpadded base64url of `SHA-256(verifier)`.
///
/// # Errors
///
/// Returns [`CryptoError::RandomnessFailed`] when the OS RNG fails.
pub fn generate_pkce_pair() -> Result<(SecretString, String), CryptoError> {
    let mut bytes = [0_u8; PKCE_VERIFIER_BYTES];
    getrandom::fill(&mut bytes).map_err(|_| CryptoError::RandomnessFailed)?;
    let verifier = URL_SAFE_NO_PAD.encode(bytes);
    let challenge = pkce_s256_challenge(&verifier);
    Ok((SecretString::new(verifier), challenge))
}

/// Verify a PKCE `S256` challenge against `verifier` in constant time.
#[must_use]
pub fn verify_pkce_s256(verifier: &str, challenge: &str) -> bool {
    let expected = pkce_s256_challenge(verifier);
    bool::from(expected.as_bytes().ct_eq(challenge.as_bytes()))
}

/// Generate a CSRF state token and its hex SHA-256 digest.
///
/// # Errors
///
/// Returns [`CryptoError::RandomnessFailed`] when the OS RNG fails.
pub fn generate_state_token() -> Result<(SecretString, String), CryptoError> {
    let mut bytes = [0_u8; STATE_TOKEN_BYTES];
    getrandom::fill(&mut bytes).map_err(|_| CryptoError::RandomnessFailed)?;
    let raw = URL_SAFE_NO_PAD.encode(bytes);
    let digest = hash_state_token(&raw);
    Ok((SecretString::new(raw), digest))
}

/// Lowercase hex SHA-256 digest of a raw state token.
#[must_use]
pub fn hash_state_token(raw: &str) -> String {
    hex::encode(Sha256::digest(raw.as_bytes()))
}

fn pkce_s256_challenge(verifier: &str) -> String {
    URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()))
}

fn validate_key_id(key_id: &str) -> Result<(), CryptoError> {
    let valid = !key_id.is_empty()
        && key_id.len() <= 64
        && key_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'));
    if valid {
        Ok(())
    } else {
        Err(CryptoError::InvalidKeyId(key_id.to_owned()))
    }
}

fn decode_key_32(encoded: &str, label: &'static str) -> Result<[u8; KEY_LEN], CryptoError> {
    // The intermediate decoded buffer is zeroized on every path, including the
    // error paths that never hand it to a keyring.
    let decoded = Zeroizing::new(
        BASE64_STANDARD
            .decode(encoded.trim())
            .map_err(|_| CryptoError::InvalidKeyMaterial { label })?,
    );
    if decoded.len() != KEY_LEN {
        return Err(CryptoError::InvalidKeyMaterial { label });
    }
    let mut key = [0_u8; KEY_LEN];
    key.copy_from_slice(decoded.as_slice());
    Ok(key)
}

fn build_header(key_id: &str) -> Vec<u8> {
    let mut header = Vec::with_capacity(ENVELOPE_PREFIX.len() + key_id.len() + 1);
    header.extend_from_slice(ENVELOPE_PREFIX);
    header.extend_from_slice(key_id.as_bytes());
    header.push(b':');
    header
}

fn non_empty_env(env: &Env, key: &str) -> Option<String> {
    env.get::<String>(key)
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(byte: u8) -> [u8; KEY_LEN] {
        [byte; KEY_LEN]
    }

    fn aad(
        account: AccountId,
        connection: Uuid,
        provider: &str,
        purpose: EnvelopePurpose,
    ) -> TokenEnvelopeAad {
        TokenEnvelopeAad::new(account, connection, provider, purpose)
    }

    #[test]
    fn secret_string_never_prints_its_value() {
        let secret = SecretString::new("super-secret-token");
        assert_eq!(format!("{secret:?}"), "\"[redacted]\"");
        assert_eq!(secret.expose_secret(), "super-secret-token");
        assert_eq!(secret.len(), 18);
        assert!(!secret.is_empty());
    }

    #[test]
    fn encrypt_decrypt_roundtrip_and_random_nonce() {
        let keyring = OAuthTokenKeyring::new("k1", key(0x11)).unwrap();
        let context = aad(
            AccountId::new(),
            Uuid::now_v7(),
            "github",
            EnvelopePurpose::AccessToken,
        );
        let first = keyring.encrypt(&context, b"gho_token").unwrap();
        let second = keyring.encrypt(&context, b"gho_token").unwrap();
        assert!(first.starts_with(b"v1:k1:"));
        assert_ne!(first, second);
        assert_eq!(
            keyring.decrypt(&context, &first).unwrap().expose_secret(),
            "gho_token"
        );
        assert_eq!(keyring.envelope_key_id(&second).unwrap(), "k1");
        assert!(!keyring.needs_rotation(&first).unwrap());
        assert!(
            keyring
                .reencrypt_if_needed(&context, &first)
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn envelope_aad_is_length_prefixed_and_binds_every_field() {
        let account = AccountId::new();
        let connection = Uuid::now_v7();
        let base = aad(account, connection, "github", EnvelopePurpose::AccessToken);
        let bytes = base.to_bytes("k1");
        assert_ne!(
            bytes,
            aad(account, connection, "gitlab", EnvelopePurpose::AccessToken).to_bytes("k1")
        );
        assert_ne!(
            bytes,
            aad(
                account,
                Uuid::now_v7(),
                "github",
                EnvelopePurpose::AccessToken
            )
            .to_bytes("k1")
        );
        assert_ne!(
            bytes,
            aad(account, connection, "github", EnvelopePurpose::RefreshToken).to_bytes("k1")
        );
        assert_ne!(bytes, base.to_bytes("k2"));
    }

    #[test]
    fn aad_mismatch_and_tampering_fail_closed() {
        let account = AccountId::new();
        let connection = Uuid::now_v7();
        let keyring = OAuthTokenKeyring::new("k1", key(0x11)).unwrap();
        let context = aad(account, connection, "github", EnvelopePurpose::AccessToken);
        let envelope = keyring.encrypt(&context, b"token").unwrap();

        for other in [
            aad(
                AccountId::new(),
                connection,
                "github",
                EnvelopePurpose::AccessToken,
            ),
            aad(
                account,
                Uuid::now_v7(),
                "github",
                EnvelopePurpose::AccessToken,
            ),
            aad(account, connection, "gitlab", EnvelopePurpose::AccessToken),
            aad(account, connection, "github", EnvelopePurpose::RefreshToken),
        ] {
            assert_eq!(
                keyring.decrypt(&other, &envelope),
                Err(CryptoError::DecryptionFailed)
            );
        }

        let mut wrong_key_id = b"v1:zzz:".to_vec();
        wrong_key_id.extend_from_slice(&envelope[b"v1:k1:".len()..]);
        assert!(matches!(
            keyring.decrypt(&context, &wrong_key_id),
            Err(CryptoError::UnknownKeyId(id)) if id == "zzz"
        ));

        let mut tampered = envelope.clone();
        let last = tampered.len() - 1;
        tampered[last] ^= 0xFF;
        assert_eq!(
            keyring.decrypt(&context, &tampered),
            Err(CryptoError::DecryptionFailed)
        );
        assert_eq!(
            keyring.decrypt(&context, b"not-an-envelope"),
            Err(CryptoError::MalformedEnvelope)
        );
        assert_eq!(
            keyring.decrypt(&context, b"v1:k1:short"),
            Err(CryptoError::MalformedEnvelope)
        );
    }

    #[test]
    fn rotation_reencrypts_under_the_active_key() {
        let account = AccountId::new();
        let connection = Uuid::now_v7();
        let context = aad(account, connection, "github", EnvelopePurpose::RefreshToken);

        let old = OAuthTokenKeyring::new("k1", key(0x11)).unwrap();
        let envelope = old.encrypt(&context, b"refresh-1").unwrap();

        let rotated = OAuthTokenKeyring::new("k2", key(0x22))
            .unwrap()
            .with_previous_key("k1", key(0x11))
            .unwrap();
        assert!(rotated.needs_rotation(&envelope).unwrap());
        let reencrypted = rotated
            .reencrypt_if_needed(&context, &envelope)
            .unwrap()
            .expect("stale envelope is re-encrypted");
        assert!(reencrypted.starts_with(b"v1:k2:"));
        assert_ne!(reencrypted, envelope);
        assert_eq!(
            rotated
                .decrypt(&context, &reencrypted)
                .unwrap()
                .expose_secret(),
            "refresh-1"
        );

        let active_only = OAuthTokenKeyring::new("k2", key(0x22)).unwrap();
        assert!(matches!(
            active_only.decrypt(&context, &envelope),
            Err(CryptoError::UnknownKeyId(id)) if id == "k1"
        ));
        assert_eq!(
            active_only
                .decrypt(&context, &reencrypted)
                .unwrap()
                .expose_secret(),
            "refresh-1"
        );
        assert_eq!(
            old.decrypt(&context, &reencrypted),
            Err(CryptoError::UnknownKeyId("k2".to_owned()))
        );
    }

    #[test]
    fn keyring_validation_and_debug_redaction() {
        assert!(matches!(
            OAuthTokenKeyring::new("", key(0x11)),
            Err(CryptoError::InvalidKeyId(_))
        ));
        assert!(matches!(
            OAuthTokenKeyring::new("bad/id", key(0x11)),
            Err(CryptoError::InvalidKeyId(_))
        ));
        assert!(matches!(
            OAuthTokenKeyring::new("x".repeat(65), key(0x11)),
            Err(CryptoError::InvalidKeyId(_))
        ));
        assert!(matches!(
            OAuthTokenKeyring::from_base64("k1", "AAAA"),
            Err(CryptoError::InvalidKeyMaterial {
                label: "OAUTH_ENCRYPTION_KEY"
            })
        ));

        let debug = format!(
            "{:?}",
            OAuthTokenKeyring::new("active-2026", key(0xA5))
                .unwrap()
                .with_previous_key("old-2025", key(0x5A))
                .unwrap()
        );
        assert!(debug.contains("active-2026"), "{debug}");
        assert!(debug.contains("old-2025"), "{debug}");
        assert!(debug.contains("[redacted]"), "{debug}");
        for needle in ["165", "90", "a5", "5a"] {
            assert!(
                !debug.to_lowercase().contains(needle),
                "leaked `{needle}` in {debug}"
            );
        }
        assert_eq!(
            OAuthTokenKeyring::new("k1", key(1)).unwrap().key_ids(),
            vec!["k1".to_owned()]
        );
    }

    #[test]
    fn previous_key_entry_without_separator_never_echoes_raw_secret() {
        let raw_secret = "c3VwZXItc2VjcmV0LWtleS1tYXRlcmlhbC1ub3QtYmFzZTY0LXdpdGgtY29sb24=";
        let key_b64 = BASE64_STANDARD.encode(key(0x11));
        let env = Env::from_iter([
            ("OAUTH_ENCRYPTION_KEY", key_b64.as_str()),
            ("OAUTH_ENCRYPTION_PREVIOUS_KEYS", raw_secret),
        ]);
        let error = build_keyring_from_env(&env).expect_err("malformed previous keys");
        assert_eq!(
            error,
            CryptoError::InvalidKeyMaterial {
                label: "OAUTH_ENCRYPTION_PREVIOUS_KEYS"
            }
        );
        for rendered in [
            error.to_string(),
            format!("{error:?}"),
            format!("{:?}", build_keyring_from_env(&env)),
        ] {
            assert!(
                !rendered.contains(raw_secret),
                "raw secret echoed in `{rendered}`"
            );
            assert!(
                !rendered.contains("c3VwZXIt"),
                "raw secret echoed in `{rendered}`"
            );
        }

        // The same holds for an entry that has a separator but invalid key id
        // material: the reported error names only the key id, never the value.
        let bad_value = format!("k0:{raw_secret}");
        let env = Env::from_iter([
            ("OAUTH_ENCRYPTION_KEY", key_b64.as_str()),
            ("OAUTH_ENCRYPTION_PREVIOUS_KEYS", bad_value.as_str()),
        ]);
        let rendered = format!("{:?}", build_keyring_from_env(&env));
        assert!(!rendered.contains(raw_secret), "{rendered}");
    }

    #[test]
    fn env_keyring_rejects_partial_config_and_key_id_collisions() {
        let key_b64 = BASE64_STANDARD.encode(key(0x11));

        // A key id without a key fails closed instead of booting keyless.
        let key_id_only = Env::from_iter([("OAUTH_ENCRYPTION_KEY_ID", "k9")]);
        assert_eq!(
            build_keyring_from_env(&key_id_only).unwrap_err(),
            CryptoError::InvalidKeyMaterial {
                label: "OAUTH_ENCRYPTION_KEY"
            }
        );

        // A previous key reusing the active key id is rejected.
        assert_eq!(
            OAuthTokenKeyring::new("k2", key(0x22))
                .unwrap()
                .with_previous_key("k2", key(0x11))
                .err(),
            Some(CryptoError::InvalidKeyId("k2".to_owned()))
        );
        assert_eq!(
            OAuthTokenKeyring::new("k2", key(0x22))
                .unwrap()
                .with_previous_base64_key("k2", &key_b64)
                .err(),
            Some(CryptoError::InvalidKeyId("k2".to_owned()))
        );
        let previous_under_active_id = format!("k2:{key_b64}");
        let colliding_env = Env::from_iter([
            ("OAUTH_ENCRYPTION_KEY", key_b64.as_str()),
            ("OAUTH_ENCRYPTION_KEY_ID", "k2"),
            (
                "OAUTH_ENCRYPTION_PREVIOUS_KEYS",
                previous_under_active_id.as_str(),
            ),
        ]);
        assert_eq!(
            build_keyring_from_env(&colliding_env).unwrap_err(),
            CryptoError::InvalidKeyId("k2".to_owned())
        );
    }

    #[test]
    fn envelope_header_key_ids_must_be_valid() {
        let keyring = OAuthTokenKeyring::new("k1", key(0x11)).unwrap();
        for invalid in [
            &b"v1::short"[..],
            &b"v1:bad/id:short"[..],
            &b"v1:sp ace:short"[..],
            &b"v2:k1:short"[..],
            &b"v1:k1"[..],
        ] {
            assert!(
                matches!(
                    keyring.envelope_key_id(invalid),
                    Err(CryptoError::MalformedEnvelope)
                ),
                "{:?}",
                String::from_utf8_lossy(invalid)
            );
        }
        let long_id = "k".repeat(65);
        let envelope = format!("v1:{long_id}:0123456789abcdef");
        assert_eq!(
            keyring.envelope_key_id(envelope.as_bytes()),
            Err(CryptoError::MalformedEnvelope)
        );
    }

    #[test]
    fn pkce_pair_and_verification_are_rfc7636_shaped() {
        let (verifier, challenge) = generate_pkce_pair().unwrap();
        assert_eq!(verifier.len(), 43);
        assert!(
            verifier
                .expose_secret()
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_'))
        );
        assert_eq!(challenge.len(), 43);
        assert!(verify_pkce_s256(verifier.expose_secret(), &challenge));
        assert!(!verify_pkce_s256("wrong-verifier", &challenge));
        let (other, other_challenge) = generate_pkce_pair().unwrap();
        assert_ne!(verifier.expose_secret(), other.expose_secret());
        assert_ne!(challenge, other_challenge);

        // RFC 7636 appendix B vector.
        let expected = URL_SAFE_NO_PAD.encode(Sha256::digest(
            b"dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk",
        ));
        assert_eq!(expected, "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM");
        assert!(verify_pkce_s256(
            "dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk",
            "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
        ));
    }

    #[test]
    fn state_token_hashing_and_env_builder() {
        let (raw, digest) = generate_state_token().unwrap();
        assert_eq!(digest.len(), 64);
        assert_eq!(hash_state_token(raw.expose_secret()), digest);
        assert_ne!(hash_state_token("other"), digest);

        let unset = Env::default();
        assert!(build_keyring_from_env(&unset).unwrap().is_none());

        let key_b64 = BASE64_STANDARD.encode(key(0x11));
        let previous_only = format!("k0:{key_b64}");
        let only_previous =
            Env::from_iter([("OAUTH_ENCRYPTION_PREVIOUS_KEYS", previous_only.as_str())]);
        assert_eq!(
            build_keyring_from_env(&only_previous).unwrap_err(),
            CryptoError::InvalidKeyMaterial {
                label: "OAUTH_ENCRYPTION_KEY"
            }
        );

        let malformed = Env::from_iter([
            ("OAUTH_ENCRYPTION_KEY", key_b64.as_str()),
            ("OAUTH_ENCRYPTION_PREVIOUS_KEYS", "no-separator"),
        ]);
        assert_eq!(
            build_keyring_from_env(&malformed).unwrap_err(),
            CryptoError::InvalidKeyMaterial {
                label: "OAUTH_ENCRYPTION_PREVIOUS_KEYS"
            }
        );

        let malformed_key = Env::from_iter([
            ("OAUTH_ENCRYPTION_KEY", key_b64.as_str()),
            ("OAUTH_ENCRYPTION_PREVIOUS_KEYS", "k0:AAAA"),
        ]);
        assert_eq!(
            build_keyring_from_env(&malformed_key).unwrap_err(),
            CryptoError::InvalidKeyMaterial {
                label: "OAUTH_ENCRYPTION_PREVIOUS_KEYS"
            }
        );

        let rotated_key = BASE64_STANDARD.encode(key(0x22));
        let previous = format!(" k1:{key_b64} , ,");
        let rotated = Env::from_iter([
            ("OAUTH_ENCRYPTION_KEY", rotated_key.as_str()),
            ("OAUTH_ENCRYPTION_KEY_ID", "k2"),
            ("OAUTH_ENCRYPTION_PREVIOUS_KEYS", previous.as_str()),
        ]);
        let keyring = build_keyring_from_env(&rotated).unwrap().expect("keyring");
        assert_eq!(keyring.active_key_id(), "k2");
        assert_eq!(keyring.key_ids(), vec!["k2".to_owned(), "k1".to_owned()]);

        let default_id = Env::from_iter([("OAUTH_ENCRYPTION_KEY", key_b64.as_str())]);
        let keyring = build_keyring_from_env(&default_id)
            .unwrap()
            .expect("keyring");
        assert_eq!(keyring.active_key_id(), "k1");
    }
}
