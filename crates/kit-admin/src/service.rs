//! Platform administration service: guarded reads, flag/experiment mutations,
//! and audit emission.
//!
//! Every public method starts with
//! [`require_platform_admin`](crate::authz::require_platform_admin), so the
//! HTTP layer cannot become the only line of defence. Reads that cross tenant
//! row level security boundaries go through
//! [`with_platform_admin_tx`](crate::db::with_platform_admin_tx); the helpers
//! it calls fail closed without the `app.platform_admin` GUC.

use kit_core::extensions::AuditRegistry;
use kit_core::i18n::IsoDateTime;
use kit_core::tenancy::{AccountId, ActorContext, UserId};
use kit_flags::{
    CreateExperimentInput, CreateFlagInput, ExperimentDto, ExperimentResultsDto, FeatureFlagDto,
    FlagScopeType, FlagsService, UpdateExperimentInput, UpdateFlagInput, UpsertFlagRuleInput,
};
use laravel::db;
use serde_json::{Value, json};
use uuid::Uuid;

use crate::audit::{
    admin_audit_event, dispatch_secondary_hooks, emit_admin_audit, insert_audit_event_tx,
    scrub_secret_string,
};
use crate::authz::{
    PERM_ACCOUNTS_READ, PERM_ADMIN_ACCESS, PERM_AUDIT_READ, PERM_BILLING_MANAGE, PERM_BILLING_READ,
    PERM_FLAGS_MANAGE, PERM_FLAGS_READ, PERM_JOBS_READ, PERM_USERS_MANAGE, PERM_USERS_READ,
    require_platform_admin,
};
use crate::db::with_platform_admin_tx;
use crate::dto::{
    AccountsFilter, AdminAccountDto, AdminAccountsPageProps, AdminAuditPageProps,
    AdminBillingPageProps, AdminDashboardPageProps, AdminFailedJobDto, AdminFlagsPageProps,
    AdminJobDto, AdminJobsPageProps, AdminPaymentDto, AdminSubscriptionDto, AdminUserDetailDto,
    AdminUserDetailPageProps, AdminUserDto, AdminUsersPageProps, AuditEventDto, AuditFilter,
    BillingFilter, FlagEvaluationDto, JobsFilter, PaginationMeta, UsersFilter,
};
use crate::error::AdminError;

/// Maximum accepted length for a billing audit note.
const MAX_AUDIT_NOTE_LEN: usize = 2_000;

/// Rollout bucketing domain, kept identical to `kit-flags`
/// `FLAG_ROLLOUT_DOMAIN` so an evaluation here matches
/// [`FlagsService::evaluate_for_context`].
const FLAG_ROLLOUT_DOMAIN: &str = "flag_rollout";

/// Maximum accepted length for a billing audit note's subject.
pub const MAX_AUDIT_SUBJECT_LEN: usize = 200;

/// Platform administration service.
#[derive(Debug, Clone)]
pub struct AdminService {
    flags: FlagsService,
    audit: Option<AuditRegistry>,
}

impl AdminService {
    /// Create a service from the flags service and an optional audit registry.
    ///
    /// When `audit` is `None`, mutations still persist their audit event
    /// directly through
    /// [`PostgresAuditHook`](crate::audit::PostgresAuditHook); an admin
    /// mutation is never silently unaudited.
    #[must_use]
    pub fn new(flags: FlagsService, audit: Option<AuditRegistry>) -> Self {
        Self { flags, audit }
    }

    /// The wrapped flags service.
    #[must_use]
    pub fn flags(&self) -> &FlagsService {
        &self.flags
    }

    // -----------------------------------------------------------------
    // Dashboard
    // -----------------------------------------------------------------

    /// Build the `Admin/Dashboard` props.
    ///
    /// # Errors
    ///
    /// Returns [`AdminError::Unauthenticated`], [`AdminError::Forbidden`], or
    /// [`AdminError::Database`].
    pub async fn dashboard(
        &self,
        actor: &ActorContext,
    ) -> Result<AdminDashboardPageProps, AdminError> {
        require_platform_admin(actor, PERM_ADMIN_ACCESS)?;

        let (counts, recent) = with_platform_admin_tx(actor, async |tx| {
            let counts = db::query!(tx, "SELECT * FROM kit_admin_dashboard_counts()")
                .select_one_as::<CountsRow>()
                .await
                .map_err(|error| AdminError::from_db_error(&error))?
                .unwrap_or_default();
            // No `count(*) OVER ()`: the dashboard shows a fixed preview and
            // never paginates, so the window function only cost a full scan.
            let recent = db::query!(
                tx,
                "SELECT id, account_id, actor_id, action, target_type, target_id, metadata,
                        occurred_at
                FROM kit_audit_events
                ORDER BY occurred_at DESC, id DESC
                LIMIT 10"
            )
            .select_as::<RecentAuditRow>()
            .await
            .map_err(|error| AdminError::from_db_error(&error))?;
            Ok((counts, recent))
        })
        .await?;

        Ok(AdminDashboardPageProps {
            users_count: counts.users_count,
            accounts_count: counts.accounts_count,
            active_subscriptions_count: counts.active_subscriptions_count,
            pending_jobs_count: counts.pending_jobs_count,
            failed_jobs_count: counts.failed_jobs_count,
            audit_events_count: counts.audit_events_count,
            flags_count: counts.flags_count,
            experiments_count: counts.experiments_count,
            billing_available: counts.billing_available,
            jobs_available: counts.jobs_available,
            failed_jobs_available: counts.failed_jobs_available,
            recent_audit_events: recent.into_iter().map(AuditEventDto::from).collect(),        })
    }

    // -----------------------------------------------------------------
    // Users
    // -----------------------------------------------------------------

    /// List users matching `filter`.
    ///
    /// # Errors
    ///
    /// Returns [`AdminError::Unauthenticated`], [`AdminError::Forbidden`], or
    /// [`AdminError::Database`].
    pub async fn list_users(
        &self,
        actor: &ActorContext,
        filter: &UsersFilter,
    ) -> Result<AdminUsersPageProps, AdminError> {
        require_platform_admin(actor, PERM_USERS_READ)?;

        let pagination = filter.pagination();
        let search = filter.normalized_search();
        let admin_only = filter.admin_only;
        let limit = pagination.limit();
        let offset = pagination.offset_i32();

        let (rows, total) = with_platform_admin_tx(actor, async |tx| {
            let rows = list_users_tx(tx, search.as_deref(), admin_only, limit, offset).await?;
            let mut total = rows.first().map_or(0, |row| row.total_count);
            if rows.is_empty() && offset > 0 {
                // An out-of-range tail page returns no rows, so the window
                // count is unavailable: ask the same helper for page 1.
                total = list_users_tx(tx, search.as_deref(), admin_only, 1, 0)
                    .await?
                    .first()
                    .map_or(0, |row| row.total_count);
            }
            Ok((rows, total))
        })
        .await?;

        let users: Vec<AdminUserDto> = rows.into_iter().map(AdminUserDto::from).collect();

        Ok(AdminUsersPageProps {
            users,
            pagination: pagination.meta(total),
            search,
            admin_only,
        })
    }

