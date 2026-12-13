# Brief 019 — the reset process

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routine:** `machine.reset` (revised)

## What the hardware does

The 3DO Company was explicit about reset: *Opera Hardware Specification*,
18 August 1993 (`corpus/text/opera_specification_1993-08-18.txt`),
section 6, pages 110-114:

> This is the specific and detailed process for Reset in the Opera
> Hardware. It must be followed ABSOLUTELY IN ALL DETAILS by the hardware
> and software that is related to the reset of the system.

- **6.1 Reset Events** — five kinds of reset: `RESET (R)`,
  `ROLL-OVER-DOGGIE (ROD)`, `DIAG-RESTART (DR)`, `SOFT RESET (SR)` and
  `DIPIR RESET (DIP)`, with four status bits — `PONBIT`, `RODBIT`,
  `DIAGRESBIT`, `DIPIRES` — and what each reset leaves set or cleared.
  "All reset events will set the ROMOVL bit and issue a CPU reset
  signal."
- the state during reset: MCLK's cycle, AMY reset with only the V25M
  clock active, the counters and timers not counting, the ROM OVERLAY
  bit set, `TMUXSEL` running.
- **6.1.1 Entry into Reset** — how software enters each mode, and which
  modes only a physical pin can enter.
- **6.1.2 Release from Reset** — the sequence of release.
- **6.1.3 Post Reset Software** and **6.2 Hardware Initialization
  Processes** — what the software does after, and what the hardware
  initialises.

## What you must write

Revise `machine.reset` in `crates/core/src/machine.rs` against those
passages: the kinds of reset, the status bits they leave, the state
during reset, and the release.

**What you must not do:** do not rewrite the rest of `machine.rs` — the
loop, the chip wiring and the rest are another routine's business. Read
the file first; it holds the house style and it already says what it
decided where the corpus was silent.

If the revision changes what the routine does, its ledger row must say
so: the authority becomes the specification, the notes record what
changed and why, and the unit test must assert what the passage states.

## Constraints

- Implement only what the corpus states. Where it is silent, say so in a
  comment and record the choice — the document itself marks several
  points as unresolved, and those stay unresolved.
- Do not consult any other 3DO emulator's source, in this repository or
  anywhere else, and do not search the internet for an implementation.
- Write the unit test named in the ledger row. The test asserts what the
  cited passage states.
- Comment the routine with the citation: `//! Authority: <document>, <section>.`
- New files carry `MIT` — the work is yours.

## Deliver

The revised routine, the tests, the revised ledger row, and the section
for `docs/modules/machine.md` that says what the machine does at reset.
