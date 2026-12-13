# Brief 026 — the CD-ROM drive

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routines:** `drive.commands`, `drive.transfer`

## What the hardware does

The disc's *contents* are `crates/core/src/disc.rs`'s business. This is
the other half: the drive the CPU talks to.

Panasonic's own technical guide to the FZ-1 — the machine this project
emulates — documents it, in the corpus as
`corpus/text/panasonic_fz-1_technical_guide_us.txt` (the PDF is the
authority):

- **4-2, "CD-ROM Interface Gate Array (OSA) Specification"** (p.4-3) —
  "This specification is for the 3DO IM System CD-ROM Interface Gate Array
  (IC600 called 'OSA') with Expansion port. This Gate Array is working as
  buffer among the CLIO Expansion bus, the Expansion port and the
  internal CD-ROM drive. The OSA has selection circuit for CD-ROM drive
  according to the 3DO IM Expansion bus specification."
- **4-3, "CD-ROM Drive Specification"** (p.4-6 onwards):
  - 4-3-1 Introduction — "FIFO based data interface to 3DO IM System",
    "32K Bytes Buffer Memory", "4.0 Mbytes/sec burst transfer rate from
    buffer to 3DO IM System", and the formats it reads: CD-DA, CD-ROM
    Mode 1, Mode 2 (ISO 9660), Mode 2 / XA, and CD-WO.
  - 4-3-2 Connectors — the drive's connectors and their pin names.
  - 4-3-3 Commands — "All commands sent to the CD-ROM drive are 7 bytes
    in length except the Abort command." The table gives every command
    with its operation code, the bytes it puts in the data FIFO and the
    bytes it puts in the status FIFO: Seek (01H), Spin Up (02H), Spin
    Down (03H), Diagnostics (04H), Drawer Open (06H), No Operation
    (05H), Drawer Close (07H), Abort (08H), Mode Set (09H), Reset (0AH),
    Flush (0BH), Read Data (10H), Data Path Check (80H), Read Error
    (82H), Read Identification (83H), Mode Sense (84H), Read Capacity
    (85H), Read Header (86H), Read Sub Q (87H), Read UPC (88H), Read
    ISRC (89H), Read Disc code (8AH), Read Disc Information (8BH), Read
    TOC (8CH), Read Session Information (8DH). And the status
    semantics: "All commands except the Reset Command return a Status
    Byte in the Status Return FIFO ... All commands except the Read Sub Q
    command and the Reset Command also return a Command Tag Byte in the
    Status Return FIFO ... corresponds to the Operation Code of the
    command."

**`drive.commands`** — the command set: the operation codes, the
seven-byte command, the abort command's exception, what each command puts
in the data FIFO and what it puts in the status FIFO, and the status byte
and command tag byte.

**`drive.transfer`** — a read: the FIFO data path from the drive's buffer
to the machine, the burst rate, and the formats the drive reads.

## What you must write

`crates/core/src/drive.rs`: the drive.

Read `crates/core/src/disc.rs` first — it is the other half of this, and
it says what the machine's side expects. Read
`crates/core/src/xbus.rs` and `crates/core/src/pbus.rs` for the house
style and for the way the buses are modelled.

## What this closes

With the drive (this brief) and the disc (brief 021), the machine can
read a published image. The pieces in between — the OSA's wiring and the
drive's buffer's refill — are hardware; the document gives the
characteristics, and where it does not, the routine records the gap.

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

The file, the tests, the ledger rows, and a section for
`docs/modules/drive.md`.
