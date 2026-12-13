<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# Brief 040 — the cel engine: the command block list into the framebuffer

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routine:** `madam.cel`

## What this is

The machine can decode a command block and can walk a cel list on paper.
It cannot yet draw one: the MADAM cel engine is not written, so a program
that starts the engine gets a refusal.

**`madam.cel`** — the engine: the registers that command it, the list it
walks, the address it writes, and the pixel it writes there.

## The gap, as it stands

- `crates/core/src/madam/ccb.rs` decodes the thirteen command block words.
- `crates/core/src/madam/pixel.rs` unpacks the source rows and decodes one
  source pixel.
- `crates/core/src/madam/raster.rs` walks the list and emits destination
  requests, before any framebuffer write: *"The caller fetches CCBs and
  unpacks source rows."*
- `crates/core/src/machine.rs` refuses every MADAM offset it does not
  model, so a write to the engine's start register stops the machine.

The pieces are there; the engine that joins them is not.

## What the corpus settles

### The registers

**Opera Hardware Addresses** (1993-10-20), section 2.1 "MADAM"
(`corpus/hardware/opera_hardware_addresses_1993-10-20.pdf`):

- printed p.12, "CEL Stuff":
  - `x'0100' 0000 0001 0000 00zz SPRRSTRT  W  Start the CEL engine`
  - `x'0104' 0000 0001 0000 01zz SPRRSTOP  W  Stop the CEL engine`
  - `x'0108' 0000 0001 0000 10zz SPRRCONT  W  Continue the CEL engine`
  - `x'010C' 0000 0001 0000 11zz SPRRPAUS  W  Pause the CEL engine at the
    end of the current CEL`
  - "The bits in the CEL start/stop words are meaningless."
  - `x'0110' 0000 0001 0001 00zz CCOBCTL0  R/W  CCoB control word (see spec)`
    — "(R)-> no change"
  - `x'0120' 0000 0001 0010 00zz PPMP  R/W  CCoB control word (see spec)`
    — "DMAW", "(R)-> no change"
- printed pp.12–13, "Regis Control":
  - `x'0130' REGCTL0 R/W Reg is control word`: the four groups of modulo
    bits — bits 0–3 "G1 read mod 32 / 512 / 256 / 1024", bits 4–7 "G2 read
    mod 64 / 128 / x / 1024", bits 8–11 "G1 write mod 32 / 512 / 256 / 1024",
    bits 12–15 "G2 write mod 64 / 128 / x / 1024". "These modulo bits need
    to be set correctly. ONLY ONE or NONE bit(s) of a group of bits can be
    set. The hardware does not protect against setting more than 1. The
    resulting modulo will be the sum of the selections from Group1 and
    Group2. Selecting NO BIT in a group will make its contribution to the
    resulting modulo ZERO."
  - `x'0134' REGCTL1 R/W X and Y clip values`: "Bits 26->16 are Y, Bits
    10->0 are X. Other bits must be 0. The value in the register is the
    LAST legal line or pixel to be rendered to."
  - `x'0138' REGCTL2 R/W READ Base address` — "(R)-> no change"
  - `x'013C' REGCTL3 R/W WRITE Base address` — "(R)-> no change"
- printed pp.11–12, `x'0028' STATBITS`: bit 4 "CEL on" (SPRON), bit 5
  "CEL paused" (SPRPAU), bit 6 "CEL is at end of CEL" (SPREND), bit 7
  "SPRPAUS is on" (SPRPRQ).
- printed p.17, the DMA register stack: `x'05A0' CEL Control, xx=0->cell,
  1->first CCoB[], 2->PIP, 3->data start`; `x'05A4' CEL Dala, xx=0->addr(A),
  1->len(A), 2->addr(B), 3->len(B)`; `x'0580' CLUT/MID, xx=0->control,
  1->video, 2->mid-line, 3->xx`.

The "CCoB control word" the register map points at is the "general
SPRYTE-rendering engine control word" of **WO 94/10644**, printed pp.146–147:
bits 31:30 B15POS, 29:28 BOPOS ("2=PPMP math"), 27 SWAPHV, 26 ASCALL, 25
reserved, 24 CFBDSUB, 23:22 CFBDLSB, 21:20 IPNLSB.

### The destination address

**WO 94/10644**, *Spryte rendering system with improved corner calculating
engine and improved polygon-paint engine*
(`corpus/patents/wo09410644a1_-_spryte_rendering_system_with_improved_corner_calculating_engine_and_improved_polygon-paint_engine.pdf`),
printed p.95: "A relative-to-absolute address translator 570 converts the XY
output signals of XY-FIFO 568 from a relative format of 16 bits for each X
value and 16 bits for each Y value to an absolute memory address format of
24 bits by adding together a base address, the Y value multiplied by a
'modulo' value and the X value. The result is a 24-bit wide memory address
signal which is formed according to the following Eq. 5.

    Ayepy = Base + (Modulo * Y) + X                                    (Eq. 5)

