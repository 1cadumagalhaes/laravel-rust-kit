//! Optional, LGPD consent-gated telemetry and analytics configuration.
//!
//! Everything defaults to OFF. Until the visitor grants explicit consent AND
//! at least one subsystem is validly configured, [`TelemetryConfig::to_public_dto`]
//! returns `enabled: false` with all DSNs, script URLs, and site IDs omitted.

use serde::Serialize;

/// Default consent policy version stamped on public telemetry configuration.
pub const DEFAULT_CONSENT_POLICY_VERSION: &str = "2026-12";

/// Parse the `Cookie` header for explicit `kit_consent` opt-in (`granted`, `true`, or `1`).
#[must_use]
pub fn has_telemetry_consent_cookie(cookie_header: Option<&str>) -> bool {
    let Some(header) = cookie_header else {
        return false;
    };
    header.split(';').any(|pair| {
        let Some((name, value)) = pair.split_once('=') else {
            return false;
        };
        name.trim() == "kit_consent"
            && matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "granted" | "true" | "1"
            )
    })
}

/// Supported optional web analytics providers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AnalyticsProvider {
    /// No analytics script is loaded (default).
    #[default]
    None,
    /// Google Analytics 4 (`gtag.js`).
    Ga4,
    /// Plausible Analytics.
    Plausible,
    /// PostHog.
    Posthog,
    /// Umami Analytics.
    Umami,
    /// Custom first-party or third-party adapter registered on the frontend.
    Custom,
}

/// Deduplicated, sorted HTTPS origins extracted for CSP directives.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct TelemetryCspSources {
    /// Origins allowed in `script-src`.
    pub script_origins: Vec<String>,
    /// Origins allowed in `connect-src`.
    pub connect_origins: Vec<String>,
}

/// Server-side parsed telemetry settings.
#[derive(Debug, Clone, PartialEq)]
pub struct TelemetryConfig {
    /// Policy version sent to the consent UI.
    pub consent_policy_version: String,
    /// Validated `https://` Sentry DSN, if configured.
    pub sentry_dsn: Option<String>,
    /// Deployment environment reported to Sentry.
    pub sentry_environment: Option<String>,
    /// Sentry trace sampling rate clamped to `0.0..=1.0`.
    pub sentry_traces_sample_rate: f64,
    /// Configured analytics provider (defaults to [`AnalyticsProvider::None`]).
    pub analytics_provider: AnalyticsProvider,
    /// Validated `https://` analytics script URL, if configured.
    pub analytics_script_url: Option<String>,
    /// Analytics site/project identifier, if configured.
    pub analytics_site_id: Option<String>,
    /// Validated `https://<host>[:<port>]` analytics API host origin, if configured.
    pub analytics_api_host: Option<String>,
}

/// Public, consent-gated telemetry configuration safe to share via Inertia or JSON.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TelemetryPublicDto {
    /// Whether telemetry may initialize for the current visitor.
    pub enabled: bool,
    /// Whether at least one telemetry subsystem is validly configured on the server.
    pub configured: bool,
    /// Active consent policy version.
    pub consent_policy_version: String,
    /// Sentry DSN (only when enabled and validly configured).
    pub sentry_dsn: Option<String>,
    /// Sentry environment (only when enabled and Sentry is configured).
    pub sentry_environment: Option<String>,
    /// Sentry trace sample rate (`0.0` when disabled or unconfigured).
    pub sentry_traces_sample_rate: f64,
    /// Analytics provider (`none` when disabled or unconfigured).
    pub analytics_provider: AnalyticsProvider,
    /// Analytics script URL (only when enabled and analytics is configured).
    pub analytics_script_url: Option<String>,
    /// Analytics site ID (only when enabled and analytics is configured).
    pub analytics_site_id: Option<String>,
    /// Analytics API host origin (only when enabled and analytics is configured).
    pub analytics_api_host: Option<String>,
}

const DEFAULT_PLAUSIBLE_SCRIPT_URL: &str = "https://plausible.io/js/script.js";
const POSTHOG_US_API_HOST: &str = "https://us.i.posthog.com";
const POSTHOG_EU_API_HOST: &str = "https://eu.i.posthog.com";
const POSTHOG_US_ASSETS_HOST: &str = "https://us-assets.i.posthog.com";
const POSTHOG_EU_ASSETS_HOST: &str = "https://eu-assets.i.posthog.com";
const GA4_CONNECT_ORIGINS: &[&str] = &[
    "https://www.google-analytics.com",
    "https://region1.google-analytics.com",
    "https://analytics.google.com",
];

