//! Dual-layer AbacatePay v2 webhook verification.
//!
//! AbacatePay signs webhooks in two layers:
//!
//! 1. `X-Webhook-Secret`: a per-account secret that proves the delivery comes
//!    from AbacatePay for this account. It is the only origin check, so there
//!    is deliberately no query-parameter fallback.
//! 2. `X-Webhook-Signature`: a base64 HMAC-SHA256 over the raw request body
//!    keyed by AbacatePay's global public key, proving body integrity.
//!
//! Both layers are required and verified before any parsing happens.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use hmac::{Hmac, KeyInit, Mac};
use http::HeaderMap;
use kit_core::billing::{BillingEnvironment, BillingProviderId, BillingWebhookEvent, WebhookError};
use kit_core::i18n::IsoDateTime;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

/// The per-account origin secret header.
pub const WEBHOOK_SECRET_HEADER: &str = "x-webhook-secret";
/// The global HMAC-SHA256 signature header.
pub const WEBHOOK_SIGNATURE_HEADER: &str = "x-webhook-signature";

const DATA_CONTAINERS: [&str; 5] = [
    "billing",
    "checkout",
    "subscription",
    "pixQrCode",
    "transparent",
];

const TIMESTAMP_KEYS: [&str; 3] = ["paidAt", "createdAt", "updatedAt"];

type HmacSha256 = Hmac<Sha256>;

#[derive(Debug, Deserialize)]
struct AbacateWebhookPayload {
    #[serde(default)]
    id: Option<String>,
    event: String,
    #[serde(rename = "devMode")]
    dev_mode: bool,
    data: serde_json::Value,
    #[serde(flatten)]
    root: serde_json::Map<String, serde_json::Value>,
}

/// Verify an AbacatePay v2 webhook and return its canonical event.
///
/// Verification is fail-closed and runs in this order:
///
/// 1. configured `webhook_secret` and `webhook_public_key` must be non-empty;
/// 2. `X-Webhook-Secret` must match `webhook_secret` in constant time;
/// 3. `X-Webhook-Signature` must be a valid base64 HMAC-SHA256 of `raw_body`
///    under `webhook_public_key`, compared in constant time;
/// 4. the body must decode as an AbacatePay v2 envelope with `event`,
///    `devMode`, and object `data`;
/// 5. `devMode` must equal `expected_environment == Sandbox`;
/// 6. canonical entity id/status and timestamp are extracted from the payload.
///
/// # Errors
///
/// - [`WebhookError::MissingSecret`] when either configured secret is missing
///   or whitespace-only.
/// - [`WebhookError::InvalidSignature`] when either header is missing,
///   non-UTF8, malformed, or does not match.
/// - [`WebhookError::MalformedPayload`] when the verified body is not valid v2
///   webhook JSON.
/// - [`WebhookError::EnvironmentMismatch`] when `devMode` does not match the
///   configured environment.
pub fn verify_webhook(
    headers: &HeaderMap,
    raw_body: &[u8],
    webhook_secret: &str,
    webhook_public_key: &str,
    expected_environment: BillingEnvironment,
) -> Result<BillingWebhookEvent, WebhookError> {
    if webhook_secret.trim().is_empty() || webhook_public_key.trim().is_empty() {
        return Err(WebhookError::MissingSecret);
    }

    // Layer 1: origin proof. Never accept a query-parameter fallback.
    let provided_secret = header_str(headers, WEBHOOK_SECRET_HEADER)?;
    if !secrets_match(webhook_secret, provided_secret) {
        return Err(WebhookError::InvalidSignature);
    }

    // Layer 2: body integrity over the exact raw bytes.
    let provided_signature = header_str(headers, WEBHOOK_SIGNATURE_HEADER)?;
    if !signature_matches(webhook_public_key, raw_body, provided_signature) {
        return Err(WebhookError::InvalidSignature);
    }

    let payload: AbacateWebhookPayload = serde_json::from_slice(raw_body)
        .map_err(|error| WebhookError::MalformedPayload(error.to_string()))?;
    let event_type = payload.event.trim();
    if event_type.is_empty() {
        return Err(WebhookError::MalformedPayload(
            "webhook `event` must not be empty".to_owned(),
        ));
    }
    let data = payload.data.as_object().ok_or_else(|| {
        WebhookError::MalformedPayload("webhook `data` must be a JSON object".to_owned())
    })?;

    let expected_dev_mode = expected_environment == BillingEnvironment::Sandbox;
    if payload.dev_mode != expected_dev_mode {
        return Err(WebhookError::EnvironmentMismatch);
    }

    let provider_event_id = payload
        .id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned);

    let (entity_external_id, entity_status, entity_container) = extract_entity(data);
    let event_occurred_at = extract_timestamp(entity_container, data, &payload.root);

    Ok(BillingWebhookEvent::new(
        BillingProviderId::AbacatePay,
        expected_environment,
        provider_event_id,
        event_type,
        entity_external_id,
        entity_status,
        event_occurred_at,
        raw_body,
    ))
}

