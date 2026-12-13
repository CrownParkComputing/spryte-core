<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# Brief 045 — MADAM contiguous RAM set decoding (`MCTL` / `MSYSBits`)

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routine:** `madam.ram_sets`

## What the hardware does (from the corpus)

- **Opera Hardware Specification** (1993-08-18), section 2.3 "RAM Organization" (p.18):
  "The basic Opera memory array is 32 bits wide and 3 megabytes in size... There are strobes for 2 sets of VRAM and 2 sets of DRAM. They are arranged in one contiguous address range."
- **Opera Hardware Specification** (1993-08-18), section 2.4 "Access Protection Modes" (p.25) and section 6.1.2 step 8 (p.113):
  "The software (ROM code, at release from reset) will detect the physical size of the RAM and set the VRAMSIZE and DRAM size bits in the hardware."
- **Opera Hardware Addresses** (1993-10-20), section 2.1 "MADAM" (pp.8–10):
  - **BLUE** `MSYSBits` (`x'0004'`):
    - `bits 2..0 VRAMSIZE`: VRAM sets are 1 MiB in size (`0 = illegal`, `1 = set 1 is empty`, `2 = set 1 is full`, `3..7 = NU`).
    - `bits 6..3 DRAMSETZ`: DRAM sets are 1, 4, or 16 MiB; two equal DRAM sets (`b6,b5`: `0 = 1 MiB`, `1 = 4 MiB`, `2 = 16 MiB`, `3 = NU`; `b4`: sets 0 and 1 occupied; `b3`: only set 0 occupied; `b4,b3 = 1` reserved).
  - **RED** `MCTL` (`x'0008'`, revisions `0x0101_0000`, `0x0101_0001`):
    - `bits 2..0 VRAMSIZE`: `0 = illegal`, `1 = set 1 is empty`, `2 = Set 1 is full`, `3..7 = NU`.
    - `bits 6..3 DRAMSIZE`: `b6,b5` set 2 (`00 = empty`, `01 = 1 MiB`, `10 = 4 MiB`, `11 = X`), `b4,b3` set 3 (`00 = empty`, `01 = 1 MiB`, `10 = 4 MiB`, `11 = 16 MiB`).
  - **GREEN / PREEN** `MSYSBits` (`x'0004'`, revisions `>= 0x0102_0000`):
    - `bits 2..0 VRAMSIZE`: `0 = illegal`, `1 = set 1 is empty`, `2 = set 1 is full`, `3..7 = NU`.
    - `bits 6..3 DRAMSIZE`: `b6,b5` set 2 (`00 = empty`, `01 = 1 MiB`, `10 = 4 MiB`, `11 = X`), `b4,b3` set 3 (`00 = empty`, `01 = 1 MiB`, `10 = 4 MiB`, `11 = 16 MiB`).
- **SDK `corpus/sdk/hardware_addrs.h`**: `DRAM_ADDR = 0x00000000`, `VRAM_ADDR = 0x00200000`.
- **Panasonic FZ-1 Technical Guide (US)**, section 3-1-1 (p.3-1): FZ-1 has 2 MiB DRAM and 1 MiB VRAM (3 MiB total).

## What you must write

Create `crates/core/src/madam/ram_sets.rs` and export `pub mod ram_sets;` from `crates/core/src/madam/mod.rs`.

Define:
- `pub enum Set { Dram2, Dram3, Vram0, Vram1 }`
- `pub struct Config { pub dram_set2: u32, pub dram_set3: u32, pub vram_set0: u32, pub vram_set1: u32 }`
  with `pub fn from_registers(revision: u32, msys_bits: u32, mctl: u32) -> Option<Self>`
  returning `None` for unconfigured/illegal `VRAMSIZE` (or reserved `DRAMSIZE`/`DRAMSETZ` codes) and `Some(Config)` for valid RED/BLUE/GREEN/PREEN configurations.
- `pub struct Physical { pub dram_set2: u32, pub dram_set3: u32, pub vram_set0: u32, pub vram_set1: u32 }`
  with `pub fn from_totals(dram_bytes: u32, vram_bytes: u32) -> Self` (splitting up to 1 MiB into Set 2 and the remainder into Set 3 when `dram_bytes <= 2 MiB`, or splitting larger power-of-two totals, and up to 1 MiB into VRAM Set 0 and the remainder into VRAM Set 1).
- `pub enum Resolution { Mapped { set: Set, physical_offset: u32 }, Unpopulated, Unconfigured, Outside }`
- `pub fn resolve(config: Option<Config>, physical: Physical, ram_address: u32) -> Resolution`
  laying out `[Dram2, Dram3, Vram0, Vram1]` contiguously from `0x0000_0000`:
  - `None` config -> `Resolution::Unconfigured`
  - Inside a configured window whose physical set size is 0 -> `Resolution::Unpopulated`
  - Inside a configured window whose physical set size is > 0 -> `Resolution::Mapped { set, physical_offset: rel % physical_size }` (aliasing when the configured window exceeds the fitted chip capacity, e.g. 4 MiB configured over a 1 MiB chip)
  - At or above the total configured size -> `Resolution::Outside`

## Constraints

- Implement only what the corpus states. Where it is silent (e.g. exact chip aliasing when a configured set exceeds fitted memory, or whether `Outside` triggers a CPU abort during early POST vs returning zero), document the choice in comments and ledger notes.
- Do not consult any other 3DO emulator's source, in this repository or anywhere else.
- Write standalone unit test `crates/core/src/madam/ram_sets.rs::tests::decodes_contiguous_sets_and_detects_unpopulated_or_aliased_probes` asserting what the cited passages state (RED/GREEN/BLUE decode, contiguous layout, 2M DRAM + 1M VRAM detection where `0x22` hits unpopulated `Vram1` and `0x29` maps `Dram2`+`Dram3`+`Vram0`, aliasing under oversized `0x52`, and `Unconfigured`/`Outside`).
- Comment routines with `//! Authority: <document>, <section>.`
- Keep SPDX headers `MIT`.

## Deliver

- `crates/core/src/madam/ram_sets.rs`
- `crates/core/src/madam/mod.rs`
- `madam.ram_sets` row in `spec/ledger.toml`
- Section in `docs/modules/madam.md`
- Regenerate ledger docs with `cargo run -q -p ledger-gen` and ensure `./check.sh --quick` passes.
