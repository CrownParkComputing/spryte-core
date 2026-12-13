// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0
//! Authority: Opera Hardware Addresses (1993-10-20), §2.1 pp.11–13,17;
//! Opera Hardware Specification (1993-08-18), §§3.5–3.5.3,3.6.4;
//! WO 94/10644, §6.2 pp.95–96 Eq.5, Table I, Table 1.4 note 1.
//!
//! Pure command, clip and address mechanics shared with machine/cel.rs.
//! That existing adapter owns fetch → unpack → raster::walk → PPMP → RAM;
//! this module neither duplicates its engine nor supplies a second list walker.

use super::ccb::Pointer;

/// REGCTL1's legal X/Y fields; reserved input bits are discarded by the adapter.
pub const CLIP_MASK: u32 = 0x07ff_07ff;

// Apply a command to retained traversal/status; return whether to run the list.
// Command data is meaningless and deliberately absent from this interface.
pub fn command(
    offset: u32,
    first: u32,
    next: &mut Option<u32>,
    status: &mut u32,
) -> Result<bool, &'static str> {
    //! Authority: Opera Hardware Addresses, §2.1 pp.11–12,17;
    //! Opera Hardware Specification, §3.6.4 (including start while already on).
    match offset {
        0x100 => {
            if *status & 0x10 != 0 {
                return Ok(false);
            }
            *next = Some(first);
            *status = (*status & !0x60) | 0x10;
            Ok(true)
        }
        0x104 => {
            *next = None;
            *status &= !0x70; // The SPRPAUS request survives a cold stop.
            Ok(false)
        }
        0x108 => {
            *status &= !0x20;
            Ok(*status & 0x10 != 0)
        }
        0x10c => {
            *status |= 0x80; // A one-shot request, even while off.
            Ok(false)
        }
        _ => Err("unknown cel command"),
    }
}

// Called after the current cel's last write; return whether to fetch another.
pub fn complete(status: &mut u32, finished: bool) -> bool {
    //! Authority: Opera Hardware Addresses, §2.1 p.12 (STATBITS 4–7);
    //! Opera Hardware Specification, §3.6.4 (completion before the next cel).
    // Functional scheduling choice: the adapter runs synchronously within
    // start/continue, with no DMA ticks. A timed trace would settle durations.
    *status |= 0x40;
    if finished {
        *status &= !0x10;
    }
    if *status & 0x80 != 0 {
        *status = (*status & !0x80) | 0x20;
        return false;
    }
    !finished
}

pub fn clip(word: u32) -> [u16; 2] {
    //! Authority: Opera Hardware Addresses, §2.1 p.13 (last legal X and Y).
    [(word & 0x7ff) as u16, ((word >> 16) & 0x7ff) as u16]
}

pub fn absolute(pointer: Pointer) -> Result<u32, &'static str> {
    //! Authority: WO 94/10644, Table 1.4 note 1, printed p.147.
    // Deprecated unit-less form: relative payloads need their own field
    // address; use `resolve`. Retained for API users that only pass absolute
    // pointers.
    match pointer {
        Pointer::Absolute(address) => Ok(address),
        Pointer::Relative(_) => Err("relative cel pointer needs its field address"),
    }
}

pub fn resolve(pointer: Pointer, field_address: u32) -> Result<u32, &'static str> {
    //! Authority: WO 94/10644, Table 1.4 note 1, printed p.147:
    //! "the word distance from the address in RAM that has the relative value
    //! in it to the address in RAM that is desired to be the new address MINUS
    //! FOUR. REL = Target - PC - 4".
    // The payload is a signed displacement measured from the word following
    // the pointer field itself: REL = 0 reaches the adjacent word, which is
    // the natural reading of a displacement minus one word ("MINUS FOUR"
    // bytes). Word-aligned byte units keep the twenty-four-bit payload on the
    // same scale as the absolute form, which spans the whole sixteen-megabyte
    // memory space as a byte address. The payload sign-extends from bit 23 so
    // lists can point backwards; the patents neither mention nor forbid
    // negative distances, and a forward-only list needs no sign bit at all.
    match pointer {
        Pointer::Absolute(address) => Ok(address),
        Pointer::Relative(payload) => {
            let displacement = (((payload << 8) as i32) >> 8) + 4;
            field_address
                .checked_add_signed(displacement)
                .ok_or("relative cel pointer outside address space")
        }
    }
}

pub fn control_modulo(word: u32, write: bool) -> Result<u32, &'static str> {
    //! Authority: Opera Hardware Addresses, §2.1 pp.12–13 (REGCTL0 groups);
    //! WO 94/10644, §6.2 Table I, printed p.96.
    // Follow the address map for BOTH groups, including G1=512 and G2=1024;
    // refuse its undefined G2 "x". Patent Table I differs and gives no bit map.
    // A revision-specific selector map/trace would settle those differences.
    let bits = (word >> if write { 8 } else { 0 }) & 0xff;
    if (bits & 15).count_ones() > 1 || (bits & 0xf0).count_ones() > 1 {
        return Err("multiple REGCTL0 modulo selections");
    }
    let group1 = match bits & 15 {
        0 => 0,
        1 => 32,
        2 => 512,
        4 => 256,
        8 => 1024,
        _ => unreachable!(),
    };
    let group2 = match bits >> 4 {
        0 => 0,
        1 => 64,
        2 => 128,
        8 => 1024,
        4 => return Err("REGCTL0 modulo x is undocumented"),
        _ => unreachable!(),
    };
    Ok(group1 + group2)
}

