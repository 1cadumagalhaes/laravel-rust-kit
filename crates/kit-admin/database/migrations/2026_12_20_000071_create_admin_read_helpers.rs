//! Creates the narrow, read-only `SECURITY DEFINER` helpers the admin pages
//! use to read across tenant row level security boundaries.
//!
//! Every helper is owned by `migrator_admin` (`BYPASSRLS`), pins
//! `search_path = pg_catalog, public, pg_temp`, revokes `PUBLIC`, and grants `EXECUTE`
//! only to `app_user`. Each one fails closed with SQLSTATE `42501` unless the
//! caller set the transaction-local `app.platform_admin` GUC through
//! [`crate::db::with_platform_admin_tx`].
//!
//! Optional module tables (`users`, `accounts`, `billing_*`, `jobs`,
//! `failed_jobs`, `feature_flags`, `experiments`) are probed with
//! `to_regclass`; a missing table yields `0` or no rows instead of an error.
//! Dynamic statements bind every value (`$1..$n`), never interpolating caller
//! input, and escape `ILIKE` wildcards.

use laravel::db::Transaction;

const GUARD: &str = "    IF current_setting('app.platform_admin', true) IS DISTINCT FROM 'true' THEN
        RAISE EXCEPTION 'platform_admin_context_required' USING ERRCODE = '42501';
    END IF;";

/// Apply the admin read helper migration.
///
/// # Errors
///
/// Returns a database error if any DDL or grant statement fails.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    create_dashboard_counts(tx).await?;
    create_list_users(tx).await?;
    create_get_user(tx).await?;
    create_list_accounts(tx).await?;
    create_list_subscriptions(tx).await?;
    create_list_payments(tx).await?;
    create_list_jobs(tx).await?;
    create_list_failed_jobs(tx).await?;
    Ok(())
}

async fn create_dashboard_counts(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    let sql = format!(
        "CREATE FUNCTION kit_admin_dashboard_counts()
        RETURNS TABLE (
            users_count BIGINT,
            accounts_count BIGINT,
            active_subscriptions_count BIGINT,
            pending_jobs_count BIGINT,
            failed_jobs_count BIGINT,
            audit_events_count BIGINT,
            flags_count BIGINT,
            experiments_count BIGINT,
            billing_available BOOLEAN,
            jobs_available BOOLEAN,
            failed_jobs_available BOOLEAN
        )
        LANGUAGE plpgsql
        STABLE
        SECURITY DEFINER
        SET search_path = pg_catalog, public, pg_temp
        AS $kit_admin$
        DECLARE
            v_users BIGINT := 0;
            v_accounts BIGINT := 0;
            v_active_subscriptions BIGINT := 0;
            v_pending_jobs BIGINT := 0;
            v_failed_jobs BIGINT := 0;
            v_audit_events BIGINT := 0;
            v_flags BIGINT := 0;
            v_experiments BIGINT := 0;
        BEGIN
{GUARD}

            IF to_regclass('public.users') IS NOT NULL THEN
                SELECT count(*) INTO v_users FROM public.users;
            END IF;
            IF to_regclass('public.accounts') IS NOT NULL THEN
                SELECT count(*) INTO v_accounts FROM public.accounts;
            END IF;
            IF to_regclass('public.billing_subscriptions') IS NOT NULL THEN
                SELECT count(*) INTO v_active_subscriptions
                FROM public.billing_subscriptions
                WHERE status = 'active';
            END IF;
            IF to_regclass('public.jobs') IS NOT NULL THEN
                SELECT count(*) INTO v_pending_jobs FROM public.jobs;
            END IF;
            IF to_regclass('public.failed_jobs') IS NOT NULL THEN
                SELECT count(*) INTO v_failed_jobs FROM public.failed_jobs;
            END IF;
            IF to_regclass('public.kit_audit_events') IS NOT NULL THEN
                SELECT count(*) INTO v_audit_events FROM public.kit_audit_events;
            END IF;
            IF to_regclass('public.feature_flags') IS NOT NULL THEN
                SELECT count(*) INTO v_flags FROM public.feature_flags;
            END IF;
            IF to_regclass('public.experiments') IS NOT NULL THEN
                SELECT count(*) INTO v_experiments FROM public.experiments;
            END IF;

            RETURN QUERY SELECT
                v_users,
                v_accounts,
                v_active_subscriptions,
                v_pending_jobs,
                v_failed_jobs,
                v_audit_events,
                v_flags,
                v_experiments,
                to_regclass('public.billing_subscriptions') IS NOT NULL,
                to_regclass('public.jobs') IS NOT NULL,
                to_regclass('public.failed_jobs') IS NOT NULL;
        END;
        $kit_admin$"
    );
    tx.query(laravel::db::AssertSqlSafe(sql))
        .statement()
        .await?;
    grant_execute(tx, "kit_admin_dashboard_counts()").await
}

