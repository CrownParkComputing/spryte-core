# Brief 004 — the memory map and the bus

**Issued:** 2026-11-21 · **Implementer:** a fresh agent, corpus only
**Routines:** `memory.map`, `memory.bus`

## What the hardware does

The CPU sees a 24-bit address space with several windows in it. From
`corpus/sdk/hardware_addrs.h`, which is the SDK's own header:

| Window | Base |
|---|---|
| DRAM | 0x00000000 |
| VRAM | 0x00200000 |
| ROM | 0x03000000 |
| SLOWBUS | 0x03100000 |
| NVRAM | 0x03140000 |
| SPORT | 0x03200000 |
| MADAM | 0x03300000 |
| CLIO | 0x03400000 |
| UNCLE | 0x0340C000 |
| TRACE | 0x03600000 |
| SRAM | 0x03700000 |

The decode itself is in The 3DO Company's *Opera Hardware Addresses*
document of 1993-10-20: how the address lines select a device, which
lines are decoded and which are not, and what the CPU sees at each window.

**`memory.map`** — the memory map: an address resolves to the device that
answers it, and the windows are where the documentation says they are.

**`memory.bus`** — the bus: how the CPU's accesses reach the devices, with
the documented address decode and the documented bus behaviour.

## What you must write

`crates/core/src/memory.rs`: the map and the access path. Model the
windows, the sizes the documentation gives, and what an access to an
unmapped address does.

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
`docs/modules/memory.md`.
