<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# Brief 054 — the CD service, reachable from the CPU

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routine:** `xbus.cd_rom` (wiring), `drive.cd_read` (the read path)

## What this is

The machine now boots the **real FZ-1 BIOS** and draws the 3DO's own boot
animation — the red diamond, the blue cube, the gold ellipsoid and the
"3DO" wordmark — from the BIOS's own code. That frame is in
`assets/boot_animation.ppm`, and the evidence is in `SCOPE.md` under C2.

Then the picture stops. The headless run captures 111 frames at 320×480 and
every frame after the first is byte-identical: the BIOS has drawn its logo
and the machine then waits, because the BIOS cannot read the disc. It has a
title on the disc and no way to get at it.

This brief is the missing service: the **internal CD-ROM drive as expansion-bus
device 0**, reachable from the CPU, so the BIOS's own command bytes reach the
drive and the drive's own status and data bytes come back out.

The bus-side endpoint already exists — `crates/core/src/xbus/cd_rom.rs`, the
row `xbus.cd_rom` — and its own ledger notes say the honest thing about
itself:

> Not wired into the CLIO's device-0 endpoint, and therefore not reachable
> from the CPU: the OSA's gate logic, the expansion bus's arbitration and its
> DMA path are unimplemented, and a title's own loader is not in the corpus.

That sentence is your task list. The corpus does not describe the whole
OSA, but it does describe the command framing, the FIFO lengths and the
poll byte, and the drive's own rules are already in `crates/core/src/drive.rs`.

## What the corpus settles

- **Panasonic FZ-1 Technical Guide (US)**, §4-2 (printed p.4-3): the OSA's
  CD bus, and the assignment of the first internal CD-ROM drive to
  expansion-bus device 0. §4-3-1 through §4-3-3 (printed pp.4-3 through
  4-8, PDF pp.25–30): all commands are seven bytes except Abort; the
  operation code is in byte zero; Read Data is `0x10`; the status FIFO is
  Command Tag, payload, then the final Status Byte; the data FIFO is
  separate from the status FIFO.
- **WO 94/16382**, Detailed Description: §II.B device selection, §II.C–D
  the command, data and status FIFOs, §II.F the poll byte's media-access
  condition, §II.G and following, printed pp.11–21.
- **Opera Hardware Specification**, 1993-08-18, §3.22.3–3.22.5 (printed
  pp.105–107): the expansion bus's transfers and how a device's bytes move
  across it.
- **Opera Hardware Specification**, §3.14 (printed p.77): what the drive
  section does and does not say — it supplies no drive protocol.

The gap the corpus does **not** settle, and that you must not invent: the
Read Data parameter layout (which sector to read), the Status Byte's value,
the OSA's arbitration, and a title's own loader. Where a passage is
silent, say so in the notes and choose a documented, bounded behaviour —
never fabricate a sector address or a reply payload.

## What you must write

1. The **CPU-reachable path** for expansion-bus device 0: the machine's
   CLIO/bus address decode reaches the CD endpoint, the endpoint's
   transaction vocabulary is the one `xbus/cd_rom.rs` already defines, and
   the drive service behind it is `drive.rs`'s existing behaviour, unchanged
   in its own rules.
2. The **read path**: a host-supplied sector stream (the mounted image) is
   served through the drive's existing length and status rules, so a
   Read Data delivers the bytes the host supplies, in order, and the
   command's status bytes travel out afterwards.
3. The device-0 **poll byte** wired to the bus so the BIOS's poll sees the
   drive's documented media-access, empty-status and data-chunk conditions.
4. Unit tests for the wiring: that a command written to another device does
   not reach the drive; that the framing rules hold (six bytes frame no
   command, seven do, Abort waits for the host's boundary); that a Read
   Data delivers host bytes in order; that the poll byte reports the
   documented conditions; that the machine's own decode reaches device 0 and
   no other device.
5. Ledger rows — update `xbus.cd_rom`'s row to say it is now reachable from
   the CPU, with the evidence; add a row for the read path if that is a
   separate routine, with its own authority and unit test; keep `status`
   honest: unit evidence plus a measured run is not a hardware trace.

## The measurement that decides this brief

The BIOS must get further. Run, from your clone:

```
mkdir -p target/brief-054/tmp
TMPDIR="$PWD/target/brief-054/tmp" CARGO_NET_OFFLINE=true \
  tools/c5-title-boot.sh \
  <library>/bios/panafz1.bin \
  "<library>/games/Road Rash (USA).chd" \
  target/brief-054/run 600 original
```

Report, from the machine's own observations: the number of frames, whether
the picture keeps changing after the boot animation, the first unsupported
operation if the machine stops (name it exactly as the machine reports it),
and — if a frame appears that is the *title's* own output rather than the
BIOS's — say so and say what it shows.

**A failed boot is evidence.** If the BIOS still stops at the logo, or stops
on a new unsupported operation, that is a complete and useful answer for this
brief: name the operation, map its offset to the corpus's address map or say
the corpus does not settle it, and record it as the next routine's business.

## Constraints

- Do not read another emulator, another project tree, an internet
  implementation, or any ROM source. The BIOS and the disc are **input
  programs**: do not disassemble them, do not name their contents, and do
  not present anything read from them as a hardware claim.
- Do not read the maintainer's working tree
  `$HOME/projects/cleanroom-3do`; work in your own clone.
- Do not weaken, stub or skip a hardware behaviour to make the boot get
  further. If a register or a command is not in the corpus, refuse it
  explicitly rather than inventing a reply.
- Do not modify `check.sh`, `tools/ledger-gen`, or the gate's expectations.
- Never write to `/tmp`; keep scratch inside your clone.

## Verify

```
./check.sh
```

must end with `check: everything passes`. Commit your work on your branch.
