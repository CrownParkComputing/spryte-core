# Brief 017 — the protection: the fence, the abort, the privileged interrupt

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routines:** `mmu.fence`, `mmu.abort`, `mmu.privint`

## What the hardware does

The 3DO Company had one document that describes the machine as a whole:
*Opera Hardware Specification*, 18 August 1993
(`corpus/text/opera_specification_1993-08-18.txt`, the PDF is the
authority). Three of its sections are about protection.

**Section 2.4, "Access Protection Modes"** (p.25) — the basic protection
elements, including "ALL ADDRESSES OUTSIDE THE NORMAL RAM RANGE (48
MBytes) can only be accessed by the CPU in 'privileged' mode", and that
the software detects the physical size of the RAM at release from reset
and sets the `VRAMSIZE` and `DRAMSIZE` bits.

**Section 2.4.1, "Abort (for NMI)"** (p.26) — the ARM has no NMI, so the
ABORT signal creates one. The document lists the abort generators:

1. MMU event (including physical address violation);
2. video OMA request during ROM access;
3. ROM write;
4. CREADY timeout;
5. byte writes to the hardware of MADAM or CLIO;
6. any CPU-initiated SPORT request while the SC is running;
7. a word access with a non-zero byte address;
8. a CPU access to REGIS or PIP while CELs are in process.

It also gives the physical address violation conditions, the ROM and
CREADY cases, and the register's semantics: "The status bits are read by
the CPU in a single word. They are all reset by a single command from the
CPU", and "Only one can happen in a particular cycle".

**Section 2.4.2, "PRIVINT (for NMI)"** (p.27) — the events that would be
difficult to unwind as an abort instead cause a regular interrupt. Its
generators: an SVF, OMA or REGIS access above `VRAMSIZE`; a DMA or REGIS
access outside `DRAMSIZE`; a REGIS address calculation overflow. The
violation's address and source are stored in a register that "can only be
written to once ... until it has been cleared", so it captures the first
bad event in a series.

**Section 2.4.3, "MMU / FENCE"** (p.28) — there are 128 bits of fence;
the block size each bit covers depends on the `VRAMSIZE` and `DRAMSIZE`
settings; some settings make a protected system area appear in the fence
map, and that area "is always fenced off from user access"; a control
bit disables the fence abort and the system area fence with it. The
document is explicit that the translator "will not be implemented in the
first silicon", so the fence is the whole of the first-silicon behaviour.

## What you must write

`crates/core/src/mmu.rs`: the fence map, the abort status register, and
the privileged interrupt's register.

**`mmu.fence`** — the 128-bit fence map: the block each bit covers for a
given `VRAMSIZE` and `DRAMSIZE` setting, the protected system area, and
the control bit that disables the fence abort.

**`mmu.abort`** — the abort status register: the generators the document
lists, the single word the CPU reads, the single command that clears it,
and the fact that only one generator can fire in a cycle.

**`mmu.privint`** — the privileged interrupt's generators and the
write-once register that captures the first bad event.

## What you must not do

`crates/core/src/memory.rs` already models the bus, and with it the
abort conditions it could reach from the address document. **Read it, and
do not rewrite it.** What you write is the protection machinery the
specification describes: the fence map, the status register's semantics,
and the privileged interrupt's register. Say in your ledger notes how your
routines relate to the bus's existing behaviour, and where the two
describe the same thing differently.

Do not implement the translator: the document says it is not in the first
silicon.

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
`docs/modules/mmu.md`.
