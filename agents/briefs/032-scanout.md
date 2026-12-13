# Brief 032 — the scanout: the machine's picture, line by line

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routine:** `clio.scanout`

## What this is

The machine draws into a frame; something has to carry that frame out to
the display, in the right order, at the right time. That is the scanout,
and it is the last piece between the core and a picture on the screen.

**`clio.scanout`** — the picture's fetch and its order: which lines are
fetched, in which field, and how the frame buffer's words become the
picture's pixels.

## What the corpus settles

*Opera Hardware Specification*, 18 August 1993
(`corpus/text/opera_specification_1993-08-18.txt`):

- **3.2.3 Actual Line Numbers** — "Our hardware (due to GenLock
  constraints) actually starts its scan line count at 4. Lines 0, 1, 2,
  and 3 do not exist", "Currently, our display starts on line 22", and
  the field numbering ("NTSC calls the 4 fields per frame by the numbers
  1, 2, 3, and 4. We will use 1, 2, 3, and 0 with our field 0 referring
  to the NTSC field 4").
- **3.2.4 Interlace Fields, H and V Decodes** — the relationships of sync
  and image and fields: the scan lines are 1592.5 ticks long, alternating
  1592 and 1593; the vertical blanking ends at the start of line 22 in
  both fields and starts at the end of line 261; the field number changes
  at the start of the vertical interval; the scan line number changes on
  the tick that starts H sync; the image of line 22 in field 1 is higher
  on the screen than the image of line 22 in field 2.
- **4.0 Direct CPU Rendering to the Frame Buffer** — "The 32 bit word of
  the frame buffer is organized as 2 pixels with one pixel on the '240'
  line above the other pixel. When writing to both pixels, REMEMBER THAT
  THEY ARE NOT ADJACENT HORIZONTALLY, BUT RATHER THEY ARE ADJACENT
  VERTICALLY", and "2 of the bits are optionally used as positional
  information. These bits must be correctly set."
- **3.18.1 DMA Requesters** — the OMA requesters that carry the picture:
  the CLUT control, the CLUT video, the CLUT mid-line, the video and the
  mid-line transfers.
- **3.15.5 CLUT Loading, Frame Control, and Encoder Control** — the
  frame control the software sets.

## What this touches

`crates/core/src/madam/frame.rs` holds the frame the raster engine writes
into; `crates/core/src/enhance.rs` presents it; `crates/core/src/oma.rs`
holds the DMA engine and the channels the picture travels on;
`crates/core/src/clio.rs` holds the CLIO's registers and its video
counters. Read all four. They are this project's own work, so reading
them is not what the quarantine forbids.

**The frame buffer's words are not rows.** A word holds two pixels that
are vertically adjacent, and the positional bits are part of it. Whatever
you write must read the frame buffer the way the document says it is
laid out, or the picture comes out transposed.

## What you must write

`crates/core/src/clio.rs`, or a module beside it if that is cleaner: the
scanout — the lines that are fetched, in which field, in which order, and
how the frame buffer's words become the picture's pixels.

The presentation layer is a separate concern and is not yours to change:
`crates/core/src/enhance.rs` presents the picture, and whatever it does is
declared there.

## Constraints

- Implement only what the corpus states. Where it is silent, say so in a
  comment and record the choice — the document marks several points as
  provisional, and those stay provisional.
- Do not consult any other 3DO emulator's source, in this repository or
  anywhere else, and do not search the internet for an implementation.
- Write the unit test named in the ledger row. The test asserts what the
  cited passage states.
- Comment the routine with the citation: `//! Authority: <document>, <section>.`
- New files carry `MIT` — the work is yours.

## Deliver

The code, the tests, the ledger row, and the section for
`docs/modules/clio.md` that says how the picture comes out of the machine.
