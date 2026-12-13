// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0

//! First-silicon protection; no address translator or bus routing.
//!
//! Authority: Opera Hardware Specification (1993-08-18), sections 2.4-2.4.3;
//! Opera Hardware Addresses (1993-10-20), section 2.1, pp.9-11,14-15.
//!
//! Inputs are decoded events and RAM-relative byte offsets, supplied by the
//! caller. `memory::Bus` remains unchanged and owns its existing partial latch.
//! A caller must suppress accesses rejected here and deliver the CPU signals.

pub mod fence {
    //! Authority: Opera Hardware Specification (1993-08-18), section 2.4.3;
    //! Opera Hardware Addresses (1993-10-20), section 2.1, pp.9-10,14-15.

    const MIB: u32 = 1024 * 1024;
    pub const FENCEEN: u32 = 1 << 16;
    pub const FENCOP: u32 = 1 << 19;

    /// Already decoded RAM selection, not a CPU address-space mapping.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Ram {
        Vram,
        Dram,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Access {
        UserCpuWrite,
        PrivilegedCpuWrite,
        CpuRead,
        HardwareWrite,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Page {
        Bit(u8),
        System,
        /// Physical-size violations are separate from fence violations.
        Outside,
    }

    /// GREEN layout and polarity. BLUE's different layout is not inferred.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Fence {
        vram_bytes: u32,
        dram_bytes: u32,
        control: u32,
        // OCSPLAD.DOC is absent. Host convention: VRAM occupies bits 0..63,
        // DRAM 64..127, with increasing regional offsets. Not FIFO encoding.
        bits: u128,
    }

    impl Fence {
        /// Decode GREEN MSYSBits size fields and MCTL's FENCEEN/FENCOP.
        /// Supply existing fence bits explicitly: reset leaves them unchanged.
        /// Unsupported/illegal sizes return None, never an invented map.
        pub fn new(system_bits: u32, control: u32, bits: u128) -> Option<Self> {
            //! Authority: Opera Hardware Addresses (1993-10-20), section 2.1, pp.10,14-15.
            let vram_mib = system_bits & 7;
            if !matches!(vram_mib, 1 | 2) {
                return None;
            }
            let set2 = match (system_bits >> 5) & 3 {
                0 => 0,
                1 => 1,
                2 => 4,
                _ => return None,
            };
            let set3 = match (system_bits >> 3) & 3 {
                0 => 0,
                1 => 1,
                2 => 4,
                3 => 16,
                _ => unreachable!(),
            };
            let dram_mib = set2 + set3;
            // The obsolete 1 MiB-only map needs OCSPLAD.DOC. The first
            // silicon has at most 16 MiB physical addressing; combinations
            // with >16 MiB DRAM have no fence layout specified here.
            if (vram_mib == 1 && dram_mib == 0) || dram_mib > 16 {
                return None;
            }
            Some(Self {
                vram_bytes: vram_mib * MIB,
                dram_bytes: dram_mib * MIB,
                control,
                bits,
            })
        }

        /// Host replacement of all 128 bits; not the shared CEL FIFO protocol.
        pub fn set_bits(&mut self, bits: u128) {
            //! Authority: Opera Hardware Specification (1993-08-18), section 2.4.3.
            self.bits = bits;
        }

        pub fn write_control(&mut self, control: u32) {
            //! Authority: Opera Hardware Addresses (1993-10-20), section 2.1, p.10.
            self.control = control;
        }

        /// Locate one byte in the selected RAM's fence map.
        pub fn page(&self, ram: Ram, offset: u32) -> Page {
            //! Authority: Opera Hardware Addresses (1993-10-20), section 2.1, pp.14-15.
            let (first_bit, bytes, page_bytes, start) = match ram {
                Ram::Vram => (0, self.vram_bytes, self.vram_bytes / 64, 0),
                Ram::Dram => {
                    if self.dram_bytes == 0 {
                        return Page::Outside;
                    }
                    if self.dram_bytes == 5 * MIB {
                        if self.control & FENCOP == 0 {
                            if offset < MIB {
                                return Page::System;
                            }
                            (64, self.dram_bytes, 64 * 1024, MIB)
                        } else {
                            (64, self.dram_bytes, 128 * 1024, 0)
                        }
                    } else if self.dram_bytes == 16 * MIB {
                        // 60 or 56 visible 256 KiB pages. Contiguous regional
                        // placement from offset zero is a host convention;
                        // the missing detailed bitmap would settle ordering.
                        (64, 16 * MIB - self.vram_bytes, 256 * 1024, 0)
                    } else {
                        (64, self.dram_bytes, self.dram_bytes / 64, 0)
                    }
                }
            };
            if offset >= bytes {
                Page::Outside
            } else {
                Page::Bit(first_bit + ((offset - start) / page_bytes) as u8)
            }
        }

