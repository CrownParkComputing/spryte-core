#!/usr/bin/env bash
# The local gate. Everything CI would run, runnable here.
#
#   ./check.sh          format, lint, tests, ledger checks, the book
#   ./check.sh --quick  skip the linter and the book
#
# This is the script that decides whether a routine may claim a stage:
# `ledger-gen --check` fails if the ledger claims a test that does not exist
# or a trace that is not in the tree.
set -uo pipefail

cd "$(dirname "$0")"
QUICK=0
[ "${1:-}" = "--quick" ] && QUICK=1

fail=0
step() {
  printf '\n=== %s ===\n' "$1"
}
record() {
  if [ "$1" -eq 0 ]; then
    printf 'ok: %s\n' "$2"
  else
    printf 'FAILED: %s\n' "$2"
    fail=1
  fi
}

step "corpus"
# The corpus is third-party material that is fetched, not stored here; a
# few tests read corpus/sdk. Files already present are not downloaded again.
corpus/fetch.sh
record $? "corpus fetched and verified"

step "format"
cargo fmt --all -- --check
record $? "cargo fmt"

if [ "$QUICK" -eq 0 ]; then
  step "lint"
  cargo clippy --workspace --all-targets -- -D warnings
  record $? "cargo clippy"
fi

step "tests"
cargo test --workspace
record $? "cargo test"

step "ledger"
cargo run -q -p ledger-gen -- --check
record $? "ledger claims match the tree"

step "ledger is current"
# The generated pages must match what the ledger says. Compare the pages
# against a fresh generation rather than against git, so that work in the
# tree is not mistaken for staleness.
tmp=$(mktemp -d)
mkdir -p "$tmp/ledger"
cp docs/ledger.md "$tmp/ledger.md" 2>/dev/null
cp docs/ledger/*.md "$tmp/ledger/" 2>/dev/null
cargo run -q -p ledger-gen
if diff -q "$tmp/ledger.md" docs/ledger.md >/dev/null 2>&1 &&
   diff -rq "$tmp/ledger" docs/ledger >/dev/null 2>&1; then
  record 0 "generated pages match the ledger"
else
  echo "the generated pages were stale and have been rewritten - commit them"
  diff -rq "$tmp" docs 2>/dev/null | head -10
  record 1 "generated pages match the ledger"
fi
rm -rf "$tmp"

if [ "$QUICK" -eq 0 ] && [ -x rom/build.sh ] && command -v clang >/dev/null; then
  step "rom"
  ./rom/build.sh --check
  record $? "the ROM image matches its source"
  ./rom/demo/build.sh --check
  record $? "the demonstration image matches its source"
fi

if [ "$QUICK" -eq 0 ] && command -v mdbook >/dev/null; then
  step "book"
  cp CLEAN-ROOM.md docs/clean-room.md
  mdbook build docs -d book
  record $? "mdbook build"
elif [ "$QUICK" -eq 0 ]; then
  printf '\n(skipping the book: mdbook is not installed; cargo install mdbook --version "^0.4")\n'
fi

printf '\n'
if [ "$fail" -eq 0 ]; then
  echo "check: everything passes"
else
  echo "check: something failed"
fi
exit "$fail"
