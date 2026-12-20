//! API key identifiers, environments, generation, parsing, hashing, and
//! constant-time verification.
//!
//! Plaintext keys have the shape `krk_{live|test}_{12_hex}_{64_hex}`. Only the
//! prefix (`krk_{live|test}_{12_hex}`) and the lowercase hex SHA-256 digest of
//! the full plaintext are persisted. Plaintext values are wrapped in
//! [`SecretApiKey`], whose `Debug` output is redacted and which intentionally
//! implements neither `Display` nor `Serialize`.

use std::collections::BTreeSet;
use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;
use ts_rs::TS;
use uuid::Uuid;

use crate::ApiError;

/// Prefix shared by every generated API key.
pub const KEY_PREFIX_ROOT: &str = "krk_";
/// Number of random bytes encoded into the visible key prefix.
pub const KEY_PREFIX_RANDOM_BYTES: usize = 6;
/// Number of random bytes encoded into the secret portion.
pub const KEY_SECRET_BYTES: usize = 32;
/// Length in characters of the visible key prefix (`krk_live_` + 12 hex).
pub const KEY_PREFIX_LEN: usize = 21;
/// Length in characters of the full plaintext key.
pub const PLAINTEXT_KEY_LEN: usize = 86;
/// Maximum accepted API key display name length in characters.
pub const MAX_KEY_NAME_CHARS: usize = 120;

/// An API key identifier (UUIDv7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ApiKeyId(pub Uuid);

// Hand-written rather than derived: `#[derive(TS)]` cannot parse
// `#[serde(transparent)]`, and the `#[ts(type = "string")]` fallback costs a
// `ts-rs` parse warning at build time.
impl TS for ApiKeyId {
    type WithoutGenerics = Self;
    type OptionInnerType = Self;

    fn name(_: &ts_rs::Config) -> String {
        String::from("string")
    }

    fn inline(cfg: &ts_rs::Config) -> String {
        <Self as TS>::name(cfg)
    }
}

impl ApiKeyId {
    /// Generate a fresh UUIDv7 API key identifier.
    #[must_use]
    pub fn new() -> Self {
        Self(Uuid::now_v7())
    }

    /// Wrap an existing UUID.
    #[must_use]
    pub const fn from_uuid(value: Uuid) -> Self {
        Self(value)
    }

    /// The underlying UUID.
    #[must_use]
    pub const fn as_uuid(&self) -> Uuid {
        self.0
    }

    /// Parse a UUID string into an API key identifier.
    ///
    /// # Errors
    ///
    /// Returns the `uuid` parse error when `value` is not a valid UUID.
    pub fn parse(value: &str) -> Result<Self, uuid::Error> {
        value.parse::<Uuid>().map(Self)
    }
}

impl Default for ApiKeyId {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for ApiKeyId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl FromStr for ApiKeyId {
    type Err = uuid::Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse(value)
    }
}

impl From<Uuid> for ApiKeyId {
    fn from(value: Uuid) -> Self {
        Self(value)
    }
}

impl From<ApiKeyId> for Uuid {
    fn from(value: ApiKeyId) -> Self {
        value.0
    }
}

/// The environment an API key belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export_to = "ApiKeyEnvironment.ts")]
pub enum ApiKeyEnvironment {
    /// Production-scoped key.
    Live,
    /// Non-production test key.
    Test,
}

impl ApiKeyEnvironment {
    /// The database/string representation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Live => "live",
            Self::Test => "test",
        }
    }
}

impl fmt::Display for ApiKeyEnvironment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ApiKeyEnvironment {
    type Err = ApiError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "live" => Ok(Self::Live),
            "test" => Ok(Self::Test),
            _ => Err(ApiError::Parse(
                "invalid api key environment".to_owned(),
            )),
        }
    }
}

/// A secret value whose `Debug` output is redacted.
///
/// Deliberately does not implement `Display` or `Serialize`; callers must
/// explicitly call [`SecretApiKey::expose_secret`] at the single boundary
/// where the plaintext is returned to the creator.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretApiKey(String);

impl SecretApiKey {
    /// Wrap a secret value.
    #[must_use]
    pub fn new(secret: impl Into<String>) -> Self {
        Self(secret.into())
    }

    /// Borrow the secret material.
    #[must_use]
    pub fn expose_secret(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SecretApiKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[redacted]")
    }
}