        /// True requires suppressing this write and generating a fence abort.
        /// Outside fitted RAM is not a fence event; check physical size too.
        pub fn blocks(&self, ram: Ram, offset: u32, access: Access) -> bool {
            //! Authority: Opera Hardware Specification (1993-08-18), section 2.4.3;
            //! Opera Hardware Addresses (1993-10-20), section 2.1, pp.10,15.
            if self.control & FENCEEN == 0 || access != Access::UserCpuWrite {
                return false;
            }
            match self.page(ram, offset) {
                Page::System => true,
                Page::Bit(bit) => self.bits & (1u128 << bit) == 0,
                Page::Outside => false,
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn green_fence_pages_system_area_and_disable() {
            // GREEN size fields: set2 at b6:5, set3 at b4:3 (p.10).
            for (dram_code, dram_mib, page_bytes) in [
                (1, 1, 16 * 1024),
                (5, 2, 32 * 1024),
                (2, 4, 64 * 1024),
                (10, 8, 128 * 1024),
            ] {
                for (vram_mib, vram_page) in [(1, 16 * 1024), (2, 32 * 1024)] {
                    let fence = Fence::new(vram_mib | (dram_code << 3), FENCEEN, 0).unwrap();
                    assert_eq!(fence.page(Ram::Vram, 0), Page::Bit(0));
                    assert_eq!(fence.page(Ram::Vram, vram_page - 1), Page::Bit(0));
                    assert_eq!(fence.page(Ram::Vram, vram_page), Page::Bit(1));
                    assert_eq!(fence.page(Ram::Vram, vram_mib * MIB - 1), Page::Bit(63));
                    assert_eq!(fence.page(Ram::Vram, vram_mib * MIB), Page::Outside);
                    for page in 0..64 {
                        let offset = page * page_bytes;
                        assert_eq!(fence.page(Ram::Dram, offset), Page::Bit(64 + page as u8));
                        assert_eq!(
                            fence.page(Ram::Dram, offset + page_bytes - 1),
                            Page::Bit(64 + page as u8)
                        );
                    }
                    assert_eq!(fence.page(Ram::Dram, dram_mib * MIB), Page::Outside);
                }
            }

            // 1+4 MiB DRAM: SYS first MiB, then 64 pages of 64 KiB.
            let mut fence = Fence::new(1 | (6 << 3), FENCEEN, u128::MAX).unwrap();
            assert_eq!(fence.page(Ram::Dram, MIB - 1), Page::System);
            assert_eq!(fence.page(Ram::Dram, MIB), Page::Bit(64));
            assert_eq!(fence.page(Ram::Dram, 5 * MIB - 1), Page::Bit(127));
            assert!(fence.blocks(Ram::Dram, 0, Access::UserCpuWrite));
            for access in [
                Access::CpuRead,
                Access::PrivilegedCpuWrite,
                Access::HardwareWrite,
            ] {
                assert!(!fence.blocks(Ram::Dram, 0, access));
            }
            fence.write_control(0);
            assert!(!fence.blocks(Ram::Dram, 0, Access::UserCpuWrite));
            fence.write_control(FENCEEN | FENCOP);
            assert_eq!(fence.page(Ram::Dram, 0), Page::Bit(64));
            assert_eq!(fence.page(Ram::Dram, 128 * 1024), Page::Bit(65));
            assert_eq!(fence.page(Ram::Dram, 5 * MIB - 1), Page::Bit(103));
            assert_eq!(fence.page(Ram::Dram, 5 * MIB), Page::Outside);
            assert!(!fence.blocks(Ram::Dram, 0, Access::UserCpuWrite));
            fence.set_bits(!(1u128 << 64));
            assert!(fence.blocks(Ram::Dram, 0, Access::UserCpuWrite));
            assert!(!fence.blocks(Ram::Dram, 128 * 1024, Access::UserCpuWrite));
            fence.set_bits(0);
            assert!(fence.blocks(Ram::Vram, 0, Access::UserCpuWrite));
            fence.write_control(0);
            assert!(!fence.blocks(Ram::Vram, 0, Access::UserCpuWrite));

            for (vram_mib, pages) in [(1, 60), (2, 56)] {
                let fence = Fence::new(vram_mib | (3 << 3), FENCEEN, 0).unwrap();
                assert_eq!(fence.page(Ram::Dram, 256 * 1024), Page::Bit(65));
                assert_eq!(
                    fence.page(Ram::Dram, pages * 256 * 1024 - 1),
                    Page::Bit(64 + pages as u8 - 1)
                );
                assert_eq!(fence.page(Ram::Dram, pages * 256 * 1024), Page::Outside);
            }
        }

        #[test]
        fn unsupported_size_settings_do_not_invent_maps() {
            for system in [0, 3, 7, 1, 1 | (3 << 5), 1 | (7 << 3)] {
                assert!(Fence::new(system, FENCEEN, 0).is_none());
            }
            let fence = Fence::new(2, FENCEEN, 0).unwrap();
            assert_eq!(fence.page(Ram::Dram, 0), Page::Outside);
        }
    }
}

pub mod abort {
    //! Authority: Opera Hardware Specification (1993-08-18), section 2.4.1;
    //! Opera Hardware Addresses (1993-10-20), section 2.1, p.11.

