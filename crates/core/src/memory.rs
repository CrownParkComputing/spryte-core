// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0
//
// The memory map and the bus.
//
// Two routines, one subject seen twice. The map says what answers where;
// the bus says how a read or a write gets there.
//
// Authority: The 3DO Company, "Opera Hardware Addresses", 20 October 1993,
// sections 1.0, 2.0, 2.1, 2.2, 2.3, 2.4 and 3.0; 3DO SDK `hardware_addrs.h`.

//! The memory map and the bus.
//!
//! Authority: The 3DO Company, *Opera Hardware Addresses*, 20 October 1993,
//! section 1.0 "General Overview" (page 4), section 2.0 "Hardware
//! Addresses" (page 6), section 2.1 "MADAM" (pages 7-20), section 2.2
//! "SlowBus" (page 21), section 2.3 "SVF" (page 21), section 2.4 "CLIO"
//! (pages 22-32) and section 3.0 "Suggested TRACE Addresses" (page 37); and
//! the 3DO SDK's own address header, `corpus/sdk/hardware_addrs.h`.
//!
//! # Which routine is which
//!
//! - The **map** is [`MemoryMap`]: the windows of the system address space,
//!   where each one starts, how much of the space it covers, and which
//!   device answers it. [`MemoryMap::resolve`] is the decode: an address
//!   goes in, and the device that answers it and the offset within that
//!   device's window come out.
//! - The **bus** is [`Bus`]: the path a CPU access takes. It applies the
//!   rules the document states about an access -- how wide it is, whether
//!   its address is in range, whether it is allowed -- and then hands the
//!   access to the device the map named.
//!
//! Device register semantics belong to the backend, except for MADAM's
//! AbortBits register, which reports faults detected by this bus.
//!
//! # The address space
//!
//! The CPU's address space is 26 bits wide. The document's decode table
//! gives every window as a 26-bit pattern (page 6), and MADAM's abort
//! register has a bit for an address outside that range: "Out of 26 bit
//! address range" (page 11). The SDK header writes the same addresses as
//! 32-bit constants -- `CLIO_ADDR` is `0x03400000` -- which are the 26-bit
//! values with a leading zero.
//!
//! Two of the document's rules are about the bits of an address rather than
//! its value, and they decide how a lookup is done:
//!
//! - "The bottom 2 bits are shown as 'zz'. These bottom 2 address bits are
//!   never available to the address decoders. Address bits shown as 'n' are
//!   also not available to the decoder. ALWAYS set 'zz' and 'nn' to 0."
//!   (page 4). So the two low bits of an address are ignored by the decode
//!   rather than rejected by the map: 0x03400002 selects the same register
//!   as 0x03400000. The bus separately detects unaligned word accesses.
//! - "The hardware at these addresses will only respond correctly to WORD
//!   accesses" and "DO NOT USE BYTE WRITES TO THE HARDWARE" (page 4). So a
//!   byte write is a mistake the bus can see, and MADAM's abort register
//!   has a bit for it: "Byte Write to Hardware" (page 11).
//!
//! # What an access to an address nothing answers does
//!
//! The document decodes the unused address ranges so that a CPU access to
//! one generates an ABORT: "As many as possible of the unused address ranges
//! will be decoded so as to generate an ABORT in the event of a CPU access.
//! These addresses will be identified in this specification with the symbol
//! *A" (page 4). Those ranges are [`ABORT_RANGES`]; an access to one sets
//! MADAM's "*A detect" bit and reaches no device.
//!
//! An address that is in no window and in no `*A` range is simply nothing:
//! the model selects no device. Reads deliberately return zero and writes
//! are ignored without an abort. The full-data-driving rule (page 4) fixes
//! undefined bits when a source responds; it does not explicitly settle a
//! cycle with no responder. A bus trace would settle this choice.
//!
//! # Where the corpus is thin
//!
//! Choices and limits are also recorded in `spec/ledger.toml`.
//!
//! - **The size of the memory.** The SDK header names DRAM at 0x00000000
//!   and VRAM at 0x00200000 but gives no sizes. MADAM's own system-bits
//!   register describes the sizes the hardware can have: "VRAM sets are 1
//!   meg in size" and "DRAM sets are 1, 4, or 16 meg in size. There are 2
//!   DRAM sets. They are the same size" (page 8), with the second VRAM set
//!   optional ("1=set 1 is empty, 2=set 1 is full"). Which of those a
//!   given machine has is not settled. [`MemoryMap::new`] takes fitted
//!   sizes, restricted to DRAM that fits below the SDK's fixed VRAM base.
//!   The RED/GREEN descriptions permit empty and unequal DRAM sets
//!   (pages 9-10); the BLUE equal-set rule is not universal.
//! - **What an abort does to the access.** The document names the abort
//!   conditions and where they are recorded, but says only of the `*A`
//!   ranges that they "generate an ABORT in the event of a CPU access"
//!   (page 4). This project treats every abort condition as ending the
//!   access, so that nothing reaches a device.
//! - **Unpopulated/debug ranges.** ROM has a 1 MiB aperture; its fitted
//!   capacity is unspecified. Section 3.0 refines section 2.0's 2 MiB TRACE
//!   selection into TRACE, 256 KiB SRAM and LINK. The rest of the SRAM
//!   selection has no specified responder; it is deliberately unmapped,
//!   without inventing mirrors. TRACEBIGRAM has an 8 MiB aperture, without
//!   a specified fitted capacity. Backends own storage and device state.

use std::fmt;

/// The size of the system address space: 26 bits.
///
/// The decode table's patterns are 26 bits wide (page 6) and MADAM's abort
/// register has a bit for an address outside the range: "Out of 26 bit
/// address range" (page 11).
pub const ADDRESS_SPACE_SIZE: u32 = 1 << 26;

/// The base of the DRAM.
///
/// `corpus/sdk/hardware_addrs.h:3`:
///
/// ```c
/// #define DRAM_ADDR    0x00000000
/// ```
pub const DRAM_ADDR: u32 = 0x0000_0000;

/// The base of the VRAM.
///
/// `corpus/sdk/hardware_addrs.h:4`:
///
/// ```c
/// #define VRAM_ADDR    0x00200000
/// ```
pub const VRAM_ADDR: u32 = 0x0020_0000;

/// The base of the ROM.
///
/// `corpus/sdk/hardware_addrs.h:5`:
///
/// ```c
/// #define ROM_ADDR     0x03000000
/// ```
pub const ROM_ADDR: u32 = 0x0300_0000;

/// The base of the SlowBus window.
///
/// `corpus/sdk/hardware_addrs.h:6`:
///
/// ```c
/// #define SLOWBUS_ADDR 0x03100000
/// ```
///
/// The document names the four ranges inside it: "4 ranges, 1/4 MB each",
/// SLOW0 (Brooktree), SLOW1 (NVRAM), SLOW2 (Additional expansion) and SLOW3
/// (Unique ID device) (page 21).
pub const SLOWBUS_ADDR: u32 = 0x0310_0000;

/// The base of the NVRAM.
///
/// `corpus/sdk/hardware_addrs.h:7`:
///
/// ```c
/// #define NVRAM_ADDR   0x03140000
/// ```
///
/// This is the document's SLOW1 range: "x'3140000' 11 0001 01nn nnnn nnnn
/// nnnn nnzz  SLOW1  NVRAM" (page 21).
pub const NVRAM_ADDR: u32 = 0x0314_0000;

/// The base of the SPORT.
///
/// `corpus/sdk/hardware_addrs.h:8`:
///
/// ```c
/// #define SPORT_ADDR   0x03200000
/// ```
///
/// The document calls this window "SVF" (page 6) and describes it in
/// section 2.3 (page 21).
pub const SPORT_ADDR: u32 = 0x0320_0000;

/// The base of the MADAM.
///
/// `corpus/sdk/hardware_addrs.h:9`:
///
/// ```c
/// #define MADAM_ADDR   0x03300000
/// ```
pub const MADAM_ADDR: u32 = 0x0330_0000;

/// The base of the CLIO.
///
/// `corpus/sdk/hardware_addrs.h:10`:
///
/// ```c
/// #define CLIO_ADDR    0x03400000
/// ```
pub const CLIO_ADDR: u32 = 0x0340_0000;

