<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# Brief 048 — `dsp.step`: DSPP code/data memory, instruction stepping (including MOVE), and CLIO window routing

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routine:** `dsp.step`

## What the hardware does (from the corpus)

1. **WO 94/16383, *Digital Signal Processor Architecture*** (`corpus/patents/wo09416383a1_-_digital_signal_processor_architecture.pdf`, text extraction `corpus/text/wo09416383a1_-_digital_signal_processor_architecture.txt`):
   - **RAM/IO 1k-word address space** (pp. 15–17):
     - `000h..=0FFh`: External registers in (`ETI`), read-only to the DSPP, written by the host CPU. Locations `000h..=07Fh` mirror `080h..=0FFh`, except `070h..=07Eh` which reads input FIFOs `0F0h..=0FEh` without consuming. Besides the special locations (`0EAh` noise, `0ECh` semaphore status, `0EDh` semaphore data, `0EFh` clock counter, `0F0h..=0FEh` input FIFOs), general ETI locations (`000h..=06Fh` / `080h..=0EFh`, such as `EI0` at `000h`/`080h` and `EI1` at `001h`/`081h`) hold 16-bit words written by the CPU via CLIO's EI windows (`0x3000..=0x30FC` and `0x3400..=0x35FC`).
     - `100h..=2FFh`: Internal registers (`TI` / `IRAM`), 512 16-bit read/write words accessed by the DSPP.
     - `300h..=3FFh`: External registers out (`EO`), write-only to the DSPP (`0x300..=0x30F` Quick-Out latches, `0x3EB` `AUDLOCK`, `0x3EC` `SEMAPHORE_ACK`, `0x3ED` `SEMAPHORE_WRITE`, `0x3EF` `CLOCK_RELOAD`, `0x3FE` `Left` output, `0x3FF` `Right` output), readable by the CPU through CLIO's EO windows (`0x3800..=0x39FC` and `0x3C00..=0x3FFC`).
   - **Instruction fetch and execution** (Figs. 2–3, 7–10, pp. 6–15, 27–48; Appendix I pp. 49–55; Appendix II pp. 56–64; Appendix III pp. 65–72):
     - Code memory (`NStruct` / N RAM) is addressed by a 10-bit `PC` (`000h..=3FFh`, with 512 physical 16-bit words at `000h..=1FFh`).
     - Each instruction step fetches the next instruction word via `Branches::fetch(&mut self.fetch, &self.n_ram)`:
       - If `Instruction::Arithmetic(arith)` (`bit 15 == 0`): when not in a branch `delay_slot`, execute via `Computation::execute(arith, &mut self.fetch, &self.n_ram, self.register_map, memory)`.
       - If `Instruction::Control(control)` (`bit 15 == 1`):
         - Modes `1..=3`: conditional branch via `self.branches.conditional(control, self.computation.status)`.
         - Mode `0` (`SPECIAL_OP = (u8::from(control.flag_select) << 2) | control.flag_mask` in bits 12:10, Appendix I p. 51):
           - `0b000` (`Super_Special`, `SUPER_SPECIAL_OP = (control.address & 7) as u8`):
             - `0b000`: `Nop`
             - `0b001`: `Branch_Accume` (`self.branches.accumulator(self.computation.accumulator)`)
             - `0b010`: `Rbase` (`self.register_map.base = (control.address & 0x3f) as u8`)
             - `0b011`: `Rmap` (`self.register_map.map = (control.address & 0x7) as u8`)
             - `0b100`: `Rts` (`self.branches.rts()`)
             - `0b101`: `Operand_Mask`
             - `0b111`: `Dspp_Sleep` (if `!delay_slot`, `self.asleep = true`)
           - `0b001`: `Jump` (`self.branches.jump(control.address)`)
           - `0b010`: `Jsr` (`self.branches.jsr(&self.fetch, control.address)`)
           - `0b011`: `Branch_From` (`self.branches.branch_from(control.address)`)
           - `0b100`: `MoveReg` (if `!delay_slot`: fetch one operand word `self.fetch.word(&self.n_ram)`, decode via `OperandGroup::decode`, load the first operand via `operand.load(self.register_map, memory)`, resolve destination via `Operand::Register { number: (control.address & 0xf) as u8, indirect: control.address & 0x10 != 0, write_back: false }.destination(self.register_map, memory)?`, and write `loaded.value` to `memory`).
           - `0b110 | 0b111`: `Move` (if `!delay_slot`: fetch one operand word `self.fetch.word(&self.n_ram)`, decode via `OperandGroup::decode`, load the first operand via `operand.load(self.register_map, memory)`, resolve destination via `Operand::Address { address: control.address, indirect: special_op == 0b111, write_back: false }.destination(self.register_map, memory)?`, and write `loaded.value` to `memory`).

