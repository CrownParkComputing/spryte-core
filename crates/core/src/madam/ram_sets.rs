// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0

//! MADAM contiguous RAM set configuration and address resolution.
//!
//! Authority: Opera Hardware Specification (1993-08-18), section 2.3 "RAM Organization" (p.18),
//! section 2.4 "Access Protection Modes" (p.25), and section 6.1.2 step 8 (p.113);
//! Opera Hardware Addresses (1993-10-20), section 2.1 "MADAM" (pp.8-10);
//! SDK `corpus/sdk/hardware_addrs.h`; Panasonic FZ-1 Technical Guide (US), section 3-1-1 (p.3-1).

const MIB: u32 = 1024 * 1024;

// Opera Hardware Addresses (1993-10-20), section 2.1, p.8: MADAMREV encodings.
const REV_BROWN: u32 = 0x40;
const REV_BLUE: u32 = 0x44;
const REV_RED: u32 = 0x0101_0000;
const REV_RED_WIREWRAP: u32 = 0x0101_0001;
const REV_GREEN_MIN: u32 = 0x0102_0000;

/// Physical RAM set selected by MADAM's contiguous memory decoder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Set {
    Dram2,
    Dram3,
    Vram0,
    Vram1,
}

/// Configured window sizes in bytes for the four contiguous RAM sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Config {
    pub dram_set2: u32,
    pub dram_set3: u32,
    pub vram_set0: u32,
    pub vram_set1: u32,
}

/// Fitted physical RAM sizes in bytes for each of the four hardware sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Physical {
    pub dram_set2: u32,
    pub dram_set3: u32,
    pub vram_set0: u32,
    pub vram_set1: u32,
}

/// Result of resolving a RAM-space byte address against configured and physical sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    Mapped { set: Set, physical_offset: u32 },
    Unpopulated,
    Unconfigured,
    Outside,
}

impl Config {
    /// Decode MADAM's configured DRAM and VRAM set sizes from `MADAMREV`, `MSYSBits` (`0x0004`),
    /// and `MCTL` (`0x0008`).
    ///
    /// Returns `None` for illegal `VRAMSIZE`, reserved `DRAMSIZE`/`DRAMSETZ` codes, unconfigured
    /// power-on state (`VRAMSIZE == 0`), BROWN (`0x40`, which specifies no DRAM set fields in
    /// `MSYSBits`), or unrecognized revisions.
    ///
    /// Authority: Opera Hardware Addresses (1993-10-20), section 2.1 "MADAM" (pp.8-10);
    /// Opera Hardware Specification (1993-08-18), section 2.4 (p.25) and section 6.1.2 step 8 (p.113).
    pub fn from_registers(revision: u32, msys_bits: u32, mctl: u32) -> Option<Self> {
        match revision {
            REV_BLUE => decode_blue(msys_bits),
            REV_RED | REV_RED_WIREWRAP => decode_red_green(mctl),
            r if r >= REV_GREEN_MIN => decode_red_green(msys_bits),
            // BROWN (0x40) MSYSBits defines only VRAMSIZE (0=1M,1=4M,2=16M,3=NU) and SYSRAMSIZE,
            // with no 4-set DRAM+VRAM split; unknown revisions likewise have no documented map.
            REV_BROWN => None,
            _ => None,
        }
    }
}

fn decode_vram(word: u32) -> Option<(u32, u32)> {
    match word & 0x7 {
        1 => Some((MIB, 0)),
        2 => Some((MIB, MIB)),
        _ => None,
    }
}

fn decode_blue(msys_bits: u32) -> Option<Config> {
    let (vram_set0, vram_set1) = decode_vram(msys_bits)?;
    let set_size = match (msys_bits >> 5) & 0x3 {
        0 => MIB,
        1 => 4 * MIB,
        2 => 16 * MIB,
        _ => return None,
    };
    // b4 = sets 0 and 1 occupied; b3 = only set 0 occupied; b4,b3 = 1 reserved.
    // b4,b3 = 0 leaves both DRAM sets unoccupied (corroborated by BLUE fence table p.15 DRAM=0).
    let (dram_set2, dram_set3) = match (msys_bits >> 3) & 0x3 {
        0 => (0, 0),
        1 => (set_size, 0),
        2 => (set_size, set_size),
        _ => return None,
    };
    Some(Config {
        dram_set2,
        dram_set3,
        vram_set0,
        vram_set1,
    })
}

