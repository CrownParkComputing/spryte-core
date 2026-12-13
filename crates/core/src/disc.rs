// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0

//! Authority: ISO/IEC 9660:1988, clauses 7–9; Opera Hardware Specification,
//! section 3.14; Brief 021, published-image observations in docs/modules/disc.md.
//!
//! Read-only contents loader, independent of the CPU and drive registers.
//! Input is a seekable stream of 2048-byte user-data sectors, after container
//! decompression/sector extraction. CHD and raw physical sectors are not input
//! formats. The observed Opera layout is distinct from ISO 9660, not a PVD.

use std::collections::BTreeSet;
use std::fmt;
use std::io::{self, Read, Seek, SeekFrom, Write};

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Invalid(&'static str),
    Unsupported(&'static str),
    NotFound,
    NotDirectory,
    IsDirectory,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => error.fmt(f),
            Self::Invalid(reason) => write!(f, "invalid disc: {reason}"),
            Self::Unsupported(reason) => write!(f, "unsupported disc: {reason}"),
            Self::NotFound => f.write_str("disc path not found"),
            Self::NotDirectory => f.write_str("disc path component is not a directory"),
            Self::IsDirectory => f.write_str("disc path is a directory"),
        }
    }
}

impl std::error::Error for Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

type Result<T> = std::result::Result<T, Error>;

fn be32(data: &[u8], offset: usize) -> u32 {
    u32::from_be_bytes(data[offset..offset + 4].try_into().unwrap())
}

fn both32(data: &[u8], offset: usize) -> Result<u32> {
    let value = u32::from_le_bytes(data[offset..offset + 4].try_into().unwrap());
    if value != be32(data, offset + 4) {
        return Err(Error::Invalid("unequal ISO 733 halves"));
    }
    Ok(value)
}

fn both16(data: &[u8], offset: usize) -> Result<u16> {
    let value = u16::from_le_bytes(data[offset..offset + 2].try_into().unwrap());
    if value != u16::from_be_bytes(data[offset + 2..offset + 4].try_into().unwrap()) {
        return Err(Error::Invalid("unequal ISO 723 halves"));
    }
    Ok(value)
}

fn at(source: &mut (impl Read + Seek), offset: u64, data: &mut [u8]) -> Result<()> {
    source.seek(SeekFrom::Start(offset))?;
    source.read_exact(data)?;
    Ok(())
}

pub mod volume {
    //! Authority: ISO/IEC 9660:1988, 7.2.3, 7.3.3, 8.1, 8.4 (especially
    //! 8.4.8, 8.4.12, 8.4.18); Brief 021, image observations V1–V3.

    use super::*;

    #[derive(Clone, Copy, Debug, Eq, PartialEq)]
    pub enum Format {
        Iso9660,
        OperaObserved,
    }

    #[derive(Debug)]
    pub struct Volume {
        pub format: Format,
        /// Exact on-disc bytes: space-padded ISO identifier or NUL-ended Opera name.
        pub identifier: Vec<u8>,
        pub blocks: u32,
        pub block_size: u32,
    }

    impl Volume {
        pub(super) fn range(&self, block: u32, bytes: u64) -> Result<u64> {
            let offset = u64::from(block) * u64::from(self.block_size);
            if offset + bytes > u64::from(self.blocks) * u64::from(self.block_size) {
                return Err(Error::Invalid("extent outside volume"));
            }
            Ok(offset)
        }
    }

