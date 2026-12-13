<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# Brief 055 — find the CPU-visible path the BIOS uses for the CD

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routine:** `xbus.cd_rom` / `drive.cd_read` (reachability), and the
expansion-bus decode that carries it

## What this is

Brief 054 built the CD service and wired the internal CD-ROM as expansion-bus
device 0. The measurement it took is the reason this brief exists:

```text
title diagnostic: instructions 128122717; cycles 252954860; complete frames 600;
drive medium reads: 0 calls, 0 bytes; mounted disc Some(0); stop None
```

**Those instruction and cycle counts are identical to the run before the
wiring existed.** The BIOS's behaviour did not change by one instruction.
The BIOS draws the 3DO boot animation, and then it spins — and it never
touches the drive, because it never touches the path that was wired.

So the service may be correct and simply not on the road the BIOS drives on.
Your job is to find the road.

## How to find it — the machine's own observation, not the BIOS's code

Instrument the emulated machine's **bus decode**: log the CPU's accesses to
the CLIO, expansion-bus, slow-bus and CD-ROM register windows after the boot
animation has been drawn, with their addresses. That is the machine
observing itself — the same traffic a logic analyzer would show on the real
board — and it is how a hardware engineer finds which chip register the
firmware uses.

**Do not disassemble the BIOS, do not decompile it, do not copy any byte of
it into this tree, and do not present its contents as a claim.** You are
reading the machine's bus traffic, and the *corpus* tells you what the
registers mean. If the traffic shows a register the corpus does not
describe, say so; do not guess what the BIOS wanted.

## What the corpus settles

- **Panasonic FZ-1 Technical Guide (US)**, §4-2 (printed p.4-3): the OSA
  (IC600, the CD-ROM Interface Gate Array) is a buffer between the CLIO's
  expansion bus, the expansion port and the internal CD-ROM drive; it
  selects the internal drive according to the 3DO IM expansion-bus
  specification; its signals to the drive are `CDCMD-`, `CDEN-`, `CDHWR-`,
  `CDHRD-`, `CDRST-`, `CDWAIT-`, `CDMDCHG`, `CDDTEN-`, `CDSTEN-`.
  §4-3-1 through §4-3-3 (printed pp.4-3 through 4-8, PDF pp.25–30): the
  command framing (seven bytes except Abort), the operation code in byte
  zero, Read Data `0x10`, the status FIFO (Command Tag, payload, final
  Status Byte) and the data FIFO.
- **Opera Hardware Specification**, 1993-08-18, §3.14 (printed p.77): the
  CD *control* interface "is now entirely a user interface concern and not
  part of the hardware specification" — so the corpus does not describe the
  CPU's view of the CD registers. That is a limit to state, not a gap to
  fill by guessing.
- **Opera Hardware Specification**, §6.1.2 step 14 (printed p.113): at
  least 200 ms must have elapsed since the release of reset before the
  CD-ROM startup; the startup sequence requires it.
- **Opera Hardware Specification**, §3.22.3–3.22.5 (printed pp.105–107):
  the expansion bus's transfers.
- The existing rows `xbus.cd_rom` and `drive.cd_read` carry the corpus
  authority for the framing and the read path. Read them before you start.

## What you must write

1. The **reachability**: the CPU-visible register(s) the BIOS uses for the
   CD, named with the corpus passage that identifies them, wired to the
   drive service so that a command written there reaches the drive and the
   drive's bytes come back.
2. If the corpus does **not** identify those registers, say so plainly and
   record the traffic you observed as evidence, with the addresses and the
   values written and read. Then implement only what the corpus supports:
   an explicitly documented host-side mapping, or a refusal that names the
   gap. Do not invent a register map and do not present the BIOS's traffic
   as the authority for one.
3. Unit tests for the wiring: that a write to the identified register
   reaches the drive; that a read of the status register reports the
   documented conditions; that a command to another device does not.
4. Ledger rows updated honestly: which row now claims reachability, with
   the corpus passage and the traffic evidence in its `notes`, and the
   stage it can honestly hold.

## The measurement that decides this brief

```sh
mkdir -p target/brief-055/tmp
TMPDIR="$PWD/target/brief-055/tmp" CARGO_NET_OFFLINE=true \
  tools/c5-title-boot.sh \
  <library>/bios/panafz1.bin \
  "<library>/games/Road Rash (USA).chd" \
  target/brief-055/run 600 original
```

Report: the `drive medium reads` count (it must be **greater than zero** if
the BIOS reaches the disc), the instruction and cycle counts against the
baseline above, the first unsupported operation if the machine stops, and
what the picture shows. A frame that is the *title's* own output rather than
the BIOS's is the thing to look for; if it appears, say what it shows.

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
