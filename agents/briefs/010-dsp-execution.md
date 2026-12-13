# Brief 010 — the DSPP's instruction set

**Issued:** 2026-11-21 · **Implementer:** a fresh agent, corpus only
**Routines:** `dsp.fetch`, `dsp.alu`, `dsp.branches`, `dsp.semaphores`

## What the hardware does

From The 3DO Company's patent WO 94/16383, "Digital Signal Processor
Architecture" (`corpus/text/wo09416383a1_-_digital_signal_processor_architecture.txt`),
which gives the field decoder, the operand groups, the write-back
selection, the branch conditions, the ALU and barrel shifter, and the
semaphores.

- **`dsp.fetch`** — program memory is fetched one word at a time; the
  field decoder splits a word into opcode, operand groups and control
  bits as the published instruction diagrams describe.
- **`dsp.alu`** — arithmetic, shifts and the barrel shifter follow the
  published operation tables, with the operand grouping and the
  write-back selection the diagrams describe.
- **`dsp.branches`** — conditional branches test the documented condition
  bits and skip the documented number of words.
- **`dsp.semaphores`** — the semaphore registers hold a word the CPU wrote
  until the DSPP reads them, and the status bits report which are
  waiting.

## What you must write

`crates/core/src/dsp/` - the fetch and decode, the ALU, the branches and
the semaphores. `crates/core/src/dsp.rs` already holds the noise source
and the input channels; read it for the house style and for the way this
module names things.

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

The files, the tests, the ledger rows, and a section for `docs/modules/dsp.md`.
