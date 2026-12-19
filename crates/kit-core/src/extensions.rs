//! Audit and privacy extension points.
//!
//! Modules register [`AuditHook`] and [`PrivacyHook`] implementations during
//! `register`; the core dispatches audit events and GDPR/LGPD export, delete,
//! and anonymize operations across every registered hook.

use std::fmt;
use std::sync::Arc;

use async_trait::async_trait;
use laravel::container::Registrar;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::i18n::IsoDateTime;
use crate::tenancy::{AccountId, UserId};

/// An audit event produced by a module or the core.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditEvent {
    /// Event identifier (UUIDv7).
    pub id: Uuid,
    /// Account the event belongs to, when known.
    pub account_id: Option<AccountId>,
    /// Actor that caused the event, when known.
    pub actor_id: Option<UserId>,
    /// Action name, such as `note.created`.
    pub action: String,
    /// Type of the affected entity.
    pub target_type: Option<String>,
    /// Identifier of the affected entity.
    pub target_id: Option<String>,
    /// Structured action metadata.
    pub metadata: serde_json::Value,
    /// When the event happened.
    pub occurred_at: IsoDateTime,
}

impl AuditEvent {
    /// Build an audit event with a fresh UUIDv7 id and current timestamp.
    #[must_use]
    pub fn new(action: impl Into<String>, metadata: serde_json::Value) -> Self {
        Self {
            id: Uuid::now_v7(),
            account_id: None,
            actor_id: None,
            action: action.into(),
            target_type: None,
            target_id: None,
            metadata,
            occurred_at: IsoDateTime::now(),
        }
    }
}

/// Errors raised by audit hooks.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AuditError {
    /// A hook failed to record an audit event.
    #[error("audit hook `{hook}` failed: {message}")]
    HookFailed {
        /// The hook name.
        hook: String,
        /// The underlying failure message.
        message: String,
    },
}

/// A sink that records audit events.
#[async_trait]
pub trait AuditHook: Send + Sync {
    /// Stable hook name used in error messages and diagnostics.
    fn name(&self) -> &'static str;

    /// Record `event`.
    ///
    /// # Errors
    ///
    /// Returns [`AuditError`] when the sink cannot record the event.
    async fn record(&self, event: &AuditEvent) -> Result<(), AuditError>;
}

/// The audit hooks registered by the application and modules.
#[derive(Clone, Default)]
pub struct AuditRegistry {
    hooks: Vec<Arc<dyn AuditHook>>,
}

impl fmt::Debug for AuditRegistry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let names: Vec<&str> = self.hooks.iter().map(|hook| hook.name()).collect();
        f.debug_struct("AuditRegistry")
            .field("hooks", &names)
            .finish()
    }
}

impl AuditRegistry {
    /// Register an audit hook.
    pub fn register(&mut self, hook: Arc<dyn AuditHook>) -> &mut Self {
        self.hooks.push(hook);
        self
    }

    /// The registered hooks, in registration order.
    #[must_use]
    pub fn hooks(&self) -> &[Arc<dyn AuditHook>] {
        &self.hooks
    }

    /// Dispatch `event` to every hook in registration order.
    ///
    /// # Errors
    ///
    /// Returns [`AuditError::HookFailed`] naming the first hook that fails. A
    /// hook that already reports itself (a `HookFailed` whose `hook` is its own
    /// name) is passed through unchanged, so the message is never wrapped
    /// twice into `audit hook \`x\` failed: audit hook \`x\` failed: ...`.
    pub async fn dispatch(&self, event: &AuditEvent) -> Result<(), AuditError> {
        for hook in &self.hooks {
            hook.record(event).await.map_err(|error| match error {
                AuditError::HookFailed {
                    hook: failed_hook,
                    message,
                } if failed_hook == hook.name() => AuditError::HookFailed {
                    hook: failed_hook,
                    message,
                },
                other => AuditError::HookFailed {
                    hook: hook.name().to_owned(),
                    message: other.to_string(),
                },
            })?;
        }
        Ok(())
    }
}

