//! Audit and privacy (GDPR/LGPD) extension hooks for `kit-billing`.

use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use kit_core::extensions::{
    AuditError, AuditEvent, AuditHook, PrivacyError, PrivacyExportBundle, PrivacyHook,
    PrivacyOperationReport, PrivacySubject,
};
use serde_json::json;

#[cfg(feature = "postgres")]
use {kit_core::tenancy::with_tenant_tx, laravel::db, uuid::Uuid};

use crate::provider::MODULE_ID;

const FISCAL_RETENTION_REASON: &str = "financial ledger rows preserved for fiscal retention";

/// In-memory audit hook registered under the `"billing"` name.
#[derive(Debug, Clone, Default)]
pub struct BillingAuditHook {
    events: Arc<Mutex<Vec<AuditEvent>>>,
}

impl BillingAuditHook {
    /// Create a new empty billing audit hook.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Return a snapshot of all recorded billing audit events.
    #[must_use]
    pub fn recorded(&self) -> Vec<AuditEvent> {
        self.events
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

#[async_trait]
impl AuditHook for BillingAuditHook {
    fn name(&self) -> &'static str {
        MODULE_ID
    }

    async fn record(&self, event: &AuditEvent) -> Result<(), AuditError> {
        self.events
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(event.clone());
        Ok(())
    }
}

/// GDPR/LGPD privacy hook for billing data.
///
/// Export returns non-encrypted summaries plus presence flags for encrypted PII
/// fields (never raw ciphertext or decrypted PII). Anonymize and delete wipe
/// payer PII on `billing_customers` and re-scrub `billing_webhook_events.payload`
/// while retaining financial ledger rows (`billing_payments`,
/// `billing_subscriptions`) for fiscal retention.
#[derive(Debug, Clone, Copy, Default)]
pub struct BillingPrivacyHook;

impl BillingPrivacyHook {
    /// Create a new billing privacy hook.
    #[must_use]
    pub const fn new() -> Self {
        Self
    }
}

#[cfg(feature = "postgres")]
#[derive(Debug, db::FromRow)]
struct CustomerExportRow {
    provider: String,
    environment: String,
    provider_customer_id: String,
    billing_email: String,
    tax_id_type: Option<String>,
    country: Option<String>,
    anonymized_at: Option<jiff::Timestamp>,
    has_payer_name: bool,
    has_tax_id: bool,
    has_phone: bool,
    has_billing_address: bool,
}

#[cfg(feature = "postgres")]
#[derive(Debug, db::FromRow)]
struct SubscriptionExportRow {
    id: Uuid,
    provider: String,
    environment: String,
    provider_subscription_id: String,
    plan_key: Option<String>,
    status: String,
    payment_method_kind: String,
    interval: String,
    amount_minor: i64,
    currency: String,
    canceled_at: Option<jiff::Timestamp>,
}

#[cfg(feature = "postgres")]
#[derive(Debug, db::FromRow)]
struct PaymentExportRow {
    id: Uuid,
    provider: String,
    environment: String,
    provider_payment_id: String,
    kind: String,
    status: String,
    amount_minor: i64,
    refunded_minor: i64,
    currency: String,
    paid_at: Option<jiff::Timestamp>,
}

#[cfg(feature = "postgres")]
#[derive(Debug, db::FromRow)]
struct EntitlementExportRow {
    id: Uuid,
    feature_key: String,
    source_type: String,
    source_id: Option<Uuid>,
    granted_at: jiff::Timestamp,
    expires_at: Option<jiff::Timestamp>,
    revoked_at: Option<jiff::Timestamp>,
}

#[cfg(feature = "postgres")]
async fn anonymize_account_pii(
    account_id: kit_core::tenancy::AccountId,
    operation: &'static str,
) -> Result<PrivacyOperationReport, PrivacyError> {
    let account_uuid = account_id.as_uuid();
    let affected = with_tenant_tx(account_id, async move |tx| {
        let webhook_result = db::query!(
            tx,
            "UPDATE billing_webhook_events
            SET payload = '{{}}'::jsonb
            WHERE payload <> '{{}}'::jsonb
              AND (
                  account_id = {account_uuid}
                  OR (
                      account_id IS NULL
                      AND (provider, environment, entity_external_id) IN (
                          SELECT provider, environment, provider_customer_id
                          FROM billing_customers
                          WHERE account_id = {account_uuid}
                          UNION
                          SELECT provider, environment, provider_subscription_id
                          FROM billing_subscriptions
                          WHERE account_id = {account_uuid}
                          UNION
                          SELECT provider, environment, provider_payment_id
                          FROM billing_payments
                          WHERE account_id = {account_uuid}
                      )
                  )
              )"
        )
        .statement()
        .await?;

        let customer_result = db::query!(
            tx,
            "UPDATE billing_customers
            SET billing_email = 'anonymized@redacted.invalid',
                payer_name_encrypted = NULL,
                tax_id_type = NULL,
                tax_id_encrypted = NULL,
                tax_id_hash = NULL,
                phone_encrypted = NULL,
                billing_address_encrypted = NULL,
                provider_metadata = '{{}}'::jsonb,
                anonymized_at = COALESCE(anonymized_at, now()),
                updated_at = now()
            WHERE account_id = {account_uuid}"
        )
        .statement()
        .await?;

        Ok(webhook_result.rows_affected() + customer_result.rows_affected())
    })
    .await
    .map_err(|error| PrivacyError::HookFailed {
        module_id: MODULE_ID.to_owned(),
        operation,
        message: error.to_string(),
    })?;

    Ok(PrivacyOperationReport {
        module_id: MODULE_ID.to_owned(),
        records_affected: affected,
        retained_reason: Some(FISCAL_RETENTION_REASON.to_owned()),
    })
}

#[async_trait]
impl PrivacyHook for BillingPrivacyHook {
    fn module_id(&self) -> &'static str {
        MODULE_ID
    }

