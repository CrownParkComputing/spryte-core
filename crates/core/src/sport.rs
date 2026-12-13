// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0

//! SPORT operations in the SVF window.
//!
//! Authority: The 3DO Company, *Opera Hardware Addresses* (1993-10-20),
//! sections 1.0 (p.4), 2.0 (p.6), 2.1 (p.11) and 2.3 "SVF" (p.21);
//! 3DO SDK `hardware_addrs.h`, `SPORT_ADDR`.
//!
//! The memory map routes this window to [`crate::memory::Device::Sport`].
//! [`decode`] takes the byte offset supplied by that route, relative to
//! [`crate::memory::SPORT_ADDR`] (0x03200000). It does not decode a CPU address.
//!
//! The corpus specifies selectors and a bit mask, but no serial-buffer
//! protocol or SC shutdown sequence. [`transfer`] therefore handles one
//! caller-supplied word pair; the caller chooses the source and destination
//! for either transfer direction and supplies the shutdown condition. No
//! VRAM storage, clocks, reset state or undocumented commands are invented.
//!
//! The CAS-before-RAS function is the one selection the corpus does describe
//! an effect for: the VRAM latches a mode that only this cycle clears, and the
//! software is required to issue the cycle at VRAM initialisation. [`cbr`]
//! performs that reset against the mode latches in [`VramModes`], one per
//! VRAM set. Colour and flash writes remain decoded but unexecuted.

/// Words per page, as stated in section 2.3.
pub const PAGE_WORDS: usize = 512;

/// The four function selections listed in section 2.3.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Function {
    /// SPORT transfer, read or write (F = 000).
    Transfer,
    /// Write to the colour register (F = 001).
    Colour,
    /// Flash write (F = 010).
    FlashWrite,
    /// CAS before RAS refresh/reset (F = 011).
    Cbr,
}

/// The significant fields of a documented SVF selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Selection {
    pub function: Function,
    /// S, address bit 11: set zero or set one.
    pub set: u8,
    /// A, address bits 10:2. Canonicalised to zero for the colour register,
    /// whose nine address bits are explicitly insignificant.
    pub page: u16,
}

pub fn decode(offset: u32) -> Option<Selection> {
    //! Authority: Opera Hardware Addresses (1993-10-20), sections 1.0, 2.0 and 2.3.
    //!
    //! Decode a byte offset within the memory map's `Device::Sport` window.
    //! Only the four documented functions are recognised. `None` means no
    //! documented selection; it makes no claim that hardware aborts there.
    // 0000 FFF0 SAAA AAAA AAzz: bit 12 and bits 19:16 are fixed zero.
    // F = 100..111 and the rest of the 1 MiB window have no documented
    // behaviour. Reject them rather than inventing aliases or commands.
    // The low zz bits never reach the decoder (section 1.0).
    if offset & !0x6FFF != 0 {
        return None;
    }
    let function = match (offset >> 13) & 3 {
        0 => Function::Transfer,
        1 => Function::Colour,
        2 => Function::FlashWrite,
        _ => Function::Cbr,
    };
    Some(Selection {
        function,
        set: ((offset >> 11) & 1) as u8,
        page: if function == Function::Colour {
            0
        } else {
            ((offset >> 2) & 0x1FF) as u16
        },
    })
}

/// The documented "SPORT while SC" abort, represented by its AbortBits bit.
/// The bus owns the actual MADAM status register; this module only reports
/// the fault and does not latch or clear that register.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u32)]
pub enum Abort {
    SportWhileSc = 1 << 8,
}

pub fn check_shutdown(sc_shutdown_complete: bool) -> Result<(), Abort> {
    //! Authority: Opera Hardware Addresses (1993-10-20), sections 2.1 (p.11) and 2.3 (p.21).
    //!
    //! Check the prerequisite for a SPORT transfer.
    //! This checks a caller-supplied condition; it does not perform the missing
    //! SC shutdown process. There is deliberately no assumed initial SC state.
    // The note warns of an erroneous ABORT but supplies neither the steps
    // nor the exact failing-cycle conditions. Choose to reject a transfer
    // until completion is confirmed; do not pretend a register write or a
    // delay implements that process. An SC specification/trace must settle it.
    if sc_shutdown_complete {
        Ok(())
    } else {
        Err(Abort::SportWhileSc)
    }
}

