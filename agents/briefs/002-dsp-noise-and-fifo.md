# Brief 002 — the DSPP noise source and its input channels

**Issued:** 2026-11-21 · **Implementer:** a fresh agent, corpus only
**Routines:** `dsp.noise`, `dsp.fifo_cpu_word`, `dsp.fifo_peek`

## What the hardware does

From The 3DO Company's patent WO 94/16383, "Digital Signal Processor
Architecture", and the *Opera Hardware Addresses* document of 1993-10-20,
which lists the DSPP window's `NOISE` register at x'17F0' ("Read the noise
value").

**`dsp.noise`** — reads of the DSPP noise register return pseudo-random
16-bit values, and successive reads differ. The corpus does **not** specify
the generator, so this project chooses its own and records the choice.
Choose the algorithm and its seeding on the strength of what the corpus says
the register must do.

**`dsp.fifo_cpu_word`** — when the CPU writes a word into a channel's
CPU-write slot, the next read of that channel returns that word. A read
never discards the CPU's value and never substitutes something else for it.

**`dsp.fifo_peek`** — a peek of a channel leaves the channel's contents in
place, and returns the CPU's word if one is waiting.

**This project's decision:** the DSPP's noise register and the CLIO's
DSPP-window `NOISE` register (x'17F0') are separate registers, and this
project gives them separate state. The corpus does not link them, and
nothing should make one advance the other.

## What you must write

`crates/core/src/dsp.rs`: a `Dsp` type with a small, testable channel model
— each channel holds a CPU-written word and a DMA-fed value, and the two
read paths behave as above.

## Constraints

- Implement only what the corpus states. Where it is silent, choose a
  behaviour deliberately, say so in a comment, and record it in the ledger's
  notes.
- Do not consult any other 3DO emulator's source, in this repository or
  anywhere else, and do not search the internet for an implementation.
- Write the unit test named in the ledger row. The test asserts what the
  cited passage states.
- Comment the routine with the citation: `//! Authority: <document>, <section>.`
- New files carry `MIT` — the work is yours.
- Check the `authority` fields of your three ledger rows against what you
  actually used, and correct them if they name the wrong document.

## Deliver

The file, the tests, the ledger rows, and a section for
`docs/modules/dsp.md`.

## Note on the generator

A reviewer will read the note explaining why the generator was chosen and
will ask whether it could have come from somebody else's implementation.
That question is the point of writing it down, so write it honestly.
