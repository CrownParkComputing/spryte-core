<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# Brief 056 — the ROM's documented boot sequence, step by step

**Issued:** 2026-11-23 · **Implementer:** a fresh agent, corpus only
**Routine:** `rom.boot_sequence` (new row) — the release-from-reset sequence
the corpus documents, and the first step of it the machine does not satisfy

## What this is

Brief 055 measured the machine's own bus traffic while the FZ-1 BIOS runs.
The measurement is in the tree now, in `docs/hardware/brief-055-bus.txt`, and
its conclusion is the reason this brief exists:

> No access to the CLIO expansion control (`0x03400400`), SEL
> (`0x03400500`), POLL (`0x03400540`), CMDSTAT (`0x03400580`) or DATA
> (`0x034005c0`) occurs anywhere in the run — including aborted accesses.
> After frame 3 the only traffic is a write of `2` to `0x03400044`. The
> picture is still the BIOS logo.

So the CD wiring of brief 054 is correct and simply is not where the BIOS
goes. The BIOS reaches the logo and settles into a per-field loop. The
corpus, however, documents that sequence in detail, and this brief is about
matching the machine against it.

## What the corpus settles

- **Opera Hardware Specification**, 1993-08-18, §6.1.2 "Release from Reset"
  (printed pp.112–113): the ROM's release-from-reset sequence, as a list.
  The reset-cause table; the `PON` path — clear the four reset status bits,
  set the CPU mode and disable CPU interrupts, write the safe `MSYS` and
  `MCTL` bits to MADAM, **wait 100 ms for DRAM power-up**, do the memory
  test, do CBR to both VRAM banks, determine RAM and VRAM sizes and set the
  `MSYS` bits accordingly, do the initial diagnostics including a test of
  the first 64K of RAM, initialize the stack pointer to 64K, copy the
  remainder of the code to RAM at address zero and jump there, set `HDELA`,
  do the remaining diagnostics, set up the static 3DO logo in the frame
  buffer, **transfer Sherry (the kernel) from ROM to `0x10000`, Operator to
  `0x20000`, Dipir to `0x200` and AleSystem to `0x28000`**, store the Sherry
  address `0x10000` at `0x28`, **delay at least 600 ms for Dale**, wait for
  `VCOUNT=10` then enable CLUT transfers, wait for `VCOUNT=10` in the next
  field then enable video transfers, set `ADBIO` to disable software
  controlled muting, initialize the registers for entry to Sherry, and
  **jump to Sherry at `0x10000`**.
- The same section, §6.2 (printed p.113): the video and CLUT DMA enable
  order, and the rule that **`VCNT` 10–13 inclusive is guaranteed free of
  video or CLUT activity**.
- **Opera Hardware Addresses**, 1993-10-20, §2.4: the register map the
  sequence uses — `CLIOREV` at `x'0000'`, `CSYSBITS` at `x'0004'`, `VInt0`
  and `VInt1` at `x'0008'` and `x'000C'`, `WDOG` at `x'002C'`, `HCNT` at
  `x'0030'`, `VCNT` at `x'0034'` (bits 10→0 the V count, bit 11 the `F0`
  field bit, "0 = even field = Left Eye On"), `HDELAY` at `x'0080'`,
  `ADBIO` at `x'0084'`; and MADAM §2.1: the board identification at
  `x'0000'`, `MSYSBits` at `x'0004'`, `MCTL` at `x'0008'` with bit 13
  `CLUTXEN`, bit 14 `VSCTXEN`, bit 15 `PLAYXEN`.
- **Panasonic FZ-1 Technical Guide (US)**: the machine's memory sizes —
  "FZ-1 REAL system has 3M bytes RAM and 1M byte ROM and 32K bytes battery
  backup SRAM" (printed p.3-3) — and the SRAM's behaviour (printed p.3-4):
  "SRAM area is assigned in the 03140000 to 031 ?FFFF range, but only the
  lower byte (8 bits) of the word (32 bits) is meaningful, writes to upper
  24 bits has no mean and reads from upper 24 bits is read as '0'".
- **Opera Hardware Specification** §2.8.2 (printed p.31): NVRAM is 32Kbytes
  of battery backed SAAM, "accessed via the normal byte per word access of
  the slowbus".
- §3.14 (printed p.77): the CD *control* interface "is now entirely a user
  interface concern and not part of the hardware specification". The corpus
  therefore does not describe the CPU's view of the CD's registers. That is
  a limit to state, not a gap to fill by guessing.
- The existing rows `rom.self_test`, `rom.build`, `machine.boot`,
  `machine.boot_title`, `clio.video_counters`, `clio.register_map`,
  `clio.interrupts` and `memory.bus` carry the corpus authority for the
  parts they already own. Read them before you start; do not restate them.

