# Brief 006 — the MADAM raster engine and the pixel decoder

**Issued:** 2026-11-21 · **Implementer:** a fresh agent, corpus only
**Routines:** `madam.raster`, `madam.pixel`

## What the hardware does

From The 3DO Company's patents:
- WO 94/10644, "Spryte Rendering System" — the raster engine: the order
  the lines come out in, the cel edges, the order the pixels are issued
  in.
- WO 94/10643, "Improved Method and Apparatus for Processing Image Data" —
  the pixel decoder: the cel formats, the resolutions, the palettes and
  the special modes.

**`madam.raster`** — the raster engine walks a display list per line in
the documented order, resolving cel edges and issuing pixels in the
documented order.

**`madam.pixel`** — cel data decodes to pixels with the documented
resolution, palettes and special modes.

## What you must write

`crates/core/src/madam/raster.rs` and `crates/core/src/madam/pixel.rs`.
The CCB decoding they consume is brief 005's work; if it is not there yet,
model what you need and say so.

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
`docs/modules/madam.md`.
