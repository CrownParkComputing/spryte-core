// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0

//! Authority: Opera Hardware Specification, 1993-08-18, §§3.18–3.18.4,
//! printed/PDF pp.92–96; Opera Hardware Addresses, 1993-10-20, §2.2, p.17.
//!
//! Requester inventory and functional DMA bursts. RAM and device words are
//! caller ports; there is no dependency on the assembled machine. This models
//! accepted requests, not bus arbitration, clocks or device request generation.

pub mod channels {
    //! Authority: Opera Hardware Specification, 1993-08-18, §3.18.1, pp.93–94;
    //! Opera Hardware Addresses, 1993-10-20, §2.2, p.17 (stack offsets).

    /// Document totals, retained verbatim rather than recomputed: expanding
    /// the table's 13/4-channel groups gives 37 requesters, not the stated 33.
    pub const TOTAL_REQUESTERS: u8 = 33;
    pub const TOTAL_ADDRESS_SOURCES: u8 = 38;
    pub const TOTAL_INTERRUPTS: u8 = 24;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum SlotUse {
        Unused,
        /// Number of entries in this column, not an entry's stack address.
        Registers(u8),
        /// The printed `1A`: an address occupying a length column.
        Address,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Source {
        Madam,
        Clio,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Interrupts {
        None,
        EndOfLength(u8),
        Switchable(u8),
        /// Printed `1x`; p.94 leaves which expansion member interrupts as ???.
        ExpansionUnresolved,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    #[repr(usize)]
    pub enum Requester {
        ClutControl,
        ClutVideo,
        ClutMidLine,
        Video,
        MidLine,
        RefreshBurst,
        RamToDsppFifo,
        DsppFifoToRam,
        RamToDsppEi,
        ExpansionFifo,
        ControlPort,
        CelControlData,
        PipData,
        CelSourceDataStart,
        CelImageDataA,
        CelImageDataB,
        FrameGrabber,
        CommandGrabber,
        RamToUncle,
        RamFromUncle,
        RamToExternal,
        RamFromExternal,
    }

    /// A row of the printed inventory. FIFO sizes and bursts are 32-bit RAM
    /// words. None preserves a blank, including the grabbers' unknown bursts.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct ChannelInfo {
        /// ADDR, LEN, ADDR', LEN', in that order.
        pub stack: [SlotUse; 4],
        pub instances: u8,
        pub standard: bool,
        pub loops: bool,
        pub interrupts: Interrupts,
        pub burst_words: Option<u8>,
        pub source: Source,
        pub fifo_words: Option<u8>,
        /// MADAM-relative byte offset of this group's first stack register.
        pub stack_base: u16,
    }

    use SlotUse::{Address as A, Registers as R, Unused as U};

    const MADAM: ChannelInfo = ChannelInfo {
        stack: [U; 4],
        instances: 1,
        standard: false,
        loops: false,
        interrupts: Interrupts::None,
        burst_words: Some(4),
        source: Source::Madam,
        fifo_words: None,
        stack_base: 0,
    };
    const STANDARD: ChannelInfo = ChannelInfo {
        stack: [R(1); 4],
        standard: true,
        loops: true,
        interrupts: Interrupts::EndOfLength(1),
        source: Source::Clio,
        ..MADAM
    };

    /// Same row order as §3.18.1, including its nonstandard looping grabbers.
    pub const TABLE: [ChannelInfo; 22] = [
        ChannelInfo {
            stack: [R(1), U, U, U],
            stack_base: 0x580,
            ..MADAM
        },
        ChannelInfo {
            stack: [U, A, U, U],
            burst_words: Some(1),
            stack_base: 0x580,
            ..MADAM
        },
        ChannelInfo {
            stack: [U, U, R(1), U],
            burst_words: Some(1),
            stack_base: 0x580,
            ..MADAM
        },
        ChannelInfo {
            stack: [R(1), A, U, U],
            burst_words: Some(1),
            stack_base: 0x590,
            ..MADAM
        },
        ChannelInfo {
            stack: [U, U, R(1), A],
            burst_words: Some(1),
            stack_base: 0x590,
            ..MADAM
        },
        ChannelInfo {
            stack: [U, U, U, A],
            stack_base: 0x570,
            ..MADAM
        },
        ChannelInfo {
            stack: [R(13); 4],
            instances: 13,
            interrupts: Interrupts::Switchable(13),
            burst_words: Some(3),
            fifo_words: Some(4),
            stack_base: 0x400,
            ..STANDARD
        },
        ChannelInfo {
            stack: [R(4); 4],
            instances: 4,
            interrupts: Interrupts::EndOfLength(4),
            burst_words: Some(3),
            fifo_words: Some(4),
            stack_base: 0x500,
            ..STANDARD
        },
        ChannelInfo {
            stack_base: 0x4f0,
            ..STANDARD
        },
        // The footnote says MADAM has two, but the second is never accessible.
        // Do not manufacture a second accessible instance or pick its interrupt.
        ChannelInfo {
            interrupts: Interrupts::ExpansionUnresolved,
            fifo_words: Some(8),
            stack_base: 0x540,
            ..STANDARD
        },
        ChannelInfo {
            stack: [R(1), R(1), R(1), U],
            interrupts: Interrupts::EndOfLength(1),
            burst_words: Some(1),
            stack_base: 0x570,
            ..MADAM
        },
        ChannelInfo {
            stack: [R(1), A, U, U],
            burst_words: Some(7),
            stack_base: 0x5a0,
            ..MADAM
        },
        ChannelInfo {
            stack: [U, U, R(1), U],
            stack_base: 0x5a0,
            ..MADAM
        },
        ChannelInfo {
            stack: [U, U, U, A],
            burst_words: Some(1),
            stack_base: 0x5a0,
            ..MADAM
        },
        ChannelInfo {
            stack: [R(1), R(1), U, U],
            fifo_words: Some(6),
            stack_base: 0x5b0,
            ..MADAM
        },
        ChannelInfo {
            stack: [U, U, R(1), R(1)],
            fifo_words: Some(6),
            stack_base: 0x5b0,
            ..MADAM
        },
        ChannelInfo {
            stack: [R(1); 4],
            loops: true,
            burst_words: None,
            stack_base: 0x5d0,
            ..MADAM
        },
        ChannelInfo {
            stack: [R(1); 4],
            loops: true,
            burst_words: None,
            stack_base: 0x5c0,
            ..MADAM
        },
        ChannelInfo {
            stack_base: 0x4d0,
            ..STANDARD
        },
        ChannelInfo {
            stack_base: 0x550,
            ..STANDARD
        },
        ChannelInfo {
            stack_base: 0x4e0,
            ..STANDARD
        },
        ChannelInfo {
            stack_base: 0x560,
            ..STANDARD
        },
    ];

    impl Requester {
        /// Authority: Opera Hardware Specification, §3.18.1, pp.93–94.
        pub fn info(self) -> &'static ChannelInfo {
            &TABLE[self as usize]
        }

        /// Authority: Opera Hardware Addresses, §2.2, p.17.
        ///
        /// Physical stack locations used by one accessible member. Unused
        /// columns stay None; the hidden expansion member is not exposed.
        pub fn registers(self, instance: u8) -> Option<[Option<u16>; 4]> {
            let info = self.info();
            if instance >= info.instances {
                return None;
            }
            Some(std::array::from_fn(|slot| {
                (info.stack[slot] != U)
                    .then_some(info.stack_base + u16::from(instance) * 16 + slot as u16 * 4)
            }))
        }

        /// Authority: Opera Hardware Specification, §3.18.2, p.95;
        /// Opera Hardware Addresses, §2.2, p.17.
        /// Current address/length pair, followed by next address/length pair.
        pub fn standard_pairs(self, instance: u8) -> Option<[[u16; 2]; 2]> {
            if !self.info().standard {
                return None;
            }
            let slots = self.registers(instance)?;
            Some([[slots[0]?, slots[1]?], [slots[2]?, slots[3]?]])
        }
    }
}

pub mod request {
    //! Authority: Opera Hardware Specification, 1993-08-18, §§3.18.1–3.18.4,
    //! pp.93–96; Opera Hardware Addresses, 1993-10-20, §2.2, p.17.
    //!
    //! Standard channels execute count-minus-one bursts and loop tests. The
    //! nonstandard path performs the documented basic register operations;
    //! the CEL owner must supply its separate length/control decisions. Video
    //! address selection and scan-line grabber sequencing are not inferred.

