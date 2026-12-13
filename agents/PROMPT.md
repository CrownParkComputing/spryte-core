---

# How to work

- This worktree is your own branch. Commit your work here. Do not merge to
  `main` and do not touch another branch: the operator merges.
- Everything you may read is `corpus/` - the 3DO Company's own material: the
  SDK headers, the patents, the hardware documents and their text
  extractions - plus the brief above. The PDFs are the authority; the text
  extractions are a convenience.
- **Do not consult any other 3DO emulator's implementation** - not in this
  repository, not elsewhere on this machine, and not on the internet. Do not
  search the internet for an implementation. Your shell has no network.
- Where the brief above and the corpus disagree, the corpus wins, and the
  disagreement is recorded in the ledger row's `notes`.
- Implement only what the corpus states. Where it is silent, say so in a
  comment, choose a behaviour deliberately, and record the choice in the
  ledger row's `notes` together with what would settle it.
- Keep the SPDX header of every file you touch. New files carry `MIT`.
- Comment each routine with its citation: `//! Authority: <document>, <section>.`

# What to deliver

1. The implementation, in the files the brief names.
2. The unit test the ledger row names. It asserts what the cited passage
   states - not what you think the hardware does. It must fail if the
   implementation is wrong, and it must not depend on the rest of the core.
3. The ledger rows in `spec/ledger.toml`: `status = "unit"`, `unit_test` set
   to the test's path (`crates/core/src/x.rs::module::test_name`),
   `implementer` set to "OpenAI Codex (gpt-6.1-sol), from the corpus only",
   `date` set to "2026-11-22", and `notes` recording every gap the corpus
   does not settle and what would settle it.
4. A page for the module at `docs/modules/<module>.md`, and an entry in
   `docs/SUMMARY.md` when the module is new.
5. Everything committed on this branch. Commit it with `git commit` from
   the shell. If the sandbox refuses to write the repository's metadata,
   leave the work in the tree and say so in your final note: the operator
   will commit it for you.

# The gate

Your work is finished when this passes:

    ./check.sh

Run it. When it fails, read the failure, read the cited passage again, and
fix the implementation - never weaken a test to make it pass. `cargo fmt`
and `cargo clippy` are part of the gate: leave the code formatted and
lint-free.

End the run with a short note: what you implemented, what the corpus does
not settle, and anything you left out.
