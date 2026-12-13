// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0

//! Authority: Opera Hardware Specification (1993-08-18), section 6.1.2 (boot
//! executes the installed image's first instruction); disc.rs, ISO/IEC
//! 9660:1988 (the "LaunchMe" lookup is an explicit byte-identifier
//! resolution, not a DIPIR claim); Brief 028, machine.boot.
//!
//! Host test seam, not a DIPIR implementation. The 3DO's real loader copies
//! "LaunchMe" to a RAM address chosen by Dipir/the kernel and jumps there;
//! that address-selection algorithm and the CD read-command protocol that
//! would deliver the bytes are not in the corpus (drive.rs, xbus.rs already
//! refuse to invent them) and are not modelled here. This module instead
//! reuses the existing ROM-aperture `Machine::boot` path — the same one used
//! for the retail ROM — to prove that a disc's own "LaunchMe" bytes reach CPU
//! execution and that its first instruction runs, honestly stopping short of
//! any claim about where real hardware would have placed it.

use std::io::{Read, Seek};

use crate::disc::{self, Disc};
use crate::machine::{Machine, Run};

#[derive(Debug)]
pub enum Error {
    Disc(disc::Error),
    Boot(&'static str),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Disc(error) => error.fmt(f),
            Self::Boot(reason) => f.write_str(reason),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Disc(error) => Some(error),
            Self::Boot(_) => None,
        }
    }
}

/// Mount `source`, resolve its root-level "LaunchMe" entry and give those
/// bytes to [`Machine::boot`] so its own first instruction executes.
pub fn boot_launch_me(machine: &mut Machine, source: impl Read + Seek) -> Result<Run, Error> {
    let mut disc = Disc::load(source).map_err(Error::Disc)?;
    let mut image = Vec::new();
    disc.copy_file(&[b"LaunchMe"], &mut image)
        .map_err(Error::Disc)?;
    machine.boot(&image).map_err(Error::Boot)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{clio::Revision, memory::MemoryMap, profile::Profile};
    use std::io::Cursor;

    fn both32(data: &mut [u8], offset: usize, value: u32) {
        data[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        data[offset + 4..offset + 8].copy_from_slice(&value.to_be_bytes());
    }

    fn both16(data: &mut [u8], offset: usize, value: u16) {
        data[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
        data[offset + 2..offset + 4].copy_from_slice(&value.to_be_bytes());
    }

    /// ISO/IEC 9660:1988, clause 9.1: one directory record for `name`.
    fn record(name: &[u8], block: u32, bytes: u32, dir: bool) -> Vec<u8> {
        let mut data = vec![0; 33 + name.len() + usize::from(name.len() % 2 == 0)];
        data[0] = data.len() as u8;
        both32(&mut data, 2, block);
        both32(&mut data, 10, bytes);
        data[25] = if dir { 2 } else { 0 };
        both16(&mut data, 28, 1);
        data[32] = name.len() as u8;
        data[33..33 + name.len()].copy_from_slice(name);
        data
    }

    /// A minimal standalone ISO/IEC 9660 image: the volume descriptor set
    /// starts at sector 16 with the primary volume descriptor, the terminator
    /// follows at sector 17, a one-sector root directory sits at LBA 19
    /// holding self, parent and, when `launch_me` is given, a "LaunchMe" file
    /// record, with its bytes at LBA 20. Independent of disc.rs's own private
    /// fixtures.
    fn disc_image(launch_me: Option<&[u8]>) -> Vec<u8> {
        let mut image = vec![0u8; 24 * 2048];
        let root = record(&[0], 19, 2048, true);
        {
            let pvd = &mut image[16 * 2048..17 * 2048];
            pvd[0] = 1;
            pvd[1..7].copy_from_slice(b"CD001\x01");
            pvd[40..72].copy_from_slice(b"LAUNCH ME TEST                  ");
            both32(pvd, 80, 24);
            both16(pvd, 120, 1);
            both16(pvd, 124, 1);
            both16(pvd, 128, 2048);
            pvd[156..156 + root.len()].copy_from_slice(&root);
            pvd[881] = 1;
        }
        {
            let term = &mut image[17 * 2048..18 * 2048];
            term[0] = 255;
            term[1..7].copy_from_slice(b"CD001\x01");
        }
        let mut entries = vec![root, record(&[1], 19, 2048, true)];
        if let Some(code) = launch_me {
            entries.push(record(b"LaunchMe", 20, code.len() as u32, false));
            image[20 * 2048..20 * 2048 + code.len()].copy_from_slice(code);
        }
        let dir = &mut image[19 * 2048..20 * 2048];
        let mut offset = 0;
        for entry in entries {
            dir[offset..offset + entry.len()].copy_from_slice(&entry);
            offset += entry.len();
        }
        image
    }

    #[test]
    fn resolves_launch_me_and_executes_its_first_instruction() {
        // ARM MOV R0, R0 (0xe1a00000), big-endian: a harmless, recognisable
        // first instruction so a successful single step is unambiguous.
        let code = 0xe1a0_0000u32.to_be_bytes();
        let source = Cursor::new(disc_image(Some(&code)));
        let mut machine = Machine::new(
            Profile::Original,
            Revision::Green,
            0x0102_0000,
            MemoryMap::default(),
        );
        machine.cpu.configuration.big_endian = true;
        let run = boot_launch_me(&mut machine, source).unwrap();
        assert_eq!(run.instructions, 1);
        assert_eq!(run.stopped, None);
    }

    #[test]
    fn a_disc_without_launch_me_is_reported_rather_than_guessed() {
        let source = Cursor::new(disc_image(None));
        let mut machine = Machine::new(
            Profile::Original,
            Revision::Green,
            0x0102_0000,
            MemoryMap::default(),
        );
        assert!(matches!(
            boot_launch_me(&mut machine, source),
            Err(Error::Disc(disc::Error::NotFound))
        ));
    }
}
