//! Key-rotation-safe AES-256-GCM envelope encryption for billing PII and
//! recursive scrubbing of sensitive webhook payload fields.

use std::collections::BTreeMap;
use std::fmt;

use aes_gcm::aead::{Aead, Payload};
use aes_gcm::{Aes256Gcm, Key, KeyInit, Nonce};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use hmac::{Hmac, Mac as _};
use serde_json::{Map, Value};
use sha2::Sha256;

const ENVELOPE_PREFIX: &[u8] = b"v1:";
const NONCE_LEN: usize = 12;
const TAG_LEN: usize = 16;

const SENSITIVE_WEBHOOK_KEYS: &[&str] = &[
    "email",
    "customeremail",
    "receiptemail",
    "payeremail",
    "phone",
    "phonenumber",
    "cellphone",
    "cpf",
    "cnpj",
    "taxid",
    "taxidvalue",
    "taxids",
    "address",
    "billingaddress",
    "shipping",
    "zip",
    "zipcode",
    "postalcode",
    "billingdetails",
    "card",
    "clientsecret",
    "brcodebase64",
    "name",
    "customername",
    "fullname",
    "payername",
    "document",
    "secret",
];

type HmacSha256 = Hmac<Sha256>;

/// Errors raised by [`BillingPiiCipher`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CryptoError {
    /// A key identifier is empty or contains `:`.
    #[error("invalid encryption key id `{0}`: must be non-empty and must not contain `:`")]
    InvalidKeyId(String),
    /// A base64-encoded key could not be decoded or did not decode to 32 bytes.
    #[error("invalid base64 key `{label}`: expected 32 decoded bytes")]
    InvalidKeyMaterial {
        /// Human-readable label for the key that failed validation.
        label: &'static str,
    },
    /// System randomness failed while generating a nonce.
    #[error("failed to generate random nonce")]
    RandomnessFailed,
    /// AEAD encryption failed.
    #[error("failed to encrypt billing PII")]
    EncryptionFailed,
    /// Envelope framing is invalid.
    #[error("malformed encrypted billing PII envelope")]
    MalformedEnvelope,
    /// The envelope references an unknown key id.
    #[error("unknown encryption key id `{0}`")]
    UnknownKeyId(String),
    /// The active encryption key reuses the tax-id HMAC key.
    #[error("active encryption key and hash key must be distinct")]
    KeyReuse,
    /// AEAD decryption or tag verification failed.
    #[error("failed to decrypt billing PII")]
    DecryptionFailed,
}

/// Key-rotation-safe AES-256-GCM envelope cipher for billing payer PII.
///
/// Wire format:
/// `b"v1:" + key_id + b":" + 12-byte random nonce + ciphertext_with_tag`.
/// The `b"v1:" + key_id + b":"` header is also authenticated as AAD so key-id
/// tampering is rejected.
///
/// `Debug` redacts all key material and prints only key identifiers.
#[derive(Clone)]
pub struct BillingPiiCipher {
    active_key_id: String,
    active_key: [u8; 32],
    previous_keys: BTreeMap<String, [u8; 32]>,
    hash_key: [u8; 32],
}

impl fmt::Debug for BillingPiiCipher {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let previous_key_ids: Vec<&str> = self.previous_keys.keys().map(String::as_str).collect();
        f.debug_struct("BillingPiiCipher")
            .field("active_key_id", &self.active_key_id)
            .field("active_key", &"[redacted]")
            .field("previous_key_ids", &previous_key_ids)
            .field("hash_key", &"[redacted]")
            .finish()
    }
}

impl BillingPiiCipher {
    /// Construct a cipher with an active 256-bit encryption key and a 256-bit
    /// HMAC-SHA256 key used by [`Self::hash_tax_id`].
    ///
    /// # Errors
    ///
    /// Returns [`CryptoError::InvalidKeyId`] when `active_key_id` is empty or
    /// contains `:`.
    pub fn new(
        active_key_id: impl Into<String>,
        active_key: [u8; 32],
        hash_key: [u8; 32],
    ) -> Result<Self, CryptoError> {
        let active_key_id = active_key_id.into();
        validate_key_id(&active_key_id)?;
        if active_key == hash_key {
            return Err(CryptoError::KeyReuse);
        }
        Ok(Self {
            active_key_id,
            active_key,
            previous_keys: BTreeMap::new(),
            hash_key,
        })
    }

