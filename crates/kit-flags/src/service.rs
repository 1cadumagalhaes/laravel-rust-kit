//! PostgreSQL-backed feature flag evaluation, experiment assignment, exposure
//! tracking, outcome recording, CRUD, and results aggregation.
//!
//! Strictly independent of RBAC and billing entitlements: this crate never
//! reads roles, permissions, or account entitlements.

use std::collections::{BTreeMap, BTreeSet};

use async_trait::async_trait;
use kit_core::controls::{
    ControlError, ExperimentAssignment, ExperimentAssigner, ExperimentOutcome, ExperimentSubject,
    ReleaseGate, ReleaseScope,
};
use kit_core::i18n::IsoDateTime;
use kit_core::tenancy::{AccountId, UserId};
use laravel::db;
use serde_json::Value;
use uuid::Uuid;

use crate::bucketing::{
    canonical_subject, is_in_rollout, pick_weighted_variant, sha256_bucket_10_000,
    validate_slug, validate_variants,
};
use crate::dto::{
    CreateExperimentInput, CreateFlagInput, ExperimentDto, ExperimentResultsDto, ExperimentStatus,
    ExperimentVariant, FeatureFlagDto, FlagRuleDto, FlagScopeType,
    OutcomeMetricsDto, UpdateExperimentInput, UpdateFlagInput, UpsertFlagRuleInput,
    VariantResultsDto,
};
use crate::error::FlagsError;

/// Domain separator for feature flag rollout bucketing.
const FLAG_ROLLOUT_DOMAIN: &str = "flag_rollout";

/// Maximum absolute outcome value accepted by the service and HTTP API.
pub(crate) const MAX_OUTCOME_VALUE: f64 = 1e15;

// ---------------------------------------------------------------------------
// Shared statement templates
// ---------------------------------------------------------------------------
//
// Feature flag and experiment rows must be readable both on the default
// connection (evaluation, listing) and inside a caller-provided transaction
// (the `*_in_tx` mutations, which a host such as `kit-admin` runs atomically
// with its own audit write). Each macro below holds the single copy of its
// SQL: the thin loaders at the bottom of this file only choose the query
// source, so no statement is duplicated between the two modes.

/// Load a full `feature_flags` row by key from `$source`.
macro_rules! load_flag_row_query {
    ($source:expr, $flag_key:expr) => {{
        let flag_key = $flag_key.to_owned();
        db::query!(
            $source,
            "SELECT id, flag_key, name, description, enabled, rollout_percentage, salt, created_at, updated_at
            FROM feature_flags
            WHERE flag_key = {flag_key}"
        )
        .select_one_as::<FeatureFlagRow>()
        .await
        .map_err(|error| db_error(&error))
    }};
}

/// Load the evaluation columns of a `feature_flags` row by key from `$source`.
macro_rules! load_flag_eval_query {
    ($source:expr, $flag_key:expr) => {{
        let flag_key = $flag_key.to_owned();
        db::query!(
            $source,
            "SELECT id, enabled, rollout_percentage, salt
            FROM feature_flags
            WHERE flag_key = {flag_key}"
        )
        .select_one_as::<FlagEvalRow>()
        .await
        .map_err(|error| db_error(&error))
    }};
}

/// Load the rules of one flag from `$source`.
macro_rules! load_flag_rules_query {
    ($source:expr, $flag_id:expr) => {{
        let flag_id = $flag_id;
        db::query!(
            $source,
            "SELECT id, flag_id, scope_type, scope_id, enabled, rollout_percentage, created_at, updated_at
            FROM flag_rules
            WHERE flag_id = {flag_id}
            ORDER BY scope_type ASC, scope_id ASC NULLS LAST, created_at ASC"
        )
        .select_as::<FlagRuleRow>()
        .await
        .map_err(|error| db_error(&error))
    }};
}

/// Load a full `experiments` row by key from `$source`.
macro_rules! load_experiment_row_query {
    ($source:expr, $experiment_key:expr) => {{
        let experiment_key = $experiment_key.to_owned();
        db::query!(
            $source,
            "SELECT id, experiment_key, name, description, status, salt, variants, traffic_percentage,
                    started_at, ended_at, created_at, updated_at
            FROM experiments
            WHERE experiment_key = {experiment_key}"
        )
        .select_one_as::<ExperimentRow>()
        .await
        .map_err(|error| db_error(&error))
    }};
}

/// PostgreSQL-backed feature flag and experiment service.
#[derive(Debug, Clone, Copy, Default)]
pub struct FlagsService;

impl FlagsService {
    /// Create a new service.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }

    // -----------------------------------------------------------------------
    // Evaluation
    // -----------------------------------------------------------------------

    /// Evaluate `flag_key` with full precedence: `User` rule > `Account` rule >
    /// `Global` rule > flag baseline.
    ///
    /// Missing flags fail closed (`false`). The bucketing subject is
    /// `user:{u}` when `user_id` is present, else `account:{a}`, else `global`.
    ///
    /// # Errors
    ///
    /// Returns [`FlagsError::InvalidKey`] for a malformed flag key or
    /// [`FlagsError::Database`] on SQL failure.
    pub async fn evaluate_for_context(
        &self,
        flag_key: &str,
        user_id: Option<UserId>,
        account_id: Option<AccountId>,
    ) -> Result<bool, FlagsError> {
        validate_slug(flag_key, "flag_key")?;
        let Some(flag) = load_flag_eval(flag_key).await? else {
            return Ok(false);
        };

        let subject = if let Some(user) = user_id {
            format!("user:{user}")
        } else if let Some(account) = account_id {
            format!("account:{account}")
        } else {
            "global".to_owned()
        };

        let flag_id = flag.id;
        let user_uuid = user_id.map(|user| user.as_uuid());
        let account_uuid = account_id.map(|account| account.as_uuid());
        let rules = db::query!(
            "SELECT id, flag_id, scope_type, scope_id, enabled, rollout_percentage, created_at, updated_at
            FROM flag_rules
            WHERE flag_id = {flag_id}
              AND (
                (scope_type = 'global' AND scope_id IS NULL)
                OR (scope_type = 'account' AND scope_id = {account_uuid})
                OR (scope_type = 'user' AND scope_id = {user_uuid})
              )"
        )
        .select_as::<FlagRuleRow>()
        .await
        .map_err(|error| db_error(&error))?;

        if let Some(user) = user_id
            && let Some(rule) = rules.iter().find(|rule| {
                rule.scope_type == FlagScopeType::User.as_str()
                    && rule.scope_id == Some(user.as_uuid())
            })
        {
            return evaluate_rule(rule, &flag.salt, flag_key, &subject);
        }
        if let Some(account) = account_id
            && let Some(rule) = rules.iter().find(|rule| {
                rule.scope_type == FlagScopeType::Account.as_str()
                    && rule.scope_id == Some(account.as_uuid())
            })
        {
            return evaluate_rule(rule, &flag.salt, flag_key, &subject);
        }
        if let Some(rule) = rules.iter().find(|rule| {
            rule.scope_type == FlagScopeType::Global.as_str() && rule.scope_id.is_none()
        }) {
            return evaluate_rule(rule, &flag.salt, flag_key, &subject);
        }
        evaluate_baseline(&flag, flag_key, &subject)
    }