pub fn transfer(
    source: u32,
    destination: &mut u32,
    mask: u32,
    sc_shutdown_complete: bool,
) -> Result<(), Abort> {
    //! Authority: Opera Hardware Addresses (1993-10-20), section 2.3 (p.21).
    //!
    //! Transfer enabled bits of one word, preserving disabled destination bits.
    //! Call for the read/write transfer function after decoding the access.
    //! Operand selection and CPU readback are unspecified by section 2.3 and
    //! belong to the caller. Colour, flash and CBR execution are not modelled.
    check_shutdown(sc_shutdown_complete)?;
    // The document defines one-bits as transfer enables. Keep zero-masked
    // destination bits; choose no destination effects on an aborted access.
    // It does not specify page sequencing or how a CPU read supplies a mask,
    // so this primitive deliberately takes explicit word operands and mask.
    *destination = (*destination & !mask) | (source & mask);
    Ok(())
}

/// The number of VRAM sets the corpus names.
///
/// Authority: Opera Hardware Specification (1993-08-18), section 3.1 (p.31):
/// "There are 2 banks of V/DRAM with separate address, data and control
/// signals, all controlled by MADAM."
pub const VRAM_SETS: usize = 2;

/// The CAS-before-RAS mode latch, colour register, and serial holding
/// register (SAM) of one VRAM set.
///
/// Authority: Opera Hardware Specification (1993-08-18), section 2.3.4 (p.24),
/// section 3.1.1 (pp.32-33).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VramSet {
    /// True while the part is latched in the CAS-before-RAS mode.
    cas_before_ras: bool,
    /// 32-bit colour register used by flash writes (section 3.1.1).
    color: u32,
    /// 512-word serial holding register (SAM) for SPORT transfers.
    sam: [u32; PAGE_WORDS],
}

impl Default for VramSet {
    fn default() -> Self {
        //! Authority: Opera Hardware Specification (1993-08-18), sections 3.1.1
        //! (p.32) and 6.1.2 step 7 (p.113).
        // The corpus does not state the part's power-on mode. Section 3.1.1
        // requires the CBR command at VRAM initialisation and the reset
        // process repeats it after power-on, so the mode is not something
        // that survives initialisation. Start latched: a reset of a mode the
        // part could never hold would have nothing to clear. A VRAM part
        // specification, or a hardware trace of the latch after power-on,
        // would settle this choice.
        // Color register and SAM power-on contents are unspecified: host zero.
        Self {
            cas_before_ras: true,
            color: 0,
            sam: [0; PAGE_WORDS],
        }
    }
}

impl VramSet {
    /// Whether the part is latched in the CAS-before-RAS mode.
    pub fn cas_before_ras(&self) -> bool {
        //! Authority: Opera Hardware Specification (1993-08-18), section 3.1.1 (p.32).
        self.cas_before_ras
    }

    /// The current 32-bit colour register value.
    pub fn color(&self) -> u32 {
        //! Authority: Opera Hardware Specification (1993-08-18), section 3.1.1 (p.32).
        self.color
    }

    /// The 512-word serial holding register (SAM).
    pub fn sam(&self) -> &[u32; PAGE_WORDS] {
        //! Authority: Opera Hardware Specification (1993-08-18), section 2.3.4 (p.24),
        //! section 3.1.1 (pp.32-33).
        &self.sam
    }
}

/// The mode latches of both VRAM sets.
///
/// Authority: Opera Hardware Specification (1993-08-18), section 3.1 (p.31);
/// Opera Hardware Addresses (1993-10-20), section 2.3 (p.21): 'S' is the set
/// selector, address bit 11.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VramModes {
    sets: [VramSet; VRAM_SETS],
}

impl Default for VramModes {
    fn default() -> Self {
        Self {
            sets: [VramSet::default(); VRAM_SETS],
        }
    }
}

impl VramModes {
    /// The power-on state of both sets.
    pub fn new() -> Self {
        Self::default()
    }

    /// Return both sets to the power-on state.
    pub fn reset(&mut self) {
        //! Authority: Opera Hardware Specification (1993-08-18), section 6.1.2
        //! step 7 (p.113): "Perform the special function reset (CBR) to both
        //! banks of VRAM" is part of the power-on reset process.
        self.sets = [VramSet::default(); VRAM_SETS];
    }

