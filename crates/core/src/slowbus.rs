// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0
//! Authority: Opera Hardware Addresses (1993-10-20), section 2.2 "SlowBus"
//! (pp.19-21: four quarter-megabyte ranges, SLOW0 Brooktree, SLOW1 NVRAM,
//! SLOW2 additional expansion, SLOW3 unique ID device, only the eight low
//! data bits usable); Panasonic FZ-1 Technical Guide (US), section 3-1-4
//! "Slow Bus (ROM and SAAM Bus)" (pp.3-3/3-4: 32 K bytes battery-backup
//! SRAM at 03140000, only the lower byte of the word meaningful, upper bits
//! read as zero; the OSA decodes PDCS0- into BT855W-/BT855R- strobes for the
//! digital colour encoder); Brief 015 (host wiring policy).
//!
//! Board devices behind the slow-bus window. The corpus names each range,
//! its byte width and (for SLOW2) its sub-ranges and device names, but no
//! register semantics for any of them: the colour encoder's register set,
//! the configuration group, the diagnostic UART, the TOD clock, the front
//! panel, the remote control and the unique ID device all remain undescribed
//! here. Each window is therefore a factual eight-bit store: a write leaves
//! the value where the program put it, a read returns it, and no behaviour
//! is asserted. A data sheet for each device, or a hardware trace of the
//! window, would settle the real semantics; until then this records the gap
//! rather than inventing it.
//!
//! The NVRAM is battery-backed (Technical Guide, section 3-1-4): its contents
//! are host-retained across every reset, like the battery keeps the real
//! part alive through power-off. The other windows have no documented reset
//! behaviour and are left alone by every reset event.

use crate::memory::Device;

/// One quarter-megabyte slow-bus range holds 64 Ki of eight-bit data
/// (Addresses, section 2.2: sixteen selector bits above A1:A0).
const RANGE_WORDS: usize = 0x1_0000;
/// The Technical Guide's 32 K bytes of battery-backup SRAM.
const NVRAM_WORDS: usize = 0x8000;

/// The four slow-bus device windows plus the NVRAM.
#[derive(Default)]
pub struct SlowBus {
    /// SLOW0, the Brooktree colour encoder.
    brooktree: Vec<u8>,
    /// SLOW2, additional expansion: configuration group, diagnostic UART,
    /// TOD clock, front panel, remote control.
    expansion: Vec<u8>,
    /// SLOW3, the unique ID device.
    unique_id: Vec<u8>,
    /// SLOW1, the battery-backup NVRAM.
    nvram: Vec<u8>,
    /// Host instrumentation: how often the battery-backed store is touched.
    /// Nothing emulated reads these.
    pub nvram_reads: u64,
    pub nvram_writes: u64,
    /// Writes that found a byte to land in, and every value bit ever
    /// written, so "wrote zeros" and "wrote out of range" are distinct.
    pub nvram_landed: u64,
    pub nvram_value_bits: u32,
    pub nvram_max_offset: u32,
}

impl SlowBus {
    pub fn new() -> Self {
        //! Authority: Addresses, section 2.2; Technical Guide, section 3-1-4.
        // Zeroed host storage, not a claimed power-on pattern: the corpus
        // gives no power-on contents for any slow-bus device. The ROM writes
        // its own patterns before it ever relies on one.
        Self {
            brooktree: vec![0; RANGE_WORDS],
            expansion: vec![0; RANGE_WORDS],
            unique_id: vec![0; RANGE_WORDS],
            nvram: vec![0; NVRAM_WORDS],
            nvram_reads: 0,
            nvram_writes: 0,
            nvram_landed: 0,
            nvram_value_bits: 0,
            nvram_max_offset: 0,
        }
    }

    fn slot(&self, device: Device, offset: u32) -> Option<&[u8]> {
        //! Authority: Addresses, section 2.2; memory::MemoryMap resolution.
        // NVRAM offsets arrive from NVRAM_ADDR; SlowBus offsets from
        // SLOWBUS_ADDR, so the selection is in the offset's top bits.
        let offset = offset & !3;
        match device {
            Device::Nvram => Some(&self.nvram),
            Device::SlowBus => match (offset >> 18) & 3 {
                0 => Some(&self.brooktree),
                2 => Some(&self.expansion),
                3 => Some(&self.unique_id),
                // SLOW1 decodes to the NVRAM device in the memory map; an
                // offset arriving here is not one of the three windows the
                // map routes to this backend. No responder: read zero.
                _ => None,
            },
            _ => None,
        }
    }