    async fn is_released_inner(
        &self,
        flag_key: &str,
        scope: &ReleaseScope,
    ) -> Result<bool, FlagsError> {
        validate_slug(flag_key, "flag_key")?;
        let Some(flag) = load_flag_eval(flag_key).await? else {
            return Ok(false);
        };

        let (scope_type, scope_id, subject) = match scope {
            ReleaseScope::Global => (FlagScopeType::Global, None, "global".to_owned()),
            ReleaseScope::Account(account) => (
                FlagScopeType::Account,
                Some(account.as_uuid()),
                format!("account:{account}"),
            ),
            ReleaseScope::User(user) => (
                FlagScopeType::User,
                Some(user.as_uuid()),
                format!("user:{user}"),
            ),
        };

        if scope_type != FlagScopeType::Global
            && let Some(rule) = load_rule(flag.id, scope_type, scope_id).await?
        {
            return evaluate_rule(&rule, &flag.salt, flag_key, &subject);
        }
        if let Some(rule) = load_rule(flag.id, FlagScopeType::Global, None).await? {
            return evaluate_rule(&rule, &flag.salt, flag_key, &subject);
        }
        evaluate_baseline(&flag, flag_key, &subject)
    }

    // -----------------------------------------------------------------------
    // Feature flag CRUD
    // -----------------------------------------------------------------------

    /// List every feature flag with its rules in deterministic key order.
    ///
    /// # Errors
    ///
    /// Returns [`FlagsError::Database`] on SQL or decode failure.
    pub async fn list_flags(&self) -> Result<Vec<FeatureFlagDto>, FlagsError> {
        let flag_rows = db::query!(
            "SELECT id, flag_key, name, description, enabled, rollout_percentage, salt, created_at, updated_at
            FROM feature_flags
            ORDER BY flag_key ASC"
        )
        .select_as::<FeatureFlagRow>()
        .await
        .map_err(|error| db_error(&error))?;

        let rule_rows = db::query!(
            "SELECT id, flag_id, scope_type, scope_id, enabled, rollout_percentage, created_at, updated_at
            FROM flag_rules
            ORDER BY flag_id ASC, scope_type ASC, scope_id ASC NULLS LAST, created_at ASC"
        )
        .select_as::<FlagRuleRow>()
        .await
        .map_err(|error| db_error(&error))?;

        let mut rules_by_flag: BTreeMap<Uuid, Vec<FlagRuleDto>> = BTreeMap::new();
        for row in rule_rows {
            let flag_id = row.flag_id;
            let dto = rule_row_to_dto(&row)?;
            rules_by_flag.entry(flag_id).or_default().push(dto);
        }

        let mut flags = Vec::with_capacity(flag_rows.len());
        for row in flag_rows {
            let flag_id = row.id;
            let rules = rules_by_flag.remove(&flag_id).unwrap_or_default();
            flags.push(flag_row_to_dto(row, rules)?);
        }
        Ok(flags)
    }

    /// Fetch a single feature flag by key with its rules.
    ///
    /// # Errors
    ///
    /// Returns [`FlagsError::InvalidKey`] for a malformed key,
    /// [`FlagsError::NotFound`] when absent, or [`FlagsError::Database`] on SQL
    /// failure.
    pub async fn get_flag(&self, flag_key: &str) -> Result<FeatureFlagDto, FlagsError> {
        validate_slug(flag_key, "flag_key")?;
        let row = load_flag_row(flag_key)
            .await?
            .ok_or_else(|| FlagsError::NotFound(format!("flag `{flag_key}`")))?;
        let flag_id = row.id;
        let rules = load_rules_for_flag(flag_id).await?;
        flag_row_to_dto(row, rules)
    }

    /// Create a feature flag.
    ///
    /// # Errors
    ///
    /// Returns [`FlagsError::InvalidKey`], [`FlagsError::InvalidInput`],
    /// [`FlagsError::Conflict`] for a duplicate key, or [`FlagsError::Database`]
    /// on SQL failure.
    pub async fn create_flag(&self, input: CreateFlagInput) -> Result<FeatureFlagDto, FlagsError> {
        let result = db::transaction(async |tx| {
            self.create_flag_in_tx(tx, input)
                .await
                .map_err(flags_to_laravel)
        })
        .await;
        result.map_err(|error| recover_transaction_error(&error))
    }

    /// Create a feature flag on `tx`, so the caller can commit it atomically
    /// with its own writes.
    ///
    /// # Errors
    ///
    /// Returns everything [`create_flag`](Self::create_flag) returns.
    pub async fn create_flag_in_tx(
        &self,
        tx: &mut db::Transaction<'_>,
        input: CreateFlagInput,
    ) -> Result<FeatureFlagDto, FlagsError> {
        validate_slug(&input.flag_key, "flag_key")?;
        validate_percentage(input.rollout_percentage, "rollout_percentage")?;
        let name = require_non_empty(&input.name, "flag name")?;
        let description = normalize_optional(input.description);
        let salt = normalize_optional(input.salt).unwrap_or_else(|| input.flag_key.clone());

        let id = Uuid::now_v7();
        let now = jiff::Timestamp::now();
        let flag_key = input.flag_key;
        let enabled = input.enabled;
        let rollout_percentage = i16::from(input.rollout_percentage);

        let inserted: Result<Option<Uuid>, laravel::Error> = db::query!(
            tx,
            "INSERT INTO feature_flags (
                id, flag_key, name, description, enabled, rollout_percentage, salt, created_at, updated_at
            )
            VALUES ({id}, {flag_key}, {name}, {description}, {enabled}, {rollout_percentage}, {salt}, {now}, {now})
            RETURNING id"
        )
        .scalar::<Uuid>()
        .await;

