// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0

//! Authority: Panasonic FZ-1 Technical Guide (US), sections 4-2 and 4-3.
//!
//! Logical drive-side command, data and status FIFOs. The guide gives no command
//! parameter layouts, status-bit encodings or refill schedule. A caller supplies
//! opaque command replies and already-extracted read bytes, or explicit byte
//! ranges of an attached medium. The device-0 adapter supplies CLIO wiring;
//! no command parameters or mechanics are inferred here.
//! This module does not parse disc contents.

use std::collections::VecDeque;
use std::fmt;
use std::io::{self, Read, Seek, SeekFrom};
use std::time::Duration;

/// Section 4-3-1 says 32K bytes. Interpret K as 1024 for buffer capacity.
pub const BUFFER_BYTES: usize = 32 * 1024;
/// Interpret 4.0 Mbytes/sec as decimal MB/s, hence 250 ns per transferred byte.
pub const BURST_BYTES_PER_SECOND: u64 = 4_000_000;

/// Physical reading capabilities, not image-container decoders or sector layouts.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Format {
    CdDa,
    CdRomMode1,
    CdRomMode2,
    CdRomMode2XaForm1,
    CdRomMode2XaForm2,
    CdWoRegular,
    /// CD-Bridge and Photo-CD.
    CdWoHybrid,
}