/// The base of Other-1.
///
/// The document's decode table gives it as "x'3404000'  11 0100 0000 01nn
/// nnnn nnnn nnzz  Other-1" (page 6). The SDK header does not name it.
pub const OTHER1_ADDR: u32 = 0x0340_4000;

/// The base of Other-2.
///
/// The document's decode table gives it as "x'3408000'  11 0100 0000 10nn
/// nnnn nnnn nnzz  Other-2" (page 6). The SDK header does not name it.
pub const OTHER2_ADDR: u32 = 0x0340_8000;

/// The base of the UNCLE.
///
/// `corpus/sdk/hardware_addrs.h:11`:
///
/// ```c
/// #define UNCLE_ADDR   0x0340C000
/// ```
///
/// The document's decode table gives the same address as "x'340C000'  11
/// 0100 0000 11nn nnnn nnnn nnzz  UNCLE" (page 6).
pub const UNCLE_ADDR: u32 = 0x0340_C000;

/// The base of the TRACE.
///
/// `corpus/sdk/hardware_addrs.h:12`:
///
/// ```c
/// #define TRACE_ADDR   0x03600000
/// ```
pub const TRACE_ADDR: u32 = 0x0360_0000;

/// The base of the SRAM.
///
/// `corpus/sdk/hardware_addrs.h:13`:
///
/// ```c
/// #define SRAM_ADDR    0x03700000
/// ```
///
/// The document's section 3.0 calls it SRAM and gives its size: "x'3700000'
/// -> x'373FFFF'  256K bytes of SRAM" (page 37).
pub const SRAM_ADDR: u32 = 0x0370_0000;

/// The size of the SlowBus window: four ranges of a quarter of a megabyte.
///
/// "4 ranges, 1/4 MB each" (page 21).
pub const SLOWBUS_SIZE: u32 = 0x0010_0000;

/// The size of one SlowBus range: a quarter of a megabyte.
///
/// "4 ranges, 1/4 MB each" (page 21).
pub const SLOWBUS_RANGE_SIZE: u32 = 0x0004_0000;

/// The size of the CLIO's window, and of each of the three windows beside
/// it.
///
/// The decode table gives each of the four a pair of address lines: "x'3400000'
///  11 0100 0000 00nn nnnn nnnn nnzz  CLIO", and the same pattern with
/// `01`, `10` and `11` for Other-1, Other-2 and UNCLE (page 6). The lines
/// are A15 and A14 (section 2.4), so each window is sixteen kilobytes.
pub const CLIO_GROUP_SIZE: u32 = 0x0000_4000;

/// The size of the MADAM's window.
///
/// The decode table's row is "x'3300000'  11 0011 nnnn nnnn nnnn nnnn nnzz
/// MADAM" (page 6): the lines A23:A20 select it, so the window is a
/// megabyte. Most of it is not MADAM's: "x'2000' -> x'FFFFF' *A  End of
/// MADAM" (page 20).
pub const MADAM_SIZE: u32 = 0x0010_0000;

/// The size of the SPORT's window.
///
/// The decode table's row is "x'3200000'  11 0010 nnnn nnnn nnnn nnnn nnzz
/// SVF" (page 6), so the window is a megabyte.
pub const SPORT_SIZE: u32 = 0x0010_0000;

/// The size of the TRACE's window.
///
/// The decode table's row is "x'3600000'  11 011n nnnn nnnn nnnn nnnn nnzz
/// TRACE" (page 6) selects two megabytes. Section 3.0 (page 37) refines
/// this to `11 0110 ...` for TRACE and `11 0111 ...` for SRAM/LINK.
pub const TRACE_SIZE: u32 = 0x0010_0000;

/// The size of the SRAM: 256 kilobytes.
///
/// "x'3700000' -> x'373FFFF'  256K bytes of SRAM" (page 37).
pub const SRAM_SIZE: u32 = 0x0004_0000;

/// LINK's address selection, section 3.0 (page 37): `x'37FFFXX'`.
pub const LINK_ADDR: u32 = 0x037F_FF00;
pub const LINK_SIZE: u32 = 0x100;

/// TRACEBIGRAM, sections 2.0 and 3.0: `11 1nnn ...` leaves 23 bits free.
pub const TRACE_BIG_RAM_ADDR: u32 = 0x0380_0000;
pub const TRACE_BIG_RAM_SIZE: u32 = 0x0080_0000;

/// MADAM's AbortBits word, section 2.1 (page 11).
pub const ABORT_BITS_OFFSET: u32 = 0x20;

/// The size of the ROM's window.
///
/// The decode table's row is "x'3000000'  11 0000 nnnn nnnn nnnn nnnn nnzz
/// ROM" (page 6): six bits of the address are fixed and twenty are not, so
/// the window is one megabyte, and the next row begins one megabyte later
/// at the SlowBus. How much ROM is actually fitted is not settled by the
/// corpus.
pub const ROM_SIZE: u32 = 0x0010_0000;

/// The address ranges the document marks `*A`.
///
/// "As many as possible of the unused address ranges will be decoded so as
/// to generate an ABORT in the event of a CPU access. These addresses will
/// be identified in this specification with the symbol *A" (page 4).
///
/// Each entry is the first and the last address of the range. A CPU access
/// to one of them sets MADAM's "*A detect" bit and reaches no device.
pub const ABORT_RANGES: &[(u32, u32)] = &[
    // "x'0800' -> x'0FFF' *A  Not assigned" (page 20), inside MADAM's
    // window.
    (MADAM_ADDR + 0x0800, MADAM_ADDR + 0x0FFF),
    // "x'2000' -> x'FFFFF' *A  End of MADAM" (page 20).
    (MADAM_ADDR + 0x2000, MADAM_ADDR + 0xFFFFF),
    // "x'0C00' -> x'16FF' *A  reserved" (page 32), inside the CLIO's
    // window, above the expansion bus's documented cycle windows.
    (CLIO_ADDR + 0x0C00, CLIO_ADDR + 0x16FF),
    // "x'3410000' *A  RESERVED" (page 6), which section 2.4 restates: "CLIO
    // address range x'3410000' -> x'34FFFFF' is unused and reserved" (page
    // 22).
    (0x0341_0000, 0x034F_FFFF),
    // "x'3500000' *A  RESERVED" (page 6).
    (0x0350_0000, 0x035F_FFFF),
];

/// A device that answers CPU accesses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Device {
    /// The DRAM: the system memory at the bottom of the address space.
    Dram,
    /// The VRAM: the framebuffer memory.
    Vram,
    /// The ROM: the mask-programmed boot code.
    Rom,
    /// The SlowBus: the window the four slow-bus ranges sit in.
    SlowBus,
    /// The NVRAM: one of the SlowBus's four ranges, SLOW1.
    Nvram,
    /// The SPORT, which section 2.3 calls SVF: VRAM transfer operations.
    Sport,
    /// The MADAM: the memory controller, the cel engine and the OMA.
    Madam,
    /// The CLIO: the system controller.
    Clio,
    /// Other-1: the first of the two windows beside the CLIO's.
    Other1,
    /// Other-2: the second of the two windows beside the CLIO's.
    Other2,
    /// The UNCLE: the expansion device, which the document says is a WOODY.
    Uncle,
    /// The TRACE: the debug hardware.
    Trace,
    /// The SRAM.
    Sram,
    /// The debug LINK port and joystick selection (section 3.0).
    Link,
    /// The debug RAM selection at the top of the 26-bit range.
    TraceBigRam,
}

impl Device {
    /// Whether this device is one of the chips, rather than memory.
    ///
    /// The document distinguishes the hardware from the memory: MADAM's
    /// abort register has a bit for "USER access to hardware" (page 11) and
    /// the general overview says "DO NOT USE BYTE WRITES TO THE HARDWARE"
    /// (page 4), while a byte write to DRAM is an ordinary thing for a
    /// program to do.
    pub fn is_hardware(self) -> bool {
        //! Authority: Opera Hardware Addresses (1993-10-20), sections 1.0 and 2.1.
        // The document does not delimit HARDU/BITE's "hardware" category.
        // Choose every peripheral/debug selection, including debug RAM;
        // exclude the SDK's CPU DRAM, VRAM and ROM. A bus trace must settle it.
        !matches!(self, Device::Dram | Device::Vram | Device::Rom)
    }
}