        match inserted {
            Ok(_) => get_flag_in_tx(tx, &flag_key).await,
            Err(error) if db::is_unique_violation(&error) => Err(FlagsError::Conflict(format!(
                "flag `{flag_key}` already exists"
            ))),
            Err(error) => Err(db_error(&error)),
        }
    }

    /// Patch a feature flag.
    ///
    /// Passing `Some` blank or whitespace-only `description` clears the stored
    /// description to `NULL`.
    ///
    /// # Errors
    ///
    /// Returns [`FlagsError::InvalidKey`], [`FlagsError::InvalidInput`],
    /// [`FlagsError::NotFound`], or [`FlagsError::Database`].
    pub async fn update_flag(
        &self,
        flag_key: &str,
        input: UpdateFlagInput,
    ) -> Result<FeatureFlagDto, FlagsError> {
        let result = db::transaction(async |tx| {
            self.update_flag_in_tx(tx, flag_key, input)
                .await
                .map_err(flags_to_laravel)
        })
        .await;
        result.map_err(|error| recover_transaction_error(&error))
    }

    /// Patch a feature flag on `tx`.
    ///
    /// # Errors
    ///
    /// Returns everything [`update_flag`](Self::update_flag) returns.
    pub async fn update_flag_in_tx(
        &self,
        tx: &mut db::Transaction<'_>,
        flag_key: &str,
        input: UpdateFlagInput,
    ) -> Result<FeatureFlagDto, FlagsError> {
        validate_slug(flag_key, "flag_key")?;

        let name = match input.name {
            Some(value) => Some(require_non_empty(&value, "flag name")?),
            None => None,
        };
        let description_provided = input.description.is_some();
        let description = normalize_optional(input.description);
        if let Some(percentage) = input.rollout_percentage {
            validate_percentage(percentage, "rollout_percentage")?;
        }
        let rollout_percentage = input.rollout_percentage.map(i16::from);
        let salt = match input.salt {
            Some(value) => Some(require_non_empty(&value, "salt")?),
            None => None,
        };

        if name.is_none()
            && !description_provided
            && input.enabled.is_none()
            && rollout_percentage.is_none()
            && salt.is_none()
        {
            return get_flag_in_tx(tx, flag_key).await;
        }

        let now = jiff::Timestamp::now();
        let key = flag_key.to_owned();
        let enabled = input.enabled;

        let updated = db::query!(
            tx,
            "UPDATE feature_flags
            SET name = COALESCE({name}, name),
                description = CASE WHEN {description_provided} THEN {description} ELSE description END,
                enabled = COALESCE({enabled}, enabled),
                rollout_percentage = COALESCE({rollout_percentage}, rollout_percentage),
                salt = COALESCE({salt}, salt),
                updated_at = {now}
            WHERE flag_key = {key}"
        )
        .update()
        .await
        .map_err(|error| db_error(&error))?;
        if updated == 0 {
            return Err(FlagsError::NotFound(format!("flag `{flag_key}`")));
        }

        get_flag_in_tx(tx, flag_key).await
    }

    /// Delete a feature flag (cascading its rules).
    ///
    /// # Errors
    ///
    /// Returns [`FlagsError::InvalidKey`], [`FlagsError::NotFound`], or
    /// [`FlagsError::Database`].
    pub async fn delete_flag(&self, flag_key: &str) -> Result<(), FlagsError> {
        let result = db::transaction(async |tx| {
            self.delete_flag_in_tx(tx, flag_key)
                .await
                .map_err(flags_to_laravel)
        })
        .await;
        result.map_err(|error| recover_transaction_error(&error))
    }

    /// Delete a feature flag on `tx`.
    ///
    /// # Errors
    ///
    /// Returns everything [`delete_flag`](Self::delete_flag) returns.
    pub async fn delete_flag_in_tx(
        &self,
        tx: &mut db::Transaction<'_>,
        flag_key: &str,
    ) -> Result<(), FlagsError> {
        validate_slug(flag_key, "flag_key")?;
        let key = flag_key.to_owned();
        let deleted = db::query!(tx, "DELETE FROM feature_flags WHERE flag_key = {key}")
            .delete()
            .await
            .map_err(|error| db_error(&error))?;
        if deleted == 0 {
            return Err(FlagsError::NotFound(format!("flag `{flag_key}`")));
        }
        Ok(())
    }

    /// Create or replace a flag override rule for its exact scope.
    ///
    /// # Errors
    ///
    /// Returns [`FlagsError::InvalidKey`], [`FlagsError::InvalidInput`],
    /// [`FlagsError::NotFound`] when the flag is absent, or
    /// [`FlagsError::Database`].
    pub async fn upsert_flag_rule(
        &self,
        flag_key: &str,
        input: UpsertFlagRuleInput,
    ) -> Result<FlagRuleDto, FlagsError> {
        let result = db::transaction(async |tx| {
            self.upsert_flag_rule_in_tx(tx, flag_key, input)
                .await
                .map_err(flags_to_laravel)
        })
        .await;
        result.map_err(|error| recover_transaction_error(&error))
    }

    /// Create or replace a flag override rule on `tx`.
    ///
    /// # Errors
    ///
    /// Returns everything [`upsert_flag_rule`](Self::upsert_flag_rule) returns.
    pub async fn upsert_flag_rule_in_tx(
        &self,
        tx: &mut db::Transaction<'_>,
        flag_key: &str,
        input: UpsertFlagRuleInput,
    ) -> Result<FlagRuleDto, FlagsError> {
        validate_slug(flag_key, "flag_key")?;
        match (input.scope_type, input.scope_id) {
            (FlagScopeType::Global, Some(_)) => {
                return Err(FlagsError::InvalidInput(
                    "global rule must not carry scope_id".to_owned(),
                ));
            }
            (FlagScopeType::Account | FlagScopeType::User, None) => {
                return Err(FlagsError::InvalidInput(
                    "account/user rule requires scope_id".to_owned(),
                ));
            }
            _ => {}
        }
        if let Some(percentage) = input.rollout_percentage {
            validate_percentage(percentage, "rollout_percentage")?;
        }

        let flag = load_flag_eval_tx(tx, flag_key)
            .await?
            .ok_or_else(|| FlagsError::NotFound(format!("flag `{flag_key}`")))?;

        let id = Uuid::now_v7();
        let flag_id = flag.id;
        let scope_type = input.scope_type.as_str().to_owned();
        let scope_id = input.scope_id;
        let enabled = input.enabled;
        let rollout_percentage = input.rollout_percentage.map(i16::from);
        let now = jiff::Timestamp::now();

        let row = db::query!(
            tx,
            "INSERT INTO flag_rules (
                id, flag_id, scope_type, scope_id, enabled, rollout_percentage, created_at, updated_at
            )
            VALUES ({id}, {flag_id}, {scope_type}, {scope_id}, {enabled}, {rollout_percentage}, {now}, {now})
            ON CONFLICT (flag_id, scope_type, scope_id) DO UPDATE SET
                enabled = EXCLUDED.enabled,
                rollout_percentage = EXCLUDED.rollout_percentage,
                updated_at = EXCLUDED.updated_at
            RETURNING id, flag_id, scope_type, scope_id, enabled, rollout_percentage, created_at, updated_at"
        )
        .select_one_as::<FlagRuleRow>()
        .await
        .map_err(|error| db_error(&error))?
        .ok_or_else(|| FlagsError::Database("upsert_flag_rule returned no row".to_owned()))?;

        rule_row_to_dto(&row)
    }

    /// Delete a flag override rule.
    ///
    /// # Errors
    ///
    /// Returns [`FlagsError::InvalidKey`], [`FlagsError::NotFound`], or
    /// [`FlagsError::Database`].
    pub async fn delete_flag_rule(&self, flag_key: &str, rule_id: Uuid) -> Result<(), FlagsError> {
        let result = db::transaction(async |tx| {
            self.delete_flag_rule_in_tx(tx, flag_key, rule_id)
                .await
                .map_err(flags_to_laravel)
        })
        .await;
        result.map_err(|error| recover_transaction_error(&error))
    }

    /// Delete a flag override rule on `tx`.
    ///
    /// # Errors
    ///
    /// Returns everything [`delete_flag_rule`](Self::delete_flag_rule) returns.
    pub async fn delete_flag_rule_in_tx(
        &self,
        tx: &mut db::Transaction<'_>,
        flag_key: &str,
        rule_id: Uuid,
    ) -> Result<(), FlagsError> {
        validate_slug(flag_key, "flag_key")?;
        let flag_id = load_flag_eval_tx(tx, flag_key)
            .await?
            .ok_or_else(|| FlagsError::NotFound(format!("flag `{flag_key}`")))?
            .id;

        let deleted = db::query!(tx, "DELETE FROM flag_rules WHERE id = {rule_id} AND flag_id = {flag_id}")
            .delete()
            .await
            .map_err(|error| db_error(&error))?;
        if deleted == 0 {
            return Err(FlagsError::NotFound(format!("rule `{rule_id}`")));
        }
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Experiment CRUD
    // -----------------------------------------------------------------------

    /// List every experiment in deterministic key order.
    ///
    /// # Errors
    ///
    /// Returns [`FlagsError::Database`] on SQL or decode failure.
    pub async fn list_experiments(&self) -> Result<Vec<ExperimentDto>, FlagsError> {
        let rows = db::query!(
            "SELECT id, experiment_key, name, description, status, salt, variants, traffic_percentage,
                    started_at, ended_at, created_at, updated_at
            FROM experiments
            ORDER BY experiment_key ASC"
        )
        .select_as::<ExperimentRow>()
        .await
        .map_err(|error| db_error(&error))?;
        rows.into_iter().map(experiment_row_to_dto).collect()
    }

    /// Fetch a single experiment by key.
    ///
    /// # Errors
    ///
    /// Returns [`FlagsError::InvalidKey`], [`FlagsError::NotFound`], or
    /// [`FlagsError::Database`].
    pub async fn get_experiment(&self, experiment_key: &str) -> Result<ExperimentDto, FlagsError> {
        validate_slug(experiment_key, "experiment_key")?;
        let row = load_experiment_row(experiment_key)
            .await?
            .ok_or_else(|| FlagsError::NotFound(format!("experiment `{experiment_key}`")))?;
        experiment_row_to_dto(row)
    }

    /// Create an experiment.
    ///
    /// # Errors
    ///
    /// Returns [`FlagsError::InvalidKey`], [`FlagsError::InvalidInput`],
    /// [`FlagsError::Conflict`] for a duplicate key, or [`FlagsError::Database`].
    pub async fn create_experiment(
        &self,
        input: CreateExperimentInput,
    ) -> Result<ExperimentDto, FlagsError> {
        let result = db::transaction(async |tx| {
            self.create_experiment_in_tx(tx, input)
                .await
                .map_err(flags_to_laravel)
        })
        .await;
        result.map_err(|error| recover_transaction_error(&error))
    }

    /// Create an experiment on `tx`.
    ///
    /// # Errors
    ///
    /// Returns everything [`create_experiment`](Self::create_experiment)
    /// returns.
    pub async fn create_experiment_in_tx(
        &self,
        tx: &mut db::Transaction<'_>,
        input: CreateExperimentInput,
    ) -> Result<ExperimentDto, FlagsError> {
        validate_slug(&input.experiment_key, "experiment_key")?;
        let name = require_non_empty(&input.name, "experiment name")?;
        validate_percentage(input.traffic_percentage, "traffic_percentage")?;
        validate_variants(&input.variants)?;
        let description = normalize_optional(input.description);
        let salt = normalize_optional(input.salt).unwrap_or_else(|| input.experiment_key.clone());
        let status = input.status.unwrap_or(ExperimentStatus::Draft);

        let variants = serde_json::to_value(&input.variants)
            .map_err(|error| FlagsError::InvalidInput(format!("invalid variants: {error}")))?;
        let id = Uuid::now_v7();
        let now = jiff::Timestamp::now();
        let started_at: Option<jiff::Timestamp> =
            (status == ExperimentStatus::Running).then_some(now);
        let ended_at: Option<jiff::Timestamp> =
            (status == ExperimentStatus::Completed).then_some(now);
        let experiment_key = input.experiment_key;
        let status = status.as_str().to_owned();
        let traffic_percentage = i16::from(input.traffic_percentage);

        let inserted: Result<Option<Uuid>, laravel::Error> = db::query!(
            tx,
            "INSERT INTO experiments (
                id, experiment_key, name, description, status, salt, variants, traffic_percentage,
                started_at, ended_at, created_at, updated_at
            )
            VALUES (
                {id}, {experiment_key}, {name}, {description}, {status}, {salt}, {variants},
                {traffic_percentage}, {started_at}, {ended_at}, {now}, {now}
            )
            RETURNING id"
        )
        .scalar::<Uuid>()
        .await;

        match inserted {
            Ok(_) => {
                let row = load_experiment_row_tx(tx, &experiment_key)
                    .await?
                    .ok_or_else(|| {
                        FlagsError::NotFound(format!("experiment `{experiment_key}`"))
                    })?;
                experiment_row_to_dto(row)
            }
            Err(error) if db::is_unique_violation(&error) => Err(FlagsError::Conflict(format!(
                "experiment `{experiment_key}` already exists"
            ))),
            Err(error) => Err(db_error(&error)),
        }
    }

    /// Patch an experiment.
    ///
    /// Passing `Some` blank or whitespace-only `description` clears the stored
    /// description to `NULL`. Removing a variant that already has recorded
    /// exposures or outcomes is rejected with [`FlagsError::Conflict`].
    ///
    /// # Errors
    ///
    /// Returns [`FlagsError::InvalidKey`], [`FlagsError::InvalidInput`],
    /// [`FlagsError::NotFound`], [`FlagsError::Conflict`] when removing a
    /// referenced variant, or [`FlagsError::Database`].
    pub async fn update_experiment(
        &self,
        experiment_key: &str,
        input: UpdateExperimentInput,
    ) -> Result<ExperimentDto, FlagsError> {
        let result = db::transaction(async |tx| {
            self.update_experiment_in_tx(tx, experiment_key, input)
                .await
                .map_err(flags_to_laravel)
        })
        .await;
        result.map_err(|error| recover_transaction_error(&error))
    }

    /// Patch an experiment on `tx`.
    ///
    /// Locks the experiment row with `FOR UPDATE` for the duration of the
    /// caller's transaction, so a concurrent variant removal cannot race the
    /// exposure/outcome check.
    ///
    /// # Errors
    ///
    /// Returns everything [`update_experiment`](Self::update_experiment)
    /// returns.
    pub async fn update_experiment_in_tx(
        &self,
        tx: &mut db::Transaction<'_>,
        experiment_key: &str,
        input: UpdateExperimentInput,
    ) -> Result<ExperimentDto, FlagsError> {
        validate_slug(experiment_key, "experiment_key")?;
        let name = match input.name {
            Some(value) => Some(require_non_empty(&value, "experiment name")?),
            None => None,
        };
        let description_provided = input.description.is_some();
        let description = normalize_optional(input.description);
        if let Some(percentage) = input.traffic_percentage {
            validate_percentage(percentage, "traffic_percentage")?;
        }
        let traffic_percentage = input.traffic_percentage.map(i16::from);
        let salt = match input.salt {
            Some(value) => Some(require_non_empty(&value, "salt")?),
            None => None,
        };
        let variants = match input.variants {
            Some(list) => {
                validate_variants(&list)?;
                let json = serde_json::to_value(&list).map_err(|error| {
                    FlagsError::InvalidInput(format!("invalid variants: {error}"))
                })?;
                let keys: BTreeSet<String> = list.into_iter().map(|variant| variant.key).collect();
                Some((json, keys))
            }
            None => None,
        };
        let variants_json = variants.as_ref().map(|(json, _)| json.clone());
        let variant_keys = variants.as_ref().map(|(_, keys)| keys.clone());

        let status_patch = input.status;
        let status = status_patch.map(|value| value.as_str().to_owned());
        let key = experiment_key.to_owned();

        let existing = db::query!(
            tx,
            "SELECT id, experiment_key, name, description, status, salt, variants, traffic_percentage,
                    started_at, ended_at, created_at, updated_at
            FROM experiments
            WHERE experiment_key = {key}
            FOR UPDATE"
        )
        .select_one_as::<ExperimentRow>()
        .await
        .map_err(|error| db_error(&error))?
        .ok_or_else(|| FlagsError::NotFound(format!("experiment `{key}`")))?;

        let experiment_id = existing.id;
        if let Some(allowed) = &variant_keys {
            let referenced = db::query!(
                tx,
                "SELECT variant_key FROM experiment_exposures WHERE experiment_id = {experiment_id}
                UNION
                SELECT variant_key FROM experiment_outcomes WHERE experiment_id = {experiment_id}"
            )
            .select_as::<VariantKeyRow>()
            .await
            .map_err(|error| db_error(&error))?;
            for row in &referenced {
                if !allowed.contains(&row.variant_key) {
                    return Err(FlagsError::Conflict(
                        "cannot remove variant with recorded exposures or outcomes".to_owned(),
                    ));
                }
            }
        }

        let existing_status = ExperimentStatus::parse(&existing.status).ok_or_else(|| {
            FlagsError::Database(format!(
                "invalid experiment status `{}`",
                existing.status
            ))
        })?;
        let final_status = status_patch.unwrap_or(existing_status);
        let now = jiff::Timestamp::now();
        let started_at = if final_status == ExperimentStatus::Running {
            existing.started_at.or(Some(now))
        } else {
            existing.started_at
        };
        let ended_at = match final_status {
            ExperimentStatus::Completed => existing.ended_at.or(Some(now)),
            ExperimentStatus::Running => None,
            _ => existing.ended_at,
        };

        let updated = db::query!(
            tx,
            "UPDATE experiments
            SET name = COALESCE({name}, name),
                description = CASE WHEN {description_provided} THEN {description} ELSE description END,
                status = COALESCE({status}, status),
                variants = COALESCE({variants_json}, variants),
                traffic_percentage = COALESCE({traffic_percentage}, traffic_percentage),
                salt = COALESCE({salt}, salt),
                started_at = {started_at},
                ended_at = {ended_at},
                updated_at = {now}
            WHERE experiment_key = {key}"
        )
        .update()
        .await
        .map_err(|error| db_error(&error))?;
        if updated == 0 {
            return Err(FlagsError::NotFound(format!("experiment `{key}`")));
        }

        let row = load_experiment_row_tx(tx, &key)
            .await?
            .ok_or_else(|| FlagsError::NotFound(format!("experiment `{key}`")))?;
        experiment_row_to_dto(row)
    }

    /// Delete an experiment (cascading exposures and outcomes).
    ///
    /// # Errors
    ///
    /// Returns [`FlagsError::InvalidKey`], [`FlagsError::NotFound`], or
    /// [`FlagsError::Database`].
    pub async fn delete_experiment(&self, experiment_key: &str) -> Result<(), FlagsError> {
        let result = db::transaction(async |tx| {
            self.delete_experiment_in_tx(tx, experiment_key)
                .await
                .map_err(flags_to_laravel)
        })
        .await;
        result.map_err(|error| recover_transaction_error(&error))
    }

    /// Delete an experiment on `tx`.
    ///
    /// # Errors
    ///
    /// Returns everything [`delete_experiment`](Self::delete_experiment)
    /// returns.
    pub async fn delete_experiment_in_tx(
        &self,
        tx: &mut db::Transaction<'_>,
        experiment_key: &str,
    ) -> Result<(), FlagsError> {
        validate_slug(experiment_key, "experiment_key")?;
        let key = experiment_key.to_owned();
        let deleted = db::query!(tx, "DELETE FROM experiments WHERE experiment_key = {key}")
            .delete()
            .await
            .map_err(|error| db_error(&error))?;
        if deleted == 0 {
            return Err(FlagsError::NotFound(format!(
                "experiment `{experiment_key}`"
            )));
        }
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Exposures and outcomes
    // -----------------------------------------------------------------------

    pub(crate) async fn assign_inner(
        &self,
        experiment_key: &str,
        subject: &ExperimentSubject,
    ) -> Result<Option<ExperimentAssignment>, FlagsError> {
        validate_slug(experiment_key, "experiment_key")?;
        let (subject_type, subject_key, canonical) = canonical_subject(subject)?;
        let Some(row) = load_experiment_row(experiment_key).await? else {
            return Ok(None);
        };
        if row.status != ExperimentStatus::Running.as_str() {
            return Ok(None);
        }
        let variants = parse_variants(&row.variants)?;

        let experiment_id = row.id;
        let stored = load_exposure_variant(
            experiment_id,
            subject_type.as_str(),
            &subject_key,
        )
        .await?;

        if let Some(stored_variant) = stored
            && variants.iter().any(|variant| variant.key == stored_variant)
        {
            return Ok(Some(ExperimentAssignment {
                experiment_key: experiment_key.to_owned(),
                variant: stored_variant,
                subject: subject.clone(),
            }));
        }

        let traffic_percentage = u8::try_from(row.traffic_percentage).map_err(|_| {
            FlagsError::Database("invalid experiment traffic_percentage".to_owned())
        })?;
        let Some(variant) = pick_weighted_variant(
            &variants,
            &row.salt,
            experiment_key,
            &canonical,
            traffic_percentage,
        ) else {
            return Ok(None);
        };

        Ok(Some(ExperimentAssignment {
            experiment_key: experiment_key.to_owned(),
            variant,
            subject: subject.clone(),
        }))
    }

    /// Return the sticky exposed variant for `subject` in `experiment_key`, if
    /// any.
    ///
    /// # Errors
    ///
    /// Returns [`FlagsError::InvalidKey`], [`FlagsError::InvalidInput`] for an
    /// invalid anonymous subject, or [`FlagsError::Database`].
    pub async fn exposed_variant(
        &self,
        experiment_key: &str,
        subject: &ExperimentSubject,
    ) -> Result<Option<String>, FlagsError> {
        validate_slug(experiment_key, "experiment_key")?;
        let (subject_type, subject_key, _) = canonical_subject(subject)?;
        let experiment_key = experiment_key.to_owned();
        let Some(experiment_id) = db::query!(
            "SELECT id FROM experiments WHERE experiment_key = {experiment_key}"
        )
        .scalar::<Uuid>()
        .await
        .map_err(|error| db_error(&error))?
        else {
            return Ok(None);
        };
        load_exposure_variant(experiment_id, subject_type.as_str(), &subject_key).await
    }

    pub(crate) async fn record_exposure_inner(
        &self,
        assignment: &ExperimentAssignment,
    ) -> Result<(), FlagsError> {
        validate_slug(&assignment.experiment_key, "experiment_key")?;
        let (subject_type, subject_key, canonical) = canonical_subject(&assignment.subject)?;
        let row = load_experiment_row(&assignment.experiment_key)
            .await?
            .ok_or_else(|| {
                FlagsError::NotFound(format!(
                    "experiment `{}`",
                    assignment.experiment_key
                ))
            })?;
        if row.status != ExperimentStatus::Running.as_str() {
            return Err(FlagsError::Conflict(
                "experiment is not running".to_owned(),
            ));
        }
        let variants = parse_variants(&row.variants)?;
        if !variants
            .iter()
            .any(|variant| variant.key == assignment.variant)
        {
            return Err(FlagsError::InvalidInput(format!(
                "variant `{}` does not exist in experiment `{}`",
                assignment.variant, assignment.experiment_key
            )));
        }

        let experiment_id = row.id;
        let subject_type_name = subject_type.as_str().to_owned();
        let existing = load_exposure_variant(
            experiment_id,
            &subject_type_name,
            &subject_key,
        )
        .await?;
        if let Some(existing_variant) = existing {
            if existing_variant != assignment.variant {
                return Err(FlagsError::Conflict(format!(
                    "subject is already exposed to variant `{existing_variant}`"
                )));
            }
        } else {
            let traffic_percentage = u8::try_from(row.traffic_percentage).map_err(|_| {
                FlagsError::Database("invalid experiment traffic_percentage".to_owned())
            })?;
            let Some(expected) = pick_weighted_variant(
                &variants,
                &row.salt,
                &assignment.experiment_key,
                &canonical,
                traffic_percentage,
            ) else {
                return Err(FlagsError::Conflict(
                    "subject is outside experiment traffic".to_owned(),
                ));
            };
            if expected != assignment.variant {
                return Err(FlagsError::Conflict(format!(
                    "variant `{}` does not match deterministic assignment `{expected}`",
                    assignment.variant
                )));
            }
        }

        let id = Uuid::now_v7();
        let variant_key = assignment.variant.clone();
        let now = jiff::Timestamp::now();
        let returned = db::query!(
            "INSERT INTO experiment_exposures (
                id, experiment_id, variant_key, subject_type, subject_key,
                first_exposed_at, last_exposed_at, exposure_count
            )
            VALUES ({id}, {experiment_id}, {variant_key}, {subject_type_name}, {subject_key}, {now}, {now}, 1)
            ON CONFLICT (experiment_id, subject_type, subject_key) DO UPDATE SET
                last_exposed_at = EXCLUDED.last_exposed_at,
                exposure_count = experiment_exposures.exposure_count + 1
            RETURNING variant_key"
        )
        .scalar::<String>()
        .await
        .map_err(|error| db_error(&error))?;

        match returned {
            Some(variant) if variant == assignment.variant => Ok(()),
            Some(variant) => Err(FlagsError::Conflict(format!(
                "subject is already exposed to variant `{variant}`"
            ))),
            None => Err(FlagsError::Conflict(
                "exposure was not recorded".to_owned(),
            )),
        }
    }

    /// Record an outcome, optionally deduplicated by `idempotency_key`.
    ///
    /// A blank or `None` idempotency key stores `NULL` and allows repeated
    /// conversions. Returns `true` when a new row was inserted and `false` when
    /// an existing `(experiment, outcome, subject, idempotency_key)` row caused
    /// the insert to be skipped. `-0.0` is normalized to `0.0`.
    ///
    /// # Errors
    ///
    /// Returns [`FlagsError::InvalidKey`], [`FlagsError::InvalidInput`] (blank
    /// anonymous subject, unknown variant, non-finite or out-of-range value),
    /// [`FlagsError::NotFound`] when the experiment is absent,
    /// [`FlagsError::Conflict`] for a draft experiment or a subject without a
    /// matching exposure, or [`FlagsError::Database`].
    pub async fn record_outcome_idempotent(
        &self,
        outcome: &ExperimentOutcome,
        idempotency_key: Option<&str>,
    ) -> Result<bool, FlagsError> {
        validate_slug(&outcome.experiment_key, "experiment_key")?;
        validate_slug(&outcome.outcome_key, "outcome_key")?;
        let value = match outcome.value {
            Some(value) => {
                if !value.is_finite() || value.abs() > MAX_OUTCOME_VALUE {
                    return Err(FlagsError::InvalidInput(
                        "outcome value must be finite and within [-1e15, 1e15]".to_owned(),
                    ));
                }
                Some(if value == 0.0 { 0.0 } else { value })
            }
            None => None,
        };
        let (subject_type, subject_key, _) = canonical_subject(&outcome.subject)?;
        let row = load_experiment_row(&outcome.experiment_key)
            .await?
            .ok_or_else(|| {
                FlagsError::NotFound(format!("experiment `{}`", outcome.experiment_key))
            })?;
        let status = ExperimentStatus::parse(&row.status).ok_or_else(|| {
            FlagsError::Database(format!("invalid experiment status `{}`", row.status))
        })?;
        if status == ExperimentStatus::Draft {
            return Err(FlagsError::Conflict(
                "cannot record outcomes for a draft experiment".to_owned(),
            ));
        }
        let variants = parse_variants(&row.variants)?;
        if !variants
            .iter()
            .any(|variant| variant.key == outcome.variant)
        {
            return Err(FlagsError::InvalidInput(format!(
                "variant `{}` does not exist in experiment `{}`",
                outcome.variant, outcome.experiment_key
            )));
        }

        let experiment_id = row.id;
        let variant_key = outcome.variant.clone();
        let subject_type = subject_type.as_str().to_owned();
        let exposure = db::query!(
            "SELECT variant_key
            FROM experiment_exposures
            WHERE experiment_id = {experiment_id}
              AND subject_type = {subject_type}
              AND subject_key = {subject_key}
              AND variant_key = {variant_key}
            LIMIT 1"
        )
        .scalar::<String>()
        .await
        .map_err(|error| db_error(&error))?;
        if exposure.is_none() {
            return Err(FlagsError::Conflict(
                "subject has no recorded exposure for this variant".to_owned(),
            ));
        }

        let id = Uuid::now_v7();
        let outcome_key = outcome.outcome_key.clone();
        let idempotency_key = idempotency_key
            .map(str::trim)
            .filter(|key| !key.is_empty())
            .map(ToOwned::to_owned);
        let now = jiff::Timestamp::now();

        let inserted = db::query!(
            "INSERT INTO experiment_outcomes (
                id, experiment_id, variant_key, subject_type, subject_key,
                outcome_key, value, idempotency_key, recorded_at
            )
            VALUES (
                {id}, {experiment_id}, {variant_key}, {subject_type}, {subject_key},
                {outcome_key}, {value}, {idempotency_key}, {now}
            )
            ON CONFLICT (experiment_id, outcome_key, subject_type, subject_key, idempotency_key)
            WHERE idempotency_key IS NOT NULL DO NOTHING
            RETURNING id"
        )
        .scalar::<Uuid>()
        .await
        .map_err(|error| db_error(&error))?;

        Ok(inserted.is_some())
    }

    /// Aggregate exposure and outcome metrics for an experiment.
    ///
    /// # Errors
    ///
    /// Returns [`FlagsError::InvalidKey`], [`FlagsError::NotFound`], or
    /// [`FlagsError::Database`].
    pub async fn experiment_results(
        &self,
        experiment_key: &str,
    ) -> Result<ExperimentResultsDto, FlagsError> {
        validate_slug(experiment_key, "experiment_key")?;
        let key = experiment_key.to_owned();
        let fetched = db::transaction(async |tx| {
            db::query!(tx, "SET TRANSACTION ISOLATION LEVEL REPEATABLE READ, READ ONLY")
                .statement()
                .await
                .map_err(|error| flags_to_laravel(db_error(&error)))?;
            let row = db::query!(
                tx,
                "SELECT id, experiment_key, name, description, status, salt, variants, traffic_percentage,
                        started_at, ended_at, created_at, updated_at
                FROM experiments
                WHERE experiment_key = {key}"
            )
            .select_one_as::<ExperimentRow>()
            .await
            .map_err(|error| flags_to_laravel(db_error(&error)))?
            .ok_or_else(|| {
                flags_to_laravel(FlagsError::NotFound(format!("experiment `{key}`")))
            })?;
            let experiment_id = row.id;

            let exposure_rows = db::query!(
                tx,
                "SELECT variant_key,
                        COUNT(*)::bigint AS unique_exposures,
                        COALESCE(SUM(exposure_count), 0)::bigint AS total_exposures
                FROM experiment_exposures
                WHERE experiment_id = {experiment_id}
                GROUP BY variant_key
                ORDER BY variant_key ASC"
            )
            .select_as::<ExposureAggRow>()
            .await
            .map_err(|error| flags_to_laravel(db_error(&error)))?;

            let outcome_rows = db::query!(
                tx,
                "SELECT variant_key,
                        outcome_key,
                        COUNT(*)::bigint AS total_outcomes,
                        COUNT(DISTINCT (subject_type, subject_key))::bigint AS unique_converted_subjects,
                        SUM(value) AS sum_value,
                        AVG(value) AS avg_value
                FROM experiment_outcomes
                WHERE experiment_id = {experiment_id}
                GROUP BY variant_key, outcome_key
                ORDER BY variant_key ASC, outcome_key ASC"
            )
            .select_as::<OutcomeAggRow>()
            .await
            .map_err(|error| flags_to_laravel(db_error(&error)))?;

            Ok((row, exposure_rows, outcome_rows))
        })
        .await
        .map_err(|error| recover_transaction_error(&error))?;
        let (row, exposure_rows, outcome_rows) = fetched;
        let variants = parse_variants(&row.variants)?;
        let status = ExperimentStatus::parse(&row.status).ok_or_else(|| {
            FlagsError::Database(format!("invalid experiment status `{}`", row.status))
        })?;

        let mut exposure_by_variant: BTreeMap<String, (i64, i64)> = BTreeMap::new();
        let mut total_unique_exposures = 0_i64;
        let mut total_exposures = 0_i64;
        for exposure in &exposure_rows {
            exposure_by_variant.insert(
                exposure.variant_key.clone(),
                (exposure.unique_exposures, exposure.total_exposures),
            );
            total_unique_exposures += exposure.unique_exposures;
            total_exposures += exposure.total_exposures;
        }

        let mut outcomes_by_variant: BTreeMap<String, Vec<&OutcomeAggRow>> = BTreeMap::new();
        for outcome in &outcome_rows {
            outcomes_by_variant
                .entry(outcome.variant_key.clone())
                .or_default()
                .push(outcome);
        }

        let mut variant_results = Vec::with_capacity(variants.len());
        for variant in variants {
            let (unique_exposures, exposures_total) = exposure_by_variant
                .get(&variant.key)
                .copied()
                .unwrap_or((0, 0));
            let outcomes = outcomes_by_variant
                .get(&variant.key)
                .map(|rows| {
                    rows.iter()
                        .map(|outcome| OutcomeMetricsDto {
                            outcome_key: outcome.outcome_key.clone(),
                            total_outcomes: outcome.total_outcomes,
                            unique_converted_subjects: outcome.unique_converted_subjects,
                            conversion_rate: if unique_exposures > 0 {
                                outcome.unique_converted_subjects as f64
                                    / unique_exposures as f64
                            } else {
                                0.0
                            },
                            sum_value: outcome.sum_value.filter(|value| value.is_finite()),
                            avg_value: outcome.avg_value.filter(|value| value.is_finite()),
                        })
                        .collect()
                })
                .unwrap_or_default();
            variant_results.push(VariantResultsDto {
                variant_key: variant.key,
                label: variant.label,
                weight: variant.weight,
                unique_exposures,
                total_exposures: exposures_total,
                outcomes,
            });
        }

        Ok(ExperimentResultsDto {
            experiment_key: experiment_key.to_owned(),
            status,
            total_unique_exposures,
            total_exposures,
            variants: variant_results,
        })
    }
}