    /// Read one user.
    ///
    /// # Errors
    ///
    /// Returns [`AdminError::NotFound`] when the user does not exist, plus the
    /// usual authorization and database failures.
    pub async fn get_user(
        &self,
        actor: &ActorContext,
        user_id: UserId,
    ) -> Result<AdminUserDetailPageProps, AdminError> {
        require_platform_admin(actor, PERM_USERS_READ)?;

        let target = user_id.as_uuid();
        let row = with_platform_admin_tx(actor, async |tx| {
            db::query!(tx, "SELECT * FROM kit_admin_get_user({target})")
                .select_one_as::<UserDetailRow>()
                .await
                .map_err(|error| AdminError::from_db_error(&error))
        })
        .await?;

        let row = row.ok_or_else(|| AdminError::NotFound(format!("user `{user_id}`")))?;
        Ok(AdminUserDetailPageProps {
            user: AdminUserDetailDto::from(row),
        })
    }

    /// Promote or demote a platform administrator.
    ///
    /// Refuses to demote the last remaining active platform administrator and
    /// refuses to promote an anonymized user. The `users` update and its audit
    /// row commit in one transaction, and the target row is locked with
    /// `FOR UPDATE` so two concurrent demotions cannot both observe two active
    /// administrators.
    ///
    /// # Errors
    ///
    /// Returns [`AdminError::InvalidInput`] when the host schema has no
    /// `users.is_platform_admin` column, [`AdminError::NotFound`] for an
    /// unknown user, [`AdminError::Conflict`] for the last-admin demotion or an
    /// anonymized promotion, plus the usual authorization, database, and audit
    /// failures.
    pub async fn set_platform_admin(
        &self,
        actor: &ActorContext,
        user_id: UserId,
        is_platform_admin: bool,
    ) -> Result<AdminUserDetailDto, AdminError> {
        let actor_id = require_platform_admin(actor, PERM_USERS_MANAGE)?;
        let target = user_id.as_uuid();

        let event = with_platform_admin_tx(actor, async |tx| {
            if !users_column_exists_tx(tx, "is_platform_admin").await? {
                return Err(AdminError::InvalidInput(
                    "users.is_platform_admin is not available".to_owned(),
                ));
            }
            let has_anonymized = users_column_exists_tx(tx, "anonymized_at").await?;
            let has_updated_at = users_column_exists_tx(tx, "updated_at").await?;

            // Lock the target row first, so its current admin state cannot move
            // under us, and so a promotion cannot race an anonymization.
            let locked = if has_anonymized {
                db::query!(
                    tx,
                    "SELECT is_platform_admin, anonymized_at
                    FROM users
                    WHERE id = {target}
                    FOR UPDATE"
                )
                .select_one_as::<TargetAdminRow>()
                .await
            } else {
                db::query!(
                    tx,
                    "SELECT is_platform_admin, NULL::timestamptz AS anonymized_at
                    FROM users
                    WHERE id = {target}
                    FOR UPDATE"
                )
                .select_one_as::<TargetAdminRow>()
                .await
            }
            .map_err(|error| AdminError::from_db_error(&error))?;
            let Some(locked) = locked else {
                return Err(AdminError::NotFound(format!("user `{user_id}`")));
            };
            if is_platform_admin && locked.anonymized_at.is_some() {
                return Err(AdminError::Conflict(
                    "refusing to promote an anonymized user to platform administrator".to_owned(),
                ));
            }

            let admins = if has_anonymized {
                db::query!(
                    tx,
                    "SELECT id FROM users
                    WHERE is_platform_admin = TRUE AND anonymized_at IS NULL
                    ORDER BY id
                    FOR UPDATE"
                )
                .select_as::<Uuid>()
                .await
            } else {
                db::query!(
                    tx,
                    "SELECT id FROM users WHERE is_platform_admin = TRUE ORDER BY id FOR UPDATE"
                )
                .select_as::<Uuid>()
                .await
            }
            .map_err(|error| AdminError::from_db_error(&error))?;

            if locked.is_platform_admin && !is_platform_admin && admins.len() <= 1 {
                return Err(AdminError::Conflict(
                    "refusing to demote the last active platform administrator".to_owned(),
                ));
            }

            let updated = if has_updated_at {
                db::query!(
                    tx,
                    "UPDATE users SET is_platform_admin = {is_platform_admin}, updated_at = now()
                    WHERE id = {target}
                    RETURNING id"
                )
                .scalar::<Uuid>()
                .await
            } else {
                db::query!(
                    tx,
                    "UPDATE users SET is_platform_admin = {is_platform_admin}
                    WHERE id = {target}
                    RETURNING id"
                )
                .scalar::<Uuid>()
                .await
            }
            .map_err(|error| AdminError::from_db_error(&error))?;
            if updated != Some(target) {
                return Err(AdminError::Database(format!(
                    "expected to update exactly one user row for `{user_id}`"
                )));
            }

            let event = admin_audit_event(
                actor_id,
                None,
                "admin.user.platform_admin_updated",
                "user",
                Some(&user_id.to_string()),
                json!({
                    "userId": user_id.to_string(),
                    "isPlatformAdmin": is_platform_admin,
                    "previousIsPlatformAdmin": locked.is_platform_admin,
                }),
            );
            insert_audit_event_tx(tx, &event).await?;
            Ok(event)
        })
        .await?;

        dispatch_secondary_hooks(self.audit.as_ref(), &event).await;
        self.get_user(actor, user_id).await.map(|props| props.user)
    }

    // -----------------------------------------------------------------
    // Accounts
    // -----------------------------------------------------------------