impl fmt::Display for Device {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        //! Authority: Opera Hardware Addresses (1993-10-20), sections 2.0 and 3.0;
        //! 3DO SDK hardware_addrs.h, device names.
        let name = match self {
            Device::Dram => "DRAM",
            Device::Vram => "VRAM",
            Device::Rom => "ROM",
            Device::SlowBus => "SLOWBUS",
            Device::Nvram => "NVRAM",
            Device::Sport => "SPORT",
            Device::Madam => "MADAM",
            Device::Clio => "CLIO",
            Device::Other1 => "Other-1",
            Device::Other2 => "Other-2",
            Device::Uncle => "UNCLE",
            Device::Trace => "TRACE",
            Device::Sram => "SRAM",
            Device::Link => "LINK",
            Device::TraceBigRam => "TRACEBIGRAM",
        };
        f.write_str(name)
    }
}

/// A window of the system address space: the device that answers it, where
/// it starts, and how much of the space it covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Window {
    /// The device that answers addresses in this window.
    pub device: Device,
    /// The first address of the window.
    pub base: u32,
    /// The size of the window in bytes.
    pub size: u32,
}

impl Window {
    /// Whether `address` falls in this window.
    pub fn contains(&self, address: u32) -> bool {
        //! Authority: Opera Hardware Addresses (1993-10-20), section 2.0, range membership.
        address.wrapping_sub(self.base) < self.size
    }
}

/// The device that answers an address, and the offset within its window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Resolution {
    /// The device that answers the address.
    pub device: Device,
    /// The offset of the address within the device's window.
    pub offset: u32,
}

/// The memory map of one machine: which device answers which address.
///
/// The map is the document's decode table and the SDK's window list, and
/// nothing else. It says where each window is and which device answers it;
/// it says nothing about what a device does when it is answered, and
/// nothing about how an access behaves. That is the map's neighbour, the
/// bus.
///
/// The two documents the map is built from do not agree about one thing,
/// and the map has to choose. The SDK header puts VRAM at 0x00200000; the
/// decode table's RAM row is "x'0000000'  00 0000 nnnn nnnn nnnn nnnn nnzz
/// RAM" (page 6), whose fixed bits (A25:A20 = 000000) do not reach that
/// address. The map follows the SDK header, because the header is the SDK's
/// own statement of where the windows are, and because the two documents
/// cannot both be right: MADAM's system-bits register says the DRAM can be
/// "1, 4, or 16 meg" in each of two sets (page 8), which does not fit
/// inside the decode table's one-megabyte RAM row either. A hardware trace
/// or a RAM-decode specification would settle the layout. Larger DRAM
/// configurations are rejected until their placement is established.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryMap {
    /// The windows, in the order they are searched.
    windows: Vec<Window>,
    /// Which window answers each aligned page of the address space, so a
    /// resolution is one index instead of a walk along `windows`. Purely a
    /// restatement of the same search: it is built by filling each page
    /// with the first window that contains it, in the order the walk would
    /// have found them, and it is only built when every window is a whole
    /// number of pages. When it is absent the walk is used, so the answer
    /// is the same either way.
    pages: Option<Box<[u8]>>,
}

/// The granularity of the page index. Every window the corpus places is a
/// multiple of the smallest of them, the 16 KiB CLIO group.
const PAGE_SHIFT: u32 = 14;
const PAGE_COUNT: usize = (ADDRESS_SPACE_SIZE >> PAGE_SHIFT) as usize;
/// No window answers this page.
const NO_WINDOW: u8 = u8::MAX;
/// This page holds a window boundary, so it has to be walked.
const WALK_PAGE: u8 = u8::MAX - 1;

impl MemoryMap {
    /// A map for a machine with `dram_bytes` of DRAM and `vram_bytes` of
    /// VRAM.
    ///
    /// The corpus fixes the bases of both windows (the SDK header) and the
    /// sizes the hardware can have. RED/GREEN permit empty DRAM sets and
    /// 1 MiB sets (pages 9-10); VRAM has a mandatory 1 MiB set and an
    /// optional second set. The fitted configuration is a caller choice.
    ///
    /// The VRAM keeps its base whatever the DRAM's size is. A machine with
    /// more than two megabytes of DRAM therefore has memory the map cannot
    /// place, because the corpus says the VRAM is at 0x00200000 and does not
    /// say where a larger DRAM puts it. Such configurations panic, as do
    /// sizes not expressible by the documented sets in this fixed layout.
    pub fn new(dram_bytes: u32, vram_bytes: u32) -> Self {
        //! Authority: Opera Hardware Addresses (1993-10-20), sections 2.0-2.4 and 3.0;
        //! 3DO SDK hardware_addrs.h, base addresses.
        assert!(
            matches!(dram_bytes, 0 | 0x0010_0000 | 0x0020_0000),
            "DRAM must fit below the SDK VRAM base in documented 1 MiB sets"
        );
        assert!(
            matches!(vram_bytes, 0x0010_0000 | 0x0020_0000),
            "VRAM must contain one or two documented 1 MiB sets"
        );
        // Disjoint leaf selections: SLOW1 is NVRAM; the other three
        // selections reach the SlowBus backend with offsets from SLOWBUS_ADDR.
        let windows = vec![
            Window {
                device: Device::Dram,
                base: DRAM_ADDR,
                size: dram_bytes,
            },
            Window {
                device: Device::Vram,
                base: VRAM_ADDR,
                size: vram_bytes,
            },
            Window {
                device: Device::Rom,
                base: ROM_ADDR,
                size: ROM_SIZE,
            },
            Window {
                device: Device::Nvram,
                base: NVRAM_ADDR,
                size: SLOWBUS_RANGE_SIZE,
            },
            Window {
                device: Device::SlowBus,
                base: SLOWBUS_ADDR,
                size: SLOWBUS_RANGE_SIZE,
            },
            Window {
                device: Device::SlowBus,
                base: SLOWBUS_ADDR + 2 * SLOWBUS_RANGE_SIZE,
                size: SLOWBUS_RANGE_SIZE,
            },
            Window {
                device: Device::SlowBus,
                base: SLOWBUS_ADDR + 3 * SLOWBUS_RANGE_SIZE,
                size: SLOWBUS_RANGE_SIZE,
            },
            Window {
                device: Device::Sport,
                base: SPORT_ADDR,
                size: SPORT_SIZE,
            },
            Window {
                device: Device::Madam,
                base: MADAM_ADDR,
                size: MADAM_SIZE,
            },
            Window {
                device: Device::Clio,
                base: CLIO_ADDR,
                size: CLIO_GROUP_SIZE,
            },
            Window {
                device: Device::Other1,
                base: OTHER1_ADDR,
                size: CLIO_GROUP_SIZE,
            },
            Window {
                device: Device::Other2,
                base: OTHER2_ADDR,
                size: CLIO_GROUP_SIZE,
            },
            Window {
                device: Device::Uncle,
                base: UNCLE_ADDR,
                size: CLIO_GROUP_SIZE,
            },
            Window {
                device: Device::Trace,
                base: TRACE_ADDR,
                size: TRACE_SIZE,
            },
            Window {
                device: Device::Sram,
                base: SRAM_ADDR,
                size: SRAM_SIZE,
            },
            Window {
                device: Device::Link,
                base: LINK_ADDR,
                size: LINK_SIZE,
            },
            Window {
                device: Device::TraceBigRam,
                base: TRACE_BIG_RAM_ADDR,
                size: TRACE_BIG_RAM_SIZE,
            },
        ];
        let pages = Self::page_index(&windows);
        MemoryMap { windows, pages }
    }

    /// Build the page index: for each page, the window that answers every
    /// address in it. A page with a window boundary inside it has no single
    /// answer, so it is marked to be walked instead; one window in the
    /// documented map (the 256-byte link port) is smaller than a page.
    fn page_index(windows: &[Window]) -> Option<Box<[u8]>> {
        if windows.len() >= usize::from(WALK_PAGE) {
            return None;
        }
        let page = 1u32 << PAGE_SHIFT;
        let mut index = vec![NO_WINDOW; PAGE_COUNT].into_boxed_slice();
        let mut boundary = vec![false; PAGE_COUNT];
        for window in windows {
            for edge in [window.base, window.base.saturating_add(window.size)] {
                if edge % page != 0 && edge < ADDRESS_SPACE_SIZE {
                    boundary[(edge >> PAGE_SHIFT) as usize] = true;
                }
            }
        }
        for (number, slot) in index.iter_mut().enumerate() {
            if boundary[number] {
                *slot = WALK_PAGE;
                continue;
            }
            // No boundary inside the page, so its first address speaks for
            // all of them: the same first-match walk, done once.
            let base = (number as u32) << PAGE_SHIFT;
            if let Some(found) = windows.iter().position(|w| w.contains(base)) {
                *slot = found as u8;
            }
        }
        Some(index)
    }

