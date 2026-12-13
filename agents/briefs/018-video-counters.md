# Brief 018 — the video counters, from the specification

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routine:** `clio.video_counters` (revised)

## What the hardware does

`clio.video_counters` exists: the CLIO's HCOUNT and VCOUNT report the
beam position, and VCOUNT carries the field flag. Its ledger row records
that the corpus did not settle the counters' behaviour, and chose one.

The corpus now settles it. *Opera Hardware Specification*, 18 August 1993
(`corpus/text/opera_specification_1993-08-18.txt`), section 2.5 "Video
Sync Timing" (p.28), says:

- "CLIO has a horizontal and a vertical counter. Both counters are
  restarted at upon the correct receipt of a sync signal from AMY."
- the counters protect themselves when the sync signal breaks: the H
  counter accepts a restart only in a window, and restarts itself at its
  maximum count otherwise; the V counter likewise.
- "H restart is at count 0. V restart is at count 4. NOTE, V counts of
  0, 1, 2, and 3 do not exist. The field number will change when the
  vertical counter restarts."
- "The H maximum count is 1800. The H window is from 1400 -> 1800."
- "The V maximum count is 2047. The V window is 260 -> 2047"
- and, of MADAM: "there is only an H counter. This counter is set to '1'
  by the receipt of a PCSC signal from CLIO. The counter will also restart
  when it overflows its max count value (11 bits)."

Section 3.2.3 "Actual Line Numbers" and 3.2.4 "Interlace Fields, Hand V
Decodes" give the line numbers and the field decode the same document
counts from.

## What you must write

Revise `clio.video_counters` in `crates/core/src/clio.rs` against those
passages: the counters' ranges, their restart windows, the values at
which they restart, the counts that do not exist, the field flag, and
MADAM's own H counter if the routine covers it.

**What you must not do:** do not rewrite the rest of `clio.rs`, and do not
touch the other CLIO routines. Read the file first: it holds the house
style, and it already says what it decided where the corpus was silent.

If the revision changes what the routine does, its ledger row must say so:
the authority becomes the specification, the notes record what changed and
why, and the unit test must assert what the passage states.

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

The revised routine, the tests, the revised ledger row, and the section
for `docs/modules/clio.md` that says what the counters do.
