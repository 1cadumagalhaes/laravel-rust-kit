//! Creates the feature flag and experiment tables with UUIDv7 primary keys.

use laravel::db::Transaction;

/// Apply the initial flags schema migration.
///
/// # Errors
///
/// Returns a database error if any DDL statement fails.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "CREATE TABLE feature_flags (
            id UUID PRIMARY KEY,
            flag_key TEXT NOT NULL UNIQUE CHECK (flag_key ~ '^[a-z][a-z0-9._-]{0,127}$'),
            name TEXT NOT NULL,
            description TEXT,
            enabled BOOLEAN NOT NULL DEFAULT false,
            rollout_percentage SMALLINT NOT NULL DEFAULT 0 CHECK (rollout_percentage >= 0 AND rollout_percentage <= 100),
            salt TEXT NOT NULL,
            created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
            updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
        )",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE TABLE flag_rules (
            id UUID PRIMARY KEY,
            flag_id UUID NOT NULL REFERENCES feature_flags(id) ON DELETE CASCADE,
            scope_type TEXT NOT NULL CHECK (scope_type IN ('global', 'account', 'user')),
            scope_id UUID,
            enabled BOOLEAN NOT NULL,
            rollout_percentage SMALLINT CHECK (rollout_percentage IS NULL OR (rollout_percentage >= 0 AND rollout_percentage <= 100)),
            created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
            updated_at TIMESTAMPTZ NOT NULL DEFAULT now(),
            CHECK ((scope_type = 'global' AND scope_id IS NULL) OR (scope_type IN ('account', 'user') AND scope_id IS NOT NULL)),
            UNIQUE NULLS NOT DISTINCT (flag_id, scope_type, scope_id)
        )",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE TABLE experiments (
            id UUID PRIMARY KEY,
            experiment_key TEXT NOT NULL UNIQUE CHECK (experiment_key ~ '^[a-z][a-z0-9._-]{0,127}$'),
            name TEXT NOT NULL,
            description TEXT,
            status TEXT NOT NULL DEFAULT 'draft' CHECK (status IN ('draft', 'running', 'paused', 'completed')),
            salt TEXT NOT NULL,
            variants JSONB NOT NULL CHECK (jsonb_typeof(variants) = 'array' AND jsonb_array_length(variants) > 0),
            traffic_percentage SMALLINT NOT NULL DEFAULT 100 CHECK (traffic_percentage >= 0 AND traffic_percentage <= 100),
            started_at TIMESTAMPTZ,
            ended_at TIMESTAMPTZ,
            created_at TIMESTAMPTZ NOT NULL DEFAULT now(),
            updated_at TIMESTAMPTZ NOT NULL DEFAULT now()
        )",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE TABLE experiment_exposures (
            id UUID PRIMARY KEY,
            experiment_id UUID NOT NULL REFERENCES experiments(id) ON DELETE CASCADE,
            variant_key TEXT NOT NULL,
            subject_type TEXT NOT NULL CHECK (subject_type IN ('account', 'user', 'anonymous')),
            subject_key TEXT NOT NULL CHECK (btrim(subject_key) <> ''),
            first_exposed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
            last_exposed_at TIMESTAMPTZ NOT NULL DEFAULT now(),
            exposure_count BIGINT NOT NULL DEFAULT 1 CHECK (exposure_count >= 1),
            UNIQUE (experiment_id, subject_type, subject_key)
        )",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE INDEX idx_experiment_exposures_exp_variant ON experiment_exposures (experiment_id, variant_key)",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE TABLE experiment_outcomes (
            id UUID PRIMARY KEY,
            experiment_id UUID NOT NULL REFERENCES experiments(id) ON DELETE CASCADE,
            variant_key TEXT NOT NULL,
            subject_type TEXT NOT NULL CHECK (subject_type IN ('account', 'user', 'anonymous')),
            subject_key TEXT NOT NULL CHECK (btrim(subject_key) <> ''),
            outcome_key TEXT NOT NULL CHECK (outcome_key ~ '^[a-z][a-z0-9._-]{0,127}$'),
            value DOUBLE PRECISION CHECK (value IS NULL OR (value <> 'NaN'::double precision AND value <> 'Infinity'::double precision AND value <> '-Infinity'::double precision)),
            idempotency_key TEXT,
            recorded_at TIMESTAMPTZ NOT NULL DEFAULT now()
        )",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE UNIQUE INDEX uq_experiment_outcomes_idempotency
            ON experiment_outcomes (experiment_id, outcome_key, subject_type, subject_key, idempotency_key)
            WHERE idempotency_key IS NOT NULL",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE INDEX idx_experiment_outcomes_exp_variant_key
            ON experiment_outcomes (experiment_id, variant_key, outcome_key)",
    )
    .statement()
    .await?;

    tx.query(
        "CREATE INDEX idx_experiment_outcomes_exp_subject
            ON experiment_outcomes (experiment_id, subject_type, subject_key, outcome_key)",
    )
    .statement()
    .await?;

    Ok(())
}