    /// Disjoint leaf windows. The SlowBus parent is split around NVRAM.
    pub fn windows(&self) -> &[Window] {
        //! Authority: Opera Hardware Addresses (1993-10-20), sections 2.0 and 2.2.
        &self.windows
    }

    /// The window of one device, if the map has one. SlowBus returns its
    /// complete parent aperture, including the NVRAM child selection.
    pub fn window(&self, device: Device) -> Option<Window> {
        //! Authority: Opera Hardware Addresses (1993-10-20), sections 2.0 and 2.2.
        if device == Device::SlowBus {
            return Some(Window {
                device,
                base: SLOWBUS_ADDR,
                size: SLOWBUS_SIZE,
            });
        }
        self.windows.iter().copied().find(|w| w.device == device)
    }

    /// Resolve an address: the device that answers it, and the offset
    /// within that device's window.
    ///
    /// The two low bits of a hardware address are never available to the
    /// decoders (page 4), so they are masked off rather than rejected.
    /// Memory byte offsets are retained for the backend's byte accesses.
    ///
    /// An address in no window resolves to nothing. The document's decode
    /// does not cover every address -- the region between the VRAM and the
    /// ROM is in none of its rows -- and an address there selects no
    /// device.
    pub fn resolve(&self, address: u32) -> Option<Resolution> {
        //! Authority: Opera Hardware Addresses (1993-10-20), sections 1.0, 2.0 and 3.0.
        if address >= ADDRESS_SPACE_SIZE {
            return None;
        }
        if let Some(pages) = &self.pages {
            let number = pages[(address >> PAGE_SHIFT) as usize];
            if number == NO_WINDOW {
                return None;
            }
            if number != WALK_PAGE {
                return Some(self.placed(&self.windows[usize::from(number)], address));
            }
        }
        for window in &self.windows {
            if window.contains(address) {
                return Some(self.placed(window, address));
            }
        }
        None
    }

    /// Where `address` lands in `window`, which both resolutions share so
    /// the index cannot drift from the walk.
    fn placed(&self, window: &Window, address: u32) -> Resolution {
        //! Authority: Opera Hardware Addresses (1993-10-20), sections 1.0, 2.0 and 3.0.
        let base = if window.device == Device::SlowBus {
            SLOWBUS_ADDR
        } else {
            window.base
        };
        let offset = address - base;
        Resolution {
            device: window.device,
            // Hardware selectors do not receive A1:A0 (p.4).
            // Preserve memory byte addresses for the backend.
            offset: if window.device.is_hardware() {
                offset & !3
            } else {
                offset
            },
        }
    }

    /// Whether an address is in one of the ranges the document marks `*A`.
    ///
    /// Those ranges are decoded so that a CPU access to one generates an
    /// ABORT (page 4).
    pub fn is_abort_range(&self, address: u32) -> bool {
        //! Authority: Opera Hardware Addresses (1993-10-20), sections 1.0, 2.0, 2.1 and 2.4.
        if !(MADAM_ADDR + 0x0800..=0x035F_FFFF).contains(&address) {
            return false;
        }
        ABORT_RANGES
            .iter()
            .any(|(first, last)| address >= *first && address <= *last)
    }
}

impl Default for MemoryMap {
    /// A map with the memory sizes MADAM's system-bits register describes
    /// for a machine with one VRAM set and two one-megabyte DRAM sets.
    ///
    /// The corpus describes two DRAM sets and one or two VRAM sets
    /// (pages 8-10). It does not say which a given machine has. Two MiB
    /// DRAM and one MiB VRAM are an explicit default, not a claimed machine identity.
    fn default() -> Self {
        //! Authority: Opera Hardware Addresses (1993-10-20), section 2.1, RAM sets (pp.8-10).
        MemoryMap::new(2 * 1024 * 1024, 1024 * 1024)
    }
}

/// The width of a CPU access.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Width {
    /// A byte access.
    ///
    /// "The hardware at these addresses will only respond correctly to WORD
    /// accesses" (page 4), and "DO NOT USE BYTE WRITES TO THE HARDWARE"
    /// (page 4).
    Byte,
    /// A word access: the ARM60's natural unit.
    Word,
}

/// A CPU access, as the bus sees it.
///
/// The direction is not here: [`Bus::read`] and [`Bus::write`] are the two
/// directions, and each sets the rules that belong to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Access {
    /// The address the access is to.
    pub address: u32,
    /// How wide the access is.
    pub width: Width,
    /// Whether the CPU is in supervisor mode.
    ///
    /// MADAM's abort register has a bit for "USER access to hardware"
    /// (page 11), and the document notes of MADAM's revision register that
    /// "you must be in supervisor mode to write to this address" (page 8).
    pub supervisor: bool,
}

impl Access {
    /// A word access at `address`, in supervisor mode.
    pub fn word(address: u32) -> Access {
        //! Authority: Opera Hardware Addresses (1993-10-20), sections 1.0 and 2.1.
        Access {
            address,
            width: Width::Word,
            supervisor: true,
        }
    }

    /// A word access at `address`, in user mode.
    pub fn user_word(address: u32) -> Access {
        //! Authority: Opera Hardware Addresses (1993-10-20), sections 1.0 and 2.1.
        Access {
            address,
            width: Width::Word,
            supervisor: false,
        }
    }
}

/// An abort condition, named as MADAM's abort register names it.
///
/// The register is `AbortBits` at MADAM + x'0020': "The place to read the
/// ABORT status bits. It is cleared with a write event." (page 11).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Abort {
    /// Bit 1, `ROMW`: "ROM write". A write into the ROM window.
    RomWrite,
    /// Bit 2, `CLIOT`: CLIO bus timeout, e.g. a DIPIR-protected expansion
    /// cycle that never completes.
    Cliot,
    /// Bit 3, `HARDU`: "USER access to hardware". A user-mode access to one
    /// of the chips.
    UserAccess,
    /// Bit 7, `R26E`: "Out of 26 bit address range".
    OutOfRange,
    /// Bit 9, `BITE`: "Byte Write to Hardware".
    ByteWrite,
    /// Bit 10, `BADDEC`: "*A detect". The address is in a range the document
    /// marks `*A`.
    BadDecode,
    /// Bit 12, `BWACC`: "Byte address, Word access".
    ByteAddress,
}

impl Abort {
    /// The bit this abort sets in MADAM's `AbortBits` register.
    pub fn bit(self) -> u32 {
        //! Authority: Opera Hardware Addresses (1993-10-20), section 2.1, AbortBits (p.11).
        match self {
            Abort::RomWrite => 1,
            Abort::Cliot => 2,
            Abort::UserAccess => 3,
            Abort::OutOfRange => 7,
            Abort::ByteWrite => 9,
            Abort::BadDecode => 10,
            Abort::ByteAddress => 12,
        }
    }

    /// The name the document gives the bit.
    pub fn name(self) -> &'static str {
        //! Authority: Opera Hardware Addresses (1993-10-20), section 2.1, AbortBits (p.11).
        match self {
            Abort::RomWrite => "ROMW",
            Abort::Cliot => "CLIOT",
            Abort::UserAccess => "HARDU",
            Abort::OutOfRange => "R26E",
            Abort::ByteWrite => "BITE",
            Abort::BadDecode => "BADDEC",
            Abort::ByteAddress => "BWACC",
        }
    }
}

impl fmt::Display for Abort {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        //! Authority: Opera Hardware Addresses (1993-10-20), section 2.1, AbortBits (p.11).
        write!(f, "{} ({})", self.name(), self.bit())
    }
}

/// What the bus did with an access.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The access reached a device.
    Delivered {
        /// The device that answered.
        device: Device,
        /// The offset within the device's window.
        offset: u32,
    },
    /// The access was aborted, and reached nothing.
    Aborted(Abort),
    /// The address is in no window and in no `*A` range. The decode selects
    /// no device, so nothing answers the access.
    Unmapped,
}

