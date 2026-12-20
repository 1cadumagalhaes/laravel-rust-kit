//! Adds one-time Pay What You Want (PWYW) pricing columns and invariants to
//! `billing_plan_prices`.
//!
//! For `'fixed'` rows, `amount_minor` remains the exact charge amount.
//! For `'pay_what_you_want'` rows, `amount_minor` stores the suggested amount,
//! bounded inclusively by `min_amount_minor` and optional `max_amount_minor`.

use laravel::db::Transaction;

/// Apply the additive PWYW plan-price schema migration.
///
/// # Errors
///
/// Returns a database error if any DDL statement fails.
pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.query(
        "ALTER TABLE billing_plan_prices
            ADD COLUMN pricing_mode TEXT NOT NULL DEFAULT 'fixed'
                CHECK (pricing_mode IN ('fixed', 'pay_what_you_want')),
            ADD COLUMN min_amount_minor BIGINT NOT NULL DEFAULT 0
                CHECK (min_amount_minor >= 0),
            ADD COLUMN max_amount_minor BIGINT
                CHECK (max_amount_minor IS NULL OR max_amount_minor >= min_amount_minor),
            ADD COLUMN preset_amounts_minor JSONB NOT NULL DEFAULT '[]'::jsonb,
            ADD CONSTRAINT billing_plan_prices_pwyw_one_time_check
                CHECK (pricing_mode = 'fixed' OR interval = 'one_time'),
            ADD CONSTRAINT billing_plan_prices_pwyw_suggested_bounds_check
                CHECK (
                    pricing_mode = 'fixed'
                    OR (
                        amount_minor >= min_amount_minor
                        AND (max_amount_minor IS NULL OR amount_minor <= max_amount_minor)
                    )
                ),
            ADD CONSTRAINT billing_plan_prices_presets_array_check
                CHECK (jsonb_typeof(preset_amounts_minor) = 'array')",
    )
    .statement()
    .await?;

    Ok(())
}
