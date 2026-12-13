// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0

//! Authority: WO 94/16382, Detailed Description, I and II.A–M, IV–V.
//!
//! One logical parallel-bus endpoint. A transaction is one complete STB- pulse;
//! setup/hold times, buffers and analog electrical behaviour are not simulated.
//! Only IDIN/IDOUT are chained; ADB[7:0] and the control lines are parallel.

use std::collections::VecDeque;
use std::num::NonZeroUsize;

pub mod cd_rom;
pub mod devices;
pub mod poll;

pub fn poll_byte(
    control: u8,
    media_access: bool,
    status_empty: bool,
    data_bytes: usize,
    chunk_bytes: usize,
) -> u8 {
    //! Authority: WO 94/16382, Detailed Description, II.F, pp.14–15.
    //!
    //! The patent's poll byte for an endpoint's state: the control bits the
    //! host wrote, media access, an empty status FIFO and a data FIFO below
    //! the device's chunk size. Shared so that every endpoint reports the
    //! layout the patent gives, not a copy of it.
    control
        | u8::from(media_access) << 2
        | u8::from(status_empty) << 4
        | u8::from(data_bytes < chunk_bytes) << 5
}

/// Seven bytes; the last six are reserved, not report padding (II.K, p.21).
/// Their transmitted values are unspecified; this host template chooses zero.
pub const READ_IDENTIFICATION: [u8; 7] = [0x83, 0, 0, 0, 0, 0, 0];
pub const DOWNLOAD_DRIVER: [u8; 7] = [0x87, 0, 0, 0, 0, 0, 0];
pub const STATUS_ERROR: u8 = 1 << 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Transaction {
    WritePoll,
    ReadPoll,
    Selection,
    Reserved,
    WriteCommand,
    ReadStatus,
    WriteData,
    ReadData,
}