/// The result of a bus access.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Response {
    /// What the bus did with the access.
    pub outcome: Outcome,
    /// The word the access produced.
    ///
    /// A read of a device gives the device's word. A read that reached no
    /// device deliberately gives zero; the no-responder case is not
    /// explicitly settled by the full-data-driving rule (page 4).
    /// A write gives zero as a host API placeholder, not hardware readback.
    pub data: u32,
}

/// The devices a bus access can reach.
///
/// The bus owns the path; the devices own their contents. This trait is the
/// seam between them: the core implements it over the whole machine.
pub trait Devices {
    /// Read at a byte offset. Byte results occupy the low eight bits.
    /// Register masks and semantics belong to the device. SlowBus offsets
    /// retain their four-byte spacing; NVRAM offsets start at NVRAM_ADDR.
    fn read(&mut self, device: Device, offset: u32, width: Width) -> u32;
    /// Write at a byte offset; a byte value occupies the low eight bits.
    fn write(&mut self, device: Device, offset: u32, width: Width, value: u32);
}

/// The bus: the path a CPU access takes to a device.
///
/// The bus holds no map of its own: it asks the [`MemoryMap`] where an
/// address goes, and applies the rules the document states about the access
/// itself. What it owns is the abort register, because that is where the
/// document says the aborts are read from (page 11).
///
/// Transactions are independent. Section 1.0's 64-word hardware page
/// breaks cannot hide a bad decode here: every address is decoded afresh.
/// Burst sequencing, SLTIME delays and timeout generation require a
/// timing model and are outside this functional access path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bus {
    /// The map: where addresses go.
    map: MemoryMap,
    /// MADAM's `AbortBits` register: the aborts that have happened.
    abort_bits: u32,
    abort_counts: crate::counters::Aborts,
}

impl Bus {
    /// A bus over `map`.
    pub fn new(map: MemoryMap) -> Self {
        //! Authority: Opera Hardware Addresses (1993-10-20), section 2.1, AbortBits (p.11).
        Bus {
            map,
            abort_bits: 0,
            abort_counts: crate::counters::Aborts::default(),
        }
    }

    /// The map this bus routes over.
    pub fn map(&self) -> &MemoryMap {
        //! Authority: Opera Hardware Addresses (1993-10-20), section 2.0.
        &self.map
    }

    /// MADAM's `AbortBits` register: the aborts that have happened.
    ///
    /// The register is at MADAM + x'0020' (page 11). The document says it
    /// "is cleared with a write event". CPU accesses use [`Bus::read`]
    /// and [`Bus::write`]; this accessor is for host inspection.
    /// Bus aborts counted by kind, for a host reporting what the machine
    /// refused. Diagnostic only; nothing emulated reads it.
    pub fn abort_counts(&self) -> crate::counters::Aborts {
        self.abort_counts
    }

    pub fn abort_bits(&self) -> u32 {
        //! Authority: Opera Hardware Addresses (1993-10-20), section 2.1, AbortBits (p.11).
        self.abort_bits
    }

    /// Clear MADAM's `AbortBits` register.
    ///
    /// "The place to read the ABORT status bits. It is cleared with a write
    /// event." (page 11). The document also says the register is "write
    /// once", which it does not explain; a hardware trace would have to
    /// show what a write to it does to the bits.
    pub fn clear_abort_bits(&mut self) {
        //! Authority: Opera Hardware Addresses (1993-10-20), section 2.1, AbortBits (p.11).
        // "Write once" is not explained. Choose clear on every successful
        // write, regardless of its value; retain faults until that write.
        self.abort_bits = 0;
    }

    /// Record an abort and report it.
    pub(crate) fn abort(&mut self, abort: Abort) -> Outcome {
        //! Authority: Opera Hardware Addresses (1993-10-20), section 2.1, AbortBits (p.11).
        // Fault accumulation versus first-fault capture is unspecified.
        // Choose sticky OR accumulation until software clears the word.
        self.abort_bits |= 1 << abort.bit();
        let counts = &mut self.abort_counts;
        match abort {
            Abort::RomWrite => counts.rom_write += 1,
            Abort::Cliot => counts.cliot += 1,
            Abort::UserAccess => counts.user_access += 1,
            Abort::OutOfRange => counts.out_of_range += 1,
            Abort::ByteWrite => counts.byte_write += 1,
            Abort::BadDecode => counts.bad_decode += 1,
            Abort::ByteAddress => counts.byte_address += 1,
        }
        Outcome::Aborted(abort)
    }

    /// Where an access goes.
    ///
    /// The rules, in the order they are applied:
    ///
    /// 1. An address outside the 26-bit system address space is out of
    ///    range (page 11).
    /// 2. An address in one of the ranges the document marks `*A` aborts
    ///    (page 4).
    /// 3. An address in no window reaches nothing.
    /// 4. A write into the ROM window aborts (page 11, "ROM write").
    /// 5. A user-mode access to one of the chips aborts (page 11, "USER
    ///    access to hardware").
    /// 6. A byte write to one of the chips aborts (page 4, "DO NOT USE BYTE
    ///    WRITES TO THE HARDWARE"; page 11, "Byte Write to Hardware").
    /// 7. A word access to an address that is not word aligned aborts
    ///    (page 11, "Byte address, Word access").
    ///
    /// The order is this project's choice: the document names the abort
    /// bits but does not say which one wins when more than one applies.
    fn route(&mut self, access: Access, write: bool) -> Outcome {
        //! Authority: Opera Hardware Addresses (1993-10-20), sections 1.0 and 2.1 (p.11).
        if access.address >= ADDRESS_SPACE_SIZE {
            return self.abort(Abort::OutOfRange);
        }

        if self.map.is_abort_range(access.address) {
            return self.abort(Abort::BadDecode);
        }

        let Some(resolution) = self.map.resolve(access.address) else {
            return Outcome::Unmapped;
        };

        if write && resolution.device == Device::Rom {
            return self.abort(Abort::RomWrite);
        }

        if !access.supervisor && resolution.device.is_hardware() {
            return self.abort(Abort::UserAccess);
        }

        if write && access.width == Width::Byte && resolution.device.is_hardware() {
            return self.abort(Abort::ByteWrite);
        }

        if access.width == Width::Word && access.address & 3 != 0 {
            return self.abort(Abort::ByteAddress);
        }

        Outcome::Delivered {
            device: resolution.device,
            offset: resolution.offset,
        }
    }

    /// The path a read takes.
    ///
    /// The word the access produced is in [`Response::data`], and what the
    /// bus did with the access is in [`Response::outcome`].
    pub fn read<D: Devices>(&mut self, access: Access, devices: &mut D) -> Response {
        //! Authority: Opera Hardware Addresses (1993-10-20), sections 1.0, 2.1 and 2.2.
        let outcome = self.route(access, false);
        let data = match outcome {
            Outcome::Delivered {
                device: Device::Madam,
                offset: ABORT_BITS_OFFSET,
            } => self.abort_bits,
            Outcome::Delivered { device, offset } => devices.read(device, offset, access.width),
            // Full data driving (p.4) does not explicitly define a cycle
            // without a responder. Choose zero, with no invented abort.
            _ => 0,
        };
        // Only the low eight bits of SlowBus data are usable (p.21).
        // Byte hardware reads are unspecified; choose to forward them
        // with their width and aligned selector, then zero-extend.
        let data = if access.width == Width::Byte
            || matches!(
                outcome,
                Outcome::Delivered {
                    device: Device::SlowBus | Device::Nvram,
                    ..
                }
            ) {
            data & 0xFF
        } else {
            data
        };
        Response { outcome, data }
    }

    /// The path a write takes.
    pub fn write<D: Devices>(&mut self, access: Access, value: u32, devices: &mut D) -> Response {
        //! Authority: Opera Hardware Addresses (1993-10-20), sections 1.0, 2.1 and 2.2.
        let outcome = self.route(access, true);
        if let Outcome::Delivered { device, offset } = outcome {
            if device == Device::Madam && offset == ABORT_BITS_OFFSET {
                self.clear_abort_bits();
            } else {
                let value = if access.width == Width::Byte
                    || matches!(device, Device::SlowBus | Device::Nvram)
                {
                    value & 0xFF
                } else {
                    value
                };
                devices.write(device, offset, access.width, value);
            }
        }
        Response { outcome, data: 0 }
    }
}

