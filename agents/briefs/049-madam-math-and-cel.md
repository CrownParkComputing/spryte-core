<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# Brief 049 — `madam.cel` and `madam.math`: Corpus-backed MADAM cel engine completion and General Math Engine (`0x0600..=0x07FC`)

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routines:** `madam.cel`, `madam.math`

## What the hardware does (from the corpus)

1. **`madam.cel` — CEL control, relative pointer resolution, `PIPA`, and `LINEAR8`**
   - **Opera Hardware Addresses** (1993-10-20), section 2.1, pp. 11–14, 17 (`STATBITS`, `SPRSTRT`/`SPRSTOP`/`SPRCNTU`/`SPRPAUS`, `CCOBCTL0`, `PPMPC`, `REGCTL0..3`, `XYPOSH..DDXYL`, `PIP`, `CEL Control`/`CEL Data`).
   - **Opera Hardware Specification** (1993-08-18):
     - Section 3.6.2 (p. 46):
       > "When 'relative' has been specified in the flags for NEXTPTR, SOURCEPTR, or PIPPTR, the value that must be placed in the CCoB is the byte distance from the address in RAM that has the relative value in it to the address in RAM that is desired to be the new address MINUS FOUR. `REL = Target - PC - 4`"
       Here `PC` is the byte address in RAM of the CCB word holding that pointer (`ccb_address + 4` for `NEXTPTR`, `ccb_address + 8` for `SOURCEPTR`, `ccb_address + 12` for `PIPPTR`), and `REL` is the 24-bit signed displacement (`((payload << 8) as i32) >> 8`), so `Target = pc.wrapping_add(4).wrapping_add(rel as u32) & 0x00ff_ffff`.
     - Section 3.6.4 (p. 50): cold start (`SPRSTRT`, ignored if `SPRON` is already set), cold stop (`SPRSTOP`, preserving `SPRPRQ`), one-shot pause request (`SPRPAUS`), continue (`SPRCNTU`), and non-overlapped sequential cel completion.
     - Section 3.7.5 (p. 56):
       - Narrow-source `PIPA` (`BPP < 5`): "The 5 LSBs of the input value are first qualified by the 'bits per pixel' specification. If less than 5 bits have been specified, then the remaining bits required to address the PIP are taken from the CCoB."
       - `LINEAR8` (`332 -> 555`): "A separate bit from the CCoB is used to replicate the 8 bit /332 value to an 8 bit 555 value. This is only useful in LINEAR 8 bit mode." With `r3 = (pin >> 5) & 7`, `g3 = (pin >> 2) & 7`, `b2 = pin & 3`: when `REP8 = 0`, zero-fill low bits (`r5 = r3 << 2`, `g5 = g3 << 2`, `b5 = b2 << 3`); when `REP8 = 1`, replicate MSBs into low bits (`r5 = (r3 << 2) | (r3 >> 1)`, `g5 = (g3 << 2) | (g3 >> 1)`, `b5 = (b2 << 3) | (b2 << 1) | (b2 >> 1)`).
   - **WO 94/10644** and **WO 94/10643**, Tables 1.0–1.8 and §6.2 pp. 95–96 Eq. 5.

2. **`madam.math` — MADAM Hardware Multiplier / General Math Engine (`0x0600..=0x069C` and `0x07F0..=0x07FC`)**
   - **Opera Hardware Addresses** (1993-10-20), section 2.1, pp. 18–19:
     - `0x0600..=0x069C`: 40 words (`00..=27`) of the 64-word Mult stack (`28..=3F` at `0x06A0..=0x06FC` do not exist in the hardware):
       - `0x0600..=0x063C` (indices `00..=0F`): `Matrix 00..Matrix 33` (16 words, undisturbed by math operations).
       - `0x0640..=0x069C` (indices `10..=27`): two 12-word banks (`B0` at `0x0640..=0x064C, 0x0660..=0x066C, 0x0680..=0x068C` and `B1` at `0x0650..=0x065C, 0x0670..=0x067C, 0x0690..=0x069C`).
     - `0x07F0`: `Set control bits` (`R/W`, sets bits where `value` has `1`).
     - `0x07F4`: `Clear control bits` (`R/W`, clears bits where `value` has `1`).
       Control bits (p. 18): bits `1:0` Accumulator delay, bit `2` Early termination, bit `3` Own the MAS, bit `4` `Bank`, bit `5` `Signdiv` (GREEN), bit `6` `Allow BIGNUM conversion` (GREEN).
     - `0x07F8`: `Status bits` (`R`): bit `0` Early/Selected process on, bit `1` Real process on (`0` once synchronous host execution finishes), bit `2` `Overflow`, bit `3` `DivZero` (GREEN), bits `7:4` Current or previous process number (GREEN).
     - `0x07FC`: `Start process` (`W`): flips the `BANK` bit (bit 4 of the control word, Specification §3.16.1 p. 90) and executes the process selected by `value & 0xf` (RED process numbers on p. 18: `0`=4x4 MAC, `1`=3x3 MAC, `2`=3x3 MAC with divide and multiply, `3`=CCoB conversion, `4`=CCoB conversion with pre-divided values, `7`=Swap; GREEN process numbers on pp. 18–19: `0`=Swap, `1`=4x4 MAC, `2`=3x3 MAC, `3`=3x3 MAC with divide and multiply, `4`=4x1 MAC, `5`=1x1 MAC (4 sets), `8`=CCoB conversion, `9`=CCoB conversion with pre-divided values, `0xC`=Small Divide).
   - **Opera Hardware Specification** (1993-08-18), section 3.16 "Hardware Math Assistance" (p. 90) and **SDK `corpus/sdk/operamath.h`**.

## What you must write

1. Add `crates/core/src/madam/cel.rs` (you may inspect `$HOME/projects/agents/madam-cel` commit `cccf0da` and extend it with relative pointer resolution `resolve_pointer(pointer, word_address)` using `REL = Target - PC - 4` from Specification §3.6.2 p. 46, `PIPA` padding, and `LINEAR8` `332 -> 555` expansion from Specification §3.7.5 p. 56) and wire `crates/core/src/machine/cel.rs` to use it.
2. Create `crates/core/src/madam/math.rs` and export `pub mod cel;` and `pub mod math;` from `crates/core/src/madam/mod.rs`:
   - `pub struct MathEngine` holding the 40-word stack, control word, status word (`overflow`, `div_zero`, `last_process`), and revision (`is_green: bool`), implementing `read(&self, offset: u32) -> Option<u32>` and `write(&mut self, offset: u32, value: u32) -> bool` for `0x0600..=0x069C` and `0x07F0..=0x07FC`, plus `0x0010..=0x001C` (`Multi-CHIP`) and `0x002C` (`PRIDEC`, Hardware Addresses p. 12: "Write a 32 bit value, read back the number of the most significant '1'") in `Madam`.
   - Wire `MathEngine` into `Madam::read`, `Madam::write`, and `Madam::reset` in `crates/core/src/machine.rs`.
3. Add unit tests:
   - `crates/core/src/madam/cel.rs::cel_engine::registers_addresses_clip_and_list_follow_corpus`
   - `crates/core/src/madam/math.rs::tests::math_stack_control_and_matrix_operations_follow_corpus`
4. Add `madam.cel` and `madam.math` rows to `spec/ledger.toml`, document them in `docs/modules/madam.md`, regenerate ledger docs with `cargo run -q -p ledger-gen`, and verify `TMPDIR="$PWD/target/tmp" ./check.sh --quick` passes.
