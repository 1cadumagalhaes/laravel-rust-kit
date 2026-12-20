//! Defense-in-depth sanitizer for exported privacy data.
//!
//! Every module is expected to keep secrets out of its export bundle, but a
//! single mistake would put a password hash or a live API token into a file the
//! user can download. This sanitizer walks the whole document and drops any
//! field whose **normalized** name is a secret, while keeping harmless
//! metadata flags such as `two_factor_enabled` or `hasTaxId`.
//!
//! Matching is case-insensitive and ignores `_` and `-`, so `password_hash`,
//! `PasswordHash`, and `password-hash` are the same field.

use serde_json::{Map, Value};

/// Normalized field names that are always removed.
const EXACT_SECRET_KEYS: [&str; 35] = [
    "password",
    "passwordhash",
    "passwordconfirmation",
    "passwordreset",
    "remembertoken",
    "twofactorsecret",
    "twofactorrecoverycodes",
    "recoverycodes",
    "recoverycodehashes",
    "tokenhash",
    "rawtoken",
    "accesstoken",
    "refreshtoken",
    "idtoken",
    "bearertoken",
    "csrftoken",
    "apikey",
    "clientsecret",
    "privatekey",
    "signingsecret",
    "sessionpayload",
    "sessionid",
    "credentialpublickey",
    "credentialid",
    "authorization",
    "cookie",
    "setcookie",
    "encryptionkey",
    "encryptionkeyid",
    "keyhash",
    "salt",
    "salts",
    "totpsecret",
    "otpsecret",
    "webhooksecret",
];

/// Normalized suffixes that mark a value as secret.
const SECRET_SUFFIXES: [&str; 13] = [
    "encrypted",
    "secret",
    "secrets",
    "token",
    "tokens",
    "apikey",
    "privatekey",
    "password",
    "passwordhash",
    "credential",
    "salt",
    "tokenhash",
    "ciphertext",
];

/// Normalized substrings that mark a value as secret anywhere in the name.
const SECRET_SUBSTRINGS: [&str; 3] = ["password", "secret", "apikey"];

/// Remove secret fields from `value`, returning the sanitized document and the
/// number of removed fields.
///
/// Objects are rebuilt without matching keys; arrays are walked element by
/// element. Non-container values are returned unchanged. Safe flags such as
/// `two_factor_enabled`, `hasTaxId`, `hasPhone`, `email`, `id`, `name`,
/// `provider`, `expiresAt`, and `tokenType` survive.
#[must_use]
pub fn sanitize_export_value(value: Value) -> (Value, u64) {
    let mut redacted = 0;
    let sanitized = sanitize(value, &mut redacted);
    (sanitized, redacted)
}

fn sanitize(value: Value, redacted: &mut u64) -> Value {
    match value {
        Value::Object(object) => {
            let mut sanitized = Map::with_capacity(object.len());
            for (key, value) in object {
                if is_secret_key(&key) {
                    *redacted += 1;
                    continue;
                }
                sanitized.insert(key, sanitize(value, redacted));
            }
            Value::Object(sanitized)
        }
        Value::Array(items) => Value::Array(
            items
                .into_iter()
                .map(|item| sanitize(item, redacted))
                .collect(),
        ),
        other => other,
    }
}

