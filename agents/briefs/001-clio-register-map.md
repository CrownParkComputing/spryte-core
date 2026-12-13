# Brief 001 — the CLIO register map and reset

**Issued:** 2026-11-21 · **Implementer:** a fresh agent, corpus only
**Routines:** `clio.register_map`, `clio.reset`

## What the hardware does

From The 3DO Company's *Opera Hardware Addresses*, 1993-10-20, section 2.4
"CLIO": the register offsets and their bit meanings, the register select
(A15:A2, A15:A14 = 00 selecting the CLIO), the fact that the two low
address bits are not decoded, and the meaning of "(R)" (a real reset).
The base address is `CLIO_ADDR` in `corpus/sdk/hardware_addrs.h`.

**`clio.register_map`** — reads and writes at the documented CLIO offsets
reach the right hardware; undocumented offsets read as the documented
default.

**`clio.reset`** — reset clears every latch, returns the noise state to its
seed, and leaves the interrupt mask reading all ones.

## What you must write

`crates/core/src/clio.rs`: a `Clio` type whose reads and writes dispatch to
typed state, and a reset. Derive the offsets and bit layouts from the
document; do not hardcode the base address.

## Constraints

- Implement only what the document states. Where it is silent, say so in a
  comment and record the choice.
- Do not consult any other 3DO emulator's source, in this repository or
  anywhere else, and do not search the internet for an implementation.
- Write the unit test named in the ledger row. The test asserts what the
  cited passage states.
- Comment the routine with the citation: `//! Authority: <document>, <section>.`
- New files carry `MIT` — the work is yours.

## Deliver

The file, the tests, and a short note of anything the document did not
settle.

## Outcome

Implemented in `crates/core/src/clio.rs` (1,043 lines). The register map
covers every section 2.4 group: control words x'0000'–x'003C', interrupt
words x'0040'–x'006C', HDELAY/ADBIO/ADBCTL, sixteen timers, FIFOINIT and
the DMA status words, the expansion-bus control registers, and the DSPP
window x'17D0'–x'17FC'. Offsets were cross-checked against each entry's
own A15:A0 bit pattern, and a test parses
`corpus/sdk/hardware_addrs.h` and fails if the transcribed base drifts.

Choices the document did not settle, each recorded in the ledger's notes:
undocumented offsets read zero; registers marked `W` or `R` alone have no
defined read value and writes to them are dropped; CLIOREV is a parameter
because the document lists five revisions and never says which an FZ-1
carries; "the interrupt mask reading all ones" is read as the blocked set,
the complement of the enable words the document says a reset clears; and the
registers the document marks "(R) → no change" are left alone, so "clears
every latch" is implemented as "clears the dynamic state".

The ledger rows' authority fields were corrected afterwards: the SDK
header contains no CLIO register map, and the document that does is the
3DO Company's own.