impl Default for TelemetryConfig {
    fn default() -> Self {
        Self {
            consent_policy_version: DEFAULT_CONSENT_POLICY_VERSION.to_owned(),
            sentry_dsn: None,
            sentry_environment: Some("production".to_owned()),
            sentry_traces_sample_rate: 0.0,
            analytics_provider: AnalyticsProvider::None,
            analytics_script_url: None,
            analytics_site_id: None,
            analytics_api_host: None,
        }
    }
}

impl TelemetryConfig {
    /// Read telemetry settings from process environment variables.
    #[must_use]
    pub fn from_env() -> Self {
        Self::from_lookup(|key| std::env::var(key).ok())
    }

    /// Parse telemetry settings from an arbitrary lookup closure.
    #[must_use]
    pub fn from_lookup<F>(lookup: F) -> Self
    where
        F: Fn(&str) -> Option<String>,
    {
        let consent_policy_version = lookup("CONSENT_POLICY_VERSION")
            .as_deref()
            .and_then(clean_non_empty)
            .unwrap_or_else(|| DEFAULT_CONSENT_POLICY_VERSION.to_owned());

        let sentry_dsn = lookup("SENTRY_DSN")
            .as_deref()
            .and_then(validate_sentry_dsn);

        let sentry_environment = lookup("SENTRY_ENVIRONMENT")
            .as_deref()
            .and_then(clean_non_empty)
            .or_else(|| lookup("APP_ENV").as_deref().and_then(clean_non_empty))
            .or_else(|| Some("production".to_owned()));

        let sentry_traces_sample_rate =
            parse_sample_rate(lookup("SENTRY_TRACES_SAMPLE_RATE").as_deref());

        let analytics_provider = parse_analytics_provider(lookup("ANALYTICS_PROVIDER").as_deref());

        let analytics_script_url = lookup("ANALYTICS_SCRIPT_URL")
            .as_deref()
            .and_then(validate_https_url);

        let analytics_site_id = lookup("ANALYTICS_SITE_ID")
            .as_deref()
            .and_then(clean_non_empty)
            .filter(|id| id.chars().count() <= 256);

        let analytics_api_host = lookup("ANALYTICS_API_HOST")
            .as_deref()
            .and_then(validate_https_origin);

        Self {
            consent_policy_version,
            sentry_dsn,
            sentry_environment,
            sentry_traces_sample_rate,
            analytics_provider,
            analytics_script_url,
            analytics_site_id,
            analytics_api_host,
        }
    }

    /// Returns `true` when at least one telemetry subsystem is validly configured.
    #[must_use]
    pub fn is_configured(&self) -> bool {
        self.sentry_dsn.is_some() || self.analytics_configured()
    }

    /// Build the public DTO gated on explicit LGPD consent and valid config.
    #[must_use]
    pub fn to_public_dto(&self, consent_granted: bool) -> TelemetryPublicDto {
        let configured = self.is_configured();
        if !consent_granted || !configured {
            return TelemetryPublicDto {
                enabled: false,
                configured,
                consent_policy_version: self.consent_policy_version.clone(),
                sentry_dsn: None,
                sentry_environment: None,
                sentry_traces_sample_rate: 0.0,
                analytics_provider: AnalyticsProvider::None,
                analytics_script_url: None,
                analytics_site_id: None,
                analytics_api_host: None,
            };
        }

        let sentry_active = self.sentry_dsn.is_some();
        let analytics_active = self.analytics_configured();

        TelemetryPublicDto {
            enabled: true,
            configured: true,
            consent_policy_version: self.consent_policy_version.clone(),
            sentry_dsn: if sentry_active {
                self.sentry_dsn.clone()
            } else {
                None
            },
            sentry_environment: if sentry_active {
                self.sentry_environment.clone()
            } else {
                None
            },
            sentry_traces_sample_rate: if sentry_active {
                self.sentry_traces_sample_rate
            } else {
                0.0
            },
            analytics_provider: if analytics_active {
                self.analytics_provider
            } else {
                AnalyticsProvider::None
            },
            analytics_script_url: if analytics_active {
                self.resolved_analytics_script_url()
            } else {
                None
            },
            analytics_site_id: if analytics_active {
                self.analytics_site_id.clone()
            } else {
                None
            },
            analytics_api_host: if analytics_active {
                self.resolved_analytics_api_host()
            } else {
                None
            },
        }
    }

