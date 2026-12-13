# Brief 025 — the picture's colours

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routines:** `clio.clut`, `clio.transparency`

## What the hardware does

The frame buffer holds pen numbers, not colours; the colours come from a
table, and the specification says how.

*Opera Hardware Specification*, 18 August 1993
(`corpus/text/opera_specification_1993-08-18.txt`), section 3.15 "Output
Color and Control Structure", pages 77-89:

- **3.15.1 Triple CLUT** — "The system has 3 CLUTs, one for Red, one for
  Green, and one for Blue. Each CLUT has 7 address inputs and 8 data
  outputs." Five of the address inputs come from the pen number in the
  frame buffer, one from the double-buffer logic, and one from the
  background selector. "No gamma correction is done in CLIO, it is all
  done in AMY." The section also gives the physical CLUT structure and
  notes that the logical and physical addressing differ.
- **3.15.2 CLUT PEN to Color Translation** — the 15 bits of PEN are split
  into three five-bit values, each addressing one CLUT; the background
  detector watches the same 15 (or 14) bits, forces the CLUT addresses to
  the background address when it fires, and gates that into the
  'transparent' bit and the overlay logic. Both the current and the
  previous frame buffer values are checked, and each has its own
  transparent bit.
- **3.15.3 CLUT Bypass**, **3.15.4 Output Video Transparency**, **3.15.5
  CLUT Loading, Frame Control, and Encoder Control**, **3.15.6 Color
  Palette Linking**, **3.15.7 AMY Control**, **3.15.8 Positional
  Interpolation Mechanism**, **3.15.9 Purposes of Control Bits**, and
  **3.15.10 Pseudo-Random Dither Generator** — the rest of the path
  from the frame buffer to the screen.

## What you must write

`crates/core/src/clio.rs`, or a new module beside it if that is cleaner:

**`clio.clut`** — the three colour tables: their address inputs, their
eight-bit outputs, the pen-number split into three five-bit addresses,
the double-buffer and background inputs, and the logical-versus-physical
addressing the document notes.

**`clio.transparency`** — the background detector and the transparent bit:
which bits are watched, when the CLUT addresses are forced to the
background address, and the separate transparent bits for the current
and the previous frame buffer.

## A note on the enhanced profile

The hardware's dithering, its interpolation and its palette are the
*machine's* picture, and the program can read what the palette holds — so
none of this may change between the two profiles. The enhanced 3DO's
presentation is a separate layer, in `crates/core/src/enhance.rs`, and
whatever it does to the picture is declared in the ledger and in the
compatibility list. Do not change the picture here.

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

The code, the tests, the ledger rows, and the section for
`docs/modules/clio.md` that says how a pen becomes a colour.