    pub(super) fn read(source: &mut (impl Read + Seek)) -> Result<(Volume, directory::Entry)> {
        let size = source.seek(SeekFrom::End(0))?;
        let mut data = [0; 2048];
        at(source, 0, &mut data)?;
        let (volume, mut root) = if data[..7] == *b"\x01ZZZZZ\x01" {
            // Observation V1, not ISO 9660: only the observed 2048-byte layout.
            if data[7] != 0 || be32(&data, 76) != 2048 || be32(&data, 92) != 2048 {
                return Err(Error::Unsupported("Opera label flags or block size"));
            }
            let last = be32(&data, 96);
            if last > 6 {
                return Err(Error::Unsupported("unobserved Opera root-copy count"));
            }
            let volume = Volume {
                format: Format::OperaObserved,
                identifier: data[40..72].split(|&b| b == 0).next().unwrap().to_vec(),
                blocks: be32(&data, 80),
                block_size: 2048,
            };
            let blocks = be32(&data, 88);
            // Host representation: the label has no root directory record.
            // Empty name, flags 7 and *dir are synthetic directory tags, not
            // observed label fields; the identifier/copy addresses are observed.
            let root = directory::Entry {
                name: Vec::new(),
                byte_len: blocks
                    .checked_mul(2048)
                    .ok_or(Error::Invalid("root size"))?,
                blocks,
                copies: (0..=last)
                    .map(|i| be32(&data, 100 + i as usize * 4))
                    .collect(),
                children: Some(Vec::new()),
                opera: Some(directory::OperaFields {
                    flags: 7,
                    id: be32(&data, 84),
                    file_type: *b"*dir",
                }),
            };
            (volume, root)
        } else {
            // ISO descriptors occupy logical sectors, independently of LBS.
            let mut primary = None;
            let mut sector = 16;
            loop {
                if (sector + 1) * 2048 > size {
                    return Err(Error::Invalid("missing ISO descriptor terminator"));
                }
                at(source, sector * 2048, &mut data)?;
                if &data[1..6] != b"CD001" || data[6] != 1 {
                    return Err(Error::Invalid("ISO descriptor identifier/version"));
                }
                match data[0] {
                    1 if primary.is_none() => primary = Some(data),
                    0..=3 => (),
                    255 => break,
                    _ => return Err(Error::Unsupported("ISO descriptor type")),
                }
                sector += 1;
            }
            let data = primary.ok_or(Error::Invalid("missing primary volume descriptor"))?;
            if both16(&data, 120)? != 1 || both16(&data, 124)? != 1 {
                return Err(Error::Unsupported("ISO volume sets"));
            }
            let block_size = u32::from(both16(&data, 128)?);
            if !matches!(block_size, 512 | 1024 | 2048) || data[881] != 1 {
                return Err(Error::Unsupported(
                    "ISO logical block size/file structure version",
                ));
            }
            let volume = Volume {
                format: Format::Iso9660,
                identifier: data[40..72].to_vec(),
                blocks: both32(&data, 80)?,
                block_size,
            };
            let mut root = directory::iso_record(&data[156..190])?;
            if root.children.is_none() || root.name != [0] {
                return Err(Error::Invalid("ISO root record"));
            }
            root.name.clear();
            (volume, root)
        };
        if volume.blocks == 0 || u64::from(volume.blocks) * u64::from(volume.block_size) > size {
            return Err(Error::Invalid("truncated/empty volume"));
        }
        if volume.format == Format::Iso9660 {
            root.blocks = root.byte_len.div_ceil(volume.block_size);
        }
        directory::validate(&volume, &root)?;
        Ok((volume, root))
    }

    #[cfg(test)]
    mod tests {
        use super::super::fixtures;
        use super::*;

        #[test]
        fn reads_primary_volume_descriptor() {
            // ISO 8.4.8/12/18 and 7.2.3/7.3.3: volume size, LBS, root,
            // and agreement of both-endian halves. Sector size is not LBS.
            for lbs in [512, 1024, 2048] {
                let mut image = fixtures::iso(lbs);
                let (volume, root) = read(&mut io::Cursor::new(&image)).unwrap();
                assert_eq!(volume.format, Format::Iso9660);
                assert_eq!(volume.block_size, lbs);
                assert_eq!(volume.blocks, 32 * 2048 / lbs);
                assert_eq!(volume.identifier, b"SPEC TEST                       ");
                assert_eq!(root.copies, [20 * 2048 / lbs]);
                assert_eq!(root.byte_len, 4096);
                image[17 * 2048 + 84] ^= 1;
                assert!(matches!(
                    read(&mut io::Cursor::new(image)),
                    Err(Error::Invalid("unequal ISO 733 halves"))
                ));
            }
        }