    fn index(offset: u32) -> usize {
        //! Authority: Addresses, section 2.2, p.21 (sixteen selector bits).
        ((offset & !3) as usize >> 2) & (RANGE_WORDS - 1)
    }

    /// How many times the battery-backed store has been read and written.
    pub fn nvram_traffic(&self) -> (u64, u64, u64, u32, u32) {
        (
            self.nvram_reads,
            self.nvram_writes,
            self.nvram_landed,
            self.nvram_value_bits,
            self.nvram_max_offset,
        )
    }

    /// Count a read of the battery-backed store. The read itself takes
    /// `&self`, so the host records the access at the call site.
    pub fn note_nvram_read(&mut self) {
        self.nvram_reads += 1;
    }

    pub fn read(&self, device: Device, offset: u32) -> u32 {
        //! Authority: Addresses, section 2.2; Technical Guide, section 3-1-4.
        // Upper bits read as zero (Technical Guide) and the memory bus
        // already masks the low eight data bits (Addresses, p.21).
        u32::from(
            self.slot(device, offset)
                .and_then(|bytes| bytes.get(Self::index(offset)).copied())
                .unwrap_or(0),
        )
    }

    fn slot_mut(&mut self, device: Device, offset: u32) -> Option<&mut [u8]> {
        //! Authority: Addresses, section 2.2; memory::MemoryMap resolution.
        let offset = offset & !3;
        match device {
            Device::Nvram => Some(&mut self.nvram),
            Device::SlowBus => match (offset >> 18) & 3 {
                0 => Some(&mut self.brooktree),
                2 => Some(&mut self.expansion),
                3 => Some(&mut self.unique_id),
                _ => None,
            },
            _ => None,
        }
    }

    pub fn write(&mut self, device: Device, offset: u32, value: u32) {
        //! Authority: Addresses, section 2.2; Technical Guide, section 3-1-4.
        // Writes to the upper 24 bits have no meaning (Technical Guide); the
        // memory bus masks the value to eight bits before it arrives.
        if device == Device::Nvram {
            self.nvram_writes += 1;
            self.nvram_value_bits |= value;
            self.nvram_max_offset = self.nvram_max_offset.max(offset);
        }
        let landed = self
            .slot_mut(device, offset)
            .and_then(|bytes| bytes.get_mut(Self::index(offset)))
            .map(|slot| *slot = (value & 0xFF) as u8)
            .is_some();
        if device == Device::Nvram && landed && (value & 0xFF) != 0 {
            self.nvram_landed += 1;
        }
    }

    /// Battery-backed 32 KiB NVRAM image.
    pub fn nvram(&self) -> &[u8] {
        //! Authority: Panasonic FZ-1 Technical Guide (US), section 3-1-4.
        &self.nvram
    }

    /// Restore battery-backed NVRAM from a host-persisted byte image.
    /// Copies up to the fitted 32 KiB capacity and zero-fills any remaining bytes.
    pub fn restore_nvram(&mut self, image: &[u8]) {
        //! Authority: Panasonic FZ-1 Technical Guide (US), section 3-1-4.
        if self.nvram.len() != NVRAM_WORDS {
            self.nvram.resize(NVRAM_WORDS, 0);
        }
        let len = self.nvram.len().min(image.len());
        self.nvram[..len].copy_from_slice(&image[..len]);
        self.nvram[len..].fill(0);
    }
}

#[cfg(test)]
mod tests {
    //! Authority: Opera Hardware Addresses (1993-10-20), section 2.2;
    //! Panasonic FZ-1 Technical Guide (US), section 3-1-4.
    //! Only the named windows and widths; no register semantics asserted.
    use super::*;

