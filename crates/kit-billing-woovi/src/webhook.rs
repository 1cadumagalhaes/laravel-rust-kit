//! Woovi (OpenPix) webhook verification and fail-closed payload parsing.
//!
//! Woovi signs webhooks two ways and this module verifies both:
//!
//! 1. `x-webhook-signature`: base64 RSA-SHA256 (`PKCS#1 v1.5`) over the exact
//!    request body, verified against Woovi's published RSA public keys. This is
//!    the current scheme and the only one that needs no shared secret.
//! 2. `x-openpix-signature`: base64 HMAC-SHA256 over the exact request body, an
//!    optional defense-in-depth check driven by `webhook_hmac_secret`. SHA-1 is
//!    never accepted.
//!
//! An optional `Authorization` header (`webhook_auth_header`) proves the
//! delivery origin. Nothing is parsed until the signature checks pass, and a
//! delivery that carries neither signature header fails closed.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use hmac::{Hmac, KeyInit, Mac};
use http::HeaderMap;
use kit_core::billing::{BillingEnvironment, BillingProviderId, BillingWebhookEvent, WebhookError};
use kit_core::i18n::IsoDateTime;
use rsa::PublicKey;
use rsa::pkcs1::DecodeRsaPublicKey;
use rsa::pkcs1v15::{Signature, VerifyingKey};
use rsa::pkcs8::DecodePublicKey;
use sha2::{Digest, Sha256};
use signature::Verifier;
use subtle::ConstantTimeEq;

/// The RSA-SHA256 body signature header Woovi sends.
pub const WEBHOOK_SIGNATURE_HEADER: &str = "x-webhook-signature";

/// The HMAC-SHA256 body signature header of the legacy OpenPix scheme.
pub const OPENPIX_SIGNATURE_HEADER: &str = "x-openpix-signature";

/// Header carrying the optional webhook origin secret.
pub(crate) const AUTHORIZATION_HEADER: &str = "authorization";

type HmacSha256 = Hmac<Sha256>;

const ENTITY_STATUS_TIMESTAMP_KEYS: [&str; 5] = [
    "occurredAt",
    "paidAt",
    "createdAt",
    "updatedAt",
    "time",
];

/// Decode and structurally validate a base64 RSA `PKCS#1 v1.5` signature before
/// touching any public-key cache or remote endpoint.
pub(crate) fn decode_rsa_signature(signature_base64: &str) -> Result<Signature, WebhookError> {
    let trimmed = signature_base64.trim();
    if trimmed.is_empty() {
        return Err(WebhookError::InvalidSignature);
    }
    let signature_bytes = STANDARD
        .decode(trimmed)
        .map_err(|_| WebhookError::InvalidSignature)?;
    // `rsa` 0.10 enforces modulus sizes in `1024..=8192` bits (`128..=1024` bytes),
    // while `Signature::try_from` accepts arbitrary lengths. Reject implausible
    // byte lengths up front so short garbage never touches the key cache or API.
    if !(128..=1024).contains(&signature_bytes.len()) {
        return Err(WebhookError::InvalidSignature);
    }
    Signature::try_from(signature_bytes.as_slice()).map_err(|_| WebhookError::InvalidSignature)
}

/// Verify an already-decoded RSA-SHA256 (`PKCS#1 v1.5`) signature against PEM
/// public keys.
pub(crate) fn verify_rsa_signature_bytes(
    raw_body: &[u8],
    signature: &Signature,
    public_keys_pem: &[String],
) -> Result<(), WebhookError> {
    if !public_keys_pem.iter().any(|pem| !pem.trim().is_empty()) {
        return Err(WebhookError::MissingSecret);
    }
    let mut verified_any_key_parsed = false;
    for pem in public_keys_pem {
        let Some(verifying_key) = parse_verifying_key(pem) else {
            continue;
        };
        verified_any_key_parsed = true;
        if verifying_key.verify(raw_body, signature).is_ok() {
            return Ok(());
        }
    }
    if verified_any_key_parsed {
        Err(WebhookError::InvalidSignature)
    } else {
        Err(WebhookError::VerificationUnavailable(
            "no configured Woovi webhook public key could be parsed".to_owned(),
        ))
    }
}

/// Verify a base64 RSA-SHA256 (`PKCS#1 v1.5`) signature over `raw_body`.
///
/// Both 1024-bit (the key size Woovi publishes) and 2048/4096-bit keys are
/// accepted; `rsa` 0.10 allows modulus sizes from 1024 bits up.
///
/// # Errors
///
/// - [`WebhookError::MissingSecret`] when `public_keys_pem` holds no non-blank key.
/// - [`WebhookError::InvalidSignature`] when the signature is not valid base64,
///   is not an RSA signature, or matches none of the keys.
/// - [`WebhookError::VerificationUnavailable`] when no configured key parses.
pub fn verify_woovi_webhook_rsa(
    raw_body: &[u8],
    signature_base64: &str,
    public_keys_pem: &[String],
) -> Result<(), WebhookError> {
    if !public_keys_pem.iter().any(|pem| !pem.trim().is_empty()) {
        return Err(WebhookError::MissingSecret);
    }
    let signature = decode_rsa_signature(signature_base64)?;
    verify_rsa_signature_bytes(raw_body, &signature, public_keys_pem)
}