        #[test]
        fn reads_observed_label_without_calling_it_iso() {
            let image = fixtures::opera();
            let (volume, root) = read(&mut io::Cursor::new(&image)).unwrap();
            assert_eq!(volume.format, Format::OperaObserved);
            assert_eq!(volume.block_size, 2048);
            assert_eq!(volume.blocks, 32);
            assert_eq!(volume.identifier, b"CD-ROM");
            assert_eq!(root.copies, [20, 22]);
            assert_eq!(root.blocks, 2);
            // rr3do.iso has lost precisely the bytes containing the signature.
            let mut damaged = image;
            damaged.copy_within(8..2048, 0);
            assert!(read(&mut io::Cursor::new(damaged)).is_err());
        }

        #[test]
        fn rejects_missing_terminator_truncation_and_unobserved_labels() {
            let mut image = fixtures::iso(2048);
            image[18 * 2048] = 0;
            assert!(read(&mut io::Cursor::new(image)).is_err());
            let mut image = fixtures::iso(2048);
            image.truncate(31 * 2048);
            assert!(read(&mut io::Cursor::new(image)).is_err());
            let mut image = fixtures::opera();
            fixtures::be(&mut image, 96, u32::MAX);
            assert!(matches!(
                read(&mut io::Cursor::new(image)),
                Err(Error::Unsupported(_))
            ));
        }
    }
}

pub mod directory {
    //! Authority: ISO/IEC 9660:1988, clause 6 (directory hierarchy), 9.1
    //! (directory records), 9.1.1–9.1.13; Brief 021, image observations D1–D3.

    use super::*;

    #[derive(Debug)]
    pub struct OperaFields {
        pub flags: u32,
        pub id: u32,
        pub file_type: [u8; 4],
    }

    #[derive(Debug)]
    pub struct Entry {
        /// Exact identifier, including any ISO version suffix.
        pub name: Vec<u8>,
        pub byte_len: u32,
        pub blocks: u32,
        /// Opera replicas, or the single ISO extent. Loader selects copy zero.
        pub copies: Vec<u32>,
        /// Some, including an empty vector, means directory.
        pub children: Option<Vec<Entry>>,
        pub opera: Option<OperaFields>,
    }

    pub(super) fn validate(volume: &volume::Volume, entry: &Entry) -> Result<()> {
        if u64::from(entry.byte_len) > u64::from(entry.blocks) * u64::from(volume.block_size) {
            return Err(Error::Invalid("byte length exceeds allocated blocks"));
        }
        for &block in &entry.copies {
            volume.range(
                block,
                u64::from(entry.blocks) * u64::from(volume.block_size),
            )?;
        }
        Ok(())
    }

    pub(super) fn iso_record(data: &[u8]) -> Result<Entry> {
        if data.len() < 34 || data.len() % 2 != 0 || usize::from(data[0]) != data.len() {
            return Err(Error::Invalid("ISO directory record length"));
        }
        let name_len = usize::from(data[32]);
        if name_len == 0 || 33 + name_len + usize::from(name_len % 2 == 0) > data.len() {
            return Err(Error::Invalid("ISO file identifier length"));
        }
        if data[1] != 0 || data[26] != 0 || data[27] != 0 || data[25] & 0xe4 != 0 {
            return Err(Error::Unsupported(
                "ISO attributes, interleaving, associated or multi-extent file",
            ));
        }
        if both16(data, 28)? != 1 {
            return Err(Error::Unsupported("ISO file on another volume"));
        }
        Ok(Entry {
            name: data[33..33 + name_len].to_vec(),
            byte_len: both32(data, 10)?,
            blocks: 0, // Filled from the volume's LBS, not the descriptor-sector size.
            copies: vec![both32(data, 2)?],
            children: (data[25] & 2 != 0).then(Vec::new),
            opera: None,
        })
    }