    /// List accounts matching `filter`.
    ///
    /// # Errors
    ///
    /// Returns [`AdminError::Unauthenticated`], [`AdminError::Forbidden`], or
    /// [`AdminError::Database`].
    pub async fn list_accounts(
        &self,
        actor: &ActorContext,
        filter: &AccountsFilter,
    ) -> Result<AdminAccountsPageProps, AdminError> {
        require_platform_admin(actor, PERM_ACCOUNTS_READ)?;

        let pagination = filter.pagination();
        let search = filter.normalized_search();
        let kind = filter.normalized_kind();
        let limit = pagination.limit();
        let offset = pagination.offset_i32();

        let (rows, total) = with_platform_admin_tx(actor, async |tx| {
            let rows =
                list_accounts_tx(tx, search.as_deref(), kind.as_deref(), limit, offset).await?;
            let mut total = rows.first().map_or(0, |row| row.total_count);
            if rows.is_empty() && offset > 0 {
                total = list_accounts_tx(tx, search.as_deref(), kind.as_deref(), 1, 0)
                    .await?
                    .first()
                    .map_or(0, |row| row.total_count);
            }
            Ok((rows, total))
        })
        .await?;

        let accounts: Vec<AdminAccountDto> = rows.into_iter().map(AdminAccountDto::from).collect();

        Ok(AdminAccountsPageProps {
            accounts,
            pagination: pagination.meta(total),
            search,
            kind,
        })
    }

    // -----------------------------------------------------------------
    // Billing
    // -----------------------------------------------------------------

    /// Build the `Admin/Billing` props.
    ///
    /// # Errors
    ///
    /// Returns [`AdminError::Unauthenticated`], [`AdminError::Forbidden`], or
    /// [`AdminError::Database`].
    pub async fn billing_overview(
        &self,
        actor: &ActorContext,
        filter: &BillingFilter,
    ) -> Result<AdminBillingPageProps, AdminError> {
        require_platform_admin(actor, PERM_BILLING_READ)?;

        let pagination = filter.pagination();
        let status = filter.normalized_status();
        let provider = filter.normalized_provider();
        let limit = pagination.limit();
        let offset = pagination.offset_i32();

        let (available, subscriptions, subscriptions_total, payments, payments_total) =
            with_platform_admin_tx(actor, async |tx| {
                let available = table_exists_tx(tx, "public.billing_subscriptions").await?
                    && table_exists_tx(tx, "public.billing_payments").await?;
                let subscriptions =
                    list_subscriptions_tx(tx, status.as_deref(), provider.as_deref(), limit, offset)
                        .await?;
                let mut subscriptions_total =
                    subscriptions.first().map_or(0, |row| row.total_count);
                if subscriptions.is_empty() && offset > 0 {
                    subscriptions_total =
                        list_subscriptions_tx(tx, status.as_deref(), provider.as_deref(), 1, 0)
                            .await?
                            .first()
                            .map_or(0, |row| row.total_count);
                }
                let payments =
                    list_payments_tx(tx, status.as_deref(), provider.as_deref(), limit, offset)
                        .await?;
                let mut payments_total = payments.first().map_or(0, |row| row.total_count);
                if payments.is_empty() && offset > 0 {
                    payments_total =
                        list_payments_tx(tx, status.as_deref(), provider.as_deref(), 1, 0)
                            .await?
                            .first()
                            .map_or(0, |row| row.total_count);
                }
                Ok((
                    available,
                    subscriptions,
                    subscriptions_total,
                    payments,
                    payments_total,
                ))
            })
            .await?;

        Ok(AdminBillingPageProps {
            available,
            subscriptions: subscriptions
                .into_iter()
                .map(AdminSubscriptionDto::from)
                .collect(),
            payments: payments.into_iter().map(AdminPaymentDto::from).collect(),
            subscriptions_pagination: pagination.meta(subscriptions_total),
            payments_pagination: pagination.meta(payments_total),
            status_filter: status,
            provider_filter: provider,
        })
    }

    /// Record a platform-administrator note about a billing account.
    ///
    /// Writes only to the append-only audit store; billing tables are never
    /// mutated by this method. Requires [`PERM_BILLING_MANAGE`], so a
    /// read-only billing auditor (`admin.billing.read`) can never append to
    /// any table.
    ///
    /// # Errors
    ///
    /// Returns [`AdminError::Forbidden`] without
    /// [`PERM_BILLING_MANAGE`], [`AdminError::InvalidInput`] for a blank or
    /// over-long subject or a blank or over-long note, plus the usual
    /// authorization and audit failures.
    pub async fn record_billing_audit_note(
        &self,
        actor: &ActorContext,
        account_id: AccountId,
        subject: &str,
        note: &str,
    ) -> Result<(), AdminError> {
        let actor_id = require_platform_admin(actor, PERM_BILLING_MANAGE)?;

        let subject = subject.trim();
        let note = note.trim();
        if subject.is_empty() {
            return Err(AdminError::InvalidInput("subject is required".to_owned()));
        }
        if subject.chars().count() > MAX_AUDIT_SUBJECT_LEN {
            return Err(AdminError::InvalidInput(format!(
                "subject must be at most {MAX_AUDIT_SUBJECT_LEN} characters"
            )));
        }
        if note.is_empty() {
            return Err(AdminError::InvalidInput("note is required".to_owned()));
        }
        if note.chars().count() > MAX_AUDIT_NOTE_LEN {
            return Err(AdminError::InvalidInput(format!(
                "note must be at most {MAX_AUDIT_NOTE_LEN} characters"
            )));
        }

        // No domain row changes here, so the audit row is the whole write; it
        // still goes through every registered hook.
        emit_admin_audit(
            self.audit.as_ref(),
            actor_id,
            Some(account_id),
            "admin.billing.note_recorded",
            "account",
            Some(&account_id.to_string()),
            json!({
                "accountId": account_id.to_string(),
                "subject": subject,
                "note": note,
            }),
        )
        .await
    }

    // -----------------------------------------------------------------
    // Flags
    // -----------------------------------------------------------------

    /// List every feature flag.
    ///
    /// # Errors
    ///
    /// Returns the usual authorization failures or [`AdminError::Flags`].
    pub async fn list_flags(
        &self,
        actor: &ActorContext,
    ) -> Result<Vec<FeatureFlagDto>, AdminError> {
        require_platform_admin(actor, PERM_FLAGS_READ)?;
        Ok(self.flags.list_flags().await?)
    }

    /// List every experiment.
    ///
    /// # Errors
    ///
    /// Returns the usual authorization failures or [`AdminError::Flags`].
    pub async fn list_experiments(&self, actor: &ActorContext) -> Result<Vec<ExperimentDto>, AdminError> {
        require_platform_admin(actor, PERM_FLAGS_READ)?;
        Ok(self.flags.list_experiments().await?)
    }

    /// Aggregate results for one experiment.
    ///
    /// # Errors
    ///
    /// Returns the usual authorization failures or [`AdminError::Flags`].
    pub async fn experiment_results(
        &self,
        actor: &ActorContext,
        experiment_key: &str,
    ) -> Result<ExperimentResultsDto, AdminError> {
        require_platform_admin(actor, PERM_FLAGS_READ)?;
        Ok(self.flags.experiment_results(experiment_key).await?)
    }