impl Transaction {
    /// Arguments are electrical high levels, including the active-low WR-.
    pub fn decode(sel_high: bool, cmd_high: bool, wr_high: bool) -> Self {
        //! Authority: WO 94/16382, Detailed Description, II.D, p.11 table.
        match (sel_high, cmd_high, wr_high) {
            (false, false, false) => Self::WritePoll,
            (false, false, true) => Self::ReadPoll,
            (false, true, false) => Self::Selection,
            (false, true, true) => Self::Reserved,
            (true, false, false) => Self::WriteCommand,
            (true, false, true) => Self::ReadStatus,
            (true, true, false) => Self::WriteData,
            (true, true, true) => Self::ReadData,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReadByte {
    Value(u8),
    /// An empty FIFO returns immediately with undefined data and no side effect.
    Undefined,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Response {
    /// None means ADB is not driven by this device.
    pub data: Option<ReadByte>,
    /// None means RDY- is not driven; Some(true) means driven low.
    pub ready_low: Option<bool>,
    /// Host FIFO write rejected. The peripheral must report this error to Opera;
    /// the patent does not specify an overflow status beyond II.L's requirement.
    pub overflow: bool,
}

/// Two-byte fields remain in wire order: II.K gives no byte order for integers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Identification {
    pub manufacturer: [u8; 2],
    pub device: [u8; 2],
    pub revision: [u8; 2],
    pub flags: [u8; 2],
    pub driver_words: [u8; 2],
}

impl Identification {
    pub fn bytes(self) -> [u8; 10] {
        //! Authority: WO 94/16382, Detailed Description, II.K, p.21 table.
        let [m0, m1] = self.manufacturer;
        let [d0, d1] = self.device;
        let [r0, r1] = self.revision;
        let [f0, f1] = self.flags;
        let [s0, s1] = self.driver_words;
        [m0, m1, d0, d1, r0, r1, f0, f1, s0, s1]
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    address: Option<u8>,
    low_strobes: u8,
    idout: bool,
    selected: bool,
    poll_control: u8,
    media_access: bool,
    capacity: usize,
    chunk: usize,
    commands: VecDeque<u8>,
    writes: VecDeque<u8>,
    data: VecDeque<u8>,
    status: VecDeque<u8>,
}

impl Device {
    /// FIFO sizes and chunk size are device dependent (II.C,H). This endpoint
    /// uses the caller's capacity separately for each of its four FIFOs.
    pub fn new(fifo_bytes: NonZeroUsize, chunk_bytes: NonZeroUsize) -> Self {
        //! Authority: WO 94/16382, Detailed Description, II.C,H,M.
        Self {
            address: None,
            low_strobes: 0,
            idout: false,
            selected: false,
            // II.M specifies Interrupt Disable- low, but not Reset-'s initial
            // level. Choose Reset- high (released) so the peripheral can run.
            poll_control: 0x08,
            media_access: true,
            capacity: fifo_bytes.get(),
            chunk: chunk_bytes.get(),
            commands: VecDeque::new(),
            writes: VecDeque::new(),
            data: VecDeque::new(),
            status: VecDeque::new(),
        }
    }

    pub fn power_reset(&mut self) {
        //! Authority: WO 94/16382, Detailed Description, II.M, pp.22–23.
        self.address = None;
        self.low_strobes = 0;
        self.idout = false;
        self.selected = false;
        self.poll_control = 0x08;
        self.media_access = true;
        self.clear_fifos();
    }

    /// One complete address-assignment pulse after RESET- release. Supply the
    /// preceding device's IDOUT from BEFORE this pulse (Fig.6), not its new value.
    pub fn assignment_strobe(&mut self, idin_high: bool) -> Result<bool, &'static str> {
        //! Authority: WO 94/16382, Detailed Description, II.B, IV–V; Figs.6,20.
        if self.address.is_none() {
            if idin_high {
                if self.low_strobes >= 16 {
                    return Err("address assignment exceeds devices 0..15");
                }
                self.address = Some(self.low_strobes);
                self.idout = true;
            } else {
                // Malformed/overlong configurations have no specified outcome.
                // Report an error rather than wrapping and aliasing a device.
                if self.low_strobes >= 16 {
                    return Err("more than 16 low-IDIN strobes");
                }
                self.low_strobes += 1;
            }
        }
        Ok(self.idout)
    }

    pub fn address(&self) -> Option<u8> {
        //! Authority: WO 94/16382, Detailed Description, II.B.
        self.address
    }

    pub fn idout(&self) -> bool {
        //! Authority: WO 94/16382, Detailed Description, II.B,M; Fig.6.
        self.idout
    }

    /// One atomic transaction. II.D and II.G explicitly permit ReadPoll and
    /// ReadStatus to drive ADB, despite III.A mentioning only ReadData.
    pub fn transact(&mut self, transaction: Transaction, adb: u8) -> Response {
        //! Authority: WO 94/16382, Detailed Description, II.B,D,F–G,L–M.
        if transaction == Transaction::Selection {
            self.selected = self.address == Some(adb & 0x0f);
        }
        if !self.selected {
            return Response::default();
        }
        let mut response = Response {
            ready_low: Some(false),
            ..Response::default()
        };
        match transaction {
            Transaction::Selection => {}
            // No operation is specified for the reserved code; choose no effect.
            Transaction::Reserved => {}
            Transaction::WritePoll => {
                response.ready_low = Some(self.media_access);
                self.poll_control = adb & 0x0a;
                if adb & 0x04 != 0 {
                    self.media_access = false;
                }
                if self.poll_control & 0x08 == 0 {
                    self.clear_fifos();
                }
            }
            Transaction::ReadPoll => {
                response.data = Some(ReadByte::Value(self.poll()));
                response.ready_low = Some(true);
            }
            Transaction::WriteCommand | Transaction::WriteData => {
                if transaction == Transaction::WriteCommand {
                    response.ready_low = Some(self.media_access);
                }
                // The patent describes empty FIFOs under Reset-. While held,
                // choose to ignore writes; WritePoll can release Reset-.
                if self.poll_control & 0x08 != 0 {
                    let fifo = if transaction == Transaction::WriteCommand {
                        &mut self.commands
                    } else {
                        &mut self.writes
                    };
                    if fifo.len() == self.capacity {
                        response.overflow = true;
                    } else {
                        fifo.push_back(adb);
                    }
                }
            }
            Transaction::ReadStatus | Transaction::ReadData => {
                let fifo = if transaction == Transaction::ReadStatus {
                    &mut self.status
                } else {
                    &mut self.data
                };
                response.data = Some(
                    fifo.pop_front()
                        .map_or(ReadByte::Undefined, ReadByte::Value),
                );
                response.ready_low = Some(true);
            }
        }
        response
    }

    pub fn poll(&self) -> u8 {
        //! Authority: WO 94/16382, Detailed Description, II.F, pp.14–15.
        poll_byte(
            self.poll_control,
            self.media_access,
            self.status.is_empty(),
            self.data.len(),
            self.chunk,
        )
    }

    /// Shared INT- is low if any endpoint returns true, even when unselected.
    pub fn interrupt_low(&self) -> bool {
        //! Authority: WO 94/16382, Detailed Description, II.F,I.
        self.poll_control & 0x02 != 0 && (!self.status.is_empty() || self.data.len() >= self.chunk)
    }

    pub fn media_available(&mut self) {
        //! Authority: WO 94/16382, Detailed Description, II.F–G.
        self.media_access = true;
    }

    pub fn take_command(&mut self) -> Option<u8> {
        //! Authority: WO 94/16382, Detailed Description, II.C–D.
        self.commands.pop_front()
    }

    pub fn take_written_data(&mut self) -> Option<u8> {
        //! Authority: WO 94/16382, Detailed Description, II.C–D.
        self.writes.pop_front()
    }

    pub fn return_data(&mut self, bytes: &[u8]) -> Result<(), &'static str> {
        //! Authority: WO 94/16382, Detailed Description, II.C,H.
        // Producer overflow is unspecified. Reject a batch atomically so the
        // peripheral can retry without silently losing or duplicating bytes.
        if self.poll_control & 0x08 == 0 || bytes.len() > self.capacity - self.data.len() {
            return Err("reset asserted or data return FIFO has insufficient space");
        }
        self.data.extend(bytes);
        Ok(())
    }

    /// Status payload followed by the mandatory final Status Byte. Small replies
    /// have a device-defined fixed length even on error; caller supplies it.
    /// No report alignment, chunk rounding or trailing padding is specified.
    pub fn complete(&mut self, payload: &[u8], status: u8) -> Result<(), &'static str> {
        //! Authority: WO 94/16382, Detailed Description, II.C,E,H.
        if self.poll_control & 0x08 == 0 || payload.len() >= self.capacity - self.status.len() {
            return Err("reset asserted or status return FIFO has insufficient space");
        }
        self.status.extend(payload);
        self.status.push_back(status);
        Ok(())
    }

    /// Peripheral-side service for the required identification command. Other
    /// command lengths/encodings and optional driver execution belong to the
    /// peripheral, which consumes `take_command()` and calls `complete()`.
    pub fn identify(&mut self, identity: Identification) -> Result<bool, &'static str> {
        //! Authority: WO 94/16382, Detailed Description, II.E,H,K.
        if self.commands.front() != Some(&0x83) || self.commands.len() < 7 {
            return Ok(false);
        }
        // II.K specifies ten identification bytes; II.E,H also require a final
        // status byte. Return ten plus status, with no padding. Device-dependent
        // success status bits are unspecified: choose zero, including ERROR=0.
        self.complete(&identity.bytes(), 0)?;
        self.commands.drain(..7);
        Ok(true)
    }

