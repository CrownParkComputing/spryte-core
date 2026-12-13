# Brief 015 — the machine

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routines:** `machine.reset`, `machine.run`

## What this is

The chips exist; nothing runs them yet. This is the routine that puts them
together: the machine, reset, and the loop that runs it.

**`machine.reset`** — the machine's state at reset: every chip in the
state the corpus says it powers up in.

**`machine.run`** — the loop: the CPU executes, its accesses go through
the bus, the chips answer, and the frame is drawn.

## What the corpus settles

The reset state of each chip is documented, chip by chip, in *Opera
Hardware Addresses*, 1993-10-20 — section 2.4 "CLIO" (the "(R)" markers,
pp.22-32), section 2.1 "MADAM" (pp.8-13) and section 2.3 "SVF" (p.19).
Each chip's own routine already records what the corpus says its reset
state is: `crates/core/src/clio.rs`, `crates/core/src/memory.rs`,
`crates/core/src/madam/`, `crates/core/src/dsp.rs`, `crates/core/src/sport.rs`.
Read them; do not re-decide what they decided.

The address decode and the bus rules are in `crates/core/src/memory.rs`.
The CPU is in `crates/core/src/arm60.rs`, and it reports its bus cycles.
The harness in `crates/harness/src/lib.rs` defines the `Device` trait the
machine is expected to satisfy: `read`, `write`, `idle`.

## What it does not settle, and what you must record

How the chips are wired to each other, and how the loop is ordered, is
**new work by this project** — there is no passage that states it. Choose
it deliberately, say what you chose and why in the module's documentation,
and record in the ledger row's notes that it is project wiring rather than
a passage the corpus states. Where the corpus is silent about a chip's
reset value, say so rather than inventing one.

## The rule

The machine has two profiles, and the rule between them is in
`CLEAN-ROOM.md` section 6: the hardware's behaviour is fixed, and an
optimisation may change how the work is done but never what the hardware
does. `crates/core/src/profile.rs` says which work may be skipped.

## What you must write

`crates/core/src/machine.rs`: the machine, its reset state, and its loop.
It implements the harness's `Device` trait.

## Constraints

- Implement only what the corpus states, and only what this brief adds.
  Where either is silent, say so in a comment and record the choice.
- Do not consult any other 3DO emulator's source, in this repository or
  anywhere else, and do not search the internet for an implementation.
- Write the unit test named in the ledger row. The test asserts what the
  cited passage states — for the reset state, that is what the document's
  "(R)" markers say; for the loop, what this brief and `CLEAN-ROOM.md`
  section 6 say.
- Comment the routine with the citation: `//! Authority: <document>, <section>.`
- New files carry `MIT` — the work is yours.

## Deliver

The file, the tests, the ledger rows, and a section for
`docs/modules/machine.md` that says what the machine is made of and how
the loop is ordered.