    /// Build the `Admin/Flags` props.
    ///
    /// # Errors
    ///
    /// Returns the usual authorization failures or [`AdminError::Flags`].
    pub async fn flags_page(
        &self,
        actor: &ActorContext,
    ) -> Result<AdminFlagsPageProps, AdminError> {
        let flags = self.list_flags(actor).await?;
        let experiments = self.list_experiments(actor).await?;
        let mut results = Vec::with_capacity(experiments.len());
        for experiment in &experiments {
            match self.flags.experiment_results(&experiment.experiment_key).await {
                Ok(result) => results.push(result),
                Err(error) => tracing::warn!(
                    experiment_key = %experiment.experiment_key,
                    %error,
                    "admin flags page: experiment results unavailable"
                ),
            }
        }
        Ok(AdminFlagsPageProps {
            flags,
            experiments,
            results,
        })
    }

    /// Evaluate one feature flag for an explicit or active subject.
    ///
    /// The returned `enabled` is guaranteed identical to
    /// [`FlagsService::evaluate_for_context`] for the same subject; the extra
    /// fields explain which rule won and which rollout bucket was drawn.
    ///
    /// # Errors
    ///
    /// Returns [`AdminError::Unauthenticated`] or [`AdminError::Forbidden`]
    /// for a non-platform-admin actor, [`AdminError::Flags`] for an invalid
    /// key, and [`AdminError::Flags`] when the flags store fails.
    pub async fn evaluate_flag(
        &self,
        actor: &ActorContext,
        flag_key: &str,
        account_id: Option<AccountId>,
        user_id: Option<UserId>,
    ) -> Result<FlagEvaluationDto, AdminError> {
        require_platform_admin(actor, PERM_FLAGS_READ)?;
        kit_flags::validate_slug(flag_key, "flag_key")?;
        let flag = match self.flags.get_flag(flag_key).await {
            Ok(flag) => flag,
            Err(kit_flags::FlagsError::NotFound(_)) => {
                return Ok(FlagEvaluationDto {
                    flag_key: flag_key.to_owned(),
                    enabled: false,
                    reason: "flag_not_found".to_owned(),
                    rollout_percentage: 0,
                    bucket: None,
                    matched_rule_scope: None,
                });
            }
            Err(error) => return Err(error.into()),
        };

        let subject = if let Some(user) = user_id {
            format!("user:{user}")
        } else if let Some(account) = account_id {
            format!("account:{account}")
        } else {
            "global".to_owned()
        };
        let bucket = kit_flags::sha256_bucket_10_000(
            FLAG_ROLLOUT_DOMAIN,
            &flag.salt,
            &flag.flag_key,
            &subject,
        );

        let user_uuid = user_id.map(|user| user.as_uuid());
        let account_uuid = account_id.map(|account| account.as_uuid());
        let matched_rule = flag
            .rules
            .iter()
            .find(|rule| {
                rule.scope_type == FlagScopeType::User
                    && user_uuid.is_some()
                    && rule.scope_id == user_uuid
            })
            .or_else(|| {
                flag.rules.iter().find(|rule| {
                    rule.scope_type == FlagScopeType::Account
                        && account_uuid.is_some()
                        && rule.scope_id == account_uuid
                })
            })
            .or_else(|| {
                flag.rules.iter().find(|rule| {
                    rule.scope_type == FlagScopeType::Global && rule.scope_id.is_none()
                })
            });

        let (enabled, reason, rollout_percentage, matched_rule_scope) = match matched_rule {
            Some(rule) => {
                let scope = rule.scope_type.as_str().to_owned();
                match rule.rollout_percentage {
                    None => {
                        if rule.enabled {
                            (true, "rule_enabled", 100, Some(scope))
                        } else {
                            (false, "rule_disabled", 0, Some(scope))
                        }
                    }
                    Some(percentage) => {
                        if !rule.enabled {
                            (false, "rule_disabled", percentage, Some(scope))
                        } else if kit_flags::is_in_rollout(bucket, percentage) {
                            (true, "rule_rollout_match", percentage, Some(scope))
                        } else {
                            (false, "rule_rollout_miss", percentage, Some(scope))
                        }
                    }
                }
            }
            None => {
                if !flag.enabled {
                    (false, "baseline_disabled", flag.rollout_percentage, None)
                } else if kit_flags::is_in_rollout(bucket, flag.rollout_percentage) {
                    (
                        true,
                        "baseline_rollout_match",
                        flag.rollout_percentage,
                        None,
                    )
                } else {
                    (false, "baseline_rollout_miss", flag.rollout_percentage, None)
                }
            }
        };

        Ok(FlagEvaluationDto {
            flag_key: flag.flag_key,
            enabled,
            reason: reason.to_owned(),
            rollout_percentage,
            bucket: Some(bucket),
            matched_rule_scope,
        })
    }

    /// Create a feature flag.
    ///
    /// The flag row and its audit row commit in one transaction.
    ///
    /// # Errors
    ///
    /// Returns the usual authorization failures, [`AdminError::Flags`], or
    /// [`AdminError::Database`].
    pub async fn create_flag(
        &self,
        actor: &ActorContext,
        input: CreateFlagInput,
    ) -> Result<FeatureFlagDto, AdminError> {
        let actor_id = require_platform_admin(actor, PERM_FLAGS_MANAGE)?;
        let (flag, event) = with_platform_admin_tx(actor, async |tx| {
            let flag = self.flags.create_flag_in_tx(tx, input).await?;
            let event = admin_audit_event(
                actor_id,
                None,
                "admin.flag.created",
                "feature_flag",
                Some(&flag.flag_key),
                json!({ "flagKey": flag.flag_key, "enabled": flag.enabled }),
            );
            insert_audit_event_tx(tx, &event).await?;
            Ok((flag, event))
        })
        .await?;
        dispatch_secondary_hooks(self.audit.as_ref(), &event).await;
        Ok(flag)
    }

    /// Patch a feature flag.
    ///
    /// The flag row and its audit row commit in one transaction.
    ///
    /// # Errors
    ///
    /// Returns the usual authorization failures, [`AdminError::Flags`], or
    /// [`AdminError::Database`].
    pub async fn update_flag(
        &self,
        actor: &ActorContext,
        flag_key: &str,
        input: UpdateFlagInput,
    ) -> Result<FeatureFlagDto, AdminError> {
        let actor_id = require_platform_admin(actor, PERM_FLAGS_MANAGE)?;
        let flag_key = flag_key.to_owned();
        let (flag, event) = with_platform_admin_tx(actor, async |tx| {
            let flag = self.flags.update_flag_in_tx(tx, &flag_key, input).await?;
            let event = admin_audit_event(
                actor_id,
                None,
                "admin.flag.updated",
                "feature_flag",
                Some(&flag.flag_key),
                json!({ "flagKey": flag.flag_key, "enabled": flag.enabled }),
            );
            insert_audit_event_tx(tx, &event).await?;
            Ok((flag, event))
        })
        .await?;
        dispatch_secondary_hooks(self.audit.as_ref(), &event).await;
        Ok(flag)
    }