impl Default for Bus {
    fn default() -> Self {
        //! Authority: Opera Hardware Addresses (1993-10-20), section 2.1, RAM sets and AbortBits.
        Bus::new(MemoryMap::default())
    }
}

#[cfg(test)]
mod map {
    use super::*;

    /// The SDK's own address header.
    fn sdk_header() -> String {
        let header = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../corpus/sdk/hardware_addrs.h");
        std::fs::read_to_string(&header).unwrap_or_else(|e| panic!("{}: {e}", header.display()))
    }

    /// The value the SDK header gives a name.
    fn header_value(text: &str, name: &str) -> u32 {
        let define = text
            .lines()
            .find_map(|line| line.trim().strip_prefix(&format!("#define {name}")))
            .unwrap_or_else(|| panic!("no {name} in the header"))
            .trim();
        let value = define
            .strip_prefix("0x")
            .unwrap_or_else(|| panic!("{name} is {define:?}, not a hexadecimal constant"));
        u32::from_str_radix(value, 16).unwrap_or_else(|e| panic!("{name} is {define:?}: {e}"))
    }

    fn map() -> MemoryMap {
        MemoryMap::new(2 * 1024 * 1024, 1024 * 1024)
    }

    #[test]
    fn the_page_index_answers_exactly_what_the_window_walk_answers() {
        //! The index is an optimisation and must not be able to change a
        //! single answer. Both resolutions are compared across the whole
        //! address space, at the edge of every window and either side of
        //! it, for each documented memory configuration.
        for (dram, vram) in [
            (0x0020_0000u32, 0x0010_0000u32),
            (0x0020_0000, 0x0020_0000),
            (0x0010_0000, 0x0010_0000),
            (0, 0x0010_0000),
        ] {
            let map = MemoryMap::new(dram, vram);
            assert!(
                map.pages.is_some(),
                "every documented window is a whole number of pages"
            );
            let walk = MemoryMap {
                windows: map.windows.clone(),
                pages: None,
            };

            let mut addresses: Vec<u32> =
                (0..ADDRESS_SPACE_SIZE).step_by(1 << PAGE_SHIFT).collect();
            for window in map.windows() {
                for edge in [window.base, window.base + window.size] {
                    for delta in [-4i64, -1, 0, 1, 3, 4] {
                        let at = i64::from(edge) + delta;
                        if (0..i64::from(ADDRESS_SPACE_SIZE)).contains(&at) {
                            addresses.push(at as u32);
                        }
                    }
                }
            }
            addresses.push(ADDRESS_SPACE_SIZE - 1);

            for address in addresses {
                assert_eq!(
                    map.resolve(address),
                    walk.resolve(address),
                    "dram {dram:#x} vram {vram:#x} disagree at {address:#010x}"
                );
            }
        }
    }

    #[test]
    fn the_windows_are_where_the_sdk_header_says() {
        // The bases in this file are transcriptions of
        // corpus/sdk/hardware_addrs.h, and this is the test that keeps the
        // transcription honest.
        let text = sdk_header();
        for (name, constant) in [
            ("DRAM_ADDR", DRAM_ADDR),
            ("VRAM_ADDR", VRAM_ADDR),
            ("ROM_ADDR", ROM_ADDR),
            ("SLOWBUS_ADDR", SLOWBUS_ADDR),
            ("NVRAM_ADDR", NVRAM_ADDR),
            ("SPORT_ADDR", SPORT_ADDR),
            ("MADAM_ADDR", MADAM_ADDR),
            ("CLIO_ADDR", CLIO_ADDR),
            ("UNCLE_ADDR", UNCLE_ADDR),
            ("TRACE_ADDR", TRACE_ADDR),
            ("SRAM_ADDR", SRAM_ADDR),
        ] {
            assert_eq!(
                header_value(&text, name),
                constant,
                "{name} does not match the header"
            );
        }
    }

    #[test]
    fn the_other_two_windows_are_where_the_decode_table_says() {
        // "x'3404000'  11 0100 0000 01nn nnnn nnnn nnzz  Other-1" and
        // "x'3408000'  11 0100 0000 10nn nnnn nnnn nnzz  Other-2"
        // (page 6).
        assert_eq!(OTHER1_ADDR, 0x0340_4000);
        assert_eq!(OTHER2_ADDR, 0x0340_8000);
        assert_eq!(UNCLE_ADDR, 0x0340_C000);
    }

    #[test]
    fn an_address_resolves_to_the_device_that_answers_it() {
        let map = map();
        // The SDK-based fitted DRAM continues beyond p.6's literal 1 MiB row.
        assert_eq!(
            map.resolve(0x0010_0000),
            Some(Resolution {
                device: Device::Dram,
                offset: 0x0010_0000,
            })
        );
        // Decode widths from sections 2.0/2.2/2.4 and section 3.0's
        // more specific TRACE/SRAM/LINK layout. Literal endpoints keep
        // this independent of the implementation's size constants.
        for (base, last, device, last_offset) in [
            (0x0000_0000, 0x001F_FFFC, Device::Dram, 0x001F_FFFC),
            (0x0020_0000, 0x002F_FFFC, Device::Vram, 0x000F_FFFC),
            (0x0300_0000, 0x030F_FFFC, Device::Rom, 0x000F_FFFC),
            (0x0310_0000, 0x0313_FFFC, Device::SlowBus, 0x0003_FFFC),
            (0x0314_0000, 0x0317_FFFC, Device::Nvram, 0x0003_FFFC),
            (0x0318_0000, 0x031B_FFFC, Device::SlowBus, 0x000B_FFFC),
            (0x031C_0000, 0x031F_FFFC, Device::SlowBus, 0x000F_FFFC),
            (0x0320_0000, 0x032F_FFFC, Device::Sport, 0x000F_FFFC),
            (0x0330_0000, 0x033F_FFFC, Device::Madam, 0x000F_FFFC),
            (0x0340_0000, 0x0340_3FFC, Device::Clio, 0x3FFC),
            (0x0340_4000, 0x0340_7FFC, Device::Other1, 0x3FFC),
            (0x0340_8000, 0x0340_BFFC, Device::Other2, 0x3FFC),
            (0x0340_C000, 0x0340_FFFC, Device::Uncle, 0x3FFC),
            (0x0360_0000, 0x036F_FFFC, Device::Trace, 0x000F_FFFC),
            (0x0370_0000, 0x0373_FFFC, Device::Sram, 0x0003_FFFC),
            (0x037F_FF00, 0x037F_FFFC, Device::Link, 0xFC),
            (0x0380_0000, 0x03FF_FFFC, Device::TraceBigRam, 0x007F_FFFC),
        ] {
            let first_offset = match base {
                0x0318_0000 => 0x0008_0000,
                0x031C_0000 => 0x000C_0000,
                _ => 0,
            };
            assert_eq!(
                map.resolve(base),
                Some(Resolution {
                    device,
                    offset: first_offset
                })
            );
            assert_eq!(
                map.resolve(last),
                Some(Resolution {
                    device,
                    offset: last_offset
                })
            );
        }
    }

    #[test]
    fn the_windows_do_not_overlap() {
        let map = map();
        let mut windows = map.windows().to_vec();
        windows.sort_by_key(|w| w.base);
        for pair in windows.windows(2) {
            let (first, second) = (pair[0], pair[1]);
            assert!(
                first.base + first.size <= second.base,
                "{} and {} overlap",
                first.device,
                second.device
            );
        }
    }

    #[test]
    fn the_clio_group_is_four_windows_of_sixteen_kilobytes() {
        // The decode table gives each of the four a pair of address lines,
        // A15 and A14 (pages 6 and 22), so each is sixteen kilobytes and they
        // follow one another.
        let map = map();
        for (device, base) in [
            (Device::Clio, CLIO_ADDR),
            (Device::Other1, OTHER1_ADDR),
            (Device::Other2, OTHER2_ADDR),
            (Device::Uncle, UNCLE_ADDR),
        ] {
            let window = map.window(device).expect("the device has a window");
            assert_eq!(window.base, base);
            assert_eq!(window.size, 0x4000);
        }
        assert_eq!(UNCLE_ADDR, CLIO_ADDR + 3 * 0x4000);
    }