pub const READABLE_FORMATS: [Format; 7] = [
    Format::CdDa,
    Format::CdRomMode1,
    Format::CdRomMode2,
    Format::CdRomMode2XaForm1,
    Format::CdRomMode2XaForm2,
    Format::CdWoRegular,
    Format::CdWoHybrid,
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[repr(u8)]
pub enum Operation {
    Seek = 0x01,
    SpinUp = 0x02,
    SpinDown = 0x03,
    Diagnostics = 0x04,
    NoOperation = 0x05,
    DrawerOpen = 0x06,
    DrawerClose = 0x07,
    Abort = 0x08,
    ModeSet = 0x09,
    Reset = 0x0a,
    Flush = 0x0b,
    ReadData = 0x10,
    DataPathCheck = 0x80,
    ReadError = 0x82,
    ReadIdentification = 0x83,
    ModeSense = 0x84,
    ReadCapacity = 0x85,
    ReadHeader = 0x86,
    ReadSubQ = 0x87,
    ReadUpc = 0x88,
    ReadIsrc = 0x89,
    ReadDiscCode = 0x8a,
    ReadDiscInformation = 0x8b,
    ReadToc = 0x8c,
    ReadSessionInformation = 0x8d,
}

impl Operation {
    pub fn from_code(code: u8) -> Option<Self> {
        //! Authority: Panasonic FZ-1 Technical Guide (US), section 4-3-3, p.4-8.
        Some(match code {
            0x01 => Self::Seek,
            0x02 => Self::SpinUp,
            0x03 => Self::SpinDown,
            0x04 => Self::Diagnostics,
            0x05 => Self::NoOperation,
            0x06 => Self::DrawerOpen,
            0x07 => Self::DrawerClose,
            0x08 => Self::Abort,
            0x09 => Self::ModeSet,
            0x0a => Self::Reset,
            0x0b => Self::Flush,
            0x10 => Self::ReadData,
            0x80 => Self::DataPathCheck,
            0x82 => Self::ReadError,
            0x83 => Self::ReadIdentification,
            0x84 => Self::ModeSense,
            0x85 => Self::ReadCapacity,
            0x86 => Self::ReadHeader,
            0x87 => Self::ReadSubQ,
            0x88 => Self::ReadUpc,
            0x89 => Self::ReadIsrc,
            0x8a => Self::ReadDiscCode,
            0x8b => Self::ReadDiscInformation,
            0x8c => Self::ReadToc,
            0x8d => Self::ReadSessionInformation,
            _ => return None,
        })
    }

    /// None preserves the guide's exception without inventing an Abort length.
    pub fn command_bytes(self) -> Option<usize> {
        //! Authority: Panasonic FZ-1 Technical Guide (US), section 4-3-3, p.4-8.
        (self != Self::Abort).then_some(7)
    }

    /// None means variable, not a sector size or a count encoded in parameters.
    pub fn data_bytes(self) -> Option<usize> {
        //! Authority: Panasonic FZ-1 Technical Guide (US), section 4-3-3, p.4-8.
        (self != Self::ReadData).then_some(0)
    }

    /// Total bytes, including the tag (when present) and final Status Byte.
    pub fn status_bytes(self) -> usize {
        //! Authority: Panasonic FZ-1 Technical Guide (US), section 4-3-3, p.4-8.
        match self {
            Self::Reset => 0,
            Self::DataPathCheck => 4,
            Self::ReadError | Self::ReadUpc | Self::ReadToc => 10,
            Self::ReadIdentification | Self::ReadSubQ | Self::ReadIsrc | Self::ReadDiscCode => 12,
            Self::ModeSense | Self::ReadCapacity => 7,
            Self::ReadHeader => 6,
            Self::ReadDiscInformation | Self::ReadSessionInformation => 8,
            _ => 2,
        }
    }

    pub fn has_tag(self) -> bool {
        //! Authority: Panasonic FZ-1 Technical Guide (US), section 4-3-3, p.4-8.
        !matches!(self, Self::Reset | Self::ReadSubQ)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Command<'a> {
    pub operation: Operation,
    /// Original packet, including opcode. Remaining bytes have no defined layout.
    pub bytes: &'a [u8],
}

impl<'a> Command<'a> {
    /// Caller supplies packet boundaries. Abort's length is unspecified: accept
    /// any nonempty caller-delimited Abort packet, rather than assume one byte.
    pub fn decode(bytes: &'a [u8]) -> Result<Self, &'static str> {
        //! Authority: Panasonic FZ-1 Technical Guide (US), section 4-3-3, p.4-8.
        let operation = bytes
            .first()
            .copied()
            .and_then(Operation::from_code)
            .ok_or("empty command or undocumented operation code")?;
        if operation
            .command_bytes()
            .is_some_and(|len| bytes.len() != len)
        {
            return Err("command must contain seven bytes");
        }
        Ok(Self { operation, bytes })
    }
}

/// Burst time is a reported ideal duration for the caller to schedule, not a
/// clock advance. It excludes unspecified access, refill and OSA overheads.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Burst {
    pub bytes: usize,
    pub duration: Duration,
}

/// Empty initially by host policy, not a documented hardware power-up state.
/// One pending command; previous data/status must be consumed before submission.
/// Queue depth and overlapping-command/Abort priority are unspecified.
#[derive(Default)]
pub struct Drive {
    pending: Option<Operation>,
    packet: Vec<u8>,
    data: VecDeque<u8>,
    status: VecDeque<u8>,
    medium: Option<Box<dyn Medium>>,
    tray_open: bool,
    /// Host instrumentation; never read by emulated behaviour.
    pub counters: crate::counters::Drive,
}

impl fmt::Debug for Drive {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        //! Authority: Panasonic FZ-1 Technical Guide (US), §4-3; host diagnostics.
        f.debug_struct("Drive")
            .field("pending", &self.pending)
            .field("data", &self.data)
            .field("status", &self.status)
            .field("medium_mounted", &self.medium.is_some())
            .field("tray_open", &self.tray_open)
            .finish()
    }
}

/// Opaque, already-extracted byte stream. No filesystem or container inference.
// Authority: Brief 035, host.thread (operator clarification).
// Host ownership may move to the worker; this adds no drive behaviour.
pub trait Medium: Read + Seek + Send {}
impl<T: Read + Seek + Send> Medium for T {}

impl Drive {
    pub fn mount(&mut self, medium: impl Medium + 'static) -> Result<(), &'static str> {
        //! Authority: Brief 028, front.launch; Panasonic FZ-1 Technical Guide (US), sections 4-2, 4-3.
        // Host hand-over, not a mechanical/media-change command. The guide
        // supplies no replacement protocol: refuse to discard pending output.
        // A complete drive protocol would settle hot replacement/reset effects.
        if self.pending.is_some() || !self.data.is_empty() || !self.status.is_empty() {
            return Err("cannot replace medium while a command or FIFO output is pending");
        }
        self.medium = Some(Box::new(medium));
        Ok(())
    }

    /// Whether the drive drawer/tray is currently open.
    pub fn tray_open(&self) -> bool {
        self.tray_open
    }

    /// Record the drive drawer/tray open state (host/drive-side agent policy).
    pub fn set_tray_open(&mut self, open: bool) {
        self.tray_open = open;
    }

    /// Byte length of the mounted medium, discovered through its seek
    /// contract; the guide fixes no capacity report of its own.
    pub fn medium_len(&mut self) -> io::Result<u64> {
        self.medium
            .as_mut()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no drive medium"))?
            .seek(SeekFrom::End(0))
    }

    /// Explicit host byte range, never a decoded Read Data command parameter.
    pub fn refill_from_medium(&mut self, offset: u64, bytes: usize) -> io::Result<()> {
        // Host instrumentation only; the count never feeds drive behaviour.
        let result = self.refill_medium(offset, bytes);
        match &result {
            Ok(()) => {
                self.counters.reads += 1;
                self.counters.bytes += bytes as u64;
            }
            Err(_) => self.counters.errors += 1,
        }
        result
    }

    fn refill_medium(&mut self, offset: u64, bytes: usize) -> io::Result<()> {
        //! Authority: Panasonic FZ-1 Technical Guide (US), sections 4-3-1, 4-3-3;
        //! Brief 028, front.launch.
        // The guide supplies no sector/count encoding or refill schedule.
        // Caller supplies an extracted stream and its exact range; do not call
        // disc.rs's filesystem loader or infer a sector layout from the data.
        if self.pending != Some(Operation::ReadData) || bytes > self.free_buffer_bytes() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "medium refill requires Read Data and sufficient buffer space",
            ));
        }
        if offset.checked_add(bytes as u64).is_none() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "medium range overflow",
            ));
        }
        let medium = self
            .medium
            .as_mut()
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no drive medium"))?;
        let mut data = vec![0; bytes];
        medium.seek(SeekFrom::Start(offset))?;
        medium.read_exact(&mut data)?;
        // An I/O error leaves the FIFO unchanged; subsequent calls seek anew.
        self.data.extend(data);
        Ok(())
    }

    /// Decode and retain an operation; caller interprets the untouched packet.
    /// No seek/spin/drawer/mode/reset/flush/abort side effects are fabricated.
    pub fn submit<'a>(&mut self, bytes: &'a [u8]) -> Result<Command<'a>, &'static str> {
        //! Authority: Panasonic FZ-1 Technical Guide (US), section 4-3-3, p.4-8.
        let command = Command::decode(bytes)?;
        if self.pending.is_some() || !self.data.is_empty() || !self.status.is_empty() {
            return Err("previous command or its FIFO output is still pending");
        }
        self.packet = bytes.to_vec();
        self.pending = Some(command.operation);
        Ok(command)
    }

    /// The retained packet for the pending command, for the caller that
    /// interprets parameters the guide leaves unspecified.
    pub fn pending_command(&self) -> Option<Command<'_>> {
        self.pending.map(|operation| Command {
            operation,
            bytes: &self.packet,
        })
    }

    /// Caller supplies all unknown reply bytes and the raw success/failure byte.
    /// Reset requires None and no payload; every other command requires Some.
    /// Invalid replies leave the pending operation and FIFOs unchanged.
    pub fn complete(&mut self, payload: &[u8], status: Option<u8>) -> Result<(), &'static str> {
        //! Authority: Panasonic FZ-1 Technical Guide (US), section 4-3-3, p.4-8.
        let operation = self.pending.ok_or("no pending command")?;
        let has_status = operation != Operation::Reset;
        let payload_bytes =
            operation.status_bytes() - usize::from(operation.has_tag()) - usize::from(has_status);
        if status.is_some() != has_status || payload.len() != payload_bytes {
            return Err("reply does not match the documented status FIFO length");
        }
        if operation.has_tag() {
            self.status.push_back(operation as u8);
        }
        self.status.extend(payload);
        self.status.extend(status);
        self.pending = None;
        Ok(())
    }

    /// Empty reads have no byte value chosen here; the guide does not define it.
    pub fn read_status(&mut self) -> Option<u8> {
        //! Authority: Panasonic FZ-1 Technical Guide (US), section 4-3-3, p.4-8.
        self.status.pop_front()
    }

    pub fn free_buffer_bytes(&self) -> usize {
        //! Authority: Panasonic FZ-1 Technical Guide (US), section 4-3-1, p.4-6.
        BUFFER_BYTES - self.data.len()
    }

    /// Bytes waiting in the status return FIFO. The guide fixes the FIFO's
    /// contents, not a readable count; this reports what is queued.
    pub fn status_pending(&self) -> bool {
        //! Authority: Panasonic FZ-1 Technical Guide (US), section 4-3-3, p.4-8.
        !self.status.is_empty()
    }

    /// The command the drive is holding, if any.
    pub fn pending_operation(&self) -> Option<Operation> {
        //! Authority: Panasonic FZ-1 Technical Guide (US), section 4-3-3, p.4-8.
        self.pending
    }

    /// Bytes waiting in the data FIFO.
    pub fn data_pending(&self) -> usize {
        //! Authority: Panasonic FZ-1 Technical Guide (US), section 4-3-1, p.4-6.
        self.data.len()
    }

    /// Hardware refill scheduling and Read Data addresses/counts are absent.
    /// Caller supplies extracted bytes during Read Data, without sector padding,
    /// audio conversion or decoding. Overflow rejects the whole batch for retry.
    pub fn refill(&mut self, bytes: &[u8]) -> Result<(), &'static str> {
        //! Authority: Panasonic FZ-1 Technical Guide (US), sections 4-3-1, 4-3-3.
        if self.pending != Some(Operation::ReadData) {
            return Err("refill requires a pending Read Data command");
        }
        if bytes.len() > self.free_buffer_bytes() {
            return Err("drive buffer has insufficient space");
        }
        self.data.extend(bytes);
        Ok(())
    }

    /// Return only available bytes in FIFO order. An empty buffer transfers zero
    /// bytes; no fabricated data, refill delay or saved idle-time credit.
    pub fn read_data(&mut self, output: &mut [u8]) -> Burst {
        //! Authority: Panasonic FZ-1 Technical Guide (US), section 4-3-1, p.4-6.
        let bytes = output.len().min(self.data.len());
        for (target, byte) in output.iter_mut().zip(self.data.drain(..bytes)) {
            *target = byte;
        }
        Burst {
            bytes,
            duration: Duration::from_nanos(bytes as u64 * (1_000_000_000 / BURST_BYTES_PER_SECOND)),
        }
    }
}

