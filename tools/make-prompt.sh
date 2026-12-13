#!/usr/bin/env bash
# SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0
# Write the prompt an implementer is given, without running it.
#
#   tools/make-prompt.sh <branch> <brief.md> [instruction...]
#
# The prompt is the brief, then the standing constraints in
# agents/PROMPT.md, then where the implementer is, then any extra
# instruction. tools/codex-agent.sh uses the same file.
set -euo pipefail

REPO=$(cd "$(dirname "$0")/.." && pwd)
BRANCH=${1:?usage: make-prompt.sh <branch> <brief.md> [instruction]}
BRIEF=${2:?usage: make-prompt.sh <branch> <brief.md> [instruction]}
shift 2
EXTRA="$*"

LOGDIR=${CODEX_LOG_DIR:-$HOME/ai-scratch/codex}
SAFE=${BRANCH//\//-}
AGENTDIR=${CODEX_AGENT_DIR:-$HOME/projects/agents/${BRANCH#feature/}}
mkdir -p "$LOGDIR"

PROMPT="$LOGDIR/$SAFE.prompt.md"
{
  cat "$REPO/$BRIEF"
  cat "$REPO/agents/PROMPT.md"
  printf '\n---\n\n# Where you are\n\nYour tree is `%s`, on the branch `%s`. Ignore any\n"Where to work" section in the brief above: this is the place. It is your\nown copy of the repository: the original at $HOME/projects/cleanroom-3do\nis not yours and holds another implementer'"'"'s work. Do not read it, and do\nnot merge to `main`.\n' "$AGENTDIR" "$BRANCH"
  if [ -n "$EXTRA" ]; then
    printf '\n---\n\n# Additional instruction\n\n%s\n' "$EXTRA"
  fi
} > "$PROMPT"

echo "$PROMPT"