    #[test]
    fn the_slowbus_is_four_ranges_and_the_nvram_is_one_of_them() {
        // "4 ranges, 1/4 MB each", "SLOW0 Brooktree", "SLOW1 NVRAM",
        // "SLOW2 Additional expansion", "SLOW3 Unique ID device" (page 21).
        let map = map();
        let slowbus = map
            .window(Device::SlowBus)
            .expect("the SlowBus has a window");
        assert_eq!(slowbus.size, 4 * SLOWBUS_RANGE_SIZE);
        let nvram = map.window(Device::Nvram).expect("the NVRAM has a window");
        assert_eq!(nvram.base, SLOWBUS_ADDR + SLOWBUS_RANGE_SIZE);
        assert_eq!(nvram.size, SLOWBUS_RANGE_SIZE);
    }

    #[test]
    fn the_low_two_bits_of_an_address_are_not_decoded() {
        // "These bottom 2 address bits are never available to the address
        // decoders" (page 4).
        let map = map();
        assert_eq!(
            map.resolve(CLIO_ADDR + 2),
            Some(Resolution {
                device: Device::Clio,
                offset: 0
            })
        );
        assert_eq!(
            map.resolve(CLIO_ADDR + 3),
            Some(Resolution {
                device: Device::Clio,
                offset: 0
            })
        );
    }

    #[test]
    fn an_address_in_no_window_resolves_to_nothing() {
        let map = map();
        // Between the VRAM and the ROM the decode table has no row.
        assert_eq!(map.resolve(0x0250_0000), None);
        // Section 3.0 specifies only 256 KiB of fitted SRAM. No mirror
        // or responder is specified between it and LINK; choose unmapped.
        assert_eq!(map.resolve(0x0374_0000), None);
        assert_eq!(map.resolve(0x037F_FEFC), None);
        assert_eq!(map.resolve(0x0400_0000), None);
    }

    #[test]
    fn the_abort_ranges_are_the_ones_the_document_marks() {
        let map = map();
        // MADAM: "x'0800' -> x'0FFF' *A  Not assigned" and "x'2000' ->
        // x'FFFFF' *A  End of MADAM" (page 20).
        assert!(map.is_abort_range(MADAM_ADDR + 0x0800));
        assert!(map.is_abort_range(MADAM_ADDR + 0x0FFC));
        assert!(map.is_abort_range(MADAM_ADDR + 0x2000));
        assert!(map.is_abort_range(MADAM_ADDR + 0xFFFF));
        assert!(map.is_abort_range(MADAM_ADDR + 0x1_0000));
        assert!(map.is_abort_range(MADAM_ADDR + 0xF_FFFF));
        assert!(!map.is_abort_range(MADAM_ADDR + 0x1FFF));
        assert!(!map.is_abort_range(MADAM_ADDR + 0x10_0000));
        assert!(!map.is_abort_range(MADAM_ADDR + 0x07FC));
        assert!(!map.is_abort_range(MADAM_ADDR + 0x1000));
        // The CLIO: "x'0C00' -> x'16FF' *A  reserved" (page 32).
        assert!(map.is_abort_range(CLIO_ADDR + 0x0C00));
        assert!(map.is_abort_range(CLIO_ADDR + 0x16FC));
        assert!(!map.is_abort_range(CLIO_ADDR + 0x0BFC));
        assert!(!map.is_abort_range(CLIO_ADDR + 0x1700));
        // The reserved rows of the decode table (page 6) and section 2.4's
        // restatement of the first of them (page 22).
        assert!(map.is_abort_range(0x0341_0000));
        assert!(map.is_abort_range(0x034F_FFFC));
        assert!(map.is_abort_range(0x0350_0000));
        assert!(map.is_abort_range(0x035F_FFFC));
        assert!(!map.is_abort_range(0x0340_FFFC));
        assert!(!map.is_abort_range(0x0360_0000));
    }

    #[test]
    fn fitted_memory_cannot_overlap_the_sdk_windows() {
        for (dram, vram) in [(0, 0x10_0000), (0x10_0000, 0x20_0000)] {
            let map = MemoryMap::new(dram, vram);
            assert_eq!(map.window(Device::Dram).unwrap().size, dram);
            assert_eq!(map.window(Device::Vram).unwrap().size, vram);
            assert_eq!(map.resolve(VRAM_ADDR).unwrap().device, Device::Vram);
        }
        // Larger DRAM placement is unspecified with the SDK's fixed
        // VRAM base. Reject it rather than hiding VRAM or wrapping.
        for (dram, vram) in [
            (0x40_0000, 0x10_0000),
            (u32::MAX, 0x10_0000),
            (0, 0),
            (0, 0x30_0000),
        ] {
            assert!(std::panic::catch_unwind(|| MemoryMap::new(dram, vram)).is_err());
        }
    }
}

#[cfg(test)]
mod bus {
    use super::*;

    /// A stand-in for the machine: it records what it was asked to do.
    #[derive(Debug, Default)]
    struct Recorder {
        reads: Vec<(Device, u32, Width)>,
        writes: Vec<(Device, u32, Width, u32)>,
    }

    impl Devices for Recorder {
        fn read(&mut self, device: Device, offset: u32, width: Width) -> u32 {
            self.reads.push((device, offset, width));
            0xDEAD_BEEF
        }

        fn write(&mut self, device: Device, offset: u32, width: Width, value: u32) {
            self.writes.push((device, offset, width, value));
        }
    }

    fn bus() -> Bus {
        Bus::new(MemoryMap::new(2 * 1024 * 1024, 1024 * 1024))
    }

    #[test]
    fn an_unmapped_access_aborts() {
        // "As many as possible of the unused address ranges will be decoded
        // so as to generate an ABORT in the event of a CPU access" (page 4),
        // and MADAM's "*A detect" bit is bit 10 (page 11).
        let mut bus = bus();
        let mut devices = Recorder::default();
        let response = bus.read(Access::word(CLIO_ADDR + 0x0C00), &mut devices);
        assert_eq!(response.outcome, Outcome::Aborted(Abort::BadDecode));
        assert_eq!(bus.abort_bits(), 1 << 10);
        assert!(devices.reads.is_empty());
        // Complete *A endpoints: pp.6/20/32. In particular, MADAM's
        // upper end is FFFFF, not FFFF. Neither direction reaches a device.
        for address in [
            0x0330_0800,
            0x0330_0FFC,
            0x0330_2000,
            0x0331_0000,
            0x033F_FFFC,
            0x0340_0C00,
            0x0340_16FC,
            0x0341_0000,
            0x034F_FFFC,
            0x0350_0000,
            0x035F_FFFC,
        ] {
            let response = bus.read(Access::word(address), &mut devices);
            assert_eq!(response.outcome, Outcome::Aborted(Abort::BadDecode));
            assert_eq!(response.data, 0);
            let response = bus.write(Access::word(address), u32::MAX, &mut devices);
            assert_eq!(response.outcome, Outcome::Aborted(Abort::BadDecode));
        }
        assert!(devices.reads.is_empty());
        assert!(devices.writes.is_empty());
    }

    #[test]
    fn a_read_reaches_the_device_the_map_names() {
        let mut bus = bus();
        let mut devices = Recorder::default();
        let response = bus.read(Access::word(CLIO_ADDR + 0x0030), &mut devices);
        assert_eq!(
            response.outcome,
            Outcome::Delivered {
                device: Device::Clio,
                offset: 0x0030
            }
        );
        assert_eq!(response.data, 0xDEAD_BEEF);
        assert_eq!(devices.reads, vec![(Device::Clio, 0x0030, Width::Word)]);
        assert_eq!(bus.abort_bits(), 0);
    }

    #[test]
    fn a_write_reaches_the_device_the_map_names() {
        let mut bus = bus();
        let mut devices = Recorder::default();
        let response = bus.write(Access::word(MADAM_ADDR + 0x000C), 0x1234, &mut devices);
        assert_eq!(
            response.outcome,
            Outcome::Delivered {
                device: Device::Madam,
                offset: 0x000C
            }
        );
        assert_eq!(
            devices.writes,
            vec![(Device::Madam, 0x000C, Width::Word, 0x1234)]
        );
    }

