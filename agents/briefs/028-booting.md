# Brief 028 — booting a title

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routines:** `machine.boot`, `front.launch`

## What this is

The machine runs; nothing starts it. This is the last mile: the ROM the
CPU starts at, the disc the drive serves, and the hand-over between them.

**`machine.boot`** — the machine's start-up: the ROM image in the ROM
window, the reset, and the first instruction fetched.

**`front.launch`** — the hand-over: the front end's chosen disc becomes
the drive's medium, the chosen ROM becomes the machine's, and the machine
runs.

## What the corpus settles

- the ROM window's address and size: `corpus/sdk/hardware_addrs.h`
  (`ROM_ADDR`, `0x03000000`) and *Opera Hardware Addresses*, 1993-10-20,
  section 2.0;
- the reset and the release: *Opera Hardware Specification*, 18 August
  1993, section 6 — `crates/core/src/machine.rs` already models it;
- the drive's commands and its FIFO: Panasonic's FZ-1 Technical Guide,
  sections 4-2 and 4-3 — `crates/core/src/drive.rs` already models it;
- the disc's contents: `crates/core/src/disc.rs` already models it.

Read all four before you start. They are this project's own work, so
reading them is not what the quarantine forbids.

## The ROM image, and whose it is

The machine runs a ROM image the caller supplies. There are two kinds, and
the difference matters:

- **The project's own demonstration ROM** — `rom/rom.bin`, built by
  `rom/build.sh` from `rom/rom.s`. It is ours, it exercises the machine,
  and it cannot boot a commercial disc.
- **A BIOS** — the 3DO Company's own program, which the machine runs the
  way the hardware runs it. It is not copied into this repository, it is
  not consulted as a source of hardware behaviour, and the emulator never
  looks inside it. It is data, the way a disc is data: the machine runs
  it, or it does not.

The brief for this routine is about the *hand-over*, not about either
image's contents.

## What you must write

`crates/core/src/machine.rs` (or beside it): the boot — the ROM window
filled with the image, the reset, the first fetch.

`crates/front/src/shell.rs`: the launch — the disc the caller chose
becomes the drive's medium, the ROM the caller chose becomes the
machine's, and the machine runs under the profile the caller chose.

## Constraints

- Implement only what the corpus states, and only what this brief adds.
  Where either is silent, say so in a comment and record the choice.
- **Do not consult any other 3DO emulator's source, in this repository or
  anywhere else, and do not search the internet for an implementation.**
  And do not read the BIOS or any disc image for what it says about the
  hardware: they are data the machine runs, not a description of it.
- Write the unit test named in the ledger row. The test asserts what the
  cited passage states.
- Comment the routine with the citation: `//! Authority: <document>, <section>.`
- New files carry `MIT` — the work is yours.

## Deliver

The code, the tests, the ledger rows, and the sections for
`docs/modules/machine.md` and `docs/modules/front.md` that say how a
title is started.