#[async_trait]
impl ReleaseGate for FlagsService {
    async fn is_released(
        &self,
        flag_key: &str,
        scope: &ReleaseScope,
    ) -> Result<bool, ControlError> {
        self.is_released_inner(flag_key, scope)
            .await
            .map_err(ControlError::from)
    }
}

#[async_trait]
impl ExperimentAssigner for FlagsService {
    async fn assign(
        &self,
        experiment_key: &str,
        subject: &ExperimentSubject,
    ) -> Result<Option<ExperimentAssignment>, ControlError> {
        self.assign_inner(experiment_key, subject)
            .await
            .map_err(ControlError::from)
    }

    async fn record_exposure(&self, assignment: &ExperimentAssignment) -> Result<(), ControlError> {
        self.record_exposure_inner(assignment)
            .await
            .map_err(ControlError::from)
    }

    async fn record_outcome(&self, outcome: &ExperimentOutcome) -> Result<(), ControlError> {
        self.record_outcome_idempotent(outcome, None)
            .await
            .map(|_| ())
            .map_err(ControlError::from)
    }
}

// ---------------------------------------------------------------------------
// Row types and helpers
// ---------------------------------------------------------------------------

#[derive(Debug, db::FromRow)]
struct FeatureFlagRow {
    id: Uuid,
    flag_key: String,
    name: String,
    description: Option<String>,
    enabled: bool,
    rollout_percentage: i16,
    salt: String,
    created_at: jiff::Timestamp,
    updated_at: jiff::Timestamp,
}

