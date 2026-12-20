//! Brazilian payer metadata: typed customer input, tax-id normalization, and
//! PII redaction.

use std::fmt;

use kit_core::billing::{BillingError, PayerMetadata};
use serde::{Deserialize, Serialize};

/// The customer payload AbacatePay expects (camelCase JSON, `None` fields omitted).
///
/// Every field is personal data, so `Debug` redacts all of them.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AbacateCustomerInput {
    /// Billing e-mail.
    pub email: String,
    /// Payer display name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Normalized CPF (11 digits) or CNPJ (14 digits).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tax_id: Option<String>,
    /// Phone number.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cellphone: Option<String>,
    /// Postal code (CEP).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zip_code: Option<String>,
}

impl AbacateCustomerInput {
    /// Build a customer payload from canonical [`PayerMetadata`].
    ///
    /// `zipCode` is read from `extra["zipCode"]`, falling back to
    /// `extra["zip_code"]`.
    ///
    /// # Errors
    ///
    /// Returns [`BillingError::InvalidRequest`] when the payer e-mail is empty
    /// or when a present `tax_id` is not a valid CPF/CNPJ. Error messages never
    /// echo PII values.
    pub fn from_payer_metadata(payer: &PayerMetadata) -> Result<Self, BillingError> {
        let email = payer.email.trim();
        if email.is_empty() {
            return Err(BillingError::InvalidRequest(
                "payer email is required".to_owned(),
            ));
        }
        let name = payer
            .name
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned);
        let tax_id = payer
            .tax_id
            .as_deref()
            .map(normalize_and_validate_tax_id)
            .transpose()?;
        let cellphone = payer
            .phone
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned);
        let zip_code = payer
            .extra
            .get("zipCode")
            .or_else(|| payer.extra.get("zip_code"))
            .map(|value| value.trim())
            .filter(|value| !value.is_empty())
            .map(str::to_owned);
        Ok(Self {
            email: email.to_owned(),
            name,
            tax_id,
            cellphone,
            zip_code,
        })
    }
}

impl fmt::Debug for AbacateCustomerInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AbacateCustomerInput")
            .field("email", &redacted_string(&self.email))
            .field("name", &redacted_option(&self.name))
            .field("tax_id", &redacted_option(&self.tax_id))
            .field("cellphone", &redacted_option(&self.cellphone))
            .field("zip_code", &redacted_option(&self.zip_code))
            .finish()
    }
}

fn redacted_string(value: &str) -> &'static str {
    if value.is_empty() { "" } else { "[redacted]" }
}

fn redacted_option(value: &Option<String>) -> Option<&'static str> {
    value.as_ref().map(|_| "[redacted]")
}

/// Normalize and validate a Brazilian CPF (11 digits) or CNPJ (14 digits).
///
/// Punctuation (`.`, `-`, `/`) and whitespace are stripped. Check digits are
/// not verified because the AbacatePay sandbox accepts synthetic test tax ids
/// such as `000.000.000-00`.
///
/// # Errors
///
/// Returns [`BillingError::InvalidRequest`] when the normalized value is not
/// exactly 11 or 14 ASCII digits. The error never echoes the raw value.
pub fn normalize_and_validate_tax_id(raw: &str) -> Result<String, BillingError> {
    let normalized: String = raw
        .chars()
        .filter(|ch| !matches!(ch, '.' | '-' | '/') && !ch.is_whitespace())
        .collect();
    if matches!(normalized.len(), 11 | 14) && normalized.bytes().all(|byte| byte.is_ascii_digit()) {
        Ok(normalized)
    } else {
        Err(BillingError::InvalidRequest(
            "tax_id must be an 11-digit CPF or a 14-digit CNPJ".to_owned(),
        ))
    }
}
