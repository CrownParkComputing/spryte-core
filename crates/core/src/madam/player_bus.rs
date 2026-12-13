// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0

//! Authority: Opera Hardware Specification (1993-08-18), §§3.18.1–3.19.2;
//! Opera Hardware Addresses (1993-10-20), §2.1, pp.8–10,17; §4.0, p.37;
//! WO 94/10636, Detailed Description, pp.15–18 (32-bit shifter and DMA).
//!
//! Functional control-port transfers, separate from cel execution and XBUS.
//! The later Opera specification supplies MSB-first packing and count-minus-one
//! lengths. The pbus module supplies raw report bits, including the baseline
//! control-pad format separately specified in §§3.19.5–3.19.6.

use crate::oma::{
    channels::Requester,
    request::{Channel, Device, Direction, InterruptMode, Memory, NEGATIVE},
};
use crate::pbus::{Chain, Report};

pub struct PlayerBus {
    channel: Channel,
    wire: Chain,
    shifter: Shifter,
    refresh: u32,
    armed: bool,
}

impl Default for PlayerBus {
    fn default() -> Self {
        //! Authority: Opera Hardware Specification, §3.19; Hardware Addresses, §2.1.
        // Stack/shifter reset contents are unspecified. Choose zero, unarmed,
        // with an empty synthetic chain; this is not a connected production pad.
        Self {
            channel: Channel::new(
                Requester::ControlPort,
                0,
                [0; 4],
                InterruptMode::EndOfLength,
            )
            .expect("control port has one end-of-length channel"),
            wire: Chain::load(&[]).expect("empty chain fits"),
            shifter: Shifter(0),
            refresh: 0,
            armed: false,
        }
    }
}

impl PlayerBus {
    /// Supply a snapshot of raw reports; no production pad format is inferred.
    pub fn load(&mut self, reports: &[Report]) -> Result<(), &'static str> {
        //! Authority: WO 94/10636, Detailed Description, pp.17–18,21–24.
        // Host chooses when to load. Patent chain capacity/order remain intact;
        // Opera timing and the patent's 448-bit field cannot be equated.
        self.wire = Chain::load(reports)?;
        Ok(())
    }

    pub fn read(&self, offset: u32) -> Option<u32> {
        //! Authority: Opera Hardware Addresses, §2.1, p.17 (all stack words R/W).
        match offset {
            0x570 | 0x574 | 0x578 => self.channel.read_register(((offset - 0x570) / 4) as usize),
            0x57c => Some(self.refresh),
            _ => None,
        }
    }

    pub fn write(&mut self, offset: u32, value: u32) -> bool {
        //! Authority: Opera Hardware Addresses, §2.1, p.17; Opera Specification, §3.19.
        match offset {
            0x570 | 0x574 | 0x578 => {
                self.channel
                    .write_register(((offset - 0x570) / 4) as usize, value)
                    .expect("control-port stack slot");
                if offset == 0x574 {
                    self.armed = true;
                }
            }
            // Refresh is a separate requester (§3.18.1), not a fourth player
            // register. Choose masked R/W storage only: no refresh side effect,
            // request generation or arming. Refresh-controller evidence is needed.
            0x57c => self.refresh = value & 0x00ff_fffc,
            _ => return false,
        }
        true
    }

    pub fn pending_words(&self, enabled: bool) -> Result<u32, &'static str> {
        //! Authority: Opera Hardware Specification, §§3.18.1,3.19–3.19.2.
        if !enabled || !self.armed {
            return Ok(0);
        }
        let length = self.channel.slots()[1];
        // §3.19.2 specifies 2..=60 word pairs. Invalid lengths/underflow
        // recovery for this nonstandard requester are not specified: refuse
        // before RAM effects, rather than invent a fault or clamp the count.
        if length & NEGATIVE != 0 || !(1..=59).contains(&length) {
            return Err("control-port transfer requires 2..=60 word pairs");
        }
        Ok(length + 1)
    }

    /// Complete one enabled stream; true asks the caller to latch PLYINT.
    pub fn transfer(
        &mut self,
        enabled: bool,
        memory: &mut impl Memory,
    ) -> Result<bool, &'static str> {
        //! Authority: Opera Hardware Specification, §§3.18.1–3.19.2;
        //! Opera Hardware Addresses, §2.4, p.25 (interrupt word 1, bit 0).
        let words = self.pending_words(enabled)?;
        // §§3.19–3.19.3: each load/shift cycle samples the attached devices
        // afresh. Serial clocks consume this transfer's snapshot, not the
        // persistent host state needed by the next field.
        let mut wire = self.wire.clone();
        for _ in 0..words {
            // One parallel exchange: write the previous shifter (initially
            // garbage), then read the next output. Both requests see the same
            // count; OMA's directional API would otherwise decrement it twice.
            let mut output = self.channel.clone();
            self.channel
                .request(Direction::ToRam, memory, &mut self.shifter)
                .expect("control-port one-word input request");
            output
                .request(Direction::FromRam, memory, &mut self.shifter)
                .expect("control-port one-word output request");
            self.channel
                .write_register(2, output.read_register(2).unwrap())
                .expect("from-RAM pointer");

            // §3.19 specifies MSB first, unlike the earlier patent's LSB first.
            // Preserve Chain's raw time order, placing its first bit at bit 31.
            // Output words are fetched into the shifter; Chain has no command
            // receiver, so peripheral output commands are not implemented.
            self.shifter.0 = (0..32).fold(0, |word, _| (word << 1) | u32::from(wire.shift()));
        }
        if words == 0 {
            return Ok(false);
        }
        self.armed = false;
        // Functional choice: exchange/shift the whole stream in this call.
        // No arbitration, scan-line scheduling or bus-cycle costs are claimed.
        // Hardware interrupts before the final serial shift; that last shift
        // is collapsed here, and its incoming word is never written to RAM.
        Ok(true)
    }
}

