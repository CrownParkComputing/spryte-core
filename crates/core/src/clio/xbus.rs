// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0

//! CLIO's register-facing expansion-bus controller.
//!
//! Authority: Opera Hardware Addresses (1993-10-20), section 2.4, pp.30-32;
//! Opera Hardware Specification (1993-08-18), sections 3.22.3-3.22.5,
//! pp.105-107; Panasonic FZ-1 Technical Guide (US), sections 4-2, 4-3.

use crate::xbus::cd_rom::CdRom;
use crate::xbus::devices::{Address, EXPANSION_BUFFERS};
use crate::xbus::poll::{Access, Dipir, Initiator};
use crate::xbus::{ReadByte, Response, Transaction};
use std::num::NonZeroUsize;

pub const SEL: u32 = 0x0500;
pub const POLL: u32 = 0x0540;
pub const CMDSTAT: u32 = 0x0580;
pub const DATA: u32 = 0x05c0;

// These are CLIO expansion-cycle windows, not a separate CD register map.
// Addresses §2.4 pp.31–32 defines their CPU addresses; Technical Guide
// §4-2-2 assigns the internal drive to device 0 behind the OSA. The corpus
// does not specify the remaining OSA arbitration or CD reply/parameter rules.

const ARMCTLRQ: u32 = 1 << 6;
const ARMCTL: u32 = 1 << 7;
const DMAWR: u32 = 1 << 9;
pub(crate) const DMAACT: u32 = 1 << 10;
pub(crate) const DMAON: u32 = 1 << 11;
const DMARST: u32 = 1 << 14;
const EXPRST: u32 = 1 << 15;

/// The single on-board OSA endpoint and device-15 buffer logic exposed by an
/// FZ-1-sized machine. Device identity values are not specified by the corpus.
#[derive(Debug)]
pub struct Xbus {
    device0: CdRom,
    dipir: Dipir,
    selected_device: u8,
    error: Option<&'static str>,
    denied: bool,
    /// Host instrumentation; never read by emulated behaviour.
    pub counters: crate::counters::Xbus,
}

impl Default for Xbus {
    fn default() -> Self {
        Self::new()
    }
}

impl Xbus {
    pub fn new() -> Self {
        //! Authority: Opera Hardware Specification, §§3.22.3-3.22.5, pp.105-107;
        //! Panasonic FZ-1 Technical Guide (US), §4-2-2, p.4-4.
        // No power-on report: the device's media-change latch reports on the
        // first host write strobe (§3.22.2), which fills DIPIR1 and raises the
        // interrupt with a handler context already running.
        Self {
            // One byte is a host threshold, not a documented CD chunk size.
            device0: CdRom::new(NonZeroUsize::new(1).unwrap()),
            dipir: Dipir::default(),
            selected_device: 0,
            error: None,
            denied: false,
            counters: crate::counters::Xbus::default(),
        }
    }

    pub fn reset(&mut self) {
        //! Authority: Opera Hardware Specification, §§3.22.3-3.22.4, pp.105-107.
        self.device0.bus_reset();
        self.dipir = Dipir::default();
        self.selected_device = 0;
        self.error = None;
        self.denied = false;
    }

    pub fn selected_device(&self) -> u8 {
        self.selected_device
    }

    pub fn device0(&self) -> &CdRom {
        &self.device0
    }

    pub fn device0_mut(&mut self) -> &mut CdRom {
        //! Authority: Panasonic FZ-1 Technical Guide (US), §4-2, p.4-4.
        &mut self.device0
    }

