//! TypeScript-exported DTOs and input structs for `kit-flags`.

use kit_core::i18n::IsoDateTime;
use serde::{Deserialize, Serialize};
use ts_rs::TS;
use uuid::Uuid;

/// Scope type for a flag override rule.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export_to = "FlagScopeType.ts")]
pub enum FlagScopeType {
    /// Applies to everyone as a fallback override.
    Global,
    /// Applies to a specific account.
    Account,
    /// Applies to a specific user.
    User,
}

impl FlagScopeType {
    /// Database / JSON snake_case representation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Global => "global",
            Self::Account => "account",
            Self::User => "user",
        }
    }

    /// Parse a database / JSON snake_case representation.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "global" => Some(Self::Global),
            "account" => Some(Self::Account),
            "user" => Some(Self::User),
            _ => None,
        }
    }
}

/// Lifecycle status of an experiment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export_to = "ExperimentStatus.ts")]
pub enum ExperimentStatus {
    /// Created but not collecting traffic.
    Draft,
    /// Actively assigning variants.
    Running,
    /// Temporarily stopped.
    Paused,
    /// Finished; no further assignments.
    Completed,
}

impl ExperimentStatus {
    /// Database / JSON snake_case representation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Draft => "draft",
            Self::Running => "running",
            Self::Paused => "paused",
            Self::Completed => "completed",
        }
    }

    /// Parse a database / JSON snake_case representation.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "draft" => Some(Self::Draft),
            "running" => Some(Self::Running),
            "paused" => Some(Self::Paused),
            "completed" => Some(Self::Completed),
            _ => None,
        }
    }
}

/// Type of an experiment subject.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export_to = "ExperimentSubjectType.ts")]
pub enum ExperimentSubjectType {
    /// Account-scoped subject.
    Account,
    /// User-scoped subject.
    User,
    /// Anonymous subject key.
    Anonymous,
}

impl ExperimentSubjectType {
    /// Database / JSON snake_case representation.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Account => "account",
            Self::User => "user",
            Self::Anonymous => "anonymous",
        }
    }

    /// Parse a database / JSON snake_case representation.
    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "account" => Some(Self::Account),
            "user" => Some(Self::User),
            "anonymous" => Some(Self::Anonymous),
            _ => None,
        }
    }
}

/// A weighted experiment variant.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "ExperimentVariant.ts")]
pub struct ExperimentVariant {
    /// Stable variant key (slug).
    pub key: String,
    /// Human-readable variant label.
    pub label: String,
    /// Relative weight (non-negative; total across variants must be positive).
    pub weight: u32,
}

impl ExperimentVariant {
    /// Construct a variant.
    #[must_use]
    pub fn new(key: impl Into<String>, label: impl Into<String>, weight: u32) -> Self {
        Self {
            key: key.into(),
            label: label.into(),
            weight,
        }
    }
}

/// A flag override rule for a scope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "FlagRuleDto.ts")]
pub struct FlagRuleDto {
    /// Rule row identifier.
    pub id: Uuid,
    /// Owning flag identifier.
    pub flag_id: Uuid,
    /// Rule scope type.
    pub scope_type: FlagScopeType,
    /// Scope identifier (`None` for `global`).
    pub scope_id: Option<Uuid>,
    /// Whether the rule enables or disables the flag for the scope.
    pub enabled: bool,
    /// Optional rollout percentage override for this scope.
    pub rollout_percentage: Option<u8>,
    /// Creation timestamp.
    pub created_at: IsoDateTime,
    /// Last update timestamp.
    pub updated_at: IsoDateTime,
}

/// A feature flag with its override rules.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "FeatureFlagDto.ts")]
pub struct FeatureFlagDto {
    /// Flag row identifier.
    pub id: Uuid,
    /// Stable flag key (slug).
    pub flag_key: String,
    /// Display name.
    pub name: String,
    /// Optional description.
    pub description: Option<String>,
    /// Baseline enabled state.
    pub enabled: bool,
    /// Baseline rollout percentage (0..=100).
    pub rollout_percentage: u8,
    /// Bucketing salt.
    pub salt: String,
    /// Override rules ordered deterministically.
    pub rules: Vec<FlagRuleDto>,
    /// Creation timestamp.
    pub created_at: IsoDateTime,
    /// Last update timestamp.
    pub updated_at: IsoDateTime,
}