    /// Delete a feature flag.
    ///
    /// The flag row and its audit row commit in one transaction.
    ///
    /// # Errors
    ///
    /// Returns the usual authorization failures, [`AdminError::Flags`], or
    /// [`AdminError::Database`].
    pub async fn delete_flag(&self, actor: &ActorContext, flag_key: &str) -> Result<(), AdminError> {
        let actor_id = require_platform_admin(actor, PERM_FLAGS_MANAGE)?;
        let flag_key = flag_key.to_owned();
        let event = with_platform_admin_tx(actor, async |tx| {
            self.flags.delete_flag_in_tx(tx, &flag_key).await?;
            let event = admin_audit_event(
                actor_id,
                None,
                "admin.flag.deleted",
                "feature_flag",
                Some(&flag_key),
                json!({ "flagKey": flag_key }),
            );
            insert_audit_event_tx(tx, &event).await?;
            Ok(event)
        })
        .await?;
        dispatch_secondary_hooks(self.audit.as_ref(), &event).await;
        Ok(())
    }

    /// Create or replace a flag override rule.
    ///
    /// The rule row and its audit row commit in one transaction.
    ///
    /// # Errors
    ///
    /// Returns the usual authorization failures, [`AdminError::Flags`], or
    /// [`AdminError::Database`].
    pub async fn upsert_flag_rule(
        &self,
        actor: &ActorContext,
        flag_key: &str,
        input: UpsertFlagRuleInput,
    ) -> Result<(), AdminError> {
        let actor_id = require_platform_admin(actor, PERM_FLAGS_MANAGE)?;
        let flag_key = flag_key.to_owned();
        let event = with_platform_admin_tx(actor, async |tx| {
            let rule = self.flags.upsert_flag_rule_in_tx(tx, &flag_key, input).await?;
            let event = admin_audit_event(
                actor_id,
                None,
                "admin.flag.rule_upserted",
                "flag_rule",
                Some(&rule.id.to_string()),
                json!({
                    "flagKey": flag_key,
                    "ruleId": rule.id.to_string(),
                    "scopeType": rule.scope_type.as_str(),
                    "enabled": rule.enabled,
                }),
            );
            insert_audit_event_tx(tx, &event).await?;
            Ok(event)
        })
        .await?;
        dispatch_secondary_hooks(self.audit.as_ref(), &event).await;
        Ok(())
    }

    /// Delete a flag override rule.
    ///
    /// The rule row and its audit row commit in one transaction.
    ///
    /// # Errors
    ///
    /// Returns the usual authorization failures, [`AdminError::Flags`], or
    /// [`AdminError::Database`].
    pub async fn delete_flag_rule(
        &self,
        actor: &ActorContext,
        flag_key: &str,
        rule_id: Uuid,
    ) -> Result<(), AdminError> {
        let actor_id = require_platform_admin(actor, PERM_FLAGS_MANAGE)?;
        let flag_key = flag_key.to_owned();
        let event = with_platform_admin_tx(actor, async |tx| {
            self.flags.delete_flag_rule_in_tx(tx, &flag_key, rule_id).await?;
            let event = admin_audit_event(
                actor_id,
                None,
                "admin.flag.rule_deleted",
                "flag_rule",
                Some(&rule_id.to_string()),
                json!({ "flagKey": flag_key, "ruleId": rule_id.to_string() }),
            );
            insert_audit_event_tx(tx, &event).await?;
            Ok(event)
        })
        .await?;
        dispatch_secondary_hooks(self.audit.as_ref(), &event).await;
        Ok(())
    }

    /// Create an experiment.
    ///
    /// The experiment row and its audit row commit in one transaction.
    ///
    /// # Errors
    ///
    /// Returns the usual authorization failures, [`AdminError::Flags`], or
    /// [`AdminError::Database`].
    pub async fn create_experiment(
        &self,
        actor: &ActorContext,
        input: CreateExperimentInput,
    ) -> Result<ExperimentDto, AdminError> {
        let actor_id = require_platform_admin(actor, PERM_FLAGS_MANAGE)?;
        let (experiment, event) = with_platform_admin_tx(actor, async |tx| {
            let experiment = self.flags.create_experiment_in_tx(tx, input).await?;
            let event = admin_audit_event(
                actor_id,
                None,
                "admin.experiment.created",
                "experiment",
                Some(&experiment.experiment_key),
                json!({
                    "experimentKey": experiment.experiment_key,
                    "status": experiment.status.as_str(),
                }),
            );
            insert_audit_event_tx(tx, &event).await?;
            Ok((experiment, event))
        })
        .await?;
        dispatch_secondary_hooks(self.audit.as_ref(), &event).await;
        Ok(experiment)
    }

    /// Patch an experiment.
    ///
    /// The experiment row and its audit row commit in one transaction.
    ///
    /// # Errors
    ///
    /// Returns the usual authorization failures, [`AdminError::Flags`], or
    /// [`AdminError::Database`].
    pub async fn update_experiment(
        &self,
        actor: &ActorContext,
        experiment_key: &str,
        input: UpdateExperimentInput,
    ) -> Result<ExperimentDto, AdminError> {
        let actor_id = require_platform_admin(actor, PERM_FLAGS_MANAGE)?;
        let experiment_key = experiment_key.to_owned();
        let (experiment, event) = with_platform_admin_tx(actor, async |tx| {
            let experiment = self
                .flags
                .update_experiment_in_tx(tx, &experiment_key, input)
                .await?;
            let event = admin_audit_event(
                actor_id,
                None,
                "admin.experiment.updated",
                "experiment",
                Some(&experiment.experiment_key),
                json!({
                    "experimentKey": experiment.experiment_key,
                    "status": experiment.status.as_str(),
                }),
            );
            insert_audit_event_tx(tx, &event).await?;
            Ok((experiment, event))
        })
        .await?;
        dispatch_secondary_hooks(self.audit.as_ref(), &event).await;
        Ok(experiment)
    }