    pub fn error(&self) -> Option<&'static str> {
        //! Authority: Panasonic FZ-1 Technical Guide (US), §4-3-3;
        //! missing protocol values are host refusals, not hardware Status Bytes.
        self.error.or(self.device0.error())
    }

    /// The last CPU expansion access was denied by DIPIR protection: a bus
    /// timeout, delivered to the CPU as a data abort rather than a stop.
    pub(crate) fn take_denied(&mut self) -> bool {
        std::mem::take(&mut self.denied)
    }

    pub fn set_control(&mut self, value: u32, expansion_control: &mut u32) -> bool {
        //! Authority: Opera Hardware Addresses, section 2.4, p.30.
        if value & EXPRST != 0 {
            self.reset();
        }
        if value & DMARST != 0 {
            // DMARST is a pulse, not a retained control bit.
            *expansion_control &= !(DMAON | DMARST);
        }
        value & EXPRST != 0
    }

    pub fn select(&mut self, value: u8, expansion_control: &mut u32) -> bool {
        //! Authority: Opera Hardware Addresses, section 2.4, pp.31-32;
        //! Opera Hardware Specification, §3.22.3, pp.105-106.
        self.selected_device = value;
        self.counters.selections += 1;
        // WRSEL requests control and its completed atomic cycle grants it.
        *expansion_control = (*expansion_control & !ARMCTLRQ) | ARMCTL;
        if *expansion_control & EXPRST == 0 {
            // The guide fixes the on-board drive at zero. This atomic adapter
            // models neither downstream address assignment nor arbitration.
            self.device0.transact(Transaction::Selection, value);
        }
        self.exint_asserted()
    }

    /// Read or write one CLIO expansion-cycle window. Returns the bus value
    /// (upper 24 bits are zero) and the current EXINT level.
    pub fn transact(&mut self, offset: u32, write: Option<u8>) -> Option<(u32, bool)> {
        //! Authority: Opera Hardware Addresses, section 2.4, pp.31-32;
        //! Opera Hardware Specification, §3.22.4, p.107.
        let transaction = match (offset, write.is_some()) {
            (POLL..=0x057f, false) => Transaction::ReadPoll,
            (POLL..=0x057f, true) => Transaction::WritePoll,
            (CMDSTAT..=0x05bf, false) => Transaction::ReadStatus,
            (CMDSTAT..=0x05bf, true) => Transaction::WriteCommand,
            (DATA..=0x05ff, false) => Transaction::ReadData,
            (DATA..=0x05ff, true) => Transaction::WriteData,
            _ => return None,
        };
        self.counters.transactions += 1;
        if self.selected_device & 0x0f == EXPANSION_BUFFERS.number() {
            // Device 15 is buffer logic. With no overflow/hot-plug state it
            // reports a zero poll byte and does not fabricate FIFO behaviour.
            return Some((0, self.exint_asserted()));
        }
        if self.selected_device & 0x8f != 0 {
            // Only the on-board drive (internal device zero) and buffer
            // logic respond. A transaction to an absent device finds no
            // responder and stretches into the CPU timeout abort the OS
            // enumeration wraps in CatchDataAborts (ABT_CLIOT).
            self.denied = true;
            self.counters.denied += 1;
            return Some((0, self.exint_asserted()));
        }
        let address = Address::new(self.selected_device & 0x0f, false).unwrap();
        if self
            .dipir
            .check(address, Access::Bus(transaction), Initiator::Cpu)
            .is_err()
        {
            // Denied cycles stretch into a CPU timeout abort (CLIOT); the
            // cycle reaches no endpoint, so report it to the bus instead of
            // an error stop.
            self.denied = true;
            self.counters.denied += 1;
            return Some((0, self.exint_asserted()));
        }
        // The window carries the host poll-register layout while the
        // endpoint speaks the patent's wire byte (§3.22.4, p.107 vs.
        // WO 94/16382 II.F). Poll writes and reads translate between them.
        let mut response = if transaction == Transaction::WritePoll {
            let host = write.unwrap_or(0);
            self.counters.poll_writes += 1;
            self.counters.poll_bits_seen |= u32::from(host);
            let ready_low = self.device0.write_host_poll(host);
            Response {
                ready_low: Some(ready_low),
                ..Response::default()
            }
        } else {
            self.device0.transact(transaction, write.unwrap_or(0))
        };
        if transaction == Transaction::ReadPoll && response.data.is_some() {
            response.data = Some(ReadByte::Value(self.device0.host_poll()));
        }
        if matches!(
            transaction,
            Transaction::WritePoll | Transaction::WriteCommand
        ) && response.ready_low == Some(true)
        {
            // §3.22.2: selected control/command writes report the synchronized
            // media-change latch on RDY, which the interface turns into DIPIR.
            self.dipir.report(address);
        }
        if response.data == Some(ReadByte::Undefined) {
            // No electrical empty-FIFO byte is documented. A machine must
            // stop rather than let this host placeholder validate program work.
            self.error = Some(match transaction {
                Transaction::ReadStatus => "CD-ROM status FIFO is empty; host reply required",
                _ => "CD-ROM data FIFO is empty; host byte range required",
            });
        }
        if transaction == Transaction::WriteData && response.ready_low.is_some() {
            self.error = Some("CD-ROM commands have no documented input data FIFO");
        }
        let value = match response.data {
            Some(ReadByte::Value(value)) => u32::from(value),
            Some(ReadByte::Undefined) | None => 0,
        };
        Some((value, self.exint_asserted()))
    }

    pub(crate) fn available_dma_data(&self) -> usize {
        //! Authority: Opera Hardware Addresses (1993-10-20), §2.4, pp.30–32.
        if self.selected_device & 0x0f == 0 {
            self.device0.data_pending()
        } else {
            0
        }
    }

    pub(crate) fn take_dma_data(&mut self) -> Option<u8> {
        //! Authority: Opera Hardware Addresses (1993-10-20), §2.4, pp.30–32.
        if self.available_dma_data() == 0 {
            return None;
        }
        match self.device0.transact(Transaction::ReadData, 0).data {
            Some(ReadByte::Value(byte)) => Some(byte),
            Some(ReadByte::Undefined) | None => None,
        }
    }

    pub(crate) fn exint_asserted(&self) -> bool {
        //! Authority: WO 94/16382, Detailed Description, II.F,I; the host poll
        //! byte carries per-FIFO interrupt enables (D0-D2) whose request is the
        //! matching valid bit (D4-D6), as xbusdevice.c's `tpoll` computes it.
        let poll = u32::from(self.device0.host_poll());
        poll & (poll << 4) & 0x70 != 0
    }

    pub(crate) fn dipir_words(&self) -> [u32; 2] {
        //! Authority: Opera Hardware Addresses, section 2.4, p.31.
        let [first, second] = self.dipir.addresses();
        // Portfolio's dipir reads each word as NOSR (bit 14) over a low-byte
        // device selection (clio.h XB_DipirNOSR/XB_DipirMask).
        [
            first.map_or(0, |address| (1 << 14) | u32::from(address.selection())),
            second.map_or(0, |address| (1 << 14) | u32::from(address.selection())),
        ]
    }

    pub(crate) fn dipir_interrupt_pending(&self) -> bool {
        //! Authority: Opera Hardware Specification, §3.22.1, pp.103–104.
        self.dipir.interrupt_pending()
    }

    pub(crate) fn clear_dipir_interrupt(&mut self) {
        //! Authority: Opera Hardware Specification, §3.22.1, p.104.
        self.dipir.clear_interrupt();
    }

    pub(crate) fn clear_dipir(&mut self) {
        //! Authority: Opera Hardware Specification, §3.22.1, p.104.
        self.dipir.soft_reset_and_clear();
    }

    pub(crate) fn dma_from_device(&self, expansion_control: u32) -> bool {
        expansion_control & (DMAON | DMAWR) == DMAON
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clio::{offsets, Clio, Revision, CLIO_ADDR};

    #[test]
    fn register_windows_route_only_device_zero_and_report_fifo_conditions() {
        //! Authority: Opera Hardware Addresses, §2.4, pp.31–32;
        //! Panasonic FZ-1 Technical Guide (US), §§4-2-2,4-3-3;
        //! WO 94/16382, Detailed Description II.F (active-low FIFO conditions).
        // Isolated controller/endpoint test: no CPU, machine or CLIO instance.
        let mut bus = Xbus::new();
        let mut control = 0;
        bus.device0_mut()
            .drive()
            .mount(std::io::Cursor::new([0x71, 0x62]))
            .unwrap();
        for device in 1..=15 {
            bus.select(device, &mut control);
            for byte in [0x10, 0, 0, 0, 0, 0, 0] {
                bus.transact(CMDSTAT, Some(byte)).unwrap();
            }
            assert_eq!(bus.device0_mut().pending(), None);
        }

        bus.select(0, &mut control);
        assert_eq!(bus.transact(POLL, None).unwrap().0, 0xc0);
        bus.transact(0x057c, Some(0x80)).unwrap();
        bus.clear_dipir();
        assert_eq!(bus.transact(POLL, None).unwrap().0, 0x40);
        // Parameters are opaque host fixtures; no sector layout inferred.
        for byte in [0x10, 0, 0, 0, 0, 0] {
            bus.transact(CMDSTAT, Some(byte)).unwrap();
        }
        assert_eq!(bus.device0_mut().pending(), None);
        bus.transact(0x05bc, Some(0)).unwrap();
        assert_eq!(
            bus.device0_mut().pending(),
            Some(crate::drive::Operation::ReadData)
        );
        bus.device0_mut().drive().refill_from_medium(0, 2).unwrap();
        assert_eq!(bus.transact(POLL, None).unwrap().0, 0x60);
        bus.device0_mut().complete(&[], Some(0xd3)).unwrap();
        assert_eq!(bus.transact(POLL, None).unwrap().0, 0x70);

        bus.select(1, &mut control);
        assert_eq!(bus.transact(CMDSTAT, None).unwrap().0, 0);
        assert_eq!(bus.transact(DATA, None).unwrap().0, 0);
        bus.select(0, &mut control);
        assert_eq!(bus.transact(0x05bc, None).unwrap().0, 0x10);
        assert_eq!(bus.transact(CMDSTAT, None).unwrap().0, 0xd3);
        assert_eq!(bus.transact(POLL, None).unwrap().0, 0x60);
        assert_eq!(bus.transact(DATA, None).unwrap().0, 0x71);
        assert_eq!(bus.transact(0x05fc, None).unwrap().0, 0x62);
        assert_eq!(bus.transact(POLL, None).unwrap().0, 0x40);
        assert_eq!(bus.error(), None);
    }

    #[test]
    fn wrsel_grants_armctl_assigns_device0_and_polls_status() {
        //! Authority: Opera Hardware Addresses, §2.4, pp.30-32; Opera Hardware
        //! Specification, §§3.11.2, 3.22.3-3.22.5, pp.71,105-107;
        //! WO 94/16382, II.F,I; Panasonic FZ-1 Technical Guide (US), §4-3-3.
        let mut clio = Clio::new(Revision::Red);
        clio.write(CLIO_ADDR + SEL, 0);
        assert_eq!(clio.read(CLIO_ADDR + SEL), 0);
        assert_eq!(
            clio.read(CLIO_ADDR + offsets::SET_EXPANSION_CONTROL) & (ARMCTLRQ | ARMCTL),
            ARMCTL
        );
        clio.write(CLIO_ADDR + POLL, 0x80);
        clio.apply_reset_status(0, true);

        for byte in crate::xbus::READ_IDENTIFICATION {
            clio.write(CLIO_ADDR + CMDSTAT, u32::from(byte));
        }
        assert_eq!(
            clio.xbus_mut().device0_mut().pending(),
            Some(crate::drive::Operation::ReadIdentification)
        );
        // No identity or Status Byte is specified: supply a host fixture.
        clio.xbus_mut()
            .device0_mut()
            .complete(&[0x56; 10], Some(0xa7))
            .unwrap();
        clio.write(CLIO_ADDR + POLL, 0x01);
        assert_ne!(clio.read(CLIO_ADDR + POLL) & 0x10, 0);
        assert_ne!(clio.interrupt_pending(0) & (1 << 2), 0);
        // II.I: a device need not be selected to assert INT-.
        clio.write(CLIO_ADDR + SEL, 0x8f);
        assert_eq!(clio.read(CLIO_ADDR + POLL), 0);
        assert_ne!(clio.interrupt_pending(0) & (1 << 2), 0);
        clio.write(CLIO_ADDR + SEL, 0);
        clio.write(CLIO_ADDR + POLL, 0);
        assert_eq!(clio.interrupt_pending(0) & (1 << 2), 0);
        clio.write(CLIO_ADDR + POLL, 2);
        assert_eq!(clio.read(CLIO_ADDR + CMDSTAT), 0x83);
        for _ in 0..10 {
            assert_eq!(clio.read(CLIO_ADDR + CMDSTAT), 0x56);
        }
        assert_eq!(clio.read(CLIO_ADDR + CMDSTAT), 0xa7);
        assert_eq!(clio.read(CLIO_ADDR + POLL) & 0x10, 0);
        assert_eq!(clio.interrupt_pending(0) & (1 << 2), 0);

        clio.write(CLIO_ADDR + SEL, 0x8f);
        assert_eq!(clio.read(CLIO_ADDR + POLL), 0);
    }

    #[test]
    fn reset_reports_device_zero_dipir_to_clio_word_one() {
        //! Authority: Opera Hardware Specification, §§3.11–3.11.2, 3.22.1–3.22.2,
        //! pp.69–71,103–104;
        //! Opera Hardware Addresses, §2.4, pp.24,31.
        let mut clio = Clio::new(Revision::Red);
        // No power-on report: the device's media-change latch reports on the
        // first host write strobe, in handler context, not from reset alone.
        assert_eq!(clio.read(CLIO_ADDR + offsets::DIPIR), 0);
        assert_eq!(clio.interrupt_pending(1) & (1 << 1), 0);
        assert_eq!(clio.interrupt_pending(0) & (1 << 31), 0);
        assert!(!clio.interrupt_requested());

        clio.write(CLIO_ADDR + SEL, 0);
        clio.write(CLIO_ADDR + CMDSTAT, 0);
        assert_eq!(clio.read(CLIO_ADDR + offsets::DIPIR), 1 << 14);
        assert_ne!(clio.interrupt_pending(1) & (1 << 1), 0);
        // Bit 31 shows only the enabled cascade; the report stays pending
        // for the driver's poll-register handshake.
        assert_eq!(clio.interrupt_pending(0) & (1 << 31), 0);
        clio.write(CLIO_ADDR + offsets::SET_INT1_ENABLE, 1 << 1);
        assert_ne!(clio.interrupt_pending(0) & (1 << 31), 0);
    }

    #[test]
    fn dipir_requires_its_word_one_enable_and_is_not_cpu_settable() {
        //! Authority: Opera Hardware Specification, §§3.11–3.11.1, 3.22.1,
        //! pp.69–71,103–104.
        let mut clio = Clio::new(Revision::Red);
        // The power-on report does not interrupt; a later media change does.
        assert_eq!(clio.interrupt_pending(1) & (1 << 1), 0);
        clio.write(CLIO_ADDR + offsets::CLR_INT1_BITS, 1 << 1);
        clio.write(CLIO_ADDR + crate::clio::xbus::SEL, 0);
        clio.apply_reset_status(0, true);
        clio.xbus_mut().device0_mut().media_available();
        clio.write(CLIO_ADDR + crate::clio::xbus::CMDSTAT, 0);
        assert_ne!(clio.interrupt_pending(1) & (1 << 1), 0);
        assert_eq!(clio.interrupt_pending(0) & (1 << 31), 0);
        assert!(!clio.interrupt_requested());
        clio.write(CLIO_ADDR + offsets::SET_INT1_ENABLE, 1 << 1);
        assert_ne!(clio.interrupt_pending(0) & (1 << 31), 0);
        assert!(clio.interrupt_requested());

        clio.write(CLIO_ADDR + offsets::CLR_INT1_BITS, 1 << 1);
        assert_eq!(clio.interrupt_pending(0) & (1 << 31), 0);
        assert!(!clio.interrupt_requested());
        clio.write(CLIO_ADDR + offsets::SET_INT1_BITS, 1 << 1);
        assert_eq!(clio.interrupt_pending(1) & (1 << 1), 0);
    }

    #[test]
    fn dipir_poll_acknowledgement_and_clio_clear_are_distinct() {
        //! Authority: Opera Hardware Specification, §3.22.1–3.22.2, pp.103–104;
        //! Opera Hardware Addresses, §2.4, pp.23–24,31.
        let mut clio = Clio::new(Revision::Red);
        clio.write(CLIO_ADDR + SEL, 0);
        assert_ne!(clio.read(CLIO_ADDR + POLL) & 0x80, 0);
        // An unacknowledged write strobe reports the power-on media change.
        clio.write(CLIO_ADDR + CMDSTAT, 0);
        assert_eq!(clio.read(CLIO_ADDR + offsets::DIPIR), 1 << 14);
        assert_ne!(clio.interrupt_pending(1) & (1 << 1), 0);
        clio.write(CLIO_ADDR + POLL, 0x80);
        assert_eq!(clio.read(CLIO_ADDR + POLL) & 0x80, 0);

        clio.write(CLIO_ADDR + offsets::CLR_INT1_BITS, 1 << 1);
        assert_eq!(clio.interrupt_pending(1) & (1 << 1), 0);
        assert_eq!(clio.read(CLIO_ADDR + offsets::DIPIR), 1 << 14);

        clio.apply_reset_status(0, true);
        // The DIPIR word survives CLRDIP: protection clears, the boot
        // unit stays readable for the post-reset dipir code.
        assert_eq!(clio.read(CLIO_ADDR + offsets::DIPIR), 1 << 14);
    }

    #[test]
    fn command_write_reports_later_media_change_to_clio() {
        //! Authority: Opera Hardware Specification, §3.22.1–3.22.2, pp.103–104.
        let mut clio = Clio::new(Revision::Red);
        clio.write(CLIO_ADDR + SEL, 0);
        clio.write(CLIO_ADDR + POLL, 0x80);
        clio.apply_reset_status(0, true);
        clio.write(CLIO_ADDR + offsets::CLR_INT1_BITS, 1 << 1);
        // CLRDIP clears protection, not the boot-unit word.
        assert_eq!(clio.read(CLIO_ADDR + offsets::DIPIR), 1 << 14);

        clio.xbus_mut().device0_mut().media_available();
        clio.write(CLIO_ADDR + CMDSTAT, 0);

        // A repeated report of DIPIR1's unit keeps the word and does not
        // re-raise the interrupt (§3.22.1: repeats do not fill DIPIR2).
        assert_eq!(clio.read(CLIO_ADDR + offsets::DIPIR), 1 << 14);
        assert_eq!(clio.interrupt_pending(1) & (1 << 1), 0);
    }
}