    use super::channels::{Interrupts, Requester, Source};

    pub const STACK_MASK: u32 = (1 << 22) - 1;
    pub const NEGATIVE: u32 = 1 << 21;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Direction {
        FromRam,
        ToRam,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum InterruptMode {
        EndOfLength,
        FifoEmpty,
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub enum Interrupt {
        #[default]
        None,
        Raised,
        /// The document leaves the interrupting expansion member unresolved.
        ExpansionUnresolved,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum ClioCode {
        EndOfBlock {
            end_of_length: bool,
            end_of_data: bool,
        },
        DmaNfw,
    }

    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Outcome {
        pub words: u8,
        pub end_of_length: bool,
        pub end_of_data: bool,
        /// Every standard loop test causes a page break, even when it fails.
        pub page_break: bool,
        pub underflow: bool,
        pub privint: bool,
        pub clio_code: Option<ClioCode>,
        pub interrupt: Interrupt,
    }

    /// Host refusals, with no register/port side effects. These are not
    /// invented hardware faults or an emulated FIFO underflow/overflow policy.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Error {
        InvalidInstance,
        InvalidInterruptMode,
        DeviceControlRequired,
        FifoNotReady,
    }

    /// Addresses are aligned byte addresses; data are 32-bit RAM words.
    pub trait Memory {
        fn read_word(&mut self, address: u32) -> u32;
        fn write_word(&mut self, address: u32, word: u32);
    }

    /// The caller owns the device/FIFO, including packing DSPP 16-bit samples
    /// into RAM words. The inventory alone does not specify that packing.
    /// Occupancy is in 32-bit RAM words and is ignored for non-FIFO requesters.
    pub trait Device {
        fn read_word(&mut self) -> u32;
        fn write_word(&mut self, word: u32);
        fn fifo_words(&self) -> usize;
    }

    /// One requester member's explicit prior state. Slots are the physical
    /// group's ADDR/LEN/ADDR'/LEN' columns, in unshifted 22-bit stack units.
    /// No reset state is claimed. Owners sharing a nonstandard physical group
    /// must carry the returned slots between requests; this is not a bus map.
    #[derive(Clone, Debug)]
    pub struct Channel {
        requester: Requester,
        instance: u8,
        slots: [u32; 4],
        mode: InterruptMode,
        clear_next: [bool; 2],
        fifo_interrupt_armed: bool,
    }

    impl Channel {
        /// Authority: Opera Hardware Specification, §§3.18.1–3.18.2;
        /// Opera Hardware Addresses, §2.2, p.17.
        pub fn new(
            requester: Requester,
            instance: u8,
            slots: [u32; 4],
            mode: InterruptMode,
        ) -> Result<Self, Error> {
            if instance >= requester.info().instances {
                return Err(Error::InvalidInstance);
            }
            if mode == InterruptMode::FifoEmpty
                && !matches!(
                    requester.info().interrupts,
                    Interrupts::Switchable(_) | Interrupts::ExpansionUnresolved
                )
            {
                return Err(Error::InvalidInterruptMode);
            }
            Ok(Self {
                requester,
                instance,
                slots: slots.map(|word| word & STACK_MASK),
                mode,
                clear_next: [false; 2],
                fifo_interrupt_armed: false,
            })
        }

        /// Authority: Opera Hardware Addresses, §2.2, p.17.
        pub fn instance(&self) -> u8 {
            self.instance
        }

        /// Authority: Opera Hardware Addresses, §2.2, p.17.
        pub fn slots(&self) -> [u32; 4] {
            self.slots
        }

        /// Authority: Opera Hardware Addresses, §2.2, p.17.
        /// CPU-visible bits are 23:2 for addresses AND lengths. None means an
        /// unused column or invalid host index, without inventing readback.
        pub fn read_register(&self, slot: usize) -> Option<u32> {
            self.requester
                .registers(self.instance)?
                .get(slot)?
                .as_ref()?;
            Some(self.slots[slot] << 2)
        }

        /// Authority: Opera Hardware Specification, §3.18.2, p.95;
        /// Opera Hardware Addresses, §2.2, p.17.
        pub fn write_register(&mut self, slot: usize, value: u32) -> Option<()> {
            self.read_register(slot)?;
            self.slots[slot] = (value >> 2) & STACK_MASK;
            if self.requester.info().standard && slot < 2 {
                self.clear_next[slot] = true;
            }
            Some(())
        }

        /// Authority: Opera Hardware Specification, §3.18.2, p.95.
        /// Explicit next-tick zeroing. Concurrent CPU writes/DMA requests are
        /// not arbitrated here: caller advances this tick before a request.
        pub fn tick(&mut self) {
            for slot in 0..2 {
                if self.clear_next[slot] {
                    self.slots[slot + 2] = 0;
                    self.clear_next[slot] = false;
                }
            }
        }

        /// Authority: Opera Hardware Specification, §3.18.3, p.96.
        /// Caller reports the FIFO after its device consumes data. EOL with a
        /// successful loop never arms this interrupt; only EOD does.
        pub fn fifo_changed(&mut self, device: &impl Device) -> Interrupt {
            if self.fifo_interrupt_armed && device.fifo_words() == 0 {
                self.fifo_interrupt_armed = false;
                self.completion_interrupt()
            } else {
                Interrupt::None
            }
        }

        /// Authority: Opera Hardware Specification, §§3.18.1–3.18.3, pp.94–96.
        fn completion_interrupt(&self) -> Interrupt {
            match self.requester.info().interrupts {
                Interrupts::None => Interrupt::None,
                Interrupts::ExpansionUnresolved => Interrupt::ExpansionUnresolved,
                _ => Interrupt::Raised,
            }
        }

        /// Authority: Opera Hardware Specification, §§3.18.1–3.18.3;
        /// Opera Hardware Addresses, §2.2, p.17.
        /// Select only documented basic address/counter columns. Video uses
        /// paired previous/current pointers whose sequencing is device-owned;
        /// grabbers count scan lines and have no specified word burst here.
        fn active_slots(&self, direction: Direction) -> Result<(usize, Option<usize>), Error> {
            use Requester::*;
            Ok(match self.requester {
                Video | MidLine | FrameGrabber | CommandGrabber => {
                    return Err(Error::DeviceControlRequired)
                }
                ClutControl | CelControlData => (0, None),
                ClutVideo => (1, None),
                ClutMidLine | PipData => (2, None),
                RefreshBurst | CelSourceDataStart => (3, None),
                ControlPort => (if direction == Direction::ToRam { 0 } else { 2 }, Some(1)),
                CelImageDataB => (2, Some(3)),
                _ => (0, Some(1)),
            })
        }

        /// Authority: Opera Hardware Specification, §§3.18.1–3.18.3, pp.93–96.
        ///
        /// Perform an accepted request in the direction supplied by CLIO or
        /// MADAM. A final partial burst stops at the first EOL, even on a loop:
        /// intra-burst loop continuation is not specified. This functional
        /// boundary choice needs a bus trace; no tick timing is inferred.
        pub fn request(
            &mut self,
            direction: Direction,
            memory: &mut impl Memory,
            device: &mut impl Device,
        ) -> Result<Outcome, Error> {
            let info = self.requester.info();
            let (address_slot, length_slot) = self.active_slots(direction)?;
            let burst = info.burst_words.ok_or(Error::DeviceControlRequired)?;
            let length = length_slot.map(|slot| self.slots[slot]);
            let negative = length.is_some_and(|word| word & NEGATIVE != 0);
            let words = if negative {
                u8::from(direction == Direction::FromRam)
            } else {
                length.map_or(burst, |word| u32::from(burst).min(word + 1) as u8)
            };
            if let Some(capacity) = info.fifo_words {
                let occupied = device.fifo_words();
                let ready = match direction {
                    Direction::FromRam => {
                        occupied <= usize::from(capacity)
                            && usize::from(words) <= usize::from(capacity) - occupied
                    }
                    Direction::ToRam => {
                        occupied >= usize::from(words) && occupied <= usize::from(capacity)
                    }
                };
                if !ready {
                    return Err(Error::FifoNotReady);
                }
            }

            let mut outcome = Outcome::default();
            // Even underflow increments the address and performs one RAM read;
            // it never writes RAM or removes a device word on a RAM write.
            for _ in 0..if negative { 1 } else { words } {
                let address = self.slots[address_slot] << 2;
                self.slots[address_slot] = (self.slots[address_slot] + 1) & STACK_MASK;
                match direction {
                    Direction::FromRam => device.write_word(memory.read_word(address)),
                    Direction::ToRam if !negative => memory.write_word(address, device.read_word()),
                    Direction::ToRam => {}
                }
                if negative {
                    outcome.underflow = true;
                    outcome.privint = true;
                    break;
                }
                if let Some(slot) = length_slot {
                    let last = self.slots[slot] == 0;
                    self.slots[slot] = self.slots[slot].wrapping_sub(1) & STACK_MASK;
                    if last {
                        outcome.end_of_length = true;
                        // CEL has its own loop controller; never treat B's
                        // address/length as A's backup registers.
                        if info.standard {
                            outcome.page_break = true;
                            if self.slots[2] != 0 {
                                self.slots[0] = self.slots[2];
                                self.slots[1] = self.slots[3];
                            } else {
                                outcome.end_of_data = true;
                            }
                        } else {
                            outcome.end_of_data = true;
                        }
                    }
                }
            }
            outcome.words = words;
            if info.source == Source::Clio {
                outcome.clio_code = Some(if negative {
                    ClioCode::DmaNfw
                } else {
                    ClioCode::EndOfBlock {
                        end_of_length: outcome.end_of_length,
                        end_of_data: outcome.end_of_data,
                    }
                });
            }
            if outcome.end_of_length {
                if self.mode == InterruptMode::EndOfLength {
                    outcome.interrupt = self.completion_interrupt();
                } else if outcome.end_of_data {
                    self.fifo_interrupt_armed = true;
                    outcome.interrupt = self.fifo_changed(device);
                }
            }
            Ok(outcome)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::channels::{self, Interrupts, Requester, SlotUse, Source};
    use super::request::{
        Channel, ClioCode, Device, Direction, Error, Interrupt, InterruptMode, Memory, NEGATIVE,
        STACK_MASK,
    };
    use std::collections::VecDeque;

    /// Authority: Opera Hardware Specification, §3.18.1, pp.93–94;
    /// Opera Hardware Addresses, §2.2, p.17. Expected rows transcribe the PDF,
    /// where bold identifies standard channels and `1A` occupies a column.
    #[test]
    fn requester_inventory_and_standard_register_pairs_match_the_document() {
        use Interrupts::{EndOfLength as E, ExpansionUnresolved as X, None as N, Switchable as S};
        use Requester::*;
        use Source::{Clio as C, Madam as M};
        // -1 = printed 1A; zero = blank. Burst/FIFO zero preserves a blank.
        let expected = [
            (ClutControl, [1, 0, 0, 0], false, false, N, 4, M, 0, 0x580),
            (ClutVideo, [0, -1, 0, 0], false, false, N, 1, M, 0, 0x580),
            (ClutMidLine, [0, 0, 1, 0], false, false, N, 1, M, 0, 0x580),
            (Video, [1, -1, 0, 0], false, false, N, 1, M, 0, 0x590),
            (MidLine, [0, 0, 1, -1], false, false, N, 1, M, 0, 0x590),
            (RefreshBurst, [0, 0, 0, -1], false, false, N, 4, M, 0, 0x570),
            (RamToDsppFifo, [13; 4], true, true, S(13), 3, C, 4, 0x400),
            (DsppFifoToRam, [4; 4], true, true, E(4), 3, C, 4, 0x500),
            (RamToDsppEi, [1; 4], true, true, E(1), 4, C, 0, 0x4f0),
            (ExpansionFifo, [1; 4], true, true, X, 4, C, 8, 0x540),
            (
                ControlPort,
                [1, 1, 1, 0],
                false,
                false,
                E(1),
                1,
                M,
                0,
                0x570,
            ),
            (
                CelControlData,
                [1, -1, 0, 0],
                false,
                false,
                N,
                7,
                M,
                0,
                0x5a0,
            ),
            (PipData, [0, 0, 1, 0], false, false, N, 4, M, 0, 0x5a0),
            (
                CelSourceDataStart,
                [0, 0, 0, -1],
                false,
                false,
                N,
                1,
                M,
                0,
                0x5a0,
            ),
            (CelImageDataA, [1, 1, 0, 0], false, false, N, 4, M, 6, 0x5b0),
            (CelImageDataB, [0, 0, 1, 1], false, false, N, 4, M, 6, 0x5b0),
            (FrameGrabber, [1; 4], false, true, N, 0, M, 0, 0x5d0),
            (CommandGrabber, [1; 4], false, true, N, 0, M, 0, 0x5c0),
            (RamToUncle, [1; 4], true, true, E(1), 4, C, 0, 0x4d0),
            (RamFromUncle, [1; 4], true, true, E(1), 4, C, 0, 0x550),
            (RamToExternal, [1; 4], true, true, E(1), 4, C, 0, 0x4e0),
            (RamFromExternal, [1; 4], true, true, E(1), 4, C, 0, 0x560),
        ];
        assert_eq!(channels::TABLE.len(), expected.len());
        for (requester, stack, standard, loops, interrupts, burst, source, fifo, base) in expected {
            let info = requester.info();
            let slots = stack.map(|entry| match entry {
                -1 => SlotUse::Address,
                0 => SlotUse::Unused,
                n => SlotUse::Registers(n as u8),
            });
            assert_eq!(info.stack, slots, "{requester:?}");
            assert_eq!(
                (info.standard, info.loops, info.interrupts),
                (standard, loops, interrupts),
                "{requester:?}"
            );
            assert_eq!(
                (info.burst_words, info.source, info.fifo_words),
                (
                    (burst != 0).then_some(burst),
                    source,
                    (fifo != 0).then_some(fifo)
                ),
                "{requester:?}"
            );
            let instances = match requester {
                RamToDsppFifo => 13,
                DsppFifoToRam => 4,
                _ => 1,
            };
            assert_eq!(info.instances, instances);
            for instance in 0..instances {
                let offsets = requester.registers(instance).unwrap();
                for slot in 0..4 {
                    assert_eq!(
                        offsets[slot],
                        (stack[slot] != 0)
                            .then_some(base + u16::from(instance) * 16 + slot as u16 * 4)
                    );
                }
                let pairs = requester.standard_pairs(instance);
                assert_eq!(pairs.is_some(), standard);
                if let Some(pairs) = pairs {
                    let start = base + u16::from(instance) * 16;
                    assert_eq!(pairs, [[start, start + 4], [start + 8, start + 12]]);
                }
            }
            assert_eq!(requester.registers(instances), None);
        }
        assert_eq!(
            (
                channels::TOTAL_REQUESTERS,
                channels::TOTAL_ADDRESS_SOURCES,
                channels::TOTAL_INTERRUPTS
            ),
            (33, 38, 24)
        );
        assert_eq!(
            RamToDsppFifo.standard_pairs(12),
            Some([[0x4c0, 0x4c4], [0x4c8, 0x4cc]])
        );
        assert_eq!(
            DsppFifoToRam.standard_pairs(3),
            Some([[0x530, 0x534], [0x538, 0x53c]])
        );
        assert_eq!(ExpansionFifo.registers(1), None);
    }

    #[derive(Default)]
    struct Ram {
        reads: Vec<u32>,
        writes: Vec<(u32, u32)>,
    }
    impl Memory for Ram {
        fn read_word(&mut self, address: u32) -> u32 {
            self.reads.push(address);
            address ^ 0x5500_0000
        }
        fn write_word(&mut self, address: u32, word: u32) {
            self.writes.push((address, word));
        }
    }
    #[derive(Default)]
    struct Port(VecDeque<u32>);
    impl Device for Port {
        fn read_word(&mut self) -> u32 {
            self.0.pop_front().expect("device word")
        }
        fn write_word(&mut self, word: u32) {
            self.0.push_back(word);
        }
        fn fifo_words(&self) -> usize {
            self.0.len()
        }
    }
    fn channel(requester: Requester, slots: [u32; 4], mode: InterruptMode) -> Channel {
        Channel::new(requester, 0, slots, mode).unwrap()
    }

    /// Authority: Opera Hardware Specification, §§3.18.1–3.18.3, pp.93–96.
    /// Fifteen encodes sixteen transfers, final access underflows, each burst
    /// reports EOB, successful loops report EOL, unsuccessful loops also EOD.
    #[test]
    fn bursts_loop_and_interrupt_at_documented_completion() {
        use Direction::{FromRam, ToRam};
        use InterruptMode::{EndOfLength, FifoEmpty};
        let mut ram = Ram::default();
        let mut port = Port::default();
        let mut dma = channel(Requester::RamToDsppFifo, [0x100, 15, 0, 0], EndOfLength);
        for burst in 0..6 {
            let result = dma.request(FromRam, &mut ram, &mut port).unwrap();
            let last = burst == 5;
            assert_eq!(result.words, if last { 1 } else { 3 });
            assert_eq!(result.end_of_length, last);
            assert_eq!(result.end_of_data, last);
            assert_eq!(result.page_break, last);
            assert_eq!(
                result.interrupt,
                if last {
                    Interrupt::Raised
                } else {
                    Interrupt::None
                }
            );
            assert_eq!(
                result.clio_code,
                Some(ClioCode::EndOfBlock {
                    end_of_length: last,
                    end_of_data: last
                })
            );
            assert!(!result.underflow);
            while let Some(word) = port.0.pop_front() {
                let address = 0x400 + (ram.reads.len() - usize::from(result.words)) as u32 * 4;
                assert!((address..address + u32::from(result.words) * 4)
                    .contains(&(word ^ 0x5500_0000)));
            }
        }
        assert_eq!(
            ram.reads,
            (0..16).map(|n| 0x400 + n * 4).collect::<Vec<_>>()
        );
        assert_eq!(dma.slots(), [0x110, STACK_MASK, 0, 0]);

        // Nonzero next address loops without clearing the backup pair.
        let mut looping = channel(Requester::RamToDsppFifo, [0x200, 0, 0x300, 2], EndOfLength);
        let result = looping.request(FromRam, &mut ram, &mut port).unwrap();
        assert_eq!(ram.reads.last(), Some(&0x800));
        assert!(result.end_of_length && result.page_break && !result.end_of_data);
        assert_eq!(result.interrupt, Interrupt::Raised);
        assert_eq!(looping.slots(), [0x300, 2, 0x300, 2]);
        port.0.clear();
        looping.request(FromRam, &mut ram, &mut port).unwrap();
        assert_eq!(&ram.reads[ram.reads.len() - 3..], &[0xc00, 0xc04, 0xc08]);
        assert_eq!(looping.slots(), [0x300, 2, 0x300, 2]);
        port.0.clear();

        let mut deferred = channel(Requester::RamToDsppFifo, [0x400, 2, 0, 0], FifoEmpty);
        let result = deferred.request(FromRam, &mut ram, &mut port).unwrap();
        assert_eq!(result.interrupt, Interrupt::None);
        assert!(result.end_of_data);
        assert_eq!(deferred.fifo_changed(&port), Interrupt::None);
        port.0.pop_front();
        assert_eq!(deferred.fifo_changed(&port), Interrupt::None);
        port.0.clear();
        assert_eq!(deferred.fifo_changed(&port), Interrupt::Raised);
        assert_eq!(deferred.fifo_changed(&port), Interrupt::None);
        let mut deferred_loop = channel(Requester::RamToDsppFifo, [0x400, 0, 0x500, 3], FifoEmpty);
        deferred_loop.request(FromRam, &mut ram, &mut port).unwrap();
        port.0.clear();
        assert_eq!(deferred_loop.fifo_changed(&port), Interrupt::None);

        // Output FIFO DMA moves three words into RAM and interrupts at EOL.
        port.0.extend([0x11, 0x22, 0x33]);
        let mut output = channel(Requester::DsppFifoToRam, [0x600, 2, 0, 0], EndOfLength);
        let result = output.request(ToRam, &mut ram, &mut port).unwrap();
        assert_eq!(ram.writes, [(0x1800, 0x11), (0x1804, 0x22), (0x1808, 0x33)]);
        assert_eq!(result.interrupt, Interrupt::Raised);
        assert_eq!(output.slots(), [0x603, STACK_MASK, 0, 0]);
        assert!(port.0.is_empty());
    }

    /// Authority: Opera Hardware Specification, §§3.18.2–3.18.3, pp.95–96.
    #[test]
    fn negative_length_reads_once_but_never_writes_ram() {
        let mut ram = Ram::default();
        let mut port = Port::default();
        for direction in [Direction::FromRam, Direction::ToRam] {
            let mut dma = channel(
                Requester::RamToDsppFifo,
                [0x10, NEGATIVE, 0x20, 5],
                InterruptMode::EndOfLength,
            );
            let result = dma.request(direction, &mut ram, &mut port).unwrap();
            assert!(result.underflow && result.privint);
            assert_eq!(result.clio_code, Some(ClioCode::DmaNfw));
            assert_eq!(result.words, u8::from(direction == Direction::FromRam));
            assert_eq!(result.interrupt, Interrupt::None);
            assert!(!result.end_of_length && !result.end_of_data && !result.page_break);
            assert_eq!(dma.slots(), [0x11, NEGATIVE, 0x20, 5]);
        }
        assert_eq!(ram.reads, [0x40]);
        assert!(ram.writes.is_empty());
        assert_eq!(port.0, [0x5500_0040]);
    }

    /// Authority: Opera Hardware Specification, §3.18.2, p.95;
    /// Opera Hardware Addresses, §2.2, p.17.
    #[test]
    fn cpu_writes_clear_only_paired_backup_on_next_tick() {
        let mut dma = channel(
            Requester::RamToUncle,
            [1, 5, 9, 13],
            InterruptMode::EndOfLength,
        );
        assert_eq!(dma.read_register(0), Some(4));
        assert_eq!(dma.read_register(1), Some(20));
        assert_eq!(dma.write_register(0, 0xffff_ffff), Some(()));
        assert_eq!(dma.read_register(0), Some(0x00ff_fffc));
        assert_eq!(dma.slots()[2], 9);
        dma.tick();
        assert_eq!(dma.slots(), [STACK_MASK, 5, 0, 13]);
        dma.write_register(2, 0x1237);
        dma.write_register(1, 0x8f);
        assert_eq!(dma.slots()[3], 13);
        dma.tick();
        assert_eq!(dma.slots(), [STACK_MASK, 0x23, 0x48d, 0]);
        assert_eq!(dma.write_register(7, 1), None);
        assert_eq!(dma.read_register(7), None);
        let mut cel = channel(
            Requester::CelImageDataB,
            [1, 2, 3, 4],
            InterruptMode::EndOfLength,
        );
        cel.write_register(2, 0x103);
        cel.tick();
        assert_eq!(cel.slots(), [1, 2, 0x40, 4]);
        assert_eq!(cel.read_register(0), None);
    }

    /// Authority: Opera Hardware Specification, §3.18.1, p.93, §3.18.2, p.95;
    /// Opera Hardware Addresses, §2.2, p.17.
    #[test]
    fn madam_bursts_use_their_own_columns_without_clio_codes() {
        use Requester::*;
        for (requester, slot, words) in [
            (ClutControl, 0, 4),
            (ClutVideo, 1, 1),
            (ClutMidLine, 2, 1),
            (RefreshBurst, 3, 4),
            (CelControlData, 0, 7),
            (PipData, 2, 4),
            (CelSourceDataStart, 3, 1),
            (CelImageDataA, 0, 4),
            (CelImageDataB, 2, 4),
        ] {
            let mut ram = Ram::default();
            let mut port = Port::default();
            let mut dma = channel(
                requester,
                [0x100, 0x200, 0x300, 0x400],
                InterruptMode::EndOfLength,
            );
            let result = dma
                .request(Direction::FromRam, &mut ram, &mut port)
                .unwrap();
            assert_eq!(result.words, words, "{requester:?}");
            assert_eq!(result.clio_code, None);
            assert_eq!(result.interrupt, Interrupt::None);
            assert_eq!(
                ram.reads,
                (0..words)
                    .map(|n| ([0x100, 0x200, 0x300, 0x400][slot] + u32::from(n)) * 4)
                    .collect::<Vec<_>>()
            );
            assert_eq!(
                dma.slots()[slot],
                [0x100, 0x200, 0x300, 0x400][slot] + u32::from(words)
            );
        }
        // B's address is never consumed as A's generic loop backup.
        let mut ram = Ram::default();
        let mut port = Port::default();
        let mut cel = channel(
            CelImageDataA,
            [0x100, 0, 0x300, 4],
            InterruptMode::EndOfLength,
        );
        let result = cel
            .request(Direction::FromRam, &mut ram, &mut port)
            .unwrap();
        assert_eq!(result.words, 1);
        assert_eq!(cel.slots(), [0x101, STACK_MASK, 0x300, 4]);
        assert!(!result.page_break);
        for direction in [Direction::FromRam, Direction::ToRam] {
            let mut control = channel(ControlPort, [0x10, 0, 0x20, 0], InterruptMode::EndOfLength);
            let result = control.request(direction, &mut ram, &mut port).unwrap();
            assert_eq!(result.words, 1);
            assert_eq!(result.interrupt, Interrupt::Raised);
            assert_eq!(result.clio_code, None);
            assert_eq!(
                control.slots()[if direction == Direction::ToRam { 0 } else { 2 }],
                if direction == Direction::ToRam {
                    0x11
                } else {
                    0x21
                }
            );
        }
    }

    /// Authority: Opera Hardware Specification, §§3.18.1–3.18.3, pp.93–96.
    /// Host refusals preserve state; unresolved expansion routing is explicit.
    #[test]
    fn fifo_preconditions_and_unresolved_controls_are_explicit() {
        use Requester::*;
        let mut ram = Ram::default();
        let mut port = Port::default();
        port.0.extend([1, 2]);
        let mut dma = channel(RamToDsppFifo, [1, 15, 0, 0], InterruptMode::EndOfLength);
        assert_eq!(
            dma.request(Direction::FromRam, &mut ram, &mut port),
            Err(Error::FifoNotReady)
        );
        assert_eq!(dma.slots(), [1, 15, 0, 0]);
        assert_eq!(port.0, [1, 2]);
        assert!(ram.reads.is_empty());
        let mut output = channel(DsppFifoToRam, [1, 15, 0, 0], InterruptMode::EndOfLength);
        assert_eq!(
            output.request(Direction::ToRam, &mut ram, &mut port),
            Err(Error::FifoNotReady)
        );
        assert!(ram.writes.is_empty());
        for requester in [Video, MidLine, FrameGrabber, CommandGrabber] {
            let mut dma = channel(requester, [1, 2, 3, 4], InterruptMode::EndOfLength);
            assert_eq!(
                dma.request(Direction::FromRam, &mut ram, &mut port),
                Err(Error::DeviceControlRequired)
            );
            assert_eq!(dma.slots(), [1, 2, 3, 4]);
        }
        let mut expansion = channel(ExpansionFifo, [1, 0, 0, 0], InterruptMode::EndOfLength);
        let result = expansion
            .request(Direction::FromRam, &mut ram, &mut port)
            .unwrap();
        assert_eq!(result.interrupt, Interrupt::ExpansionUnresolved);
        assert_eq!(
            Channel::new(RamToDsppFifo, 13, [0; 4], InterruptMode::EndOfLength).unwrap_err(),
            Error::InvalidInstance
        );
        assert_eq!(
            Channel::new(DsppFifoToRam, 0, [0; 4], InterruptMode::FifoEmpty).unwrap_err(),
            Error::InvalidInterruptMode
        );
    }
}
