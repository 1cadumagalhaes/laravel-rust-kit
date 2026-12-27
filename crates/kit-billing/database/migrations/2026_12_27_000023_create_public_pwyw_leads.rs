//! Creates `billing_public_leads` for anonymous (guest) PWYW and one-time
//! public checkouts with fail-closed PostgreSQL 17 RLS and narrow
//! `SECURITY DEFINER` webhook reconciliation helpers.

use laravel::db::Transaction;

/// Apply the `billing_public_leads` schema, RLS policies, helper functions, and
/// `app_user` grants.
///
/// # Errors
///
/// Returns a database error if any DDL or grant statement fails.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE billing_public_leads (
            id UUID PRIMARY KEY,
            email TEXT NOT NULL,
            name TEXT,
            plan_code TEXT NOT NULL,
            price_id UUID REFERENCES billing_plan_prices(id) ON DELETE SET NULL,
            currency TEXT NOT NULL,
            amount_minor BIGINT NOT NULL CHECK (amount_minor >= 0),
            pricing_mode TEXT NOT NULL CHECK (pricing_mode IN ('fixed', 'pay_what_you_want')),
            provider TEXT,
            environment TEXT CHECK (environment IS NULL OR environment IN ('sandbox', 'live')),
            provider_checkout_id TEXT,
            status TEXT NOT NULL CHECK (status IN ('pending', 'granted', 'paid', 'failed')),
            download_token_hash TEXT UNIQUE,
            marketing_consent BOOLEAN NOT NULL DEFAULT false,
            ip_hash TEXT,
            metadata_json JSONB NOT NULL DEFAULT '{}'::jsonb,
            created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
            updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
        )",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE INDEX billing_public_leads_status_created_idx
            ON billing_public_leads (status, created_at DESC)",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE INDEX billing_public_leads_provider_checkout_idx
            ON billing_public_leads (provider, environment, provider_checkout_id)
            WHERE provider_checkout_id IS NOT NULL",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE INDEX billing_public_leads_email_idx
            ON billing_public_leads (lower(email))",
    )
    .statement()
    .await?;

    for sql in [
        "ALTER TABLE billing_public_leads ENABLE ROW LEVEL SECURITY",
        "ALTER TABLE billing_public_leads FORCE ROW LEVEL SECURITY",
        "CREATE POLICY public_leads_select ON billing_public_leads
            FOR SELECT
            USING (
                current_setting('app.platform_admin', true) = 'true'
                OR current_setting('app.is_platform_admin', true) = 'true'
                OR (
                    download_token_hash IS NOT NULL
                    AND download_token_hash = NULLIF(current_setting('app.public_lead_token_hash', true), '')
                )
            )",
        "CREATE POLICY public_leads_insert ON billing_public_leads
            FOR INSERT
            WITH CHECK (true)",
        "CREATE POLICY public_leads_update ON billing_public_leads
            FOR UPDATE
            USING (
                current_setting('app.platform_admin', true) = 'true'
                OR current_setting('app.is_platform_admin', true) = 'true'
                OR (
                    download_token_hash IS NOT NULL
                    AND download_token_hash = NULLIF(current_setting('app.public_lead_token_hash', true), '')
                )
            )
            WITH CHECK (
                current_setting('app.platform_admin', true) = 'true'
                OR current_setting('app.is_platform_admin', true) = 'true'
                OR (
                    download_token_hash IS NOT NULL
                    AND download_token_hash = NULLIF(current_setting('app.public_lead_token_hash', true), '')
                )
            )",
        "CREATE POLICY public_leads_delete ON billing_public_leads
            FOR DELETE
            USING (
                current_setting('app.platform_admin', true) = 'true'
                OR current_setting('app.is_platform_admin', true) = 'true'
            )",
    ] {
        tx.query(sql).statement().await?;
    }

    tx.query(
        "CREATE FUNCTION billing_find_public_lead_for_webhook(
            p_provider TEXT,
            p_environment TEXT,
            p_provider_checkout_id TEXT,
            p_lead_id UUID
        )
        RETURNS UUID
        LANGUAGE plpgsql
        STABLE
        SECURITY DEFINER
        SET search_path = pg_catalog, public, pg_temp
        AS $$
        DECLARE
            v_id UUID;
        BEGIN
            IF p_provider IS NOT NULL
                AND p_environment IS NOT NULL
                AND p_provider_checkout_id IS NOT NULL
            THEN
                SELECT id INTO v_id
                FROM public.billing_public_leads
                WHERE provider = p_provider
                  AND environment = p_environment
                  AND provider_checkout_id = p_provider_checkout_id
                LIMIT 1;
                IF v_id IS NOT NULL THEN
                    RETURN v_id;
                END IF;
            END IF;
            IF p_lead_id IS NOT NULL
                AND p_provider IS NOT NULL
                AND p_environment IS NOT NULL
            THEN
                SELECT id INTO v_id
                FROM public.billing_public_leads
                WHERE id = p_lead_id
                  AND provider = p_provider
                  AND environment = p_environment
                  AND status = 'pending'
                LIMIT 1;
            END IF;
            RETURN v_id;
        END;
        $$",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE FUNCTION billing_reconcile_public_lead(
            p_provider TEXT,
            p_environment TEXT,
            p_provider_checkout_id TEXT,
            p_lead_id UUID,
            p_new_status TEXT
        )
        RETURNS UUID
        LANGUAGE plpgsql
        SECURITY DEFINER
        SET search_path = pg_catalog, public, pg_temp
        AS $$
        DECLARE
            v_id UUID;
            v_current_status TEXT;
        BEGIN
            IF p_new_status IS NULL OR p_new_status NOT IN ('paid', 'failed') THEN
                RAISE EXCEPTION 'invalid_public_lead_status' USING ERRCODE = '22023';
            END IF;

            IF p_provider IS NOT NULL
                AND p_environment IS NOT NULL
                AND p_provider_checkout_id IS NOT NULL
            THEN
                SELECT id, status INTO v_id, v_current_status
                FROM public.billing_public_leads
                WHERE provider = p_provider
                  AND environment = p_environment
                  AND provider_checkout_id = p_provider_checkout_id
                FOR UPDATE;
            END IF;

            IF v_id IS NULL AND p_lead_id IS NOT NULL THEN
                IF p_provider IS NULL AND p_environment IS NULL THEN
                    SELECT id, status INTO v_id, v_current_status
                    FROM public.billing_public_leads
                    WHERE id = p_lead_id
                    FOR UPDATE;
                ELSIF p_provider IS NOT NULL AND p_environment IS NOT NULL THEN
                    SELECT id, status INTO v_id, v_current_status
                    FROM public.billing_public_leads
                    WHERE id = p_lead_id
                      AND provider = p_provider
                      AND environment = p_environment
                    FOR UPDATE;
                END IF;
            END IF;

            IF v_id IS NULL THEN
                RETURN NULL;
            END IF;

            -- Monotonic transitions: paid never regresses; granted never regresses to failed.
            IF v_current_status = 'paid' THEN
                RETURN v_id;
            END IF;
            IF v_current_status = 'granted' AND p_new_status = 'failed' THEN
                RETURN v_id;
            END IF;

            UPDATE public.billing_public_leads
            SET status = p_new_status,
                updated_at = now()
            WHERE id = v_id;

            RETURN v_id;
        END;
        $$",
    )
    .statement()
    .await?;

    tx.query(
        "REVOKE ALL ON FUNCTION billing_find_public_lead_for_webhook(TEXT, TEXT, TEXT, UUID) FROM PUBLIC",
    )
    .statement()
    .await?;
    tx.query(
        "REVOKE ALL ON FUNCTION billing_reconcile_public_lead(TEXT, TEXT, TEXT, UUID, TEXT) FROM PUBLIC",
    )
    .statement()
    .await?;
    tx.query("REVOKE ALL ON billing_public_leads FROM PUBLIC")
        .statement()
        .await?;

    tx.query(
        "DO $$
        BEGIN
            IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'app_user') THEN
                GRANT SELECT, INSERT, UPDATE, DELETE ON billing_public_leads TO app_user;
                GRANT EXECUTE ON FUNCTION billing_find_public_lead_for_webhook(TEXT, TEXT, TEXT, UUID) TO app_user;
                GRANT EXECUTE ON FUNCTION billing_reconcile_public_lead(TEXT, TEXT, TEXT, UUID, TEXT) TO app_user;
            END IF;
        END
        $$",
    )
    .statement()
    .await?;

    Ok(())
}
