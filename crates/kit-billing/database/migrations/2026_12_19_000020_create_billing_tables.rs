//! Creates the provider-independent billing tables with UUIDv7 primary keys.
//!
//! Canonical provider slugs: `'stripe'`, `'polar'`, `'abacate_pay'`, `'woovi'`.
//! Environments: `'sandbox'`, `'live'`.

use laravel::db::Transaction;

/// Apply the initial billing schema migration.
///
/// # Errors
///
/// Returns a database error if any DDL statement fails.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE billing_plans (
            id UUID PRIMARY KEY,
            plan_key TEXT NOT NULL UNIQUE,
            name TEXT NOT NULL,
            description TEXT,
            features JSONB NOT NULL DEFAULT '[]'::jsonb,
            is_free BOOLEAN NOT NULL DEFAULT false,
            active BOOLEAN NOT NULL DEFAULT true,
            sort_order INTEGER NOT NULL DEFAULT 0,
            metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
            created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
            updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
        )",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE TABLE billing_plan_prices (
            id UUID PRIMARY KEY,
            billing_plan_id UUID NOT NULL REFERENCES billing_plans(id) ON DELETE CASCADE,
            provider TEXT NOT NULL CHECK (provider IN ('stripe', 'polar', 'abacate_pay', 'woovi')),
            environment TEXT NOT NULL CHECK (environment IN ('sandbox', 'live')),
            provider_product_id TEXT NOT NULL,
            provider_price_id TEXT NOT NULL,
            interval TEXT NOT NULL CHECK (interval IN ('one_time', 'weekly', 'monthly', 'quarterly', 'semiannually', 'annually')),
            amount_minor BIGINT NOT NULL CHECK (amount_minor >= 0),
            currency CHAR(3) NOT NULL,
            active BOOLEAN NOT NULL DEFAULT true,
            metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
            created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
            updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
            UNIQUE (provider, environment, provider_price_id)
        )",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE INDEX billing_plan_prices_plan_idx ON billing_plan_prices (billing_plan_id)",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE TABLE billing_customers (
            id UUID PRIMARY KEY,
            account_id UUID NOT NULL,
            provider TEXT NOT NULL CHECK (provider IN ('stripe', 'polar', 'abacate_pay', 'woovi')),
            environment TEXT NOT NULL CHECK (environment IN ('sandbox', 'live')),
            provider_customer_id TEXT NOT NULL,
            billing_email TEXT NOT NULL,
            payer_name_encrypted BYTEA,
            tax_id_type TEXT,
            tax_id_encrypted BYTEA,
            tax_id_hash TEXT,
            phone_encrypted BYTEA,
            billing_address_encrypted BYTEA,
            country CHAR(2),
            provider_metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
            anonymized_at TIMESTAMPTZ,
            created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
            updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
            UNIQUE (provider, environment, provider_customer_id),
            UNIQUE (account_id, provider, environment)
        )",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE TABLE billing_subscriptions (
            id UUID PRIMARY KEY,
            account_id UUID NOT NULL,
            billing_customer_id UUID NOT NULL REFERENCES billing_customers(id) ON DELETE RESTRICT,
            provider TEXT NOT NULL CHECK (provider IN ('stripe', 'polar', 'abacate_pay', 'woovi')),
            environment TEXT NOT NULL CHECK (environment IN ('sandbox', 'live')),
            provider_subscription_id TEXT NOT NULL,
            plan_key TEXT,
            provider_price_id TEXT,
            status TEXT NOT NULL CHECK (status IN ('incomplete', 'awaiting_mandate', 'trialing', 'active', 'past_due', 'paused', 'canceled', 'expired')),
            payment_method_kind TEXT NOT NULL CHECK (payment_method_kind IN ('card', 'pix_automatico', 'pix_manual', 'boleto', 'other')),
            interval TEXT NOT NULL CHECK (interval IN ('one_time', 'weekly', 'monthly', 'quarterly', 'semiannually', 'annually')),
            amount_minor BIGINT NOT NULL CHECK (amount_minor >= 0),
            currency CHAR(3) NOT NULL,
            trial_ends_at TIMESTAMPTZ,
            current_period_start TIMESTAMPTZ,
            current_period_end TIMESTAMPTZ,
            cancel_at_period_end BOOLEAN NOT NULL DEFAULT false,
            canceled_at TIMESTAMPTZ,
            provider_updated_at TIMESTAMPTZ,
            raw_status TEXT,
            created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
            updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
            UNIQUE (provider, environment, provider_subscription_id)
        )",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE INDEX billing_subscriptions_account_status_idx ON billing_subscriptions (account_id, status)",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE TABLE billing_payments (
            id UUID PRIMARY KEY,
            account_id UUID NOT NULL,
            billing_customer_id UUID NOT NULL REFERENCES billing_customers(id) ON DELETE RESTRICT,
            billing_subscription_id UUID REFERENCES billing_subscriptions(id) ON DELETE SET NULL,
            refund_of_payment_id UUID REFERENCES billing_payments(id) ON DELETE RESTRICT,
            provider TEXT NOT NULL CHECK (provider IN ('stripe', 'polar', 'abacate_pay', 'woovi')),
            environment TEXT NOT NULL CHECK (environment IN ('sandbox', 'live')),
            provider_payment_id TEXT NOT NULL,
            correlation_id TEXT,
            plan_key TEXT,
            kind TEXT NOT NULL CHECK (kind IN ('one_time', 'subscription_cycle', 'refund')),
            status TEXT NOT NULL CHECK (status IN ('pending', 'processing', 'succeeded', 'failed', 'expired', 'refund_pending', 'refunded', 'partially_refunded', 'disputed')),
            amount_minor BIGINT NOT NULL CHECK (amount_minor >= 0),
            refunded_minor BIGINT NOT NULL DEFAULT 0,
            currency CHAR(3) NOT NULL,
            paid_at TIMESTAMPTZ,
            expires_at TIMESTAMPTZ,
            provider_updated_at TIMESTAMPTZ,
            raw_status TEXT,
            created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
            updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
            UNIQUE (provider, environment, provider_payment_id),
            CHECK (refunded_minor >= 0 AND refunded_minor <= amount_minor),
            CHECK (kind <> 'refund' OR refund_of_payment_id IS NOT NULL)
        )",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE UNIQUE INDEX billing_payments_correlation_unique ON billing_payments (provider, environment, correlation_id) WHERE correlation_id IS NOT NULL",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE INDEX billing_payments_account_status_idx ON billing_payments (account_id, status)",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE TABLE billing_webhook_events (
            id UUID PRIMARY KEY,
            account_id UUID,
            provider TEXT NOT NULL CHECK (provider IN ('stripe', 'polar', 'abacate_pay', 'woovi')),
            environment TEXT NOT NULL CHECK (environment IN ('sandbox', 'live')),
            provider_event_id TEXT,
            dedup_key TEXT NOT NULL,
            payload_hash TEXT NOT NULL,
            event_type TEXT NOT NULL,
            entity_external_id TEXT,
            entity_status TEXT,
            event_occurred_at TIMESTAMPTZ,
            payload JSONB NOT NULL DEFAULT '{}'::jsonb,
            received_at TIMESTAMPTZ NOT NULL DEFAULT now(),
            processed_at TIMESTAMPTZ,
            status TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'processed', 'ignored', 'failed')),
            error TEXT,
            attempts INTEGER NOT NULL DEFAULT 0 CHECK (attempts >= 0),
            UNIQUE (provider, environment, dedup_key)
        )",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE INDEX billing_webhook_events_status_received_idx ON billing_webhook_events (status, received_at)",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE TABLE account_entitlements (
            id UUID PRIMARY KEY,
            account_id UUID NOT NULL,
            feature_key TEXT NOT NULL,
            source_type TEXT NOT NULL CHECK (source_type IN ('subscription', 'one_time_payment', 'manual_grant', 'free_tier')),
            source_id UUID,
            granted_at TIMESTAMPTZ NOT NULL DEFAULT now(),
            expires_at TIMESTAMPTZ,
            revoked_at TIMESTAMPTZ,
            metadata JSONB NOT NULL DEFAULT '{}'::jsonb,
            UNIQUE NULLS NOT DISTINCT (account_id, feature_key, source_type, source_id)
        )",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE INDEX account_entitlements_account_feature_idx ON account_entitlements (account_id, feature_key)",
    )
    .statement()
    .await?;

    Ok(())
}