fn decode_red_green(word: u32) -> Option<Config> {
    let (vram_set0, vram_set1) = decode_vram(word)?;
    let dram_set2 = match (word >> 5) & 0x3 {
        0 => 0,
        1 => MIB,
        2 => 4 * MIB,
        _ => return None,
    };
    let dram_set3 = match (word >> 3) & 0x3 {
        0 => 0,
        1 => MIB,
        2 => 4 * MIB,
        3 => 16 * MIB,
        _ => unreachable!(),
    };
    Some(Config {
        dram_set2,
        dram_set3,
        vram_set0,
        vram_set1,
    })
}

impl Physical {
    /// Partition total fitted DRAM and VRAM byte capacities across `[Dram2, Dram3, Vram0, Vram1]`.
    ///
    /// Corpus gap: the hardware documents set capacities of 1, 4, or 16 MiB for DRAM and 1 MiB for
    /// VRAM (and 2 MiB DRAM + 1 MiB VRAM on the FZ-1), but does not prescribe a canonical split for
    /// arbitrary totals. Here, DRAM up to 2 MiB places up to 1 MiB in Set 2 and the remainder in
    /// Set 3; documented multi-megabyte totals (`4`, `5`, `8`, `16`, `17`, `20`, `32` MiB) map to
    /// hardware set sizes (`16` MiB in Set 3 per RED/GREEN); any other total splits evenly. VRAM
    /// places up to 1 MiB in Set 0 and up to 1 MiB of remainder in Set 1.
    ///
    /// Authority: Opera Hardware Specification (1993-08-18), section 2.3 (p.18);
    /// Opera Hardware Addresses (1993-10-20), section 2.1 (pp.8-10);
    /// Panasonic FZ-1 Technical Guide (US), section 3-1-1 (p.3-1).
    pub fn from_totals(dram_bytes: u32, vram_bytes: u32) -> Self {
        let (dram_set2, dram_set3) = if dram_bytes <= 2 * MIB {
            (dram_bytes.min(MIB), dram_bytes.saturating_sub(MIB))
        } else {
            match dram_bytes {
                d if d == 4 * MIB => (4 * MIB, 0),
                d if d == 5 * MIB => (4 * MIB, MIB),
                d if d == 8 * MIB => (4 * MIB, 4 * MIB),
                d if d == 16 * MIB => (0, 16 * MIB),
                d if d == 17 * MIB => (MIB, 16 * MIB),
                d if d == 20 * MIB => (4 * MIB, 16 * MIB),
                d if d == 32 * MIB => (16 * MIB, 16 * MIB),
                _ => {
                    let half = dram_bytes / 2;
                    (half, dram_bytes - half)
                }
            }
        };

        let vram_set0 = vram_bytes.min(MIB);
        let vram_set1 = vram_bytes.saturating_sub(MIB).min(MIB);

        Self {
            dram_set2,
            dram_set3,
            vram_set0,
            vram_set1,
        }
    }
}