#[derive(Debug, db::FromRow)]
struct FlagEvalRow {
    id: Uuid,
    enabled: bool,
    rollout_percentage: i16,
    salt: String,
}

#[derive(Debug, db::FromRow)]
struct FlagRuleRow {
    id: Uuid,
    flag_id: Uuid,
    scope_type: String,
    scope_id: Option<Uuid>,
    enabled: bool,
    rollout_percentage: Option<i16>,
    created_at: jiff::Timestamp,
    updated_at: jiff::Timestamp,
}

#[derive(Debug, db::FromRow)]
struct ExperimentRow {
    id: Uuid,
    experiment_key: String,
    name: String,
    description: Option<String>,
    status: String,
    salt: String,
    variants: Value,
    traffic_percentage: i16,
    started_at: Option<jiff::Timestamp>,
    ended_at: Option<jiff::Timestamp>,
    created_at: jiff::Timestamp,
    updated_at: jiff::Timestamp,
}

#[derive(Debug, db::FromRow)]
struct VariantKeyRow {
    variant_key: String,
}

#[derive(Debug, db::FromRow)]
struct ExposureAggRow {
    variant_key: String,
    unique_exposures: i64,
    total_exposures: i64,
}

#[derive(Debug, db::FromRow)]
struct OutcomeAggRow {
    variant_key: String,
    outcome_key: String,
    total_outcomes: i64,
    unique_converted_subjects: i64,
    sum_value: Option<f64>,
    avg_value: Option<f64>,
}

