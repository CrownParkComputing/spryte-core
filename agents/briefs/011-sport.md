# Brief 011 — the serial port

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routines:** `sport.transfer`, `sport.shutdown`

## What the hardware does

From The 3DO Company's *Opera Hardware Addresses* document of 1993-10-20,
section 2.3 "SVF" (page 19, and the note that follows it on page 21), and
the decode table in section 2.0 (page 6), with the base address from
`corpus/sdk/hardware_addrs.h` (`SPORT_ADDR`, `x'03200000'`).

The 3DO's serial port is reached through the SVF window. The document gives
its address decode as one pattern with three fields:

> 'A' = page number (512 word addresses per page), 'S' = set selector.
> 'F' = function type. Remember that the data bits are used as mask bits.
> A '1' in the data bit will allow the transfer for that bit to occur.

and then the four selections that follow from it:

| Address | Function |
|---|---|
| `x'320xxxx'` | SPORT transfer, read or write |
| `x'3202xxx'` | write to the colour register (the nine address bits are not significant, so they are set to zero) |
| `x'3204xxx'` | flash write |
| `x'3206xxx'` | CAS before RAS refresh/reset (CBR) |

**`sport.transfer`** — the decode: an address in the SVF window selects one
of those four functions, and a transfer carries the mask the document
describes.

**`sport.shutdown`** — the document's note that "there is a shut down
process for the SC that must be followed in order to prevent an erroneous
ABORT of the SPORT transfer function": what the process is, and what the
transfer does before it has happened.

## What you must write

`crates/core/src/sport.rs`: the decode and the transfer. The memory map
already knows the SVF window (`crates/core/src/memory.rs`): read it for the
house style and for the way the windows are named.

The corpus is thin here. Say so in the ledger row's notes, and say what
would settle it.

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
`docs/modules/sport.md`.