    /// Compute deduplicated, sorted HTTPS origins required by CSP for configured telemetry.
    #[must_use]
    pub fn csp_sources(&self) -> TelemetryCspSources {
        use std::collections::BTreeSet;

        let mut script_set = BTreeSet::new();
        let mut connect_set = BTreeSet::new();

        if let Some(dsn) = self.sentry_dsn.as_deref() {
            insert_origin(&mut connect_set, extract_sentry_dsn_origin(dsn));
        }

        if self.analytics_configured() {
            let script_origin = self
                .resolved_analytics_script_url()
                .as_deref()
                .and_then(extract_https_origin);
            let api_origin = self
                .resolved_analytics_api_host()
                .as_deref()
                .and_then(validate_https_origin);

            insert_origin(&mut script_set, script_origin.clone());

            match self.analytics_provider {
                AnalyticsProvider::Ga4 => {
                    for origin in GA4_CONNECT_ORIGINS {
                        insert_origin(&mut connect_set, Some((*origin).to_owned()));
                    }
                    insert_origin(&mut connect_set, api_origin);
                }
                AnalyticsProvider::Posthog
                | AnalyticsProvider::Plausible
                | AnalyticsProvider::Umami
                | AnalyticsProvider::Custom => {
                    insert_origin(&mut connect_set, api_origin);
                    insert_origin(&mut connect_set, script_origin);
                }
                AnalyticsProvider::None => {}
            }
        }

        TelemetryCspSources {
            script_origins: script_set.into_iter().collect(),
            connect_origins: connect_set.into_iter().collect(),
        }
    }

    fn analytics_configured(&self) -> bool {
        match self.analytics_provider {
            AnalyticsProvider::None => false,
            AnalyticsProvider::Ga4 => self
                .analytics_site_id
                .as_deref()
                .is_some_and(is_valid_ga4_measurement_id),
            AnalyticsProvider::Posthog => {
                self.analytics_script_url.is_some() || self.analytics_site_id.is_some()
            }
            AnalyticsProvider::Plausible => self.analytics_site_id.is_some(),
            AnalyticsProvider::Umami => {
                self.analytics_site_id.is_some() && self.analytics_script_url.is_some()
            }
            AnalyticsProvider::Custom => true,
        }
    }

    fn resolved_analytics_script_url(&self) -> Option<String> {
        if let Some(url) = self
            .analytics_script_url
            .as_deref()
            .and_then(validate_https_url)
        {
            return Some(url);
        }

        match self.analytics_provider {
            AnalyticsProvider::Ga4 => self
                .analytics_site_id
                .as_deref()
                .filter(|id| is_valid_ga4_measurement_id(id))
                .map(|id| format!("https://www.googletagmanager.com/gtag/js?id={id}")),
            AnalyticsProvider::Posthog => {
                if self.analytics_site_id.is_none() {
                    return None;
                }
                match self
                    .analytics_api_host
                    .as_deref()
                    .and_then(validate_https_origin)
                    .as_deref()
                {
                    Some(POSTHOG_EU_API_HOST) => {
                        Some(format!("{POSTHOG_EU_ASSETS_HOST}/static/array.js"))
                    }
                    None | Some(POSTHOG_US_API_HOST) => {
                        Some(format!("{POSTHOG_US_ASSETS_HOST}/static/array.js"))
                    }
                    Some(custom_origin) => Some(format!("{custom_origin}/static/array.js")),
                }
            }
            AnalyticsProvider::Plausible => Some(DEFAULT_PLAUSIBLE_SCRIPT_URL.to_owned()),
            AnalyticsProvider::Umami | AnalyticsProvider::Custom | AnalyticsProvider::None => None,
        }
    }

    fn resolved_analytics_api_host(&self) -> Option<String> {
        if let Some(host) = self
            .analytics_api_host
            .as_deref()
            .and_then(validate_https_origin)
        {
            return Some(host);
        }

        if self.analytics_provider == AnalyticsProvider::Posthog {
            let script_origin = self
                .resolved_analytics_script_url()
                .as_deref()
                .and_then(extract_https_origin)?;
            return match script_origin.as_str() {
                POSTHOG_US_ASSETS_HOST => Some(POSTHOG_US_API_HOST.to_owned()),
                POSTHOG_EU_ASSETS_HOST => Some(POSTHOG_EU_API_HOST.to_owned()),
                _ => Some(script_origin),
            };
        }

        None
    }
}