    /// Construct a cipher from standard base64-encoded 32-byte active and hash keys.
    ///
    /// # Errors
    ///
    /// Returns [`CryptoError::InvalidKeyId`] when `active_key_id` is invalid, or
    /// [`CryptoError::InvalidKeyMaterial`] when either key does not decode to
    /// exactly 32 bytes.
    pub fn from_base64_key(
        active_key_id: impl Into<String>,
        active_key_b64: &str,
        hash_key_b64: &str,
    ) -> Result<Self, CryptoError> {
        let active_key = decode_key_32(active_key_b64, "active_key")?;
        let hash_key = decode_key_32(hash_key_b64, "hash_key")?;
        Self::new(active_key_id, active_key, hash_key)
    }

    /// Register a previous 256-bit key so envelopes encrypted before rotation
    /// remain decryptable.
    ///
    /// # Errors
    ///
    /// Returns [`CryptoError::InvalidKeyId`] when `key_id` is empty or contains `:`.
    pub fn with_previous_key(
        mut self,
        key_id: impl Into<String>,
        key: [u8; 32],
    ) -> Result<Self, CryptoError> {
        let key_id = key_id.into();
        validate_key_id(&key_id)?;
        self.previous_keys.insert(key_id, key);
        Ok(self)
    }

    /// The active key identifier used for new envelopes.
    #[must_use]
    pub fn active_key_id(&self) -> &str {
        &self.active_key_id
    }

    /// Encrypt `plaintext` with the active AES-256-GCM key and a random 96-bit nonce.
    ///
    /// # Errors
    ///
    /// Returns [`CryptoError::RandomnessFailed`] if OS randomness fails or
    /// [`CryptoError::EncryptionFailed`] if encryption fails.
    pub fn encrypt(&self, plaintext: &[u8]) -> Result<Vec<u8>, CryptoError> {
        let mut nonce_bytes = [0_u8; NONCE_LEN];
        getrandom::fill(&mut nonce_bytes).map_err(|_| CryptoError::RandomnessFailed)?;

        let header = build_header(&self.active_key_id);
        let cipher = Aes256Gcm::new(&Key::<Aes256Gcm>::from(self.active_key));
        let nonce = Nonce::from(nonce_bytes);
        let ciphertext = cipher
            .encrypt(
                &nonce,
                Payload {
                    msg: plaintext,
                    aad: &header,
                },
            )
            .map_err(|_| CryptoError::EncryptionFailed)?;

        let mut out = Vec::with_capacity(header.len() + NONCE_LEN + ciphertext.len());
        out.extend_from_slice(&header);
        out.extend_from_slice(&nonce_bytes);
        out.extend_from_slice(&ciphertext);
        Ok(out)
    }

    /// Decrypt an envelope produced by [`Self::encrypt`], selecting the key
    /// matching the envelope's `key_id` from the active or previous keys.
    ///
    /// # Errors
    ///
    /// Returns [`CryptoError::MalformedEnvelope`], [`CryptoError::UnknownKeyId`],
    /// or [`CryptoError::DecryptionFailed`].
    pub fn decrypt(&self, envelope: &[u8]) -> Result<Vec<u8>, CryptoError> {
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
        let header_len = ENVELOPE_PREFIX.len() + sep + 1;
        let header = &envelope[..header_len];
        let payload = &envelope[header_len..];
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

        let cipher = Aes256Gcm::new(&Key::<Aes256Gcm>::from(*key_bytes));
        let nonce = Nonce::from(nonce_bytes);
        cipher
            .decrypt(
                &nonce,
                Payload {
                    msg: ciphertext,
                    aad: header,
                },
            )
            .map_err(|_| CryptoError::DecryptionFailed)
    }

    /// Compute a keyed lowercase-hex HMAC-SHA256 digest for a normalized tax ID
    /// (keeping only ASCII alphanumeric characters, uppercased).
    #[must_use]
    pub fn hash_tax_id(&self, tax_id: &str) -> String {
        let normalized: String = tax_id
            .chars()
            .filter(char::is_ascii_alphanumeric)
            .map(|ch| ch.to_ascii_uppercase())
            .collect();
        let mut mac =
            HmacSha256::new_from_slice(&self.hash_key).expect("HMAC accepts any key length");
        mac.update(normalized.as_bytes());
        hex::encode(mac.finalize().into_bytes())
    }

