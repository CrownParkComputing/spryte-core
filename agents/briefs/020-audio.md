# Brief 020 — the audio subsystem

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routines:** `audio.clock`, `audio.channels`, `audio.mix`

## What the hardware does

*Opera Hardware Specification*, 18 August 1993
(`corpus/text/opera_specification_1993-08-18.txt`), section 3.13 "Audio
System", pages 73-76:

**3.13.1 Audio System Clocks** — "CD-DA audio has an operating frequency
of 44.1 KHz. The closest frequency that we can provide is 44.100 KHz with
our basic clocks. This frequency is called 44NTGKHz. This is 568 ticks of
our 25M. The period of 44NTGKHz is 22.675 us."

**3.13.3 Useful Audio DSPP Functions** — the master left and right volume
for the whole audio system, applied after all other manipulations; a
left and right volume for each of the twelve channels the DSPP plays,
with stereo panning done by the software before the values are written
to the DSPP; the twelve channels' output rate, "constant at 44NTGKHz",
with linear interpolation between stored samples — an over-sampler that
"operates for ratios both less than and greater than one", limited to an
interpolation order of 40 by the FIFO size, with a lower limit on the
stored sample rate of 1/10 of 44NTGKHz; and four OMA channels for
reverberation.

**3.13.4 Audio DSPP FIFOs** — the audio DSPP's OMA functions are split
between the OMA address channel, which lives in MADAM's OMA stack with
most of the other DMA addresses, and the data FIFOs, which live in CLIO.

## What you must write

`crates/core/src/audio.rs`: the audio subsystem.

**`audio.clock`** — the sample clock: 44NTGKHz, the 25 MHz tick it counts,
and the period.

**`audio.channels`** — the twelve channels: their stored samples, the
linear interpolation between them, the over-sampler's ratio in both
directions, and the documented limits on the interpolation order and the
stored sample rate.

**`audio.mix`** — the volume: the master left and right volume applied
after everything else, and each channel's own left and right volume,
which the software has already resolved the stereo pan into.

The DSPP's own instruction set is in `crates/core/src/dsp/`; read it for
the house style and for the way the FIFOs are named. `crates/core/src/clio.rs`
holds the CLIO's registers; the data FIFOs live there.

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

The file, the tests, the ledger rows, and a section for
`docs/modules/audio.md`.