    /// One set's latch, or None when the index names no set.
    pub fn set(&self, index: u8) -> Option<&VramSet> {
        //! Authority: Opera Hardware Addresses (1993-10-20), section 2.3 (p.21).
        self.sets.get(index as usize)
    }

    fn set_mut(&mut self, index: u8) -> Option<&mut VramSet> {
        self.sets.get_mut(index as usize)
    }
}

pub fn cbr(vram: &mut VramModes, selection: &Selection) {
    //! Authority: Opera Hardware Specification (1993-08-18), section 3.1.1
    //! "VRAM SVF (Special VRAM Function) Mode" (p.32) and section 6.1.2 step 7
    //! (p.113); Opera Hardware Addresses (1993-10-20), section 2.3 "SVF" (p.21).
    //!
    //! Clear the CAS-before-RAS mode of the selected VRAM set.
    //!
    //! Section 3.1.1: "If the part ever receives a special command to set a
    //! particular mode, it will remain in that mode forever unless reset. ...
    //! We are including the otherwise useless CBRFR cycle to clear that mode
    //! under CPU control. We REQUIRE the software to issue this command at
    //! VRAM initialisation time." The mode belongs to the part rather than to
    //! a word, so the reset reaches one set at a time: 'S' is address bit 11,
    //! and the corpus requires the command to both banks of VRAM.
    //!
    //! The cycle carries no data. The written word is ignored, and the page
    //! address travels with the selection without selecting anything the
    //! corpus names: the mode is a latch of the part, not of a page.
    if let Some(set) = vram.set_mut(selection.set) {
        set.cas_before_ras = false;
    }
}

pub fn read_transfer(
    vram: &mut VramModes,
    selection: &Selection,
    page_words: &[u32],
    sc_shutdown_complete: bool,
) -> Result<(), Abort> {
    //! SPORT read transfer: load one 512-word VRAM page into the selected
    //! set's SAM.
    //!
    //! Authority: Opera Hardware Specification (1993-08-18), sections 2.3.4 (p.24),
    //! 3.1.1 and 3.1.1.1 (pp.32-33); Opera Hardware Addresses (1993-10-20), section 2.3 (p.21).
    check_shutdown(sc_shutdown_complete)?;
    assert_eq!(page_words.len(), PAGE_WORDS);
    if let Some(set) = vram.set_mut(selection.set) {
        set.sam.copy_from_slice(page_words);
    }
    Ok(())
}

pub fn write_transfer(
    vram: &VramModes,
    selection: &Selection,
    page_words: &mut [u32],
    mask: u32,
    sc_shutdown_complete: bool,
) -> Result<(), Abort> {
    //! SPORT write transfer: copy the selected set's SAM into one 512-word
    //! VRAM page, masked bit-by-bit by the CPU data word.
    //!
    //! Authority: Opera Hardware Specification (1993-08-18), sections 2.3.4 (p.24),
    //! 3.1.1 and 3.1.1.1 (pp.32-33); Opera Hardware Addresses (1993-10-20), section 2.3 (p.21).
    check_shutdown(sc_shutdown_complete)?;
    assert_eq!(page_words.len(), PAGE_WORDS);
    if let Some(set) = vram.set(selection.set) {
        for (dst, &src) in page_words.iter_mut().zip(set.sam.iter()) {
            *dst = (*dst & !mask) | (src & mask);
        }
    }
    Ok(())
}

pub fn write_color(vram: &mut VramModes, selection: &Selection, color: u32) {
    //! Write the 32-bit colour register of the selected VRAM set for flash
    //! writes.
    //!
    //! Authority: Opera Hardware Specification (1993-08-18), section 3.1.1 (p.32);
    //! Opera Hardware Addresses (1993-10-20), section 2.3 (p.21).
    if let Some(set) = vram.set_mut(selection.set) {
        set.color = color;
    }
}

