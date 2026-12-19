#!/usr/bin/env bash
# Reproduces the dependency counts and cold build times in ../COMPARISON.md.
# Each probe crate holds only that option's dependencies; there is no shared target dir.
set -euo pipefail
cd "$(dirname "$0")"

printf '%-8s %6s %8s\n' option deps build
for option in opt-a opt-b opt-c; do
  deps=$(cargo tree --manifest-path "$option/Cargo.toml" -e normal --prefix none \
    | sed 's/ v.*//' | sort -u | wc -l)

  target="target-$option"
  rm -rf "$target"
  start=$(date +%s%N)
  CARGO_TARGET_DIR="./$target" cargo build --manifest-path "$option/Cargo.toml" --release --quiet
  elapsed=$(( ( $(date +%s%N) - start ) / 1000000 ))
  printf '%-8s %6s %7sms\n' "$option" "$deps" "$elapsed"
  rm -rf "$target"
done
