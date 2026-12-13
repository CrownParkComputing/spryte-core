// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0

//! Authority: Opera Hardware Specification, 18 August 1993, §§3.22.3–3.22.5.
//!
//! System device rules around the existing patent transport. No new wire
//! framing, command encoding or address-assignment algorithm is introduced.

use super::poll::Poll;
use super::{Device, Identification, ReadByte, Response, Transaction};
use std::num::NonZeroUsize;

/// Canonical selection byte. Unspecified/reserved bits 4–6 are chosen zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Address(u8);

/// PDF p.107 says x'8F', not the brief's x'BF'. This is buffer logic, not a drive.
pub const EXPANSION_BUFFERS: Address = Address(0x8f);

impl Address {
    pub fn new(number: u8, external: bool) -> Result<Self, &'static str> {
        //! Authority: Opera Hardware Specification, §§3.22.3, 3.22.5, pp.105–107.
        if number >= 15 {
            return Err("peripherals use device numbers 0..14; 15 is expansion buffers");
        }
        Ok(Self(number | (u8::from(external) << 7)))
    }

    pub fn number(self) -> u8 {
        //! Authority: Opera Hardware Specification, §3.22.3, p.105.
        self.0 & 0x0f
    }

    pub fn selection(self) -> u8 {
        //! Authority: Opera Hardware Specification, §§3.22.3, 3.22.5, pp.105–107.
        self.0
    }
}

/// Broadcast each completed bus strobe to every peripheral, including those
/// not selected: ANY write synchronizes device status. Before broadcasting,
/// the host must apply `Dipir::check`; afterwards it reports selected command/
/// poll-write RDY to `Dipir::report`. Bit 7 selects host timing, not this device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Peripheral {
    transport: Device,
    pub identification: Identification,
    pub poll: Poll,
    onboard_first: bool,
    external: bool,
}

impl Peripheral {
    /// Identity, FIFO sizes and physical placement are supplied by the device
    /// specification; §3.22 gives no CD-ROM manufacturer/device ID constants.
    pub fn new(
        fifo_bytes: NonZeroUsize,
        chunk_bytes: NonZeroUsize,
        identification: Identification,
        onboard_first: bool,
        external: bool,
    ) -> Self {
        //! Authority: Opera Hardware Specification, §§3.22.3–3.22.4, pp.105–107.
        Self {
            transport: Device::new(fifo_bytes, chunk_bytes),
            identification,
            poll: Poll::new(),
            onboard_first,
            external,
        }
    }