/// `Registrar` extension exposing the [`AuditRegistry`] builder.
pub trait AuditRegistryExt {
    /// The audit registry collected during `register`.
    fn audit(&mut self) -> &mut AuditRegistry;
}

impl AuditRegistryExt for Registrar {
    fn audit(&mut self) -> &mut AuditRegistry {
        self.builder::<AuditRegistry>()
    }
}

/// The subject of a privacy export, deletion, or anonymization request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PrivacySubject {
    /// The user whose data is being processed.
    pub user_id: UserId,
    /// The account scope, when the request is account-limited.
    pub account_id: Option<AccountId>,
}

/// One module's exported data for a privacy subject.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivacyExportBundle {
    /// Module that produced the bundle.
    pub module_id: String,
    /// Exported records.
    pub records: serde_json::Value,
}

/// The result of a privacy delete or anonymize operation in one module.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivacyOperationReport {
    /// Module that performed the operation.
    pub module_id: String,
    /// Number of records affected.
    pub records_affected: u64,
    /// Why some records were retained (for example legal retention).
    pub retained_reason: Option<String>,
}

/// Errors raised by privacy hooks.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PrivacyError {
    /// A hook failed while processing a privacy operation.
    #[error("privacy hook `{module_id}` failed during {operation}: {message}")]
    HookFailed {
        /// Module that owns the hook.
        module_id: String,
        /// The operation (`export`, `delete`, or `anonymize`).
        operation: &'static str,
        /// The underlying failure message.
        message: String,
    },
}

/// A module's privacy export, delete, and anonymize implementation.
#[async_trait]
pub trait PrivacyHook: Send + Sync {
    /// The module this hook owns data for.
    fn module_id(&self) -> &'static str;

    /// Export the subject's data owned by this module.
    ///
    /// # Errors
    ///
    /// Returns [`PrivacyError`] when the export fails.
    async fn export(&self, subject: &PrivacySubject) -> Result<PrivacyExportBundle, PrivacyError>;

    /// Delete the subject's data owned by this module.
    ///
    /// # Errors
    ///
    /// Returns [`PrivacyError`] when the deletion fails.
    async fn delete(&self, subject: &PrivacySubject) -> Result<PrivacyOperationReport, PrivacyError>;

    /// Anonymize the subject's data owned by this module.
    ///
    /// # Errors
    ///
    /// Returns [`PrivacyError`] when anonymization fails.
    async fn anonymize(
        &self,
        subject: &PrivacySubject,
    ) -> Result<PrivacyOperationReport, PrivacyError>;
}

/// The privacy hooks registered by the application and modules.
#[derive(Clone, Default)]
pub struct PrivacyRegistry {
    hooks: Vec<Arc<dyn PrivacyHook>>,
}

impl fmt::Debug for PrivacyRegistry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let modules: Vec<&str> = self.hooks.iter().map(|hook| hook.module_id()).collect();
        f.debug_struct("PrivacyRegistry")
            .field("hooks", &modules)
            .finish()
    }
}

impl PrivacyRegistry {
    /// Register a privacy hook.
    pub fn register(&mut self, hook: Arc<dyn PrivacyHook>) -> &mut Self {
        self.hooks.push(hook);
        self
    }

    /// The registered hooks, in registration order.
    #[must_use]
    pub fn hooks(&self) -> &[Arc<dyn PrivacyHook>] {
        &self.hooks
    }

    /// Export the subject's data from every registered module.
    ///
    /// # Errors
    ///
    /// Returns [`PrivacyError::HookFailed`] naming the first module that fails,
    /// without double-wrapping an error the hook already reported for itself.
    pub async fn export_all(
        &self,
        subject: &PrivacySubject,
    ) -> Result<Vec<PrivacyExportBundle>, PrivacyError> {
        let mut bundles = Vec::with_capacity(self.hooks.len());
        for hook in &self.hooks {
            let bundle = hook
                .export(subject)
                .await
                .map_err(|error| privacy_failure(hook.as_ref(), "export", error))?;
            bundles.push(bundle);
        }
        Ok(bundles)
    }

