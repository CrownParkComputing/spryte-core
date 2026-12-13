<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# Brief 042 — the DSP's tick reset

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routine:** `dsp.tick_reset`

## What this is

The demonstration ROM starts its audio by resetting the DSP. The machine
refuses the write, so the ROM stops there.

**`dsp.tick_reset`** — the write to the DSP's reset registers performs the
reset the corpus describes, and the machine does not stop on it.

## The gap, as it stands

- `crates/core/src/machine.rs` routes a write to CLIO offsets
  `clio::offsets::DSPP_RESET0` (0x17E4) and `DSPP_RESET1` (0x17E8) to
  `self.unsupported(...)`, with the comment: "Tick resets are not real
  resets; no complete DSP tick executor exists. Do not substitute
  `Dsp::reset` here."
- `crates/core/src/dsp.rs` has a `Dsp::reset`, and its own note: "The
  corpus does not describe what a DSPP reset leaves in the noise register
  or in the channels -- the patent's DSPP reset is a tick reset of the
  processor, not a description of these registers." That reset is the
  full-chip reset used by R and ROD, and it is not this one.

So the register is documented, and the routine that answers it is missing.

## What the corpus settles

**Opera Hardware Addresses** (1993-10-20), section 2.4 "CLIO"
(`corpus/hardware/opera_hardware_addresses_1993-10-20.pdf`), the DSP window:

- `x'17E4' 0001 0111 1110 01zz DSPPRST0  w  DSPP 1 tick reset (use current
  reload)`
- `x'17E8' 0001 0111 1110 10zz DSPPRST1  w  DSPP 2 tick reset (set 568 tick
  cycle)`
- printed p.34, the DSP's window: `x'3FBC'` is the DSPP clock reload value,
  read by the CPU, and the document warns: "NOTE!!!!: the Clock reload word
  returns what the DSPP has last written to the reload word. If the DSPP
  has not written to this word since power up or a 2 tick DSPP reset, then
  the contents of this location will be INVALID."

**WO 94/16383**, *Digital signal processor architecture*
(`corpus/patents/wo09416383a1_-_digital_signal_processor_architecture.pdf`),
printed pp.19–20: "Reload register 336 is automatically set to 565 by a
non-cyclic reset and is writable by DSP software and readable by an
external CPU. The default value of 565 creates a 568 tick cycle which is
appropriate for CD-audio rates. The counter 320 decrements continuously when
the DSP is turned on and is reloaded with the current reload register 336
value when it underflows. ... When there is a non-cyclic reset, the reload
register 336 is loaded with 565 and the counter 320 is loaded with the prior
reload register value. This means that a non-cyclic reset must be held
asserted for two or more ticks to allow the 565 to propagate into the
counter. This also means that if the DSP software changes the reload value
in the beginning of its code and then the external non-cyclic reset is held
asserted for only one tick, the DSP 10 will operate at the software
selected cyclic rate rather than 568 tick cycles. CPU software should be
able to issue either a one or two tick reset to the DSP 10 over the Ext_Reset
line to take advantage of this."

## What you must write

`crates/core/src/dsp.rs` (and the machine's route to it).

The routine performs the reset the register names:

- a one-tick reset (DSPPRST0) uses the current reload value: the counter
  is loaded with the prior reload register value and the reload register
  keeps its value;
- a two-tick reset (DSPPRST1) sets the 568-tick cycle: the reload register
  becomes 565 and the counter is loaded with the prior reload value.

Give the DSP the tick counter and the reload register the patent names,
with the values the patent gives, and the reset that acts on them. The
machine's route must accept the write and not stop.

Say in a comment and in the ledger notes how the one-tick and two-tick
resets differ in your model, given that the register names them as the
duration of the reset pulse rather than as a value.

## The choices the corpus does not settle

- The corpus does not say what the DSP's other state is after a tick
  reset. The patent describes the clock counter and the reload register;
  the existing `Dsp::reset` says the corpus does not describe the noise
  register or the channels. Say what your reset leaves alone and why.
- The corpus does not say how the counter is read by the CPU, or whether
  the reload register is visible in the CLIO window. The reload word is at
  `x'3FBC'` and is CPU-readable; the counter is read-only by DSP software
  and the corpus names no CPU window for it. Say what you expose.
- The machine has no DSP tick executor, so a counter that only counts down
  on a tick never moves. Say how you model that, and what would settle it.

## Constraints

- Implement only what the corpus states. Where it is silent, say so in a
  comment, choose a behaviour deliberately, and record the choice.
- Do not consult any other 3DO emulator's source, in this repository or
  anywhere else, and do not search the internet for an implementation.
- Do not change `Dsp::reset`, the CLIO's other registers or the ROM. If one
  of them is wrong, say so in the ledger notes rather than changing it.
- Write the unit test named in the ledger row. It asserts what the cited
  passages state: the 565 reload value, the 568-tick cycle, and the
  difference between the one-tick and two-tick resets. It must fail if the
  implementation is wrong, and it must not depend on the rest of the core.
- Comment each routine with its citation: `//! Authority: <document>, <section>.`

## Deliver

The change, the test, the ledger row, and a section for
`docs/modules/dsp.md` (or the module page that already covers the DSP).