#[cfg(test)]
mod commands {
    use super::*;

    #[test]
    fn command_table_and_status_fifo_follow_guide() {
        //! Authority: Panasonic FZ-1 Technical Guide (US), section 4-3-3, p.4-8.
        use Operation::*;
        // Literal table values, including all three FIFO/framing exceptions.
        let table = [
            (0x01, Seek, 2),
            (0x02, SpinUp, 2),
            (0x03, SpinDown, 2),
            (0x04, Diagnostics, 2),
            (0x06, DrawerOpen, 2),
            (0x05, NoOperation, 2),
            (0x07, DrawerClose, 2),
            (0x08, Abort, 2),
            (0x09, ModeSet, 2),
            (0x0a, Reset, 0),
            (0x0b, Flush, 2),
            (0x10, ReadData, 2),
            (0x80, DataPathCheck, 4),
            (0x82, ReadError, 10),
            (0x83, ReadIdentification, 12),
            (0x84, ModeSense, 7),
            (0x85, ReadCapacity, 7),
            (0x86, ReadHeader, 6),
            (0x87, ReadSubQ, 12),
            (0x88, ReadUpc, 10),
            (0x89, ReadIsrc, 12),
            (0x8a, ReadDiscCode, 12),
            (0x8b, ReadDiscInformation, 8),
            (0x8c, ReadToc, 10),
            (0x8d, ReadSessionInformation, 8),
        ];
        let mut drive = Drive::default();
        assert!(Command::decode(&[]).is_err());
        assert!(drive.complete(&[], Some(0)).is_err());
        for code in 0..=255 {
            assert_eq!(
                Operation::from_code(code).is_some(),
                table.iter().any(|&(opcode, _, _)| opcode == code),
            );
        }
        for (code, operation, status_len) in table {
            assert_eq!(Operation::from_code(code), Some(operation));
            assert_eq!(operation as u8, code);
            assert_eq!(operation.status_bytes(), status_len);
            assert_eq!(
                operation.data_bytes(),
                if code == 0x10 { None } else { Some(0) }
            );
            assert_eq!(
                operation.command_bytes(),
                if code == 8 { None } else { Some(7) }
            );
            let packet = [code, 0x08, 0x92, 0x13, 0x74, 0x55, 0xa6];
            if code != 8 {
                assert!(Command::decode(&packet[..6]).is_err());
                assert!(Command::decode(&[code; 8]).is_err());
            }
            let command = drive.submit(&packet).unwrap();
            assert_eq!(command.operation, operation);
            assert_eq!(command.bytes, packet);
            assert!(drive.submit(&packet).is_err());
            if code != 0x10 {
                assert!(drive.refill(&[0x42]).is_err());
            }
            let status = (code != 0x0a).then_some(0xd3);
            let tagged = !matches!(code, 0x0a | 0x87);
            let payload =
                vec![0x69; status_len - usize::from(tagged) - usize::from(status.is_some())];
            let wrong_status = if status.is_some() { None } else { Some(0) };
            assert!(drive.complete(&payload, wrong_status).is_err());
            assert!(drive.complete(&[0; 12], status).is_err());
            assert_eq!(drive.read_status(), None);
            drive.complete(&payload, status).unwrap();
            if code != 0x0a {
                assert!(drive.submit(&packet).is_err());
            }
            let mut expected = Vec::new();
            if tagged {
                expected.push(code);
            }
            expected.extend(payload);
            expected.extend(status);
            assert_eq!(expected.len(), status_len);
            for byte in expected {
                assert_eq!(drive.read_status(), Some(byte));
            }
            assert_eq!(drive.read_status(), None);
            assert_eq!(drive.read_data(&mut [0; 1]).bytes, 0);
        }
        // Length acceptance is a host boundary policy, not a claim that Abort
        // has any particular size. No assumed one-byte stream framing.
        for packet in [&[8][..], &[8, 1, 2][..], &[8; 7][..]] {
            assert_eq!(Command::decode(packet).unwrap().bytes, packet);
        }
    }
}