fn db_error(error: &laravel::Error) -> FlagsError {
    tracing::error!(%error, "flags database error");
    if db::is_foreign_key_violation(error) {
        return FlagsError::NotFound("referenced resource".to_owned());
    }
    FlagsError::Database(error.to_string())
}

fn flags_to_laravel(error: FlagsError) -> laravel::Error {
    laravel::Error::from(error)
}

fn recover_transaction_error(error: &laravel::Error) -> FlagsError {
    error
        .downcast_ref::<FlagsError>()
        .cloned()
        .unwrap_or_else(|| db_error(error))
}

fn require_non_empty(value: &str, label: &str) -> Result<String, FlagsError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        Err(FlagsError::InvalidInput(format!(
            "{label} must not be empty"
        )))
    } else {
        Ok(trimmed.to_owned())
    }
}

fn normalize_optional(value: Option<String>) -> Option<String> {
    value
        .map(|inner| inner.trim().to_owned())
        .filter(|inner| !inner.is_empty())
}

fn validate_percentage(value: u8, label: &str) -> Result<(), FlagsError> {
    if value > 100 {
        Err(FlagsError::InvalidInput(format!(
            "{label} must be between 0 and 100"
        )))
    } else {
        Ok(())
    }
}

async fn load_flag_row(flag_key: &str) -> Result<Option<FeatureFlagRow>, FlagsError> {
    let connection = db::default_connection().map_err(|error| db_error(&error))?;
    load_flag_row_query!(connection, flag_key)
}

