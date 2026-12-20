//! Fail-closed Stripe webhook signature verification and event extraction.
//!
//! Verification runs in a fixed order and refuses to operate with a missing
//! secret: secret check, header parse (rejecting duplicate `t=`), HMAC-SHA256
//! over `{t}.{raw_body}` compared in constant time against every `v1=`
//! candidate, positive bounded timestamp tolerance, JSON payload parse,
//! environment (`livemode`) assertion, and canonical event extraction.

use hmac::{Hmac, KeyInit, Mac};
use http::HeaderMap;
use kit_core::billing::{BillingEnvironment, BillingProviderId, BillingWebhookEvent, WebhookError};
use kit_core::i18n::IsoDateTime;
use serde::Deserialize;
use sha2::Sha256;
use subtle::{Choice, ConstantTimeEq};

type HmacSha256 = Hmac<Sha256>;

const SIGNATURE_HEADER: &str = "stripe-signature";

/// Verify a Stripe webhook at a caller-supplied clock instant.
///
/// This is the deterministic core behind
/// [`BillingProvider::verify_webhook`](kit_core::billing::BillingProvider::verify_webhook).
///
/// # Errors
///
/// Fail-closed [`WebhookError`] values in verification order:
/// - [`WebhookError::MissingSecret`] when `secret` is empty or whitespace;
/// - [`WebhookError::InvalidSignature`] when the `Stripe-Signature` header is
///   missing, duplicated, non-UTF-8, malformed, has a duplicate or non-integer
///   `t=`, has no `v1=` candidates, or no candidate matches the HMAC;
/// - [`WebhookError::ExpiredTimestamp`] when `tolerance_secs <= 0` or the
///   timestamp is outside the tolerance window;
/// - [`WebhookError::MalformedPayload`] when the JSON payload is invalid or
///   missing required fields;
/// - [`WebhookError::EnvironmentMismatch`] when `livemode` does not match
///   `expected_env`.
pub fn verify_stripe_webhook_at(
    headers: &HeaderMap,
    raw_body: &[u8],
    secret: &str,
    expected_env: BillingEnvironment,
    tolerance_secs: i64,
    now_unix: i64,
) -> Result<BillingWebhookEvent, WebhookError> {
    // 1. Never fail open on a missing secret.
    if secret.trim().is_empty() {
        return Err(WebhookError::MissingSecret);
    }

    // 2. Parse the signature header strictly.
    let header = single_signature_header(headers)?;
    let (timestamp, candidates) = parse_signature_header(header)?;

    // 3. HMAC-SHA256 over `{t}.{raw_body}`, checked against every v1 candidate
    //    without short-circuiting.
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes())
        .map_err(|_| WebhookError::InvalidSignature)?;
    mac.update(format!("{timestamp}.").as_bytes());
    mac.update(raw_body);
    let expected = mac.finalize().into_bytes();

    let mut matched = Choice::from(0u8);
    for candidate in &candidates {
        if let Ok(decoded) = hex::decode(candidate)
            && decoded.len() == expected.len()
        {
            matched |= expected.as_slice().ct_eq(decoded.as_slice());
        }
    }
    if !bool::from(matched) {
        return Err(WebhookError::InvalidSignature);
    }

    // 4. Non-positive tolerance fails closed instead of disabling the check.
    if tolerance_secs <= 0 {
        return Err(WebhookError::ExpiredTimestamp);
    }
    let tolerance = u64::try_from(tolerance_secs).map_err(|_| WebhookError::ExpiredTimestamp)?;
    if now_unix.abs_diff(timestamp) > tolerance {
        return Err(WebhookError::ExpiredTimestamp);
    }

    // 5. Parse the Stripe event envelope.
    let event: StripeEventPayload = serde_json::from_slice(raw_body)
        .map_err(|error| WebhookError::MalformedPayload(format!("invalid event JSON: {error}")))?;
    if event.id.trim().is_empty() {
        return Err(WebhookError::MalformedPayload(
            "event id must not be empty".to_owned(),
        ));
    }
    if event.event_type.trim().is_empty() {
        return Err(WebhookError::MalformedPayload(
            "event type must not be empty".to_owned(),
        ));
    }

    // 6. The payload's livemode must match this adapter's environment.
    let payload_is_live = event.livemode;
    let expected_is_live = expected_env == BillingEnvironment::Live;
    if payload_is_live != expected_is_live {
        return Err(WebhookError::EnvironmentMismatch);
    }

    // 7. Extract canonical entity fields and build the deduplicated event.
    let entity_external_id = event
        .data
        .object
        .get("id")
        .and_then(serde_json::Value::as_str)
        .filter(|value| !value.trim().is_empty())
        .map(str::to_owned)
        .ok_or_else(|| {
            WebhookError::MalformedPayload("data.object.id must be a non-empty string".to_owned())
        })?;
    let entity_status = match event.data.object.get("status") {
        None | Some(serde_json::Value::Null) => None,
        Some(serde_json::Value::String(status)) => Some(status.clone()),
        Some(_) => {
            return Err(WebhookError::MalformedPayload(
                "data.object.status must be a string".to_owned(),
            ));
        }
    };
    let occurred_at = jiff::Timestamp::from_second(event.created).map_err(|error| {
        WebhookError::MalformedPayload(format!("event created timestamp is invalid: {error}"))
    })?;

    Ok(BillingWebhookEvent::new(
        BillingProviderId::Stripe,
        expected_env,
        Some(event.id),
        event.event_type,
        Some(entity_external_id),
        entity_status,
        Some(IsoDateTime::from_timestamp(occurred_at)),
        raw_body,
    ))
}

