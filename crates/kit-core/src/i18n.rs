//! Locale context and UTC ISO-8601 timestamp helpers.
//!
//! Timestamps cross the Rust/TypeScript boundary as RFC 3339 strings; `jiff`
//! supplies parsing and timezone validation while [`IsoDateTime`] keeps the
//! TypeScript contract a plain `string`.

use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

/// Errors produced by locale and timezone validation.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum I18nError {
    /// The primary locale is empty or whitespace only.
    #[error("the locale must not be empty")]
    EmptyLocale,
    /// The fallback locale is empty or whitespace only.
    #[error("the fallback locale must not be empty")]
    EmptyFallbackLocale,
    /// The timezone is not a valid IANA timezone identifier.
    #[error("`{0}` is not a valid IANA timezone")]
    InvalidTimezone(String),
}

/// The locale and timezone preferences for the current actor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocaleContext {
    /// Active BCP 47 locale identifier, such as `en` or `pt-BR`.
    pub locale: String,
    /// Fallback locale used when a translation is missing.
    pub fallback_locale: String,
    /// IANA timezone identifier, such as `UTC` or `America/Sao_Paulo`.
    pub timezone: String,
}

impl Default for LocaleContext {
    fn default() -> Self {
        Self {
            locale: "en".to_owned(),
            fallback_locale: "en".to_owned(),
            timezone: "UTC".to_owned(),
        }
    }
}

impl LocaleContext {
    /// Build a locale context.
    #[must_use]
    pub fn new(
        locale: impl Into<String>,
        fallback_locale: impl Into<String>,
        timezone: impl Into<String>,
    ) -> Self {
        Self {
            locale: locale.into(),
            fallback_locale: fallback_locale.into(),
            timezone: timezone.into(),
        }
    }

    /// Validate that both locales are non-empty and the timezone is a valid
    /// IANA timezone known to `jiff`.
    ///
    /// # Errors
    ///
    /// Returns [`I18nError::EmptyLocale`], [`I18nError::EmptyFallbackLocale`],
    /// or [`I18nError::InvalidTimezone`] when the corresponding field is
    /// invalid.
    pub fn validate(&self) -> Result<(), I18nError> {
        if self.locale.trim().is_empty() {
            return Err(I18nError::EmptyLocale);
        }
        if self.fallback_locale.trim().is_empty() {
            return Err(I18nError::EmptyFallbackLocale);
        }
        if jiff::tz::TimeZone::get(&self.timezone).is_err() {
            return Err(I18nError::InvalidTimezone(self.timezone.clone()));
        }
        Ok(())
    }
}

/// A UTC instant serialized as an RFC 3339 / ISO-8601 string.
///
/// The inner [`jiff::Timestamp`] carries nanosecond precision and serializes
/// through `jiff`'s `serde` feature as a UTC ISO-8601 string. TypeScript sees
/// a plain `string` (via a hand-written [`ts_rs::TS`] impl returning
/// `"string"`), so generated bindings never depend on a date wrapper and
/// downstream DTO fields need no `#[ts(inline)]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct IsoDateTime(jiff::Timestamp);

// Hand-written rather than derived: `#[derive(TS)]` cannot parse
// `#[serde(transparent)]`, and the `#[ts(type = "string")]` fallback costs a
// `ts-rs` parse warning.
impl TS for IsoDateTime {
    type WithoutGenerics = Self;
    type OptionInnerType = Self;

    fn name(_: &ts_rs::Config) -> String {
        String::from("string")
    }

    fn inline(cfg: &ts_rs::Config) -> String {
        <Self as TS>::name(cfg)
    }
}

impl IsoDateTime {
    /// The current instant.
    #[must_use]
    pub fn now() -> Self {
        Self(jiff::Timestamp::now())
    }

    /// Wrap a [`jiff::Timestamp`].
    #[must_use]
    pub fn from_timestamp(timestamp: jiff::Timestamp) -> Self {
        Self(timestamp)
    }

    /// The wrapped [`jiff::Timestamp`].
    #[must_use]
    pub fn as_timestamp(&self) -> jiff::Timestamp {
        self.0
    }

    /// Parse an RFC 3339 / ISO-8601 timestamp string.
    ///
    /// # Errors
    ///
    /// Returns a `jiff` parse error when the text is not a valid timestamp.
    pub fn parse_rfc3339(value: &str) -> Result<Self, jiff::Error> {
        value.parse::<jiff::Timestamp>().map(Self)
    }

    /// Format the instant as an RFC 3339 UTC string.
    #[must_use]
    pub fn to_rfc3339(&self) -> String {
        self.0.to_string()
    }
}

impl fmt::Display for IsoDateTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl FromStr for IsoDateTime {
    type Err = jiff::Error;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::parse_rfc3339(value)
    }
}

impl From<jiff::Timestamp> for IsoDateTime {
    fn from(timestamp: jiff::Timestamp) -> Self {
        Self(timestamp)
    }
}

impl From<IsoDateTime> for jiff::Timestamp {
    fn from(value: IsoDateTime) -> Self {
        value.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locale_context_default_is_valid() {
        let locale = LocaleContext::default();
        assert_eq!(locale.locale, "en");
        assert_eq!(locale.fallback_locale, "en");
        assert_eq!(locale.timezone, "UTC");
        assert!(locale.validate().is_ok());
    }

    #[test]
    fn locale_context_validates_fields() {
        assert_eq!(
            LocaleContext::new("  ", "en", "UTC").validate(),
            Err(I18nError::EmptyLocale)
        );
        assert_eq!(
            LocaleContext::new("en", "", "UTC").validate(),
            Err(I18nError::EmptyFallbackLocale)
        );
        assert_eq!(
            LocaleContext::new("en", "en", "Mars/Olympus").validate(),
            Err(I18nError::InvalidTimezone("Mars/Olympus".to_owned()))
        );

        for timezone in ["UTC", "America/Sao_Paulo", "Europe/Lisbon", "Asia/Tokyo"] {
            let locale = LocaleContext::new("pt-BR", "en", timezone);
            assert!(locale.validate().is_ok(), "{timezone} should be valid");
        }
    }

    #[test]
    fn iso_date_time_roundtrips_rfc3339_and_serde() {
        let timestamp: jiff::Timestamp = "2026-12-19T14:32:10.123456789Z".parse().unwrap();
        let value = IsoDateTime::from_timestamp(timestamp);

        assert_eq!(value.as_timestamp(), timestamp);
        assert_eq!(value.to_rfc3339(), "2026-12-19T14:32:10.123456789Z");
        assert_eq!(IsoDateTime::parse_rfc3339(&value.to_rfc3339()).unwrap(), value);
        assert_eq!(value.to_string(), value.to_rfc3339());

        let json = serde_json::to_string(&value).unwrap();
        assert_eq!(json, "\"2026-12-19T14:32:10.123456789Z\"");
        let decoded: IsoDateTime = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded, value);

        let parsed: IsoDateTime = "2026-12-19T14:32:10.123456789Z".parse().unwrap();
        assert_eq!(parsed, value);
        assert!(IsoDateTime::parse_rfc3339("not-a-timestamp").is_err());

        let now = IsoDateTime::now();
        let roundtrip = IsoDateTime::parse_rfc3339(&now.to_rfc3339()).unwrap();
        assert_eq!(roundtrip, now);
        let jiff_value: jiff::Timestamp = now.into();
        assert_eq!(IsoDateTime::from(jiff_value), now);
    }
}