/// An experiment definition.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "ExperimentDto.ts")]
pub struct ExperimentDto {
    /// Experiment row identifier.
    pub id: Uuid,
    /// Stable experiment key (slug).
    pub experiment_key: String,
    /// Display name.
    pub name: String,
    /// Optional description.
    pub description: Option<String>,
    /// Lifecycle status.
    pub status: ExperimentStatus,
    /// Bucketing salt.
    pub salt: String,
    /// Configured weighted variants.
    pub variants: Vec<ExperimentVariant>,
    /// Traffic percentage (0..=100).
    pub traffic_percentage: u8,
    /// When the experiment first started running.
    pub started_at: Option<IsoDateTime>,
    /// When the experiment completed.
    pub ended_at: Option<IsoDateTime>,
    /// Creation timestamp.
    pub created_at: IsoDateTime,
    /// Last update timestamp.
    pub updated_at: IsoDateTime,
}

/// Aggregated outcome metrics for one `(variant, outcome_key)` cell.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "OutcomeMetricsDto.ts")]
pub struct OutcomeMetricsDto {
    /// Outcome metric key.
    pub outcome_key: String,
    /// Total recorded outcome rows.
    #[ts(type = "number")]
    pub total_outcomes: i64,
    /// Distinct subjects recorded for this outcome.
    #[ts(type = "number")]
    pub unique_converted_subjects: i64,
    /// `unique_converted_subjects / unique_exposures`, or `0.0` when no exposures exist.
    pub conversion_rate: f64,
    /// Sum of non-null outcome values.
    pub sum_value: Option<f64>,
    /// Average of non-null outcome values.
    pub avg_value: Option<f64>,
}

/// Aggregated results for one variant.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "VariantResultsDto.ts")]
pub struct VariantResultsDto {
    /// Variant key.
    pub variant_key: String,
    /// Variant label.
    pub label: String,
    /// Configured weight.
    pub weight: u32,
    /// Distinct exposed subjects.
    #[ts(type = "number")]
    pub unique_exposures: i64,
    /// Sum of exposure counts.
    #[ts(type = "number")]
    pub total_exposures: i64,
    /// Outcome metrics for this variant.
    pub outcomes: Vec<OutcomeMetricsDto>,
}

/// Aggregated results for an experiment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "ExperimentResultsDto.ts")]
pub struct ExperimentResultsDto {
    /// Experiment key.
    pub experiment_key: String,
    /// Current experiment status.
    pub status: ExperimentStatus,
    /// Distinct exposed subjects across all variants.
    #[ts(type = "number")]
    pub total_unique_exposures: i64,
    /// Sum of exposure counts across all variants.
    #[ts(type = "number")]
    pub total_exposures: i64,
    /// Per-variant results in configured variant order.
    pub variants: Vec<VariantResultsDto>,
}

/// Input for creating a feature flag.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "CreateFlagInput.ts")]
pub struct CreateFlagInput {
    /// Stable flag key (slug).
    pub flag_key: String,
    /// Display name.
    pub name: String,
    /// Optional description.
    pub description: Option<String>,
    /// Baseline enabled state.
    pub enabled: bool,
    /// Baseline rollout percentage (0..=100).
    pub rollout_percentage: u8,
    /// Optional explicit salt (defaults to the flag key).
    pub salt: Option<String>,
}

impl CreateFlagInput {
    /// Construct an input with flag off at 0% rollout.
    #[must_use]
    pub fn new(flag_key: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            flag_key: flag_key.into(),
            name: name.into(),
            description: None,
            enabled: false,
            rollout_percentage: 0,
            salt: None,
        }
    }

    /// Set the description.
    #[must_use]
    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Set the baseline enabled state.
    #[must_use]
    pub fn with_enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }

    /// Set the baseline rollout percentage.
    #[must_use]
    pub fn with_rollout_percentage(mut self, rollout_percentage: u8) -> Self {
        self.rollout_percentage = rollout_percentage;
        self
    }

    /// Set an explicit salt.
    #[must_use]
    pub fn with_salt(mut self, salt: impl Into<String>) -> Self {
        self.salt = Some(salt.into());
        self
    }
}

/// Input for patching a feature flag; `None` leaves a field unchanged.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "UpdateFlagInput.ts")]
pub struct UpdateFlagInput {
    /// New display name.
    pub name: Option<String>,
    /// New description; passing a blank or whitespace-only string clears the
    /// description to `NULL`.
    pub description: Option<String>,
    /// New baseline enabled state.
    pub enabled: Option<bool>,
    /// New baseline rollout percentage (0..=100).
    pub rollout_percentage: Option<u8>,
    /// New salt.
    pub salt: Option<String>,
}

impl UpdateFlagInput {
    /// Construct an empty patch.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the display name.
    #[must_use]
    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// Set the description.
    #[must_use]
    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Set the baseline enabled state.
    #[must_use]
    pub fn with_enabled(mut self, enabled: bool) -> Self {
        self.enabled = Some(enabled);
        self
    }