pub fn frame_address(base: u32, modulo: u32, [x, y]: [i32; 2]) -> Result<u32, &'static str> {
    //! Authority: WO 94/10644, §6.2 p.95 Eq.5;
    //! Opera Hardware Specification, §§3.5–3.5.3 pp.39–42.
    // Eq.5 alone leaves units unspecified. Preserve the existing adapter's
    // reading: X/modulo count 32-bit vertical pixel pairs, Base counts bytes.
    // Map Y to a pair row and halfword, as the specification's p.40 diagram
    // requires. This is NOT source BPP: the destination is fixed sixteen-bit.
    // A translator bus/lane specification or trace would settle Eq.5's units,
    // address-width wrapping, and base-bit-1 use on the rendering path.
    let x = u32::try_from(x).map_err(|_| "negative framebuffer x")?;
    let y = u32::try_from(y).map_err(|_| "negative framebuffer y")?;
    if base & 1 != 0 {
        return Err("unaligned framebuffer base");
    }
    let y = y + ((base >> 1) & 1);
    // x and y originated as nonnegative i32 values. Compute the word
    // address wide, then check that it fits before appending the halfword bit.
    let word = u64::from(y / 2) * u64::from(modulo) + u64::from(x) + u64::from(base >> 2);
    if word > u64::from(u32::MAX >> 2) {
        return Err("framebuffer address overflow");
    }
    Ok(((word as u32) << 2) | ((y & 1) << 1))
}

#[cfg(test)]
mod cel_engine {
    use super::*;
    use crate::madam::{
        ccb::{Ccb, Flags, Preamble},
        pixel, raster,
    };
    use std::cell::RefCell;