#[derive(Debug, Deserialize)]
struct StripeEventPayload {
    id: String,
    #[serde(rename = "type")]
    event_type: String,
    created: i64,
    livemode: bool,
    data: StripeEventData,
}

#[derive(Debug, Deserialize)]
struct StripeEventData {
    object: serde_json::Map<String, serde_json::Value>,
}

fn single_signature_header(headers: &HeaderMap) -> Result<&str, WebhookError> {
    let mut values = headers.get_all(SIGNATURE_HEADER).iter();
    let Some(value) = values.next() else {
        return Err(WebhookError::InvalidSignature);
    };
    if values.next().is_some() {
        return Err(WebhookError::InvalidSignature);
    }
    value.to_str().map_err(|_| WebhookError::InvalidSignature)
}

fn parse_signature_header(header: &str) -> Result<(i64, Vec<String>), WebhookError> {
    let mut timestamp: Option<i64> = None;
    let mut signatures: Vec<String> = Vec::new();

    for raw_part in header.split(',') {
        let part = raw_part.trim();
        if part.is_empty() {
            return Err(WebhookError::InvalidSignature);
        }
        let Some((key, value)) = part.split_once('=') else {
            return Err(WebhookError::InvalidSignature);
        };
        let key = key.trim();
        let value = value.trim();
        if key.is_empty() || value.is_empty() {
            return Err(WebhookError::InvalidSignature);
        }
        match key {
            "t" => {
                if timestamp.is_some() {
                    return Err(WebhookError::InvalidSignature);
                }
                if !value.bytes().all(|byte| byte.is_ascii_digit()) {
                    return Err(WebhookError::InvalidSignature);
                }
                let parsed = value
                    .parse::<i64>()
                    .map_err(|_| WebhookError::InvalidSignature)?;
                timestamp = Some(parsed);
            }
            "v1" => signatures.push(value.to_owned()),
            _ => return Err(WebhookError::InvalidSignature),
        }
    }

    let Some(timestamp) = timestamp else {
        return Err(WebhookError::InvalidSignature);
    };
    if signatures.is_empty() {
        return Err(WebhookError::InvalidSignature);
    }
    Ok((timestamp, signatures))
}
