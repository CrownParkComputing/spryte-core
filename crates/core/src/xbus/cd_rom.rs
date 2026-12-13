// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0

//! Authority: Panasonic FZ-1 Technical Guide (US), sections 4-2 and 4-3-3;
//! WO 94/16382, Detailed Description, II.C–K; Opera Hardware Specification
//! (1993-08-18), §§3.22.3–3.22.5.
//!
//! The internal CD-ROM drive as an expansion-bus endpoint.
//!
//! Section 4-2 of the guide puts the drive on the OSA's CD bus and assigns the
//! first internal CD-ROM drive to expansion-bus device 0. This module is the
//! drive's bus-side service: it frames the guide's seven-byte commands, and it
//! moves the drive's documented status and data FIFO bytes out through the
//! expansion bus's transaction vocabulary. The command, status and data
//! semantics themselves live in [`crate::drive`]; the transport vocabulary
//! lives in [`crate::xbus`].
//!
//! The guide gives no Read Data parameter layout, so the endpoint cannot
//! choose a sector: the host supplies the bytes it wants delivered. The reply
//! contents are likewise absent except for their lengths, so the host
//! supplies them. The expansion bus's own identification reply (ten bytes, no
//! Command Tag) and the drive's Read Identification reply (Command Tag, ten
//! bytes, Status Byte) cannot be reconciled from the corpus; this module
//! serves the drive's framing; the generic bus helper is not used for device 0.

use std::num::NonZeroUsize;

use crate::drive::{Drive, Operation};
use crate::xbus::{poll_byte, ReadByte, Response, Transaction};

/// The internal CD-ROM drive, addressed as expansion-bus device 0.
#[derive(Debug)]
pub struct CdRom {
    drive: Drive,
    command: Vec<u8>,
    selected: bool,
    poll_control: u8,
    /// Host-layout interrupt enables (D0-D2) kept separately: the wire byte's
    /// D2 is media-acknowledge, so they cannot share storage (clio.h).
    host_enables: u8,
    media_access: bool,
    chunk: usize,
    /// The last refusal, kept until the host retries or clears it.
    error: Option<&'static str>,
}

impl CdRom {
    /// The chunk size is the device's read-chunk threshold (II.C,H). The
    /// documents give no value for it, so the host states it.
    pub fn new(chunk_bytes: NonZeroUsize) -> Self {
        //! Authority: WO 94/16382, Detailed Description, II.C,H;
        //! Panasonic FZ-1 Technical Guide (US), section 4-2.
        Self {
            drive: Drive::default(),
            command: Vec::new(),
            selected: false,
            poll_control: 0,
            host_enables: 0,
            media_access: true,
            chunk: chunk_bytes.get(),
            error: None,
        }
    }

    /// The drive's own FIFOs and command state, for the host that mounts the
    /// medium and supplies the replies the guide leaves unspecified.
    pub fn drive(&mut self) -> &mut Drive {
        //! Authority: Panasonic FZ-1 Technical Guide (US), section 4-3-3.
        &mut self.drive
    }

    /// Read-only access for host instrumentation.
    pub fn drive_ref(&self) -> &Drive {
        &self.drive
    }

    /// Interface reset leaves the mounted stream and drive command untouched:
    /// their reset effects are absent from the guide.
    pub fn bus_reset(&mut self) {
        //! Authority: Opera Hardware Specification (1993-08-18), §3.22.4;
        //! Panasonic FZ-1 Technical Guide (US), §4-3-3.
        self.command.clear();
        self.selected = false;
        self.poll_control = 0;
        self.host_enables = 0;
        self.media_access = true;
        self.error = None;
    }

    pub fn data_pending(&self) -> usize {
        //! Authority: Panasonic FZ-1 Technical Guide (US), §4-3-1.
        self.drive.data_pending()
    }

