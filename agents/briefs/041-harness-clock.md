<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# Brief 041 — the board's video clock, so the counters run

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routine:** `harness.clock`

## What this is

The demonstration ROM's own start-up sequence watches the CLIO's video
counter. The harness runs the ROM with no clocks at all, so the counter
never moves: the ROM's wait times out, the run reports a failure it did
not have, and the picture it draws is not the picture it checked.

**`harness.clock`** — the harness supplies the board's video clock, with the
period the corpus states.

## The gap, as it stands

- `crates/harness/src/selftest.rs` boots the machine and runs it. It sets
  no timing: "Keep absent board clocks absent" (brief 036).
- `crates/core/src/machine.rs` has the clocks: `Machine::set_timing` takes
  a `Timing { timer_period, video }`, and a `VideoTiming { period,
  counts_per_line, lines_per_field }`. The board advances one H count every
  `period` cycles, and CLIO owns the counter limits and restarts.
- `rom/rom.s` waits for the vertical count to reach ten before it enables
  the display ("Authority: Opera Hardware Specification 6.1.2 (VCNT=10
  enable sequence)"), and later waits for the counter to change again while
  it plays its sample.

So the ROM is waiting on a clock that nobody is providing.

## What the corpus settles

**Opera Hardware Specification** (1993-08-18), `corpus/hardware/opera_specification_1993-08-18.pdf`:

- section 2.2, printed p.15: "The video clock is produced by AMY. In NTSC,
  it Is nominally 24.5454 MHz which is twice the pixel clock. This pixel
  clock is nominally 12.2727 MHz. It is allowed to vary up to +/- 7% due to
  GenLock. The entire video data processing path is driven by the video
  clock. Its name is V25M. It will have a minimum period of 36 ns. The
  maximum period is approximately 44 ns. This time period is called a
  'vlck'. There are 780 pixel times (1560 vicks) in the complete
  horizontal time."
- section 2.2.1, printed p.16: the ARM memory interface runs at 12.5 MHz,
  two ticks of the 25 MHz system tick.
- section 3.15.5–3.15.6: the counters. The H counter's maximum count is
  1800 and its restart window is 1400 to 1800; the vertical counter is
  eleven bits.
- The corpus says nothing that fixes a host's choice of clock: "It is
  suggested that It has an integer relationship with the value placed in
  the slack timer so as to maintain accurate real-time counts" (p.15) is
  about AMY's own generation, not about the CPU's view of it.

## What you must write

`crates/harness/src/selftest.rs`: the self-test supplies the video clock to
the machine it is given, before it boots it, with a period derived from the
corpus's numbers above and from the CPU cycle the machine reports.

Say in a comment and in the ledger notes how you got from the corpus's
clocks to the period, and what you had to choose.

## The choice the corpus does not settle

The machine's model advances one H count every whole number of CPU cycles,
so it can only run the counters *slower* than the corpus's ratio, never
faster. Work out the ratio the corpus states, compare it with what the
model can express, and then choose: the closest representable period, or a
refusal. Either way, say which, and record what would settle it — a
synchronised capture of the counter against the CPU clock, or a complete
clock-domain specification.

## Constraints

- Implement only what the corpus states. Where it is silent, say so in a
  comment, choose a behaviour deliberately, and record the choice.
- Do not consult any other 3DO emulator's source, in this repository or
  anywhere else, and do not search the internet for an implementation.
- Do not change `crates/core/src/machine.rs`, `crates/core/src/clio.rs` or
  the ROM. If one of them is wrong, say so in the ledger notes rather than
  changing it.
- Write the unit test named in the ledger row. It asserts what the cited
  passage states: the period the corpus's clocks imply, and that the
  counters the ROM watches do move. It must fail if the implementation is
  wrong, and it must not depend on the rest of the core.
- Comment each routine with its citation: `//! Authority: <document>, <section>.`

## Deliver

The change, the test, the ledger row, and a section for
`docs/modules/harness.md`.
