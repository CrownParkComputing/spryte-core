<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# Brief 050 — `clio.xbus`: CLIO Expansion Bus controller (`0x0400..=0x05FF`), Slack-clocked timers, and `DMAto/fromEXP0` (`Madam + 0x0540`)

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routine:** `clio.xbus`

## What the hardware does (from the corpus)

1. **Opera Hardware Addresses** (1993-10-20), section 2.4 "CLIO — Expansion Bus" (pp. 30–32):
   - `0x0400` (`SetExpCtl`) and `0x0404` (`ClrExpCtl`):
     - Bit 6 `ARMCTLRQ` (`R`): set when `WRSEL` is issued; cleared when bus control is given to ARM (`ARMCTL`).
     - Bit 7 `ARMCTL` (`R/clr`): set when ARM has bus control; cleared when bit 7 (`0x80`) is written to `ClrExpCtl` (`0x0404`).
     - Bit 9 `DMAWR` (`R/W`): `1` = DMA -> Exp Bus, `0` = Exp Bus -> DMA.
     - Bit 10 `DMAACT` (`R`): high if `DMAON` or a DMA cycle is running.
     - Bit 11 `DMAON` (`R/W`): DMA turned on.
     - Bit 14 `DMARST` (`R/W`): setting this bit pulses `DMARST` (resets/flushes expansion DMA; also high if `EXPRST` is high).
     - Bit 15 `EXPRST` (`R/W`): bus is reset while this bit is high (`Set on, Clr off`).
   - `0x0408` (`TYPE0->4`, `R/W`): timing type registers.
   - `0x040C` (`XFRCNT`, `R/W`): transfer count in bytes (`bits 23:0`).
   - `0x0410` (`DIPIR` on RED; `DIPIR1` on GREEN) and `0x0414` (`DIPIR2` on GREEN).
   - Expansion bus cycle windows (`0x0500..=0x05FF`, ranges of 16 words; only the low 8 bits are used for writes, and upper 24 bits are zero on reads, pp. 31–32):
     - `0x0500..=0x053F` (`SEL`):
       - Write (`W`): writes the 8-bit device `#` register (`value as u8`) and starts a `WRSEL` cycle. Sets `ARMCTLRQ` and, once the atomic cycle completes and bus control is granted to ARM, clears `ARMCTLRQ` (bit 6) and sets `ARMCTL` (bit 7 = `0x80`) in `expansion_control`.
       - Read (`R`): reads from the device `#` register ("DOES NOT DO BUS CYCLE").
     - `0x0540..=0x057F` (`POLL`, `R/W`): `RD_POLL` (read) or `WR_POLL` (write) cycle on the expansion bus.
     - `0x0580..=0x05BF` (`CMDSTAT`, `R/W`): `RD_STAT` (read) or `WR_CMD` (write) cycle on the expansion bus.
     - `0x05C0..=0x05FF` (`DATA`, `R/W`): `RD_DAT` (read) or `WR_DAT` (write) cycle on the expansion bus.

2. **Opera Hardware Specification** (1993-08-18), section 3.22 "8 Bit Expansion Bus" (pp. 103–107) and **Panasonic FZ-1 Technical Guide (US)**, sections 4-2 and 4-3 (pp. 4-3–4-8):
   - Section 3.22.3 (p. 105): after an expansion bus reset (`EXPRST`), software issues 17 `write select` (`WRSEL`) transactions to assign expansion bus addresses (`0..14`, with device 15 at `0x8F`/`0xBF` representing the motherboard expansion buffer logic, §3.22.5 p. 107). The first onboard device (the internal CD-ROM interface gate array `OSA`, Technical Guide §4-2-2 p. 4-4: "IDIN signal is connected to Vcc when this Gate Array used for internal 1st CD-ROM drive interface. At this setting, CD-ROM drive connected to CDxx Bus is assigned as device 0") receives `IDIN = true` and is assigned device `0`.
   - Section 3.22.4 (p. 107): each device's poll register has bits `D0` Status interrupt enable, `D1` Read data interrupt enable, `D2` Write data interrupt enable, `D3` Local reset, `D4` Device Status valid, `D5` Device read chunk valid, `D6` Device write chunk valid, `D7` Media Access (`dev 15`: `D4` = new device, `D7` = device overflow, both `0` when no overflow or hot-plugged device occurred).
   - Section 3.11.2 (p. 71) and Hardware Addresses p. 24: `EXINT` is bit 2 of CLIO interrupt word 0 (`SetInt0Bits` / `ClrInt0Bits`).

3. **Opera Hardware Specification** (1993-08-18), sections 2.2 (p. 15), 2.2.1 (p. 16), and 3.12 "System Timers" (p. 72):
   - System tick `M25M` is 25.000 MHz (`2` ticks per 12.5 MHz CPU cycle).
   - "There is a 'SLACK' time down counter and re-load register in the timer hardware... When the timer stack has completed its 64 tick cycle, the reload value will be transferred to the down counter and the counter will decrement to 0. At 0, the next 64 tick timer cycle will begin."
   - Therefore, when `Timing::timer_period` is `None` and `Slack > 0` (or any timer control bit is nonzero in `SET_TIMER0`/`SET_TIMER1`), `Board::advance` advances 2 system ticks per CPU cycle and calls `clio.tick_timers()` every `64 + slack` system ticks (preserving explicit `Timing::timer_period = Some(period)` when supplied by tests).

