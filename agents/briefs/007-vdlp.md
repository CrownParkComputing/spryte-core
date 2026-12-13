# Brief 007 — the display list processor's line order

**Issued:** 2026-11-21 · **Implementer:** a fresh agent, corpus only
**Routine:** `vdlp.line_order`

## What the hardware does

From The 3DO Company's US 5,502,462, "Display list management mechanism for
real-time control of by-the-line modifiable video display system"
(`corpus/text/pat5502462_-_display_list_management_mechanism_for_real-time_control_of_by-the-line_modifiable_video_display_system.txt`),
and WO 94/10644 for the raster engine it feeds.

**`vdlp.line_order`** — the display list processor emits its lines in the
documented order, with the documented field and flag handling.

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

The file, the tests, the ledger row, and a section for `docs/modules/vdlp.md`.
