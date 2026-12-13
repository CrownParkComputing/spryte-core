# Brief 023 — the reset process, in the machine that exists

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routine:** `machine.reset` (revised)

## What this is

Two implementers have written a reset, and the machine needs one.

- The first wrote `machine.reset` from the corpus that existed then: the
  *Opera Hardware Addresses* document's `(R)` markers, and the chip
  routines' own reset decisions. It lives in `crates/core/src/machine.rs`
  beside `machine.run`, the loop that runs the chips.
- The second wrote a reset from the passage that actually specifies it:
  *Opera Hardware Specification*, 18 August 1993, sections 6.0-6.2
  (`corpus/text/opera_specification_1993-08-18.txt`) — the five kinds of
  reset, the status bits each leaves, the state during reset, and the
  release. That work is on the branch `feature/reset`, in
  `crates/core/src/machine.rs` and the ledger row `machine.reset`.

**`machine.reset`** — one reset, in one machine: the specification's
process, living in the machine that runs the chips.

## What you must write

Integrate the two, in `crates/core/src/machine.rs`:

- Take the reset model from `feature/reset` — the kinds of reset, the
  entry and release conditions, the status bits, the held state. It is
  the more specific account and it is the one the corpus now supports.
- Keep `machine.run` — the loop that executes instructions through the
  bus, advances the chips and captures the frame. The reset agent's
  version of `machine.rs` had no loop, because its branch had no machine
  to run; do not lose the loop.
- Make the two fit: the reset must leave the machine in a state the loop
  can start from, and the loop's chip wiring must be reachable from the
  reset. Where the two disagree about a chip's state after reset, the
  specification wins, and the disagreement is recorded in the ledger
  row's notes.

The two versions are in this repository's history, so read them:

```
git show feature/reset:crates/core/src/machine.rs
git show feature/reset:spec/ledger.toml
```

Read them as **this project's own work** — they are the same project's
clean-room implementations, and reading them is not the thing the
quarantine forbids. The quarantine forbids any other 3DO emulator's
source, in this repository or anywhere else, and the internet.

## Constraints

- Implement only what the corpus states. Where it is silent, say so in a
  comment and record the choice.
- Do not consult any other 3DO emulator's source, in this repository or
  anywhere else, and do not search the internet for an implementation.
- Write the unit test named in the ledger row. The test asserts what the
  cited passage states.
- Comment the routine with the citation: `//! Authority: <document>, <section>.`
- New files carry `MIT` — the work is yours.

## Deliver

The integrated `machine.rs`, the tests, the ledger row for
`machine.reset` — with the authority pointing at the specification and
the notes recording what the earlier revision got wrong — and the section
for `docs/modules/machine.md` that says what the machine does at reset.