    fn opera_record(data: &[u8]) -> Result<(Entry, usize)> {
        if data.len() < 72 {
            return Err(Error::Invalid("short Opera record"));
        }
        let last = be32(data, 64);
        let size = 72u64 + u64::from(last) * 4;
        if size > data.len() as u64 {
            return Err(Error::Invalid("Opera copy list exceeds directory page"));
        }
        let flags = be32(data, 0);
        if flags & !0xc0000007 != 0 || !matches!(flags & 7, 2 | 6 | 7) {
            return Err(Error::Unsupported("Opera record flags"));
        }
        if be32(data, 12) != 2048 || be32(data, 24) != 1 || be32(data, 28) != 0 {
            return Err(Error::Unsupported("Opera block size/burst/gap"));
        }
        let name = data[32..64].split(|&b| b == 0).next().unwrap().to_vec();
        if name.is_empty() {
            return Err(Error::Invalid("Opera identifier"));
        }
        let is_dir = flags & 7 == 7;
        if is_dir && &data[8..12] != b"*dir" {
            return Err(Error::Unsupported("Opera directory type"));
        }
        Ok((
            Entry {
                name,
                byte_len: be32(data, 16),
                blocks: be32(data, 20),
                copies: (0..=last)
                    .map(|i| be32(data, 68 + i as usize * 4))
                    .collect(),
                children: is_dir.then(Vec::new),
                opera: Some(OperaFields {
                    flags,
                    id: be32(data, 4),
                    file_type: data[8..12].try_into().unwrap(),
                }),
            },
            size as usize,
        ))
    }

    pub(super) fn fill(
        source: &mut (impl Read + Seek),
        volume: &volume::Volume,
        entry: &mut Entry,
        active: &mut BTreeSet<u32>,
        budget: &mut usize,
    ) -> Result<()> {
        if volume.format == volume::Format::Iso9660 {
            entry.blocks = entry.byte_len.div_ceil(volume.block_size);
        }
        validate(volume, entry)?;
        if entry.children.is_none() {
            return Ok(());
        }
        // Neither authority sets host resource limits: choose 64 active directories
        // and 100,000 entries per mount. Product requirements would settle limits.
        let base = entry.copies[0];
        if active.len() >= 64 || !active.insert(base) {
            return Err(Error::Invalid("directory depth/cycle"));
        }
        let page_size = 2048;
        let step = page_size / volume.block_size;
        if entry.byte_len == 0 || entry.byte_len % page_size != 0 {
            return Err(Error::Invalid("directory size"));
        }
        let mut children = Vec::new();
        let mut names = BTreeSet::new();
        let mut pages = BTreeSet::new();
        let mut relative = 0;
        let mut previous = u32::MAX;
        loop {
            if relative >= entry.blocks || !pages.insert(relative) {
                return Err(Error::Invalid("directory page link/cycle"));
            }
            let mut data = vec![0; page_size as usize];
            at(
                source,
                volume.range(base + relative, u64::from(page_size))?,
                &mut data,
            )?;
            let (mut offset, end, next) = match volume.format {
                volume::Format::Iso9660 => (
                    0,
                    data.len(),
                    if relative + step < entry.blocks {
                        relative + step
                    } else {
                        u32::MAX
                    },
                ),
                volume::Format::OperaObserved => {
                    // D1: links are page indices relative to this replica's base.
                    if be32(&data, 4) != previous || be32(&data, 8) != 0 || be32(&data, 16) != 20 {
                        return Err(Error::Unsupported("Opera page header"));
                    }
                    let end = be32(&data, 12) as usize;
                    if !(20..=data.len()).contains(&end) {
                        return Err(Error::Invalid("Opera page used length"));
                    }
                    (20, end, be32(&data, 0))
                }
            };
            while offset < end {
                let (child, length) = match volume.format {
                    volume::Format::Iso9660 => {
                        let length = usize::from(data[offset]);
                        if length == 0 {
                            if data[offset..].iter().any(|&b| b != 0) {
                                return Err(Error::Invalid("nonzero ISO directory padding"));
                            }
                            break;
                        }
                        if offset + length > end {
                            return Err(Error::Invalid("ISO record crosses logical sector"));
                        }
                        (iso_record(&data[offset..offset + length])?, length)
                    }
                    volume::Format::OperaObserved => opera_record(&data[offset..end])?,
                };
                offset += length;
                if volume.format == volume::Format::Iso9660
                    && (child.name == [0] || child.name == [1])
                {
                    continue;
                }
                if (volume.format == volume::Format::Iso9660 && child.name.contains(&b'/'))
                    || !names.insert(child.name.clone())
                {
                    return Err(Error::Invalid("ambiguous directory identifier"));
                }
                *budget = budget.checked_sub(1).ok_or(Error::Invalid("entry limit"))?;
                children.push(child);
            }
            if next == u32::MAX {
                break;
            }
            previous = relative;
            relative = next;
        }
        for child in &mut children {
            fill(source, volume, child, active, budget)?;
        }
        active.remove(&base);
        entry.children = Some(children);
        Ok(())
    }