## What you must write

1. Create `crates/core/src/clio/xbus.rs` and export `pub mod xbus;` from `crates/core/src/clio.rs`:
   - Model the CLIO-to-XBUS controller bridging `Clio` registers `0x0400..=0x0414` and `0x0500..=0x05FF` to the onboard device-0 `xbus::devices::Peripheral` (backed by `Machine::drive`) and device-15 `EXPANSION_BUFFERS` (`0x8F` / `0xBF`, returning poll byte `0` with no overflow/new-device flags when selected):
     - On `SetExpCtl` (`0x0400`) write:
       - If `EXPRST` (`1 << 15`) is set, hold bus reset and reset the expansion peripheral chain (`bus_reset()`).
       - If `DMARST` (`1 << 14`) is set, pulse `DMARST` (clear `DMAON` `1 << 11` and `DMARST` `1 << 14`).
     - On `ClrExpCtl` (`0x0404`) write:
       - Clear written bits (including `ARMCTL` `1 << 7`, `DMAWR` `1 << 9`, `DMAON` `1 << 11`, `EXPRST` `1 << 15`).
     - On `SEL` (`0x0500..=0x053F`):
       - Write: store `value as u8` in `selected_device`, grant ARM bus control (`expansion_control = (expansion_control & !(1 << 6)) | (1 << 7)`), and if `EXPRST` is clear, advance address assignment (if `< 17` post-reset select strobes have occurred) and broadcast `Transaction::Selection` with `value as u8`.
       - Read: return `u32::from(selected_device)` without performing a bus cycle.
     - On `POLL` (`0x0540..=0x057F`), `CMDSTAT` (`0x0580..=0x05BF`), and `DATA` (`0x05C0..=0x05FF`):
       - Route reads and writes to the selected device (`device 0` onboard CD-ROM peripheral or `device 15` expansion buffer at `selected_device & 0x0f == 0x0f`), updating `poll.set_valid(status_valid, read_chunk_valid, write_chunk_valid)` from the peripheral/drive FIFOs and driving CLIO's `EXINT` level (`clio.set_interrupt_level(0, exint_asserted)`) when any enabled poll interrupt bit (`D0..D2`) matches a valid status/chunk bit (`D4..D6`).
     - When a 7-byte command packet is completed in the device-0 peripheral's command FIFO:
       - If it is `READ_IDENTIFICATION` (`0x83`), service it via `Peripheral::identify()` (or `Drive::submit`) and update poll validity.
       - Wire `DMAto/fromEXP0` (`Madam + 0x0540` CurrentAddress, `0x0544` RemainingLength, and CLIO `XFRCNT` `0x040C`) when `DMAON` (`1 << 11` in `expansion_control`) and `DMAREQEN` (`1 << 20`) are enabled so expansion DMA transfers data bytes from the selected device to fitted RAM, updates `CurrentAddress`/`RemainingLength`/`XFRCNT`, clears `DMAON`, and raises the expansion DMA completion interrupt in CLIO (`word 0, bit 25`).
2. In `crates/core/src/machine.rs`:
   - In `Board::advance`, when `self.timing.timer_period` is `None` and `(self.chips.clio.read(memory::CLIO_ADDR + clio::offsets::SLACK) != 0 || self.chips.clio.read(memory::CLIO_ADDR + clio::offsets::SET_TIMER0) != 0 || self.chips.clio.read(memory::CLIO_ADDR + clio::offsets::SET_TIMER1) != 0)`, advance `timer_phase` by 2 (25 MHz ticks per 12.5 MHz CPU cycle) and call `self.chips.clio.tick_timers()` whenever `timer_phase >= 64 + slack` (subtracting `64 + slack`).
3. Add unit test `crates/core/src/clio/xbus.rs::tests::wrsel_grants_armctl_assigns_device0_and_polls_status` and a machine test in `crates/core/src/machine.rs`.
4. Add the `clio.xbus` ledger row in `spec/ledger.toml`, document it in `docs/modules/clio.md`, regenerate ledger docs with `cargo run -q -p ledger-gen`, and verify `TMPDIR="$PWD/target/tmp" ./check.sh --quick` passes.

## Constraints

- Corpus only (`corpus/hardware/opera_hardware_addresses_1993-10-20.pdf`, `corpus/hardware/opera_specification_1993-08-18.pdf`, `corpus/hardware/panasonic_fz-1_technical_guide_us.pdf`, `corpus/patents/wo09416382a1_-_expansion_bus.pdf`, and their text extractions in `corpus/text/`). Never consult any other emulator's implementation.
- Never write under `/tmp`; always use `TMPDIR="$PWD/target/tmp"`.
- Comment routines with `//! Authority: ...` and keep `// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0`.