/// Whether a field name names a secret value.
#[must_use]
pub fn is_secret_key(key: &str) -> bool {
    let normalized: String = key
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .map(|character| character.to_ascii_lowercase())
        .collect();

    if normalized.is_empty() {
        return false;
    }
    if EXACT_SECRET_KEYS.contains(&normalized.as_str()) {
        return true;
    }
    if SECRET_SUFFIXES
        .iter()
        .any(|suffix| normalized.ends_with(suffix))
    {
        return true;
    }
    SECRET_SUBSTRINGS
        .iter()
        .any(|needle| normalized.contains(needle))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn assert_absent(value: &Value, needles: &[&str]) {
        let rendered = value.to_string();
        for needle in needles {
            assert!(!rendered.contains(needle), "`{needle}` leaked: {rendered}");
        }
    }

    #[test]
    fn strips_top_level_secrets_and_counts_them() {
        let (sanitized, redacted) = sanitize_export_value(json!({
            "id": "u1",
            "email": "ada@example.test",
            "name": "Ada",
            "provider": "github",
            "expiresAt": "2030-01-01T00:00:00Z",
            "tokenType": "Bearer",
            "two_factor_enabled": true,
            "hasTaxId": true,
            "hasPhone": false,
            "password_hash": "$argon2id$secret",
            "remember_token": "rt_live",
            "two_factor_secret": "TOTPSECRET",
            "access_token": "at_live",
            "recovery_codes": ["code-1"],
            "recovery_code_hashes": ["hash-1"],
            "api_key": "sk_live",
            "client_secret": "cs_live",
            "private_key": "-----BEGIN-----",
            "signing_secret": "whsec",
            "payer_name_encrypted": "AQIDBA==",
            "session_payload": {"user": 1}
        }));
        assert_eq!(redacted, 12, "{sanitized}");
        assert_absent(
            &sanitized,
            &[
                "argon2id",
                "rt_live",
                "TOTPSECRET",
                "at_live",
                "code-1",
                "hash-1",
                "sk_live",
                "cs_live",
                "BEGIN",
                "whsec",
                "AQIDBA",
                "session_payload",
            ],
        );
        assert_eq!(sanitized["id"], json!("u1"));
        assert_eq!(sanitized["email"], json!("ada@example.test"));
        assert_eq!(sanitized["name"], json!("Ada"));
        assert_eq!(sanitized["provider"], json!("github"));
        assert_eq!(sanitized["expiresAt"], json!("2030-01-01T00:00:00Z"));
        assert_eq!(sanitized["tokenType"], json!("Bearer"));
        assert_eq!(sanitized["two_factor_enabled"], json!(true));
        assert_eq!(sanitized["hasTaxId"], json!(true));
        assert_eq!(sanitized["hasPhone"], json!(false));
    }

    #[test]
    fn strips_secrets_inside_nested_objects_and_arrays() {
        let (sanitized, redacted) = sanitize_export_value(json!({
            "user": {
                "id": "u1",
                "Password_Hash": "hunter2",
                "nested": { "raw_token": "rt", "safe_flag": true }
            },
            "items": [
                { "client_secret": "cs", "id": 1 },
                { "deep": [{ "accessToken": "at", "email": "a@b.test" }] }
            ]
        }));
        assert_eq!(redacted, 4, "{sanitized}");
        assert_absent(&sanitized, &["hunter2", "\"rt\"", "\"cs\"", "\"at\""]);
        assert_eq!(sanitized["user"]["id"], json!("u1"));
        assert_eq!(sanitized["user"]["nested"]["safe_flag"], json!(true));
        assert_eq!(sanitized["items"][0]["id"], json!(1));
        assert_eq!(sanitized["items"][1]["deep"][0]["email"], json!("a@b.test"));
    }

    #[test]
    fn suffix_and_case_matching_is_normalized() {
        for key in [
            "password_hash",
            "PasswordHash",
            "password-hash",
            "PASSWORD",
            "rememberToken",
            "two_factor_secret",
            "TwoFactorSecret",
            "access-token",
            "apiKey",
            "Client_Secret",
            "credential_public_key",
            "payer_name_Encrypted",
            "totp_secret",
            "webhook_secret",
            "recovery_codes",
        ] {
            assert!(is_secret_key(key), "`{key}` must be stripped");
        }
        for key in [
            "two_factor_enabled",
            "two_factor_confirmed_at",
            "has_tax_id",
            "hasTaxId",
            "has_phone",
            "hasPayerName",
            "has_billing_address",
            "email",
            "id",
            "name",
            "provider",
            "expires_at",
            "expiresAt",
            "tokenType",
            "created_at",
            "modules",
        ] {
            assert!(!is_secret_key(key), "`{key}` must be preserved");
        }
    }

    #[test]
    fn primitives_arrays_and_empty_documents_pass_through() {
        let (sanitized, redacted) = sanitize_export_value(json!([1, "two", null, true]));
        assert_eq!(sanitized, json!([1, "two", null, true]));
        assert_eq!(redacted, 0);

        let (sanitized, redacted) = sanitize_export_value(json!({}));
        assert_eq!(sanitized, json!({}));
        assert_eq!(redacted, 0);

        let (sanitized, redacted) = sanitize_export_value(Value::Null);
        assert_eq!(sanitized, Value::Null);
        assert_eq!(redacted, 0);
    }

    #[test]
    fn strips_salt_token_hash_and_ciphertext_keys_and_keeps_flags() {
        let (sanitized, redacted) = sanitize_export_value(json!({
            "totp_salt": "totp-salt-live",
            "reset_token_hash": "reset-hash-live",
            "key_ciphertext": "cipher-live",
            "salt": "bare-salt-live",
            "two_factor_enabled": true,
            "hasPayerName": true,
            "hasTaxId": true,
            "hasPhone": false,
            "hasBillingAddress": true
        }));
        assert_eq!(redacted, 4, "{sanitized}");
        assert_absent(
            &sanitized,
            &["totp-salt-live", "reset-hash-live", "cipher-live", "bare-salt-live"],
        );
        assert_eq!(sanitized["two_factor_enabled"], json!(true));
        assert_eq!(sanitized["hasPayerName"], json!(true));
        assert_eq!(sanitized["hasTaxId"], json!(true));
        assert_eq!(sanitized["hasPhone"], json!(false));
        assert_eq!(sanitized["hasBillingAddress"], json!(true));
        for key in ["totp_salt", "reset_token_hash", "key_ciphertext", "salt"] {
            assert!(is_secret_key(key), "`{key}` must be stripped");
        }
        for key in [
            "two_factor_enabled",
            "hasPayerName",
            "hasTaxId",
            "hasPhone",
            "hasBillingAddress",
        ] {
            assert!(!is_secret_key(key), "`{key}` must be preserved");
        }
    }

    #[test]
    fn counts_every_removed_field_even_when_repeated() {
        let (sanitized, redacted) = sanitize_export_value(json!([
            { "password": "a" },
            { "password": "b", "nested": { "token": "c" } }
        ]));
        assert_eq!(redacted, 3);
        assert_absent(&sanitized, &["\"a\"", "\"b\"", "\"c\""]);
    }
}
