//! Deterministic SHA-256 bucketing, weighted variant selection, slug
//! validation, and subject canonicalization for `kit-flags`.

use kit_core::controls::ExperimentSubject;
use sha2::{Digest, Sha256};

use crate::dto::{ExperimentSubjectType, ExperimentVariant};
use crate::error::FlagsError;

/// Maximum slug length, including the leading character.
const MAX_SLUG_LEN: usize = 128;

/// Hash four length-prefixed UTF-8 segments and return the first 8 bytes as a
/// big-endian `u64`.
fn sha256_u64(domain: &str, salt: &str, key: &str, subject: &str) -> u64 {
    let mut hasher = Sha256::new();
    for segment in [domain, salt, key, subject] {
        let len = u64::try_from(segment.len()).unwrap_or(u64::MAX);
        hasher.update(len.to_be_bytes());
        hasher.update(segment.as_bytes());
    }
    let digest = hasher.finalize();
    let mut first_eight = [0_u8; 8];
    first_eight.copy_from_slice(&digest[..8]);
    u64::from_be_bytes(first_eight)
}

/// Map `(domain, salt, key, subject)` deterministically into `0..10_000`.
#[must_use]
pub fn sha256_bucket_10_000(domain: &str, salt: &str, key: &str, subject: &str) -> u32 {
    let value = sha256_u64(domain, salt, key, subject) % 10_000;
    u32::try_from(value).expect("value modulo 10_000 fits in u32")
}

/// Whether a bucket falls within `percentage` of the 0..10_000 space.
///
/// `0` is always false, `>= 100` is always true, and the predicate is
/// monotonically non-decreasing in `percentage`.
#[must_use]
pub fn is_in_rollout(bucket_10_000: u32, percentage: u8) -> bool {
    match percentage {
        0 => false,
        100..=u8::MAX => true,
        _ => bucket_10_000 < u32::from(percentage) * 100,
    }
}

/// Whether `value` matches `^[a-z][a-z0-9._-]{0,127}$`.
#[must_use]
pub fn is_valid_slug(value: &str) -> bool {
    if value.is_empty() || value.len() > MAX_SLUG_LEN {
        return false;
    }
    let mut bytes = value.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    if !first.is_ascii_lowercase() {
        return false;
    }
    bytes.all(|byte| {
        byte.is_ascii_lowercase()
            || byte.is_ascii_digit()
            || matches!(byte, b'.' | b'_' | b'-')
    })
}

/// Validate a slug, mapping failures to [`FlagsError::InvalidKey`].
///
/// # Errors
///
/// Returns [`FlagsError::InvalidKey`] when `value` is not a valid slug.
pub fn validate_slug(value: &str, label: &str) -> Result<(), FlagsError> {
    if is_valid_slug(value) {
        Ok(())
    } else {
        Err(FlagsError::InvalidKey(format!(
            "{label} `{value}` must match ^[a-z][a-z0-9._-]{{0,127}}$"
        )))
    }
}