async fn create_list_users(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    let sql = format!(
        "CREATE FUNCTION kit_admin_list_users(
            p_search TEXT,
            p_admin_only BOOLEAN,
            p_limit INTEGER,
            p_offset INTEGER
        )
        RETURNS TABLE (
            id UUID,
            name TEXT,
            email TEXT,
            email_verified_at TIMESTAMPTZ,
            is_platform_admin BOOLEAN,
            anonymized_at TIMESTAMPTZ,
            account_count BIGINT,
            created_at TIMESTAMPTZ,
            total_count BIGINT
        )
        LANGUAGE plpgsql
        STABLE
        SECURITY DEFINER
        SET search_path = pg_catalog, public, pg_temp
        AS $kit_admin$
        DECLARE
            v_limit INTEGER;
            v_offset INTEGER;
            v_search TEXT;
            v_pattern TEXT;
            v_admin_only BOOLEAN;
            v_has_verified BOOLEAN := FALSE;
            v_has_admin BOOLEAN := FALSE;
            v_has_anonymized BOOLEAN := FALSE;
            v_has_memberships BOOLEAN := FALSE;
            v_sql TEXT;
        BEGIN
{GUARD}

            IF to_regclass('public.users') IS NULL THEN
                RETURN;
            END IF;

            v_limit := LEAST(GREATEST(COALESCE(p_limit, 25), 1), 100);
            v_offset := GREATEST(COALESCE(p_offset, 0), 0);
            v_admin_only := COALESCE(p_admin_only, FALSE);
            v_search := btrim(COALESCE(p_search, ''));
            v_pattern := '%' || replace(replace(replace(v_search, '\\', '\\\\'), '%', '\\%'), '_',
                '\\_') || '%';

            SELECT EXISTS (
                SELECT 1 FROM information_schema.columns c
                WHERE c.table_schema = 'public'
                  AND c.table_name = 'users'
                  AND c.column_name = 'email_verified_at'
            ) INTO v_has_verified;
            SELECT EXISTS (
                SELECT 1 FROM information_schema.columns c
                WHERE c.table_schema = 'public'
                  AND c.table_name = 'users'
                  AND c.column_name = 'is_platform_admin'
            ) INTO v_has_admin;
            SELECT EXISTS (
                SELECT 1 FROM information_schema.columns c
                WHERE c.table_schema = 'public'
                  AND c.table_name = 'users'
                  AND c.column_name = 'anonymized_at'
            ) INTO v_has_anonymized;
            v_has_memberships := to_regclass('public.account_memberships') IS NOT NULL;

            v_sql := 'SELECT u.id, u.name, u.email, '
                || CASE WHEN v_has_verified THEN 'u.email_verified_at'
                        ELSE 'NULL::timestamptz' END
                || ' AS email_verified_at, '
                || CASE WHEN v_has_admin THEN 'COALESCE(u.is_platform_admin, FALSE)'
                        ELSE 'FALSE' END
                || ' AS is_platform_admin, '
                || CASE WHEN v_has_anonymized THEN 'u.anonymized_at'
                        ELSE 'NULL::timestamptz' END
                || ' AS anonymized_at, '
                || CASE WHEN v_has_memberships
                        THEN '(SELECT count(*) FROM public.account_memberships m WHERE m.user_id = u.id)'
                        ELSE '0::bigint' END
                || ' AS account_count, u.created_at, (count(*) OVER ())::bigint AS total_count '
                || 'FROM public.users u '
                || 'WHERE ($1 = '''' OR u.name ILIKE $2 ESCAPE ''\\'' OR u.email ILIKE $2 ESCAPE ''\\'') '
                || CASE WHEN v_has_admin
                        THEN ' AND ($3 = FALSE OR u.is_platform_admin = TRUE)' ELSE '' END
                || ' ORDER BY u.created_at DESC, u.id DESC LIMIT $4 OFFSET $5';

            RETURN QUERY EXECUTE v_sql USING v_search, v_pattern, v_admin_only, v_limit, v_offset;
        END;
        $kit_admin$"
    );
    tx.query(laravel::db::AssertSqlSafe(sql))
        .statement()
        .await?;
    grant_execute(tx, "kit_admin_list_users(TEXT, BOOLEAN, INTEGER, INTEGER)").await
}

async fn create_get_user(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    let sql = format!(
        "CREATE FUNCTION kit_admin_get_user(p_user_id UUID)
        RETURNS TABLE (
            id UUID,
            name TEXT,
            email TEXT,
            email_verified_at TIMESTAMPTZ,
            is_platform_admin BOOLEAN,
            anonymized_at TIMESTAMPTZ,
            account_count BIGINT,
            locale TEXT,
            timezone TEXT,
            created_at TIMESTAMPTZ,
            updated_at TIMESTAMPTZ
        )
        LANGUAGE plpgsql
        STABLE
        SECURITY DEFINER
        SET search_path = pg_catalog, public, pg_temp
        AS $kit_admin$
        DECLARE
            v_has_verified BOOLEAN := FALSE;
            v_has_admin BOOLEAN := FALSE;
            v_has_anonymized BOOLEAN := FALSE;
            v_has_locale BOOLEAN := FALSE;
            v_has_timezone BOOLEAN := FALSE;
            v_has_updated BOOLEAN := FALSE;
            v_has_memberships BOOLEAN := FALSE;
            v_sql TEXT;
        BEGIN
{GUARD}

            IF to_regclass('public.users') IS NULL OR p_user_id IS NULL THEN
                RETURN;
            END IF;

            SELECT EXISTS (
                SELECT 1 FROM information_schema.columns c
                WHERE c.table_schema = 'public'
                  AND c.table_name = 'users'
                  AND c.column_name = 'email_verified_at'
            ) INTO v_has_verified;
            SELECT EXISTS (
                SELECT 1 FROM information_schema.columns c
                WHERE c.table_schema = 'public'
                  AND c.table_name = 'users'
                  AND c.column_name = 'is_platform_admin'
            ) INTO v_has_admin;
            SELECT EXISTS (
                SELECT 1 FROM information_schema.columns c
                WHERE c.table_schema = 'public'
                  AND c.table_name = 'users'
                  AND c.column_name = 'anonymized_at'
            ) INTO v_has_anonymized;
            SELECT EXISTS (
                SELECT 1 FROM information_schema.columns c
                WHERE c.table_schema = 'public'
                  AND c.table_name = 'users'
                  AND c.column_name = 'locale'
            ) INTO v_has_locale;
            SELECT EXISTS (
                SELECT 1 FROM information_schema.columns c
                WHERE c.table_schema = 'public'
                  AND c.table_name = 'users'
                  AND c.column_name = 'timezone'
            ) INTO v_has_timezone;
            SELECT EXISTS (
                SELECT 1 FROM information_schema.columns c
                WHERE c.table_schema = 'public'
                  AND c.table_name = 'users'
                  AND c.column_name = 'updated_at'
            ) INTO v_has_updated;
            v_has_memberships := to_regclass('public.account_memberships') IS NOT NULL;

            v_sql := 'SELECT u.id, u.name, u.email, '
                || CASE WHEN v_has_verified THEN 'u.email_verified_at'
                        ELSE 'NULL::timestamptz' END
                || ' AS email_verified_at, '
                || CASE WHEN v_has_admin THEN 'COALESCE(u.is_platform_admin, FALSE)'
                        ELSE 'FALSE' END
                || ' AS is_platform_admin, '
                || CASE WHEN v_has_anonymized THEN 'u.anonymized_at'
                        ELSE 'NULL::timestamptz' END
                || ' AS anonymized_at, '
                || CASE WHEN v_has_memberships
                        THEN '(SELECT count(*) FROM public.account_memberships m WHERE m.user_id = u.id)'
                        ELSE '0::bigint' END
                || ' AS account_count, '
                || CASE WHEN v_has_locale THEN 'u.locale' ELSE 'NULL::text' END
                || ' AS locale, '
                || CASE WHEN v_has_timezone THEN 'u.timezone' ELSE 'NULL::text' END
                || ' AS timezone, u.created_at, '
                || CASE WHEN v_has_updated THEN 'u.updated_at'
                        ELSE 'NULL::timestamptz' END
                || ' AS updated_at '
                || 'FROM public.users u WHERE u.id = $1';

            RETURN QUERY EXECUTE v_sql USING p_user_id;
        END;
        $kit_admin$"
    );
    tx.query(laravel::db::AssertSqlSafe(sql))
        .statement()
        .await?;
    grant_execute(tx, "kit_admin_get_user(UUID)").await
}

async fn create_list_accounts(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    let sql = format!(
        "CREATE FUNCTION kit_admin_list_accounts(
            p_search TEXT,
            p_kind TEXT,
            p_limit INTEGER,
            p_offset INTEGER
        )
        RETURNS TABLE (
            id UUID,
            kind TEXT,
            name TEXT,
            slug TEXT,
            owner_user_id UUID,
            owner_email TEXT,
            member_count BIGINT,
            created_at TIMESTAMPTZ,
            total_count BIGINT
        )
        LANGUAGE plpgsql
        STABLE
        SECURITY DEFINER
        SET search_path = pg_catalog, public, pg_temp
        AS $kit_admin$
        DECLARE
            v_limit INTEGER;
            v_offset INTEGER;
            v_search TEXT;
            v_pattern TEXT;
            v_kind TEXT;
            v_has_users BOOLEAN := FALSE;
            v_has_memberships BOOLEAN := FALSE;
            v_sql TEXT;
        BEGIN
{GUARD}

            IF to_regclass('public.accounts') IS NULL THEN
                RETURN;
            END IF;

            v_limit := LEAST(GREATEST(COALESCE(p_limit, 25), 1), 100);
            v_offset := GREATEST(COALESCE(p_offset, 0), 0);
            v_search := btrim(COALESCE(p_search, ''));
            v_kind := btrim(COALESCE(p_kind, ''));
            v_pattern := '%' || replace(replace(replace(v_search, '\\', '\\\\'), '%', '\\%'), '_',
                '\\_') || '%';
            v_has_users := to_regclass('public.users') IS NOT NULL;
            v_has_memberships := to_regclass('public.account_memberships') IS NOT NULL;

            v_sql := 'SELECT a.id, a.kind, a.name, a.slug, a.owner_user_id, '
                || CASE WHEN v_has_users THEN 'owner.email' ELSE 'NULL::text' END
                || ' AS owner_email, '
                || CASE WHEN v_has_memberships
                        THEN '(SELECT count(*) FROM public.account_memberships m WHERE m.account_id = a.id)'
                        ELSE '0::bigint' END
                || ' AS member_count, a.created_at, (count(*) OVER ())::bigint AS total_count '
                || 'FROM public.accounts a '
                || CASE WHEN v_has_users
                        THEN 'LEFT JOIN public.users owner ON owner.id = a.owner_user_id '
                        ELSE '' END
                || 'WHERE ($1 = '''' OR a.name ILIKE $2 ESCAPE ''\\'' OR a.slug ILIKE $2 ESCAPE ''\\'') '
                || 'AND ($3 = '''' OR a.kind = $3) '
                || 'ORDER BY a.created_at DESC, a.id DESC LIMIT $4 OFFSET $5';

            RETURN QUERY EXECUTE v_sql USING v_search, v_pattern, v_kind, v_limit, v_offset;
        END;
        $kit_admin$"
    );
    tx.query(laravel::db::AssertSqlSafe(sql))
        .statement()
        .await?;
    grant_execute(tx, "kit_admin_list_accounts(TEXT, TEXT, INTEGER, INTEGER)").await
}

async fn create_list_subscriptions(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    let sql = format!(
        "CREATE FUNCTION kit_admin_list_subscriptions(
            p_status TEXT,
            p_provider TEXT,
            p_limit INTEGER,
            p_offset INTEGER
        )
        RETURNS TABLE (
            id UUID,
            account_id UUID,
            provider TEXT,
            environment TEXT,
            provider_subscription_id TEXT,
            plan_key TEXT,
            status TEXT,
            payment_method_kind TEXT,
            billing_interval TEXT,
            amount_minor BIGINT,
            currency TEXT,
            current_period_end TIMESTAMPTZ,
            cancel_at_period_end BOOLEAN,
            created_at TIMESTAMPTZ,
            total_count BIGINT
        )
        LANGUAGE plpgsql
        STABLE
        SECURITY DEFINER
        SET search_path = pg_catalog, public, pg_temp
        AS $kit_admin$
        DECLARE
            v_limit INTEGER;
            v_offset INTEGER;
            v_status TEXT;
            v_provider TEXT;
        BEGIN
{GUARD}

            IF to_regclass('public.billing_subscriptions') IS NULL THEN
                RETURN;
            END IF;

            v_limit := LEAST(GREATEST(COALESCE(p_limit, 25), 1), 100);
            v_offset := GREATEST(COALESCE(p_offset, 0), 0);
            v_status := btrim(COALESCE(p_status, ''));
            v_provider := btrim(COALESCE(p_provider, ''));

            RETURN QUERY
            SELECT s.id,
                   s.account_id,
                   s.provider::text,
                   s.environment::text,
                   s.provider_subscription_id::text,
                   s.plan_key,
                   s.status::text,
                   s.payment_method_kind::text,
                   s.\"interval\"::text AS billing_interval,
                   s.amount_minor,
                   s.currency::text AS currency,
                   s.current_period_end,
                   s.cancel_at_period_end,
                   s.created_at,
                   (count(*) OVER ())::bigint AS total_count
            FROM public.billing_subscriptions s
            WHERE (v_status = '' OR s.status = v_status)
              AND (v_provider = '' OR s.provider = v_provider)
            ORDER BY s.created_at DESC, s.id DESC
            LIMIT v_limit OFFSET v_offset;
        END;
        $kit_admin$"
    );
    tx.query(laravel::db::AssertSqlSafe(sql))
        .statement()
        .await?;
    grant_execute(
        tx,
        "kit_admin_list_subscriptions(TEXT, TEXT, INTEGER, INTEGER)",
    )
    .await
}

async fn create_list_payments(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    let sql = format!(
        "CREATE FUNCTION kit_admin_list_payments(
            p_status TEXT,
            p_provider TEXT,
            p_limit INTEGER,
            p_offset INTEGER
        )
        RETURNS TABLE (
            id UUID,
            account_id UUID,
            provider TEXT,
            environment TEXT,
            provider_payment_id TEXT,
            kind TEXT,
            status TEXT,
            amount_minor BIGINT,
            refunded_minor BIGINT,
            currency TEXT,
            paid_at TIMESTAMPTZ,
            created_at TIMESTAMPTZ,
            total_count BIGINT
        )
        LANGUAGE plpgsql
        STABLE
        SECURITY DEFINER
        SET search_path = pg_catalog, public, pg_temp
        AS $kit_admin$
        DECLARE
            v_limit INTEGER;
            v_offset INTEGER;
            v_status TEXT;
            v_provider TEXT;
        BEGIN
{GUARD}

            IF to_regclass('public.billing_payments') IS NULL THEN
                RETURN;
            END IF;

            v_limit := LEAST(GREATEST(COALESCE(p_limit, 25), 1), 100);
            v_offset := GREATEST(COALESCE(p_offset, 0), 0);
            v_status := btrim(COALESCE(p_status, ''));
            v_provider := btrim(COALESCE(p_provider, ''));

            RETURN QUERY
            SELECT p.id,
                   p.account_id,
                   p.provider::text,
                   p.environment::text,
                   p.provider_payment_id::text,
                   p.kind::text,
                   p.status::text,
                   p.amount_minor,
                   p.refunded_minor,
                   p.currency::text AS currency,
                   p.paid_at,
                   p.created_at,
                   (count(*) OVER ())::bigint AS total_count
            FROM public.billing_payments p
            WHERE (v_status = '' OR p.status = v_status)
              AND (v_provider = '' OR p.provider = v_provider)
            ORDER BY p.created_at DESC, p.id DESC
            LIMIT v_limit OFFSET v_offset;
        END;
        $kit_admin$"
    );
    tx.query(laravel::db::AssertSqlSafe(sql))
        .statement()
        .await?;
    grant_execute(tx, "kit_admin_list_payments(TEXT, TEXT, INTEGER, INTEGER)").await
}

async fn create_list_jobs(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    let sql = format!(
        "CREATE FUNCTION kit_admin_list_jobs(
            p_queue TEXT,
            p_limit INTEGER,
            p_offset INTEGER
        )
        RETURNS TABLE (
            id BIGINT,
            queue TEXT,
            attempts INTEGER,
            reserved_at TIMESTAMPTZ,
            available_at TIMESTAMPTZ,
            created_at TIMESTAMPTZ,
            total_count BIGINT
        )
        LANGUAGE plpgsql
        STABLE
        SECURITY DEFINER
        SET search_path = pg_catalog, public, pg_temp
        AS $kit_admin$
        DECLARE
            v_limit INTEGER;
            v_offset INTEGER;
            v_queue TEXT;
        BEGIN
{GUARD}

            IF to_regclass('public.jobs') IS NULL THEN
                RETURN;
            END IF;

            v_limit := LEAST(GREATEST(COALESCE(p_limit, 25), 1), 100);
            v_offset := GREATEST(COALESCE(p_offset, 0), 0);
            v_queue := btrim(COALESCE(p_queue, ''));

            RETURN QUERY
            SELECT j.id,
                   j.queue::text AS queue,
                   j.attempts,
                   j.reserved_at AT TIME ZONE 'UTC' AS reserved_at,
                   j.available_at AT TIME ZONE 'UTC' AS available_at,
                   j.created_at AT TIME ZONE 'UTC' AS created_at,
                   (count(*) OVER ())::bigint AS total_count
            FROM public.jobs j
            WHERE (v_queue = '' OR j.queue = v_queue)
            ORDER BY j.id DESC
            LIMIT v_limit OFFSET v_offset;
        END;
        $kit_admin$"
    );
    tx.query(laravel::db::AssertSqlSafe(sql))
        .statement()
        .await?;
    grant_execute(tx, "kit_admin_list_jobs(TEXT, INTEGER, INTEGER)").await
}

async fn create_list_failed_jobs(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    let sql = format!(
        "CREATE FUNCTION kit_admin_list_failed_jobs(
            p_queue TEXT,
            p_limit INTEGER,
            p_offset INTEGER
        )
        RETURNS TABLE (
            id BIGINT,
            job_id TEXT,
            connection TEXT,
            queue TEXT,
            error_summary TEXT,
            failed_at TIMESTAMPTZ,
            total_count BIGINT
        )
        LANGUAGE plpgsql
        STABLE
        SECURITY DEFINER
        SET search_path = pg_catalog, public, pg_temp
        AS $kit_admin$
        DECLARE
            v_limit INTEGER;
            v_offset INTEGER;
            v_queue TEXT;
        BEGIN
{GUARD}

            IF to_regclass('public.failed_jobs') IS NULL THEN
                RETURN;
            END IF;

            v_limit := LEAST(GREATEST(COALESCE(p_limit, 25), 1), 100);
            v_offset := GREATEST(COALESCE(p_offset, 0), 0);
            v_queue := btrim(COALESCE(p_queue, ''));

            RETURN QUERY
            SELECT f.id,
                   f.job_id::text AS job_id,
                   f.connection::text AS connection,
                   f.queue::text AS queue,
                   left(f.error, 500) AS error_summary,
                   f.failed_at AT TIME ZONE 'UTC' AS failed_at,
                   (count(*) OVER ())::bigint AS total_count
            FROM public.failed_jobs f
            WHERE (v_queue = '' OR f.queue = v_queue)
            ORDER BY f.failed_at DESC, f.id DESC
            LIMIT v_limit OFFSET v_offset;
        END;
        $kit_admin$"
    );
    tx.query(laravel::db::AssertSqlSafe(sql))
        .statement()
        .await?;
    grant_execute(tx, "kit_admin_list_failed_jobs(TEXT, INTEGER, INTEGER)").await
}

async fn grant_execute(tx: &mut Transaction<'_>, signature: &str) -> laravel::Result<()> {
    tx.query(laravel::db::AssertSqlSafe(format!(
        "REVOKE ALL ON FUNCTION {signature} FROM PUBLIC"
    )))
    .statement()
    .await?;
    tx.query(laravel::db::AssertSqlSafe(format!(
        "DO $$
        BEGIN
            IF EXISTS (SELECT 1 FROM pg_roles WHERE rolname = 'app_user') THEN
                GRANT EXECUTE ON FUNCTION {signature} TO app_user;
            END IF;
        END $$"
    )))
    .statement()
    .await?;
    Ok(())
}
