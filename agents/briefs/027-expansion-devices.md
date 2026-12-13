# Brief 027 — the expansion bus's devices

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routines:** `xbus.devices`, `xbus.poll`

## What the hardware does

`xbus.protocol` exists: the expansion bus's framing and addressing, from
WO 94/16382. What that patent does not settle is how the *system* finds
and talks to a device on the bus — and that is what the CD drive needs.

*Opera Hardware Specification*, 18 August 1993
(`corpus/text/opera_specification_1993-08-18.txt`), section 3.22 "8 Bit
Expansion Bus", pages 103-107:

- **3.22.1 'Disk Inserted' Process (DIPIR)** — the media-change event: the
  device activates its media-change signal, the interface remembers it in
  a flip-flop, the poll register's bit drives the RDYB line, and the
  system's own DIPIR1 and DIPIR2 registers hold the device addresses.
  The protective mode is spelled out: which transactions are allowed to
  which devices while DIPIR1 is on, and what happens when both are on.
- **3.22.2 Device DIPIR** — the device's side.
- **3.22.3 Device Identification** — how a device identifies itself.
- **3.22.4 Device Expansion interface** — the transactions a device
  supports.
- **3.22.5 Device 15** — the expansion buffers' own device number, and
  "device 15 will always have its bit 7 set in the address, and thus
  will always be device x'BF'".

**`xbus.devices`** — a device on the bus: its address, its identification,
and the transactions it supports.

**`xbus.poll`** — the poll register and the DIPIR process: what the
system reads, what the CPU writes to clear it, and the protective mode
while a media change is pending.

## What you must write

`crates/core/src/xbus.rs` already holds the bus's protocol, from the
patent. Add to it, or add a module beside it if that is cleaner.

**What you must not do:** do not rewrite what the patent already
settles — the framing, the addressing and the padding are
`xbus.protocol`'s, and its ledger row cites the patent. Read the file
first, and add the device layer to it.

The drive is the device this is for: `crates/core/src/drive.rs` is being
written on another branch at the same time, and it will use the device
address and the transactions this routine defines. Say in your notes how
the two fit.

## Constraints

- Implement only what the corpus states. Where it is silent, say so in a
  comment and record the choice.
- Do not consult any other 3DO emulator's source, in this repository or
  anywhere else, and do not search the internet for an implementation.
- Write the unit test named in the ledger row. The test asserts what the
  cited passage states.
- Comment the routine with the citation: `//! Authority: <document>, <section>.`
- New files carry `MIT` — the work is yours.

## Deliver

The code, the tests, the ledger rows, and the section for
`docs/modules/xbus.md` that says how a device is found and how a media
change is reported.
