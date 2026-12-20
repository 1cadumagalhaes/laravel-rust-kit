//! Deterministic Stripe form encoding and path-segment escaping.
//!
//! Stripe accepts `application/x-www-form-urlencoded` bodies with bracketed
//! nested keys such as `line_items[0][price]` and `metadata[account_id]`.
//! [`flatten_form_pairs`] renders a nested structure into those pairs without
//! going through floating point, and [`encode_form_body`] percent-encodes the
//! result as UTF-8 bytes.

use std::collections::BTreeMap;

use kit_core::billing::BillingError;
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};

/// The unreserved characters allowed verbatim in a URL path segment.
const PATH_SEGMENT_ENCODE_SET: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

/// A structured form value used by [`flatten_form_pairs`].
///
/// Maps are ordered (`BTreeMap`) so flattening is deterministic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FormValue {
    /// A scalar value rendered as text.
    Scalar(String),
    /// A nested object rendered as `prefix[key]`.
    Object(BTreeMap<String, FormValue>),
    /// A list rendered as `prefix[index]`.
    Array(Vec<FormValue>),
}

impl FormValue {
    /// Build a scalar from any displayable text.
    #[must_use]
    pub fn scalar(value: impl Into<String>) -> Self {
        Self::Scalar(value.into())
    }

    /// Build a nested object from key/value entries.
    #[must_use]
    pub fn object(entries: impl IntoIterator<Item = (impl Into<String>, Self)>) -> Self {
        Self::Object(
            entries
                .into_iter()
                .map(|(key, value)| (key.into(), value))
                .collect(),
        )
    }

    /// Build a nested list from values.
    #[must_use]
    pub fn array(values: impl IntoIterator<Item = Self>) -> Self {
        Self::Array(values.into_iter().collect())
    }
}

impl From<&str> for FormValue {
    fn from(value: &str) -> Self {
        Self::Scalar(value.to_owned())
    }
}

impl From<String> for FormValue {
    fn from(value: String) -> Self {
        Self::Scalar(value)
    }
}

impl From<bool> for FormValue {
    fn from(value: bool) -> Self {
        Self::Scalar(value.to_string())
    }
}

impl From<i64> for FormValue {
    fn from(value: i64) -> Self {
        Self::Scalar(value.to_string())
    }
}

impl From<u32> for FormValue {
    fn from(value: u32) -> Self {
        Self::Scalar(value.to_string())
    }
}

impl TryFrom<serde_json::Value> for FormValue {
    type Error = BillingError;

    fn try_from(value: serde_json::Value) -> Result<Self, Self::Error> {
        match value {
            serde_json::Value::Null => Err(BillingError::InvalidRequest(
                "null is not a valid form value; omit optional fields instead".to_owned(),
            )),
            serde_json::Value::Bool(value) => Ok(Self::Scalar(value.to_string())),
            serde_json::Value::Number(number) => number
                .as_i64()
                .map(|value| Self::Scalar(value.to_string()))
                .ok_or_else(|| {
                    BillingError::InvalidRequest(
                        "form values accept integer numbers only, never floating point".to_owned(),
                    )
                }),
            serde_json::Value::String(value) => Ok(Self::Scalar(value)),
            serde_json::Value::Array(values) => values
                .into_iter()
                .map(Self::try_from)
                .collect::<Result<Vec<_>, _>>()
                .map(Self::Array),
            serde_json::Value::Object(map) => map
                .into_iter()
                .map(|(key, value)| Ok((key, Self::try_from(value)?)))
                .collect::<Result<BTreeMap<_, _>, BillingError>>()
                .map(Self::Object),
        }
    }
}

/// Flatten structured form fields into deterministic `key[path]=value` pairs.
///
/// Root fields keep their input order; nested object keys follow their
/// `BTreeMap` order and list entries follow their index order. Empty objects
/// and lists emit no pairs.
#[must_use]
pub fn flatten_form_pairs(fields: &[(String, FormValue)]) -> Vec<(String, String)> {
    let mut pairs = Vec::new();
    for (key, value) in fields {
        flatten_into(key, value, &mut pairs);
    }
    pairs
}

