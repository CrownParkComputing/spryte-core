# Brief 022 — the demonstration ROM

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routines:** `rom.self_test`, `rom.build`

## What this is

The project's own ROM: a self-test that exercises the machine without a
commercial BIOS and without a disc. It is the way the core is shown to
work before the disc path exists, and it is the way a fault in the
emulation is found at all.

**`rom.self_test`** — the ROM's program: it exercises each chip and
reports what it found.

**`rom.build`** — the build of the ROM image: the sources, the
assembler invocation, and the image the machine loads.

## What the corpus settles

Everything the ROM touches:

- the CPU: the ARM60 instruction set, from the three datasheets and the
  opcode reference (`corpus/hardware/`); the machine is **big-endian**
  ("ARM Core processor (static cell, added instructions, big-endian, 32
  address bits)", *Opera Hardware Specification*, 18 August 1993,
  section 1.1), and it is ARMv3: no Thumb state.
- the ROM window: `corpus/sdk/hardware_addrs.h` — `ROM_ADDR`,
  `0x03000000`.
- the CLIO's registers: *Opera Hardware Addresses*, 1993-10-20,
  section 2.4.
- the display list and the cel: WO 94/10644 and WO 94/10643.
- the DSPP's instruction set: WO 94/16383.
- the pad: WO 94/10636.

The ROM is *the project's own work*, like the enhancements: the corpus
says what the hardware does, and the ROM is written against it.

## What you must write

`rom/` — the sources and the build, and the image the machine loads at
`ROM_ADDR`.

**The toolchain on this machine is clang**, which assembles big-endian
ARM:

```
clang --target=armeb-none-eabi -mcpu=arm7tdmi -mno-thumb -c rom.s -o rom.o
llvm-objcopy -O binary rom.o rom.bin
```

Use it. Do not add a build dependency the machine does not have.

**What the ROM does**, in this order:

1. Establish that it is running: write a magic word to a known address,
   read it back, and fail loudly if it does not match.
2. Exercise the CLIO: write and read back its registers, and check the
   documented read-only and write-only behaviour.
3. Draw: build a display list with a cel in it, point the machine at it,
   and let the raster engine put it on the screen. The picture is the
   machine's own — the enhanced profile presents it larger, the standard
   profile presents it as drawn.
4. Make a sound: run the DSPP on a short piece of audio and let the
   audio subsystem play it.
5. Read the pad, and show what it read.
6. Report: leave a pass/fail summary where the harness can find it — a
   word in DRAM, and a line of text on the screen.

**What the ROM must not do:** it must not depend on anything the machine
does not have. It runs on the FZ-1, so it uses the FZ-1's revision of
the hardware, and it says which one it assumes.

## Constraints

- Implement only what the corpus states, and only what this brief adds.
  Where either is silent, say so in a comment and record the choice.
- **Do not consult any other 3DO emulator's source, in this repository or
  anywhere else, and do not search the internet for an implementation.**
  The previous core had a demonstration ROM; it is not to be read, copied
  or consulted, and neither is any other emulator's.
- Write the unit test named in the ledger row. The test asserts what the
  cited passage states.
- Comment the routine with the citation: `//! Authority: <document>, <section>.`
- New files carry `MIT` — the work is yours.

## Deliver

The ROM sources, the build, the tests, the ledger rows, and a section for
`docs/modules/rom.md` that says what the self-test checks and how its
result is read.