    /// Decoded generators, including MMU/physical-address subcases.
    /// Producers apply the conditions in section 2.4.1; this is not bus decode.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Generator {
        Fence,
        UserHardware,
        Outside26Bits,
        OutsideRamSize,
        NonexistentHardware,
        /// Video DMA during the first three bytes of a ROM access.
        VideoDuringRom,
        RomWrite,
        /// Required CREADY time expired, supplied by the timing owner.
        CreadyTimeout,
        /// Byte write specifically to MADAM or CLIO; TRACE is exempt.
        ByteWrite,
        /// SC enabled OR scheduled to start, even before it becomes active.
        SportWhileSc,
        /// Any CPU word address with A1:A0 nonzero.
        WordAtByteAddress,
        RegisOrPipWhileCel,
    }

    impl Generator {
        /// Physical AbortBits position, when the corpus specifies one.
        pub fn bit(self) -> Option<u8> {
            //! Authority: Opera Hardware Addresses (1993-10-20), section 2.1, p.11;
            //! Opera Hardware Specification (1993-08-18), section 2.4.1.
            // Associate ROMF with ROM/video conflict and CLIOT with CREADY
            // timeout. The documents use different names; a fault trace or
            // explicit cross-reference would settle these associations.
            Some(match self {
                Self::VideoDuringRom => 0,
                Self::RomWrite => 1,
                Self::CreadyTimeout => 2,
                Self::UserHardware => 3,
                Self::Fence => 5,
                Self::Outside26Bits => 7,
                Self::SportWhileSc => 8,
                Self::ByteWrite => 9,
                Self::NonexistentHardware => 10,
                Self::RegisOrPipWhileCel => 11,
                Self::WordAtByteAddress => 12,
                // No bit is identified for the in-RAM physical-size failure.
                // Generate ABORT but do not fabricate a status bit. A revised
                // register table or hardware fault capture must settle it.
                Self::OutsideRamSize => return None,
            })
        }
    }

    /// Sticky status word. Reset value zero is documented on address p.11.
    #[derive(Debug, Clone, Default, PartialEq, Eq)]
    pub struct AbortStatus {
        bits: u32,
    }

    impl AbortStatus {
        /// One call represents one MCLK: at most one generator is accepted.
        /// Return the ABORT pulse for this cycle, independent of sticky status.
        /// Caller prevents the access and ends the pulse at this MCLK's end.
        pub fn cycle(&mut self, generator: Option<Generator>) -> bool {
            //! Authority: Opera Hardware Specification (1993-08-18), section 2.4.1.
            let Some(generator) = generator else {
                return false;
            };
            if let Some(bit) = generator.bit() {
                // Cross-cycle accumulation versus write-once capture is not
                // settled for ABORT. Choose sticky OR, as memory::Bus does;
                // multi-fault traces would settle the address p.11 wording.
                self.bits |= 1 << bit;
            }
            true
        }

        /// Single, non-destructive CPU status-word read.
        pub fn read(&self) -> u32 {
            //! Authority: Opera Hardware Specification (1993-08-18), section 2.4.1.
            self.bits
        }

