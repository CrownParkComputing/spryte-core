// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0

//! MADAM 32-halfword Fence/CEL data FIFO (`0x0200..=0x027C`).
//!
//! Authority: Opera Hardware Addresses (1993-10-20), section 2.1 "MADAM" — "Fence FIFO"
//! (pp. 14–15); Opera Hardware Specification (1993-08-18), section 2.4.3 "MMU / FENCE" (p. 27)
//! and section 3.18.1 "DMA Requesters" (p. 93).

/// MADAM's 32-halfword (`[u16; 32]`) shared CEL data / Fence FIFO at `0x0200..=0x027C`.
///
/// The FIFO is 32 halfwords tall: it is written as 16 32-bit words (`0x0200..=0x023C`,
/// depositing `L` = bits 31..16 at halfword `2 * w` and `R` = bits 15..0 at halfword `2 * w + 1`)
/// and read as 32 16-bit halfwords zero-extended to 32 bits (`0x0200..=0x027C`, reading halfword
/// `h = (offset - 0x0200) / 4`). CEL Image Data A and B each use 6 words (12 halfwords:
/// `0..12` and `16..28`, per §3.18.1 p. 93), leaving halfwords `12..=15` (`FENCE0L..=FENCE1R`)
/// and `28..=31` (`FENCE2L..=FENCE3R`) for the 128 fence bits.
///
/// Corpus gap: power-on contents are not specified; host initialization is zero, and hardware
/// reset preserves all 32 halfwords (`(R)-> no change`, Opera Hardware Addresses p. 15).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FenceFifo {
    halfwords: [u16; 32],
}

impl Default for FenceFifo {
    fn default() -> Self {
        //! Authority: Opera Hardware Addresses (1993-10-20), section 2.1, pp. 14–15.
        Self::new()
    }
}

impl FenceFifo {
    /// Construct a host-zeroed 32-halfword Fence/CEL FIFO.
    ///
    /// Authority: Opera Hardware Addresses (1993-10-20), section 2.1 "Fence FIFO", pp. 14–15.
    pub const fn new() -> Self {
        Self { halfwords: [0; 32] }
    }

    /// Apply hardware reset `(R)`.
    ///
    /// Authority: Opera Hardware Addresses (1993-10-20), section 2.1 "Fence FIFO", p. 15
    /// (`(R)-> no change`).
    pub fn reset(&mut self) {
        // (R)-> no change: all 32 halfwords survive hardware reset.
    }

    /// Borrow the raw 32-halfword storage (`0..12` CEL data A, `12..=15` `FENCE0L..=FENCE1R`,
    /// `16..28` CEL data B, `28..=31` `FENCE2L..=FENCE3R`).
    ///
    /// Authority: Opera Hardware Addresses (1993-10-20), section 2.1, pp. 14–15;
    /// Opera Hardware Specification (1993-08-18), section 3.18.1, p. 93.
    pub const fn halfwords(&self) -> &[u16; 32] {
        &self.halfwords
    }

    /// Read one 16-bit halfword zero-extended to 32 bits from word-aligned offset
    /// `0x0200..=0x027C` (`h = (offset - 0x0200) / 4`), returning `None` outside `0x0200..=0x027C`
    /// or for unaligned offsets.
    ///
    /// - `0x0230` (`h = 12`) reads `FENCE0L`, `0x0234` (`h = 13`) reads `FENCE0R`.
    /// - `0x0238` (`h = 14`) reads `FENCE1L`, `0x023C` (`h = 15`) reads `FENCE1R`.
    /// - `0x0270` (`h = 28`) reads `FENCE2L`, `0x0274` (`h = 29`) reads `FENCE2R`.
    /// - `0x0278` (`h = 30`) reads `FENCE3L`, `0x027C` (`h = 31`) reads `FENCE3R`.
    ///
    /// Corpus gap: the table marks CEL-FIFO positions (`h in 0..12` and `h in 16..28`) as `X`
    /// and does not specify the upper 16 data-bus bits on 16-bit reads. Deliberately return the
    /// stored halfword zero-extended to 32 bits across all 32 slots, matching the PIP read port.
    ///
    /// Authority: Opera Hardware Addresses (1993-10-20), section 2.1 "Fence FIFO", pp. 14–15.
    pub fn read(&self, offset: u32) -> Option<u32> {
        if offset & 3 != 0 || !(0x0200..=0x027c).contains(&offset) {
            return None;
        }
        let h = ((offset - 0x0200) / 4) as usize;
        Some(u32::from(self.halfwords[h]))
    }