    /// Delete an experiment.
    ///
    /// The experiment row and its audit row commit in one transaction.
    ///
    /// # Errors
    ///
    /// Returns the usual authorization failures, [`AdminError::Flags`], or
    /// [`AdminError::Database`].
    pub async fn delete_experiment(
        &self,
        actor: &ActorContext,
        experiment_key: &str,
    ) -> Result<(), AdminError> {
        let actor_id = require_platform_admin(actor, PERM_FLAGS_MANAGE)?;
        let experiment_key = experiment_key.to_owned();
        let event = with_platform_admin_tx(actor, async |tx| {
            self.flags
                .delete_experiment_in_tx(tx, &experiment_key)
                .await?;
            let event = admin_audit_event(
                actor_id,
                None,
                "admin.experiment.deleted",
                "experiment",
                Some(&experiment_key),
                json!({ "experimentKey": experiment_key }),
            );
            insert_audit_event_tx(tx, &event).await?;
            Ok(event)
        })
        .await?;
        dispatch_secondary_hooks(self.audit.as_ref(), &event).await;
        Ok(())
    }

    // -----------------------------------------------------------------
    // Audit
    // -----------------------------------------------------------------

    /// Build the `Admin/Audit` props.
    ///
    /// # Errors
    ///
    /// Returns [`AdminError::Unauthenticated`], [`AdminError::Forbidden`], or
    /// [`AdminError::Database`].
    pub async fn audit_page(
        &self,
        actor: &ActorContext,
        filter: &AuditFilter,
    ) -> Result<AdminAuditPageProps, AdminError> {
        require_platform_admin(actor, PERM_AUDIT_READ)?;

        let pagination = filter.pagination();
        let params = AuditQueryParams::from_filter(filter, pagination.limit(), pagination.offset_i32());
        let offset = params.offset;

        let (rows, total) = with_platform_admin_tx(actor, async |tx| {
            let rows = audit_rows_tx(tx, &params).await?;
            let mut total = rows.first().map_or(0, |row| row.total_count);
            if rows.is_empty() && offset > 0 {
                // An out-of-range tail page carries no window count: ask for
                // page 1 to report the true total.
                total = audit_rows_tx(tx, &params.clone().page(1, 0))
                    .await?
                    .first()
                    .map_or(0, |row| row.total_count);
            }
            Ok((rows, total))
        })
        .await?;

        Ok(AdminAuditPageProps {
            events: rows.into_iter().map(AuditEventDto::from).collect(),
            pagination: pagination.meta(total),
            filters: filter.to_dto(),
        })
    }

    // -----------------------------------------------------------------
    // Jobs
    // -----------------------------------------------------------------

    /// Build the `Admin/Jobs` props.
    ///
    /// # Errors
    ///
    /// Returns [`AdminError::Unauthenticated`], [`AdminError::Forbidden`], or
    /// [`AdminError::Database`].
    pub async fn jobs_page(
        &self,
        actor: &ActorContext,
        filter: &JobsFilter,
    ) -> Result<AdminJobsPageProps, AdminError> {
        require_platform_admin(actor, PERM_JOBS_READ)?;

        let pagination = filter.pagination();
        let queue = filter.normalized_queue();
        let limit = pagination.limit();
        let offset = pagination.offset_i32();

        let (jobs_available, failed_jobs_available, jobs, jobs_total, failed_jobs, failed_total) =
            with_platform_admin_tx(actor, async |tx| {
                let jobs_available = table_exists_tx(tx, "public.jobs").await?;
                let failed_jobs_available = table_exists_tx(tx, "public.failed_jobs").await?;
                let jobs = list_jobs_tx(tx, queue.as_deref(), limit, offset).await?;
                let mut jobs_total = jobs.first().map_or(0, |row| row.total_count);
                if jobs.is_empty() && offset > 0 {
                    jobs_total = list_jobs_tx(tx, queue.as_deref(), 1, 0)
                        .await?
                        .first()
                        .map_or(0, |row| row.total_count);
                }
                let failed_jobs = list_failed_jobs_tx(tx, queue.as_deref(), limit, offset).await?;
                let mut failed_total = failed_jobs.first().map_or(0, |row| row.total_count);
                if failed_jobs.is_empty() && offset > 0 {
                    failed_total = list_failed_jobs_tx(tx, queue.as_deref(), 1, 0)
                        .await?
                        .first()
                        .map_or(0, |row| row.total_count);
                }
                Ok((
                    jobs_available,
                    failed_jobs_available,
                    jobs,
                    jobs_total,
                    failed_jobs,
                    failed_total,
                ))
            })
            .await?;

        Ok(AdminJobsPageProps {
            jobs_available,
            failed_jobs_available,
            jobs: jobs.into_iter().map(AdminJobDto::from).collect(),
            failed_jobs: failed_jobs
                .into_iter()
                .map(AdminFailedJobDto::from)
                .collect(),
            jobs_pagination: pagination.meta(jobs_total),
            failed_jobs_pagination: pagination.meta(failed_total),
            queue_filter: queue,
        })
    }

    // -----------------------------------------------------------------
    // Internals
    // -----------------------------------------------------------------
}

// ---------------------------------------------------------------------------
// Transaction-scoped query helpers
//
// Every helper takes the transaction it must run in, so a page can reuse one
// transaction with its `to_regclass` probes instead of opening another.
// ---------------------------------------------------------------------------

/// The filters and window an audit page query needs.
#[derive(Debug, Clone)]
struct AuditQueryParams {
    action: Option<String>,
    target_type: Option<String>,
    target_id: Option<String>,
    actor_id: Option<Uuid>,
    account_id: Option<Uuid>,
    from: Option<jiff::Timestamp>,
    to: Option<jiff::Timestamp>,
    limit: i32,
    offset: i32,
}

impl AuditQueryParams {
    fn from_filter(filter: &AuditFilter, limit: i32, offset: i32) -> Self {
        let trimmed = |value: &Option<String>| {
            value
                .as_deref()
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(ToOwned::to_owned)
        };
        Self {
            action: trimmed(&filter.action),
            target_type: trimmed(&filter.target_type),
            target_id: trimmed(&filter.target_id),
            actor_id: filter.actor_id,
            account_id: filter.account_id,
            from: filter.from.map(|value| value.as_timestamp()),
            to: filter.to.map(|value| value.as_timestamp()),
            limit,
            offset,
        }
    }

    fn page(mut self, limit: i32, offset: i32) -> Self {
        self.limit = limit;
        self.offset = offset;
        self
    }
}