/// Resolve a RAM-space byte address across the contiguous `[Dram2, Dram3, Vram0, Vram1]` layout
/// starting at `0x0000_0000`.
///
/// Corpus gap: the corpus states that ROM probes and configures RAM sizes at reset and that
/// accesses outside configured RAM abort (except early PON before RAM is functional), but does
/// not specify the exact bus data or chip-internal row/column wrap when probing an unpopulated
/// or oversized set window. This routine models unconfigured registers as `Unconfigured`,
/// configured windows over zero fitted bytes as `Unpopulated`, oversized populated windows via
/// `rel % physical_size` aliasing, and addresses past the configured total as `Outside`, leaving
/// open-bus values and CPU ABORT delivery to the bus/machine layer.
///
/// Authority: Opera Hardware Specification (1993-08-18), section 2.3 (p.18), section 2.4 (p.25),
/// and section 6.1.2 step 8 (p.113); Opera Hardware Addresses (1993-10-20), section 2.1 (pp.8-10);
/// SDK `corpus/sdk/hardware_addrs.h`.
pub fn resolve(config: Option<Config>, physical: Physical, ram_address: u32) -> Resolution {
    let Some(cfg) = config else {
        return Resolution::Unconfigured;
    };

    let windows = [
        (Set::Dram2, cfg.dram_set2, physical.dram_set2),
        (Set::Dram3, cfg.dram_set3, physical.dram_set3),
        (Set::Vram0, cfg.vram_set0, physical.vram_set0),
        (Set::Vram1, cfg.vram_set1, physical.vram_set1),
    ];

    let addr = u64::from(ram_address);
    let mut cursor = 0u64;
    for (set, configured_size, physical_size) in windows {
        let end = cursor + u64::from(configured_size);
        if addr < end {
            if physical_size == 0 {
                return Resolution::Unpopulated;
            }
            let rel = (addr - cursor) as u32;
            return Resolution::Mapped {
                set,
                physical_offset: rel % physical_size,
            };
        }
        cursor = end;
    }

    Resolution::Outside
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_contiguous_sets_and_detects_unpopulated_or_aliased_probes() {
        // BROWN (0x40) omits DRAM set configuration and yields None.
        assert_eq!(Config::from_registers(REV_BROWN, 0x00, 0x00), None);

        // Unconfigured / illegal VRAMSIZE (0, 3..=7) and reserved DRAM codes return None.
        for rev in [
            REV_BLUE,
            REV_RED,
            REV_RED_WIREWRAP,
            REV_GREEN_MIN,
            0x0102_1000,
            0x0102_2000,
        ] {
            assert_eq!(Config::from_registers(rev, 0x00, 0x00), None);
            assert_eq!(Config::from_registers(rev, 0x03, 0x03), None);
            assert_eq!(Config::from_registers(rev, 0x07, 0x07), None);
            // b6,b5 = 11 is NU/X on all of BLUE, RED, GREEN/PREEN.
            assert_eq!(Config::from_registers(rev, 0x69, 0x69), None);
        }
        // BLUE b4,b3 = 11 is reserved for future use.
        assert_eq!(Config::from_registers(REV_BLUE, 0x19, 0), None);

        // BLUE MSYSBits decoding: DRAM=0 (b4,b3=00), single 1M set (0x09), dual 4M sets (0x32),
        // dual 16M sets (0x51).
        assert_eq!(
            Config::from_registers(REV_BLUE, 0x01, 0),
            Some(Config {
                dram_set2: 0,
                dram_set3: 0,
                vram_set0: MIB,
                vram_set1: 0,
            })
        );
        assert_eq!(
            Config::from_registers(REV_BLUE, 0x09, 0),
            Some(Config {
                dram_set2: MIB,
                dram_set3: 0,
                vram_set0: MIB,
                vram_set1: 0,
            })
        );
        assert_eq!(
            Config::from_registers(REV_BLUE, 0x32, 0),
            Some(Config {
                dram_set2: 4 * MIB,
                dram_set3: 4 * MIB,
                vram_set0: MIB,
                vram_set1: MIB,
            })
        );
        assert_eq!(
            Config::from_registers(REV_BLUE, 0x51, 0),
            Some(Config {
                dram_set2: 16 * MIB,
                dram_set3: 16 * MIB,
                vram_set0: MIB,
                vram_set1: 0,
            })
        );

        // RED reads MCTL (ignoring MSYSBits); GREEN / GREEN+ / PREEN read MSYSBits (ignoring MCTL).
        let expected_2m_1m = Config {
            dram_set2: MIB,
            dram_set3: MIB,
            vram_set0: MIB,
            vram_set1: 0,
        };
        assert_eq!(
            Config::from_registers(REV_RED, 0x00, 0x29),
            Some(expected_2m_1m)
        );
        assert_eq!(
            Config::from_registers(REV_RED_WIREWRAP, 0x00, 0x29),
            Some(expected_2m_1m)
        );
        assert_eq!(
            Config::from_registers(REV_GREEN_MIN, 0x29, 0x00),
            Some(expected_2m_1m)
        );
        assert_eq!(
            Config::from_registers(0x0102_1000, 0x29, 0x00),
            Some(expected_2m_1m)
        );
        assert_eq!(
            Config::from_registers(0x0102_2000, 0x29, 0x00),
            Some(expected_2m_1m)
        );

        // RED/GREEN 16 MiB in Set 3 with Set 2 empty (0x19): Set 3 starts at 0x0000_0000.
        let cfg_16m_set3 = Config::from_registers(REV_GREEN_MIN, 0x19, 0);
        assert_eq!(
            cfg_16m_set3,
            Some(Config {
                dram_set2: 0,
                dram_set3: 16 * MIB,
                vram_set0: MIB,
                vram_set1: 0,
            })
        );
        let phys_16m = Physical::from_totals(16 * MIB, MIB);
        assert_eq!(
            phys_16m,
            Physical {
                dram_set2: 0,
                dram_set3: 16 * MIB,
                vram_set0: MIB,
                vram_set1: 0,
            }
        );
        assert_eq!(
            resolve(cfg_16m_set3, phys_16m, 0x0000_0100),
            Resolution::Mapped {
                set: Set::Dram3,
                physical_offset: 0x0100,
            }
        );
        assert_eq!(
            resolve(cfg_16m_set3, phys_16m, 16 * MIB + 0x20),
            Resolution::Mapped {
                set: Set::Vram0,
                physical_offset: 0x20,
            }
        );

        // Additional Physical::from_totals splits.
        assert_eq!(
            Physical::from_totals(4 * MIB, 2 * MIB),
            Physical {
                dram_set2: 4 * MIB,
                dram_set3: 0,
                vram_set0: MIB,
                vram_set1: MIB,
            }
        );
        assert_eq!(
            Physical::from_totals(8 * MIB, 2 * MIB),
            Physical {
                dram_set2: 4 * MIB,
                dram_set3: 4 * MIB,
                vram_set0: MIB,
                vram_set1: MIB,
            }
        );

        // FZ-1 baseline: 2 MiB DRAM + 1 MiB VRAM.
        let fz1 = Physical::from_totals(2 * MIB, MIB);
        assert_eq!(
            fz1,
            Physical {
                dram_set2: MIB,
                dram_set3: MIB,
                vram_set0: MIB,
                vram_set1: 0,
            }
        );

        // Unconfigured registers return Resolution::Unconfigured.
        assert_eq!(resolve(None, fz1, 0x0000_0000), Resolution::Unconfigured);

        // Probe 0x22 (Dram2=1M, Dram3=0, Vram0=1M, Vram1=1M) on FZ-1 hits unpopulated Vram1 at 2 MiB.
        let cfg_22 = Config::from_registers(REV_GREEN_MIN, 0x22, 0);
        assert_eq!(
            resolve(cfg_22, fz1, 0x0000_0004),
            Resolution::Mapped {
                set: Set::Dram2,
                physical_offset: 0x0004,
            }
        );
        assert_eq!(
            resolve(cfg_22, fz1, 0x0010_0008),
            Resolution::Mapped {
                set: Set::Vram0,
                physical_offset: 0x0008,
            }
        );
        assert_eq!(resolve(cfg_22, fz1, 0x0020_0000), Resolution::Unpopulated);
        assert_eq!(resolve(cfg_22, fz1, 0x0030_0000), Resolution::Outside);

        // Final 0x29 (Dram2=1M, Dram3=1M, Vram0=1M, Vram1=0) maps Dram2+Dram3+Vram0 contiguously;
        // VRAM begins at SDK VRAM_ADDR (0x0020_0000).
        let cfg_29 = Config::from_registers(REV_GREEN_MIN, 0x29, 0);
        assert_eq!(
            resolve(cfg_29, fz1, 0x0000_0000),
            Resolution::Mapped {
                set: Set::Dram2,
                physical_offset: 0,
            }
        );
        assert_eq!(
            resolve(cfg_29, fz1, 0x0010_0400),
            Resolution::Mapped {
                set: Set::Dram3,
                physical_offset: 0x0400,
            }
        );
        assert_eq!(
            resolve(cfg_29, fz1, 0x0020_0800),
            Resolution::Mapped {
                set: Set::Vram0,
                physical_offset: 0x0800,
            }
        );
        assert_eq!(resolve(cfg_29, fz1, 0x0030_0000), Resolution::Outside);

        // Oversized 0x52 (Dram2=4M, Dram3=4M, Vram0=1M, Vram1=1M) on FZ-1 aliases 4M windows over
        // 1M physical DRAM chips, hits Vram0 at 8 MiB, Unpopulated Vram1 at 9 MiB, Outside at 10 MiB.
        let cfg_52 = Config::from_registers(REV_RED, 0, 0x52);
        assert_eq!(
            resolve(cfg_52, fz1, 0x0010_0123),
            Resolution::Mapped {
                set: Set::Dram2,
                physical_offset: 0x0123,
            }
        );
        assert_eq!(
            resolve(cfg_52, fz1, 0x0050_0456),
            Resolution::Mapped {
                set: Set::Dram3,
                physical_offset: 0x0456,
            }
        );
        assert_eq!(
            resolve(cfg_52, fz1, 0x0080_0789),
            Resolution::Mapped {
                set: Set::Vram0,
                physical_offset: 0x0789,
            }
        );
        assert_eq!(resolve(cfg_52, fz1, 0x0090_0000), Resolution::Unpopulated);
        assert_eq!(resolve(cfg_52, fz1, 0x00a0_0000), Resolution::Outside);
    }
}