pub fn flash_write(
    vram: &VramModes,
    selection: &Selection,
    page_words: &mut [u32],
    mask: u32,
    sc_shutdown_complete: bool,
) -> Result<(), Abort> {
    //! Flash write: fill all 512 words of the selected VRAM page with the
    //! set's colour register, masked bit-by-bit by the CPU data word.
    //!
    //! Authority: Opera Hardware Specification (1993-08-18), section 3.1.1 (pp.32-33);
    //! Opera Hardware Addresses (1993-10-20), section 2.3 (p.21).
    check_shutdown(sc_shutdown_complete)?;
    assert_eq!(page_words.len(), PAGE_WORDS);
    if let Some(set) = vram.set(selection.set) {
        for dst in page_words.iter_mut() {
            *dst = (*dst & !mask) | (set.color & mask);
        }
    }
    Ok(())
}

#[cfg(test)]
mod transfer {
    use super::*;

    #[test]
    fn decodes_functions_and_masks_enabled_bits() {
        //! Authority: Opera Hardware Addresses (1993-10-20), section 2.3 (p.21).
        assert_eq!(PAGE_WORDS, 512);
        // Literal offsets from the four printed address patterns. Exercise
        // both sets and the full nine-bit page field, including A10 and A2.
        for (offset, function, set, page) in [
            (0x0000, Function::Transfer, 0, 0),
            (0x0004, Function::Transfer, 0, 1),
            (0x0008, Function::Transfer, 0, 2),
            (0x0010, Function::Transfer, 0, 4),
            (0x0020, Function::Transfer, 0, 8),
            (0x0040, Function::Transfer, 0, 16),
            (0x0080, Function::Transfer, 0, 32),
            (0x0100, Function::Transfer, 0, 64),
            (0x0200, Function::Transfer, 0, 128),
            (0x0400, Function::Transfer, 0, 256),
            (0x0800, Function::Transfer, 1, 0),
            (0x0FFC, Function::Transfer, 1, 511),
            (0x0404, Function::Transfer, 0, 257),
            (0x2000, Function::Colour, 0, 0),
            (0x2FFC, Function::Colour, 1, 0),
            (0x4000, Function::FlashWrite, 0, 0),
            (0x4FFC, Function::FlashWrite, 1, 511),
            (0x6000, Function::Cbr, 0, 0),
            (0x6FFC, Function::Cbr, 1, 511),
        ] {
            assert_eq!(
                decode(offset),
                Some(Selection {
                    function,
                    set,
                    page,
                })
            );
        }

        // One enables transfer for that bit, including transferring a zero.
        // Compare literal outcomes, not a copy of the implementation formula.
        for (source, before, mask, expected) in [
            (0x1234_5678, 0x8765_4321, 0, 0x8765_4321),
            (0x1234_5678, 0x8765_4321, u32::MAX, 0x1234_5678),
            (0x1234_5678, 0x8765_4321, 0xFFFF_0000, 0x1234_4321),
            (0, u32::MAX, 0x8000_0001, 0x7FFF_FFFE),
        ] {
            let mut destination = before;
            assert_eq!(transfer(source, &mut destination, mask, true), Ok(()));
            assert_eq!(destination, expected);
        }
        for bit in 0..32 {
            let mask = 1_u32 << bit;
            let mut destination = 0;
            transfer(u32::MAX, &mut destination, mask, true).unwrap();
            assert_eq!(destination, mask);
            transfer(0, &mut destination, mask, true).unwrap();
            assert_eq!(destination, 0);
        }
    }

    #[test]
    fn ignores_zz_and_does_not_invent_selections() {
        //! Authority: Opera Hardware Addresses (1993-10-20), sections 1.0 and 2.3.
        for low_bits in 0..4 {
            assert_eq!(decode(0x0FFC | low_bits), decode(0x0FFC));
        }
        // These are model policy for undocumented selections, not hardware
        // abort assertions: fixed bit 12, unlisted F codes, upper window bits,
        // outside the window, and an absolute address supplied by mistake.
        for offset in [
            0x1000,
            0x3000,
            0x5000,
            0x7000,
            0x8000,
            0xA000,
            0xC000,
            0xE000,
            0x1_0000,
            0xF_FFFC,
            0x10_0000,
            0x0320_0000,
            u32::MAX,
        ] {
            assert_eq!(decode(offset), None, "offset {offset:08X}");
        }
    }
}

#[cfg(test)]
mod shutdown {
    use super::*;