    #[test]
    fn named_windows_latch_eight_bits_independently() {
        //! Authority: Addresses, section 2.2 (SLOW0/SLOW2/SLOW3, 8-bit data).
        let mut bus = SlowBus::new();
        bus.write(Device::SlowBus, 0x0000_0008, 0x1ff);
        bus.write(Device::SlowBus, 0x0008_0040, 0x55);
        bus.write(Device::SlowBus, 0x000C_0000, 0xAA);
        assert_eq!(bus.read(Device::SlowBus, 0x0000_0008), 0xFF);
        assert_eq!(bus.read(Device::SlowBus, 0x0008_0040), 0x55);
        assert_eq!(bus.read(Device::SlowBus, 0x000C_0000), 0xAA);
        // Unwritten locations read the host zero, not a neighbour.
        assert_eq!(bus.read(Device::SlowBus, 0x0000_000C), 0);
        assert_eq!(bus.read(Device::SlowBus, 0x0004_0000), 0);
        // SLOW1 offsets are not routed to these three windows.
        assert_eq!(bus.read(Device::SlowBus, 0x0004_0008), 0);
        bus.write(Device::SlowBus, 0x0004_0008, 0x77);
        assert_eq!(bus.read(Device::SlowBus, 0x0004_0008), 0);
    }

    #[test]
    fn nvram_stores_bytes_across_the_documented_capacity() {
        //! Authority: Technical Guide, section 3-1-4 (32 K bytes, low byte
        //! meaningful, upper bits read zero); Addresses, section 2.2 (SLOW1);
        //! Opera Specification, section 2.8.2 (32 Kbytes via byte-per-word).
        let mut bus = SlowBus::new();
        bus.write(Device::Nvram, 0x0, 0x12);
        bus.write(Device::Nvram, 0x1_FFFC, 0x34);
        bus.write(Device::Nvram, 0x2_0000, 0x56); // One past 32 K bytes (word 0x8000).
        assert_eq!(bus.read(Device::Nvram, 0x0), 0x12);
        assert_eq!(bus.read(Device::Nvram, 0x1_FFFC), 0x34);
        // The fitted SRAM ends at 32 K bytes; a write beyond it leaves the
        // store alone rather than claiming an undocumented responder.
        assert_eq!(bus.read(Device::Nvram, 0x2_0000), 0);
    }

    #[test]
    fn word_selection_uses_the_byte_above_a1a0_not_the_low_bits() {
        //! Authority: Addresses, sections 1.0 (p.4) and 2.2 (p.21): selectors
        //! see A17->A2; A1:A0 never reach the decoders.
        let mut bus = SlowBus::new();
        bus.write(Device::SlowBus, 0x0000_1000 | 2, 0x9C);
        assert_eq!(bus.read(Device::SlowBus, 0x0000_1000), 0x9C);
        assert_eq!(bus.read(Device::SlowBus, 0x0000_1002), 0x9C);
    }

    #[test]
    fn nvram_slice_and_restore_preserve_bytes_within_capacity() {
        //! Authority: Panasonic FZ-1 Technical Guide (US), section 3-1-4.
        let mut bus = SlowBus::new();
        assert_eq!(bus.nvram().len(), NVRAM_WORDS);
        bus.write(Device::Nvram, 0x0, 0xAB);
        bus.write(Device::Nvram, 0x1_FFFC, 0xCD);
        assert_eq!(bus.nvram()[0], 0xAB);
        assert_eq!(bus.nvram()[NVRAM_WORDS - 1], 0xCD);

        let snapshot = bus.nvram().to_vec();
        let mut restored = SlowBus::new();
        restored.restore_nvram(&snapshot);
        assert_eq!(restored.nvram(), snapshot.as_slice());
        assert_eq!(restored.read(Device::Nvram, 0x0), 0xAB);
        assert_eq!(restored.read(Device::Nvram, 0x1_FFFC), 0xCD);

        // Short image zero-fills trailing bytes; oversized image truncates cleanly.
        restored.restore_nvram(&[0x11, 0x22]);
        assert_eq!(restored.nvram()[0], 0x11);
        assert_eq!(restored.nvram()[1], 0x22);
        assert_eq!(restored.nvram()[NVRAM_WORDS - 1], 0);

        let oversized = vec![0x5A; NVRAM_WORDS + 16];
        restored.restore_nvram(&oversized);
        assert_eq!(restored.nvram().len(), NVRAM_WORDS);
        assert!(restored.nvram().iter().all(|&b| b == 0x5A));
    }
}