async fn load_flag_row_tx(
    tx: &mut db::Transaction<'_>,
    flag_key: &str,
) -> Result<Option<FeatureFlagRow>, FlagsError> {
    load_flag_row_query!(tx, flag_key)
}

async fn load_flag_eval(flag_key: &str) -> Result<Option<FlagEvalRow>, FlagsError> {
    let connection = db::default_connection().map_err(|error| db_error(&error))?;
    load_flag_eval_query!(connection, flag_key)
}

async fn load_flag_eval_tx(
    tx: &mut db::Transaction<'_>,
    flag_key: &str,
) -> Result<Option<FlagEvalRow>, FlagsError> {
    load_flag_eval_query!(tx, flag_key)
}

async fn load_rules_for_flag(flag_id: Uuid) -> Result<Vec<FlagRuleDto>, FlagsError> {
    let connection = db::default_connection().map_err(|error| db_error(&error))?;
    let rows = load_flag_rules_query!(connection, flag_id)?;
    rows.iter().map(rule_row_to_dto).collect()
}

async fn load_rules_for_flag_tx(
    tx: &mut db::Transaction<'_>,
    flag_id: Uuid,
) -> Result<Vec<FlagRuleDto>, FlagsError> {
    let rows = load_flag_rules_query!(tx, flag_id)?;
    rows.iter().map(rule_row_to_dto).collect()
}