fn clean_non_empty(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
        return None;
    }
    Some(trimmed.to_owned())
}

fn parse_sample_rate(raw: Option<&str>) -> f64 {
    let Some(raw) = raw else {
        return 0.0;
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return 0.0;
    }
    match trimmed.parse::<f64>() {
        Ok(value) if value.is_finite() => value.clamp(0.0, 1.0),
        _ => 0.0,
    }
}

fn parse_analytics_provider(raw: Option<&str>) -> AnalyticsProvider {
    let Some(raw) = raw else {
        return AnalyticsProvider::None;
    };
    match raw.trim().to_ascii_lowercase().as_str() {
        "ga4" | "google_analytics" => AnalyticsProvider::Ga4,
        "plausible" => AnalyticsProvider::Plausible,
        "posthog" => AnalyticsProvider::Posthog,
        "umami" => AnalyticsProvider::Umami,
        "custom" => AnalyticsProvider::Custom,
        _ => AnalyticsProvider::None,
    }
}

fn is_valid_ga4_measurement_id(id: &str) -> bool {
    let Some(suffix) = id.strip_prefix("G-") else {
        return false;
    };
    (4..=32).contains(&suffix.len()) && suffix.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn insert_origin(set: &mut std::collections::BTreeSet<String>, origin: Option<String>) {
    if let Some(valid) = origin.as_deref().and_then(validate_https_origin) {
        set.insert(valid);
    }
}

fn extract_sentry_dsn_origin(raw: &str) -> Option<String> {
    let valid = validate_sentry_dsn(raw)?;
    let rest = strip_https_prefix(&valid)?;
    let (_userinfo, host_and_path) = rest.split_once('@')?;
    let (authority, _path) = host_and_path.split_once('/')?;
    if !is_valid_authority(authority) {
        return None;
    }
    Some(format!("https://{}", authority.to_ascii_lowercase()))
}

fn validate_https_origin(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    let rest = strip_https_prefix(trimmed)?;
    let authority = rest.strip_suffix('/').unwrap_or(rest);
    if !is_valid_authority(authority) {
        return None;
    }
    Some(format!("https://{}", authority.to_ascii_lowercase()))
}

fn extract_https_origin(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    let rest = strip_https_prefix(trimmed)?;
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if !is_valid_authority(authority) {
        return None;
    }
    Some(format!("https://{}", authority.to_ascii_lowercase()))
}

fn validate_sentry_dsn(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    let rest = strip_https_prefix(trimmed)?;
    let (userinfo, host_and_path) = rest.split_once('@')?;
    if userinfo.is_empty() || userinfo.contains(['/', '?', '#']) {
        return None;
    }
    let (authority, path) = host_and_path.split_once('/')?;
    if !is_valid_authority(authority) || path.is_empty() {
        return None;
    }
    let project_id = path.split('/').next_back()?;
    if project_id.is_empty() || project_id.contains(['?', '#']) {
        return None;
    }
    Some(trimmed.to_owned())
}

fn validate_https_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    let rest = strip_https_prefix(trimmed)?;
    let authority_end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let authority = &rest[..authority_end];
    if authority.contains('@') || !is_valid_authority(authority) {
        return None;
    }
    Some(trimmed.to_owned())
}

fn strip_https_prefix(input: &str) -> Option<&str> {
    let prefix = input.get(..8)?;
    if !prefix.eq_ignore_ascii_case("https://") {
        return None;
    }
    input.get(8..)
}