/// The output of [`generate_api_key`].
///
/// `Debug` redacts the plaintext via [`SecretApiKey`].
#[derive(Clone, PartialEq, Eq)]
pub struct GeneratedApiKey {
    /// Plaintext secret, returned once to the creator.
    pub plaintext_key: SecretApiKey,
    /// Visible key prefix persisted for lookup and display.
    pub key_prefix: String,
    /// Lowercase hex SHA-256 digest of the full plaintext.
    pub key_hash: String,
    /// Environment encoded in the key.
    pub environment: ApiKeyEnvironment,
}

impl fmt::Debug for GeneratedApiKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GeneratedApiKey")
            .field("secret", &"[redacted]")
            .field("key_prefix", &self.key_prefix)
            .field("key_hash", &"[redacted]")
            .field("environment", &self.environment)
            .finish()
    }
}

/// The fields parsed from a plaintext API key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedApiKey {
    /// Environment encoded in the key.
    pub environment: ApiKeyEnvironment,
    /// Visible key prefix (`krk_{env}_{12 hex}`).
    pub key_prefix: String,
}

/// The API key returned once at creation time, holding the plaintext secret.
///
/// `Debug` redacts `plaintext_key`.
#[derive(Clone, PartialEq, Eq)]
pub struct CreatedApiKey {
    /// Persisted key metadata (never includes the hash or plaintext).
    pub api_key: crate::service::ApiKeyRecord,
    /// Plaintext secret returned once to the creator.
    pub plaintext_key: SecretApiKey,
}

impl fmt::Debug for CreatedApiKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CreatedApiKey")
            .field("api_key", &self.api_key)
            .field("secret", &"[redacted]")
            .finish()
    }
}

/// Generate a fresh API key for `environment`.
///
/// # Errors
///
/// Returns [`ApiError::Crypto`] when the operating system random source fails.
pub fn generate_api_key(environment: ApiKeyEnvironment) -> Result<GeneratedApiKey, ApiError> {
    let mut prefix_bytes = [0_u8; KEY_PREFIX_RANDOM_BYTES];
    getrandom::fill(&mut prefix_bytes)
        .map_err(|error| ApiError::Crypto(format!("random source failed: {error}")))?;
    let mut secret_bytes = [0_u8; KEY_SECRET_BYTES];
    getrandom::fill(&mut secret_bytes)
        .map_err(|error| ApiError::Crypto(format!("random source failed: {error}")))?;

    let prefix_hex = hex::encode(prefix_bytes);
    let secret_hex = hex::encode(secret_bytes);
    let key_prefix = format!("{KEY_PREFIX_ROOT}{}_{prefix_hex}", environment.as_str());
    let plaintext = format!("{key_prefix}_{secret_hex}");
    let key_hash = hash_api_key(&plaintext);

    Ok(GeneratedApiKey {
        plaintext_key: SecretApiKey::new(plaintext),
        key_prefix,
        key_hash,
        environment,
    })
}

/// Parse and validate a plaintext API key's format.
///
/// # Errors
///
/// Returns [`ApiError::Parse`] when the key does not match
/// `krk_{live|test}_{12 lowercase hex}_{64 lowercase hex}` exactly.
pub fn parse_api_key(plaintext: &str) -> Result<ParsedApiKey, ApiError> {
    let bytes = plaintext.as_bytes();
    if bytes.len() != PLAINTEXT_KEY_LEN {
        return Err(ApiError::Parse("invalid api key format".to_owned()));
    }
    if !plaintext.starts_with(KEY_PREFIX_ROOT) {
        return Err(ApiError::Parse("invalid api key format".to_owned()));
    }
    let rest = &plaintext[KEY_PREFIX_ROOT.len()..];
    let Some((env_part, after_env)) = rest.split_once('_') else {
        return Err(ApiError::Parse("invalid api key format".to_owned()));
    };
    let Some((prefix_hex, secret_hex)) = after_env.split_once('_') else {
        return Err(ApiError::Parse("invalid api key format".to_owned()));
    };
    let environment = match env_part {
        "live" => ApiKeyEnvironment::Live,
        "test" => ApiKeyEnvironment::Test,
        _ => return Err(ApiError::Parse("invalid api key environment".to_owned())),
    };
    if prefix_hex.len() != 12 || !is_lower_hex(prefix_hex) {
        return Err(ApiError::Parse("invalid api key prefix".to_owned()));
    }
    if secret_hex.len() != 64 || !is_lower_hex(secret_hex) {
        return Err(ApiError::Parse("invalid api key secret".to_owned()));
    }
    let key_prefix = format!(
        "{KEY_PREFIX_ROOT}{}_{prefix_hex}",
        environment.as_str()
    );
    if key_prefix.len() != KEY_PREFIX_LEN {
        return Err(ApiError::Parse("invalid api key prefix".to_owned()));
    }
    Ok(ParsedApiKey {
        environment,
        key_prefix,
    })
}

