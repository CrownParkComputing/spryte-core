<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# Brief 047 — `madam.fence_fifo`: MADAM 32-halfword Fence/CEL FIFO and OMA stack register storage

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routine:** `madam.fence_fifo`

## What the hardware does (from the corpus)

1. **Opera Hardware Addresses** (1993-10-20), section 2.1 "MADAM" — "Fence FIFO" (pp. 14–15) and **Opera Hardware Specification** (1993-08-18), section 2.4.3 "MMU / FENCE" (p. 27) and section 3.18.1 "DMA Requesters" (p. 93):
   - MADAM address range `x'3300200' -> x'33002FF'` (`0x0200..=0x02FF`) is the Fence FIFO.
   - "The FIFO is 32 half words (16 bits) tall. It is written to as though it was a full 32 bits wide. It is read at 16 bits per word access. This FIFO is really a CEL data FIFO with some leftover space that is used for the fence bits. There are 128 bits of fence... `(R)-> no change`."
   - In the 32-halfword (`[u16; 32]`) register stack (where CEL Image Data A and B each use 6 words = 12 halfwords per §3.18.1 p. 93, leaving halfwords `12..=15` and `28..=31` for the 128 fence bits):
     - Word write offsets in `0x0200..=0x023C` (`w = (offset - 0x0200) / 4`, `w in 0..16`) write two 16-bit halfwords (`L` = bits 31..16 at index `2 * w`, `R` = bits 15..0 at index `2 * w + 1`), just like the 32-halfword PIP stack (`0x0180..=0x01FC`, pp. 13–14). In particular:
       - `0x0218` (`w = 6`) writes `FENCE0` (`FENCE0L` at halfword 12, `FENCE0R` at halfword 13).
       - `0x021C` (`w = 7`) writes `FENCE1` (`FENCE1L` at halfword 14, `FENCE1R` at halfword 15).
       - `0x0238` (`w = 14`) writes `FENCE2` (`FENCE2L` at halfword 28, `FENCE2R` at halfword 29).
       - `0x023C` (`w = 15`) writes `FENCE3` (`FENCE3L` at halfword 30, `FENCE3R` at halfword 31).
       - Writes to `0x0240..=0x027C` (`X` in the WRITE column) are ignored or accepted without stopping the machine.
     - Word read offsets in `0x0200..=0x027C` (`h = (offset - 0x0200) / 4`, `h in 0..32`) read one 16-bit halfword zero-extended to 32 bits:
       - `0x0230` (`h = 12`) reads `FENCE0L`, `0x0234` (`h = 13`) reads `FENCE0R`.
       - `0x0238` (`h = 14`) reads `FENCE1L`, `0x023C` (`h = 15`) reads `FENCE1R`.
       - `0x0270` (`h = 28`) reads `FENCE2L`, `0x0274` (`h = 29`) reads `FENCE2R`.
       - `0x0278` (`h = 30`) reads `FENCE3L`, `0x027C` (`h = 31`) reads `FENCE3R`.
       - Reads of the `X` slots in `0x0200..=0x027C` return the stored halfword (or 0) without stopping the machine.
   - Real reset `(R)` leaves the Fence FIFO unchanged (`(R)-> no change`).
2. **Opera Hardware Addresses** (1993-10-20), section 2.1 "DMA register stack" (p. 17) and **Opera Hardware Specification** (1993-08-18), sections 3.18.1–3.18.2 (pp. 93–95):
   - MADAM address range `0x0400..=0x05FC` is the 128-word OMA register stack:
     - "These are all read/write. Currently the hardware only has 22 bits of storage per word. The bits are accessed on data bus bits 23 through 2. The other bits are ignored for writes and return 0 for reads. The words are arranged in groups of 4, and unless otherwise stated; xx=0->Address, 1->Length, 2->NextAddress, 3->NextLength."
     - For standard looping DMA channels (`0x0400..=0x056C`: `RAMtoDSPP0..12` at `0x0400..=0x04CC`, `RAMtoUncle` at `0x04D0`, `RAMtoEXTERNAL` at `0x04E0`, `RAMtoDSPP N stack` at `0x04F0`, `DSPPtoRAM0..3` at `0x0500..=0x053C`, `DMAto/fromEXP0` at `0x0540`, `UncletoRAM` at `0x0550`, `EXTERNALtoRAM` at `0x0560`), section 3.18.2 (p. 95) states:
       "When a CURRENT ADDRESS is written by the CPU, the NEXT STARTING ADDRESS is set to 0 by the DMA hardware in the next tick. When the REMAINING LENGTH is written by the CPU, the NEXT STARTING LENGTH is set to 0 by the DMA hardware in the next tick... The non-standard DMA channels do not force this write of 0."