    /// One atomic expansion-bus transaction with the drive.
    pub fn transact(&mut self, transaction: Transaction, adb: u8) -> Response {
        //! Authority: Panasonic FZ-1 Technical Guide (US), section 4-3-3;
        //! WO 94/16382, Detailed Description, II.B,D–G.
        if transaction == Transaction::Selection {
            // Section 4-2 assigns the first internal drive to device 0.
            self.selected = adb & 0x0f == 0;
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
                self.poll_control = adb & 0x0a;
                if adb & 0x04 != 0 {
                    self.media_access = false;
                }
                response.ready_low = Some(self.media_access);
            }
            Transaction::ReadPoll => {
                response.data = Some(ReadByte::Value(self.poll()));
                response.ready_low = Some(true);
            }
            Transaction::WriteCommand => {
                response.ready_low = Some(self.media_access);
                if self.error.is_none() {
                    self.push_command(adb);
                }
            }
            // Every documented command takes no data in; the guide's table
            // gives the data FIFO length as zero for all but Read Data.
            Transaction::WriteData => {
                response.ready_low = Some(true);
            }
            Transaction::ReadStatus => {
                response.data = Some(
                    self.drive
                        .read_status()
                        .map_or(ReadByte::Undefined, ReadByte::Value),
                );
                response.ready_low = Some(true);
            }
            Transaction::ReadData => {
                let mut byte = [0u8; 1];
                let burst = self.drive.read_data(&mut byte);
                response.data = Some(if burst.bytes == 1 {
                    ReadByte::Value(byte[0])
                } else {
                    ReadByte::Undefined
                });
                response.ready_low = Some(true);
            }
        }
        response
    }

    /// The host's reply to the pending command: the payload bytes and the
    /// final Status Byte, whose length the drive's table fixes.
    pub fn complete(&mut self, payload: &[u8], status: Option<u8>) -> Result<(), &'static str> {
        //! Authority: Panasonic FZ-1 Technical Guide (US), section 4-3-3, p.4-8.
        self.drive.complete(payload, status)
    }

    /// The host's data, delivered during a pending Read Data command.
    pub fn refill(&mut self, bytes: &[u8]) -> Result<(), &'static str> {
        //! Authority: Panasonic FZ-1 Technical Guide (US), sections 4-3-1, 4-3-3.
        self.drive.refill(bytes)
    }

    /// Re-submit a command the drive refused, after the host has cleared the
    /// reason (a previous command still awaiting its reply).
    pub fn retry(&mut self) -> Result<(), &'static str> {
        //! Authority: Panasonic FZ-1 Technical Guide (US), section 4-3-3.
        let packet = std::mem::take(&mut self.command);
        match self.drive.submit(&packet) {
            Ok(_) => {
                self.error = None;
                Ok(())
            }
            Err(reason) => {
                self.command = packet;
                self.error = Some(reason);
                Err(reason)
            }
        }
    }

    /// The reason the last command was refused, if any.
    pub fn error(&self) -> Option<&'static str> {
        self.error
    }

    /// Submit the accumulated bytes as one command packet. The guide gives no
    /// length for Abort, so the host states that boundary.
    pub fn submit_delimited(&mut self) -> Result<(), &'static str> {
        //! Authority: Panasonic FZ-1 Technical Guide (US), section 4-3-3, p.4-8.
        let packet = std::mem::take(&mut self.command);
        match self.drive.submit(&packet) {
            Ok(_) => {
                self.error = None;
                Ok(())
            }
            Err(reason) => {
                self.command = packet;
                self.error = Some(reason);
                Err(reason)
            }
        }
    }

    /// Drop a refused packet and clear the refusal.
    pub fn discard(&mut self) {
        self.command.clear();
        self.error = None;
    }

    /// Media available again, after the host has inserted a medium.
    pub fn media_available(&mut self) {
        //! Authority: WO 94/16382, Detailed Description, II.F–G.
        self.media_access = true;
    }

    /// The patent's poll byte for this endpoint's state.
    pub fn poll(&self) -> u8 {
        //! Authority: WO 94/16382, Detailed Description, II.F, pp.14–15.
        poll_byte(
            self.poll_control,
            self.media_access,
            !self.drive.status_pending(),
            self.drive.data_pending(),
            self.chunk,
        )
    }

    /// Poll byte in the host register layout the expansion window exposes:
    /// D7 media access, D6 write valid, D5 read valid, D4 status valid and
    /// D3–D0 the written control bits (Portfolio clio.h XBUS_POLL_*; Opera
    /// Hardware Specification §3.22.4, p.107). The valid bits report
    /// presence/readiness, the opposite polarity of the wire byte's
    /// empty/below-chunk indicators. Write valid means the drive will
    /// accept a command byte, which a held refusal prevents.
    pub fn host_poll(&self) -> u8 {
        self.host_enables
            | (self.poll_control & 0x08)
            | u8::from(self.drive.status_pending()) << 4
            | u8::from(self.drive.data_pending() >= self.chunk) << 5
            | u8::from(self.error.is_none()) << 6
            | u8::from(self.media_access) << 7
    }

    /// A host-layout poll write translated into the wire byte this endpoint
    /// expects: host D7 acknowledges media access, which the wire carries
    /// on D2; host D2 (write-interrupt enable) must not reach that
    /// acknowledgement bit.
    pub fn host_poll_write(host: u8) -> u8 {
        (host & 0x0b) | (host >> 5) & 0x04
    }

    /// A host-layout poll write applied whole: the wire translation runs and
    /// the host's D0-D2 interrupt enables are kept for `host_poll` readback
    /// and the expansion interrupt. Returns the synchronized media latch as
    /// `transact` would have.
    pub fn write_host_poll(&mut self, host: u8) -> bool {
        // The strobe synchronizes the media latch before the write's own
        // acknowledgement bit can clear it (§3.22.2), so capture it first.
        let latched = self.media_access;
        let response = self.transact(Transaction::WritePoll, Self::host_poll_write(host));
        self.host_enables = host & 0x07;
        latched || response.ready_low == Some(true)
    }

    /// The command the drive is holding, if any.
    pub fn pending(&self) -> Option<Operation> {
        self.drive.pending_operation()
    }

    /// Accumulate one command byte and submit a complete command.
    fn push_command(&mut self, byte: u8) {
        //! Authority: Panasonic FZ-1 Technical Guide (US), section 4-3-3, p.4-8.
        self.command.push(byte);
        // Every command sent to the drive is seven bytes but Abort, whose
        // length the guide leaves out; an Abort packet waits for the host's
        // boundary. An opcode the guide does not list is still seven bytes:
        // the drive refuses it, which is a different answer from a length
        // the host had to guess.
        let complete = match self.command.first().copied().and_then(Operation::from_code) {
            Some(operation) => operation
                .command_bytes()
                .is_some_and(|length| self.command.len() == length),
            None => self.command.len() == 7,
        };
        if complete {
            let packet = std::mem::take(&mut self.command);
            if let Err(reason) = self.drive.submit(&packet) {
                // Keep the packet so the host can retry it once the drive is
                // free; refuse further command bytes until then.
                self.command = packet;
                self.error = Some(reason);
                self.drive.counters.refused_commands += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Section 4-3-3: all commands are seven bytes but Abort.
    fn command(opcode: u8) -> [u8; 7] {
        [opcode, 0x08, 0x92, 0x13, 0x74, 0x55, 0xa6]
    }

    fn selected(chunk: usize) -> CdRom {
        let mut endpoint = CdRom::new(NonZeroUsize::new(chunk).unwrap());
        endpoint.transact(Transaction::Selection, 0);
        endpoint
    }

    #[test]
    fn commands_are_framed_and_their_replies_travel_out_in_order() {
        //! Authority: Panasonic FZ-1 Technical Guide (US), sections 4-2, 4-3-3;
        //! WO 94/16382, Detailed Description, II.C–K.
        let mut endpoint = selected(1);
        // A command written to another device does not reach this one.
        let mut other = CdRom::new(NonZeroUsize::new(1).unwrap());
        other.transact(Transaction::Selection, 3);
        assert_eq!(
            other.transact(Transaction::WriteCommand, 0x83),
            Response::default()
        );
        assert_eq!(other.pending(), None);

        // Seven bytes make one command; six do not.
        for byte in &command(0x83)[..6] {
            endpoint.transact(Transaction::WriteCommand, *byte);
        }
        assert_eq!(endpoint.pending(), None);
        endpoint.transact(Transaction::WriteCommand, command(0x83)[6]);
        assert_eq!(endpoint.pending(), Some(Operation::ReadIdentification));

        // Read Identification returns tag, ten payload bytes, Status Byte.
        endpoint.complete(&[0; 10], Some(0)).unwrap();
        assert_eq!(endpoint.pending(), None);
        let mut reply = Vec::new();
        while let Some(ReadByte::Value(byte)) = endpoint.transact(Transaction::ReadStatus, 0).data {
            reply.push(byte);
        }
        assert_eq!(reply, vec![0x83, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        // An empty status FIFO reads as undefined data, not as zero.
        assert_eq!(
            endpoint.transact(Transaction::ReadStatus, 0).data,
            Some(ReadByte::Undefined)
        );

        // Read Data: the host supplies the bytes; the endpoint delivers them.
        for byte in &command(0x10) {
            endpoint.transact(Transaction::WriteCommand, *byte);
        }
        assert_eq!(endpoint.pending(), Some(Operation::ReadData));
        endpoint.refill(&[0xa5, 0x5a]).unwrap();
        assert_eq!(
            endpoint.transact(Transaction::ReadData, 0).data,
            Some(ReadByte::Value(0xa5))
        );
        assert_eq!(
            endpoint.transact(Transaction::ReadData, 0).data,
            Some(ReadByte::Value(0x5a))
        );
        assert_eq!(
            endpoint.transact(Transaction::ReadData, 0).data,
            Some(ReadByte::Undefined)
        );
        endpoint.complete(&[], Some(0)).unwrap();
        assert_eq!(
            endpoint.transact(Transaction::ReadStatus, 0).data,
            Some(ReadByte::Value(0x10))
        );

        // An undocumented opcode is refused, and no command is left pending.
        for byte in &command(0x7f) {
            endpoint.transact(Transaction::WriteCommand, *byte);
        }
        assert_eq!(endpoint.pending(), None);
        assert!(endpoint.error().is_some());
        // A refused command blocks framing; RDY- still reports media access,
        // not command acceptance (patent II.G).
        assert_eq!(
            endpoint.transact(Transaction::WriteCommand, 0x00).ready_low,
            Some(true)
        );
        assert_eq!(endpoint.command, command(0x7f));

        // Abort has no documented length: the packet waits for the host.
        let mut endpoint = selected(1);
        endpoint.transact(Transaction::WriteCommand, 0x08);
        assert_eq!(endpoint.pending(), None);
        assert!(endpoint.error().is_none());
        endpoint.transact(Transaction::WriteCommand, 0x11);
        assert_eq!(endpoint.pending(), None);
        for byte in [0x22; 5] {
            endpoint.transact(Transaction::WriteCommand, byte);
        }
        assert_eq!(endpoint.pending(), None); // seven bytes still await boundary
                                              // The host states the boundary and the packet is submitted as one.
        endpoint.submit_delimited().unwrap();
        assert_eq!(endpoint.pending(), Some(Operation::Abort));
    }

    #[test]
    fn poll_reports_status_data_and_media_conditions() {
        //! Authority: WO 94/16382, Detailed Description, II.F, pp.14–15;
        //! Panasonic FZ-1 Technical Guide (US), section 4-3-3.
        let mut endpoint = selected(2);
        // Media access is set until the host acknowledges it away.
        assert_eq!(endpoint.poll() & 0x04, 0x04);
        assert_eq!(endpoint.poll() & 0x10, 0x10); // status FIFO empty
        assert_eq!(endpoint.poll() & 0x20, 0x20); // data FIFO below the chunk
        endpoint.transact(Transaction::WritePoll, 0x04);
        assert_eq!(endpoint.poll() & 0x04, 0);

        for byte in &command(0x10) {
            endpoint.transact(Transaction::WriteCommand, *byte);
        }
        endpoint.refill(&[1, 2]).unwrap();
        assert_eq!(endpoint.poll() & 0x20, 0); // a full chunk is ready
        endpoint.complete(&[], Some(0)).unwrap();
        assert_eq!(endpoint.poll() & 0x10, 0); // status FIFO is not empty
        assert_eq!(
            endpoint.transact(Transaction::ReadPoll, 0).data,
            Some(ReadByte::Value(endpoint.poll()))
        );
        endpoint.media_available();
        assert_eq!(endpoint.poll() & 0x04, 0x04);
    }

    #[test]
    fn mounted_read_bytes_cross_the_bus_before_host_status() {
        //! Authority: Panasonic FZ-1 Technical Guide (US), §§4-2,4-3-1,4-3-3;
        //! WO 94/16382, Detailed Description, II.C–F.
        let mut endpoint = selected(3);
        endpoint
            .drive()
            .mount(std::io::Cursor::new([0x91, 0x82, 0x73, 0x64]))
            .unwrap();
        for byte in command(0x10) {
            endpoint.transact(Transaction::WriteCommand, byte);
        }
        endpoint.drive().refill_from_medium(1, 3).unwrap();
        assert_eq!(endpoint.poll() & 0x30, 0x10);
        for byte in [0x82, 0x73, 0x64] {
            assert_eq!(
                endpoint.transact(Transaction::ReadData, 0).data,
                Some(ReadByte::Value(byte))
            );
            assert_eq!(endpoint.poll() & 0x30, 0x30);
        }
        assert_eq!(endpoint.pending(), Some(Operation::ReadData));
        endpoint.complete(&[], Some(0xe1)).unwrap();
        assert_eq!(endpoint.poll() & 0x30, 0x20);
        for byte in [0x10, 0xe1] {
            assert_eq!(
                endpoint.transact(Transaction::ReadStatus, 0).data,
                Some(ReadByte::Value(byte))
            );
        }
        assert_eq!(endpoint.poll() & 0x30, 0x30);
    }
}
