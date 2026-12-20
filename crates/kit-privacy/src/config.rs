//! Module configuration, permissions, and audit action names for `kit-privacy`.

use laravel::config::Env;
use serde::{Deserialize, Serialize};

use crate::error::PrivacyServiceError;

/// Canonical module identifier.
pub const MODULE_ID: &str = "privacy";
/// Permission required to view privacy settings, exports, deletions, and consents.
pub const PERM_PRIVACY_READ: &str = "privacy.read";
/// Permission required to request and download a data export.
pub const PERM_PRIVACY_EXPORT: &str = "privacy.export";
/// Permission required to request deletion or anonymization.
pub const PERM_PRIVACY_DELETE: &str = "privacy.delete";
/// Permission required to grant and withdraw consent.
pub const PERM_PRIVACY_CONSENT: &str = "privacy.consent";
/// Every permission the module contributes.
pub const PRIVACY_PERMISSIONS: [&str; 4] = [
    PERM_PRIVACY_READ,
    PERM_PRIVACY_EXPORT,
    PERM_PRIVACY_DELETE,
    PERM_PRIVACY_CONSENT,
];

/// Audit action emitted after an export is stored.
pub const AUDIT_EXPORT_COMPLETED: &str = "privacy.export.completed";
/// Audit action emitted when an export hook fails.
pub const AUDIT_EXPORT_FAILED: &str = "privacy.export.failed";
/// Audit action emitted when a fresh download URL is minted.
pub const AUDIT_EXPORT_DOWNLOAD_URL_ISSUED: &str = "privacy.export.download_url_issued";
/// Audit action emitted after a deletion or anonymization finishes.
pub const AUDIT_DELETION_COMPLETED: &str = "privacy.deletion.completed";
/// Audit action emitted when deletion is refused for a sole owner.
pub const AUDIT_DELETION_BLOCKED_SOLE_OWNER: &str = "privacy.deletion.blocked_sole_owner";
/// Audit action emitted when a deletion hook fails.
pub const AUDIT_DELETION_FAILED: &str = "privacy.deletion.failed";
/// Audit action emitted when consent is granted.
pub const AUDIT_CONSENT_GRANTED: &str = "privacy.consent.granted";
/// Audit action emitted when consent is withdrawn.
pub const AUDIT_CONSENT_WITHDRAWN: &str = "privacy.consent.withdrawn";

/// Default lifetime of a signed export download URL (15 minutes).
pub const DEFAULT_EXPORT_URL_TTL_SECS: u64 = 900;
/// Default retention of an export object (7 days).
pub const DEFAULT_EXPORT_RETENTION_SECS: u64 = 7 * 86_400;
/// Default route prefix for privacy pages and actions.
pub const DEFAULT_ROUTE_PREFIX: &str = "/settings/privacy";
/// Longest accepted export URL lifetime (7 days, the storage ceiling).
pub const MAX_EXPORT_URL_TTL_SECS: u64 = 604_800;

/// Configuration section for the privacy module.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivacyConfig {
    /// Lifetime of the signed export download URL, in seconds.
    pub export_url_ttl_secs: u64,
    /// How long a stored export stays downloadable, in seconds.
    pub export_retention_secs: u64,
    /// Route prefix for privacy Inertia routes.
    pub route_prefix: String,
    /// Whether a user may request their own deletion.
    pub allow_self_deletion: bool,
}

impl Default for PrivacyConfig {
    fn default() -> Self {
        Self {
            export_url_ttl_secs: DEFAULT_EXPORT_URL_TTL_SECS,
            export_retention_secs: DEFAULT_EXPORT_RETENTION_SECS,
            route_prefix: DEFAULT_ROUTE_PREFIX.to_owned(),
            allow_self_deletion: true,
        }
    }
}