2. **Opera Hardware Addresses (1993-10-20), section 2.4 "CLIO — DSPP" (pp. 32–34)**:
   - `0x17E4` (`DSPPRST0`) / `0x17E8` (`DSPPRST1`): 1-tick / 2-tick reset resets the DSPP's execution state (`PC = 0`, branch state cleared, `asleep = false`) in addition to the clock reload logic in `Dsp::tick_reset`.
   - `0x17F4` (`DSPPPC`): reads `PC` (`bits 15:0`).
   - `0x17F8` (`DSPPNR`): reads `NR` (`bits 15:0`).
   - `0x17FC` (`DSPPGW`): bit 0 `DSPPGW` ("when set DSPP will run forever").
   - `0x1800..=0x1BFC` (`DSPP N stack (32 bit writes)`, only `1800-1BFF` have mem): writes two 16-bit code words to `N[((offset - 0x1800) / 2) as usize]` and `+ 1` in CPU byte-address order (`big_endian == true`: first word is `(value >> 16) as u16`, second is `value as u16`; `big_endian == false`: first word is `value as u16`, second is `(value >> 16) as u16`).
   - `0x2000..=0x27FC` (`DSPP N stack (16 bit writes)`, only `2000-27FF` have mem): writes `value as u16` to `N[((offset - 0x2000) / 4) as usize]`.
   - `0x3000..=0x30FC` (`DSPP EI stack (32 bit writes)`): writes two 16-bit words to `ETI[0x80 + ((offset - 0x3000) / 2) as u16]` and `+ 1` in CPU byte-address order (`big_endian == true`: `(value >> 16) as u16` then `value as u16`; `big_endian == false`: `value as u16` then `(value >> 16) as u16`, preserving the existing little-endian unit test at `machine.rs:3363` while matching big-endian packed writes).
   - `0x3400..=0x35FC` (`DSPP EI stack (16 bit writes)`): writes `value as u16` to `ETI[0x80 + ((offset - 0x3400) / 4) as u16]`.
   - `0x3800..=0x39FC` (`DSPP EO stack (32 bit reads)`, `3800-381F` are Quick-Out latches `EO[0x300..=0x30F]`): reads two 16-bit EO words at `0x300 + ((offset - 0x3800) / 2) as u16` and `+ 1`, packed in CPU byte-address order (`big_endian == true`: `(u32::from(first) << 16) | u32::from(second)`; `big_endian == false`: `(u32::from(second) << 16) | u32::from(first)`).
   - `0x3C00..=0x3FFC` (`DSPP EO stack (16 bit reads)`, `3C00-3C3F` are Quick-Out latches `EO[0x300..=0x30F]`, `3FBC` is `CPU_CLOCK_RELOAD`): returns `u32::from(self.dsp.read_eo(0x300 + ((offset - 0x3c00) / 4) as u16))` (keeping `0x3FBC` as `reload_readback`).

## What you must write