    /// Delete the subject's data from every registered module.
    ///
    /// # Errors
    ///
    /// Returns [`PrivacyError::HookFailed`] naming the first module that fails,
    /// without double-wrapping an error the hook already reported for itself.
    pub async fn delete_all(
        &self,
        subject: &PrivacySubject,
    ) -> Result<Vec<PrivacyOperationReport>, PrivacyError> {
        let mut reports = Vec::with_capacity(self.hooks.len());
        for hook in &self.hooks {
            let report = hook
                .delete(subject)
                .await
                .map_err(|error| privacy_failure(hook.as_ref(), "delete", error))?;
            reports.push(report);
        }
        Ok(reports)
    }

    /// Anonymize the subject's data in every registered module.
    ///
    /// # Errors
    ///
    /// Returns [`PrivacyError::HookFailed`] naming the first module that fails,
    /// without double-wrapping an error the hook already reported for itself.
    pub async fn anonymize_all(
        &self,
        subject: &PrivacySubject,
    ) -> Result<Vec<PrivacyOperationReport>, PrivacyError> {
        let mut reports = Vec::with_capacity(self.hooks.len());
        for hook in &self.hooks {
            let report = hook
                .anonymize(subject)
                .await
                .map_err(|error| privacy_failure(hook.as_ref(), "anonymize", error))?;
            reports.push(report);
        }
        Ok(reports)
    }
}

/// Attribute a hook failure to `operation` without re-wrapping a failure the
/// hook already reported for itself.
fn privacy_failure(
    hook: &dyn PrivacyHook,
    operation: &'static str,
    error: PrivacyError,
) -> PrivacyError {
    match error {
        PrivacyError::HookFailed {
            module_id,
            operation: failed_operation,
            message,
        } if module_id == hook.module_id() && failed_operation == operation => {
            PrivacyError::HookFailed {
                module_id,
                operation: failed_operation,
                message,
            }
        }
        other => PrivacyError::HookFailed {
            module_id: hook.module_id().to_owned(),
            operation,
            message: other.to_string(),
        },
    }
}

/// `Registrar` extension exposing the [`PrivacyRegistry`] builder.
pub trait PrivacyRegistryExt {
    /// The privacy registry collected during `register`.
    fn privacy(&mut self) -> &mut PrivacyRegistry;
}

impl PrivacyRegistryExt for Registrar {
    fn privacy(&mut self) -> &mut PrivacyRegistry {
        self.builder::<PrivacyRegistry>()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use serde_json::json;

    use super::*;

    struct RecordingAuditHook {
        name: &'static str,
        fail: bool,
        events: Mutex<Vec<AuditEvent>>,
    }

    #[async_trait]
    impl AuditHook for RecordingAuditHook {
        fn name(&self) -> &'static str {
            self.name
        }

        async fn record(&self, event: &AuditEvent) -> Result<(), AuditError> {
            if self.fail {
                return Err(AuditError::HookFailed {
                    hook: self.name.to_owned(),
                    message: "sink unavailable".to_owned(),
                });
            }
            self.events.lock().unwrap().push(event.clone());
            Ok(())
        }
    }