        /// One CPU command clears every status bit; no per-bit reset.
        pub fn clear(&mut self) {
            //! Authority: Opera Hardware Specification (1993-08-18), section 2.4.1;
            //! Opera Hardware Addresses (1993-10-20), section 2.1, p.11.
            // Clear/event arbitration is unspecified; host call order wins.
            self.bits = 0;
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn one_generator_per_cycle_status_word_and_clear() {
            let mut status = AbortStatus::default();
            assert_eq!(status.read(), 0);
            assert!(!status.cycle(None));
            let mut accumulated = 0;
            for (generator, bit) in [
                (Generator::VideoDuringRom, 0),
                (Generator::RomWrite, 1),
                (Generator::CreadyTimeout, 2),
                (Generator::UserHardware, 3),
                (Generator::Fence, 5),
                (Generator::Outside26Bits, 7),
                (Generator::SportWhileSc, 8),
                (Generator::ByteWrite, 9),
                (Generator::NonexistentHardware, 10),
                (Generator::RegisOrPipWhileCel, 11),
                (Generator::WordAtByteAddress, 12),
            ] {
                status.clear();
                assert!(status.cycle(Some(generator)));
                assert_eq!(status.read(), 1 << bit);
                assert!(!status.cycle(None));
                assert_eq!(status.read(), 1 << bit); // Pulse ended, latch retained.
                assert_eq!(status.read(), 1 << bit); // Reads do not clear.
                accumulated |= status.read();
            }
            assert_eq!(accumulated, 0x1FAF); // No GONE SYSRAM or translator bits.
            for generator in [Generator::Fence, Generator::RomWrite] {
                status.cycle(Some(generator));
            }
            assert_eq!(status.read(), (1 << 12) | (1 << 5) | (1 << 1));
            status.clear();
            assert_eq!(status.read(), 0);
            assert!(status.cycle(Some(Generator::OutsideRamSize)));
            assert_eq!(Generator::OutsideRamSize.bit(), None);
            assert_eq!(status.read(), 0); // Explicitly unspecified encoding.
        }
    }
}

pub mod privint {
    //! Authority: Opera Hardware Specification (1993-08-18), section 2.4.2,
    //! pp.27-28; Opera Hardware Addresses (1993-10-20), section 2.1, p.11.

    /// Each variant identifies both source and cause without a guessed encoding.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Generator {
        SvfAboveVram,
        DmaAboveVram,
        RegisAboveVram,
        DmaOutsideDram,
        RegisOutsideDram,
        RegisAddressOverflow,
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct Violation {
        pub address: u32,
        pub generator: Generator,
    }

    /// First violation's address/source, not a guessed PrivBits packed word.
    /// Default is deliberately empty; reset of this address latch is unspecified.
    #[derive(Debug, Clone, Default, PartialEq, Eq)]
    pub struct PrivintRegister {
        first: Option<Violation>,
    }

    impl PrivintRegister {
        /// Report a decoded bad event. EVERY call requires preventing the access
        /// and issuing PRIVINT, including calls that cannot change the latch.
        /// Return true only when this call captures the register.
        pub fn record(&mut self, address: u32, generator: Generator) -> bool {
            //! Authority: Opera Hardware Specification (1993-08-18), section 2.4.2.
            // Simultaneous-source arbitration and overflow-address truncation
            // are unspecified. Caller orders events and supplies the address;
            // preserve it exactly, without inventing priority or wrapping.
            if self.first.is_some() {
                return false;
            }
            self.first = Some(Violation { address, generator });
            true
        }

        pub fn read(&self) -> Option<Violation> {
            //! Authority: Opera Hardware Specification (1993-08-18), section 2.4.2.
            self.first
        }

        /// Clear and rearm first-event capture. No CPU write-data format is
        /// specified for the address/source latch; expose a semantic command.
        pub fn clear(&mut self) {
            //! Authority: Opera Hardware Specification (1993-08-18), section 2.4.2.
            // Clear/event arbitration is unspecified; host call order wins.
            self.first = None;
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn first_bad_address_and_source_survive_until_clear() {
            let mut register = PrivintRegister::default();
            assert_eq!(register.read(), None);
            let generators = [
                Generator::SvfAboveVram,
                Generator::DmaAboveVram,
                Generator::RegisAboveVram,
                Generator::DmaOutsideDram,
                Generator::RegisOutsideDram,
                Generator::RegisAddressOverflow,
            ];
            for (index, generator) in generators.into_iter().enumerate() {
                let address = 0x0123_4567 + index as u32;
                assert!(register.record(address, generator));
                let first = Some(Violation { address, generator });
                assert_eq!(register.read(), first);
                for later in generators {
                    assert!(!register.record(0xFEDC_BA98, later));
                    assert_eq!(register.read(), first);
                }
                assert_eq!(register.read(), first); // CPU read does not rearm.
                register.clear();
                assert_eq!(register.read(), None);
            }
        }
    }
}