    /// Set the baseline rollout percentage.
    #[must_use]
    pub fn with_rollout_percentage(mut self, rollout_percentage: u8) -> Self {
        self.rollout_percentage = Some(rollout_percentage);
        self
    }

    /// Set the salt.
    #[must_use]
    pub fn with_salt(mut self, salt: impl Into<String>) -> Self {
        self.salt = Some(salt.into());
        self
    }
}

/// Input for creating or replacing a flag override rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "UpsertFlagRuleInput.ts")]
pub struct UpsertFlagRuleInput {
    /// Rule scope type.
    pub scope_type: FlagScopeType,
    /// Scope identifier (`None` for `global`, required for account/user).
    pub scope_id: Option<Uuid>,
    /// Whether the rule enables or disables the flag for the scope.
    pub enabled: bool,
    /// Optional rollout percentage override.
    pub rollout_percentage: Option<u8>,
}

impl UpsertFlagRuleInput {
    /// Construct a rule input.
    #[must_use]
    pub fn new(
        scope_type: FlagScopeType,
        scope_id: Option<Uuid>,
        enabled: bool,
    ) -> Self {
        Self {
            scope_type,
            scope_id,
            enabled,
            rollout_percentage: None,
        }
    }

    /// Set an optional rollout percentage override.
    #[must_use]
    pub fn with_rollout_percentage(mut self, rollout_percentage: u8) -> Self {
        self.rollout_percentage = Some(rollout_percentage);
        self
    }
}

/// Input for creating an experiment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "CreateExperimentInput.ts")]
pub struct CreateExperimentInput {
    /// Stable experiment key (slug).
    pub experiment_key: String,
    /// Display name.
    pub name: String,
    /// Optional description.
    pub description: Option<String>,
    /// Optional initial status (defaults to `draft`).
    pub status: Option<ExperimentStatus>,
    /// Weighted variants.
    pub variants: Vec<ExperimentVariant>,
    /// Traffic percentage (0..=100).
    pub traffic_percentage: u8,
    /// Optional explicit salt (defaults to the experiment key).
    pub salt: Option<String>,
}

impl CreateExperimentInput {
    /// Construct an input with `traffic_percentage = 100` and no explicit status.
    #[must_use]
    pub fn new(
        experiment_key: impl Into<String>,
        name: impl Into<String>,
        variants: Vec<ExperimentVariant>,
    ) -> Self {
        Self {
            experiment_key: experiment_key.into(),
            name: name.into(),
            description: None,
            status: None,
            variants,
            traffic_percentage: 100,
            salt: None,
        }
    }

    /// Set the description.
    #[must_use]
    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Set the initial status.
    #[must_use]
    pub fn with_status(mut self, status: ExperimentStatus) -> Self {
        self.status = Some(status);
        self
    }

    /// Set the traffic percentage.
    #[must_use]
    pub fn with_traffic_percentage(mut self, traffic_percentage: u8) -> Self {
        self.traffic_percentage = traffic_percentage;
        self
    }

    /// Set an explicit salt.
    #[must_use]
    pub fn with_salt(mut self, salt: impl Into<String>) -> Self {
        self.salt = Some(salt.into());
        self
    }
}

/// Input for patching an experiment; `None` leaves a field unchanged.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export_to = "UpdateExperimentInput.ts")]
pub struct UpdateExperimentInput {
    /// New display name.
    pub name: Option<String>,
    /// New description; passing a blank or whitespace-only string clears the
    /// description to `NULL`.
    pub description: Option<String>,
    /// New lifecycle status.
    pub status: Option<ExperimentStatus>,
    /// Replacement weighted variants.
    pub variants: Option<Vec<ExperimentVariant>>,
    /// New traffic percentage (0..=100).
    pub traffic_percentage: Option<u8>,
    /// New salt.
    pub salt: Option<String>,
}

impl UpdateExperimentInput {
    /// Construct an empty patch.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the display name.
    #[must_use]
    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    /// Set the description.
    #[must_use]
    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.description = Some(description.into());
        self
    }

    /// Set the lifecycle status.
    #[must_use]
    pub fn with_status(mut self, status: ExperimentStatus) -> Self {
        self.status = Some(status);
        self
    }

    /// Set the replacement weighted variants.
    #[must_use]
    pub fn with_variants(mut self, variants: Vec<ExperimentVariant>) -> Self {
        self.variants = Some(variants);
        self
    }

    /// Set the traffic percentage.
    #[must_use]
    pub fn with_traffic_percentage(mut self, traffic_percentage: u8) -> Self {
        self.traffic_percentage = Some(traffic_percentage);
        self
    }

    /// Set the salt.
    #[must_use]
    pub fn with_salt(mut self, salt: impl Into<String>) -> Self {
        self.salt = Some(salt.into());
        self
    }
}
