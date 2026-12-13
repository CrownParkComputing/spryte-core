#!/usr/bin/env bash
# SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0
# Merge an implementer's branch into main, and keep the history honest.
#
#   tools/merge-agent.sh feature/madam [agent-copy]
#
# Each implementer works in its own copy of the tree, on its own branch, so
# two of them never touch the same file. Two things do collide when the
# branches come together: `crates/core/src/lib.rs`, where each adds its
# module, and `spec/ledger.toml`, where each adds its rows. This merges
# both by hand rather than by machine, and then runs the gate.
#
# The second argument is the directory the implementer worked in, when its
# branch is not in this repository: the branch is fetched from it under the
# name "<branch>-agent" and that is what is merged.
set -euo pipefail

BRANCH=${1:?usage: merge-agent.sh <branch> [agent-copy]}
AGENTCOPY=${2:-}
cd "$(dirname "$0")/.."

if [ "$BRANCH" = "--finish" ]; then
  # The conflicts have been resolved by hand and staged: regenerate the
  # pages the ledger produces and run the gate over the result.
  echo "== regenerating the ledger pages"
  cargo run -q -p ledger-gen
  echo "== the gate"
  ./check.sh
  echo
  echo "The gate passes. Commit the merge:"
  echo "  git commit -m 'The <module> routines'"
  exit 0
fi

if ! git diff --quiet || ! git diff --cached --quiet; then
  echo "the working tree is not clean; commit or stash first" >&2
  exit 1
fi

if [ -n "$AGENTCOPY" ]; then
  echo "== fetching $BRANCH from $AGENTCOPY"
  git fetch "$AGENTCOPY" "$BRANCH:refs/heads/$BRANCH-agent"
  BRANCH="$BRANCH-agent"
fi

echo "== merging $BRANCH"
git merge --no-commit --no-ff "$BRANCH" || {
  echo
  echo "The merge needs a hand. The usual conflicts are:"
  echo "  crates/core/src/lib.rs   - each implementer adds a module"
  echo "  spec/ledger.toml         - each implementer adds rows"
  echo "  docs/ledger/*.md         - generated; regenerate afterwards"
  echo
  echo "Resolve them, then:"
  echo "  git add -A && git commit -m 'The <module> routines'"
  echo "  tools/merge-agent.sh --finish"
  exit 1
}

echo "== regenerating the ledger pages"
cargo run -q -p ledger-gen

echo "== the gate"
./check.sh

echo
echo "The merge is staged and the gate passes. Commit it:"
echo "  git commit -m 'The <module> routines'"
