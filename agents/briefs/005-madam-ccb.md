# Brief 005 — the MADAM cel control block, and the packed cel's width

**Issued:** 2026-11-21 · **Implementer:** a fresh agent, corpus only
**Routines:** `madam.ccb`, `madam.packed_cel_width`

## What the hardware does

From The 3DO Company's patent WO 94/10644, "Spryte Rendering System with
Improved Corner Calculating Engine and Improved Polygon-Paint Engine"
(`corpus/text/wo09410644a1_-_spryte_rendering_system_with_improved_corner_calculating_engine_and_improved_polygon-paint_engine.txt`),
and WO 94/10643, "Improved Method and Apparatus for Processing Image Data"
(`corpus/text/wo09410643a1_-_improved_method_and_apparatus_for_processing_image_data.txt`).

**`madam.ccb`** — a cel control block's flags and fields decode to the
documented winding, scaling, cel and texture selection.

**`madam.packed_cel_width`** — for a packed cel the width field does not
count pixels, and the cel is treated as being the full 2048 wide.

Note what the corpus actually says about the 2048: the image-processing
patent describes a packed source's data layout in terms of a word offset
that "is equivalent to 2048 pixels at 16BPP" (WO 94/10643, the packed
data formats section), and the Spryte Rendering System patent repeats it.
The width field of a CCB is eleven bits wide. Work out the derivation
yourself from those passages and write it down — the point of this routine
is that the number arrives from the specification rather than from an
implementation that happens to agree.

## What you must write

`crates/core/src/madam/ccb.rs`: the CCB, its fields, its flags and their
decoded meaning.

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

The files, the tests, the ledger rows, and a section for
`docs/modules/madam.md` that shows the derivation of the 2048.
