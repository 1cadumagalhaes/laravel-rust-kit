//! Fail-closed Polar Standard Webhooks signature verification and event
//! extraction.
//!
//! Verification runs in a fixed order and refuses to operate with a missing
//! secret: secret check, signing-key derivation, strict header parse
//! (rejecting missing/duplicate headers), HMAC-SHA256 over
//! `{webhook-id}.{webhook-timestamp}.{raw_body}` compared in constant time
//! against every `v1` candidate, bounded timestamp replay window, JSON payload
//! parse, explicit environment assertion, and canonical event extraction.
//!
//! The event occurrence timestamp is taken from the payload only — never from
//! the per-retry `webhook-timestamp` header — so retries and redeliveries
//! produce the same deterministic deduplication key.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use hmac::{Hmac, KeyInit, Mac};
use http::HeaderMap;
use kit_core::billing::{BillingEnvironment, BillingProviderId, BillingWebhookEvent, WebhookError};
use kit_core::i18n::IsoDateTime;
use serde_json::Value;
use sha2::Sha256;
use subtle::{Choice, ConstantTimeEq};

type HmacSha256 = Hmac<Sha256>;

/// The Standard Webhooks event identifier header.
pub const WEBHOOK_ID_HEADER: &str = "webhook-id";
/// The Standard Webhooks delivery timestamp header (Unix seconds).
pub const WEBHOOK_TIMESTAMP_HEADER: &str = "webhook-timestamp";
/// The Standard Webhooks signature header (`v1,<base64> ...`).
pub const WEBHOOK_SIGNATURE_HEADER: &str = "webhook-signature";