    fn clear_fifos(&mut self) {
        //! Authority: WO 94/16382, Detailed Description, II.M.
        self.commands.clear();
        self.writes.clear();
        self.data.clear();
        self.status.clear();
    }
}

#[cfg(test)]
mod protocol {
    use super::*;

    #[test]
    fn selection_fifos_and_status_follow_the_patent() {
        //! Authority: WO 94/16382, Detailed Description, II.B–M; Fig.6.
        use Transaction::*;
        let codes = [
            WritePoll,
            ReadPoll,
            Selection,
            Reserved,
            WriteCommand,
            ReadStatus,
            WriteData,
            ReadData,
        ];
        for (code, expected) in codes.into_iter().enumerate() {
            assert_eq!(
                Transaction::decode(code & 4 != 0, code & 2 != 0, code & 1 != 0),
                expected
            );
        }
        let mut devices: Vec<_> = (0..16)
            .map(|_| {
                Device::new(
                    NonZeroUsize::new(16).unwrap(),
                    NonZeroUsize::new(3).unwrap(),
                )
            })
            .collect();
        assert_eq!(devices[0].poll() & 0x36, 0x34);
        assert_eq!(devices[0].transact(ReadPoll, 0), Response::default());
        // Seventeen complete pulses, using OLD IDOUT values, as in Fig.6.
        for _ in 0..17 {
            let mut idin = true;
            for device in &mut devices {
                let previous = device.idout();
                device.assignment_strobe(idin).unwrap();
                idin = previous;
            }
        }
        for (address, device) in devices.iter().enumerate() {
            assert_eq!(device.address(), Some(address as u8));
            assert!(device.idout());
        }
        for high in 0..16 {
            for device in &mut devices {
                device.transact(Selection, (high << 4) | 5);
                let reply = device.transact(ReadPoll, 0);
                assert_eq!(reply.data.is_some(), device.address() == Some(5));
            }
        }
        let device = &mut devices[5];
        assert_eq!(device.transact(WriteCommand, 0x42).ready_low, Some(true));
        assert_eq!(device.take_command(), Some(0x42));
        device.transact(WritePoll, 0x0a); // zero leaves Media Access unchanged
        assert_ne!(device.poll() & 4, 0);
        device.transact(WritePoll, 0x0e); // one clears Media Access
        assert_eq!(device.poll() & 4, 0);
        assert_eq!(device.transact(WriteCommand, 0x31).ready_low, Some(false));
        device.transact(WriteCommand, 0x32);
        device.transact(WriteData, 0x91);
        assert_eq!(device.take_command(), Some(0x31));
        assert_eq!(device.take_command(), Some(0x32));
        assert_eq!(device.take_written_data(), Some(0x91));
        assert_eq!(device.take_command(), None);
        let poll = device.poll();
        assert_eq!(
            device.transact(ReadPoll, 0).data,
            Some(ReadByte::Value(poll))
        );
        assert_eq!(
            device.transact(ReadPoll, 0).data,
            Some(ReadByte::Value(poll))
        );
        device.return_data(&[0x10, 0x20]).unwrap();
        assert!(!device.interrupt_low());
        device.return_data(&[0x30, 0x40]).unwrap();
        assert!(device.interrupt_low());
        assert_eq!(device.poll() & 0x20, 0);
        device.transact(Selection, 0x06);
        assert!(device.interrupt_low()); // no selection needed for INT-
        assert_eq!(device.transact(ReadData, 0), Response::default());
        device.transact(Selection, 0xf5);
        assert_eq!(
            device.transact(ReadData, 0).data,
            Some(ReadByte::Value(0x10))
        );
        assert!(device.interrupt_low()); // three bytes still make a chunk
        assert_eq!(
            device.transact(ReadData, 0).data,
            Some(ReadByte::Value(0x20))
        );
        assert!(!device.interrupt_low()); // a partial final chunk is preserved
        device.complete(&[0x71, 0x72], STATUS_ERROR).unwrap();
        assert!(device.interrupt_low());
        device.transact(WritePoll, 0xfa); // writes to read-only/reserved bits ignored
        assert_eq!(device.poll() & 0xc1, 0);
        assert_eq!(device.poll() & 0x30, 0x20);
        for expected in [0x71, 0x72, 0x10] {
            assert_eq!(
                device.transact(ReadStatus, 0).data,
                Some(ReadByte::Value(expected))
            );
        }
        assert!(!device.interrupt_low());
        for expected in [0x30, 0x40] {
            assert_eq!(
                device.transact(ReadData, 0).data,
                Some(ReadByte::Value(expected))
            );
        }
        let poll = device.poll();
        for transaction in [ReadStatus, ReadData] {
            let response = device.transact(transaction, 0);
            assert_eq!(response.data, Some(ReadByte::Undefined));
            assert_eq!(response.ready_low, Some(true));
            assert_eq!(device.poll(), poll);
        }
        // Reserved command bytes have no significance, including nonzero ones.
        for byte in [0x83, 1, 2, 3, 4, 5] {
            device.transact(WriteCommand, byte);
        }
        let identity = Identification {
            manufacturer: [1, 2],
            device: [3, 4],
            revision: [5, 6],
            flags: [0, 8],
            driver_words: [0, 0],
        };
        assert!(!device.identify(identity).unwrap());
        device.transact(WriteCommand, 6);
        assert!(device.identify(identity).unwrap());
        for expected in [1, 2, 3, 4, 5, 6, 0, 8, 0, 0, 0] {
            assert_eq!(
                device.transact(ReadStatus, 0).data,
                Some(ReadByte::Value(expected))
            );
        }
        assert_eq!(
            device.transact(ReadStatus, 0).data,
            Some(ReadByte::Undefined)
        );
        assert_eq!(READ_IDENTIFICATION.len(), 7);
        assert_eq!(READ_IDENTIFICATION[0], 0x83);
        assert_eq!(DOWNLOAD_DRIVER.len(), 7);
        assert_eq!(DOWNLOAD_DRIVER[0], 0x87);
        for byte in 0..16 {
            assert!(!device.transact(WriteCommand, byte).overflow);
        }
        assert!(device.transact(WriteCommand, 0xee).overflow);
        assert!(!device.transact(WriteData, 0xaa).overflow);
        for byte in 0..16 {
            assert_eq!(device.take_command(), Some(byte));
        }
        assert_eq!(device.take_command(), None);
        assert_eq!(device.take_written_data(), Some(0xaa));
        for byte in 0..16 {
            assert!(!device.transact(WriteData, byte).overflow);
        }
        assert!(device.transact(WriteData, 0xef).overflow);
        for byte in 0..16 {
            assert_eq!(device.take_written_data(), Some(byte));
        }
        device.return_data(&[1, 2, 3]).unwrap();
        device.complete(&[], 0).unwrap();
        device.transact(WriteCommand, 0x99);
        device.transact(WriteData, 0x98);
        device.transact(WritePoll, 0x02); // Reset- asserted, address unaffected
        assert_eq!(device.address(), Some(5));
        assert!(device.idout());
        assert_eq!(device.poll() & 0x30, 0x30);
        assert_eq!(device.take_command(), None);
        assert_eq!(device.take_written_data(), None);
        assert_eq!(
            device.transact(ReadStatus, 0).data,
            Some(ReadByte::Undefined)
        );
        assert_eq!(device.transact(ReadData, 0).data, Some(ReadByte::Undefined));
        device.transact(WritePoll, 0x0a);
        device.media_available();
        assert_eq!(device.transact(WriteCommand, 0x42).ready_low, Some(true));
        device.power_reset();
        assert_eq!(device.address(), None);
        assert!(!device.idout());
        assert_eq!(device.poll() & 0x36, 0x34);
        assert_eq!(device.take_command(), None);
        assert_eq!(device.transact(ReadPoll, 0), Response::default());
    }
}