    /// Write to word-aligned offset `0x0200..=0x027C`, returning `false` outside `0x0200..=0x027C`
    /// or for unaligned offsets.
    ///
    /// - Offsets `0x0200..=0x023C` (`w = (offset - 0x0200) / 4`, `w in 0..16`) write two 16-bit
    ///   halfwords (`L` = bits 31..16 at index `2 * w`, `R` = bits 15..0 at index `2 * w + 1`):
    ///   - `0x0218` (`w = 6`) writes `FENCE0` (`FENCE0L` at 12, `FENCE0R` at 13).
    ///   - `0x021C` (`w = 7`) writes `FENCE1` (`FENCE1L` at 14, `FENCE1R` at 15).
    ///   - `0x0238` (`w = 14`) writes `FENCE2` (`FENCE2L` at 28, `FENCE2R` at 29).
    ///   - `0x023C` (`w = 15`) writes `FENCE3` (`FENCE3L` at 30, `FENCE3R` at 31).
    /// - Offsets `0x0240..=0x027C` (`X` in the WRITE column beyond the 16 32-bit write slots)
    ///   are accepted as a no-op without modifying storage.
    ///
    /// Corpus gap: the table marks `w in 0..6`, `w in 8..14`, and `0x0240..=0x027C` as `X` in the
    /// WRITE column. Because the hardware is a 32-halfword register array written 32 bits wide
    /// (just like PIP `0x0180..=0x01FC`), `0x0200..=0x023C` stores `(L, R)` pairs into
    /// `2 * w` and `2 * w + 1`, while `0x0240..=0x027C` is ignored without stopping the machine.
    ///
    /// Authority: Opera Hardware Addresses (1993-10-20), section 2.1 "Fence FIFO", pp. 14–15;
    /// Opera Hardware Specification (1993-08-18), section 3.18.1, p. 93.
    pub fn write(&mut self, offset: u32, value: u32) -> bool {
        if offset & 3 != 0 || !(0x0200..=0x027c).contains(&offset) {
            return false;
        }
        if offset <= 0x023c {
            let index = ((offset - 0x0200) / 2) as usize;
            self.halfwords[index] = (value >> 16) as u16;
            self.halfwords[index + 1] = value as u16;
        }
        true
    }

    /// Return the four 32-bit fence words `[FENCE0, FENCE1, FENCE2, FENCE3]`, each packed as
    /// `(FENCEiL << 16) | FENCEiR` from halfwords `(12, 13)`, `(14, 15)`, `(28, 29)`, `(30, 31)`.
    ///
    /// Authority: Opera Hardware Addresses (1993-10-20), section 2.1 "Fence FIFO", pp. 14–15;
    /// Opera Hardware Specification (1993-08-18), section 2.4.3 "MMU / FENCE", p. 27.
    pub fn fence_words(&self) -> [u32; 4] {
        [
            (u32::from(self.halfwords[12]) << 16) | u32::from(self.halfwords[13]),
            (u32::from(self.halfwords[14]) << 16) | u32::from(self.halfwords[15]),
            (u32::from(self.halfwords[28]) << 16) | u32::from(self.halfwords[29]),
            (u32::from(self.halfwords[30]) << 16) | u32::from(self.halfwords[31]),
        ]
    }

