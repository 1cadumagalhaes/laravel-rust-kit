//! Enables fail-closed PostgreSQL 17 RLS on tenant-scoped billing tables and
//! installs the narrow `SECURITY DEFINER` account resolver for webhooks.

use laravel::db::Transaction;

const RLS_STATEMENTS: [&str; 12] = [
    "ALTER TABLE billing_customers ENABLE ROW LEVEL SECURITY",
    "ALTER TABLE billing_customers FORCE ROW LEVEL SECURITY",
    "CREATE POLICY tenant_isolation ON billing_customers
        USING (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)
        WITH CHECK (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)",
    "ALTER TABLE billing_subscriptions ENABLE ROW LEVEL SECURITY",
    "ALTER TABLE billing_subscriptions FORCE ROW LEVEL SECURITY",
    "CREATE POLICY tenant_isolation ON billing_subscriptions
        USING (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)
        WITH CHECK (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)",
    "ALTER TABLE billing_payments ENABLE ROW LEVEL SECURITY",
    "ALTER TABLE billing_payments FORCE ROW LEVEL SECURITY",
    "CREATE POLICY tenant_isolation ON billing_payments
        USING (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)
        WITH CHECK (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)",
    "ALTER TABLE account_entitlements ENABLE ROW LEVEL SECURITY",
    "ALTER TABLE account_entitlements FORCE ROW LEVEL SECURITY",
    "CREATE POLICY tenant_isolation ON account_entitlements
        USING (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)
        WITH CHECK (account_id = NULLIF(current_setting('app.current_account_id', true), '')::uuid)",
];

/// Apply billing RLS policies, helper function, and `app_user` grants.
///
/// # Errors
///
/// Returns a database error if any DDL or grant statement fails.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    for sql in RLS_STATEMENTS {
        tx.query(sql).statement().await?;
    }

    tx.query(
        "CREATE FUNCTION billing_resolve_account_id(
            p_provider TEXT,
            p_environment TEXT,
            p_customer_id TEXT,
            p_subscription_id TEXT,
            p_payment_id TEXT
        )
        RETURNS UUID
        LANGUAGE plpgsql
        STABLE
        SECURITY DEFINER
        SET search_path = pg_catalog, public
        AS $$
        DECLARE
            v_pay_acct UUID;
            v_sub_acct UUID;
            v_cus_acct UUID;
        BEGIN
            IF p_payment_id IS NOT NULL THEN
                SELECT account_id INTO v_pay_acct
                FROM public.billing_payments
                WHERE provider = p_provider
                  AND environment = p_environment
                  AND provider_payment_id = p_payment_id
                LIMIT 1;
            END IF;
            IF p_subscription_id IS NOT NULL THEN
                SELECT account_id INTO v_sub_acct
                FROM public.billing_subscriptions
                WHERE provider = p_provider
                  AND environment = p_environment
                  AND provider_subscription_id = p_subscription_id
                LIMIT 1;
            END IF;
            IF p_customer_id IS NOT NULL THEN
                SELECT account_id INTO v_cus_acct
                FROM public.billing_customers
                WHERE provider = p_provider
                  AND environment = p_environment
                  AND provider_customer_id = p_customer_id
                LIMIT 1;
            END IF;
            IF (v_pay_acct IS NOT NULL AND v_sub_acct IS NOT NULL AND v_pay_acct <> v_sub_acct)
               OR (v_pay_acct IS NOT NULL AND v_cus_acct IS NOT NULL AND v_pay_acct <> v_cus_acct)
               OR (v_sub_acct IS NOT NULL AND v_cus_acct IS NOT NULL AND v_sub_acct <> v_cus_acct) THEN
                RAISE EXCEPTION 'billing_cross_tenant_conflict' USING ERRCODE = 'P0001';
            END IF;
            RETURN COALESCE(v_pay_acct, v_sub_acct, v_cus_acct);
        END;
        $$",
    )
    .statement()
    .await?;

    tx.query(
        "REVOKE ALL ON FUNCTION billing_resolve_account_id(TEXT, TEXT, TEXT, TEXT, TEXT) FROM PUBLIC",
    )
    .statement()
    .await?;

    tx.query(
        "REVOKE ALL ON
            billing_plans,
            billing_plan_prices,
            billing_customers,
            billing_subscriptions,
            billing_payments,
            billing_webhook_events,
            account_entitlements
        FROM PUBLIC",
    )
    .statement()
    .await?;

    tx.query(
        "DO $$
        BEGIN
            IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'app_user') THEN
                GRANT SELECT, INSERT, UPDATE, DELETE ON
                    billing_plans,
                    billing_plan_prices,
                    billing_customers,
                    billing_subscriptions,
                    billing_payments,
                    billing_webhook_events,
                    account_entitlements
                TO app_user;
                GRANT EXECUTE ON FUNCTION billing_resolve_account_id(TEXT, TEXT, TEXT, TEXT, TEXT) TO app_user;
            END IF;
        END
        $$",
    )
    .statement()
    .await?;

    tx.query(
        "DO $$
        BEGIN
            IF to_regclass('public.accounts') IS NOT NULL THEN
                IF NOT EXISTS (
                    SELECT 1 FROM pg_constraint WHERE conname = 'fk_billing_customers_account_id'
                ) THEN
                    ALTER TABLE billing_customers
                        ADD CONSTRAINT fk_billing_customers_account_id
                        FOREIGN KEY (account_id) REFERENCES accounts(id) ON DELETE RESTRICT;
                END IF;
                IF NOT EXISTS (
                    SELECT 1 FROM pg_constraint WHERE conname = 'fk_billing_subscriptions_account_id'
                ) THEN
                    ALTER TABLE billing_subscriptions
                        ADD CONSTRAINT fk_billing_subscriptions_account_id
                        FOREIGN KEY (account_id) REFERENCES accounts(id) ON DELETE RESTRICT;
                END IF;
                IF NOT EXISTS (
                    SELECT 1 FROM pg_constraint WHERE conname = 'fk_billing_payments_account_id'
                ) THEN
                    ALTER TABLE billing_payments
                        ADD CONSTRAINT fk_billing_payments_account_id
                        FOREIGN KEY (account_id) REFERENCES accounts(id) ON DELETE RESTRICT;
                END IF;
                IF NOT EXISTS (
                    SELECT 1 FROM pg_constraint WHERE conname = 'fk_account_entitlements_account_id'
                ) THEN
                    ALTER TABLE account_entitlements
                        ADD CONSTRAINT fk_account_entitlements_account_id
                        FOREIGN KEY (account_id) REFERENCES accounts(id) ON DELETE RESTRICT;
                END IF;
                IF NOT EXISTS (
                    SELECT 1 FROM pg_constraint WHERE conname = 'fk_billing_webhook_events_account_id'
                ) THEN
                    ALTER TABLE billing_webhook_events
                        ADD CONSTRAINT fk_billing_webhook_events_account_id
                        FOREIGN KEY (account_id) REFERENCES accounts(id) ON DELETE SET NULL;
                END IF;
            END IF;
        END
        $$",
    )
    .statement()
    .await?;

    Ok(())
}