struct Shifter(u32);

impl Device for Shifter {
    fn read_word(&mut self) -> u32 {
        //! Authority: Opera Hardware Specification, §3.19, p.97, step 2.
        self.0
    }

    fn write_word(&mut self, word: u32) {
        //! Authority: Opera Hardware Specification, §3.19, p.97, step 2.
        self.0 = word;
    }

    fn fifo_words(&self) -> usize {
        //! Authority: Opera Hardware Specification, §3.19, p.96 (one-word register).
        1
    }
}

#[cfg(test)]
mod transfer {
    use super::*;
    use crate::pbus::ExtensionKind;

    #[test]
    fn each_transfer_samples_the_current_control_pad_again() {
        let mut port = PlayerBus::default();
        port.load(&[
            crate::pbus::ControlPad {
                play: true,
                left_shift: true,
                ..Default::default()
            }
            .report(),
            Report::no_device(),
        ])
        .unwrap();
        for _ in 0..2 {
            let mut ram = Ram::default();
            port.write(0x570, 0x1000);
            port.write(0x578, 0x2000);
            port.write(0x574, 1 << 2);
            assert!(port.transfer(true, &mut ram).unwrap());
            assert_eq!(ram.writes[1].1, 0x8024_ff00);
        }
    }

    #[derive(Default)]
    struct Ram {
        writes: Vec<(u32, u32)>,
        reads: Vec<u32>,
    }

    impl Memory for Ram {
        fn read_word(&mut self, address: u32) -> u32 {
            //! Authority: Opera Hardware Specification, §3.19 (synthetic output RAM).
            self.reads.push(address);
            address ^ 0x9876_5432
        }

        fn write_word(&mut self, address: u32, word: u32) {
            //! Authority: Opera Hardware Specification, §3.19 (synthetic input RAM).
            // The specified ordering is input write, then output read.
            assert_eq!(self.writes.len(), self.reads.len());
            self.writes.push((address, word));
        }
    }

