#!/usr/bin/env bash
# Run exactly what CI runs, locally. Use before pushing (the pre-push hook does).
#   scripts/check.sh          full check
#   scripts/check.sh --quick  skip the Windows cross-check
set -euo pipefail
cd "$(dirname "$0")/.."
# Note: warnings are denied via clippy args, not RUSTFLAGS. Changing RUSTFLAGS
# forces a full rebuild and fights with editors running plain `cargo test`.

step() { printf '\n\033[1m==> %s\033[0m\n' "$*"; }

step "Format";            cargo fmt --all --check
step "Clippy";            cargo clippy --workspace --all-targets --locked -- -D warnings
step "Tests";             cargo test --workspace --locked
step "Version-bump rules"; scripts/test-next-version.sh >/dev/null && echo ok
if [[ "${1:-}" != "--quick" ]] && rustup target list --installed 2>/dev/null | grep -q x86_64-pc-windows-gnu; then
  step "Windows type-check"; cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-gnu -- -D warnings
fi
printf '\n\033[32mAll checks passed.\033[0m\n'