    #[cfg(test)]
    mod tests {
        use super::super::fixtures;
        use super::*;

        #[test]
        fn resolves_records_and_copies_exact_data() {
            // ISO 9.1: extent, byte count, directory flag, identifier length;
            // directory padding ends a logical sector, not the whole tree.
            for lbs in [512, 1024, 2048] {
                let mut disc = Disc::load(io::Cursor::new(fixtures::iso(lbs))).unwrap();
                assert_eq!(disc.root().children.as_ref().unwrap().len(), 2);
                assert!(disc.resolve(&[b"SUB"]).unwrap().children.is_some());
                assert!(disc.resolve(&[b"LAST;1"]).is_ok());
                let mut output = Vec::new();
                assert_eq!(
                    disc.copy_file(&[b"SUB", b"FILE.BIN;1"], &mut output)
                        .unwrap(),
                    2051
                );
                assert_eq!(output, vec![0xa5; 2051]);
                assert!(matches!(
                    disc.resolve(&[b"SUB", b"FILE.BIN"]),
                    Err(Error::NotFound)
                ));
                assert!(matches!(disc.resolve(&[b"sub"]), Err(Error::NotFound)));
                assert!(matches!(
                    disc.copy_file(&[b"SUB"], &mut output),
                    Err(Error::IsDirectory)
                ));
                assert!(matches!(
                    disc.resolve(&[b"LAST;1", b"child"]),
                    Err(Error::NotDirectory)
                ));
                assert!(disc.resolve(&[b"..", b"SUB"]).is_err());
            }
        }

        #[test]
        fn observed_replicas_and_page_links_are_not_iso_records() {
            let mut disc = Disc::load(io::Cursor::new(fixtures::opera())).unwrap();
            assert_eq!(disc.root().copies, [20, 22]);
            assert_eq!(disc.resolve(&[b"assets"]).unwrap().copies, [24, 25]);
            assert_eq!(
                disc.resolve(&[b"label"])
                    .unwrap()
                    .opera
                    .as_ref()
                    .unwrap()
                    .flags,
                0xc0000006
            );
            let mut output = Vec::new();
            assert_eq!(
                disc.copy_file(&[b"assets", b"SAMPLE/old"], &mut output)
                    .unwrap(),
                2051
            );
            assert_eq!(output, vec![0xa5; 2051]);
            assert_eq!(disc.copy_file(&[b"label"], &mut Vec::new()).unwrap(), 132);
        }

        #[test]
        fn rejects_cycles_bad_record_sizes_extents_and_unobserved_layouts() {
            let cases = [
                (20 * 2048, 0),
                (20 * 2048 + 12, 2049),
                (20 * 2048 + 20 + 64, u32::MAX),
                (20 * 2048 + 20 + 68, 32),
                (24 * 2048 + 20 + 28, 1),
            ];
            for (offset, value) in cases {
                let mut image = fixtures::opera();
                fixtures::be(&mut image, offset, value);
                assert!(
                    Disc::load(io::Cursor::new(image)).is_err(),
                    "offset {offset}"
                );
            }
            let mut image = fixtures::opera();
            fixtures::be(&mut image, 20 * 2048 + 20 + 68, 20);
            assert!(Disc::load(io::Cursor::new(image)).is_err());
            let mut image = fixtures::iso(2048);
            image[20 * 2048] = 255;
            assert!(Disc::load(io::Cursor::new(image)).is_err());
            let mut image = fixtures::iso(2048);
            image[22 * 2048 + 25] |= 0x80;
            assert!(Disc::load(io::Cursor::new(image)).is_err());
        }