/// Verify a base64 HMAC-SHA256 signature over `raw_body` in constant time.
///
/// # Errors
///
/// - [`WebhookError::MissingSecret`] when `secret` is absent or blank.
/// - [`WebhookError::InvalidSignature`] when the signature is not valid base64
///   or does not match.
pub fn verify_woovi_webhook_hmac(
    raw_body: &[u8],
    signature_base64: &str,
    secret: Option<&str>,
) -> Result<(), WebhookError> {
    let secret = secret
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or(WebhookError::MissingSecret)?;
    let provided = STANDARD
        .decode(signature_base64.trim())
        .map_err(|_| WebhookError::InvalidSignature)?;
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes())
        .map_err(|_| WebhookError::MissingSecret)?;
    mac.update(raw_body);
    let expected = mac.finalize().into_bytes();
    let expected_ref: &[u8] = expected.as_ref();
    if provided.len() == expected_ref.len()
        && bool::from(provided.as_slice().ct_eq(expected_ref))
    {
        Ok(())
    } else {
        Err(WebhookError::InvalidSignature)
    }
}

/// Parse a PEM RSA public key in either SPKI (`BEGIN PUBLIC KEY`, the format
/// Woovi publishes) or PKCS#1 (`BEGIN RSA PUBLIC KEY`) encoding.
pub(crate) fn parse_verifying_key(pem: &str) -> Option<VerifyingKey<Sha256>> {
    let trimmed = pem.trim();
    if trimmed.is_empty() {
        return None;
    }
    let public_key = if trimmed.contains("BEGIN RSA PUBLIC KEY") {
        PublicKey::from_pkcs1_pem(trimmed).ok()?
    } else {
        PublicKey::from_public_key_pem(trimmed).ok()?
    };
    Some(VerifyingKey::new(public_key))
}

/// Read one header value, rejecting duplicates.
///
/// A duplicated security header is always a fail-closed condition: proxies and
/// senders disagreeing about a signature is exactly the case where the first or
/// last value must not be picked silently.
pub(crate) fn single_header<'a>(
    headers: &'a HeaderMap,
    name: &str,
) -> Result<Option<&'a str>, WebhookError> {
    let mut values = headers.get_all(name).iter();
    let Some(first) = values.next() else {
        return Ok(None);
    };
    if values.next().is_some() {
        return Err(WebhookError::InvalidSignature);
    }
    first
        .to_str()
        .map(Some)
        .map_err(|_| WebhookError::InvalidSignature)
}

/// Compare the `Authorization` webhook header against the configured origin
/// secret in constant time.
///
/// # Errors
///
/// Returns [`WebhookError::InvalidSignature`] when the header is missing,
/// duplicated, or does not match.
pub(crate) fn verify_authorization_header(
    headers: &HeaderMap,
    expected: &str,
) -> Result<(), WebhookError> {
    let provided = single_header(headers, AUTHORIZATION_HEADER)?
        .ok_or(WebhookError::InvalidSignature)?;
    let expected_digest = Sha256::digest(expected.as_bytes());
    let provided_digest = Sha256::digest(provided.trim().as_bytes());
    if bool::from(expected_digest.as_slice().ct_eq(provided_digest.as_slice())) {
        Ok(())
    } else {
        Err(WebhookError::InvalidSignature)
    }
}

/// Extract the public key PEMs from a `GET /api/v1/webhook/public-keys` body.
///
/// Woovi answers with `{ "publicKeys": [{ "key": "-----BEGIN PUBLIC KEY..." }] }`;
/// the snake_case spelling is accepted as well.
pub(crate) fn extract_public_keys(payload: &serde_json::Value) -> Vec<String> {
    let entries = payload
        .get("publicKeys")
        .or_else(|| payload.get("public_keys"))
        .and_then(serde_json::Value::as_array);
    let Some(entries) = entries else {
        return Vec::new();
    };
    entries
        .iter()
        .filter_map(|entry| {
            entry
                .get("key")
                .and_then(serde_json::Value::as_str)
                .or_else(|| entry.as_str())
        })
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .collect()
}