1. Add `N RAM` (`[u16; 1024]`, with physical writes to `0..512`), `ETI` general register storage (`[u16; 128]` for `0x80..=0xFF`), `IRAM` (`[u16; 512]` for `0x100..=0x2FF`), `EO` latches (`[u16; 256]` for `0x300..=0x3FF`), and execution state (`Fetch`, `Branches`, `Computation`, `RegisterMap`, `asleep: bool`) to `Dsp` in `crates/core/src/dsp.rs` (or a new submodule `crates/core/src/dsp/step.rs` re-exported by `crates/core/src/dsp.rs`):
   - Implement `DataMemory` for `Dsp` so `read(addr)` routes `0x000..=0x0FF` through `Dsp::read` (including general `ETI` locations), `0x100..=0x2FF` to `IRAM[addr - 0x100]`, and `0x300..=0x3FF` to `DEFAULT_READ` (since EO is write-only to the DSPP per p. 17), while `write(addr, word)` routes `0x100..=0x2FF` to `IRAM[addr - 0x100]` and `0x300..=0x3FF` to `EO[addr - 0x300]` plus `SEMAPHORE_WRITE`/`SEMAPHORE_ACK`/`CLOCK_RELOAD`.
   - Implement `Dsp::write_code(&mut self, addr: u16, word: u16)`, `Dsp::read_eo(&self, addr: u16) -> u16`, `Dsp::pc(&self) -> u16`, `Dsp::nrc(&self) -> u16`, and `Dsp::step(&mut self) -> Result<(), &'static str>` (executing one DSPP instruction: arithmetic, conditional branch, or mode-0 special control `Nop`, `Branch_Accume`, `Rbase`, `Rmap`, `Rts`, `Operand_Mask`, `Dspp_Sleep`, `Jump`, `Jsr`, `Branch_From`, `MoveReg`, `Move`).
   - On `Dsp::tick_reset(&mut self, two_ticks: bool)` and `Dsp::reset(&mut self)`, reset `fetch` (`PC = 0`), `branches`, and `asleep = false`.
2. In `crates/core/src/machine.rs`:
   - Route `CLIO` reads of `DSPP_PC` (`0x17F4`), `DSPP_NR` (`0x17F8`), `0x3800..=0x39FC` (packed 32-bit EO reads), and `0x3C00..=0x3FFC` (16-bit EO reads, keeping `0x3FBC` as `CPU_CLOCK_RELOAD`).
   - Route `CLIO` writes of `0x1800..=0x1BFC` (packed 32-bit N-RAM writes), `0x2000..=0x27FC` (16-bit N-RAM writes), `0x3000..=0x30FC` (packed 32-bit EI writes respecting `self.big_endian`), and `0x3400..=0x35FC` (16-bit EI writes).
   - When `self.clio.read(memory::CLIO_ADDR + clio::offsets::DSPP_GW) & 1 != 0`, step the DSPP in `Board::advance` (or after DSPP register/EI/reset writes, e.g., restarting from `PC = 0` on audio frame/tick reset or stepping one instruction per board cycle while `GW` bit 0 is set and not asleep, and when `AUDOUT` bit 31 is enabled, periodically issuing the audio-frame tick reset so a DSPP program looping at idle re-runs on the next sample).
3. Add unit test `crates/core/src/dsp.rs::tests::step_executes_move_iram_eo_and_branches` (or `crates/core/src/dsp/step.rs::tests::step_executes_move_iram_eo_and_branches`) and verify that `cargo test --offline` and `crates/harness/examples/selftest.rs` pass (including `.Laudio`!).
4. Add the `dsp.step` ledger row in `spec/ledger.toml`, document it in `docs/modules/dsp.md`, regenerate ledger docs with `cargo run -q -p ledger-gen`, and verify `./check.sh --quick` passes.

## Constraints

- Corpus only (`corpus/patents/wo09416383a1_-_digital_signal_processor_architecture.pdf`, `corpus/hardware/opera_hardware_addresses_1993-10-20.pdf`, and their text extractions in `corpus/text/`). Never consult any other emulator's implementation.
- Never write under `/tmp`; set `TMPDIR="$PWD/target/tmp"` (create it first).
- Comment routines with `//! Authority: ...` and keep `// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0`.