        #[test]
        fn propagates_output_failure() {
            struct Failed;
            impl Write for Failed {
                fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                    Err(io::Error::other("sink failure"))
                }
                fn flush(&mut self) -> io::Result<()> {
                    Ok(())
                }
            }
            let mut disc = Disc::load(io::Cursor::new(fixtures::iso(2048))).unwrap();
            assert!(matches!(
                disc.copy_file(&[b"SUB", b"FILE.BIN;1"], &mut Failed),
                Err(Error::Io(_))
            ));
        }
    }
}

pub use directory::Entry;
pub use volume::{Format, Volume};

/// A mounted contents tree and its caller-owned backing stream.
/// Metadata stays private to preserve validated extents after mounting.
pub struct Disc<R> {
    source: R,
    volume: Volume,
    root: Entry,
}

impl<R: Read + Seek> Disc<R> {
    /// Authority: ISO/IEC 9660:1988, clauses 8–9; observations V1, D1–D3.
    /// Mount atomically: any invalid/unsupported subtree returns an error.
    pub fn load(mut source: R) -> Result<Self> {
        let (volume, mut root) = volume::read(&mut source)?;
        directory::fill(
            &mut source,
            &volume,
            &mut root,
            &mut BTreeSet::new(),
            &mut 100_000,
        )?;
        Ok(Self {
            source,
            volume,
            root,
        })
    }

    pub fn volume(&self) -> &Volume {
        &self.volume
    }

    pub fn root(&self) -> &Entry {
        &self.root
    }

    /// Authority: ISO/IEC 9660:1988, clause 6 (hierarchy), 9.1.11 (identifiers).
    /// Paths are explicit byte identifiers; an empty slice selects the root.
    /// D3 observes '/' inside Opera identifiers, so splitting strings would lose
    /// files. No case folding, ';1' stripping, dot traversal or mount prefixes.
    /// Opera path matching is not documented; observations establish names only.
    pub fn resolve(&self, path: &[&[u8]]) -> Result<&Entry> {
        let mut entry = &self.root;
        for &name in path {
            if name == b"." || name == b".." {
                return Err(Error::Unsupported("dot path components"));
            }
            entry = entry
                .children
                .as_ref()
                .ok_or(Error::NotDirectory)?
                .iter()
                .find(|child| child.name == name)
                .ok_or(Error::NotFound)?;
        }
        Ok(entry)
    }

    /// Authority: ISO/IEC 9660:1988, 9.1.3–9.1.4; observation D2 (contiguous data).
    /// Copy exactly the recorded byte length, excluding block padding. Copy zero
    /// is deliberate: replica repair/selection is not settled by the corpus.
    /// Output errors propagate; an output sink may already contain partial data.
    pub fn copy_file(&mut self, path: &[&[u8]], output: &mut impl Write) -> Result<u64> {
        let entry = self.resolve(path)?;
        if entry.children.is_some() {
            return Err(Error::IsDirectory);
        }
        let length = u64::from(entry.byte_len);
        let offset = self.volume.range(entry.copies[0], length)?;
        self.source.seek(SeekFrom::Start(offset))?;
        let copied = io::copy(&mut self.source.by_ref().take(length), output)?;
        if copied != length {
            return Err(Error::Invalid("truncated file data"));
        }
        Ok(copied)
    }
}

#[cfg(test)]
mod fixtures {
    // Construct original metadata, never copyrighted file contents from a disc.
    pub fn be(data: &mut [u8], offset: usize, value: u32) {
        data[offset..offset + 4].copy_from_slice(&value.to_be_bytes());
    }