/// Validate experiment variants: non-empty, unique slug keys, total weight > 0.
///
/// # Errors
///
/// Returns [`FlagsError::InvalidInput`] when the variant list is empty, has
/// invalid or duplicate keys, or sums to zero weight.
pub fn validate_variants(variants: &[ExperimentVariant]) -> Result<(), FlagsError> {
    if variants.is_empty() {
        return Err(FlagsError::InvalidInput(
            "experiment requires at least one variant".to_owned(),
        ));
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut total_weight: u64 = 0;
    for variant in variants {
        if !is_valid_slug(&variant.key) {
            return Err(FlagsError::InvalidInput(format!(
                "variant key `{}` must match ^[a-z][a-z0-9._-]{{0,127}}$",
                variant.key
            )));
        }
        if variant.label.trim().is_empty() {
            return Err(FlagsError::InvalidInput(format!(
                "variant label for `{}` must not be empty",
                variant.key
            )));
        }
        if !seen.insert(variant.key.as_str()) {
            return Err(FlagsError::InvalidInput(format!(
                "duplicate variant key `{}`",
                variant.key
            )));
        }
        total_weight = total_weight
            .checked_add(u64::from(variant.weight))
            .ok_or_else(|| FlagsError::InvalidInput("variant weight overflow".to_owned()))?;
    }
    if total_weight == 0 {
        return Err(FlagsError::InvalidInput(
            "experiment variants must have a positive total weight".to_owned(),
        ));
    }
    Ok(())
}

/// Canonicalize a subject into `(subject_type, subject_key, canonical_string)`.
///
/// # Errors
///
/// Returns [`FlagsError::InvalidInput`] when an anonymous subject key is empty,
/// whitespace-only, contains a NUL byte, or exceeds 256 bytes.
pub fn canonical_subject(
    subject: &ExperimentSubject,
) -> Result<(ExperimentSubjectType, String, String), FlagsError> {
    match subject {
        ExperimentSubject::Account(account_id) => {
            let key = account_id.to_string();
            Ok((
                ExperimentSubjectType::Account,
                key.clone(),
                format!("account:{key}"),
            ))
        }
        ExperimentSubject::User(user_id) => {
            let key = user_id.to_string();
            Ok((
                ExperimentSubjectType::User,
                key.clone(),
                format!("user:{key}"),
            ))
        }
        ExperimentSubject::Anonymous(raw) => {
            let key = raw.trim();
            if key.is_empty() {
                return Err(FlagsError::InvalidInput(
                    "anonymous subject key must not be blank".to_owned(),
                ));
            }
            if raw.contains('\0') {
                return Err(FlagsError::InvalidInput(
                    "anonymous subject key must not contain NUL".to_owned(),
                ));
            }
            if raw.len() > 256 {
                return Err(FlagsError::InvalidInput(
                    "anonymous subject key must be at most 256 bytes".to_owned(),
                ));
            }
            Ok((
                ExperimentSubjectType::Anonymous,
                key.to_owned(),
                format!("anonymous:{key}"),
            ))
        }
    }
}

/// Pick a weighted variant for a canonical subject.
///
/// First gates on `traffic_percentage` using the `exp_traffic` domain, then
/// draws a bucket in `0..total_weight` using the `exp_variant` domain. Returns
/// `None` when the subject is outside traffic, when `variants` is empty, when
/// the total weight is zero, or on weight overflow.
#[must_use]
pub fn pick_weighted_variant(
    variants: &[ExperimentVariant],
    salt: &str,
    experiment_key: &str,
    subject_canonical: &str,
    traffic_percentage: u8,
) -> Option<String> {
    if variants.is_empty() {
        return None;
    }
    let traffic_bucket =
        sha256_bucket_10_000("exp_traffic", salt, experiment_key, subject_canonical);
    if !is_in_rollout(traffic_bucket, traffic_percentage) {
        return None;
    }

    let total_weight = variants
        .iter()
        .try_fold(0_u64, |acc, variant| {
            acc.checked_add(u64::from(variant.weight))
        })?;
    if total_weight == 0 {
        return None;
    }

    let draw = sha256_u64("exp_variant", salt, experiment_key, subject_canonical) % total_weight;
    let mut cumulative = 0_u64;
    for variant in variants {
        cumulative = cumulative.checked_add(u64::from(variant.weight))?;
        if cumulative > draw {
            return Some(variant.key.clone());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use kit_core::tenancy::{AccountId, UserId};

    use super::*;

    fn variants(weights: &[(&str, u32)]) -> Vec<ExperimentVariant> {
        weights
            .iter()
            .map(|(key, weight)| ExperimentVariant::new(*key, key.to_uppercase(), *weight))
            .collect()
    }

    #[test]
    fn bucket_is_deterministic_and_sensitive_to_every_segment() {
        let base = sha256_bucket_10_000("flag_rollout", "salt", "my.flag", "user:abc");
        assert!(base < 10_000);
        for _ in 0..10 {
            assert_eq!(
                sha256_bucket_10_000("flag_rollout", "salt", "my.flag", "user:abc"),
                base
            );
        }
        assert_ne!(
            sha256_bucket_10_000("other", "salt", "my.flag", "user:abc"),
            base
        );
        assert_ne!(
            sha256_bucket_10_000("flag_rollout", "other-salt", "my.flag", "user:abc"),
            base
        );
        assert_ne!(
            sha256_bucket_10_000("flag_rollout", "salt", "other.flag", "user:abc"),
            base
        );
        assert_ne!(
            sha256_bucket_10_000("flag_rollout", "salt", "my.flag", "user:other"),
            base
        );
    }

    #[test]
    fn rollout_bounds_and_boundary_are_strictly_monotonic() {
        assert!(!is_in_rollout(0, 0));
        assert!(!is_in_rollout(9_999, 0));
        assert!(is_in_rollout(0, 100));
        assert!(is_in_rollout(9_999, 100));
        assert!(is_in_rollout(4_999, 50));
        assert!(!is_in_rollout(5_000, 50));
        for bucket in 0..10_000_u32 {
            let mut previously_true = false;
            for percentage in 0..=100_u8 {
                let current = is_in_rollout(bucket, percentage);
                if previously_true {
                    assert!(
                        current,
                        "bucket {bucket} regressed at percentage {percentage}"
                    );
                }
                previously_true = current;
            }
        }
    }

    #[test]
    fn distribution_matches_requested_percentages_over_1000_subjects() {
        let subjects: Vec<String> = (0..1_000)
            .map(|i| format!("user:seed-{i}"))
            .collect();
        let buckets: Vec<u32> = subjects
            .iter()
            .map(|subject| sha256_bucket_10_000("flag_rollout", "dist-salt", "flag.dist", subject))
            .collect();

        let at_0 = buckets.iter().filter(|b| is_in_rollout(**b, 0)).count();
        let at_100 = buckets.iter().filter(|b| is_in_rollout(**b, 100)).count();
        let at_50 = buckets.iter().filter(|b| is_in_rollout(**b, 50)).count();
        assert_eq!(at_0, 0);
        assert_eq!(at_100, 1_000);
        assert!((430..=570).contains(&at_50), "50% count was {at_50}");

        for (index, bucket) in buckets.iter().enumerate() {
            if is_in_rollout(*bucket, 25) {
                assert!(is_in_rollout(*bucket, 50), "subject {index} regressed at 50%");
                assert!(is_in_rollout(*bucket, 75), "subject {index} regressed at 75%");
            }
        }
    }

    #[test]
    fn weighted_variant_selection_is_deterministic_and_distributed() {
        let list = variants(&[("control", 50), ("treatment", 50)]);
        let first = pick_weighted_variant(&list, "s", "exp", "user:a", 100);
        assert_eq!(
            first,
            pick_weighted_variant(&list, "s", "exp", "user:a", 100)
        );
        assert!(first.is_some());

        let mut controls = 0_usize;
        let mut treatments = 0_usize;
        for i in 0..1_000 {
            let subject = format!("user:{i}");
            match pick_weighted_variant(&list, "s", "exp", &subject, 100).as_deref() {
                Some("control") => controls += 1,
                Some("treatment") => treatments += 1,
                other => panic!("unexpected variant {other:?}"),
            }
        }
        assert!(controls > 400 && controls < 600, "controls={controls}");
        assert!(treatments > 400 && treatments < 600, "treatments={treatments}");
        assert_eq!(controls + treatments, 1_000);

        let skewed = variants(&[("control", 0), ("treatment", 1)]);
        for i in 0..50 {
            let subject = format!("user:{i}");
            assert_eq!(
                pick_weighted_variant(&skewed, "s", "exp", &subject, 100).as_deref(),
                Some("treatment")
            );
        }
    }

    #[test]
    fn weighted_variant_handles_traffic_gate_empty_zero_and_large_weights() {
        let list = variants(&[("control", 50), ("treatment", 50)]);
        for i in 0..100 {
            let subject = format!("user:{i}");
            assert_eq!(
                pick_weighted_variant(&list, "s", "exp", &subject, 0),
                None
            );
        }
        assert_eq!(
            pick_weighted_variant(&[], "s", "exp", "user:a", 100),
            None
        );
        let zero = variants(&[("control", 0), ("treatment", 0)]);
        assert_eq!(
            pick_weighted_variant(&zero, "s", "exp", "user:a", 100),
            None
        );
        let large = variants(&[("control", u32::MAX), ("treatment", u32::MAX)]);
        assert!(pick_weighted_variant(&large, "s", "exp", "user:a", 100).is_some());
        assert_eq!(pick_weighted_variant(&list, "s", "exp", "user:a", 0), None);
    }

    #[test]
    fn slug_validation_matches_the_database_constraint() {
        for valid in [
            "a",
            "flags.new-checkout",
            "checkout.v2_enabled",
            &"a".repeat(128),
        ] {
            assert!(is_valid_slug(valid), "expected valid: {valid}");
            assert!(validate_slug(valid, "key").is_ok());
        }
        for invalid in [
            "",
            "A",
            "1abc",
            "-abc",
            ".abc",
            "_abc",
            "has space",
            "has/slash",
            "café",
            &"a".repeat(129),
        ] {
            assert!(!is_valid_slug(invalid), "expected invalid: {invalid}");
            assert!(matches!(
                validate_slug(invalid, "key"),
                Err(FlagsError::InvalidKey(_))
            ));
        }
    }

    #[test]
    fn variants_require_unique_slug_keys_and_positive_total_weight() {
        assert!(validate_variants(&variants(&[("control", 50), ("treatment", 50)])).is_ok());
        assert!(validate_variants(&[]).is_err());
        assert!(validate_variants(&variants(&[("control", 0), ("treatment", 0)])).is_err());
        assert!(validate_variants(&variants(&[("control", 1), ("control", 1)])).is_err());
        assert!(validate_variants(&variants(&[("Control", 1)])).is_err());
    }

    #[test]
    fn canonical_subject_rejects_blank_anonymous_and_formats_canonical_strings() {
        let account = AccountId::new();
        let user = UserId::new();
        let (kind, key, canonical) =
            canonical_subject(&ExperimentSubject::Account(account)).unwrap();
        assert_eq!(kind, ExperimentSubjectType::Account);
        assert_eq!(key, account.to_string());
        assert_eq!(canonical, format!("account:{account}"));

        let (kind, key, canonical) =
            canonical_subject(&ExperimentSubject::User(user)).unwrap();
        assert_eq!(kind, ExperimentSubjectType::User);
        assert_eq!(key, user.to_string());
        assert_eq!(canonical, format!("user:{user}"));

        let (kind, key, canonical) =
            canonical_subject(&ExperimentSubject::Anonymous(" anon-1 ".to_owned())).unwrap();
        assert_eq!(kind, ExperimentSubjectType::Anonymous);
        assert_eq!(key, "anon-1");
        assert_eq!(canonical, "anonymous:anon-1");

        for blank in ["", "   ", "\t\n"] {
            assert!(matches!(
                canonical_subject(&ExperimentSubject::Anonymous(blank.to_owned())),
                Err(FlagsError::InvalidInput(_))
            ));
        }
    }
}