/// Parse a cryptographically verified Woovi webhook body into a canonical event.
///
/// # Errors
///
/// - [`WebhookError::MalformedPayload`] when the body is not a JSON object, when
///   `event` is missing or empty, or when a present `environment` is not a string.
/// - [`WebhookError::EnvironmentMismatch`] when a present `environment` does not
///   name this adapter's environment.
pub(crate) fn parse_woovi_webhook(
    raw_body: &[u8],
    expected_environment: BillingEnvironment,
) -> Result<BillingWebhookEvent, WebhookError> {
    let payload: serde_json::Value = serde_json::from_slice(raw_body)
        .map_err(|error| WebhookError::MalformedPayload(error.to_string()))?;
    let object = payload.as_object().ok_or_else(|| {
        WebhookError::MalformedPayload("webhook payload must be a JSON object".to_owned())
    })?;

    let event_type = object
        .get("event")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            WebhookError::MalformedPayload("webhook `event` must not be empty".to_owned())
        })?;
    if event_type.len() > 200 {
        return Err(WebhookError::MalformedPayload(
            "webhook `event` is too long".to_owned(),
        ));
    }

    // Absent is fine (Woovi itself sends no environment field), but a present
    // value of the wrong type is a fail-closed condition rather than a skip.
    if let Some(environment) = object.get("environment") {
        let matches_environment = environment
            .as_str()
            .map(|value| value.trim().eq_ignore_ascii_case(expected_environment.as_str()))
            .unwrap_or(false);
        if !matches_environment {
            return Err(WebhookError::EnvironmentMismatch);
        }
    }

    let provider_event_id = non_empty_str(object.get("eventId"))
        .or_else(|| non_empty_str(object.get("id")))
        .map(str::to_owned);

    let charge = object.get("charge").and_then(serde_json::Value::as_object);
    let refund = object.get("refund").and_then(serde_json::Value::as_object);
    let pix = object.get("pix").and_then(serde_json::Value::as_object);
    let subscription = object
        .get("subscription")
        .and_then(serde_json::Value::as_object);
    let pix_automatic = object
        .get("pixAutomatic")
        .and_then(serde_json::Value::as_object);
    let pix_recurring = subscription
        .and_then(|subscription| subscription.get("pixRecurring"))
        .and_then(serde_json::Value::as_object);

    // Match checkout/reconcile precedence exactly:
    // - charge: id -> correlationID -> identifier -> transactionID
    // - subscription: id -> globalID -> correlationID
    // - refund events: prefer parent charge reference, never `refund.correlationID`
    //   (which is the refund's own idempotency key and 404s on `/api/v1/charge/{id}`).
    let is_refund_event = event_type.to_ascii_lowercase().contains("refund")
        || (refund.is_some() && charge.is_none());
    let entity_external_id = if is_refund_event {
        first_value([
            container_str(charge, "id"),
            container_str(charge, "correlationID"),
            container_str(charge, "identifier"),
            container_str(charge, "transactionID"),
            container_str(refund, "chargeCorrelationID"),
            container_str(refund, "chargeId"),
            container_str(refund, "transactionID"),
        ])
    } else {
        first_value([
            container_str(charge, "id"),
            container_str(charge, "correlationID"),
            container_str(charge, "identifier"),
            container_str(charge, "transactionID"),
            container_str(subscription, "id"),
            container_str(subscription, "globalID"),
            container_str(subscription, "correlationID"),
            container_str(pix_automatic, "id"),
        ])
    }
    .map(str::to_owned);

    let entity_status = first_value([
        container_str(charge, "status"),
        container_str(refund, "status"),
        container_str(subscription, "status"),
        container_str(pix_recurring, "status"),
        container_str(pix_automatic, "status"),
    ])
    .map(str::to_owned);

    let event_occurred_at = first_timestamp(&[
        charge,
        refund,
        subscription,
        pix_recurring,
        pix_automatic,
        pix,
    ])
    .or_else(|| first_timestamp(&[Some(object)]));

    Ok(BillingWebhookEvent::new(
        BillingProviderId::Woovi,
        expected_environment,
        provider_event_id,
        event_type,
        entity_external_id,
        entity_status,
        event_occurred_at,
        raw_body,
    ))
}

fn container_str<'a>(
    container: Option<&'a serde_json::Map<String, serde_json::Value>>,
    key: &str,
) -> Option<&'a str> {
    non_empty_str(container?.get(key))
}

fn non_empty_str(value: Option<&serde_json::Value>) -> Option<&str> {
    value
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

fn first_value<const N: usize>(candidates: [Option<&str>; N]) -> Option<&str> {
    candidates.into_iter().flatten().next()
}

fn first_timestamp(
    containers: &[Option<&serde_json::Map<String, serde_json::Value>>],
) -> Option<IsoDateTime> {
    for container in containers.iter().flatten() {
        for key in ENTITY_STATUS_TIMESTAMP_KEYS {
            if let Some(parsed) = container_str(Some(container), key)
                .and_then(|raw| IsoDateTime::parse_rfc3339(raw).ok())
            {
                return Some(parsed);
            }
        }
    }
    None
}
