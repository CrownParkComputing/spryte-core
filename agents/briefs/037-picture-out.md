# Brief 037 — the picture comes out of the machine

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routine:** `machine.picture`

## What this is

The machine draws. The picture is not yet out of it.

**`machine.picture`** — the path from the raster engine's pixels to the
frame the front end presents.

## The gap, as it stands

Three pieces exist and are not joined:

- `crates/core/src/madam/raster.rs` issues pixels, and
  `crates/core/src/madam/frame.rs` is the frame they belong in;
- `crates/core/src/clio.rs`'s `clio.scanout` — the field order, the
  vertical pixel pairing, the 240- and 480-line fetches and the DMA
  controls that carry them;
- `crates/core/src/machine.rs` runs the machine and has a `Scanout` that
  captures pixels at **caller-resolved byte addresses** — the host says
  where each pixel is, and the machine copies it out.

The last of those is the gap: the addresses are the host's to supply, and
the host does not know them. They are the machine's: the frame buffer's
addresses, which the CLIO's scanout and the OMA's channels decide, and
which the ROM's own setup writes into the CLIO's registers.

**So this routine is the join:** the machine's own registers and channels
say where the picture is; the machine reads the picture out of there,
through the scanout, into the frame — and the front end is handed the
frame rather than being asked to supply addresses.

## What the corpus settles

- the frame buffer's organisation and the scanout's order: *Opera
  Hardware Specification*, 18 August 1993, sections 3.2.3, 3.2.4, 3.18.1
  and 4.0 — the passages `clio.scanout` already cites;
- the CLIO's registers that hold the frame's addresses and the DMA
  controls: *Opera Hardware Addresses*, 1993-10-20, section 2.4, and the
  OMA channels: the same specification's section 3.18;
- the display list the ROM builds: WO 94/10644.

## What you must write

`crates/core/src/machine.rs` — the join. The machine's picture comes out
of the machine, in the order the scanout says, into the frame the front
end presents.

**What you must not do:** do not change the presentation layer
(`crates/core/src/enhance.rs`) and do not change the scanout's own
behaviour (`clio.scanout`): this routine connects them, and if one of
them is wrong, say so in the ledger notes rather than changing it.

The front end's side of the join — being handed the frame instead of
supplying addresses — is `crates/front/src/shell.rs`'s business, and it
is being written at the same time. Say in your notes how the two fit.

## Constraints

- Implement only what the corpus states and what this brief adds. Where
  either is silent, say so in a comment and record the choice.
- Do not consult any other 3DO emulator's source, in this repository or
  anywhere else, and do not search the internet for an implementation.
- Write the unit test named in the ledger row. The test asserts what the
  cited passage states — for instance, that the picture comes out in the
  scanout's order, with the frame buffer's two vertically adjacent pixels
  in one word kept in that order.
- Comment the routine with the citation: `//! Authority: <document>, <section>.`
- New files carry `MIT` — the work is yours.

## Deliver

The code, the tests, the ledger row, and the section for
`docs/modules/machine.md` that says how the picture gets out.