#[cfg(test)]
mod transfer {
    use super::*;

    #[test]
    fn buffered_read_is_fifo_with_documented_burst_rate() {
        //! Authority: Panasonic FZ-1 Technical Guide (US), sections 4-3-1, 4-3-3.
        assert_eq!(BUFFER_BYTES, 32768);
        assert_eq!(BURST_BYTES_PER_SECOND, 4_000_000);
        assert_eq!(
            READABLE_FORMATS,
            [
                Format::CdDa,
                Format::CdRomMode1,
                Format::CdRomMode2,
                Format::CdRomMode2XaForm1,
                Format::CdRomMode2XaForm2,
                Format::CdWoRegular,
                Format::CdWoHybrid,
            ]
        );
        let mut drive = Drive::default();
        let mut empty = [0x5a; 3];
        assert_eq!(
            drive.read_data(&mut empty),
            Burst {
                bytes: 0,
                duration: Duration::ZERO
            }
        );
        assert_eq!(empty, [0x5a; 3]);
        assert!(drive.refill(&[1]).is_err());
        drive.submit(&[0x10, 1, 2, 3, 4, 5, 6]).unwrap();
        let input: Vec<_> = (0..32768).map(|i| (i % 251) as u8).collect();
        drive.refill(&input).unwrap();
        assert_eq!(drive.free_buffer_bytes(), 0);
        assert!(drive.refill(&[0xff]).is_err());
        let mut first = [0; 9];
        assert_eq!(
            drive.read_data(&mut first),
            Burst {
                bytes: 9,
                duration: Duration::from_nanos(2250)
            }
        );
        assert_eq!(first, input[..9]);
        assert_eq!(drive.free_buffer_bytes(), 9);
        drive.refill(&[0xee; 9]).unwrap();
        // The FIFOs are independent. Completion can precede the final data read;
        // cross-FIFO timing is unspecified and remains caller controlled.
        drive.complete(&[], Some(0xa6)).unwrap();
        assert_eq!(drive.read_status(), Some(0x10));
        assert_eq!(drive.read_status(), Some(0xa6));
        assert_eq!(drive.read_status(), None);
        assert!(drive.refill(&[0]).is_err());
        assert!(drive.submit(&[5; 7]).is_err());
        let mut rest = vec![0x5a; 32771];
        let burst = drive.read_data(&mut rest);
        assert_eq!(burst.bytes, 32768);
        assert_eq!(burst.duration, Duration::from_nanos(8_192_000));
        assert_eq!(&rest[..32759], &input[9..]);
        assert_eq!(&rest[32759..32768], &[0xee; 9]);
        assert_eq!(&rest[32768..], &[0x5a; 3]);
        assert_eq!(drive.free_buffer_bytes(), 32768);
        assert_eq!(drive.read_data(&mut rest).bytes, 0);
        drive.submit(&[0x10; 7]).unwrap();
        drive.refill(&[0xc4]).unwrap();
        assert_eq!(
            drive.read_data(&mut rest).duration,
            Duration::from_nanos(250)
        );
        assert_eq!(rest[0], 0xc4);
        drive.complete(&[], Some(0)).unwrap();
    }
}