## What you must write

1. Create `crates/core/src/madam/fence_fifo.rs` and export `pub mod fence_fifo;` from `crates/core/src/madam/mod.rs`:
   - `pub struct FenceFifo` holding the 32 halfwords (`[u16; 32]`).
   - `pub fn read(&self, offset: u32) -> Option<u32>` for word-aligned offsets in `0x0200..=0x027C` (returning `None` outside `0x0200..=0x027C`).
   - `pub fn write(&mut self, offset: u32, value: u32) -> bool` for word-aligned offsets in `0x0200..=0x027C` (returning `false` outside `0x0200..=0x027C`).
   - `pub fn fence_words(&self) -> [u32; 4]` and `pub fn fence_bits(&self) -> u128` packing the four 32-bit fence words (`FENCE0..=FENCE3`) into 128 bits (`FENCE0` in low 32 bits .. `FENCE3` in high 32 bits, documenting the chosen word/halfword bit ordering where `OCSPLAD.DOC` is absent).
2. Wire `FenceFifo` and the remaining OMA stack registers (`0x0400..=0x056C` and `0x05C0..=0x05FC`, preserving existing `0x0570..=0x057C` `player_bus`, `0x0580..=0x059C` `video_stack`, and `0x05A0..=0x05BC` `cel_dma`) into `Madam` in `crates/core/src/machine.rs`:
   - `Madam::read` and `Madam::write` route `0x0200..=0x027C` to `self.fence_fifo`.
   - `Madam::read` and `Madam::write` route `0x0400..=0x056C` and `0x05C0..=0x05FC` to a masked (`value & 0x00ff_fffc`) OMA stack array, clearing `NextAddress` (`offset + 8`) when `CurrentAddress` (`offset & 0xc == 0`) is written and clearing `NextLength` (`offset + 8`) when `RemainingLength` (`offset & 0xc == 4`) is written on standard channels `0x0400..=0x056C` (§3.18.2, p. 95), while non-standard `0x05C0..=0x05FC` do not auto-clear `Next*`.
   - On `Madam::reset()`, `self.fence_fifo` is preserved (`(R)-> no change`).
3. Add standalone unit test `crates/core/src/madam/fence_fifo.rs::tests::fence_fifo_writes_32bit_pairs_reads_16bit_halves_and_survives_reset` and a machine routing test in `crates/core/src/machine.rs`.
4. Add the `madam.fence_fifo` ledger row in `spec/ledger.toml`, document it in `docs/modules/madam.md`, regenerate ledger docs with `cargo run -q -p ledger-gen`, and verify `./check.sh --quick` passes.

## Constraints

- Corpus only (`corpus/hardware/opera_hardware_addresses_1993-10-20.pdf`, `corpus/hardware/opera_specification_1993-08-18.pdf`, and their text extractions in `corpus/text/`). Never consult any other emulator's implementation.
- Document every corpus gap in `spec/ledger.toml` `notes` (absence of `OCSPLAD.DOC` for exact 128-bit fence-to-page bit ordering, `X` slot read/write behavior in the shared CEL/Fence FIFO, and immediate vs next-tick backup zeroing on CPU standard OMA stack writes).
- Comment routines with `//! Authority: ...` and keep `// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0`.