/// Compute the lowercase hex SHA-256 digest of `plaintext`.
#[must_use]
pub fn hash_api_key(plaintext: &str) -> String {
    hex::encode(Sha256::digest(plaintext.as_bytes()))
}

/// Verify `plaintext` against `expected_hash_hex` in constant time.
///
/// Invalid hex, wrong digest lengths, and malformed input return `false`
/// without panicking.
#[must_use]
pub fn verify_key_hash(plaintext: &str, expected_hash_hex: &str) -> bool {
    if expected_hash_hex.len() != 64 || !is_lower_hex(expected_hash_hex) {
        return false;
    }
    let Ok(expected) = hex::decode(expected_hash_hex) else {
        return false;
    };
    if expected.len() != 32 {
        return false;
    }
    let actual = Sha256::digest(plaintext.as_bytes());
    bool::from(actual.as_slice().ct_eq(expected.as_slice()))
}

fn is_lower_hex(value: &str) -> bool {
    value
        .bytes()
        .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

/// Validate and normalize one permission scope.
///
/// Scopes must match `^[a-z][a-z0-9_]*(\.[a-z][a-z0-9_-]*)+$` and must not be
/// `"*"`, empty, whitespace, or contain control characters.
///
/// # Errors
///
/// Returns [`ApiError::Validation`] when the scope is empty, a wildcard, or
/// does not match the required pattern.
pub fn validate_scope(scope: &str) -> Result<String, ApiError> {
    if scope.is_empty() {
        return Err(ApiError::Validation("scope must not be empty".to_owned()));
    }
    if scope == "*" {
        return Err(ApiError::Validation(
            "wildcard scope is not allowed".to_owned(),
        ));
    }
    if scope
        .bytes()
        .any(|byte| byte <= b' ' || byte == 0x7f || byte > 0x7e)
    {
        return Err(ApiError::Validation(
            "scope contains invalid characters".to_owned(),
        ));
    }
    let segments: Vec<&str> = scope.split('.').collect();
    if segments.len() < 2 {
        return Err(ApiError::Validation(
            "scope must contain a namespace and an action".to_owned(),
        ));
    }
    for (index, segment) in segments.iter().enumerate() {
        if segment.is_empty() {
            return Err(ApiError::Validation(
                "scope segments must not be empty".to_owned(),
            ));
        }
        let bytes = segment.as_bytes();
        if !bytes[0].is_ascii_lowercase() {
            return Err(ApiError::Validation(
                "scope segments must start with a lowercase letter".to_owned(),
            ));
        }
        for &byte in &bytes[1..] {
            let allowed = byte.is_ascii_lowercase()
                || byte.is_ascii_digit()
                || byte == b'_'
                || (index > 0 && byte == b'-');
            if !allowed {
                return Err(ApiError::Validation(
                    "scope contains invalid characters".to_owned(),
                ));
            }
        }
    }
    Ok(scope.to_owned())
}

/// Validate, deduplicate, and sort a non-empty list of scopes.
///
/// # Errors
///
/// Returns [`ApiError::Validation`] when the list is empty or any scope is
/// invalid.
pub fn validate_scopes(scopes: &[String]) -> Result<BTreeSet<String>, ApiError> {
    if scopes.is_empty() {
        return Err(ApiError::Validation(
            "at least one scope is required".to_owned(),
        ));
    }
    let mut validated = BTreeSet::new();
    for scope in scopes {
        validated.insert(validate_scope(scope)?);
    }
    Ok(validated)
}

/// Validate and trim an API key display name.
///
/// # Errors
///
/// Returns [`ApiError::Validation`] when the trimmed name is empty, exceeds
/// 120 characters, or contains control characters.
pub fn validate_key_name(name: &str) -> Result<String, ApiError> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(ApiError::Validation(
            "api key name must not be empty".to_owned(),
        ));
    }
    if trimmed.chars().count() > MAX_KEY_NAME_CHARS {
        return Err(ApiError::Validation(
            "api key name must be at most 120 characters".to_owned(),
        ));
    }
    if trimmed.chars().any(char::is_control) {
        return Err(ApiError::Validation(
            "api key name must not contain control characters".to_owned(),
        ));
    }
    Ok(trimmed.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn assert_lower_hex(value: &str, len: usize) {
        assert_eq!(value.len(), len, "unexpected hex length: {value}");
        assert!(
            value
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)),
            "not lowercase hex: {value}"
        );
    }

    #[test]
    fn api_key_id_is_uuidv7_string_contract() {
        let id = ApiKeyId::new();
        assert_eq!(id.as_uuid().get_version_num(), 7);
        let parsed = ApiKeyId::parse(&id.to_string()).expect("parse uuid");
        assert_eq!(parsed, id);
        let ts_config = ts_rs::Config::default();
        assert_eq!(<ApiKeyId as TS>::name(&ts_config), "string");
        assert_eq!(<ApiKeyId as TS>::inline(&ts_config), "string");
    }

    #[test]
    fn environment_roundtrips_strings_and_serde() {
        for (env, text) in [
            (ApiKeyEnvironment::Live, "live"),
            (ApiKeyEnvironment::Test, "test"),
        ] {
            assert_eq!(env.as_str(), text);
            assert_eq!(env.to_string(), text);
            assert_eq!(ApiKeyEnvironment::from_str(text).unwrap(), env);
            let json = serde_json::to_string(&env).unwrap();
            assert_eq!(json, format!("\"{text}\""));
            let decoded: ApiKeyEnvironment = serde_json::from_str(&json).unwrap();
            assert_eq!(decoded, env);
        }
        assert!(matches!(
            ApiKeyEnvironment::from_str("prod"),
            Err(ApiError::Parse(_))
        ));
    }

    #[test]
    fn generated_keys_have_exact_format_prefix_hash_and_parse_back() {
        for env in [ApiKeyEnvironment::Live, ApiKeyEnvironment::Test] {
            let generated = generate_api_key(env).expect("generate key");
            let plaintext = generated.plaintext_key.expose_secret();
            assert_eq!(plaintext.len(), PLAINTEXT_KEY_LEN);
            assert_eq!(generated.key_prefix.len(), KEY_PREFIX_LEN);
            assert_eq!(generated.key_hash.len(), 64);
            assert_lower_hex(&generated.key_hash, 64);
            assert_eq!(generated.environment, env);
            let expected_root = format!("krk_{}_", env.as_str());
            assert!(plaintext.starts_with(&expected_root), "{plaintext}");
            assert!(plaintext.starts_with(&generated.key_prefix));
            let rest = &plaintext[generated.key_prefix.len() + 1..];
            assert_lower_hex(rest, 64);
            let prefix_hex = &generated.key_prefix[expected_root.len()..];
            assert_lower_hex(prefix_hex, 12);

            let parsed = parse_api_key(plaintext).expect("parse key");
            assert_eq!(parsed.environment, env);
            assert_eq!(parsed.key_prefix, generated.key_prefix);
            assert_eq!(generated.key_hash, hash_api_key(plaintext));
            assert!(verify_key_hash(plaintext, &generated.key_hash));
        }
        let first = generate_api_key(ApiKeyEnvironment::Test).unwrap();
        let second = generate_api_key(ApiKeyEnvironment::Test).unwrap();
        assert_ne!(first.plaintext_key, second.plaintext_key);
        assert_ne!(first.key_prefix, second.key_prefix);
    }

    #[test]
    fn parse_api_key_rejects_malformed_formats() {
        let valid = generate_api_key(ApiKeyEnvironment::Live)
            .unwrap()
            .plaintext_key
            .expose_secret()
            .to_owned();
        let cases = [
            String::new(),
            valid.trim_end().to_owned() + " ",
            format!("{valid} "),
            format!(" {valid}"),
            valid.replace("krk_", "krr_"),
            valid.replace("_live_", "_prod_"),
            valid.replace("_live_", "_LIVE_"),
            valid.to_uppercase(),
            valid[..valid.len() - 1].to_owned(),
            format!("{valid}0"),
            valid.replace('_', "-"),
            valid.replacen('_', ":", 1),
            format!("krk_live_{}_{}", "A".repeat(12), "0".repeat(64)),
            format!("krk_live_{}_{}", "0".repeat(11), "0".repeat(64)),
            format!("krk_live_{}_{}", "0".repeat(12), "0".repeat(63)),
            format!("krk_live_{}_{}_extra", "0".repeat(12), "0".repeat(64)),
        ];
        for case in cases {
            assert!(
                parse_api_key(&case).is_err(),
                "expected rejection for `{case}`"
            );
        }
    }

    #[test]
    fn constant_time_verification_rejects_wrong_and_malformed_hashes() {
        let generated = generate_api_key(ApiKeyEnvironment::Test).unwrap();
        let plaintext = generated.plaintext_key.expose_secret();
        assert!(verify_key_hash(plaintext, &generated.key_hash));
        assert!(!verify_key_hash("wrong", &generated.key_hash));
        assert!(!verify_key_hash(plaintext, &"0".repeat(64)));
        assert!(!verify_key_hash(plaintext, ""));
        assert!(!verify_key_hash(plaintext, &generated.key_hash[..62]));
        assert!(!verify_key_hash(plaintext, &"g".repeat(64)));
        assert!(!verify_key_hash(
            plaintext,
            &generated.key_hash.to_uppercase()
        ));
    }

    #[test]
    fn secret_and_created_key_debug_output_redacts_plaintext() {
        let generated = generate_api_key(ApiKeyEnvironment::Live).unwrap();
        let plaintext = generated.plaintext_key.expose_secret().to_owned();
        let secret_debug = format!("{:?}", generated.plaintext_key);
        assert_eq!(secret_debug, "[redacted]");
        assert!(!secret_debug.contains(&plaintext));

        let generated_debug = format!("{generated:?}");
        assert!(!generated_debug.contains(&plaintext), "{generated_debug}");
        assert!(!generated_debug.contains(&generated.key_hash), "{generated_debug}");
        assert!(!generated_debug.contains("plaintext"), "{generated_debug}");
        assert!(generated_debug.contains("[redacted]"));

        let record = crate::service::ApiKeyRecord {
            id: ApiKeyId::new(),
            account_id: kit_core::tenancy::AccountId::new(),
            created_by_user_id: kit_core::tenancy::UserId::new(),
            name: "CI".to_owned(),
            environment: ApiKeyEnvironment::Live,
            key_prefix: generated.key_prefix.clone(),
            scopes: vec!["api_keys.read".to_owned()],
            rate_limit_per_minute: None,
            expires_at: None,
            last_used_at: None,
            revoked_at: None,
            revoked_by_user_id: None,
            created_at: kit_core::i18n::IsoDateTime::now(),
            updated_at: kit_core::i18n::IsoDateTime::now(),
        };
        let created = CreatedApiKey {
            api_key: record,
            plaintext_key: generated.plaintext_key,
        };
        let debug = format!("{created:?}");
        assert!(!debug.contains(&plaintext), "{debug}");
        assert!(debug.contains("[redacted]"), "{debug}");
    }

    #[test]
    fn scope_validation_enforces_pattern_and_rejects_wildcards() {
        for valid in [
            "api_keys.read",
            "api_keys.manage",
            "orders.items_create",
            "projects.tasks-v2.read",
            "a.b",
            "billing.refunds_write",
            "a1.b2-c3",
        ] {
            assert_eq!(validate_scope(valid).unwrap(), valid);
        }
        for invalid in [
            "",
            "*",
            "api_keys",
            ".read",
            "api_keys.",
            "api_keys..read",
            "1bad.scope",
            "bad!.scope",
            "api_keys.Read",
            "api_keys.read ",
            " api_keys.read",
            "api_keys.\nread",
            "api-keys.read",
            "api_keys/read",
            "api_keys.read/extra",
            "api_keys.re@d",
            "api_keys.réad",
        ] {
            assert!(
                matches!(validate_scope(invalid), Err(ApiError::Validation(_))),
                "expected validation error for `{invalid}`"
            );
        }

        let scopes = vec![
            "api_keys.manage".to_owned(),
            "api_keys.read".to_owned(),
            "api_keys.read".to_owned(),
        ];
        let validated = validate_scopes(&scopes).unwrap();
        assert_eq!(
            validated.into_iter().collect::<Vec<_>>(),
            vec!["api_keys.manage".to_owned(), "api_keys.read".to_owned()]
        );
        assert!(matches!(
            validate_scopes(&[]),
            Err(ApiError::Validation(_))
        ));
        assert!(matches!(
            validate_scopes(&["*".to_owned()]),
            Err(ApiError::Validation(_))
        ));
        assert!(matches!(
            validate_scopes(&["api_keys.read".to_owned(), "bad".to_owned()]),
            Err(ApiError::Validation(_))
        ));
    }

    #[test]
    fn key_name_validation_trims_and_enforces_length_and_controls() {
        assert_eq!(validate_key_name("  CI key  ").unwrap(), "CI key");
        assert_eq!(validate_key_name(&"a".repeat(120)).unwrap().len(), 120);
        for invalid in [
            String::new(),
            "   ".to_owned(),
            "a".repeat(121),
            "line\nbreak".to_owned(),
            "tab\tname".to_owned(),
            "null\0name".to_owned(),
        ] {
            assert!(
                matches!(validate_key_name(&invalid), Err(ApiError::Validation(_))),
                "expected validation error for {invalid:?}"
            );
        }
    }
}