    async fn export(&self, subject: &PrivacySubject) -> Result<PrivacyExportBundle, PrivacyError> {
        let Some(account_id) = subject.account_id else {
            return Ok(PrivacyExportBundle {
                module_id: MODULE_ID.to_owned(),
                records: json!({
                    "customers": [],
                    "subscriptions": [],
                    "payments": [],
                    "entitlements": []
                }),
            });
        };

        #[cfg(feature = "postgres")]
        {
            let account_uuid = account_id.as_uuid();
            let records = with_tenant_tx(account_id, async move |tx| {
                let customers = db::query!(
                    tx,
                    "SELECT provider,
                            environment,
                            provider_customer_id,
                            billing_email,
                            tax_id_type,
                            country,
                            anonymized_at,
                            (payer_name_encrypted IS NOT NULL) AS has_payer_name,
                            (tax_id_encrypted IS NOT NULL) AS has_tax_id,
                            (phone_encrypted IS NOT NULL) AS has_phone,
                            (billing_address_encrypted IS NOT NULL) AS has_billing_address
                    FROM billing_customers
                    WHERE account_id = {account_uuid}
                    ORDER BY created_at ASC"
                )
                .select_as::<CustomerExportRow>()
                .await?;

                let subscriptions = db::query!(
                    tx,
                    "SELECT id,
                            provider,
                            environment,
                            provider_subscription_id,
                            plan_key,
                            status,
                            payment_method_kind,
                            interval,
                            amount_minor,
                            currency,
                            canceled_at
                    FROM billing_subscriptions
                    WHERE account_id = {account_uuid}
                    ORDER BY created_at ASC"
                )
                .select_as::<SubscriptionExportRow>()
                .await?;

                let payments = db::query!(
                    tx,
                    "SELECT id,
                            provider,
                            environment,
                            provider_payment_id,
                            kind,
                            status,
                            amount_minor,
                            refunded_minor,
                            currency,
                            paid_at
                    FROM billing_payments
                    WHERE account_id = {account_uuid}
                    ORDER BY created_at ASC"
                )
                .select_as::<PaymentExportRow>()
                .await?;

                let entitlements = db::query!(
                    tx,
                    "SELECT id,
                            feature_key,
                            source_type,
                            source_id,
                            granted_at,
                            expires_at,
                            revoked_at
                    FROM account_entitlements
                    WHERE account_id = {account_uuid}
                    ORDER BY granted_at ASC"
                )
                .select_as::<EntitlementExportRow>()
                .await?;

                let customers_json: Vec<serde_json::Value> = customers
                    .into_iter()
                    .map(|c| {
                        json!({
                            "provider": c.provider,
                            "environment": c.environment,
                            "providerCustomerId": c.provider_customer_id,
                            "billingEmail": c.billing_email,
                            "taxIdType": c.tax_id_type,
                            "country": c.country,
                            "anonymizedAt": c.anonymized_at.map(|ts| ts.to_string()),
                            "hasPayerName": c.has_payer_name,
                            "hasTaxId": c.has_tax_id,
                            "hasPhone": c.has_phone,
                            "hasBillingAddress": c.has_billing_address,
                        })
                    })
                    .collect();

                let subscriptions_json: Vec<serde_json::Value> = subscriptions
                    .into_iter()
                    .map(|s| {
                        json!({
                            "id": s.id.to_string(),
                            "provider": s.provider,
                            "environment": s.environment,
                            "providerSubscriptionId": s.provider_subscription_id,
                            "planKey": s.plan_key,
                            "status": s.status,
                            "paymentMethodKind": s.payment_method_kind,
                            "interval": s.interval,
                            "amountMinor": s.amount_minor,
                            "currency": s.currency.trim().to_owned(),
                            "canceledAt": s.canceled_at.map(|ts| ts.to_string()),
                        })
                    })
                    .collect();

                let payments_json: Vec<serde_json::Value> = payments
                    .into_iter()
                    .map(|p| {
                        json!({
                            "id": p.id.to_string(),
                            "provider": p.provider,
                            "environment": p.environment,
                            "providerPaymentId": p.provider_payment_id,
                            "kind": p.kind,
                            "status": p.status,
                            "amountMinor": p.amount_minor,
                            "refundedMinor": p.refunded_minor,
                            "currency": p.currency.trim().to_owned(),
                            "paidAt": p.paid_at.map(|ts| ts.to_string()),
                        })
                    })
                    .collect();

                let entitlements_json: Vec<serde_json::Value> = entitlements
                    .into_iter()
                    .map(|e| {
                        json!({
                            "id": e.id.to_string(),
                            "featureKey": e.feature_key,
                            "sourceType": e.source_type,
                            "sourceId": e.source_id.map(|id| id.to_string()),
                            "grantedAt": e.granted_at.to_string(),
                            "expiresAt": e.expires_at.map(|ts| ts.to_string()),
                            "revokedAt": e.revoked_at.map(|ts| ts.to_string()),
                        })
                    })
                    .collect();

                Ok(json!({
                    "customers": customers_json,
                    "subscriptions": subscriptions_json,
                    "payments": payments_json,
                    "entitlements": entitlements_json,
                }))
            })
            .await
            .map_err(|error| PrivacyError::HookFailed {
                module_id: MODULE_ID.to_owned(),
                operation: "export",
                message: error.to_string(),
            })?;

            Ok(PrivacyExportBundle {
                module_id: MODULE_ID.to_owned(),
                records,
            })
        }

        #[cfg(not(feature = "postgres"))]
        {
            let _ = account_id;
            Err(PrivacyError::HookFailed {
                module_id: MODULE_ID.to_owned(),
                operation: "export",
                message: "postgres feature is disabled".to_owned(),
            })
        }
    }