impl PrivacyConfig {
    /// Read the module configuration from the environment, failing closed.
    ///
    /// - `PRIVACY_EXPORT_URL_TTL_SECS` must be within `1..=604_800`.
    /// - `PRIVACY_EXPORT_RETENTION_SECS` must be at least the URL lifetime.
    /// - `PRIVACY_ALLOW_SELF_DELETION` accepts only `true` or `false`.
    /// - `PRIVACY_ROUTE_PREFIX` must start with `/`.
    ///
    /// # Errors
    ///
    /// Returns [`PrivacyServiceError::Config`] when a variable is malformed or
    /// the combination is self-contradictory.
    pub fn from_env(env: &Env) -> Result<Self, PrivacyServiceError> {
        let mut config = Self::default();

        if let Some(raw) = non_empty_env(env, "PRIVACY_EXPORT_URL_TTL_SECS") {
            let ttl = raw.parse::<u64>().map_err(|_| {
                PrivacyServiceError::Config(format!(
                    "`PRIVACY_EXPORT_URL_TTL_SECS` is not a positive integer: {raw}"
                ))
            })?;
            if ttl == 0 || ttl > MAX_EXPORT_URL_TTL_SECS {
                return Err(PrivacyServiceError::Config(format!(
                    "`PRIVACY_EXPORT_URL_TTL_SECS` must be between 1 and {MAX_EXPORT_URL_TTL_SECS}, got {ttl}"
                )));
            }
            config.export_url_ttl_secs = ttl;
        }

        if let Some(raw) = non_empty_env(env, "PRIVACY_EXPORT_RETENTION_SECS") {
            let retention = raw.parse::<u64>().map_err(|_| {
                PrivacyServiceError::Config(format!(
                    "`PRIVACY_EXPORT_RETENTION_SECS` is not a positive integer: {raw}"
                ))
            })?;
            if retention < config.export_url_ttl_secs {
                return Err(PrivacyServiceError::Config(format!(
                    "`PRIVACY_EXPORT_RETENTION_SECS` ({retention}) must be at least `PRIVACY_EXPORT_URL_TTL_SECS` ({})",
                    config.export_url_ttl_secs
                )));
            }
            config.export_retention_secs = retention;
        }

        if let Some(raw) = non_empty_env(env, "PRIVACY_ALLOW_SELF_DELETION") {
            config.allow_self_deletion = match raw.to_ascii_lowercase().as_str() {
                "true" => true,
                "false" => false,
                _ => {
                    return Err(PrivacyServiceError::Config(format!(
                        "`PRIVACY_ALLOW_SELF_DELETION` must be `true` or `false`, got `{raw}`"
                    )));
                }
            };
        }

        if let Some(raw) = non_empty_env(env, "PRIVACY_ROUTE_PREFIX") {
            if !raw.starts_with('/') {
                return Err(PrivacyServiceError::Config(format!(
                    "`PRIVACY_ROUTE_PREFIX` must start with `/`, got `{raw}`"
                )));
            }
            if raw.len() > 1 && raw.ends_with('/') {
                return Err(PrivacyServiceError::Config(format!(
                    "`PRIVACY_ROUTE_PREFIX` must not end with `/`, got `{raw}`"
                )));
            }
            config.route_prefix = raw;
        }

        Ok(config)
    }
}

fn non_empty_env(env: &Env, key: &str) -> Option<String> {
    env.get::<String>(key)
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn env_from_pairs(pairs: &[(&str, &str)]) -> Env {
        Env::from_iter(pairs.iter().copied())
    }

    #[test]
    fn defaults_are_sane() {
        let config = PrivacyConfig::default();
        assert_eq!(config.export_url_ttl_secs, 900);
        assert_eq!(config.export_retention_secs, 604_800);
        assert_eq!(config.route_prefix, "/settings/privacy");
        assert!(config.allow_self_deletion);
    }

    #[test]
    fn from_env_reads_valid_values() {
        let env = env_from_pairs(&[
            ("PRIVACY_EXPORT_URL_TTL_SECS", "120"),
            ("PRIVACY_EXPORT_RETENTION_SECS", "3600"),
            ("PRIVACY_ALLOW_SELF_DELETION", "false"),
            ("PRIVACY_ROUTE_PREFIX", "/privacy"),
        ]);
        let config = PrivacyConfig::from_env(&env).expect("valid env");
        assert_eq!(config.export_url_ttl_secs, 120);
        assert_eq!(config.export_retention_secs, 3600);
        assert!(!config.allow_self_deletion);
        assert_eq!(config.route_prefix, "/privacy");
    }

    #[test]
    fn from_env_fails_closed() {
        for (key, value) in [
            ("PRIVACY_EXPORT_URL_TTL_SECS", "0"),
            ("PRIVACY_EXPORT_URL_TTL_SECS", "604801"),
            ("PRIVACY_EXPORT_URL_TTL_SECS", "abc"),
            ("PRIVACY_EXPORT_RETENTION_SECS", "10"),
            ("PRIVACY_EXPORT_RETENTION_SECS", "-1"),
            ("PRIVACY_ALLOW_SELF_DELETION", "yes"),
            ("PRIVACY_ALLOW_SELF_DELETION", "1"),
            ("PRIVACY_ROUTE_PREFIX", "privacy"),
            ("PRIVACY_ROUTE_PREFIX", "/privacy/"),
        ] {
            let env = env_from_pairs(&[(key, value)]);
            let error = PrivacyConfig::from_env(&env).expect_err(key);
            assert!(
                matches!(error, PrivacyServiceError::Config(_)),
                "{key}={value} produced {error:?}"
            );
        }
    }

    #[test]
    fn retention_cannot_be_shorter_than_the_url_lifetime() {
        let env = env_from_pairs(&[
            ("PRIVACY_EXPORT_URL_TTL_SECS", "600"),
            ("PRIVACY_EXPORT_RETENTION_SECS", "599"),
        ]);
        assert!(PrivacyConfig::from_env(&env).is_err());
        let env = env_from_pairs(&[
            ("PRIVACY_EXPORT_URL_TTL_SECS", "600"),
            ("PRIVACY_EXPORT_RETENTION_SECS", "600"),
        ]);
        assert_eq!(
            PrivacyConfig::from_env(&env)
                .expect("equal is allowed")
                .export_retention_secs,
            600
        );
    }
}