    /// Compute a domain-separated, keyed lowercase-hex HMAC-SHA256 digest over
    /// `"{domain}:{value}"` using the cipher's hash key.
    #[must_use]
    pub fn hash_scoped(&self, domain: &str, value: &str) -> String {
        // RFC 2104: keys shorter than the 64-byte SHA-256 block size are
        // zero-padded on the right, so constructing from the full block key is
        // infallible and produces the same HMAC as `new_from_slice`.
        let mut padded_key = [0_u8; 64];
        padded_key[..self.hash_key.len()].copy_from_slice(&self.hash_key);
        let mut mac = HmacSha256::new(&padded_key.into());
        mac.update(domain.as_bytes());
        mac.update(b":");
        mac.update(value.as_bytes());
        hex::encode(mac.finalize().into_bytes())
    }
}

/// Recursively scrub sensitive payer/payment fields from a webhook JSON payload.
///
/// Keys normalized to lowercase ASCII alphanumerics matching
/// [`SENSITIVE_WEBHOOK_KEYS`] have their values replaced with `"[redacted]"`,
/// while IDs, statuses, event types, amounts, currencies, timestamps, and
/// non-sensitive metadata keys (such as `account_id`, `plan_key`, and
/// `correlation_id`) are preserved.
#[must_use]
pub fn scrub_webhook_payload(value: &Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut scrubbed = Map::with_capacity(map.len());
            for (key, val) in map {
                if is_sensitive_key(key) {
                    scrubbed.insert(key.clone(), Value::String("[redacted]".to_owned()));
                } else {
                    scrubbed.insert(key.clone(), scrub_webhook_payload(val));
                }
            }
            Value::Object(scrubbed)
        }
        Value::Array(items) => Value::Array(items.iter().map(scrub_webhook_payload).collect()),
        other => other.clone(),
    }
}

fn is_sensitive_key(key: &str) -> bool {
    let normalized: String = key
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|ch| ch.to_ascii_lowercase())
        .collect();
    SENSITIVE_WEBHOOK_KEYS.contains(&normalized.as_str())
}

fn validate_key_id(key_id: &str) -> Result<(), CryptoError> {
    if key_id.is_empty() || key_id.contains(':') {
        return Err(CryptoError::InvalidKeyId(key_id.to_owned()));
    }
    Ok(())
}

fn decode_key_32(encoded: &str, label: &'static str) -> Result<[u8; 32], CryptoError> {
    let decoded = BASE64_STANDARD
        .decode(encoded.trim())
        .map_err(|_| CryptoError::InvalidKeyMaterial { label })?;
    decoded
        .try_into()
        .map_err(|_| CryptoError::InvalidKeyMaterial { label })
}