    async fn delete(
        &self,
        subject: &PrivacySubject,
    ) -> Result<PrivacyOperationReport, PrivacyError> {
        let Some(account_id) = subject.account_id else {
            return Ok(PrivacyOperationReport {
                module_id: MODULE_ID.to_owned(),
                records_affected: 0,
                retained_reason: Some(FISCAL_RETENTION_REASON.to_owned()),
            });
        };

        #[cfg(feature = "postgres")]
        {
            anonymize_account_pii(account_id, "delete").await
        }

        #[cfg(not(feature = "postgres"))]
        {
            let _ = account_id;
            Err(PrivacyError::HookFailed {
                module_id: MODULE_ID.to_owned(),
                operation: "delete",
                message: "postgres feature is disabled".to_owned(),
            })
        }
    }

    async fn anonymize(
        &self,
        subject: &PrivacySubject,
    ) -> Result<PrivacyOperationReport, PrivacyError> {
        let Some(account_id) = subject.account_id else {
            return Ok(PrivacyOperationReport {
                module_id: MODULE_ID.to_owned(),
                records_affected: 0,
                retained_reason: Some(FISCAL_RETENTION_REASON.to_owned()),
            });
        };

        #[cfg(feature = "postgres")]
        {
            anonymize_account_pii(account_id, "anonymize").await
        }

        #[cfg(not(feature = "postgres"))]
        {
            let _ = account_id;
            Err(PrivacyError::HookFailed {
                module_id: MODULE_ID.to_owned(),
                operation: "anonymize",
                message: "postgres feature is disabled".to_owned(),
            })
        }
    }
}