    /// Pack the 128 fence bits (`FENCE0..=FENCE3`) into a `u128` with `FENCE0` in bits `31..=0`,
    /// `FENCE1` in bits `63..=32`, `FENCE2` in bits `95..=64`, and `FENCE3` in bits `127..=96`
    /// (and within each 32-bit word, `FENCEiL` in bits `31..=16` and `FENCEiR` in bits `15..=0`).
    ///
    /// Corpus gap: Opera Hardware Addresses p. 14 delegates the exact 128-bit fence-to-page
    /// bit map (which of the 128 bits correspond to the 64 VRAM fence pages vs the 64 DRAM fence
    /// pages and the 40 LSBs in 5 MiB non-SYS mode) to `OCSPLAD.DOC`, which is absent from
    /// `corpus/`. Packing `FENCE0..=FENCE3` in ascending word order (`FENCE0` low .. `FENCE3`
    /// high) preserves all 128 bits deterministically until `OCSPLAD.DOC` or a fence-violation
    /// hardware trace settles page-to-bit assignment.
    ///
    /// Authority: Opera Hardware Addresses (1993-10-20), section 2.1 "Fence FIFO", pp. 14–15;
    /// Opera Hardware Specification (1993-08-18), section 2.4.3 "MMU / FENCE", p. 27.
    pub fn fence_bits(&self) -> u128 {
        let [f0, f1, f2, f3] = self.fence_words();
        u128::from(f0) | (u128::from(f1) << 32) | (u128::from(f2) << 64) | (u128::from(f3) << 96)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fence_fifo_writes_32bit_pairs_reads_16bit_halves_and_survives_reset() {
        //! Authority: Opera Hardware Addresses (1993-10-20), section 2.1 "Fence FIFO", pp. 14–15;
        //! Opera Hardware Specification (1993-08-18), sections 2.4.3 (p. 27) and 3.18.1 (p. 93).
        let mut fifo = FenceFifo::default();
        assert_eq!(fifo.fence_words(), [0; 4]);
        assert_eq!(fifo.fence_bits(), 0);

        // Out-of-range and unaligned offsets are rejected.
        assert_eq!(fifo.read(0x01fc), None);
        assert_eq!(fifo.read(0x0280), None);
        assert_eq!(fifo.read(0x0219), None);
        assert!(!fifo.write(0x01fc, 0x1234_5678));
        assert!(!fifo.write(0x0280, 0x1234_5678));
        assert!(!fifo.write(0x021a, 0x1234_5678));

        // Write FENCE0..=FENCE3 at their 32-bit write offsets (0x0218, 0x021C, 0x0238, 0x023C).
        assert!(fifo.write(0x0218, 0x1122_3344)); // FENCE0 -> halfwords 12 (0x1122), 13 (0x3344)
        assert!(fifo.write(0x021c, 0x5566_7788)); // FENCE1 -> halfwords 14 (0x5566), 15 (0x7788)
        assert!(fifo.write(0x0238, 0x99aa_bbcc)); // FENCE2 -> halfwords 28 (0x99aa), 29 (0xbbcc)
        assert!(fifo.write(0x023c, 0xddee_ff01)); // FENCE3 -> halfwords 30 (0xddee), 31 (0xff01)

        // Read back the 16-bit halfwords at their asymmetrical read addresses:
        // FENCE0L/R at 0x0230/0x0234, FENCE1L/R at 0x0238/0x023C,
        // FENCE2L/R at 0x0270/0x0274, FENCE3L/R at 0x0278/0x027C.
        assert_eq!(fifo.read(0x0230), Some(0x0000_1122));
        assert_eq!(fifo.read(0x0234), Some(0x0000_3344));
        assert_eq!(fifo.read(0x0238), Some(0x0000_5566));
        assert_eq!(fifo.read(0x023c), Some(0x0000_7788));
        assert_eq!(fifo.read(0x0270), Some(0x0000_99aa));
        assert_eq!(fifo.read(0x0274), Some(0x0000_bbcc));
        assert_eq!(fifo.read(0x0278), Some(0x0000_ddee));
        assert_eq!(fifo.read(0x027c), Some(0x0000_ff01));

        assert_eq!(
            fifo.fence_words(),
            [0x1122_3344, 0x5566_7788, 0x99aa_bbcc, 0xddee_ff01]
        );
        assert_eq!(
            fifo.fence_bits(),
            0xddee_ff01_99aa_bbcc_5566_7788_1122_3344u128
        );

        // Shared CEL Image Data A (w in 0..6 -> h in 0..12) and B (w in 8..14 -> h in 16..28)
        // slots store 32-bit (L, R) pairs and read back 16-bit halfwords without disturbing
        // FENCE0..=FENCE3.
        assert!(fifo.write(0x0200, 0xcafe_babe));
        assert!(fifo.write(0x0220, 0xdead_beef));
        assert_eq!(fifo.read(0x0200), Some(0x0000_cafe));
        assert_eq!(fifo.read(0x0204), Some(0x0000_babe));
        assert_eq!(fifo.read(0x0240), Some(0x0000_dead));
        assert_eq!(fifo.read(0x0244), Some(0x0000_beef));

        // Writes to 0x0240..=0x027C (X in the WRITE column) are accepted and do not overwrite
        // the 32 halfwords already populated via 0x0200..=0x023C.
        for offset in (0x0240..=0x027c).step_by(4) {
            assert!(fifo.write(offset, 0xffff_ffff));
        }
        assert_eq!(fifo.read(0x0240), Some(0x0000_dead));
        assert_eq!(fifo.read(0x0244), Some(0x0000_beef));
        assert_eq!(
            fifo.fence_words(),
            [0x1122_3344, 0x5566_7788, 0x99aa_bbcc, 0xddee_ff01]
        );

        // Hardware reset (R)-> no change preserves all 32 halfwords.
        let snapshot = *fifo.halfwords();
        fifo.reset();
        assert_eq!(*fifo.halfwords(), snapshot);
        assert_eq!(
            fifo.fence_bits(),
            0xddee_ff01_99aa_bbcc_5566_7788_1122_3344u128
        );
    }
}
