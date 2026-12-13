<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# Brief 053 — whether four rows may honestly reach `integrated`

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routine:** `madam.player_bus`, `madam.ppmp`, `sport.cbr`, `harness.selftest`

## What this is

`SCOPE.md` defines the stages: `unit` = tested against the specification;
`traced` = a golden trace captured from the real FZ-1 agrees (the ledger no
longer has that stage — corroboration goes in `integration` instead);
`integrated` = **wired into the machine and exercised by a title**.

Four rows sit at `unit` today: `madam.player_bus`, `madam.ppmp`,
`sport.cbr` and `harness.selftest`. A branch in the maintainer's repository
(`aideck/42427f54/1`) once proposed promoting all four to `integrated`. That
branch was **rejected**: it also carried a second, conflicting cel
implementation that broke two existing tests, and its ledger rows did not
match the tree. The promotions were not separately evidenced.

Your job is to decide, row by row, whether `integrated` is true *now*, in the
tree as it stands, and to record the evidence either way.

## What `integrated` requires here

- The routine is called by the machine's own execution path — not only by a
  test — so that a program running on the machine reaches it.
- Something exercised it: the ROM self-test, a title's own code, or the
  harness's own run, with a **named command and a measured result**.
- The ledger row's `notes` name that command and that result, and its
  `integration` field names the evidence.

An honest "no, it is not integrated yet" is a complete answer. Advancing a
row that is not wired in, or whose only evidence is its own unit test, is
not.

## What the corpus settles

- The routines' own rows in `spec/ledger.toml` carry their corpus authority
  and their unit tests. Keep those; you are deciding the *stage*, not
  rewriting the behaviour.
- **Opera Hardware Specification**, 1993-08-18, §6.1.2 (p.113) for what the
  ROM does at reset; **Panasonic FZ-1 Technical Guide (US)** §4-3-3 for the
  drive's command framing, if a CBR or drive row needs it.

## What you must write

1. For each of the four rows: is it reached from the machine's execution
   path? Trace it and say which path, naming the function that calls it.
2. For each row: what ran it, and what was measured? Give the exact command
   and the exact numbers you observed, and keep the log under
   `target/` in your clone.
3. Then set the stage honestly:
   - `integrated` only if both conditions above hold, with the evidence
     named in `notes` and in `integration`;
   - otherwise leave it `unit` and say in `notes` precisely what is missing
     (which caller, which exercise) and what would settle it.
4. Update `SCOPE.md`'s measured-state section with the counts you measured
   (how many rows at each stage), and the compatibility table
   (`docs/compatibility.md`) if a row's stage changes what a reader may claim
   about a title.
5. Regenerate the ledger pages (`cargo run -p ledger-gen`).

## Constraints

- Do not implement, extend or "fix" any routine to make a promotion true.
  If a row is not integrated, it stays at `unit` with an honest note.
- Do not read another emulator, another project tree, an internet
  implementation, or any ROM source.
- Do not read the maintainer's working tree
  `$HOME/projects/cleanroom-3do`; work in your own clone.
- Do not modify `check.sh`, `tools/ledger-gen`, or the gate's expectations.
- Never write to `/tmp`; keep scratch inside your clone.

## Verify

```
./check.sh
```

must end with `check: everything passes`. Commit your work on your branch.
