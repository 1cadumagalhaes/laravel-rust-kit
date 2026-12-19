#!/usr/bin/env bash
# Deterministic compile/test matrix for the ten ecosystem crates against laravel-rust =0.4.0.
#
# Usage: scripts/run-matrix.sh
# Logs:  target/matrix-logs/<cell>.{check,test}.log
# Exit:  0 when all matrix cells pass, 1 if any matrix cell fails unexpectedly (`incompatible/*`
#        negative proofs remain informational and do not fail the script).
set -u

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"

LOG_DIR="$ROOT/target/matrix-logs"
mkdir -p "$LOG_DIR"
export CARGO_TERM_COLOR=never

# Cell name | features forwarded to crates-audit.
CELLS=(
  "baseline-pg|pg"
  "baseline-pg-ses|pg,ses"
  "baseline-sqlite|sqlite"
  "laravel-fortify-pg|pg,fortify"
  "laravel-passkey-pg|pg,passkey"
  "laravel-rust-fortify-pg|pg,rust-fortify"
  "laravel-rust-fortify-sqlite|sqlite,rust-fortify"
  "spatie-laravel-permission-pg|pg,permission"
  "spatie-laravel-activitylog-pg|pg,activitylog"
  "spatie-laravel-package-tools-pg|pg,package-tools"
  "spatie-laravel-package-tools-sqlite|sqlite,package-tools"
  "spatie-laravel-query-builder-pg|pg,query-builder"
  "laravel-cashier-pg|pg,cashier"
  "laravel-sanctum-pg|pg,sanctum"
  "laravel-mcp-pg|pg,mcp"
  "combined-postgres|combined-postgres"
)

count_tests() {
  awk '
    /^test result:/ {
      for (i = 1; i <= NF; i++) {
        if ($i == "passed;") passed += $(i - 1)
        else if ($i == "failed;") failed += $(i - 1)
        else if ($i == "ignored;") ignored += $(i - 1)
      }
    }
    END { printf "%d/%d/%d", passed + 0, failed + 0, ignored + 0 }
  ' "$1"
}

status_note() {
  local check_rc="$1" test_rc="$2" name="$3"
  if [[ "$check_rc" -eq 0 && "$test_rc" -eq 0 ]]; then
    echo "ok"
  else
    echo "see target/matrix-logs/${name}.check.log / .test.log"
  fi
}

echo "Running compile/test matrix against \`laravel-rust = \"=0.4.0\"\`..."
echo "Commands: cargo check --locked --no-default-features --features <features>; cargo test --locked --no-default-features --features <features>"
echo "(for incompatible/<name>: cargo check / cargo test run in that directory with CARGO_TARGET_DIR=target/incompatible-<name>)"
echo ""

ROWS=()
FAILURES=0

for entry in "${CELLS[@]}"; do
  name="${entry%%|*}"
  features="${entry#*|}"
  check_log="$LOG_DIR/${name}.check.log"
  test_log="$LOG_DIR/${name}.test.log"

  printf '  %-38s ' "$name"
  cargo check --locked --no-default-features --features "$features" >"$check_log" 2>&1
  check_rc=$?
  cargo test --locked --no-default-features --features "$features" >"$test_log" 2>&1
  test_rc=$?
  counts="$(count_tests "$test_log")"
  if [[ "$check_rc" -ne 0 || "$test_rc" -ne 0 ]]; then
    FAILURES=$((FAILURES + 1))
  fi

  printf 'check=%d test=%d (%s)\n' "$check_rc" "$test_rc" "$counts"
  note="$(status_note "$check_rc" "$test_rc" "$name")"
  ROWS+=("| $name | \`--features $features\` | $check_rc | $test_rc | $counts | $note |")
done

# Standalone negative-proof crates under incompatible/<name>/. Each is a separate Cargo project
# (excluded from this workspace) used only to record a real resolution/compile failure.
if [[ -d "$ROOT/incompatible" ]]; then
  for crate_dir in "$ROOT"/incompatible/*/; do
    [[ -f "${crate_dir}Cargo.toml" ]] || continue
    name="incompatible-$(basename "$crate_dir")"
    rel_dir="incompatible/$(basename "$crate_dir")"
    check_log="$LOG_DIR/${name}.check.log"
    test_log="$LOG_DIR/${name}.test.log"
    target_dir="$ROOT/target/incompatible-$(basename "$crate_dir")"

    printf '  %-38s ' "$name"
    (
      cd "$crate_dir" || exit 2
      CARGO_TARGET_DIR="$target_dir" cargo check >"$check_log" 2>&1
    )
    check_rc=$?
    (
      cd "$crate_dir" || exit 2
      CARGO_TARGET_DIR="$target_dir" cargo test >"$test_log" 2>&1
    )
    test_rc=$?
    counts="$(count_tests "$test_log")"
    printf 'check=%d test=%d (%s) [negative proof]\n' "$check_rc" "$test_rc" "$counts"
    ROWS+=("| $name | \`$rel_dir\` | $check_rc | $test_rc | $counts | negative proof (failure expected; see target/matrix-logs/${name}.check.log) |")
  done
fi

echo ""
echo "| Cell | Features / dir | cargo check | cargo test | Tests (passed/failed/ignored) | Notes |"
echo "| --- | --- | ---: | ---: | ---: | --- |"
for row in "${ROWS[@]}"; do
  echo "$row"
done
echo ""
echo "Matrix done: ${#ROWS[@]} cells reported, ${FAILURES} unexpected failing cell(s). Logs: target/matrix-logs/"
if [[ "$FAILURES" -ne 0 ]]; then
  exit 1
fi
exit 0