## What brief 055 already established, so you need not repeat it

- The BIOS's poll of `VCNT` does reach `0x80a` — the `F0` field set, line
  10 — so the corpus's "wait for `VCOUNT=10` in the next field" is
  **satisfiable** by the machine as it stands.
- The BIOS writes MADAM `MCTL` with `CLUTXEN` and `VSCTXEN` set, and
  `ADBIO`, `SET_INT0_ENABLE` once, and `HDELAY` `0xc6`.
- During frame 0 the BIOS **writes then reads the whole NVRAM aperture**,
  about 33,761 word accesses each way, ending at `0x0315fffc`.
- After frame 3 the only traffic is `W 0x03400044 ← 2`.

## The open questions this brief must settle

1. **The documented RAM steps.** Did the transfers to `0x10000`, `0x20000`,
   `0x200` and `0x28000` happen, and was `0x10000` stored at `0x28`? These
   are the machine's RAM, so they are the machine's state and may be
   observed: *whether* an address was written, and how many bytes.
   **Do not copy BIOS bytes into this tree, do not dump RAM contents into
   the tree, and do not disassemble or decompile the BIOS.** Report
   presence, size and non-zero facts only.
2. **The NVRAM.** The corpus says 32Kbytes in three places. The machine's
   window is larger and the BIOS touches about 128Kbytes of it. Establish
   the size the corpus settles, the size the machine implements, and what
   the corpus says a slow-bus access beyond the device does. If the machine
   must refuse accesses beyond the device, say so and implement that; if
   the corpus does not settle it, say that instead.
3. **The interrupt path.** The BIOS acknowledges `VInt1` by writing `2` to
   `CLR_INT0_ENABLE` once per field. Establish from the corpus and from the
   machine's state what the CLIO's vertical interrupts are for, when the
   machine raises them, and whether the CPU receives them; the existing row
   `clio.interrupts` and `clio.video_counters` own that ground.
4. **The first step that does not happen.** Walk §6.1.2's list in order and
   report the first documented step the machine does not satisfy, with the
   traffic or state as evidence and the corpus passage beside it.

## What you must write

1. The **finding**: the first documented step the machine does not satisfy,
   or the statement that it satisfies them all, with the evidence for each
   step you checked.
2. If the finding is a machine-side defect the corpus settles, **fix it**,
   with the unit test named in the ledger row, and re-run the measurement.
   The gate is that the machine gets further along the documented sequence.
3. If the finding is a gap the corpus does not settle, **say so** and stop
   there: record the traffic you observed as evidence, name what the corpus
   would have to say to settle it, and do not invent the behaviour. A
   refusal that names the gap is a deliverable.
4. Ledger rows updated honestly: which row now claims what, with the corpus
   passage and the traffic evidence in its `notes`, and the stage it can
   honestly hold.

## How to observe — reuse brief 055's instrument

The launcher's `RETRO3DO_BUS_TRACE` environment variable writes every CPU
bus access to a file, with the cycle, the direction, the address, the value,
the device, the offset and the delivery or abort outcome. Reuse it; do not
build a second one. For the RAM questions, add whatever watchpoint the
machine's own state allows — a RAM write counter per address range is
enough — and report counts, not contents.

## The measurement that decides this brief

```sh
mkdir -p target/brief-056/tmp
TMPDIR="$PWD/target/brief-056/tmp" CARGO_NET_OFFLINE=true \
  RETRO3DO_BUS_TRACE="$PWD/target/brief-056/bus-accesses.log" \
  tools/c5-title-boot.sh \
  <library>/bios/panafz1.bin \
  "<library>/games/Road Rash (USA).chd" \
  target/brief-056/run 600 original
```

Report: the instruction and cycle counts against brief 055's baseline
(128,122,717 instructions and 252,954,860 cycles for 600 frames — the same
counts as brief 054's), the `drive medium reads` count, the first documented
step that fails, the first unsupported operation if the machine stops, and
what the picture shows.

**A failed boot is evidence.** If the BIOS still spins at the logo, name
what the traffic shows, what the corpus says about it, and what would
settle it.

## Constraints

- Do not read another emulator, another project tree, an internet
  implementation, or any ROM source. The BIOS and the disc are input
  programs: observe the machine, never read their code.
- Do not read the maintainer's working tree
  `$HOME/projects/cleanroom-3do`; work in your own clone.
- Do not weaken, stub or skip a hardware behaviour to make the boot get
  further.
- Do not modify `check.sh`, `tools/ledger-gen`, or the gate's expectations.
- Never write to `/tmp`; keep scratch inside your clone.

## Verify

```
./check.sh
```

must end with `check: everything passes`. Commit your work on your branch.