/// Fetch one page of `kit_audit_events` rows.
///
/// Every filter is applied through an explicit null-guard predicate
/// (`{param} IS NULL OR column = {param}`), so a NULL value in a nullable
/// column still matches an unfiltered query. `COALESCE({param}, column)` would
/// silently drop exactly those rows.
async fn audit_rows_tx(
    tx: &mut db::Transaction<'_>,
    params: &AuditQueryParams,
) -> Result<Vec<AuditEventRow>, AdminError> {
    let action = params.action.clone();
    let target_type = params.target_type.clone();
    let target_id = params.target_id.clone();
    let actor_id = params.actor_id;
    let account_id = params.account_id;
    let from = params.from;
    let to = params.to;
    let limit = params.limit;
    let offset = params.offset;
    db::query!(
        tx,
        "SELECT id, account_id, actor_id, action, target_type, target_id, metadata,
                occurred_at, (count(*) OVER ())::bigint AS total_count
        FROM kit_audit_events
        WHERE ({action}::text IS NULL OR action = {action})
          AND ({actor_id}::uuid IS NULL OR actor_id = {actor_id})
          AND ({account_id}::uuid IS NULL OR account_id = {account_id})
          AND ({target_type}::text IS NULL OR target_type = {target_type})
          AND ({target_id}::text IS NULL OR target_id = {target_id})
          AND ({from}::timestamptz IS NULL OR occurred_at >= {from})
          AND ({to}::timestamptz IS NULL OR occurred_at <= {to})
        ORDER BY occurred_at DESC, id DESC
        LIMIT {limit} OFFSET {offset}"
    )
    .select_as::<AuditEventRow>()
    .await
    .map_err(|error| AdminError::from_db_error(&error))
}

async fn list_users_tx(
    tx: &mut db::Transaction<'_>,
    search: Option<&str>,
    admin_only: bool,
    limit: i32,
    offset: i32,
) -> Result<Vec<UserListRow>, AdminError> {
    db::query!(
        tx,
        "SELECT * FROM kit_admin_list_users({search}, {admin_only}, {limit}, {offset})"
    )
    .select_as::<UserListRow>()
    .await
    .map_err(|error| AdminError::from_db_error(&error))
}

async fn list_accounts_tx(
    tx: &mut db::Transaction<'_>,
    search: Option<&str>,
    kind: Option<&str>,
    limit: i32,
    offset: i32,
) -> Result<Vec<AccountRow>, AdminError> {
    db::query!(
        tx,
        "SELECT * FROM kit_admin_list_accounts({search}, {kind}, {limit}, {offset})"
    )
    .select_as::<AccountRow>()
    .await
    .map_err(|error| AdminError::from_db_error(&error))
}

async fn list_subscriptions_tx(
    tx: &mut db::Transaction<'_>,
    status: Option<&str>,
    provider: Option<&str>,
    limit: i32,
    offset: i32,
) -> Result<Vec<SubscriptionRow>, AdminError> {
    db::query!(
        tx,
        "SELECT * FROM kit_admin_list_subscriptions({status}, {provider}, {limit}, {offset})"
    )
    .select_as::<SubscriptionRow>()
    .await
    .map_err(|error| AdminError::from_db_error(&error))
}

async fn list_payments_tx(
    tx: &mut db::Transaction<'_>,
    status: Option<&str>,
    provider: Option<&str>,
    limit: i32,
    offset: i32,
) -> Result<Vec<PaymentRow>, AdminError> {
    db::query!(
        tx,
        "SELECT * FROM kit_admin_list_payments({status}, {provider}, {limit}, {offset})"
    )
    .select_as::<PaymentRow>()
    .await
    .map_err(|error| AdminError::from_db_error(&error))
}

async fn list_jobs_tx(
    tx: &mut db::Transaction<'_>,
    queue: Option<&str>,
    limit: i32,
    offset: i32,
) -> Result<Vec<JobRow>, AdminError> {
    db::query!(
        tx,
        "SELECT * FROM kit_admin_list_jobs({queue}, {limit}, {offset})"
    )
    .select_as::<JobRow>()
    .await
    .map_err(|error| AdminError::from_db_error(&error))
}

async fn list_failed_jobs_tx(
    tx: &mut db::Transaction<'_>,
    queue: Option<&str>,
    limit: i32,
    offset: i32,
) -> Result<Vec<FailedJobRow>, AdminError> {
    db::query!(
        tx,
        "SELECT * FROM kit_admin_list_failed_jobs({queue}, {limit}, {offset})"
    )
    .select_as::<FailedJobRow>()
    .await
    .map_err(|error| AdminError::from_db_error(&error))
}

async fn table_exists_tx(
    tx: &mut db::Transaction<'_>,
    relation: &str,
) -> Result<bool, AdminError> {
    db::query!(tx, "SELECT to_regclass({relation}) IS NOT NULL")
        .scalar::<bool>()
        .await
        .map_err(|error| AdminError::from_db_error(&error))
        .map(Option::unwrap_or_default)
}

async fn users_column_exists_tx(
    tx: &mut db::Transaction<'_>,
    column: &str,
) -> Result<bool, AdminError> {
    db::query!(
        tx,
        "SELECT EXISTS (
            SELECT 1 FROM information_schema.columns
            WHERE table_schema = 'public'
              AND table_name = 'users'
              AND column_name = {column}
        )"
    )
    .scalar::<bool>()
    .await
    .map_err(|error| AdminError::from_db_error(&error))
    .map(Option::unwrap_or_default)
}

// ---------------------------------------------------------------------------
// Row types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default, db::FromRow)]
struct CountsRow {
    users_count: i64,
    accounts_count: i64,
    active_subscriptions_count: i64,
    pending_jobs_count: i64,
    failed_jobs_count: i64,
    audit_events_count: i64,
    flags_count: i64,
    experiments_count: i64,
    billing_available: bool,
    jobs_available: bool,
    failed_jobs_available: bool,
}

#[derive(Debug, db::FromRow)]
struct UserListRow {
    id: Uuid,
    name: String,
    email: String,
    email_verified_at: Option<jiff::Timestamp>,
    is_platform_admin: bool,
    anonymized_at: Option<jiff::Timestamp>,
    account_count: i64,
    created_at: jiff::Timestamp,
    total_count: i64,
}

#[derive(Debug, db::FromRow)]
struct UserDetailRow {
    id: Uuid,
    name: String,
    email: String,
    email_verified_at: Option<jiff::Timestamp>,
    is_platform_admin: bool,
    anonymized_at: Option<jiff::Timestamp>,
    account_count: i64,
    locale: Option<String>,
    timezone: Option<String>,
    created_at: jiff::Timestamp,
    updated_at: Option<jiff::Timestamp>,
}

#[derive(Debug, db::FromRow)]
struct AccountRow {
    id: Uuid,
    kind: String,
    name: String,
    slug: String,
    owner_user_id: Option<Uuid>,
    owner_email: Option<String>,
    member_count: i64,
    created_at: jiff::Timestamp,
    total_count: i64,
}

#[derive(Debug, db::FromRow)]
struct SubscriptionRow {
    id: Uuid,
    account_id: Uuid,
    provider: String,
    environment: String,
    provider_subscription_id: String,
    plan_key: Option<String>,
    status: String,
    payment_method_kind: String,
    billing_interval: String,
    amount_minor: i64,
    currency: String,
    current_period_end: Option<jiff::Timestamp>,
    cancel_at_period_end: bool,
    created_at: jiff::Timestamp,
    total_count: i64,
}