fn build_header(key_id: &str) -> Vec<u8> {
    let mut header = Vec::with_capacity(ENVELOPE_PREFIX.len() + key_id.len() + 1);
    header.extend_from_slice(ENVELOPE_PREFIX);
    header.extend_from_slice(key_id.as_bytes());
    header.push(b':');
    header
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn key_a() -> [u8; 32] {
        [0x11; 32]
    }

    fn key_b() -> [u8; 32] {
        [0x22; 32]
    }

    fn hash_k() -> [u8; 32] {
        [0x33; 32]
    }

    #[test]
    fn encrypt_decrypt_roundtrip_and_wire_prefix() {
        let cipher = BillingPiiCipher::new("k1", key_a(), hash_k()).unwrap();
        let envelope = cipher.encrypt(b"123.456.789-09").unwrap();
        assert!(envelope.starts_with(b"v1:k1:"));
        assert!(envelope.len() > b"v1:k1:".len() + NONCE_LEN + TAG_LEN);
        let recovered = cipher.decrypt(&envelope).unwrap();
        assert_eq!(recovered, b"123.456.789-09");
        // Random nonce guarantees distinct envelopes for the same plaintext.
        let envelope2 = cipher.encrypt(b"123.456.789-09").unwrap();
        assert_ne!(envelope, envelope2);
    }

    #[test]
    fn from_base64_key_and_key_rotation() {
        let k1_b64 = BASE64_STANDARD.encode(key_a());
        let hk_b64 = BASE64_STANDARD.encode(hash_k());
        let old_cipher = BillingPiiCipher::from_base64_key("k1", &k1_b64, &hk_b64).unwrap();
        let old_envelope = old_cipher.encrypt(b"ada@example.test").unwrap();

        let rotated = BillingPiiCipher::new("k2", key_b(), hash_k())
            .unwrap()
            .with_previous_key("k1", key_a())
            .unwrap();
        assert_eq!(rotated.decrypt(&old_envelope).unwrap(), b"ada@example.test");
        let new_envelope = rotated.encrypt(b"ada@example.test").unwrap();
        assert!(new_envelope.starts_with(b"v1:k2:"));
        assert_eq!(rotated.decrypt(&new_envelope).unwrap(), b"ada@example.test");
        assert_eq!(
            old_cipher.decrypt(&new_envelope),
            Err(CryptoError::UnknownKeyId("k2".to_owned()))
        );
    }

    #[test]
    fn wrong_key_and_tampered_header_fail_closed() {
        let cipher_a = BillingPiiCipher::new("k1", key_a(), hash_k()).unwrap();
        let cipher_wrong = BillingPiiCipher::new("k1", key_b(), hash_k()).unwrap();
        let envelope = cipher_a.encrypt(b"secret").unwrap();
        assert_eq!(
            cipher_wrong.decrypt(&envelope),
            Err(CryptoError::DecryptionFailed)
        );

        let mut tampered = envelope;
        let last = tampered.len() - 1;
        tampered[last] ^= 0xFF;
        assert_eq!(
            cipher_a.decrypt(&tampered),
            Err(CryptoError::DecryptionFailed)
        );

        assert!(matches!(
            cipher_a.decrypt(b"not-an-envelope"),
            Err(CryptoError::MalformedEnvelope)
        ));
        assert!(matches!(
            BillingPiiCipher::new("bad:id", key_a(), hash_k()),
            Err(CryptoError::InvalidKeyId(_))
        ));
        assert!(matches!(
            BillingPiiCipher::from_base64_key("k1", "AAAA", &BASE64_STANDARD.encode(hash_k())),
            Err(CryptoError::InvalidKeyMaterial {
                label: "active_key"
            })
        ));
    }

    #[test]
    fn hash_tax_id_normalizes_punctuation_and_case() {
        let cipher = BillingPiiCipher::new("k1", key_a(), hash_k()).unwrap();
        let a = cipher.hash_tax_id("123.456.789-09");
        let b = cipher.hash_tax_id("12345678909");
        assert_eq!(a, b);
        assert_eq!(a.len(), 64);
        assert!(
            a.bytes()
                .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
        );

        let c = cipher.hash_tax_id("ab.cde.fgh/0001-99");
        let d = cipher.hash_tax_id("ABCDEFGH000199");
        assert_eq!(c, d);

        let other_key = BillingPiiCipher::new("k1", key_a(), key_b()).unwrap();
        assert_ne!(a, other_key.hash_tax_id("12345678909"));
    }

    #[test]
    fn hash_scoped_is_keyed_and_domain_separated() {
        use sha2::Digest as _;

        let cipher = BillingPiiCipher::new("k1", key_a(), hash_k()).unwrap();
        let other_key = BillingPiiCipher::new("k1", key_a(), key_b()).unwrap();

        let digest = cipher.hash_scoped("public_lead_ip", "203.0.113.10");
        assert_eq!(digest.len(), 64);
        assert!(
            digest
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
        );

        let mut expected_mac = HmacSha256::new_from_slice(&hash_k()).unwrap();
        expected_mac.update(b"public_lead_ip:203.0.113.10");
        assert_eq!(digest, hex::encode(expected_mac.finalize().into_bytes()));

        let unsalted_plain = hex::encode(Sha256::digest(b"203.0.113.10"));
        let unsalted_scoped = hex::encode(Sha256::digest(b"public_lead_ip:203.0.113.10"));
        assert_ne!(digest, unsalted_plain);
        assert_ne!(digest, unsalted_scoped);

        assert_ne!(
            digest,
            other_key.hash_scoped("public_lead_ip", "203.0.113.10")
        );
        assert_ne!(digest, cipher.hash_scoped("other_domain", "203.0.113.10"));
    }

    #[test]
    fn new_and_from_base64_key_reject_key_reuse() {
        assert_eq!(
            BillingPiiCipher::new("k1", key_a(), key_a()).unwrap_err(),
            CryptoError::KeyReuse
        );
        let k_b64 = BASE64_STANDARD.encode(key_a());
        assert_eq!(
            BillingPiiCipher::from_base64_key("k1", &k_b64, &k_b64).unwrap_err(),
            CryptoError::KeyReuse
        );
    }

    #[test]
    fn cipher_debug_redacts_all_secret_bytes() {
        let active = [0xA5; 32];
        let prev = [0x5A; 32];
        let hk = [0xC3; 32];
        let cipher = BillingPiiCipher::new("active-2026", active, hk)
            .unwrap()
            .with_previous_key("old-2025", prev)
            .unwrap();
        let debug = format!("{cipher:?}");
        assert!(debug.contains("active-2026"), "{debug}");
        assert!(debug.contains("old-2025"), "{debug}");
        assert!(debug.contains("[redacted]"), "{debug}");
        for needle in ["165", "195", "90", "a5", "c3", "5a"] {
            assert!(
                !debug.to_lowercase().contains(needle),
                "leaked `{needle}` in {debug}"
            );
        }
    }

    #[test]
    fn scrub_webhook_payload_redacts_sensitive_keys_and_preserves_metadata() {
        let raw = json!({
            "id": "evt_123",
            "type": "checkout.paid",
            "created_at": "2026-12-19T12:00:00Z",
            "data": {
                "status": "paid",
                "amount": 4900,
                "currency": "BRL",
                "customer": {
                    "id": "cus_123",
                    "email": "ada@example.test",
                    "name": "Ada Lovelace",
                    "taxId": "123.456.789-09",
                    "tax_id": "123.456.789-09",
                    "CPF": "123.456.789-09",
                    "CNPJ": "12.345.678/0001-99",
                    "cellphone": "+5511999990000",
                    "phone": "+5511999990000",
                    "zipCode": "01001-000",
                    "zip_code": "01001-000",
                    "address": { "street": "Rua A" },
                    "tax_ids": [{ "type": "br_cpf", "value": "123" }]
                },
                "billing_details": { "email": "nested@example.test" },
                "card": { "last4": "4242" },
                "client_secret": "pi_secret_xyz",
                "br_code_base64": "data:image/png;base64,AAAA",
                "metadata": {
                    "account_id": "01950000-0000-7000-8000-000000000001",
                    "plan_key": "pro"
                }
            },
            "items": [
                { "id": "item_1", "email": "item@example.test" }
            ]
        });

        let scrubbed = scrub_webhook_payload(&raw);
        let serialized = scrubbed.to_string();
        for secret in [
            "ada@example.test",
            "Ada Lovelace",
            "123.456.789-09",
            "12.345.678/0001-99",
            "+5511999990000",
            "01001-000",
            "Rua A",
            "nested@example.test",
            "4242",
            "pi_secret_xyz",
            "data:image/png",
            "item@example.test",
        ] {
            assert!(
                !serialized.contains(secret),
                "`{secret}` leaked: {serialized}"
            );
        }

        assert_eq!(scrubbed["id"], "evt_123");
        assert_eq!(scrubbed["type"], "checkout.paid");
        assert_eq!(scrubbed["created_at"], "2026-12-19T12:00:00Z");
        assert_eq!(scrubbed["data"]["status"], "paid");
        assert_eq!(scrubbed["data"]["amount"], 4900);
        assert_eq!(scrubbed["data"]["currency"], "BRL");
        assert_eq!(scrubbed["data"]["customer"]["id"], "cus_123");
        assert_eq!(scrubbed["data"]["customer"]["taxId"], "[redacted]");
        assert_eq!(scrubbed["data"]["billing_details"], "[redacted]");
        assert_eq!(scrubbed["data"]["card"], "[redacted]");
        assert_eq!(scrubbed["data"]["client_secret"], "[redacted]");
        assert_eq!(scrubbed["data"]["br_code_base64"], "[redacted]");
        assert_eq!(scrubbed["data"]["customer"]["tax_ids"], "[redacted]");
        assert_eq!(
            scrubbed["data"]["metadata"]["account_id"],
            "01950000-0000-7000-8000-000000000001"
        );
        assert_eq!(scrubbed["data"]["metadata"]["plan_key"], "pro");
        assert_eq!(scrubbed["items"][0]["id"], "item_1");
        assert_eq!(scrubbed["items"][0]["email"], "[redacted]");
    }
}