/// Load one flag with its rules inside `tx`.
async fn get_flag_in_tx(
    tx: &mut db::Transaction<'_>,
    flag_key: &str,
) -> Result<FeatureFlagDto, FlagsError> {
    validate_slug(flag_key, "flag_key")?;
    let row = load_flag_row_tx(tx, flag_key)
        .await?
        .ok_or_else(|| FlagsError::NotFound(format!("flag `{flag_key}`")))?;
    let flag_id = row.id;
    let rules = load_rules_for_flag_tx(tx, flag_id).await?;
    flag_row_to_dto(row, rules)
}

async fn load_rule(
    flag_id: Uuid,
    scope_type: FlagScopeType,
    scope_id: Option<Uuid>,
) -> Result<Option<FlagRuleRow>, FlagsError> {
    let scope_type = scope_type.as_str().to_owned();
    db::query!(
        "SELECT id, flag_id, scope_type, scope_id, enabled, rollout_percentage, created_at, updated_at
        FROM flag_rules
        WHERE flag_id = {flag_id}
          AND scope_type = {scope_type}
          AND scope_id IS NOT DISTINCT FROM {scope_id}
        LIMIT 1"
    )
    .select_one_as::<FlagRuleRow>()
    .await
    .map_err(|error| db_error(&error))
}

async fn load_exposure_variant(
    experiment_id: Uuid,
    subject_type: &str,
    subject_key: &str,
) -> Result<Option<String>, FlagsError> {
    let subject_type = subject_type.to_owned();
    let subject_key = subject_key.to_owned();
    db::query!(
        "SELECT variant_key
        FROM experiment_exposures
        WHERE experiment_id = {experiment_id}
          AND subject_type = {subject_type}
          AND subject_key = {subject_key}
        LIMIT 1"
    )
    .scalar::<String>()
    .await
    .map_err(|error| db_error(&error))
}

async fn load_experiment_row(
    experiment_key: &str,
) -> Result<Option<ExperimentRow>, FlagsError> {
    let connection = db::default_connection().map_err(|error| db_error(&error))?;
    load_experiment_row_query!(connection, experiment_key)
}

async fn load_experiment_row_tx(
    tx: &mut db::Transaction<'_>,
    experiment_key: &str,
) -> Result<Option<ExperimentRow>, FlagsError> {
    load_experiment_row_query!(tx, experiment_key)
}

fn flag_row_to_dto(
    row: FeatureFlagRow,
    rules: Vec<FlagRuleDto>,
) -> Result<FeatureFlagDto, FlagsError> {
    let rollout_percentage = u8::try_from(row.rollout_percentage).map_err(|_| {
        FlagsError::Database("invalid flag rollout_percentage".to_owned())
    })?;
    Ok(FeatureFlagDto {
        id: row.id,
        flag_key: row.flag_key,
        name: row.name,
        description: row.description,
        enabled: row.enabled,
        rollout_percentage,
        salt: row.salt,
        rules,
        created_at: IsoDateTime::from_timestamp(row.created_at),
        updated_at: IsoDateTime::from_timestamp(row.updated_at),
    })
}

fn rule_row_to_dto(row: &FlagRuleRow) -> Result<FlagRuleDto, FlagsError> {
    let scope_type = FlagScopeType::parse(&row.scope_type).ok_or_else(|| {
        FlagsError::Database(format!("invalid rule scope_type `{}`", row.scope_type))
    })?;
    let rollout_percentage = row
        .rollout_percentage
        .map(|value| {
            u8::try_from(value).map_err(|_| {
                FlagsError::Database("invalid rule rollout_percentage".to_owned())
            })
        })
        .transpose()?;
    Ok(FlagRuleDto {
        id: row.id,
        flag_id: row.flag_id,
        scope_type,
        scope_id: row.scope_id,
        enabled: row.enabled,
        rollout_percentage,
        created_at: IsoDateTime::from_timestamp(row.created_at),
        updated_at: IsoDateTime::from_timestamp(row.updated_at),
    })
}

fn experiment_row_to_dto(row: ExperimentRow) -> Result<ExperimentDto, FlagsError> {
    let status = ExperimentStatus::parse(&row.status).ok_or_else(|| {
        FlagsError::Database(format!("invalid experiment status `{}`", row.status))
    })?;
    let variants = parse_variants(&row.variants)?;
    let traffic_percentage = u8::try_from(row.traffic_percentage).map_err(|_| {
        FlagsError::Database("invalid experiment traffic_percentage".to_owned())
    })?;
    Ok(ExperimentDto {
        id: row.id,
        experiment_key: row.experiment_key,
        name: row.name,
        description: row.description,
        status,
        salt: row.salt,
        variants,
        traffic_percentage,
        started_at: row.started_at.map(IsoDateTime::from_timestamp),
        ended_at: row.ended_at.map(IsoDateTime::from_timestamp),
        created_at: IsoDateTime::from_timestamp(row.created_at),
        updated_at: IsoDateTime::from_timestamp(row.updated_at),
    })
}

fn parse_variants(value: &Value) -> Result<Vec<ExperimentVariant>, FlagsError> {
    serde_json::from_value::<Vec<ExperimentVariant>>(value.clone()).map_err(|error| {
        FlagsError::Database(format!("invalid experiment variants: {error}"))
    })
}

fn evaluate_rule(
    rule: &FlagRuleRow,
    salt: &str,
    flag_key: &str,
    subject: &str,
) -> Result<bool, FlagsError> {
    match rule.rollout_percentage {
        None => Ok(rule.enabled),
        Some(percentage) => {
            let percentage = u8::try_from(percentage).map_err(|_| {
                FlagsError::Database("invalid rule rollout_percentage".to_owned())
            })?;
            let bucket = sha256_bucket_10_000(FLAG_ROLLOUT_DOMAIN, salt, flag_key, subject);
            Ok(rule.enabled && is_in_rollout(bucket, percentage))
        }
    }
}

fn evaluate_baseline(
    flag: &FlagEvalRow,
    flag_key: &str,
    subject: &str,
) -> Result<bool, FlagsError> {
    let percentage = u8::try_from(flag.rollout_percentage).map_err(|_| {
        FlagsError::Database("invalid flag rollout_percentage".to_owned())
    })?;
    let bucket = sha256_bucket_10_000(FLAG_ROLLOUT_DOMAIN, &flag.salt, flag_key, subject);
    Ok(flag.enabled && is_in_rollout(bucket, percentage))
}