/// Flatten a JSON object into deterministic form pairs.
///
/// Floating-point and `null` values are rejected so money can never enter a
/// form body through binary floating point.
///
/// # Errors
///
/// Returns [`BillingError::InvalidRequest`] when the root is not a JSON object
/// or when a value is `null` or a non-integer number.
pub fn flatten_json_object(
    object: &serde_json::Map<String, serde_json::Value>,
) -> Result<Vec<(String, String)>, BillingError> {
    let mut entries = object
        .iter()
        .map(|(key, value)| Ok((key.clone(), FormValue::try_from(value.clone())?)))
        .collect::<Result<Vec<_>, BillingError>>()?;
    entries.sort_by(|left, right| left.0.cmp(&right.0));
    Ok(flatten_form_pairs(&entries))
}

fn flatten_into(prefix: &str, value: &FormValue, pairs: &mut Vec<(String, String)>) {
    match value {
        FormValue::Scalar(text) => pairs.push((prefix.to_owned(), text.clone())),
        FormValue::Object(map) => {
            for (key, nested) in map {
                let path = format!("{prefix}[{key}]");
                flatten_into(&path, nested, pairs);
            }
        }
        FormValue::Array(items) => {
            for (index, nested) in items.iter().enumerate() {
                let path = format!("{prefix}[{index}]");
                flatten_into(&path, nested, pairs);
            }
        }
    }
}

/// Encode flattened pairs as an `application/x-www-form-urlencoded` body.
///
/// Keys and values are UTF-8 percent-encoded (`space` becomes `+`), so `&`,
/// `=`, `%`, and non-ASCII bytes can never break out of their pair.
#[must_use]
pub fn encode_form_body(pairs: &[(String, String)]) -> Vec<u8> {
    let mut body = String::new();
    for (index, (key, value)) in pairs.iter().enumerate() {
        if index > 0 {
            body.push('&');
        }
        push_form_component(&mut body, key);
        body.push('=');
        push_form_component(&mut body, value);
    }
    body.into_bytes()
}

fn push_form_component(out: &mut String, value: &str) {
    const HEX: &[u8; 16] = b"0123456789ABCDEF";
    for &byte in value.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => {
                out.push(char::from(byte));
            }
            b' ' => out.push('+'),
            _ => {
                out.push('%');
                out.push(char::from(HEX[usize::from(byte >> 4)]));
                out.push(char::from(HEX[usize::from(byte & 0x0F)]));
            }
        }
    }
}

/// Percent-encode one URL path segment using the RFC 3986 unreserved set.
///
/// `/`, `?`, `#`, `%`, and spaces are escaped, so an identifier can never
/// inject extra path segments or query parameters.
#[must_use]
pub fn encode_path_segment(id: &str) -> String {
    utf8_percent_encode(id, PATH_SEGMENT_ENCODE_SET).to_string()
}

/// Reject provider identifiers that are empty or relative path segments.
///
/// # Errors
///
/// Returns [`BillingError::InvalidRequest`] when `id` is empty or blank, or is
/// exactly `.` or `..`.
pub fn validate_path_segment(id: &str) -> Result<(), BillingError> {
    if id.trim().is_empty() || id == "." || id == ".." {
        return Err(BillingError::InvalidRequest(
            "provider identifier must not be empty, `.`, or `..`".to_owned(),
        ));
    }
    Ok(())
}

/// Validate and percent-encode one URL path segment.
///
/// # Errors
///
/// Returns [`BillingError::InvalidRequest`] when `id` is empty or blank, or is
/// exactly `.` or `..`.
pub fn encode_path_segment_checked(id: &str) -> Result<String, BillingError> {
    validate_path_segment(id)?;
    Ok(encode_path_segment(id))
}