    fn both32(data: &mut [u8], offset: usize, value: u32) {
        data[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        be(data, offset + 4, value);
    }

    fn both16(data: &mut [u8], offset: usize, value: u16) {
        data[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
        data[offset + 2..offset + 4].copy_from_slice(&value.to_be_bytes());
    }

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

    pub fn iso(lbs: u32) -> Vec<u8> {
        let mut image = vec![0; 32 * 2048];
        let root = record(&[0], 20 * 2048 / lbs, 4096, true);
        for (sector, kind) in [(16, 0), (17, 1), (18, 255)] {
            let data = &mut image[sector * 2048..(sector + 1) * 2048];
            data[0] = kind;
            data[1..7].copy_from_slice(b"CD001\x01");
            if kind == 1 {
                data[40..72].copy_from_slice(b"SPEC TEST                       ");
                both32(data, 80, 32 * 2048 / lbs);
                both16(data, 120, 1);
                both16(data, 124, 1);
                both16(data, 128, lbs as u16);
                data[156..190].copy_from_slice(&root);
                data[881] = 1;
            }
        }
        let mut offset = 20 * 2048;
        for data in [
            root,
            record(&[1], 20 * 2048 / lbs, 4096, true),
            record(b"SUB", 22 * 2048 / lbs, 2048, true),
        ] {
            image[offset..offset + data.len()].copy_from_slice(&data);
            offset += data.len();
        }
        let last = record(b"LAST;1", 26 * 2048 / lbs, 0, false);
        image[21 * 2048..21 * 2048 + last.len()].copy_from_slice(&last);
        let mut offset = 22 * 2048;
        for data in [
            record(&[0], 22 * 2048 / lbs, 2048, true),
            record(&[1], 20 * 2048 / lbs, 4096, true),
            record(b"FILE.BIN;1", 24 * 2048 / lbs, 2051, false),
        ] {
            image[offset..offset + data.len()].copy_from_slice(&data);
            offset += data.len();
        }
        image[24 * 2048..24 * 2048 + 2051].fill(0xa5);
        image
    }

    fn opera_record(name: &[u8], flags: u32, bytes: u32, blocks: u32, copies: &[u32]) -> Vec<u8> {
        let mut data = vec![0; 68 + copies.len() * 4];
        be(&mut data, 0, flags);
        be(&mut data, 4, 0x12345678);
        data[8..12].copy_from_slice(if flags & 7 == 7 { b"*dir" } else { b"    " });
        be(&mut data, 12, 2048);
        be(&mut data, 16, bytes);
        be(&mut data, 20, blocks);
        be(&mut data, 24, 1);
        data[32..32 + name.len()].copy_from_slice(name);
        be(&mut data, 64, copies.len() as u32 - 1);
        for (i, &copy) in copies.iter().enumerate() {
            be(&mut data, 68 + i * 4, copy);
        }
        data
    }

    fn page(image: &mut [u8], block: usize, next: u32, previous: u32, record: &[u8]) {
        let data = &mut image[block * 2048..(block + 1) * 2048];
        be(data, 0, next);
        be(data, 4, previous);
        be(data, 12, 20 + record.len() as u32);
        be(data, 16, 20);
        data[20..20 + record.len()].copy_from_slice(record);
    }

    pub fn opera() -> Vec<u8> {
        let mut image = vec![0; 32 * 2048];
        image[..7].copy_from_slice(b"\x01ZZZZZ\x01");
        image[40..46].copy_from_slice(b"CD-ROM");
        for (offset, value) in [
            (76, 2048),
            (80, 32),
            (84, 0x98765432),
            (88, 2),
            (92, 2048),
            (96, 1),
            (100, 20),
            (104, 22),
        ] {
            be(&mut image, offset, value);
        }
        page(
            &mut image,
            20,
            1,
            u32::MAX,
            &opera_record(b"assets", 0x40000007, 2048, 1, &[24, 25]),
        );
        page(
            &mut image,
            21,
            u32::MAX,
            0,
            &opera_record(b"label", 0xc0000006, 132, 1, &[0]),
        );
        page(
            &mut image,
            24,
            u32::MAX,
            u32::MAX,
            &opera_record(b"SAMPLE/old", 0xc0000002, 2051, 2, &[28]),
        );
        image[28 * 2048..28 * 2048 + 2051].fill(0xa5);
        image
    }
}