fn is_valid_authority(authority: &str) -> bool {
    if authority.is_empty() || authority.contains(['/', '?', '#', '@']) {
        return false;
    }
    let (host, port) = match authority.split_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (authority, None),
    };
    if let Some(p) = port
        && (p.is_empty() || !p.bytes().all(|b| b.is_ascii_digit()))
    {
        return false;
    }
    if host.is_empty() || host.starts_with('.') || host.ends_with('.') || host.contains("..") {
        return false;
    }
    host.bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    fn lookup_from(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> + 'static {
        let map: BTreeMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        move |key| map.get(key).cloned()
    }

    #[test]
    fn defaults_to_off_with_default_policy_version() {
        let config = TelemetryConfig::from_lookup(lookup_from(&[]));
        assert!(!config.is_configured());
        assert_eq!(
            config.consent_policy_version,
            DEFAULT_CONSENT_POLICY_VERSION
        );
        assert_eq!(config.analytics_provider, AnalyticsProvider::None);
        assert_eq!(config.analytics_api_host, None);
        assert_eq!(config.sentry_dsn, None);
        assert_eq!(config.sentry_traces_sample_rate, 0.0);

        let dto = config.to_public_dto(true);
        assert!(!dto.enabled);
        assert!(!dto.configured);
        assert_eq!(dto.sentry_dsn, None);
        assert_eq!(dto.sentry_environment, None);
        assert_eq!(dto.analytics_provider, AnalyticsProvider::None);
        assert_eq!(dto.analytics_script_url, None);
        assert_eq!(dto.analytics_site_id, None);
        assert_eq!(dto.analytics_api_host, None);
        assert_eq!(config.csp_sources(), TelemetryCspSources::default());
    }

    #[test]
    fn consent_false_withholds_all_configured_telemetry() {
        let config = TelemetryConfig::from_lookup(lookup_from(&[
            ("SENTRY_DSN", "https://abc123@o1.ingest.sentry.io/42"),
            ("SENTRY_ENVIRONMENT", "staging"),
            ("SENTRY_TRACES_SAMPLE_RATE", "0.5"),
            ("ANALYTICS_PROVIDER", "plausible"),
            (
                "ANALYTICS_SCRIPT_URL",
                "https://plausible.example/js/script.js",
            ),
            ("ANALYTICS_SITE_ID", "example.com"),
            ("ANALYTICS_API_HOST", "https://events.example"),
            ("CONSENT_POLICY_VERSION", "2027-01"),
        ]));
        assert!(config.is_configured());

        let denied = config.to_public_dto(false);
        assert!(!denied.enabled);
        assert!(denied.configured);
        assert_eq!(denied.consent_policy_version, "2027-01");
        assert_eq!(denied.sentry_dsn, None);
        assert_eq!(denied.sentry_environment, None);
        assert_eq!(denied.sentry_traces_sample_rate, 0.0);
        assert_eq!(denied.analytics_provider, AnalyticsProvider::None);
        assert_eq!(denied.analytics_script_url, None);
        assert_eq!(denied.analytics_site_id, None);
        assert_eq!(denied.analytics_api_host, None);

        let granted = config.to_public_dto(true);
        assert!(granted.enabled);
        assert!(granted.configured);
        assert_eq!(
            granted.sentry_dsn.as_deref(),
            Some("https://abc123@o1.ingest.sentry.io/42")
        );
        assert_eq!(granted.sentry_environment.as_deref(), Some("staging"));
        assert!((granted.sentry_traces_sample_rate - 0.5).abs() < f64::EPSILON);
        assert_eq!(granted.analytics_provider, AnalyticsProvider::Plausible);
        assert_eq!(
            granted.analytics_script_url.as_deref(),
            Some("https://plausible.example/js/script.js")
        );
        assert_eq!(granted.analytics_site_id.as_deref(), Some("example.com"));
        assert_eq!(
            granted.analytics_api_host.as_deref(),
            Some("https://events.example")
        );
    }

    #[test]
    fn sample_rate_clamps_and_rejects_non_finite_values() {
        for (raw, expected) in [
            ("NaN", 0.0),
            ("inf", 0.0),
            ("-inf", 0.0),
            ("-1", 0.0),
            ("-0.1", 0.0),
            ("2", 1.0),
            ("1.5", 1.0),
            ("0.25", 0.25),
            ("not-a-number", 0.0),
            ("", 0.0),
        ] {
            let config =
                TelemetryConfig::from_lookup(lookup_from(&[("SENTRY_TRACES_SAMPLE_RATE", raw)]));
            assert!(
                (config.sentry_traces_sample_rate - expected).abs() < f64::EPSILON,
                "raw={raw} got={} expected={expected}",
                config.sentry_traces_sample_rate
            );
        }
    }

    #[test]
    fn rejects_invalid_sentry_dsns_and_script_urls() {
        for bad_dsn in [
            "http://abc@sentry.example/1",
            "javascript:alert(1)",
            "data:text/plain,hi",
            "https://missing-user.sentry.example/1",
            "https://abc@sentry.example",
            "https://abc@sentry.example/",
            "https://abc@sentry.example/1\nX: y",
            "https://abc@/1",
            "https://@sentry.example/1",
        ] {
            assert_eq!(
                validate_sentry_dsn(bad_dsn),
                None,
                "DSN should be rejected: {bad_dsn:?}"
            );
        }

        for bad_url in [
            "http://analytics.example/script.js",
            "javascript:alert(1)",
            "data:text/javascript,alert(1)",
            "//analytics.example/script.js",
            "https://user@analytics.example/script.js",
            "https:///script.js",
            "https://analytics.example/script.js\r\nfoo",
            "https://bad..host/script.js",
            "https://analytics.example:abc/script.js",
        ] {
            assert_eq!(
                validate_https_url(bad_url),
                None,
                "script URL should be rejected: {bad_url:?}"
            );
        }
    }

    #[test]
    fn analytics_provider_requires_valid_script_and_site_id_rules() {
        let unknown = TelemetryConfig::from_lookup(lookup_from(&[
            ("ANALYTICS_PROVIDER", "unknown_vendor"),
            ("ANALYTICS_SCRIPT_URL", "https://cdn.example/a.js"),
            ("ANALYTICS_SITE_ID", "site-1"),
        ]));
        assert_eq!(unknown.analytics_provider, AnalyticsProvider::None);
        assert!(!unknown.is_configured());

        let plausible_missing_site = TelemetryConfig::from_lookup(lookup_from(&[
            ("ANALYTICS_PROVIDER", "PLAUSIBLE"),
            ("ANALYTICS_SCRIPT_URL", "https://cdn.example/a.js"),
        ]));
        assert_eq!(
            plausible_missing_site.analytics_provider,
            AnalyticsProvider::Plausible
        );
        assert!(!plausible_missing_site.is_configured());

        let umami_missing_site = TelemetryConfig::from_lookup(lookup_from(&[
            ("ANALYTICS_PROVIDER", "Umami"),
            ("ANALYTICS_SCRIPT_URL", "https://cdn.example/umami.js"),
        ]));
        assert!(!umami_missing_site.is_configured());

        let posthog_no_site = TelemetryConfig::from_lookup(lookup_from(&[
            ("ANALYTICS_PROVIDER", "posthog"),
            (
                "ANALYTICS_SCRIPT_URL",
                "https://us.i.posthog.example/static/array.js",
            ),
        ]));
        assert!(posthog_no_site.is_configured());
        let dto = posthog_no_site.to_public_dto(true);
        assert!(dto.enabled);
        assert!(dto.configured);
        assert_eq!(dto.analytics_provider, AnalyticsProvider::Posthog);
        assert_eq!(dto.sentry_dsn, None);
        assert_eq!(dto.sentry_environment, None);
        assert_eq!(dto.analytics_site_id, None);
        assert_eq!(
            dto.analytics_api_host.as_deref(),
            Some("https://us.i.posthog.example")
        );
    }

    #[test]
    fn ga4_validates_id_defaults_script_url_and_builds_csp() {
        let valid = TelemetryConfig::from_lookup(lookup_from(&[
            ("ANALYTICS_PROVIDER", "google_analytics"),
            ("ANALYTICS_SITE_ID", "G-ABC1234567"),
        ]));
        assert!(valid.is_configured());
        let dto = valid.to_public_dto(true);
        assert_eq!(dto.analytics_provider, AnalyticsProvider::Ga4);
        assert_eq!(
            dto.analytics_script_url.as_deref(),
            Some("https://www.googletagmanager.com/gtag/js?id=G-ABC1234567")
        );
        assert_eq!(dto.analytics_site_id.as_deref(), Some("G-ABC1234567"));
        assert_eq!(
            valid.csp_sources(),
            TelemetryCspSources {
                script_origins: vec!["https://www.googletagmanager.com".to_owned()],
                connect_origins: vec![
                    "https://analytics.google.com".to_owned(),
                    "https://region1.google-analytics.com".to_owned(),
                    "https://www.google-analytics.com".to_owned(),
                ],
            }
        );

        let custom_url = TelemetryConfig::from_lookup(lookup_from(&[
            ("ANALYTICS_PROVIDER", "ga4"),
            ("ANALYTICS_SITE_ID", "G-1234"),
            ("ANALYTICS_SCRIPT_URL", "https://metrics.example/gtag/js"),
            ("ANALYTICS_API_HOST", "https://collect.example/"),
        ]));
        let custom_dto = custom_url.to_public_dto(true);
        assert_eq!(
            custom_dto.analytics_script_url.as_deref(),
            Some("https://metrics.example/gtag/js")
        );
        assert_eq!(
            custom_dto.analytics_api_host.as_deref(),
            Some("https://collect.example")
        );
        assert_eq!(
            custom_url.csp_sources(),
            TelemetryCspSources {
                script_origins: vec!["https://metrics.example".to_owned()],
                connect_origins: vec![
                    "https://analytics.google.com".to_owned(),
                    "https://collect.example".to_owned(),
                    "https://region1.google-analytics.com".to_owned(),
                    "https://www.google-analytics.com".to_owned(),
                ],
            }
        );

        for bad_id in [
            "UA-12345",
            "G-123",
            "g-12345",
            "G-12_34",
            "G-123456789012345678901234567890123",
        ] {
            let invalid = TelemetryConfig::from_lookup(lookup_from(&[
                ("ANALYTICS_PROVIDER", "ga4"),
                ("ANALYTICS_SITE_ID", bad_id),
            ]));
            assert!(
                !invalid.is_configured(),
                "GA4 id should be rejected: {bad_id}"
            );
            assert_eq!(invalid.csp_sources(), TelemetryCspSources::default());
        }
    }

    #[test]
    fn posthog_derives_us_eu_and_custom_hosts_and_csp() {
        let us = TelemetryConfig::from_lookup(lookup_from(&[
            ("ANALYTICS_PROVIDER", "posthog"),
            ("ANALYTICS_SITE_ID", "phc_us_key"),
        ]));
        assert!(us.is_configured());
        let us_dto = us.to_public_dto(true);
        assert_eq!(
            us_dto.analytics_script_url.as_deref(),
            Some("https://us-assets.i.posthog.com/static/array.js")
        );
        assert_eq!(
            us_dto.analytics_api_host.as_deref(),
            Some("https://us.i.posthog.com")
        );
        assert_eq!(
            us.csp_sources(),
            TelemetryCspSources {
                script_origins: vec!["https://us-assets.i.posthog.com".to_owned()],
                connect_origins: vec![
                    "https://us-assets.i.posthog.com".to_owned(),
                    "https://us.i.posthog.com".to_owned(),
                ],
            }
        );

        let eu = TelemetryConfig::from_lookup(lookup_from(&[
            ("ANALYTICS_PROVIDER", "posthog"),
            ("ANALYTICS_SITE_ID", "phc_eu_key"),
            ("ANALYTICS_API_HOST", "https://eu.i.posthog.com"),
        ]));
        let eu_dto = eu.to_public_dto(true);
        assert_eq!(
            eu_dto.analytics_script_url.as_deref(),
            Some("https://eu-assets.i.posthog.com/static/array.js")
        );
        assert_eq!(
            eu_dto.analytics_api_host.as_deref(),
            Some("https://eu.i.posthog.com")
        );
        assert_eq!(
            eu.csp_sources(),
            TelemetryCspSources {
                script_origins: vec!["https://eu-assets.i.posthog.com".to_owned()],
                connect_origins: vec![
                    "https://eu-assets.i.posthog.com".to_owned(),
                    "https://eu.i.posthog.com".to_owned(),
                ],
            }
        );

        let custom = TelemetryConfig::from_lookup(lookup_from(&[
            ("ANALYTICS_PROVIDER", "posthog"),
            ("ANALYTICS_SITE_ID", "phc_self_hosted"),
            ("ANALYTICS_API_HOST", "https://PH.Example.Test:8443/"),
        ]));
        let custom_dto = custom.to_public_dto(true);
        assert_eq!(
            custom_dto.analytics_script_url.as_deref(),
            Some("https://ph.example.test:8443/static/array.js")
        );
        assert_eq!(
            custom_dto.analytics_api_host.as_deref(),
            Some("https://ph.example.test:8443")
        );
        assert_eq!(
            custom.csp_sources(),
            TelemetryCspSources {
                script_origins: vec!["https://ph.example.test:8443".to_owned()],
                connect_origins: vec!["https://ph.example.test:8443".to_owned()],
            }
        );
    }

    #[test]
    fn plausible_default_umami_custom_and_api_host_validation() {
        let plausible = TelemetryConfig::from_lookup(lookup_from(&[
            ("ANALYTICS_PROVIDER", "plausible"),
            ("ANALYTICS_SITE_ID", "example.com"),
        ]));
        assert!(plausible.is_configured());
        let p_dto = plausible.to_public_dto(true);
        assert_eq!(
            p_dto.analytics_script_url.as_deref(),
            Some("https://plausible.io/js/script.js")
        );
        assert_eq!(
            plausible.csp_sources(),
            TelemetryCspSources {
                script_origins: vec!["https://plausible.io".to_owned()],
                connect_origins: vec!["https://plausible.io".to_owned()],
            }
        );

        let umami = TelemetryConfig::from_lookup(lookup_from(&[
            ("ANALYTICS_PROVIDER", "umami"),
            ("ANALYTICS_SITE_ID", "site-uuid"),
            ("ANALYTICS_SCRIPT_URL", "https://umami.example/script.js"),
        ]));
        assert!(umami.is_configured());
        assert_eq!(
            umami.csp_sources(),
            TelemetryCspSources {
                script_origins: vec!["https://umami.example".to_owned()],
                connect_origins: vec!["https://umami.example".to_owned()],
            }
        );

        let custom = TelemetryConfig::from_lookup(lookup_from(&[("ANALYTICS_PROVIDER", "custom")]));
        assert!(custom.is_configured());
        assert!(!custom.to_public_dto(false).enabled);
        assert!(custom.to_public_dto(false).configured);
        let c_dto = custom.to_public_dto(true);
        assert!(c_dto.enabled);
        assert_eq!(c_dto.analytics_provider, AnalyticsProvider::Custom);
        assert_eq!(c_dto.analytics_script_url, None);
        assert_eq!(c_dto.analytics_site_id, None);
        assert_eq!(c_dto.analytics_api_host, None);
        assert_eq!(custom.csp_sources(), TelemetryCspSources::default());

        for bad_origin in [
            "http://api.example",
            "https://user:pass@api.example",
            "https://api.example/v1",
            "https://api.example?a=1",
            "https://api.example#frag",
            "https://*.example.com",
            "https://api.example//",
            "https://api.example\nfoo",
        ] {
            assert_eq!(
                validate_https_origin(bad_origin),
                None,
                "origin should be rejected: {bad_origin:?}"
            );
        }
        assert_eq!(
            validate_https_origin("https://API.Example:443/"),
            Some("https://api.example:443".to_owned())
        );
    }

    #[test]
    fn sentry_csp_strips_userinfo_and_keeps_script_src_empty() {
        let config = TelemetryConfig::from_lookup(lookup_from(&[(
            "SENTRY_DSN",
            "https://secretkey@o123.ingest.sentry.io/456789",
        )]));
        let csp = config.csp_sources();
        assert!(csp.script_origins.is_empty());
        assert_eq!(
            csp.connect_origins,
            vec!["https://o123.ingest.sentry.io".to_owned()]
        );
        assert!(!csp.connect_origins[0].contains("secretkey"));
    }

    #[test]
    fn sentry_environment_falls_back_to_app_env_then_production() {
        let from_app_env = TelemetryConfig::from_lookup(lookup_from(&[
            ("SENTRY_DSN", "https://pub@sentry.example/1"),
            ("APP_ENV", "preview"),
        ]));
        assert_eq!(
            from_app_env
                .to_public_dto(true)
                .sentry_environment
                .as_deref(),
            Some("preview")
        );

        let fallback = TelemetryConfig::from_lookup(lookup_from(&[(
            "SENTRY_DSN",
            "https://pub@sentry.example/1",
        )]));
        assert_eq!(
            fallback.to_public_dto(true).sentry_environment.as_deref(),
            Some("production")
        );
    }

    #[test]
    fn consent_cookie_fails_closed_and_accepts_explicit_opt_in() {
        assert!(!has_telemetry_consent_cookie(None));
        assert!(!has_telemetry_consent_cookie(Some(
            "session=abc; theme=dark"
        )));
        assert!(!has_telemetry_consent_cookie(Some("kit_consent=denied")));
        assert!(has_telemetry_consent_cookie(Some("kit_consent=granted")));
        assert!(has_telemetry_consent_cookie(Some(
            "a=1; kit_consent=true; b=2"
        )));
        assert!(has_telemetry_consent_cookie(Some("kit_consent=1")));
        assert!(has_telemetry_consent_cookie(Some("kit_consent=GRANTED")));
    }
}