    #[tokio::test]
    async fn audit_registry_dispatches_to_hooks_and_wraps_failures() {
        let first = Arc::new(RecordingAuditHook {
            name: "first",
            fail: false,
            events: Mutex::new(Vec::new()),
        });
        let second = Arc::new(RecordingAuditHook {
            name: "second",
            fail: false,
            events: Mutex::new(Vec::new()),
        });
        let mut registry = AuditRegistry::default();
        registry.register(first.clone()).register(second.clone());
        assert_eq!(registry.hooks().len(), 2);
        assert!(format!("{registry:?}").contains("first"));

        let event = AuditEvent::new("note.created", json!({ "note_id": "n1" }));
        assert_eq!(event.id.get_version_num(), 7);
        assert!(event.metadata["note_id"] == "n1");
        assert_eq!(event.account_id, None);
        assert_eq!(event.actor_id, None);

        registry.dispatch(&event).await.unwrap();
        assert_eq!(first.events.lock().unwrap().as_slice(), std::slice::from_ref(&event));
        assert_eq!(second.events.lock().unwrap().as_slice(), std::slice::from_ref(&event));

        let failing = Arc::new(RecordingAuditHook {
            name: "broken",
            fail: true,
            events: Mutex::new(Vec::new()),
        });
        let mut failing_registry = AuditRegistry::default();
        failing_registry.register(failing);
        // The hook already named itself, so dispatch passes it through instead
        // of nesting the message inside a second `HookFailed`.
        let error = failing_registry.dispatch(&event).await.unwrap_err();
        assert_eq!(
            error,
            AuditError::HookFailed {
                hook: "broken".to_owned(),
                message: "sink unavailable".to_owned(),
            }
        );
        assert_eq!(error.to_string(), "audit hook `broken` failed: sink unavailable");
    }

    /// A hook that fails with a `HookFailed` naming some other hook.
    struct MisanmedAuditHook;

    #[async_trait]
    impl AuditHook for MisanmedAuditHook {
        fn name(&self) -> &'static str {
            "self-named"
        }