    #[test]
    fn control_port_stack_transfers_word_pairs_and_interrupts_at_end() {
        //! Authority: Opera Hardware Addresses, §2.1, p.17; Opera Hardware
        //! Specification, §§3.18.1–3.19.2; WO 94/10636, pp.17–18 (raw fixture).
        let mut port = PlayerBus::default();
        let mut ram = Ram::default();
        // Four raw 32-bit device reports, with the patent's expansion prefix.
        // These are synthetic data, not an FZ-1 button encoding.
        let input = [0x35ac_910e, 0x3123_4567, 0x37fe_dcba, 0x3000_0001];
        let reports: Vec<_> = input
            .iter()
            .map(|word| {
                let payload: Vec<_> = (0..27).rev().map(|bit| word & (1 << bit) != 0).collect();
                Report::extension(ExtensionKind::Expansion, false, &payload).unwrap()
            })
            .collect();
        port.load(&reports).unwrap();
        assert!(port.write(0x570, 0xff00_1003));
        assert!(port.write(0x578, 0xff00_2003));
        assert_eq!(port.read(0x570), Some(0x1000));
        assert_eq!(port.read(0x578), Some(0x2000));
        assert!(!port.transfer(true, &mut ram).unwrap()); // No length strobe.
                                                          // Sixty pairs means count-minus-one in stack data-bus bits 23:2.
        assert!(port.write(0x574, 0xff00_0003 | (59 << 2)));
        assert_eq!(port.read(0x574), Some(59 << 2));
        assert!(!port.transfer(false, &mut ram).unwrap()); // Master disabled.
        assert!(ram.writes.is_empty());
        assert!(port.transfer(true, &mut ram).unwrap());
        assert_eq!(ram.writes.len(), 60);
        assert_eq!(
            ram.reads,
            (0..60).map(|i| 0x2000 + i * 4).collect::<Vec<_>>()
        );
        for (index, &(address, word)) in ram.writes.iter().enumerate() {
            assert_eq!(address, 0x1000 + index as u32 * 4);
            assert_eq!(
                word,
                index
                    .checked_sub(1)
                    .and_then(|i| input.get(i))
                    .copied()
                    .unwrap_or(0)
            );
        }
        assert_eq!(port.read(0x570), Some(0x10f0));
        assert_eq!(port.read(0x578), Some(0x20f0));
        assert_eq!(port.read(0x574), Some(0x00ff_fffc));
        assert!(!port.transfer(true, &mut ram).unwrap()); // No automatic loop.
        assert_eq!(ram.writes.len(), 60);

        // Zero is not a completion poll or a valid one-pair request here.
        for invalid in [0, 60 << 2, 0x0080_0000] {
            port.write(0x574, invalid);
            assert!(port.transfer(true, &mut ram).is_err());
            assert_eq!(ram.writes.len(), 60);
        }
        port.load(&reports).unwrap();
        port.write(0x574, 4); // Minimum two word pairs, deliberately rearmed.
        assert!(port.transfer(true, &mut ram).unwrap());
        assert_eq!(ram.writes.len(), 62);
        assert_eq!(ram.writes[60].1, 0);
        assert_eq!(ram.writes[61].1, input[0]);
        // The second report shifted in after the final pair is not DMA-written.
        assert_eq!(port.shifter.0, input[1]);
        assert!(port.write(0x57c, u32::MAX));
        assert_eq!(port.read(0x57c), Some(0x00ff_fffc));
        assert!(!port.transfer(true, &mut ram).unwrap());
        assert_eq!(port.read(0x580), None);
        assert!(!port.write(0x580, 0));
        // A literal CPU value of sixty is fifteen in the stack, hence sixteen
        // pairs. Do not reinterpret it as sixty words to accommodate software.
        port.write(0x574, 60);
        assert_eq!(port.pending_words(true), Ok(16));
        assert!(port.transfer(true, &mut ram).unwrap());
        assert_eq!(ram.writes.len(), 78);
    }
}