/// Verify a Polar webhook at a caller-supplied clock instant.
///
/// This is the deterministic core behind
/// [`BillingProvider::verify_webhook`](kit_core::billing::BillingProvider::verify_webhook).
///
/// # Errors
///
/// Fail-closed [`WebhookError`] values in verification order:
/// - [`WebhookError::MissingSecret`] when `secret` is empty or whitespace;
/// - [`WebhookError::VerificationUnavailable`] when the Standard Webhooks
///   secret is not valid base64 or decodes to an empty key (unless
///   `allow_legacy_utf8_secret` is enabled);
/// - [`WebhookError::InvalidSignature`] when any required header is missing,
///   duplicated, non-UTF-8, or empty, when the timestamp or signature tokens
///   are malformed, when there is no `v1` candidate, or when no candidate
///   matches the HMAC;
/// - [`WebhookError::ExpiredTimestamp`] when `tolerance_secs <= 0` or the
///   timestamp is outside the tolerance window;
/// - [`WebhookError::MalformedPayload`] when the JSON payload is invalid,
///   missing required fields, or has an unknown/non-string `environment`;
/// - [`WebhookError::EnvironmentMismatch`] when an explicit payload
///   `environment` does not match `expected_env`.
pub fn verify_polar_webhook_at(
    headers: &HeaderMap,
    raw_body: &[u8],
    secret: &str,
    expected_env: BillingEnvironment,
    tolerance_secs: i64,
    now_unix: i64,
    allow_legacy_utf8_secret: bool,
) -> Result<BillingWebhookEvent, WebhookError> {
    // 1. Never fail open on a missing secret.
    let secret = secret.trim();
    if secret.is_empty() {
        return Err(WebhookError::MissingSecret);
    }

    // 2. Derive the signing key. Post-2026-09-08 Standard Webhooks secrets are
    //    `whsec_` + base64; fail closed when decoding fails instead of
    //    silently falling back to raw UTF-8 bytes.
    let signing_key = derive_signing_key(secret, allow_legacy_utf8_secret)?;

    // 3. Require exactly one non-empty UTF-8 value for each signed header.
    let webhook_id = single_header(headers, WEBHOOK_ID_HEADER)?;
    let timestamp_raw = single_header(headers, WEBHOOK_TIMESTAMP_HEADER)?;
    let signature_raw = single_header(headers, WEBHOOK_SIGNATURE_HEADER)?;

    // 4. Parse the timestamp and signature tokens strictly.
    let timestamp = parse_timestamp_header(timestamp_raw)?;
    let candidates = parse_signature_header(signature_raw)?;

    // 5. HMAC-SHA256 over `{webhook-id}.{webhook-timestamp}.{raw_body}`,
    //    compared across every v1 candidate without short-circuiting.
    let mut mac = HmacSha256::new_from_slice(&signing_key).map_err(|_| {
        WebhookError::VerificationUnavailable("Polar webhook signing key is invalid".to_owned())
    })?;
    mac.update(webhook_id.as_bytes());
    mac.update(b".");
    mac.update(timestamp_raw.as_bytes());
    mac.update(b".");
    mac.update(raw_body);
    let expected = mac.finalize().into_bytes();

    let mut matched = Choice::from(0u8);
    for candidate in &candidates {
        if let Ok(decoded) = STANDARD.decode(candidate)
            && decoded.len() == expected.len()
        {
            matched |= expected.as_slice().ct_eq(decoded.as_slice());
        }
    }
    if !bool::from(matched) {
        return Err(WebhookError::InvalidSignature);
    }

    // 6. Replay window: non-positive tolerance fails closed.
    if tolerance_secs <= 0 {
        return Err(WebhookError::ExpiredTimestamp);
    }
    let tolerance = u64::try_from(tolerance_secs).map_err(|_| WebhookError::ExpiredTimestamp)?;
    if now_unix.abs_diff(timestamp) > tolerance {
        return Err(WebhookError::ExpiredTimestamp);
    }

    // 7. Only after crypto and timestamp checks, parse the JSON envelope.
    let root: Value = serde_json::from_slice(raw_body)
        .map_err(|error| WebhookError::MalformedPayload(format!("invalid payload JSON: {error}")))?;
    let root = root
        .as_object()
        .ok_or_else(|| WebhookError::MalformedPayload("payload must be a JSON object".to_owned()))?;

    let event_type = match root.get("type") {
        Some(Value::String(text)) if !text.trim().is_empty() => text.clone(),
        Some(Value::String(_)) => {
            return Err(WebhookError::MalformedPayload(
                "payload `type` must not be empty".to_owned(),
            ));
        }
        Some(_) => {
            return Err(WebhookError::MalformedPayload(
                "payload `type` must be a string".to_owned(),
            ));
        }
        None => {
            return Err(WebhookError::MalformedPayload(
                "missing required field `type`".to_owned(),
            ));
        }
    };

    let data = match root.get("data") {
        Some(Value::Object(map)) => map,
        _ => {
            return Err(WebhookError::MalformedPayload(
                "payload `data` must be a JSON object".to_owned(),
            ));
        }
    };

    match root.get("environment") {
        None => {}
        Some(Value::String(environment)) => match environment.as_str() {
            "sandbox" => {
                if expected_env != BillingEnvironment::Sandbox {
                    return Err(WebhookError::EnvironmentMismatch);
                }
            }
            "live" => {
                if expected_env != BillingEnvironment::Live {
                    return Err(WebhookError::EnvironmentMismatch);
                }
            }
            other => {
                return Err(WebhookError::MalformedPayload(format!(
                    "unknown payload environment `{other}`"
                )));
            }
        },
        Some(_) => {
            return Err(WebhookError::MalformedPayload(
                "payload `environment` must be a string".to_owned(),
            ));
        }
    }

    // 8. Extract the canonical entity fields. Refund events reconcile against
    //    the parent order, so prefer `data.order_id` there.
    let entity_external_id = if event_type.starts_with("refund.") {
        match optional_string_field(data, "order_id")? {
            Some(order_id) if !order_id.trim().is_empty() => order_id,
            _ => required_entity_id(data)?,
        }
    } else {
        required_entity_id(data)?
    };
    let entity_status = optional_string_field(data, "status")?;

    // 9. Occurrence time comes from the payload only, never from the
    //    per-retry `webhook-timestamp` header.
    let event_occurred_at = extract_event_occurred_at(root, data)?;

    // 10. Build the canonical deduplicated event.
    Ok(BillingWebhookEvent::new(
        BillingProviderId::Polar,
        expected_env,
        Some(webhook_id.to_owned()),
        event_type,
        Some(entity_external_id),
        entity_status,
        event_occurred_at,
        raw_body,
    ))
}

