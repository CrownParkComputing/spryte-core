// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0

//! Shared CPU/DSP data word and explicit acknowledgement handshake.
//! Authority: WO 94/16383, RAM/IO special locations, printed pp.16-17;
//! Opera Hardware Addresses, section 2.4, DSPP, printed p.33, SEMAPHORE/SEMAACK.
//!
//! Contrary to Brief 010, reading does not consume or acknowledge the word.
//! Either writer replaces it and clears both ACKs. The patent does not number
//! the DSP-side status bits: choose the CPU window's bits 19:16 as bits 3:0.
//! Zero initial data/status are a project choice; a DSP status read trace and
//! a reset trace would settle the missing layout/reset specification.
//! Simultaneous writes are not timed: serialized API call order wins. An
//! arbitration specification or concurrent-write trace would settle priority.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Participant {
    Cpu,
    Dsp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Semaphore {
    word: u16,
    status: u16,
}

impl Semaphore {
    pub const CPU_WROTE: u16 = 8;
    pub const DSP_WROTE: u16 = 4;
    pub const CPU_ACK: u16 = 2;
    pub const DSP_ACK: u16 = 1;

    pub fn read(&self) -> u16 {
        self.word
    }

    pub fn status(&self) -> u16 {
        self.status
    }

    pub fn write(&mut self, writer: Participant, word: u16) {
        self.word = word;
        self.status = match writer {
            Participant::Cpu => Self::CPU_WROTE,
            Participant::Dsp => Self::DSP_WROTE,
        };
    }

    pub fn acknowledge(&mut self, reader: Participant) {
        self.status |= match reader {
            Participant::Cpu => Self::CPU_ACK,
            Participant::Dsp => Self::DSP_ACK,
        };
    }

    /// The documented CPU SEMAPHORE window, status in bits 19:16.
    pub fn cpu_word(&self) -> u32 {
        (u32::from(self.status) << 16) | u32::from(self.word)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writes_replace_data_and_acknowledgements_are_explicit() {
        let mut semaphore = Semaphore::default();
        semaphore.write(Participant::Cpu, 0xabcd);
        assert_eq!(semaphore.cpu_word(), 0x8abcd);
        for _ in 0..2 {
            assert_eq!(semaphore.read(), 0xabcd);
            assert_eq!(semaphore.status(), Semaphore::CPU_WROTE);
        }
        semaphore.acknowledge(Participant::Dsp);
        assert_eq!(semaphore.cpu_word(), 0x9abcd);
        semaphore.acknowledge(Participant::Cpu);
        assert_eq!(semaphore.cpu_word(), 0xbabcd);
        semaphore.write(Participant::Dsp, 0x1357);
        assert_eq!(semaphore.cpu_word(), 0x41357);
        semaphore.acknowledge(Participant::Cpu);
        assert_eq!(semaphore.cpu_word(), 0x61357);
        semaphore.write(Participant::Cpu, 0x2468);
        assert_eq!(semaphore.cpu_word(), 0x82468);
    }
}
