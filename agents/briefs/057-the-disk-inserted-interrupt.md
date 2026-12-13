<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# Brief 057 — the Disk Inserted interrupt: the CD's report and the CPU's answer

**Issued:** 2026-11-23 · **Implementer:** a fresh agent, corpus only
**Routine:** `xbus.dipir` (new row) — the device's media-change report, the
expansion interface's latch, the CLIO's `DIPIR1`/`DIPIR2` and the interrupt
bit that reaches the CPU

> **Correction, 2026-11-23.** This brief's first reading of the trace was
> wrong and the corpus settles it. `x'0048'` is `SetInt0EnBits`, and the
> value `2` sets **bit 1** of interrupt word 0 — `VINT1` — not bit 2. The
> BIOS enables `VINT1`, acknowledges it each field by writing `2` to
> `x'0044'`, `ClrInt0Bits`, and never enables the expansion-bus source.
> And the `DIPIR` interrupt is **interrupt word 1, bit 1** ("1  Disk
> Inserted  DIPIR"), not a bit of word 0. The implementer read the PDF and
> found both; the corpus decides, and the correction is recorded here so
> the brief and the ledger agree on what was claimed and what was true.

## What this is, and why this brief exists

Brief 055 measured the machine's own bus traffic over a 600-frame FZ-1 boot
(`docs/hardware/brief-055-bus.txt`). Brief 056 walks the corpus's
release-from-reset list. Between them, one line of that traffic names the
place the BIOS stops:

```text
6128394  1  W 0x0340000c Word 0x00000005  Clio 0x000c   VInt1 = 5
6128397  1  W 0x03400048 Word 0x00000002  Clio 0x0048   SetInt0EnBits = 2
```

`x'0048'` is `SetInt0EnBits` — "Set interrupt enable bits" — and the value
`2` sets **bit 1 of interrupt word 0**, which the corpus's table for that
word names:

> 1  Vertical  VINT1  no

So the BIOS enables `VINT1` (and sets `VInt1` to scan line 5 at
`x'000C'`), and from frame 2 to the end of the run it does nothing else but
poll `VCNT` and write `2` to `x'0044'`, `ClrInt0Bits` — clearing the
pending bit of source 1, `VINT1`, once per field, which is how it
acknowledges `VINT1`. It never reads or writes the expansion-bus windows
(`0x03400400`–`0x034005ff`) at all, not once, aborted accesses included,
and it never enables the expansion-bus source.

That is why the `DIPIR` question matters: the corpus's word-1 table gives
the expansion bus's own interrupt source a different place,

> 1  Disk Inserted  DIPIR  no

so the disk-inserted report is a **word 1** interrupt, and the machine
that must raise it is the one the BIOS has not reached.

So the BIOS's own interrupt handling is ordinary vertical-interrupt
housekeeping; the expansion bus is never touched. What the BIOS is *not*
doing is reaching the CD, and the corpus says who must first report a
media change for the CD to be usable at all.

## What the corpus settles

- **Opera Hardware Specification**, 1993-08-18, §3.22.1 "'Disk Inserted'
  Process (DIPIR)" (printed pp.103–104). DIPIR is "Disk Inserted, Provide
  Interrupt Response". "Events at devices at the expansion bus that indicate
  a media change (or a possibility of a media change) will cause the device
  to report this event." Then, verbatim and in the document's own structure:
  - "At the device: At release from power on reset or reset caused by the
    expansion bus reset signal or the poll register reset signal, **the
    device must activate the media change signal so as to set the media
    change flipflop in the Interface logic.**"
  - "At the expansion Interface, the protective mode will be: 1. The event
    will be remembered in a flipflop (MDAFF) until explicitly cleared by
    the CPU. 2. The MDAFF is set by the expansion bus reset signal. 3. The
    MDAFF is cleared when its corresponding reporting bit is cleared by a
    write to the poll register. 4. The corresponding bit in the poll
    register is used to drive the RDYB line and provide Indication of DIPIR
    to CLIO."
  - "In the system, the following mechanism is invoked: 1. If DIPIR1 bit Is
    not already on, then it is set on, the current device address is stored
    in the DIPIR1 address register, **and the DIPIR interrupt bit is set.**"
  - The permitted-transaction table: with `DIPIR1` on, transactions to
    devices other than the DIPIR1 device are allowed, and to the DIPIR1
    device only write-select, read-select, write-poll and read-poll.
  - The CPU's response: "1. Write to the poll register to clear the MDAFF.
    2. Write a 'soft reset and DIPIR clear' code to CLIO... 3. The DIPIR
    interrupt bit may be cleared at any time." And: "**The CPU can not
    directly set the DIPIR bits.**"
  - §3.22.2 "Device DIPIR" (printed p.104) gives the CD-ROM device's own
    version of it: "The media change notification is either the closing of
    the door or tray, or power-up, or reset. At any of these events, the
    'DOOR' flipflop will be set"; "When any subsequent 'WRITE' cycle
    happens on the interface (regardless of device address), the contents of
    the 'DOOR' flipflop will be transferred to the 'DOORPOLL' flipflop";
    "When any 'WRITE COMMAND' or 'WRITE CONTROL' cycle to this device
    occurs, the device will report the status of the 'DOORPOLL' flipflop on
    the Interface 'RDY' line"; "The 'DOOR' flipflop can only be cleared by
    an explicit 'CONTROL' event from the OPERA."
  - §3.22.3 "Device Identification" (printed pp.104–105): the expansion bus
    address assignment, "The first device in the chain will have address
    '0'", "Device number 15 is used to identify the motherboard expansion
    logic", and the internal/external device distinction with CLIO's
    programmable signal delays.
- **Opera Hardware Addresses**, 1993-10-20, §2.4: `DIPIR` at `x'0410'` —
  "Read DIPIR information", with bit 0→7 `DPR2DEV` (DIPIR2's device
  number), bit 14 `OLDDPR2`, bit 15 `DPR2` (DIPIR2 currently), bit 16→23
  `DPR1DEV` (DIPIR1's device number), bit 30 `OLDDPR1`, bit 31 `DPR1`
  (DIPIR1 currently) — and `DIPIR2` at `x'0414'`, which the document gives
  to GREEN hardware only. The same section's interrupt tables give bit 2 of
  interrupt **word 0** as `EXINT`, the expansion bus, level sensitive, and
  bit 1 of interrupt **word 1** as `DIPIR`, "Disk Inserted" — the report
  §3.22.1 describes, in the word the corpus puts it in.
- **WO 94/16382**, Detailed Description, II.F "Poll Register Definition"
  (printed p.15): bit 1 `Interrupt Disable-` (R/W, changed only by the
  Opera System), bit 2 `Media Access`, bit 3 `Reset-`, bit 4 `StatValid-`
  ("Also indicates the expansion device is requesting an interrupt"), bit 5
  `ChunkValid-` (the same), bits 0, 6 and 7 reserved and returning zero;
  "The Interrupt Disable- and Reset- bits of the Poll Register can be read
  and written in a standard fashion. Data written to the ChunkValid- or
  StatValid- bits of the Poll register is ignored and has no effect."
- **Panasonic FZ-1 Technical Guide (US)**, §4-2 (printed pp.4-3–4-4): the
  OSA (IC600) is the CD-ROM Interface Gate Array between the CLIO's
  expansion bus, the expansion port and the internal CD-ROM drive; it
  selects the internal drive according to the 3DO IM expansion bus
  specification; the internal drive is expansion-bus **device 0**; its
  signals to the drive are `CDCMD-`, `CDEN-`, `CDHWR-`, `CDHRD-`, `CDRST-`,
  `CDWAIT-`, `CDMDCHG`, `CDDTEN-`, `CDSTEN-`. **`CDMDCHG` is the media
  change signal.**
- The existing rows `xbus.protocol`, `xbus.cd_rom`, `clio.xbus`,
  `clio.interrupts` and `clio.register_map` carry the corpus authority for
  the parts they own. Read them; do not restate them.

## What the tree does today, so you need not rediscover it

- `crates/core/src/clio/xbus.rs::exint_asserted` is the machine's existing
  expansion-bus interrupt: `poll & 0x02 != 0 && poll & 0x30 != 0x30` — the
  host has not disabled interrupts (the patent's `Interrupt Disable-` bit
  1) and the device is asking for one (its `StatValid-` or `ChunkValid-`
  bit). The CLIO feeds that level into its interrupt word 0, bit 2, and the
  CLIO's interrupt request drives the CPU's FIQ.
- `crates/core/src/xbus.rs::poll_byte` builds the poll byte from the
  patent's II.F layout: the control bits the host wrote, media access at
  bit 2, the status FIFO's emptiness at bit 4 and the data FIFO's chunk
  state at bit 5.
- `crates/core/src/clio.rs` holds `dipir` and `dipir2` words, readable at
  `x'0410'` and `x'0414'`, and nothing in the tree ever sets them.
- The row `clio.interrupts` owns how a source becomes an interrupt and how
  the CPU sees it; the row `clio.register_map` owns the register map.
- The internal CD drive is already expansion-bus device 0 (brief 054) and
  is reachable from the CPU through the CLIO's device windows.

**Extend that model; do not build a second one.** The corpus describes two
reasons for the expansion bus to interrupt: the device asking for one with
data ready (which the tree already has) and the media-change report
(§3.22.1 and §3.22.2 above), which it does not.

## What you must write

1. **The device's report.** The internal CD drive, as device 0, activates
   the media change signal at release from reset, as §3.22.1 requires, and
   the expansion interface latches it (MDAFF) until the CPU clears it.
2. **The indication to the CLIO.** The poll register's reporting bit drives
   RDYB, which is the indication of DIPIR to the CLIO; the CLIO then sets
   `DIPIR1` with the device's address and sets the DIPIR interrupt bit,
   which is the expansion-bus interrupt in interrupt word 0.
3. **The CPU's answer.** The BIOS's response path must work: the write to
   the poll register that clears the MDAFF, and the 'soft reset and DIPIR
   clear' write to the CLIO. Whether the machine implements the soft reset
   is its own question; report what the corpus settles and what it does not.
4. **The transaction rules** while DIPIR is on, if the corpus settles them
   for the machine you are building. If it does not, say so.
5. Unit tests for each of the above, named in the ledger row, and the
   ledger rows updated honestly: authority, licence basis, the corpus
   passage, the implementer, the stage the row can honestly hold.

## The measurement that decides this brief

```sh
mkdir -p target/brief-057/tmp
TMPDIR="$PWD/target/brief-057/tmp" CARGO_NET_OFFLINE=true \
  RETRO3DO_BUS_TRACE="$PWD/target/brief-057/bus-accesses.log" \
  tools/c5-title-boot.sh \
  <library>/bios/panafz1.bin \
  "<library>/games/Road Rash (USA).chd" \
  target/brief-057/run 600 original
```

Report: the instruction and cycle counts against the baseline
(128,122,717 instructions and 252,954,860 cycles for 600 frames), the
`drive medium reads` count (**greater than zero** if the BIOS reaches the
disc), the first unsupported operation if the machine stops, whether the
expansion-bus windows are now touched at all, and what the picture shows. A
frame that is the *title's* own output rather than the BIOS's is the thing
to look for; if it appears, say what it shows.

**A failed boot is evidence.** If the BIOS still spins at the logo, name
what the traffic shows, what the corpus says about it, and what would
settle it. Do not weaken a rule to make the boot get further: if the
corpus does not settle something, say so and leave the machine refusing.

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
