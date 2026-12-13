#!/usr/bin/env bash
# SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0
# Run an implementer on a routine, in its own copy of the tree, and leave
# the work committed on a branch for review.
#
#   tools/codex-agent.sh <branch> <brief.md> [instruction...]
#
# The implementer is Codex: a fresh agent that has read nothing but the
# corpus and its brief, so it satisfies the quarantine the project keeps.
# Four things make that true rather than merely intended:
#
#   - it works in its own clone, on its own branch, and cannot see
#     another implementer's branch;
#   - its shell runs under the workspace-write sandbox with the network
#     turned off, so it cannot fetch another emulator's source;
#   - the sandbox can write only inside its own copy, which is why it is a
#     copy and not a worktree: a worktree keeps its metadata in the main
#     repository's .git, which the sandbox will not let it write;
#   - the prompt forbids consulting any implementation, and the corpus is
#     the only material in the tree that says what the hardware does.
#
# The agent is told to finish by passing ./check.sh, and the operator
# (a reviewer, not an implementer) merges the branch afterwards:
#
#   git fetch "$AGENTDIR" "$BRANCH:$BRANCH" && git merge --no-ff "$BRANCH"
set -euo pipefail

REPO=$(cd "$(dirname "$0")/.." && pwd)
BRANCH=${1:?usage: codex-agent.sh <branch> <brief.md> [instruction]}
BRIEF=${2:?usage: codex-agent.sh <branch> <brief.md> [instruction]}
shift 2
EXTRA="$*"

LOGDIR=${CODEX_LOG_DIR:-$HOME/ai-scratch/codex}
SAFE=${BRANCH//\//-}
AGENTDIR=${CODEX_AGENT_DIR:-$HOME/projects/agents/${BRANCH#feature/}}
mkdir -p "$LOGDIR"

cd "$REPO"

if [ ! -d "$AGENTDIR/.git" ]; then
  echo "== clone $AGENTDIR on $BRANCH"
  git clone --shared --quiet "$REPO" "$AGENTDIR"
  git -C "$AGENTDIR" switch -c "$BRANCH" origin/main
fi

PROMPT=$(CODEX_LOG_DIR="$LOGDIR" CODEX_AGENT_DIR="$AGENTDIR" bash "$REPO/tools/make-prompt.sh" "$BRANCH" "$BRIEF" "$EXTRA")

echo "== running codex in $AGENTDIR"
cd "$AGENTDIR"
mkdir -p "$AGENTDIR/target/agent-tmp"
export TMPDIR="$AGENTDIR/target/agent-tmp"
if [ "${CODEX_PROMPT_ONLY:-0}" = "1" ]; then
  echo "== prompt only: $PROMPT"
  exit 0
fi
codex exec \
  --skip-git-repo-check \
  --trust \
  -s workspace-write \
  -c approval_policy='"never"' \
  -c sandbox_workspace_write.network_access=false \
  -C "$AGENTDIR" \
  -o "$LOGDIR/$SAFE.last.md" \
  - < "$PROMPT" 2>&1 | tee "$LOGDIR/$SAFE.log"

echo
echo "== branch $BRANCH:"
git -C "$AGENTDIR" log --oneline origin/main.."$BRANCH"
echo "== last message:"
cat "$LOGDIR/$SAFE.last.md"
