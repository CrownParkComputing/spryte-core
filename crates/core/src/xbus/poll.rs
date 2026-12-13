// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0

//! Authority: Opera Hardware Specification, 18 August 1993, §§3.22.1–3.22.4.
//!
//! Atomic write strobes synchronize asynchronous device signals. The descriptive
//! D0–D7 layout on p.107 is NOT the patent transport's poll-bit definition;
//! the specification explicitly defers final bit definitions to another spec.

use super::devices::Address;
use super::Transaction;

pub const STATUS_INTERRUPT_ENABLE: u8 = 1;
pub const READ_INTERRUPT_ENABLE: u8 = 1 << 1;
pub const WRITE_INTERRUPT_ENABLE: u8 = 1 << 2;
pub const LOCAL_RESET: u8 = 1 << 3;
pub const STATUS_VALID: u8 = 1 << 4;
pub const READ_CHUNK_VALID: u8 = 1 << 5;
pub const WRITE_CHUNK_VALID: u8 = 1 << 6;
pub const MEDIA_ACCESS: u8 = 1 << 7;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Poll {
    control: u8,
    valid: u8,
    device_valid: u8,
    // The device's asynchronous DOOR/MDAFF and its synchronized reporting bit.
    media_change: bool,
    media_access: bool,
}

impl Poll {
    pub fn new() -> Self {
        //! Authority: Opera Hardware Specification, §§3.22.1–3.22.2, 3.22.4.
        Self {
            control: 0,
            valid: 0,
            device_valid: 0,
            media_change: true,
            media_access: true,
        }
    }

    pub fn bus_reset(&mut self) {
        //! Authority: Opera Hardware Specification, §§3.22.1, 3.22.4, pp.103,107.
        self.control = 0;
        self.valid = 0;
        self.media_change = true;
        self.media_access = true;
    }

    /// Door/tray closure, power-up or reset. No poll bit changes until a write.
    pub fn media_changed(&mut self) {
        //! Authority: Opera Hardware Specification, §§3.22.1–3.22.2, pp.103–104.
        self.media_change = true;
    }

    /// Logical asserted signals, not inferred electrical polarities. The caller
    /// supplies device status/chunk conditions; FIFO thresholds are device-specific.
    pub fn set_valid(&mut self, status: bool, read_chunk: bool, write_chunk: bool) {
        //! Authority: Opera Hardware Specification, §3.22.4, p.107.
        self.device_valid =
            u8::from(status) << 4 | u8::from(read_chunk) << 5 | u8::from(write_chunk) << 6;
    }

    /// Trailing edge of ANY write, regardless of selected address. Some(value)
    /// means this particular endpoint received a poll/control write.
    pub fn write_strobe(&mut self, poll_write: Option<u8>) {
        //! Authority: Opera Hardware Specification, §§3.22.1–3.22.2, 3.22.4.
        self.valid = self.device_valid;
        self.media_access |= self.media_change;
        if let Some(value) = poll_write {
            let reset_released = self.local_reset() && value & LOCAL_RESET == 0;
            self.control = value & 0x0f;
            // Same-strobe set/clear priority is unspecified. Explicit CPU
            // acknowledgement wins, clearing both source and reporting latch.
            if value & MEDIA_ACCESS != 0 {
                self.media_change = false;
                self.media_access = false;
            }
            // Reset release is a fresh device event after the write edge;
            // report it on the next write. No interface state is reset here.
            if reset_released {
                self.media_changed();
            }
        }
    }

    pub fn read(&self) -> u8 {
        //! Authority: Opera Hardware Specification, §3.22.4, p.107.
        self.control | self.valid | u8::from(self.media_access) << 7
    }

    pub fn media_access(&self) -> bool {
        //! Authority: Opera Hardware Specification, §§3.22.1–3.22.2, pp.103–104.
        self.media_access
    }

    /// Device reset output. Bus reset is a separate event; local reset must not
    /// clear interface ID, poll controls, synchronized status or FIFO storage.
    pub fn local_reset(&self) -> bool {
        //! Authority: Opera Hardware Specification, §3.22.4, p.107.
        self.control & LOCAL_RESET != 0
    }
}

impl Default for Poll {
    fn default() -> Self {
        //! Authority: Opera Hardware Specification, §3.22.4, p.107.
        Self::new()
    }
}