    #[test]
    fn an_address_outside_the_twenty_six_bits_aborts() {
        // "Out of 26 bit address range" (page 11), bit 7.
        let mut bus = bus();
        let mut devices = Recorder::default();
        assert_eq!(ADDRESS_SPACE_SIZE, 0x0400_0000);
        for address in [0x0400_0000, 0x0400_0030, 0x8000_0000, 0xFFFF_FFFF] {
            let response = bus.read(Access::word(address), &mut devices);
            assert_eq!(response.outcome, Outcome::Aborted(Abort::OutOfRange));
            let response = bus.write(Access::word(address), 1, &mut devices);
            assert_eq!(response.outcome, Outcome::Aborted(Abort::OutOfRange));
        }
        assert_eq!(bus.abort_bits(), 1 << 7);
        assert!(devices.reads.is_empty());
        assert!(devices.writes.is_empty());
        // The largest address inside the space is still inside it.
        let mut devices = Recorder::default();
        let response = bus.read(Access::word(ADDRESS_SPACE_SIZE - 4), &mut devices);
        assert_eq!(
            response.outcome,
            Outcome::Delivered {
                device: Device::TraceBigRam,
                offset: 0x007F_FFFC,
            }
        );
    }

    #[test]
    fn a_write_to_the_rom_aborts() {
        // MADAM's abort register has a bit for it: "ROM write" (page 11),
        // bit 1.
        let mut bus = bus();
        let mut devices = Recorder::default();
        let response = bus.write(Access::word(ROM_ADDR), 1, &mut devices);
        assert_eq!(response.outcome, Outcome::Aborted(Abort::RomWrite));
        assert_eq!(bus.abort_bits(), 1 << 1);
        assert!(devices.writes.is_empty());
        // A read of the ROM is fine.
        let mut devices = Recorder::default();
        let response = bus.read(Access::word(ROM_ADDR), &mut devices);
        assert!(matches!(
            response.outcome,
            Outcome::Delivered {
                device: Device::Rom,
                ..
            }
        ));
    }

    #[test]
    fn a_user_mode_access_to_hardware_aborts() {
        // "USER access to hardware" (page 11), bit 3.
        let mut bus = bus();
        let mut devices = Recorder::default();
        let response = bus.read(Access::user_word(CLIO_ADDR), &mut devices);
        assert_eq!(response.outcome, Outcome::Aborted(Abort::UserAccess));
        assert_eq!(bus.abort_bits(), 1 << 3);
        assert!(devices.reads.is_empty());
        // Memory is not hardware, so a user-mode access to it is fine.
        let mut devices = Recorder::default();
        let response = bus.read(Access::user_word(DRAM_ADDR), &mut devices);
        assert!(matches!(
            response.outcome,
            Outcome::Delivered {
                device: Device::Dram,
                ..
            }
        ));
    }

    #[test]
    fn a_byte_write_to_hardware_aborts() {
        // "DO NOT USE BYTE WRITES TO THE HARDWARE" (page 4) and MADAM's
        // "Byte Write to Hardware" bit (page 11), bit 9.
        let mut bus = bus();
        let mut devices = Recorder::default();
        let response = bus.write(
            Access {
                address: CLIO_ADDR,
                width: Width::Byte,
                supervisor: true,
            },
            1,
            &mut devices,
        );
        assert_eq!(response.outcome, Outcome::Aborted(Abort::ByteWrite));
        assert_eq!(bus.abort_bits(), 1 << 9);
        assert!(devices.writes.is_empty());
        // A byte write to memory is an ordinary thing to do.
        let mut devices = Recorder::default();
        let response = bus.write(
            Access {
                address: DRAM_ADDR,
                width: Width::Byte,
                supervisor: true,
            },
            1,
            &mut devices,
        );
        assert!(matches!(
            response.outcome,
            Outcome::Delivered {
                device: Device::Dram,
                ..
            }
        ));
    }

    #[test]
    fn a_word_access_to_a_byte_address_aborts() {
        // "Byte address, Word access" (page 11), bit 12.
        let mut bus = bus();
        let mut devices = Recorder::default();
        let response = bus.read(Access::word(CLIO_ADDR + 2), &mut devices);
        assert_eq!(response.outcome, Outcome::Aborted(Abort::ByteAddress));
        assert_eq!(bus.abort_bits(), 1 << 12);
        assert!(devices.reads.is_empty());
    }

    #[test]
    fn an_address_that_selects_no_device_reaches_nothing() {
        let mut bus = bus();
        let mut devices = Recorder::default();
        let response = bus.read(Access::word(0x0250_0000), &mut devices);
        assert_eq!(response.outcome, Outcome::Unmapped);
        assert_eq!(response.data, 0);
        assert!(devices.reads.is_empty());
        // Nothing was aborted: the decode simply selected no device.
        assert_eq!(bus.abort_bits(), 0);
    }

    #[test]
    fn the_abort_register_is_cleared_by_a_write() {
        // "The place to read the ABORT status bits. It is cleared with a
        // write event." (page 11).
        let mut bus = bus();
        let mut devices = Recorder::default();
        assert_eq!(
            bus.read(Access::word(MADAM_ADDR + 0x0020), &mut devices)
                .data,
            0
        );
        // Use an actual *A range, then exercise the CPU's MMIO path.
        // Both zero and nonzero writes clear all bits, not selected bits.
        for value in [0, 1] {
            bus.read(Access::word(CLIO_ADDR + 0x0C00), &mut devices);
            assert_eq!(bus.abort_bits(), 1 << 10);
            let status = bus.read(Access::word(MADAM_ADDR + 0x0020), &mut devices);
            assert_eq!(status.data, 1 << 10);
            // Reads do not clear the status word.
            assert_eq!(bus.abort_bits(), 1 << 10);
            let cleared = bus.write(Access::word(MADAM_ADDR + 0x0020), value, &mut devices);
            assert_eq!(
                cleared.outcome,
                Outcome::Delivered {
                    device: Device::Madam,
                    offset: 0x20
                }
            );
            assert_eq!(bus.abort_bits(), 0);
            assert_eq!(
                bus.read(Access::word(MADAM_ADDR + 0x0020), &mut devices)
                    .data,
                0
            );
        }
        assert!(devices.reads.is_empty());
        assert!(devices.writes.is_empty());
    }

    #[test]
    fn the_bus_uses_the_map_it_was_given() {
        let mut bus = bus();
        let mut devices = Recorder::default();
        let response = bus.read(Access::word(UNCLE_ADDR + 0x0C00), &mut devices);
        assert_eq!(
            response.outcome,
            Outcome::Delivered {
                device: Device::Uncle,
                offset: 0x0C00
            }
        );
        assert_eq!(
            bus.map().window(Device::Uncle).map(|w| w.base),
            Some(UNCLE_ADDR)
        );
    }

    #[test]
    fn slowbus_words_use_only_the_low_eight_data_bits() {
        // Section 2.2, p.21: four 1/4 MiB ranges, only 8 LSB usable;
        // section 1.0, p.4: undefined data bits must be driven to zero.
        let mut bus = bus();
        let mut devices = Recorder::default();
        for (address, device, offset) in [
            (0x0310_0004, Device::SlowBus, 4),
            (0x0314_0004, Device::Nvram, 4),
            (0x0318_0004, Device::SlowBus, 0x0008_0004),
            (0x031C_0004, Device::SlowBus, 0x000C_0004),
        ] {
            let response = bus.read(Access::word(address), &mut devices);
            assert_eq!(response.data, 0xEF);
            assert_eq!(devices.reads.last(), Some(&(device, offset, Width::Word)));
            bus.write(Access::word(address), 0xABCD_1234, &mut devices);
            assert_eq!(
                devices.writes.last(),
                Some(&(device, offset, Width::Word, 0x34))
            );
        }
        assert_eq!(bus.abort_bits(), 0);
    }

    #[test]
    fn memory_byte_accesses_preserve_the_byte_address_and_width() {
        // Host/backend contract: hardware-only zz masking must not lose
        // RAM byte selection. Endian conversion belongs to the backend.
        let mut bus = bus();
        let mut devices = Recorder::default();
        for offset in 0..4 {
            let access = Access {
                address: DRAM_ADDR + offset,
                width: Width::Byte,
                supervisor: false,
            };
            assert_eq!(bus.read(access, &mut devices).data, 0xEF);
            assert_eq!(
                devices.reads.last(),
                Some(&(Device::Dram, offset, Width::Byte))
            );
            bus.write(access, 0x1234, &mut devices);
            assert_eq!(
                devices.writes.last(),
                Some(&(Device::Dram, offset, Width::Byte, 0x34))
            );
        }
    }
}