    /// Supply the previous endpoint's pre-strobe IDOUT, as for `Device`.
    pub fn assignment_strobe(&mut self, idin_high: bool) -> Result<bool, &'static str> {
        //! Authority: Opera Hardware Specification, §3.22.3, p.105.
        // The patent endpoint permits 0..15. The system spec reserves 15 and
        // explicitly stops an unconfigured counter there, with IDOUT false.
        if self.transport.address.is_none() && self.transport.low_strobes >= 15 {
            return Ok(false);
        }
        self.transport.assignment_strobe(idin_high)
    }

    pub fn address(&self) -> Option<Address> {
        //! Authority: Opera Hardware Specification, §§3.22.3–3.22.4, pp.105–107.
        let number = self.transport.address()?;
        // Only the on-board first device may respond at zero. A late device
        // latching zero must declare itself invalid, even with IDOUT high.
        if number == 0 && !self.onboard_first {
            return None;
        }
        Address::new(number, self.external).ok()
    }

    pub fn idout(&self) -> bool {
        //! Authority: Opera Hardware Specification, §3.22.3, p.105.
        self.transport.idout()
    }

    pub fn supports(transaction: Transaction) -> bool {
        //! Authority: Opera Hardware Specification, §3.22.4; WO 94/16382, II.D.
        transaction != Transaction::Reserved
    }

    /// Selected byte transfers reuse the patent FIFOs. Poll is the hardware
    /// specification's descriptive register, deliberately separate from the
    /// patent's different poll layout. Reads do not synchronize status.
    pub fn transact(&mut self, transaction: Transaction, adb: u8) -> Response {
        //! Authority: Opera Hardware Specification, §§3.22.1–3.22.4, pp.103–107.
        use Transaction::*;
        let write = matches!(
            transaction,
            Selection | WritePoll | WriteCommand | WriteData
        );
        if transaction == Selection {
            self.transport.transact(transaction, adb);
            if self.address().is_none() {
                self.transport.selected = false;
            }
        }
        let selected = self.transport.selected && self.address().is_some();
        let response = if !selected || !Self::supports(transaction) {
            Response::default()
        } else {
            match transaction {
                ReadPoll => Response {
                    data: Some(ReadByte::Value(self.poll.read())),
                    ready_low: Some(true),
                    overflow: false,
                },
                WritePoll => Response {
                    ready_low: Some(self.poll.media_access()),
                    ..Response::default()
                },
                WriteCommand => {
                    let mut response = self.transport.transact(transaction, adb);
                    response.ready_low = Some(self.poll.media_access());
                    response
                }
                _ => self.transport.transact(transaction, adb),
            }
        };
        if write {
            self.poll
                .write_strobe((selected && transaction == WritePoll).then_some(adb));
        }
        response
    }

    /// Service the existing seven-byte identification command and reply format.
    pub fn identify(&mut self) -> Result<bool, &'static str> {
        //! Authority: Opera Hardware Specification, §3.22.3; WO 94/16382, II.K.
        self.transport.identify(self.identification)
    }

    /// Synchronize the documented device-valid inputs from this endpoint's
    /// FIFOs. A later bus write copies them into the readable poll register.
    pub fn refresh_poll_valid(&mut self) {
        //! Authority: Opera Hardware Specification, §3.22.4, p.107.
        self.poll.set_valid(
            !self.transport.status.is_empty(),
            self.transport.data.len() >= self.transport.chunk,
            self.transport.writes.len() < self.transport.capacity,
        );
    }

    /// Bytes currently available to an expansion-DMA read.
    pub fn available_data(&self) -> usize {
        //! Authority: Opera Hardware Specification, §§3.13.4, 3.22.4.
        self.transport.data.len()
    }

    /// Drive-side FIFO service (`take_command`, `return_data`, `complete`, etc.).
    /// Host strobes must use `Peripheral::transact`, not this transport accessor.
    pub fn transport(&mut self) -> &mut Device {
        //! Authority: Opera Hardware Specification, §3.22.4; WO 94/16382, II.C–K.
        &mut self.transport
    }

    pub fn bus_reset(&mut self) {
        //! Authority: Opera Hardware Specification, §§3.22.1, 3.22.3–3.22.4.
        self.transport.power_reset();
        self.poll.bus_reset();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn devices_identify_and_reserve_the_buffer_address() {
        //! Authority: Opera Hardware Specification, §§3.22.3–3.22.5, pp.105–107.
        use Transaction::*;
        let identity = Identification {
            manufacturer: [1, 2],
            device: [3, 4],
            revision: [5, 6],
            flags: [0, 0],
            driver_words: [0, 0],
        };
        let mut devices: Vec<_> = (0..18)
            .map(|i| {
                Peripheral::new(
                    NonZeroUsize::new(16).unwrap(),
                    NonZeroUsize::new(1).unwrap(),
                    identity,
                    i == 0,
                    i != 0,
                )
            })
            .collect();
        for device in &mut devices {
            assert_eq!(device.address(), None);
            assert_eq!(device.transact(ReadPoll, 0), Response::default());
        }
        // Exactly the software's 17 select strobes; no alternate assignment.
        for _ in 0..17 {
            let mut idin = true;
            for device in &mut devices {
                let previous = device.idout();
                device.assignment_strobe(idin).unwrap();
                device.transact(Selection, 0);
                idin = previous;
            }
        }
        for (i, device) in devices.iter().enumerate() {
            if i < 15 {
                let address = device.address().unwrap();
                assert_eq!(address.number(), i as u8);
                assert_eq!(address.selection(), i as u8 | if i == 0 { 0 } else { 0x80 });
                assert!(device.idout());
            } else {
                assert_eq!(device.address(), None);
                assert!(!device.idout());
            }
        }
        // Saturation survives extra strobes and IDIN subsequently going high.
        for device in &mut devices[15..] {
            for _ in 0..32 {
                assert!(!device.assignment_strobe(true).unwrap());
            }
            device.transact(Selection, EXPANSION_BUFFERS.selection());
            assert_eq!(device.transact(ReadPoll, 0), Response::default());
        }
        assert_eq!(EXPANSION_BUFFERS.selection(), 0x8f);
        assert_eq!(EXPANSION_BUFFERS.number(), 15);
        assert!(Address::new(15, true).is_err());
        assert!(Address::new(255, false).is_err());

        let device = &mut devices[1];
        // Selection still compares the existing low four bits, independently
        // of bit 7's timing hint; buffer routing is outside this endpoint.
        for selection in [0x01, 0x81, 0xf1] {
            device.transact(Selection, selection);
            assert_eq!(
                device.transact(ReadPoll, 0).data,
                Some(ReadByte::Value(0x80))
            );
        }
        for transaction in [
            WritePoll,
            ReadPoll,
            Selection,
            WriteCommand,
            ReadStatus,
            WriteData,
            ReadData,
        ] {
            assert!(Peripheral::supports(transaction));
        }
        assert!(!Peripheral::supports(Reserved));
        for byte in super::super::READ_IDENTIFICATION {
            device.transact(WriteCommand, byte);
        }
        assert!(device.identify().unwrap());
        for byte in identity.bytes().into_iter().chain([0]) {
            assert_eq!(
                device.transact(ReadStatus, 0).data,
                Some(ReadByte::Value(byte))
            );
        }
        device.transact(WriteData, 0x5a);
        assert_eq!(device.transport().take_written_data(), Some(0x5a));
        device.transport().return_data(&[0xa5]).unwrap();
        assert_eq!(
            device.transact(ReadData, 0).data,
            Some(ReadByte::Value(0xa5))
        );
        device.transact(Selection, 2);
        assert_eq!(device.transact(ReadData, 0), Response::default());

        // A newly attached non-first endpoint latches zero but cannot respond.
        device.bus_reset();
        device.assignment_strobe(true).unwrap();
        assert_eq!(device.address(), None);
        device.transact(Selection, 0);
        assert_eq!(device.transact(ReadPoll, 0), Response::default());
    }
}