#[cfg(test)]
mod cd_read {
    use super::*;
    use std::io::Cursor;

    #[test]
    fn mounted_stream_uses_host_ranges_and_preserves_fifo_and_reply_rules() {
        //! Authority: Panasonic FZ-1 Technical Guide (US), §§4-3-1,4-3-3,
        //! pp.4-6,4-8. Explicit ranges and I/O failure atomicity are host policy.
        let mut drive = Drive::default();
        drive.mount(Cursor::new([9, 8, 7, 6, 5, 4, 3, 2])).unwrap();
        assert!(drive.refill_from_medium(0, 1).is_err());
        // Parameters remain opaque: this packet does not select a range.
        drive
            .submit(&[0x10, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff])
            .unwrap();
        drive.refill_from_medium(2, 3).unwrap();
        assert_eq!(drive.data_pending(), 3);
        assert!(!drive.status_pending());
        assert!(drive.refill_from_medium(7, 2).is_err());
        assert!(drive.refill_from_medium(0, BUFFER_BYTES).is_err());
        assert!(drive.refill_from_medium(u64::MAX, 2).is_err());
        assert_eq!(drive.data_pending(), 3); // failed ranges append nothing
        let mut bytes = [0; 2];
        assert_eq!(drive.read_data(&mut bytes).bytes, 2);
        assert_eq!(bytes, [7, 6]);
        drive.refill_from_medium(5, 2).unwrap();
        let mut rest = [0xa5; 4];
        assert_eq!(drive.read_data(&mut rest).bytes, 3);
        assert_eq!(rest, [5, 4, 3, 0xa5]);
        assert_eq!(drive.pending_operation(), Some(Operation::ReadData));
        assert!(drive.complete(&[0], Some(0xd9)).is_err());
        assert!(!drive.status_pending());
        // Status is supplied by the host, with no assumed success encoding.
        drive.complete(&[], Some(0xd9)).unwrap();
        assert_eq!(drive.read_status(), Some(0x10));
        assert_eq!(drive.read_status(), Some(0xd9));
        assert_eq!(drive.read_status(), None);
        assert_eq!(drive.read_data(&mut rest).bytes, 0);
    }
}
