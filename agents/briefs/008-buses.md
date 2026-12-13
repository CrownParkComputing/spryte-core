# Brief 008 — the player bus and the expansion bus

**Issued:** 2026-11-21 · **Implementer:** a fresh agent, corpus only
**Routines:** `pbus.pad`, `xbus.protocol`

## What the hardware does

Two small, self-contained bus protocols, each from one of The 3DO
Company's patents:

- WO 94/10636, "Player Bus Apparatus and Method"
  (`corpus/text/wo09410636a1_-_player_bus_apparatus_and_method.txt`) — the
  bus the controller is plugged into: a daisy chain of device reports, the
  address each device answers at, the report's format, and the electrical
  arrangement of the chain.
- WO 94/16382, "Expansion Bus"
  (`corpus/text/wo09416382a1_-_expansion_bus.txt`) — the expansion bus the
  peripherals hang off: framing, addressing, and the padding at the end of
  a report.

**`pbus.pad`** — a pad reports its buttons, stick and expansion in the
documented format, daisy-chained across the bus.

**`xbus.protocol`** — the expansion bus carries device reports with the
documented framing, addressing and padding.

## What you must write

`crates/core/src/pbus.rs` and `crates/core/src/xbus.rs`.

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

The files, the tests, the ledger rows, and sections for
`docs/modules/pbus.md` and `docs/modules/xbus.md`.
