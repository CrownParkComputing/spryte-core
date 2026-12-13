# Brief 013 — the frame

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routine:** `madam.frame`

## What the hardware does

The raster engine issues pixels; something has to hold them. That is the
frame, and the corpus says what it is:

- the picture's width comes from the `DISPMOD` fields — *Opera Hardware
  Addresses*, 1993-10-20, section 2.1 "MADAM" (pp.8-9, 13) and section 2.4
  "CLIO" (p.22): "bits 12->10 DISPMOD 0=320, 1=384, 2=512, 3=1024", "bits
  6->5 DISPMOD 0=320, 1=384, 2=NU, 3=NU", and the resolution statement
  "240V x 320H";
- the picture's colours come from the cel formats: WO 94/10643, "Improved
  Method and Apparatus for Processing Image Data", Tables 1.1, 1.6-1.7
  and the description at pp.37-42 — the fifteen colour bits, the palette
  the program writes, and the bits that say which of them is used;
- the display list's control word carries the same mode in the SDK's
  encoding (`corpus/sdk/hardware.h`: `VDL_DISPMOD_MASK`,
  `VDL_DISPMOD_320` … `VDL_DISPMOD_1024`, `VDL_480RES`, `VDL_640SC`).

**`madam.frame`** — the frame the raster engine writes into: its size from
the documented mode, the pixel format from the documented cel formats, and
the picture as it is drawn.

`crates/core/src/madam/raster.rs` issues pixels and
`crates/core/src/madam/pixel.rs` decodes them: read both, and build the
frame they go into. `crates/core/src/enhance.rs` already decodes the
display modes for the presentation layer; read it for the house style.

## What you must write

`crates/core/src/madam/frame.rs`: the framebuffer, the line the raster
engine writes into it, and the picture it presents.

## What this routine must not do

It is the standard 3DO's picture, exactly as drawn. It does not scale, it
does not filter, and it does not correct colours: those belong to the
enhanced 3DO's presentation layer, and they are presentation-only. A
program that reads the framebuffer must see the hardware's own pixels.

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

The file, the tests, the ledger row, and a section for
`docs/modules/madam.md` that says what the frame is and where its size
comes from.