#[derive(Debug, db::FromRow)]
struct PaymentRow {
    id: Uuid,
    account_id: Uuid,
    provider: String,
    environment: String,
    provider_payment_id: String,
    kind: String,
    status: String,
    amount_minor: i64,
    refunded_minor: i64,
    currency: String,
    paid_at: Option<jiff::Timestamp>,
    created_at: jiff::Timestamp,
    total_count: i64,
}

#[derive(Debug, db::FromRow)]
struct JobRow {
    id: i64,
    queue: String,
    attempts: i32,
    reserved_at: Option<jiff::Timestamp>,
    available_at: Option<jiff::Timestamp>,
    created_at: Option<jiff::Timestamp>,
    total_count: i64,
}

#[derive(Debug, db::FromRow)]
struct FailedJobRow {
    id: i64,
    job_id: String,
    connection: String,
    queue: String,
    error_summary: Option<String>,
    failed_at: Option<jiff::Timestamp>,
    total_count: i64,
}

/// One page of the dashboard preview: no page total is needed.
#[derive(Debug, db::FromRow)]
struct RecentAuditRow {
    id: Uuid,
    account_id: Option<Uuid>,
    actor_id: Option<Uuid>,
    action: String,
    target_type: Option<String>,
    target_id: Option<String>,
    metadata: Value,
    occurred_at: jiff::Timestamp,
}

/// The locked target row `set_platform_admin` reads with `FOR UPDATE`.
#[derive(Debug, db::FromRow)]
struct TargetAdminRow {
    is_platform_admin: bool,
    anonymized_at: Option<jiff::Timestamp>,
}

#[derive(Debug, db::FromRow)]
struct AuditEventRow {
    id: Uuid,
    account_id: Option<Uuid>,
    actor_id: Option<Uuid>,
    action: String,
    target_type: Option<String>,
    target_id: Option<String>,
    metadata: Value,
    occurred_at: jiff::Timestamp,
    total_count: i64,
}

// ---------------------------------------------------------------------------
// Row conversion
// ---------------------------------------------------------------------------

fn iso(timestamp: jiff::Timestamp) -> IsoDateTime {
    IsoDateTime::from_timestamp(timestamp)
}

impl From<UserListRow> for AdminUserDto {
    fn from(row: UserListRow) -> Self {
        Self {
            id: row.id,
            name: row.name,
            email: row.email,
            email_verified_at: row.email_verified_at.map(iso),
            is_platform_admin: row.is_platform_admin,
            anonymized_at: row.anonymized_at.map(iso),
            account_count: row.account_count,
            created_at: iso(row.created_at),
        }
    }
}

impl From<UserDetailRow> for AdminUserDetailDto {
    fn from(row: UserDetailRow) -> Self {
        Self {
            id: row.id,
            name: row.name,
            email: row.email,
            email_verified_at: row.email_verified_at.map(iso),
            is_platform_admin: row.is_platform_admin,
            anonymized_at: row.anonymized_at.map(iso),
            account_count: row.account_count,
            locale: row.locale,
            timezone: row.timezone,
            created_at: iso(row.created_at),
            updated_at: row.updated_at.map(iso),
        }
    }
}

impl From<AccountRow> for AdminAccountDto {
    fn from(row: AccountRow) -> Self {
        Self {
            id: row.id,
            kind: row.kind,
            name: row.name,
            slug: row.slug,
            owner_user_id: row.owner_user_id,
            owner_email: row.owner_email,
            member_count: row.member_count,
            created_at: iso(row.created_at),
        }
    }
}

impl From<SubscriptionRow> for AdminSubscriptionDto {
    fn from(row: SubscriptionRow) -> Self {
        Self {
            id: row.id,
            account_id: row.account_id,
            provider: row.provider,
            environment: row.environment,
            provider_subscription_id: row.provider_subscription_id,
            plan_key: row.plan_key,
            status: row.status,
            payment_method_kind: row.payment_method_kind,
            billing_interval: row.billing_interval,
            amount_minor: row.amount_minor,
            currency: row.currency,
            current_period_end: row.current_period_end.map(iso),
            cancel_at_period_end: row.cancel_at_period_end,
            created_at: iso(row.created_at),
        }
    }
}

impl From<PaymentRow> for AdminPaymentDto {
    fn from(row: PaymentRow) -> Self {
        Self {
            id: row.id,
            account_id: row.account_id,
            provider: row.provider,
            environment: row.environment,
            provider_payment_id: row.provider_payment_id,
            kind: row.kind,
            status: row.status,
            amount_minor: row.amount_minor,
            refunded_minor: row.refunded_minor,
            currency: row.currency,
            paid_at: row.paid_at.map(iso),
            created_at: iso(row.created_at),
        }
    }
}

impl From<JobRow> for AdminJobDto {
    fn from(row: JobRow) -> Self {
        Self {
            id: row.id,
            queue: row.queue,
            attempts: row.attempts,
            reserved_at: row.reserved_at.map(iso),
            available_at: row.available_at.map(iso),
            created_at: row.created_at.map(iso),
        }
    }
}

impl From<RecentAuditRow> for AuditEventDto {
    fn from(row: RecentAuditRow) -> Self {
        Self {
            id: row.id,
            account_id: row.account_id,
            actor_id: row.actor_id,
            action: row.action,
            target_type: row.target_type,
            target_id: row.target_id,
            metadata: row.metadata,
            occurred_at: iso(row.occurred_at),
        }
    }
}

impl From<FailedJobRow> for AdminFailedJobDto {
    fn from(row: FailedJobRow) -> Self {
        Self {
            id: row.id,
            job_id: row.job_id,
            connection: row.connection,
            queue: row.queue,
            // A failed job's summary carries the raw error text, which can
            // include a DSN or bearer token; scrub it before it is rendered.
            error_summary: row
                .error_summary
                .map(|summary| scrub_secret_string(&summary)),
            failed_at: row.failed_at.map(iso),
        }
    }
}

impl From<AuditEventRow> for AuditEventDto {
    fn from(row: AuditEventRow) -> Self {
        Self {
            id: row.id,
            account_id: row.account_id,
            actor_id: row.actor_id,
            action: row.action,
            target_type: row.target_type,
            target_id: row.target_id,
            metadata: row.metadata,
            occurred_at: iso(row.occurred_at),
        }
    }
}

/// The pagination metadata a page would report for an empty dataset.
#[must_use]
pub fn empty_pagination(page: u32, per_page: u32) -> PaginationMeta {
    PaginationMeta::new(page, per_page, 0)
}
