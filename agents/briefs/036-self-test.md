# Brief 036 — the machine runs the demonstration ROM

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routine:** `harness.selftest`

## What this is

The demonstration ROM is the project's own hardware self-test. Nothing
proves the machine works until it runs.

**`harness.selftest`** — the machine runs the ROM, and the result is
checked: the word the ROM leaves behind, and the picture it drew.

## What the ROM does

`rom/rom.s` is the project's own program, written from the corpus:
it establishes that it is running by writing a magic word to a known
address and reading it back, exercises the CLIO's registers, draws a cel
through the display list, makes a sound, reads the pad, and leaves a
pass/fail summary where the harness can find it. `crates/core/src/rom.rs`
holds the image and the constants — the ROM's address, the word it
writes, and the pass and fail values.

The corpus settles everything the ROM touches: the ARM60's instruction
set (the datasheets), the ROM window's address (the SDK header), the
CLIO's registers (*Opera Hardware Addresses*), the display list and the
cel (WO 94/10644 and 94/10643), the DSPP's instruction set (WO 94/16383),
and the pad (WO 94/10636).

## What you must write

`crates/harness/src/selftest.rs` — the run and the check:

- the machine is reset and started with the demonstration ROM in its ROM
  window — `crates/core/src/machine.rs` knows how to do both, and its
  `machine.boot` is the routine that does it;
- the machine runs until the ROM says it is done, or until a bound is
  reached — say which, and why;
- the harness reads the word the ROM left and reports pass or fail.

**And the picture.** The ROM draws; the harness must be able to show
what it drew, because a word saying PASS is not the same as a picture
that looks like what the ROM meant to draw. So the harness also produces
the frame — the frame the scanout produced, in the presentation's order.

## What the test asserts

Not "the machine ran" — that is true of any program. The test asserts
what the ROM's own passages state: that the word the ROM writes comes
back, that the CLIO's registers read back what was written to them
where the document says they are readable, and that the picture is the
size the documented mode gives.

Where the machine and the ROM disagree, the machine is wrong until the
corpus says otherwise. Say what you found.

## Constraints

- Implement only what the corpus states and what this brief adds. Where
  either is silent, say so in a comment and record the choice.
- Do not consult any other 3DO emulator's source, in this repository or
  anywhere else, and do not search the internet for an implementation.
- Write the unit test named in the ledger row.
- Comment the routine with the citation: `//! Authority: <document>, <section>.`
- New files carry `MIT` — the work is yours.

## Deliver

The code, the tests, the ledger row, and the section for
`docs/modules/harness.md` that says how the machine is proved.
