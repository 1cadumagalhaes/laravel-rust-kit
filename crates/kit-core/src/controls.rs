//! Distinct control planes: feature entitlements, authorization, release gates,
//! and experiments.
//!
//! Each concern has its own trait so authorization, paid feature access, rollout
//! flags, and A/B experiments never collapse into one provider or table.

use async_trait::async_trait;

use crate::tenancy::{AccountId, ActorContext, UserId};

/// Errors raised by control-plane backends.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ControlError {
    /// The actor is not allowed to perform the operation.
    #[error("forbidden: {0}")]
    Forbidden(String),
    /// The backing control-plane service failed.
    #[error("control backend error: {0}")]
    Backend(String),
}

/// Checks whether an account holds a feature entitlement.
#[async_trait]
pub trait EntitlementChecker: Send + Sync {
    /// Whether `account_id` currently has `feature_key`.
    ///
    /// # Errors
    ///
    /// Returns [`ControlError`] when the entitlement lookup fails.
    async fn has_entitlement(
        &self,
        account_id: AccountId,
        feature_key: &str,
    ) -> Result<bool, ControlError>;

    /// Every active feature key for `account_id`.
    ///
    /// # Errors
    ///
    /// Returns [`ControlError`] when the entitlement lookup fails.
    async fn active_entitlements(
        &self,
        account_id: AccountId,
    ) -> Result<Vec<String>, ControlError>;
}

/// Decides whether an actor may perform a permissioned action.
#[async_trait]
pub trait Authorizer: Send + Sync {
    /// Whether `actor` holds `permission`.
    ///
    /// # Errors
    ///
    /// Returns [`ControlError`] when the authorization backend fails.
    async fn can(&self, actor: &ActorContext, permission: &str) -> Result<bool, ControlError>;

    /// Require `permission`, returning [`ControlError::Forbidden`] when absent.
    ///
    /// # Errors
    ///
    /// Returns [`ControlError::Forbidden`] when `can` is false, or the backend
    /// error from `can`.
    async fn authorize(
        &self,
        actor: &ActorContext,
        permission: &str,
    ) -> Result<(), ControlError> {
        if self.can(actor, permission).await? {
            Ok(())
        } else {
            Err(ControlError::Forbidden(permission.to_owned()))
        }
    }
}

/// The default [`Authorizer`] backed by [`ActorContext::has_permission`].
#[derive(Debug, Default, Clone, Copy)]
pub struct ActorPermissionAuthorizer;

#[async_trait]
impl Authorizer for ActorPermissionAuthorizer {
    async fn can(&self, actor: &ActorContext, permission: &str) -> Result<bool, ControlError> {
        Ok(actor.has_permission(permission))
    }
}

/// The scope a release flag is evaluated for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReleaseScope {
    /// Everyone.
    Global,
    /// A specific account.
    Account(AccountId),
    /// A specific user.
    User(UserId),
}

/// Evaluates feature release flags for a scope.
#[async_trait]
pub trait ReleaseGate: Send + Sync {
    /// Whether `flag_key` is released for `scope`.
    ///
    /// # Errors
    ///
    /// Returns [`ControlError`] when the flag backend fails.
    async fn is_released(
        &self,
        flag_key: &str,
        scope: &ReleaseScope,
    ) -> Result<bool, ControlError>;
}

/// The subject of an experiment assignment.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ExperimentSubject {
    /// An account-level subject.
    Account(AccountId),
    /// A user-level subject.
    User(UserId),
    /// An anonymous subject key.
    Anonymous(String),
}

/// An experiment variant assignment for a subject.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExperimentAssignment {
    /// Experiment identifier.
    pub experiment_key: String,
    /// Assigned variant.
    pub variant: String,
    /// Subject the assignment applies to.
    pub subject: ExperimentSubject,
}

/// An outcome recorded for an experiment assignment.
#[derive(Debug, Clone, PartialEq)]
pub struct ExperimentOutcome {
    /// Experiment identifier.
    pub experiment_key: String,
    /// Variant the subject saw.
    pub variant: String,
    /// Subject the outcome belongs to.
    pub subject: ExperimentSubject,
    /// Outcome metric key.
    pub outcome_key: String,
    /// Optional numeric outcome value.
    pub value: Option<f64>,
}

/// Assigns experiment variants and records exposures and outcomes.
#[async_trait]
pub trait ExperimentAssigner: Send + Sync {
    /// Assign a variant to `subject`, or `None` when the experiment is off.
    ///
    /// # Errors
    ///
    /// Returns [`ControlError`] when the experiment backend fails.
    async fn assign(
        &self,
        experiment_key: &str,
        subject: &ExperimentSubject,
    ) -> Result<Option<ExperimentAssignment>, ControlError>;

    /// Record that `assignment` was exposed to the subject.
    ///
    /// # Errors
    ///
    /// Returns [`ControlError`] when the exposure cannot be recorded.
    async fn record_exposure(&self, assignment: &ExperimentAssignment) -> Result<(), ControlError>;

    /// Record an outcome observed for a subject.
    ///
    /// # Errors
    ///
    /// Returns [`ControlError`] when the outcome cannot be recorded.
    async fn record_outcome(&self, outcome: &ExperimentOutcome) -> Result<(), ControlError>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn actor_permission_authorizer_checks_actor_permissions() {
        let authorizer = ActorPermissionAuthorizer;
        let actor = ActorContext::authenticated(UserId::new(), "Ada", "ada@example.test")
            .with_permissions(["notes.view"]);

        assert!(authorizer.can(&actor, "notes.view").await.unwrap());
        assert!(!authorizer.can(&actor, "notes.delete").await.unwrap());
        assert!(authorizer.authorize(&actor, "notes.view").await.is_ok());
        assert_eq!(
            authorizer.authorize(&actor, "notes.delete").await.unwrap_err(),
            ControlError::Forbidden("notes.delete".to_owned())
        );

        let wildcard = actor.clone().with_permissions(["*"]);
        assert!(wildcard.has_permission("anything"));
        assert!(authorizer.can(&wildcard, "anything").await.unwrap());

        let anonymous = ActorContext::anonymous();
        assert!(!authorizer.can(&anonymous, "notes.view").await.unwrap());
        assert!(matches!(
            authorizer.authorize(&anonymous, "notes.view").await,
            Err(ControlError::Forbidden(_))
        ));
    }
}