The Doloresizing fetch function has its own Base and Modulo values which are
independent from that of line-fill. The base and modulo values for the Dolo
and LF functions are represented by signals stored in a MOD/BASE register
573."

Table I on the same page gives the two selectable terms of the modulo:
multiplexer A selects "0, 32*Y, 256*Y, 1024*Y" and multiplexer B selects
"0, 64*Y, 128*Y, 256*Y", and "these selected signals are next fed into an
adder to produce a corresponding (Modulo * Y) value". The same page says of
the write path: "The selected Modulo term functions to define the address
space spread between the stored data of successive destination scan lines."

The traversal itself — the corner engines, the register groups the command
block loads, SKIP and LAST — is **WO 94/10644**, §3, §6.4, §6.6.2 and
Tables 1.0–1.1, and is already implemented in `crates/core/src/madam/raster.rs`.
Do not reimplement it.

## What you must write

`crates/core/src/madam/cel.rs`, a new module, and the routes in
`crates/core/src/machine.rs`.

The engine:

1. takes the command block list's first command block from the CEL data
   register (the address the CPU wrote to `x'05A4'`), decodes it with
   `madam::ccb`, and fetches the source rows it names — the preamble and the
   pixel data — as `madam::pixel::unpack` requires;
2. walks the list with `madam::raster::walk`, and for each destination
   request computes the framebuffer address from the write base
   (`x'013C'`), the write modulo (`x'0130'`) and the destination
   coordinates, by Eq. 5;
3. turns the request into the value to store, through the pixel processor
   (`madam::ppmp`, written under brief 039 — if that module is not in the
   tree yet, say so and leave the call to it unimplemented rather than
   inventing a substitute);
4. writes the value into the framebuffer at that address, and honours the
   clip in `x'0134'`.

The registers: the model in `crates/core/src/machine.rs` keeps the MADAM
latches in `Madam::words`. Add the offsets above to the model's read and
write paths, with the documented "(R)-> no change" behaviour for the
write-only ones, and the documented bit meanings for `STATBITS`.

The engine's own state: `SPRRSTRT` starts it, `SPRRSTOP` stops it,
`SPRRCONT` continues it, `SPRRPAUS` pauses it at the end of the current
cel. `STATBITS` bit 4 reports "CEL on" and bit 6 "CEL is at end of CEL".

## The choices the corpus does not settle

Say so in a comment, choose deliberately, and record each one in the
ledger row's `notes`:

- **The units of Eq. 5.** The passage writes the address as
  `Base + (Modulo * Y) + X` and does not say whether X and the modulo count
  pixels or bytes. The destination's pixel size is a property of the source
  format (sixteen bits per pixel for the corpus's own example). Choose the
  reading, and say what would settle it.
- **When the engine is "on".** The corpus does not say when STATBITS bit 4
  is set or cleared relative to the list's progress, nor how many ticks the
  engine takes. Choose when the list runs, and say so.
- **The source of the rows.** The command block names the source
  (`SOURCEPTR`, Table 1.0). The register map also has a read base
  (`x'0138'`) which the patent ties to the "Doloresizing fetch function",
  the B-side source. Say which of them this routine uses, and why.
- **The modulo's third value.** The register map gives group 2 a third
  value of "x", and the patent's Table I gives 256 where the register map
  gives 512 for group 1. Say which table you follow for each group and
  what would settle it.
- **Relative pointers.** The command block's pointers may be relative
  (`NPABS`, `SPABS`, `PPABS`), and the decoder leaves the payload
  unresolved: the patent's note says "REL = Target - PC - 4" but also calls
  it a "word distance", and `crates/core/src/madam/ccb.rs` records the
  address units as unsettled. Say how this routine resolves a relative
  pointer, or that it refuses one.

## Constraints

- Implement only what the corpus states. Where it is silent, say so in a
  comment, choose a behaviour deliberately, and record the choice.
- Do not consult any other 3DO emulator's source, in this repository or
  anywhere else, and do not search the internet for an implementation.
- Do not change `madam/ccb.rs`, `madam/pixel.rs`, `madam/raster.rs`,
  `madam/ppmp.rs` or `madam/frame.rs`. If one of them is wrong, say so in
  the ledger notes rather than changing it.
- Write the unit test named in the ledger row. The test asserts what the
  cited passages state — the address translation, the clip, the register
  behaviour, and the list walk — and it must fail if the implementation is
  wrong. It must not depend on the rest of the core.
- Comment each routine with its citation: `//! Authority: <document>, <section>.`
- New files carry `MIT` — the work is yours.

## Deliver

The file, the test, the ledger row, and a section for
`docs/modules/madam.md`.