fn derive_signing_key(
    secret: &str,
    allow_legacy_utf8_secret: bool,
) -> Result<Vec<u8>, WebhookError> {
    if allow_legacy_utf8_secret {
        return Ok(secret.as_bytes().to_vec());
    }
    let encoded = secret.strip_prefix("whsec_").unwrap_or(secret);
    let decoded = STANDARD.decode(encoded).map_err(|_| {
        WebhookError::VerificationUnavailable(
            "Polar webhook secret is not valid base64; refusal to fall back to raw UTF-8"
                .to_owned(),
        )
    })?;
    if decoded.is_empty() {
        return Err(WebhookError::VerificationUnavailable(
            "Polar webhook secret decoded to an empty signing key".to_owned(),
        ));
    }
    Ok(decoded)
}

fn single_header<'a>(headers: &'a HeaderMap, name: &str) -> Result<&'a str, WebhookError> {
    let mut values = headers.get_all(name).iter();
    let Some(value) = values.next() else {
        return Err(WebhookError::InvalidSignature);
    };
    if values.next().is_some() {
        return Err(WebhookError::InvalidSignature);
    }
    let text = value.to_str().map_err(|_| WebhookError::InvalidSignature)?;
    if text.trim().is_empty() {
        return Err(WebhookError::InvalidSignature);
    }
    Ok(text)
}

fn parse_timestamp_header(raw: &str) -> Result<i64, WebhookError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || !trimmed.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(WebhookError::InvalidSignature);
    }
    trimmed
        .parse::<i64>()
        .map_err(|_| WebhookError::InvalidSignature)
}

fn parse_signature_header(header: &str) -> Result<Vec<String>, WebhookError> {
    let mut candidates = Vec::new();
    for token in header.split_whitespace() {
        let Some((version, signature)) = token.split_once(',') else {
            return Err(WebhookError::InvalidSignature);
        };
        if version.is_empty()
            || signature.is_empty()
            || signature.contains(',')
            || version.chars().any(char::is_whitespace)
            || signature.chars().any(char::is_whitespace)
        {
            return Err(WebhookError::InvalidSignature);
        }
        if version == "v1" {
            candidates.push(signature.to_owned());
        }
    }
    if candidates.is_empty() {
        return Err(WebhookError::InvalidSignature);
    }
    Ok(candidates)
}

fn optional_string_field(
    data: &serde_json::Map<String, Value>,
    key: &str,
) -> Result<Option<String>, WebhookError> {
    match data.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) => Ok(Some(text.clone())),
        Some(_) => Err(WebhookError::MalformedPayload(format!(
            "`data.{key}` must be a string"
        ))),
    }
}

fn required_entity_id(data: &serde_json::Map<String, Value>) -> Result<String, WebhookError> {
    match data.get("id") {
        Some(Value::String(text)) if !text.trim().is_empty() => Ok(text.clone()),
        Some(Value::String(_)) => Err(WebhookError::MalformedPayload(
            "`data.id` must not be empty".to_owned(),
        )),
        Some(_) => Err(WebhookError::MalformedPayload(
            "`data.id` must be a string".to_owned(),
        )),
        None => Err(WebhookError::MalformedPayload(
            "missing required field `data.id`".to_owned(),
        )),
    }
}

fn extract_event_occurred_at(
    root: &serde_json::Map<String, Value>,
    data: &serde_json::Map<String, Value>,
) -> Result<Option<IsoDateTime>, WebhookError> {
    for (label, value) in [
        ("timestamp", root.get("timestamp")),
        ("data.modified_at", data.get("modified_at")),
        ("data.created_at", data.get("created_at")),
    ] {
        match value {
            None | Some(Value::Null) => continue,
            Some(Value::String(text)) => {
                let trimmed = text.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let parsed = IsoDateTime::parse_rfc3339(trimmed).map_err(|error| {
                    WebhookError::MalformedPayload(format!(
                        "`{label}` is not a valid RFC 3339 timestamp: {error}"
                    ))
                })?;
                return Ok(Some(parsed));
            }
            Some(_) => {
                return Err(WebhookError::MalformedPayload(format!(
                    "`{label}` must be an RFC 3339 timestamp string"
                )));
            }
        }
    }
    Ok(None)
}
