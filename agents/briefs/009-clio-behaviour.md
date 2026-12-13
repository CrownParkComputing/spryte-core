# Brief 009 — the CLIO's random source, interrupts, timers and counters

**Issued:** 2026-11-21 · **Implementer:** a fresh agent, corpus only
**Routines:** `clio.noise`, `clio.interrupts`, `clio.timers`,
`clio.video_counters`

## What the hardware does

From The 3DO Company's *Opera Hardware Addresses* document of 1993-10-20
(`corpus/text/opera_hardware_addresses_1993-10-20.txt`, section 2.4
"CLIO") and WO 94/10641 for the interrupt path.

- **`clio.noise`** — the CLIO's random source. The corpus says x'0038' is
  SEED, "the random video data seed", and x'003C' is RAND, "the currently
  running random number". So the running number is derived from the
  seed, and the seed is writable. The sequence itself is not specified
  anywhere: this project chooses its own generator and records the choice,
  as the DSPP's does in `crates/core/src/dsp.rs`.
  **This project's decision:** the CLIO's random source and the DSPP's
  noise register are separate registers with separate state. The corpus
  does not link them, and nothing should make one advance the other.
- **`clio.interrupts`** — interrupt enables, pending flags and the
  acknowledge clear behave as the document describes; the vertical blank
  interrupt fires once per frame at the documented count.
- **`clio.timers`** — the countdown timers decrement at the documented rate
  and reload from their preset when they reach zero.
- **`clio.video_counters`** — HCOUNT and VCOUNT report the beam position
  in the documented units; VCOUNT carries the field flag. US 5,502,462
  and US 5,742,778 give the line order they count.

The register map itself is already in `crates/core/src/clio.rs`; these
routines are the behaviour behind it.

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

The code, the tests, the ledger rows, and a section for
`docs/modules/clio.md`.