fn header_str<'a>(headers: &'a HeaderMap, name: &str) -> Result<&'a str, WebhookError> {
    let mut values = headers.get_all(name).iter();
    let value = values.next().ok_or(WebhookError::InvalidSignature)?;
    if values.next().is_some() {
        return Err(WebhookError::InvalidSignature);
    }
    value.to_str().map_err(|_| WebhookError::InvalidSignature)
}

fn secrets_match(expected: &str, provided: &str) -> bool {
    let expected_digest = Sha256::digest(expected.as_bytes());
    let provided_digest = Sha256::digest(provided.as_bytes());
    let expected_ref: &[u8] = expected_digest.as_ref();
    let provided_ref: &[u8] = provided_digest.as_ref();
    bool::from(expected_ref.ct_eq(provided_ref))
}

fn signature_matches(public_key: &str, raw_body: &[u8], signature_header: &str) -> bool {
    let trimmed = signature_header.trim();
    let Ok(provided) = STANDARD.decode(trimmed) else {
        return false;
    };
    let Ok(mut mac) = HmacSha256::new_from_slice(public_key.as_bytes()) else {
        return false;
    };
    mac.update(raw_body);
    let expected = mac.finalize().into_bytes();
    let expected_ref: &[u8] = expected.as_ref();
    provided.len() == expected_ref.len() && bool::from(provided.as_slice().ct_eq(expected_ref))
}

fn non_empty_str(value: Option<&serde_json::Value>) -> Option<&str> {
    value
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

fn extract_entity(
    data: &serde_json::Map<String, serde_json::Value>,
) -> (
    Option<String>,
    Option<String>,
    Option<&serde_json::Map<String, serde_json::Value>>,
) {
    let mut entity_id = None;
    let mut entity_container = None;
    for key in DATA_CONTAINERS {
        if let Some(container) = data.get(key).and_then(serde_json::Value::as_object)
            && let Some(id) = non_empty_str(container.get("id"))
        {
            entity_id = Some(id.to_owned());
            entity_container = Some(container);
            break;
        }
    }
    if entity_id.is_none()
        && let Some(id) = non_empty_str(data.get("id"))
    {
        entity_id = Some(id.to_owned());
    }
    let entity_status = entity_container
        .and_then(|container| non_empty_str(container.get("status")))
        .or_else(|| non_empty_str(data.get("status")))
        .map(str::to_owned);
    (entity_id, entity_status, entity_container)
}

fn extract_timestamp(
    entity_container: Option<&serde_json::Map<String, serde_json::Value>>,
    data: &serde_json::Map<String, serde_json::Value>,
    root: &serde_json::Map<String, serde_json::Value>,
) -> Option<IsoDateTime> {
    for key in TIMESTAMP_KEYS {
        for source in [entity_container, Some(data), Some(root)]
            .into_iter()
            .flatten()
        {
            if let Some(raw) = non_empty_str(source.get(key))
                && let Ok(parsed) = IsoDateTime::parse_rfc3339(raw)
            {
                return Some(parsed);
            }
        }
    }
    None
}
