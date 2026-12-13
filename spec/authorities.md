# The corpus

Every input this project is allowed to read. If a behaviour cannot be traced
to one of these, it does not get implemented on the strength of memory.

## Patents — The 3DO Company

All are freely retrievable from Google Patents.

| Patent | Covers |
|---|---|
| WO 94/10636 | Player Bus Apparatus and Method — the PBUS pad chain and device reports |
| WO 94/10641 | Audio-Video Computer Architecture — the matrix unit, the DMA channels |
| WO 94/10643 | Improved Method and Apparatus for Processing Image Data — the SPRITE/CCB pixel decoder, cel formats |
| WO 94/10644 | Spryte Rendering System — the CCB, the raster engine, the cel bus |
| WO 94/16382 | Expansion Bus — the XBUS protocol |
| WO 94/16383 | Digital Signal Processor Architecture — the DSPP instruction set, semaphores, DMA |
| US 5,502,462 | Video display list timing — the display list processor's line order |
| US 5,742,778 | Video display list timing |

## The 3DO SDK (as shipped to developers)

Vendored under [`corpus/sdk`](../corpus/sdk), from the
[`trapexit/3do-devkit`](https://github.com/trapexit/3do-devkit) archive:

- `hardware.h` — the display list format, the video mode bits, the base
  addresses of the chips
- `hardware_addrs.h` — `CLIO_ADDR`, `MADAM_ADDR`, `DSP_ADDR` and the rest
- `operamath.h` — the matrix unit's operation set and its fixed-point formats

**Only the three headers above are corpus.** The SDK's developer documentation
(Graphics Programming Guide and DevDocs) is not vendored here and may not be
cited by a brief; the SDK's library and operating-system source is the 3DO
Company's implementation, not a description of the hardware, and is not
vendored or read.

## The 3DO Company's own hardware documents

Vendored under [`corpus/hardware`](../corpus/hardware) and
[`corpus/patents`](../corpus/patents), from the
[`trapexit/3do-docs`](https://github.com/trapexit/3do-docs) archive:

- **Opera Hardware Addresses, 1993-10-20** — the 3DO Company's own address
  map: the CLIO's registers, their offsets, their bits and their meanings.
  This is the primary authority for the CLIO.
- **Opera Specification, 1993-08-18** — the 3DO Company's master
  specification of the machine: the CPU and its memory management, the
  audio subsystem, the video subsystem, the file system, the timing, and
  the detail behind the address document. Where the address document says
  what a register does, this says what the machine does.
- the patents listed above, as PDFs
- **the FZ-1 service manual supplements** — the main logic board and the
  CD-ROM drive, as PDFs
- **the FZ-1 Technical Guide** — Panasonic's own guide to the machine:
  the CD-ROM Interface Gate Array and the CD-ROM drive's specification
- the remaining data sheets and service manuals, fetched as a routine
  needs them

Text extractions of the vendored PDFs are in [`corpus/text`](../corpus/text),
so a brief can cite a line. Where the extraction and the PDF differ, the PDF
is the authority.

## ARM

The three vendored ARM60 manufacturer datasheets and opcode reference under
[`corpus/hardware`](../corpus/hardware) (GEC Plessey Semiconductors, VLSI
Technology, Zarlink Semiconductor, and `arm_opcode_reference.pdf`) — the ARM60
core as implemented in the 3DO: ARMv3, 12.5 MHz, no Thumb, no long multiply,
no coprocessor interface. (ARM DDI 0100I is not vendored and is not part of
the corpus.)

## Hardware measurements

Real 3DO hardware (a Panasonic FZ-1) measured by the capture rig described in
[`docs/hardware/traces.md`](../docs/hardware/traces.md). Raw captures are
committed under `crates/trace/` and are replayed as integration tests.

## Not in the corpus

- The source of any other 3DO emulator, in any language, including this
  organisation's earlier cores.
- Disassembly or decompilation of any other emulator.
- Binaries or data from another emulator.

Measurements of *another emulator's* behaviour are also out of bounds: they
describe an implementation, not the hardware.

## Third-party format documentation

Where a container or device format is described by someone else's
documentation rather than by a specification, it is named as such in the
ledger row — for example the CD image layout (published Red Book layout, not
3DO-specific) or the CHD container format (described by libchdr's
documentation, BSD-3-Clause; no libchdr code is vendored).

## Using the corpus

A brief given to an implementing agent contains the relevant section of one
of these documents and nothing else. See [`../agents/BRIEF.md`](../agents/BRIEF.md).