    #[test]
    fn registers_addresses_clip_and_list_follow_corpus() {
        //! Authority: Opera Hardware Addresses, §2.1 pp.11–13,17;
        //! Opera Hardware Specification, §§3.5–3.5.3,3.6.4;
        //! WO 94/10644, §6.2 Eq.5, Tables 1.0–1.1,1.4,1.6,1.8.
        // No machine/CPU/bus: literal register/status, address and list oracles.
        let (mut next, mut status) = (None, 0x0d);
        assert!(!command(0x108, 0x1000, &mut next, &mut status).unwrap());
        assert!(!command(0x10c, 0x1000, &mut next, &mut status).unwrap());
        assert_eq!(status, 0x8d);
        assert!(command(0x100, 0x1000, &mut next, &mut status).unwrap());
        assert_eq!((next, status), (Some(0x1000), 0x9d));
        assert!(!complete(&mut status, false));
        assert_eq!(status, 0x7d); // ON, PAUSED, END; request consumed.
        assert!(!command(0x100, 0xdead, &mut next, &mut status).unwrap());
        assert_eq!((next, status), (Some(0x1000), 0x7d)); // Start while ON: no effect.
        assert!(command(0x108, 0, &mut next, &mut status).unwrap());
        assert_eq!(status, 0x5d);
        status &= !0x40; // Adapter enters the next cel.
        assert!(complete(&mut status, false));
        assert_eq!(status, 0x5d);
        assert!(!complete(&mut status, true));
        assert_eq!(status, 0x4d); // OFF only after the last write.
        assert!(!command(0x10c, 0, &mut next, &mut status).unwrap());
        assert!(!command(0x104, 0, &mut next, &mut status).unwrap());
        assert_eq!((next, status), (None, 0x8d));
        assert!(command(0x110, 0, &mut next, &mut status).is_err());

        for (bits, expected) in [
            (0, 0),
            (1, 32),
            (2, 512),
            (4, 256),
            (8, 1024),
            (16, 64),
            (32, 128),
            (128, 1024),
            (0x14, 320),
            (0x88, 2048),
        ] {
            assert_eq!(control_modulo(bits, false), Ok(expected));
            assert_eq!(control_modulo(bits << 8, true), Ok(expected));
        }
        assert_eq!(control_modulo(0x2114, false), Ok(320));
        assert_eq!(control_modulo(0x2114, true), Ok(160));
        for bits in [3, 0x30, 0x40] {
            assert!(control_modulo(bits, false).is_err());
            assert!(control_modulo(bits << 8, true).is_err());
        }
        assert_eq!(frame_address(0x2000, 320, [7, 4]), Ok(0x2a1c));
        assert_eq!(frame_address(0x2000, 320, [7, 5]), Ok(0x2a1e));
        assert_eq!(frame_address(0x2002, 320, [7, 0]), Ok(0x201e));
        assert_eq!(frame_address(0x2002, 320, [7, 1]), Ok(0x251c));
        assert!(frame_address(0x2001, 320, [0, 0]).is_err());
        assert!(frame_address(0, 320, [-1, 0]).is_err());
        assert!(frame_address(0, 320, [0, -1]).is_err());
        assert!(frame_address(0xffff_fffc, 320, [1, 0]).is_err());
        assert_eq!(
            frame_address(0xffff_fffe, u32::MAX, [0, 0]),
            Ok(0xffff_fffe)
        );
        assert!(frame_address(0xffff_fffe, u32::MAX, [0, 1]).is_err());
        assert!(frame_address(0, u32::MAX, [i32::MAX, i32::MAX]).is_err());
        assert_eq!(absolute(Pointer::Absolute(0x1000)), Ok(0x1000));
        assert!(absolute(Pointer::Relative(4)).is_err());
        assert_eq!(resolve(Pointer::Absolute(0x1000), 0x2004), Ok(0x1000));
        assert_eq!(resolve(Pointer::Relative(0), 0x2004), Ok(0x2008));
        assert_eq!(resolve(Pointer::Relative(0x38), 0x2004), Ok(0x2040));
        assert_eq!(resolve(Pointer::Relative(0x00ff_ffb8), 0x2004), Ok(0x1fc0));
        assert!(resolve(Pointer::Relative(0x00ff_ff00), 0x0010).is_err());
        assert_eq!(clip(u32::MAX), [2047, 2047]);
        assert_eq!(CLIP_MASK, 0x07ff_07ff);
        assert_eq!(clip(0x00ef_013f), [319, 239]);

        // Three CCBs: a cropped 3x3 cel; SKIP with bogus loads; LAST with
        // inherited slopes/PPMPC. Literal source words have independent values.
        let flags = Flags::NPABS
            | Flags::SPABS
            | Flags::YOXY
            | Flags::ACW
            | Flags::ACCW
            | Flags::LDSIZE
            | Flags::LDPRS
            | Flags::LDPPMP;
        let first = Ccb::decode(&[
            flags,
            0x1100,
            0x2000,
            0,
            (-65536i32) as u32,
            (-65536i32) as u32,
            1 << 20,
            0,
            0,
            1 << 16,
            0,
            0,
            0x1f00_1f00,
        ]);
        let skipped = Ccb::decode(&[
            Flags::SKIP | Flags::NPABS | Flags::LDPPMP,
            0x1200,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
            0xdead_beef,
        ]);
        let last = Ccb::decode(&[
            (flags & !(Flags::LDSIZE | Flags::LDPRS | Flags::LDPPMP)) | Flags::LAST,
            0xdead,
            0x3000,
            0,
            1 << 16,
            1 << 16,
            0,
            0,
            0,
            0,
            0,
            0,
            0,
        ]);
        let pre = Preamble::decode(Flags(flags), 0x96, Some(2)).unwrap();
        let rows = pixel::unpack(
            pre,
            &[
                0x1000_1002,
                0x1004_0000,
                0x2000_2002,
                0x2004_0000,
                0x3000_3002,
                0x3004_0000,
            ],
            3,
        )
        .unwrap();
        let last_rows = pixel::unpack(
            Preamble {
                height: 1,
                width: 1,
                ..pre
            },
            &[0x4000_0000],
            1,
        )
        .unwrap();
        #[derive(Debug, PartialEq)]
        enum Event {
            Fetch(u32),
            Pixel([i32; 2], u32, u16),
        }
        let events = RefCell::new(Vec::new());
        let mut registers = raster::Registers::default();
        raster::walk(
            Pointer::Absolute(0x1000),
            &mut registers,
            clip(0x0001_0001),
            3,
            |pointer| {
                let address = absolute(pointer).unwrap();
                events.borrow_mut().push(Event::Fetch(address));
                let (ccb, rows) = match address {
                    0x1000 => (first, rows.as_slice()),
                    0x1100 => (skipped, [].as_slice()),
                    0x1200 => (last, last_rows.as_slice()),
                    _ => panic!("LAST must not fetch NEXTPTR"),
                };
                Ok(raster::Cel { ccb, rows })
            },
            |request| {
                assert_eq!(request.pixel_control, 0x1f00_1f00);
                events.borrow_mut().push(Event::Pixel(
                    request.destination,
                    frame_address(0x2000, 320, request.destination).unwrap(),
                    request.sample.pin,
                ));
            },
        )
        .unwrap();
        assert_eq!(
            events.into_inner(),
            [
                Event::Fetch(0x1000),
                Event::Pixel([0, 0], 0x2000, 0x2002),
                Event::Pixel([1, 0], 0x2004, 0x2004),
                Event::Pixel([0, 1], 0x2002, 0x3002),
                Event::Pixel([1, 1], 0x2006, 0x3004),
                Event::Fetch(0x1100),
                Event::Fetch(0x1200),
                Event::Pixel([1, 1], 0x2006, 0x4000),
            ]
        );
        assert_eq!(registers.position, Some([1 << 16, 2 << 16]));
    }
}
