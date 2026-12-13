# Brief 003 — the ARM60 core

**Issued:** 2026-11-21 · **Implementer:** a fresh agent, corpus only
**Routines:** `arm60.core`, `arm60.timing`

## What the hardware does

The 3DO's CPU is an ARM60: an ARM6-family core running ARMv3 at 12.5 MHz,
with no Thumb state, no long multiply and no coprocessor interface.

The corpus for this routine is the three manufacturers' datasheets for the
part, vendored under `corpus/hardware/`:

- `arm60_datasheet_-_gec_plessey_semiconductors.pdf`
- `arm60_datasheet_-_vlsi_technology.pdf`
- `arm60_datasheet_-_zarlink_semiconductor.pdf`

with text extractions in `corpus/text/`, plus
`corpus/hardware/arm_opcode_reference.pdf`, the opcode table as the 3DO's
own documentation had it. ARM's DDI 0100I is cited by name and is not
vendored: ARM publishes it freely and does not allow redistribution.

**`arm60.core`** — the ARMv3 integer core, without Thumb, long multiply or
coprocessor, executes the documented instruction set with the documented
exception behaviour.

**`arm60.timing`** — memory and DMA accesses take the documented number of
cycles, which is what makes a game boot.

## What you must write

`crates/core/src/arm60.rs`: the integer core. Registers, the instruction
decode and execution for the documented encodings, and the exception model.

## Where to work

In the worktree at `$HOME/projects/cr-pbus`, on the branch
`feature/pbus`. Commit there when the routine is done; the manager merges
it. The main checkout has another implementer in it, and the two must not
touch the same files.

## Constraints

- Implement only what the corpus states. Where it is silent, say so in a
  comment and record the choice.
- Do not consult any other 3DO emulator's source, in this repository or
  anywhere else, and do not search the internet for an implementation.
- Do not read the main checkout at `$HOME/projects/cleanroom-3do` -
  another implementer is working there.
- Write the unit test named in the ledger row. The test asserts what the
  cited passage states.
- Comment the routine with the citation: `//! Authority: <document>, <section>.`
- New files carry `MIT` — the work is yours.
- Where the three datasheets disagree, say which one you followed and why,
  and record it in the ledger's notes. The machine being emulated is one
  particular part.

## Scope, honestly

This is the largest routine in the project. The instruction set is the
documented part; the timing is the part a game actually notices. Prefer a
core that is correct on the documented instructions and honest about its
timing over one that guesses at either.

## Deliver

The file, the tests, the ledger rows, and a section for
`docs/modules/arm60.md` that says which datasheet you followed.