    #[test]
    fn requires_sc_shutdown_before_transfer() {
        //! Authority: Opera Hardware Addresses (1993-10-20), sections 2.1 (p.11) and 2.3 (p.21).
        assert_eq!(Abort::SportWhileSc as u32, 0x100);
        assert_eq!(check_shutdown(false), Err(Abort::SportWhileSc));
        assert_eq!(check_shutdown(true), Ok(()));
        for mask in [0, u32::MAX, 0x8000_0001] {
            let mut destination = 0x1234_5678;
            assert_eq!(
                transfer(0, &mut destination, mask, false),
                Err(Abort::SportWhileSc)
            );
            // No destination effects on abort is the deliberate model policy.
            assert_eq!(destination, 0x1234_5678);
            assert_eq!(transfer(0, &mut destination, mask, true), Ok(()));
        }
    }
}

#[cfg(test)]
mod cbr {
    use super::*;

    #[test]
    fn clears_the_selected_set_and_reaches_both() {
        //! Authority: Opera Hardware Specification (1993-08-18), section 3.1.1
        //! (p.32) and section 6.1.2 step 7 (p.113); Opera Hardware Addresses
        //! (1993-10-20), section 2.3 "SVF" (p.21).
        let mut vram = VramModes::new();
        assert!(vram.set(0).unwrap().cas_before_ras());
        assert!(vram.set(1).unwrap().cas_before_ras());

        // The selection carries the set and the nine-bit page address.
        let selection = decode(0x6000).unwrap();
        assert_eq!(
            selection,
            Selection {
                function: Function::Cbr,
                set: 0,
                page: 0
            }
        );
        cbr(&mut vram, &selection);
        assert!(!vram.set(0).unwrap().cas_before_ras());
        // The other set is not a synonym for the first.
        assert!(vram.set(1).unwrap().cas_before_ras());

        let selection = decode(0x6800).unwrap();
        assert_eq!(
            selection,
            Selection {
                function: Function::Cbr,
                set: 1,
                page: 0
            }
        );
        cbr(&mut vram, &selection);
        assert!(!vram.set(1).unwrap().cas_before_ras());

        // The page field travels in the nine address bits the passage names.
        // It does not name a different set, and it selects nothing else.
        let selection = decode(0x6ffc).unwrap();
        assert_eq!(selection.set, 1);
        assert_eq!(selection.page, 511);
        cbr(&mut vram, &selection);
        assert!(!vram.set(1).unwrap().cas_before_ras());

        // The reset process repeats the command at power-on, so the latch
        // does not survive a reset.
        vram.reset();
        assert!(vram.set(0).unwrap().cas_before_ras());
        assert!(vram.set(1).unwrap().cas_before_ras());
    }

    #[test]
    fn page_transfers_colour_and_flash_write_follow_specification() {
        //! Authority: Opera Hardware Specification (1993-08-18), sections 2.3.4,
        //! 3.1.1 and 3.1.1.1; Opera Hardware Addresses (1993-10-20), section 2.3.
        let mut vram = VramModes::new();
        let read_sel = decode(0x0004).unwrap();
        let write_sel = decode(0x0008).unwrap();
        let mut src_page = [0u32; PAGE_WORDS];
        for (i, w) in src_page.iter_mut().enumerate() {
            *w = 0x1000_0000 ^ (i as u32);
        }
        assert_eq!(
            read_transfer(&mut vram, &read_sel, &src_page, false),
            Err(Abort::SportWhileSc)
        );
        read_transfer(&mut vram, &read_sel, &src_page, true).unwrap();
        assert_eq!(vram.set(0).unwrap().sam(), &src_page);

        let mut dst_page = [0xFFFF_0000u32; PAGE_WORDS];
        write_transfer(&vram, &write_sel, &mut dst_page, 0x0000_FFFF, true).unwrap();
        for (i, &w) in dst_page.iter().enumerate() {
            assert_eq!(w, 0xFFFF_0000 | (i as u32));
        }

        let colour_sel = decode(0x2800).unwrap();
        let flash_sel = decode(0x4800).unwrap();
        write_color(&mut vram, &colour_sel, 0xABCD_1234);
        assert_eq!(vram.set(1).unwrap().color(), 0xABCD_1234);
        let mut flash_page = [0x1111_2222u32; PAGE_WORDS];
        flash_write(&vram, &flash_sel, &mut flash_page, 0xFF00_00FF, true).unwrap();
        assert!(flash_page.iter().all(|&w| w == 0xAB11_2234));
    }
}
