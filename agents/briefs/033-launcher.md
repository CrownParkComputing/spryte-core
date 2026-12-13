# Brief 033 — the launcher

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routine:** `front.main`

## What this is

The front end is a library; something has to run it. This is that
something: the binary that opens the window, loads the ROM, mounts the
disc, and runs the machine.

**`front.main`** — the launcher: the command line, the machine's start-up,
and the loop.

## What it does

- Takes the ROM path, the disc path, the profile and the speed from the
  command line, and says what it is doing.
- Loads the ROM into the machine's ROM window and mounts the disc on the
  drive — both of which `crates/core/src/machine.rs` and
  `crates/front/src/shell.rs` already know how to do.
- Runs the machine and presents its picture.
- **Has a headless mode**: no window, and the picture written to a file
  instead. The machine runs for a given number of frames or until the
  program stops, and each frame is written as a PPM.

The headless mode is not a convenience; it is how a title is checked.
There is no display on the machine this is built on, and a picture written
to a file is the only way to see what the machine drew. Write the picture
in the order the picture is presented — the scanout's order, not the
frame buffer's storage order.

## What it must not do

- **Do not read the BIOS, or any disc image, for what it says about the
  hardware.** They are data the machine runs. The launcher loads the ROM
  as opaque bytes and the disc as a medium, and nothing more.
- Do not change the machine, the drive or the presentation. The launcher
  is the host's side: it starts the machine, feeds it a pad, and shows
  what comes out.

## The two profiles, and the two speeds

The profile is the machine's: Original, or Optimised, which presents the
picture larger and reconstructed. The speed is the host's: Regular, or
Faster. They are independent, and the command line says so. `crates/front/src/shell.rs`
already has both, and their meanings are in `docs/modules/front.md`.

## What you must write

`crates/front/src/main.rs` — the binary — and whatever it needs.

Read `crates/front/src/shell.rs` first: it holds the shell, the speed, the
launch, and the adapter the machine runs through. This brief is about
putting a command line in front of it.

## Constraints

- Implement only what the corpus states and what this brief adds. Where
  either is silent, say so in a comment and record the choice.
- **Do not consult any other 3DO emulator's source, in this repository or
  anywhere else, and do not search the internet for an implementation.**
- Write the unit test named in the ledger row. The test asserts what this
  brief states — for instance, that the headless mode writes a picture of
  the frame's size and that the profile and the speed do not change each
  other.
- Comment the routine with the citation: `//! Authority: <document>, <section>.`
- New files carry `MIT` — the work is yours.

## Deliver

The binary, the tests, the ledger row, and the section for
`docs/modules/front.md` that says how the launcher is used.