        async fn record(&self, _event: &AuditEvent) -> Result<(), AuditError> {
            Err(AuditError::HookFailed {
                hook: "someone-else".to_owned(),
                message: "sink unavailable".to_owned(),
            })
        }
    }

    #[tokio::test]
    async fn audit_dispatch_reports_the_first_failing_hook_without_duplicating_it() {
        let first = Arc::new(RecordingAuditHook {
            name: "first",
            fail: false,
            events: Mutex::new(Vec::new()),
        });
        let mut registry = AuditRegistry::default();
        registry
            .register(first.clone())
            .register(Arc::new(RecordingAuditHook {
                name: "second",
                fail: true,
                events: Mutex::new(Vec::new()),
            }));

        let event = AuditEvent::new("note.created", json!({}));
        let error = registry.dispatch(&event).await.unwrap_err();
        let message = error.to_string();
        assert_eq!(error.clone(), AuditError::HookFailed { hook: "second".to_owned(), message: "sink unavailable".to_owned() });
        assert_eq!(message.matches("failed").count(), 1, "{message}");
        assert!(message.contains("second"), "{message}");
        assert!(!message.contains("audit hook `second` failed: audit hook"), "{message}");
        // The healthy first hook still recorded the event.
        assert_eq!(first.events.lock().unwrap().len(), 1);

        // A `HookFailed` naming a different hook is attributed to the real
        // hook that returned it, and still only once.
        let mut misnamed = AuditRegistry::default();
        misnamed.register(Arc::new(MisanmedAuditHook));
        let error = misnamed.dispatch(&event).await.unwrap_err();
        let message = error.to_string();
        assert!(message.contains("self-named"), "{message}");
        assert!(message.contains("someone-else"), "{message}");
        assert_eq!(message.matches("failed").count(), 2, "{message}");
    }

    struct TestPrivacyHook {
        module_id: &'static str,
        fail: bool,
    }

    #[async_trait]
    impl PrivacyHook for TestPrivacyHook {
        fn module_id(&self) -> &'static str {
            self.module_id
        }

        async fn export(&self, subject: &PrivacySubject) -> Result<PrivacyExportBundle, PrivacyError> {
            if self.fail {
                return Err(PrivacyError::HookFailed {
                    module_id: self.module_id.to_owned(),
                    operation: "export",
                    message: "boom".to_owned(),
                });
            }
            Ok(PrivacyExportBundle {
                module_id: self.module_id.to_owned(),
                records: json!({ "user": subject.user_id.to_string() }),
            })
        }

        async fn delete(&self, _subject: &PrivacySubject) -> Result<PrivacyOperationReport, PrivacyError> {
            if self.fail {
                return Err(PrivacyError::HookFailed {
                    module_id: self.module_id.to_owned(),
                    operation: "delete",
                    message: "boom".to_owned(),
                });
            }
            Ok(PrivacyOperationReport {
                module_id: self.module_id.to_owned(),
                records_affected: 3,
                retained_reason: Some("legal retention".to_owned()),
            })
        }

        async fn anonymize(&self, _subject: &PrivacySubject) -> Result<PrivacyOperationReport, PrivacyError> {
            if self.fail {
                return Err(PrivacyError::HookFailed {
                    module_id: self.module_id.to_owned(),
                    operation: "anonymize",
                    message: "boom".to_owned(),
                });
            }
            Ok(PrivacyOperationReport {
                module_id: self.module_id.to_owned(),
                records_affected: 2,
                retained_reason: None,
            })
        }
    }

    #[tokio::test]
    async fn privacy_registry_runs_export_delete_and_anonymize() {
        let mut registry = PrivacyRegistry::default();
        registry.register(Arc::new(TestPrivacyHook {
            module_id: "notes",
            fail: false,
        }));
        registry.register(Arc::new(TestPrivacyHook {
            module_id: "bookmarks",
            fail: false,
        }));
        assert_eq!(registry.hooks().len(), 2);
        assert!(format!("{registry:?}").contains("notes"));

        let subject = PrivacySubject {
            user_id: UserId::new(),
            account_id: Some(AccountId::new()),
        };
        let exports = registry.export_all(&subject).await.unwrap();
        assert_eq!(exports.len(), 2);
        assert_eq!(exports[0].module_id, "notes");
        assert_eq!(exports[1].module_id, "bookmarks");

        let deleted = registry.delete_all(&subject).await.unwrap();
        assert_eq!(deleted.len(), 2);
        assert_eq!(deleted[0].records_affected, 3);
        assert_eq!(deleted[0].retained_reason.as_deref(), Some("legal retention"));

        let anonymized = registry.anonymize_all(&subject).await.unwrap();
        assert_eq!(anonymized.len(), 2);
        assert_eq!(anonymized[1].records_affected, 2);

        let mut failing = PrivacyRegistry::default();
        failing.register(Arc::new(TestPrivacyHook {
            module_id: "broken",
            fail: true,
        }));
        // The hook reported itself, so the failure is passed through once.
        let error = failing.export_all(&subject).await.unwrap_err();
        assert_eq!(
            error,
            PrivacyError::HookFailed {
                module_id: "broken".to_owned(),
                operation: "export",
                message: "boom".to_owned(),
            }
        );
        assert_eq!(
            error.to_string(),
            "privacy hook `broken` failed during export: boom"
        );
    }

    #[tokio::test]
    async fn privacy_registry_does_not_double_wrap_a_multi_hook_failure() {
        let mut registry = PrivacyRegistry::default();
        registry.register(Arc::new(TestPrivacyHook {
            module_id: "notes",
            fail: false,
        }));
        registry.register(Arc::new(TestPrivacyHook {
            module_id: "bookmarks",
            fail: true,
        }));

        let subject = PrivacySubject {
            user_id: UserId::new(),
            account_id: None,
        };
        let export = registry.export_all(&subject).await.map(|_| ());
        let delete = registry.delete_all(&subject).await.map(|_| ());
        let anonymize = registry.anonymize_all(&subject).await.map(|_| ());
        for (run, operation) in [
            (export, "export"),
            (delete, "delete"),
            (anonymize, "anonymize"),
        ] {
            let error = run.unwrap_err();
            let message = error.to_string();
            assert!(
                message.starts_with(&format!("privacy hook `bookmarks` failed during {operation}:")),
                "{message}"
            );
            assert_eq!(message.matches("privacy hook").count(), 1, "{message}");
            assert_eq!(message.matches("failed during").count(), 1, "{message}");
        }
    }
}