/// Read-select is named by the system protection table, but the patent reserves
/// its possible wire code. Keep it a host operation; invent no wire encoding.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    ReadSelect,
    Bus(Transaction),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Initiator {
    Cpu,
    Dma,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Denied {
    CpuTimeoutAbort,
    DmaHalt,
}

#[derive(Debug, Default)]
pub struct Dipir {
    addresses: [Option<Address>; 2],
    interrupt: bool,
    protection: bool,
}

impl Dipir {
    /// Hardware observation of the selected device's media-change RDY signal,
    /// not a CPU register write. Repeated reports of DIPIR1 do not fill DIPIR2.
    pub fn report(&mut self, address: Address) {
        //! Authority: Opera Hardware Specification, §3.22.1, pp.103–104.
        self.protection = true;
        match self.addresses[0] {
            None => {
                self.addresses[0] = Some(address);
                self.interrupt = true;
            }
            Some(first) if first.number() != address.number() => {
                // The text does not guard against DIPIR2 already being on:
                // literally retain the latest non-first reporting address.
                self.addresses[1] = Some(address);
            }
            _ => {}
        }
    }

    pub fn addresses(&self) -> [Option<Address>; 2] {
        //! Authority: Opera Hardware Specification, §3.22.1, pp.103–104.
        self.addresses
    }

    pub fn interrupt_pending(&self) -> bool {
        //! Authority: Opera Hardware Specification, §3.22.1, pp.103–104.
        self.interrupt
    }

    pub fn clear_interrupt(&mut self) {
        //! Authority: Opera Hardware Specification, §3.22.1, p.104.
        self.interrupt = false;
    }

    /// Poll acknowledgement must precede this host action. This clears system
    /// protection only; the latched addresses remain readable in the DIPIR
    /// words so the post-reset dipir code can learn the boot unit. Interrupt
    /// clearing remains independent, as the passage permits.
    pub fn soft_reset_and_clear(&mut self) {
        //! Authority: Opera Hardware Specification, §3.22.1, p.104.
        self.protection = false;
    }

    /// Call BEFORE emitting a bus strobe. A denied access must not reach any
    /// endpoint. Compare device numbers, so a timing-bit alias cannot bypass
    /// protection; the comparator's exact bit width is not specified here.
    pub fn check(
        &self,
        address: Address,
        access: Access,
        initiator: Initiator,
    ) -> Result<(), Denied> {
        //! Authority: Opera Hardware Specification, §3.22.1, p.104 table.
        if !self.protection {
            return Ok(());
        }
        let select = matches!(
            access,
            Access::ReadSelect | Access::Bus(Transaction::Selection)
        );
        let poll = matches!(
            access,
            Access::Bus(Transaction::ReadPoll | Transaction::WritePoll)
        );
        let allowed = match self.addresses {
            [None, _] => true,
            [Some(first), None] => select || poll || first.number() != address.number(),
            [Some(first), Some(second)] => {
                select
                    || (poll
                        && (first.number() == address.number()
                            || second.number() == address.number()))
            }
        };
        if allowed {
            Ok(())
        } else {
            Err(match initiator {
                Initiator::Cpu => Denied::CpuTimeoutAbort,
                Initiator::Dma => Denied::DmaHalt,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xbus::devices::Peripheral;
    use crate::xbus::{Identification, ReadByte};
    use std::num::NonZeroUsize;

    #[test]
    fn poll_latches_media_changes_and_dipir_protects_transactions() {
        //! Authority: Opera Hardware Specification, §§3.22.1–3.22.4, pp.103–107.
        use Transaction::*;
        let mut device = Peripheral::new(
            NonZeroUsize::new(16).unwrap(),
            NonZeroUsize::new(1).unwrap(),
            Identification {
                manufacturer: [0; 2],
                device: [0; 2],
                revision: [0; 2],
                flags: [0; 2],
                driver_words: [0; 2],
            },
            true,
            false,
        );
        device.assignment_strobe(true).unwrap();
        let address = device.address().unwrap();
        device.transact(Selection, address.selection());
        assert_eq!(device.poll.read(), MEDIA_ACCESS);
        let mut dipir = Dipir::default();
        let response = device.transact(WritePoll, 0);
        assert_eq!(response.ready_low, Some(true));
        dipir.report(address);
        assert_eq!(dipir.addresses(), [Some(address), None]);
        assert!(dipir.interrupt_pending());
        // Writing zero, poll reads and interrupt acknowledgement cannot clear
        // the media latch or the system's protection.
        assert_eq!(
            device.transact(ReadPoll, 0).data,
            Some(ReadByte::Value(MEDIA_ACCESS))
        );
        dipir.clear_interrupt();
        dipir.report(address);
        assert!(!dipir.interrupt_pending());
        assert_eq!(dipir.addresses(), [Some(address), None]);

        device.transact(WritePoll, MEDIA_ACCESS);
        assert_eq!(device.poll.read(), 0);
        assert_eq!(dipir.addresses(), [Some(address), None]);
        dipir.soft_reset_and_clear();
        // Protection clears, but the latched address persists: the
        // post-reset dipir reader learns the boot unit from DIPIR1.
        assert_eq!(dipir.addresses(), [Some(address), None]);
        device.transact(Selection, 3); // another device is selected
        device.poll.set_valid(true, false, true);
        device.poll.media_changed(); // asynchronous door/tray closure
        assert_eq!(device.poll.read(), 0);
        device.transact(ReadPoll, 0); // reads cannot synchronize it
        assert_eq!(device.poll.read(), 0);
        device.transact(WriteData, 0); // ANY write, including to another device
        assert_eq!(
            device.poll.read(),
            STATUS_VALID | WRITE_CHUNK_VALID | MEDIA_ACCESS
        );
        device.poll.set_valid(false, true, false);
        device.transact(ReadData, 0);
        assert_eq!(
            device.poll.read(),
            STATUS_VALID | WRITE_CHUNK_VALID | MEDIA_ACCESS
        );
        device.transact(Selection, address.selection());
        assert_eq!(device.poll.read(), READ_CHUNK_VALID | MEDIA_ACCESS);
        assert_eq!(device.transact(WriteCommand, 0x42).ready_low, Some(true));
        dipir.report(address);
        // Control writes remain effective while media-change RDY is asserted.
        device.transact(WritePoll, 0xff);
        assert_eq!(device.poll.read(), 0x0f | READ_CHUNK_VALID);
        assert!(device.poll.local_reset());
        assert_eq!(device.address(), Some(address));
        assert_eq!(device.transport().take_command(), Some(0x42));
        device.transact(WritePoll, 0); // local reset release causes media change
        assert!(!device.poll.local_reset());
        assert_eq!(device.poll.read(), READ_CHUNK_VALID);
        device.transact(WriteData, 0x12);
        assert_eq!(device.poll.read(), READ_CHUNK_VALID | MEDIA_ACCESS);
        device.transact(WritePoll, MEDIA_ACCESS);
        device.transact(WriteData, 0x13);
        assert_eq!(device.poll.read(), READ_CHUNK_VALID); // no hidden reassertion
        device.bus_reset();
        assert_eq!(device.poll.read(), MEDIA_ACCESS);
        assert_eq!(device.address(), None);

        let second = Address::new(1, true).unwrap();
        let other = Address::new(2, true).unwrap();
        let operations = [
            Access::ReadSelect,
            Access::Bus(Selection),
            Access::Bus(WritePoll),
            Access::Bus(ReadPoll),
            Access::Bus(WriteCommand),
            Access::Bus(ReadStatus),
            Access::Bus(WriteData),
            Access::Bus(ReadData),
            Access::Bus(Reserved),
        ];
        // Assert every cell of the published table for all sixteen numbers,
        // both initiators, including reserved device 15 and timing-bit aliases.
        let all_addresses: Vec<_> = (0..15)
            .flat_map(|number| {
                [
                    Address::new(number, false).unwrap(),
                    Address::new(number, true).unwrap(),
                ]
            })
            .chain([crate::xbus::devices::EXPANSION_BUFFERS])
            .collect();
        for pending in 0..=2 {
            let mut state = Dipir::default();
            if pending >= 1 {
                state.report(address);
            }
            if pending == 2 {
                state.report(second);
            }
            for target in &all_addresses {
                for (i, operation) in operations.iter().enumerate() {
                    let expected = match pending {
                        0 => true,
                        1 => i < 4 || target.number() != 0,
                        2 => i < 2 || (i < 4 && target.number() <= 1),
                        _ => unreachable!(),
                    };
                    for (initiator, denied) in [
                        (Initiator::Cpu, Denied::CpuTimeoutAbort),
                        (Initiator::Dma, Denied::DmaHalt),
                    ] {
                        assert_eq!(
                            state.check(*target, *operation, initiator),
                            if expected { Ok(()) } else { Err(denied) }
                        );
                    }
                }
            }
        }
        dipir.report(second);
        assert_eq!(dipir.addresses(), [Some(address), Some(second)]);
        dipir.report(address);
        assert_eq!(dipir.addresses(), [Some(address), Some(second)]);
        dipir.report(other); // literal rule 2: latest non-first address
        assert_eq!(dipir.addresses(), [Some(address), Some(other)]);
        let mut state = Dipir::default();
        state.report(address);
        state.soft_reset_and_clear();
        assert!(state.interrupt_pending()); // interrupt clear is independent
    }
}
