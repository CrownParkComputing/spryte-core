// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0
//
// The DSPP: the 3DO's digital signal processor.
//
// Noise, input channels, semaphores, reset clocks and instruction components.
//
// Authority: WO 94/16383, "Digital Signal Processor Architecture", the
// RAM/IO subsystem (pages 15-20) and the EIFIFO array (pages 23-24);
// "Opera Hardware Addresses", 1993-10-20, section 2.4, pages 33-34.

//! The DSPP's own data space: its noise source, and its input FIFO
//! channels, semaphore handshake and reset clock state. Instruction
//! components live in [`instructions`].
//!
//! Authority: The 3DO Company, WO 94/16383, *Digital Signal Processor
//! Architecture*, pages 15-20 (the RAM/IO address map and reset clocks) and
//! pages 23-24 (the external input FIFO array and its control unit);
//! and The 3DO Company, *Opera Hardware Addresses*, 20 October 1993,
//! section 2.4, pages 33-34 (the CLIO's window onto the DSPP).
//!
//! # What the DSPP's address space is
//!
//! The DSPP has its own address space, and it is not the CLIO's window
//! onto it. The patent gives the RAM/IO subsystem a 1k-word address
//! space with a ten-bit address bus:
//!
//! ```text
//! Register Set                                Address Range
//! External registers in (ETI)                 000h - 0FFh
//! Internal registers (TI)                     100h - 2FFh
//! External registers out (EO)                 300h - 3FFh
//! ```
//!
//! (page 15). The DSPP reads the ETI registers. Its direct-write reload
//! and semaphore ports are in EO; the CPU has a separate reload readback.
//!
//! Three things in the patent decide how a read is dispatched, so they
//! are stated before the code:
//!
//! - The special register locations inside that map. The noise generator
//!   is at 0EAh: "0EAh  Pseudorandom noise generator (white noise)"
//!   (page 16). The input FIFOs are at 0F0h-0FEh, "Input FIFOs, for
//!   example, 12 sampled sound channels and one for expansion bus
//!   peripherals if desired" and "Two additional input FIFOs, for
//!   example, for FM-synthesized sound or I's serial input data"
//!   (page 16). And 070h-07Eh is a second window onto them: "070h -
//!   07Eh  Read corresponding input FIFO in 0F0h - 0FEh, but without
//!   removing the input word from the FIFO" (page 16).
//! - The read direction is not symmetric with the write direction:
//!   "Addresses 000h - 0FFh are read only, as seen from outside the
//!   RAM/IO subsystem 24, and addresses 300h - 3FFh are write only.
//!   Addresses 100h - 2FFh are read/write, and may be accessed by the
//!   digital signal processor 10" (page 17). So the DSPP reads the input
//!   FIFOs; the CPU writes into the same space, and the control unit
//!   arbitrates between what the CPU writes and what the FIFOs hold.
//! - The low half of the ETI range is mirrored: "locations 000h - 07Fh
//!   are equivalent to locations 080h - 0FFh" (page 17). So the noise
//!   register is also at 06Ah. The one exception is the 070h-07Eh
//!   window, which the document gives its own meaning -- a read that
//!   does not consume -- and which therefore is *not* an alias of
//!   0F0h-0FEh even though the mirror rule would make it one.
//!
//! # What the corpus does not say about the channels
//!
//! The channel is the patent's unit: the EIFIFO array "is an array of
//! 15 16-bit wide, 8-word deep FIFOs, one corresponding to each of the
//! addresses 0F0h - 0FEh" (page 23), and the audio subsystem's
//! "13 data input FIFOs and four data output FIFOs, each of which are
//! referred to as a separate channel" (WO 94/10641, page 46).
//!
//! The CPU's path into a channel is separate from the DMA's. "The EI
//! FIFO control unit 356 also can receive input directly from a host
//! CPU, over lines 358. [...] The EI FIFO control unit 356 is
//! responsible for arbitrating between data arriving from the CPU
//! directly and data from one of the EI FIFOs to be written into EIRAM
//! 312. Note that the EI FIFO control unit 356 has temporary storage for
//! only two half words of data from the CPU" (page 24). So the CPU's
//! word waits in the control unit's temporary storage, the DMA's word
//! waits in the FIFO, and a read arbitrates between them.
//!
//! # The two registers called NOISE are not joined
//!
//! This module's noise register is the DSPP's, at 0EAh in the DSPP's own
//! data space. The CLIO's window also has a register called `NOISE`, at
//! x'17F0' from `CLIO_ADDR`: "x'17F0' 0001 0111 1111 00zz  NOISE  R
//! Read the noise value" (*Opera Hardware Addresses*, page 32). The
//! corpus does not link the two: the patent puts the generator in the
//! DSPP's address space, and the Opera document lists the CLIO's
//! register without saying what drives it or whether it is the DSPP's
//! own generator. **This project gives them separate state.** Nothing
//! here reads, writes or advances the CLIO's register, and the CLIO's
//! register does not advance this generator. A hardware trace would
//! settle whether the two are the same source; until then they are not
//! joined.
//!
//! # The noise sequence is this project's own
//!
//! The corpus says the register is a "Pseudorandom noise generator
//! (white noise)" and that is all it says. It does not give a
//! polynomial, a seed, or a sequence. The generator in this module is
//! therefore this project's own design, chosen from what the corpus
//! does say -- sixteen-bit values that differ from one read to the next
//! -- and documented in [`Noise`]. It is not expected to match the
//! hardware, and no trace could settle it: a trace can only show that
//! successive reads differ, as `docs/hardware/traces.md` says.

use std::fmt;

#[path = "dsp/mod.rs"]
pub mod instructions;

use alu::{Computation, OperandMask, DESTINATION};
use branches::Branches;
use fetch::{Arithmetic, Fetch, Instruction, Operand, OperandGroup, RegisterMap};
pub use instructions::{alu, branches, fetch, semaphores};
use semaphores::{Participant, Semaphore};

/// The DSPP's data-space offsets, in words from the base of its address
/// space.
///
/// These are the patent's own addresses, in its own notation: the
/// RAM/IO subsystem is mapped into "a 1k word address space" with a
/// ten-bit address bus, "RDADDR(9:0)" (pages 15 and 23). The text
/// extraction in `corpus/text/` renders the digit zero as the letter
/// O, so the patent's "OEAh" is 0EAh and "OFOQh" is 0F0h.
pub mod offsets {
    /// WO 94/16383, special register locations, printed p.16.
    pub const SEMAPHORE_STATUS: u16 = 0x0EC;
    pub const SEMAPHORE_DATA: u16 = 0x0ED;
    /// Any write sends this word to the CPU and asserts DSPPINT (patent p.16).
    pub const CPU_INTERRUPT: u16 = 0x3ee;
    pub const SEMAPHORE_ACK: u16 = 0x3EC;
    /// Write AUDLOCK; the MSB sets or clears it.
    /// Authority: WO 94/16383, printed p.16.
    pub const AUDLOCK: u16 = 0x3EB;
    pub const SEMAPHORE_WRITE: u16 = 0x3ED;

    /// WO 94/16383, RAM/IO special register locations, printed p.16.
    pub const CLOCK_COUNTER: u16 = 0x0EF;
    pub const CLOCK_RELOAD: u16 = 0x3EF;

    /// WO 94/16383, RAM/IO special register locations, printed p.17:
    /// "3FEh - 3FFh Audio Left and Right outputs."
    pub const AUDIO_LEFT: u16 = 0x3FE;
    pub const AUDIO_RIGHT: u16 = 0x3FF;

    /// Opera Hardware Addresses, section 2.4, printed p.34: CPU read offset.
    pub const CPU_CLOCK_RELOAD: u32 = 0x3FBC;

    /// The pseudorandom noise generator: "0EAh  Pseudorandom noise
    /// generator (white noise)" (page 16).
    pub const NOISE: u16 = 0x0EA;

    /// The first input FIFO's address: the FIFOs are at "0F0h - 0FEh"
    /// (page 16), one per channel.
    /// EI FIFO status words, one per input channel.
    /// Authority: WO 94/16383, printed pp.15-16 ("0D0h - 0DE  EIFIFO
    /// status words"); bit layout from Opera Hardware Addresses
    /// (1993-10-20), pp.29-30, for the same FIFOs through CLIO's window.
    pub const FIFO_STATUS_FIRST: u16 = 0x0D0;
    pub const FIFO_STATUS_LAST: u16 = 0x0DE;
    pub const INPUT_FIFO_FIRST: u16 = 0x0F0;

    /// The last input FIFO's address.
    pub const INPUT_FIFO_LAST: u16 = 0x0FE;

    /// The first address of the window that reads an input FIFO without
    /// consuming it: "070h - 07Eh  Read corresponding input FIFO in
    /// 0F0h - 0FEh, but without removing the input word from the FIFO"
    /// (page 16).
    pub const PEEK_FIRST: u16 = 0x070;

    /// The last address of that window.
    pub const PEEK_LAST: u16 = 0x07E;

    /// How many input FIFO channels there are: "an array of 15 16-bit
    /// wide, 8-word deep FIFOs, one corresponding to each of the
    /// addresses 0F0h - 0FEh" (page 23).
    pub const CHANNEL_COUNT: usize = 15;

    /// The start of the ETI range, "External registers in", which the
    /// DSPP reads and the CPU writes (page 15).
    pub const ETI_FIRST: u16 = 0x000;

    /// The end of the ETI range.
    pub const ETI_LAST: u16 = 0x0FF;

    /// The mirror: "locations 000h - 07Fh are equivalent to locations
    /// 080h - 0FFh" (page 17).
    pub const MIRROR_FIRST: u16 = 0x080;
}

/// What a read of an address in the DSPP's data space that this module
/// does not model returns.
///
/// The corpus does not define the value of the registers this module
/// leaves alone, such as the FIFO status words. Their read value is
/// unspecified; zero is the placeholder. Modelled registers, including
/// the clock counter, are read through their own paths. A hardware trace
/// has to settle the unmodelled values.
pub const DEFAULT_READ: u16 = 0;

/// WO 94/16383, RAM/IO reset logic, printed pp.19-20: 565 plus three
/// pipeline delay ticks gives the default 568-tick cycle.
const DEFAULT_CLOCK_RELOAD: u16 = 565;

/// The DSPP's noise source.
///
/// # What the corpus says
///
/// Only this: the DSPP's data space holds, at 0EAh, a "Pseudorandom
/// noise generator (white noise)" (WO 94/16383, page 16). The CLIO's
/// window holds a `NOISE` register that is read-only and is described as
/// "Read the noise value" (*Opera Hardware Addresses*, page 32). No
/// document in the corpus gives a polynomial, a seed, a period, or a
/// sequence.
///
/// # What this project chose, and why
///
/// The corpus constrains the generator in three ways: it is sixteen
/// bits wide, it is a hardware register of a chip that also contains a
/// shift register and an ALU, and its output is white noise.
///
/// The cheapest circuit that meets all three is a maximal-length linear
/// feedback shift register: sixteen flip-flops and a handful of
/// feedback taps. It is the generator a chip of this kind would
/// actually contain, it needs no arithmetic unit to run, and with a
/// primitive feedback polynomial it has the maximal period of 65535 --
/// so no value repeats inside any window a program would plausibly
/// read, and the register can never fall into a fixed pattern.
///
/// This project chooses the polynomial and the seed itself:
///
/// - The polynomial is `x^16 + x^15 + x^10 + x^5 + 1`, whose Galois
///   feedback mask is 0x8029: the taps are at bits 0, 3, 5 and 15, so
///   no two of them are adjacent and the mask is not its own
///   bit-reverse. The feedback network is therefore not a regular run
///   of bits, and the register's behaviour is not symmetric under bit
///   reversal. The rule the choice follows is: among the primitive
///   polynomials of degree sixteen, take the one whose feedback mask
///   has the fewest taps and no two adjacent, and which is not its own
///   bit-reverse; among those, the smallest mask. Degree sixteen admits
///   no primitive trinomials, so four taps is the fewest possible. The
///   unit test proves the period is 65535.
/// - The seed is 0x6B2D, a fixed constant of this project's choosing.
///   The corpus does not say what a reset leaves in the register, only
///   that reads return pseudo-random sixteen-bit values that differ
///   from one another. The seed must not be zero, because zero is the
///   fixed point of the feedback network and the register would then
///   return zero forever.
///
/// The sequence this produces is this project's own and is not expected
/// to match the hardware's. Nothing here was taken from, or checked
/// against, any other implementation: the polynomial was arrived at by
/// enumerating the primitive polynomials of degree sixteen and applying
/// the rule above, and the seed was chosen as a non-zero constant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Noise {
    /// The value the register holds: the value the next read returns.
    state: u16,
}

impl Noise {
    /// The feedback mask of the shift register: the polynomial
    /// `x^16 + x^15 + x^10 + x^5 + 1`, in the right-shifting Galois
    /// form, with the taps at bits 0, 3, 5 and 15.
    ///
    /// This project chose it; see the module's documentation.
    pub const FEEDBACK: u16 = 0x8029;

    /// The state the register starts from.
    ///
    /// This project chose it; see the module's documentation.
    pub const SEED: u16 = 0x6B2D;

    /// A noise source in its power-on state.
    pub fn new() -> Self {
        Noise { state: Noise::SEED }
    }

    /// The value the register holds, without generating a new one.
    ///
    /// This is the value the next [`Noise::read`] will return.
    pub fn peek(&self) -> u16 {
        self.state
    }

    /// The next value, and the register's new state.
    ///
    /// Successive calls return different values: the register's period
    /// is the full 65535, and no state repeats within it.
    pub fn read(&mut self) -> u16 {
        let value = self.state;
        self.advance();
        value
    }

    /// One step of the shift register.
    ///
    /// The state shifts right; the bit that falls off the bottom is
    /// XORed back in through the feedback taps.
    fn advance(&mut self) {
        let shifted_out = self.state & 1;
        self.state >>= 1;
        if shifted_out != 0 {
            self.state ^= Noise::FEEDBACK;
        }
    }
}

impl Default for Noise {
    fn default() -> Self {
        Noise::new()
    }
}

// Authority: WO 94/16383 pp.22–24; Opera Hardware Specification §3.13.4.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
struct Fifo {
    words: [u16; 8],
    head: u8,
    len: u8,
    fault: bool,
    end: bool,
}

impl Fifo {
    fn push(&mut self, word: u16) -> bool {
        if self.len == 8 {
            self.fault = true;
            return false;
        }
        self.words[usize::from((self.head + self.len) & 7)] = word;
        self.len += 1;
        true
    }

    fn pop(&mut self) -> Option<u16> {
        if self.len == 0 {
            return None;
        }
        let word = self.words[usize::from(self.head)];
        self.head = (self.head + 1) & 7;
        self.len -= 1;
        Some(word)
    }

    fn status(&self) -> u16 {
        u16::from(self.len) | (u16::from(self.fault) << 4) | (u16::from(self.end) << 5)
    }
}

/// Eight queued DMA words and the separate EIRAM input latch (WO 94/16383, pp.23–24).
/// The first read returns the held value and requests a refill. A DMA push
/// queues a word for that refill. An empty refill holds the previous value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Channel {
    cpu_word: Option<u16>,
    fifo: Fifo,
    eiram: u16,
    last_read: u16,
}

impl Channel {
    pub fn new() -> Self {
        Self::default()
    }

    /// CPU input latch; a later DMA refill replaces the latch.
    pub fn write_cpu_word(&mut self, word: u16) {
        self.cpu_word = Some(word);
        self.eiram = word;
    }

    /// Queue without replacing unread samples. Full queues reject the word.
    pub fn push_dma_word(&mut self, word: u16) -> bool {
        if !self.fifo.push(word) {
            return false;
        }
        self.cpu_word = None;
        true
    }

    pub fn peek(&self) -> u16 {
        self.eiram
    }

    /// Read and complete the refill for an isolated data-port operation.
    pub fn read(&mut self) -> u16 {
        let word = self.capture();
        self.refill();
        word
    }

    fn capture(&mut self) -> u16 {
        self.last_read = self.eiram;
        self.eiram
    }

    fn refill(&mut self) {
        if self.cpu_word.is_none() {
            if let Some(next) = self.fifo.pop() {
                self.eiram = next;
            } else {
                self.fifo.fault = true;
            }
        }
    }

    /// FIFO faults persist until FIFOINIT (Hardware Addresses p.25).
    pub fn status(&self) -> u16 {
        self.fifo.status() | u16::from(self.cpu_word.is_some() && self.fifo.len == 0)
    }

    pub fn cpu_word(&self) -> Option<u16> {
        self.cpu_word
    }

    pub fn dma_word(&self) -> Option<u16> {
        (self.fifo.len != 0).then(|| self.fifo.words[usize::from(self.fifo.head)])
    }

    pub fn last_read(&self) -> u16 {
        self.last_read
    }
}

// A request moves at most three 32-bit words (§3.18.1): six samples fit
// when an input has at most two left, or an output contains at least six.
fn read_input(
    channels: &mut [Channel; offsets::CHANNEL_COUNT],
    refills: &mut u16,
    index: usize,
) -> u16 {
    *refills |= 1 << index;
    channels[index].capture()
}

fn write_output(fifos: &mut [Fifo; 4], requests: &mut u32, addr: u16, word: u16) {
    match addr {
        0x3f0..=0x3f3 => {
            let index = usize::from(addr - 0x3f0);
            fifos[index].push(word);
            if fifos[index].len >= 6 || (fifos[index].end && fifos[index].len >= 2) {
                *requests |= 1 << (16 + index);
            }
        }
        0x3fd => {
            for (index, fifo) in fifos.iter_mut().enumerate() {
                if word & (1 << index) != 0 {
                    fifo.end = true;
                    if fifo.len >= 2 {
                        *requests |= 1 << (16 + index);
                    }
                }
            }
        }
        _ => {}
    }
}

/// What an address in the DSPP's data space names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Target {
    /// The noise generator.
    Noise,
    /// An input FIFO channel, read so as to consume.
    Input(usize),
    /// An input FIFO channel, read so as not to consume.
    Peek(usize),
    /// An input FIFO channel's status word.
    FifoStatus(usize),
    OutputStatus(usize),
    SemaphoreStatus,
    SemaphoreData,
    ClockCounter,
}

/// The DSPP.
///
/// This holds the noise generator, input FIFO channels, semaphore handshake,
/// reset clock state and data-space decoder. Instruction components are exposed
/// through [`instructions`]; their caller supplies program and data memory.
///
/// The DSPP has no revision parameter, unlike the CLIO: the corpus
/// describes one DSPP and gives no version field for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dsp {
    /// The noise source.
    noise: Noise,

    /// The input FIFO channels.
    channels: [Channel; offsets::CHANNEL_COUNT],
    input_refills: u16,
    output_fifos: [Fifo; 4],
    dma_requests: u32,
    dma_stopped: u32,
    pending_dma_interrupts: u32,
    cpu_interrupt_pending: bool,

    semaphore: Semaphore,

    /// N RAM is addressed by the ten-bit PC, although CPU windows expose
    /// only its 512 physical words.
    n_ram: [u16; 1024],
    // Decode operand words on upload. Errors take effect only if the DSP fetches that word as an operand.
    operand_groups: Box<[Result<OperandGroup, &'static str>; 1024]>,
    plans: Plans,

    /// General ETI registers, stored as the 080h..=0FFh half of the mirror.
    eti: [u16; 128],

    /// TI/IRAM, the DSPP's 256 read/write internal registers, mirrored across
    /// `0x100..=0x1FF` and `0x200..=0x2FF` (WO 94/16383, p.17).
    iram: [u16; 256],

    /// EO output latches, readable by the CPU through CLIO only.
    eo: [u16; 256],

    fetch: Fetch,
    branches: Branches,
    computation: Computation,
    register_map: RegisterMap,
    asleep: bool,
    /// Ticks the instruction just executed takes.
    step_ticks: u8,
    /// System ticks delivered and not yet used by an instruction; negative
    /// while an instruction is still in progress.
    tick_credit: i32,

    /// Host instrumentation; never read by emulated behaviour.
    pub counters: crate::counters::Dsp,

    // WO 94/16383, RAM/IO reset logic, pp.19-20. No DSP tick executor is
    // connected, so the counter holds its loaded value: CPU bus cycles and
    // reads do not stand in for DSP ticks. A clocked executor with enable,
    // underflow and the three pipeline delay ticks is needed to advance it.
    clock_counter: u16,
    clock_reload: u16,
    /// DMA words delivered to each input FIFO, so a starved channel can
    /// be told from a channel nobody reads. Diagnostic only.
    dma_per_channel: [u64; offsets::CHANNEL_COUNT],
    /// Where the running program reads in its external-input space, for a
    /// host that is reporting what the machine is doing. Diagnostic only:
    /// nothing emulated reads it.
    eti_reads: Box<[u32; 256]>,
    /// AUDLOCK: with it set the cyclic restart comes from the audio
    /// left/right clock rather than the DSPP's own down counter.
    /// Authority: WO 94/16383, printed pp.19-20; Opera Hardware
    /// Specification, section 3.13.1, p.73.
    audlock: bool,
    clock_delay: u8,
    // CPU readback is the last DSP write, not the live reload register.
    // Opera Hardware Addresses, section 2.4, p.34: invalid at power-up
    // and after a two-tick reset until DSP software writes the reload word.
    reload_readback: Option<u16>,
}

impl Dsp {
    /// A DSPP in its power-on state.
    pub fn new() -> Self {
        //! Authority: WO 94/16383, RAM/IO reset logic, printed pp.19-20;
        //! Opera Hardware Addresses, section 2.4, printed p.34.
        Dsp {
            noise: Noise::new(),
            channels: [Channel::new(); offsets::CHANNEL_COUNT],
            input_refills: 0,
            output_fifos: [Fifo::default(); 4],
            dma_requests: 0x1fff,
            dma_stopped: 0,
            pending_dma_interrupts: 0,
            cpu_interrupt_pending: false,
            semaphore: Semaphore::default(),
            n_ram: [0; 1024],
            operand_groups: Box::new([OperandGroup::decode(0); 1024]),
            plans: Plans::default(),
            eti: [0; 128],
            iram: [0; 256],
            eo: [0; 256],
            fetch: Fetch::default(),
            branches: Branches::default(),
            computation: Computation::default(),
            register_map: RegisterMap::default(),
            asleep: false,
            step_ticks: 1,
            tick_credit: 0,
            counters: crate::counters::Dsp::default(),
            // Choose the completed hardware-reset clock state; the patent
            // holds hardware reset for at least two ticks. This does not
            // specify pre-reset power-up contents or alter Dsp::reset.
            clock_counter: DEFAULT_CLOCK_RELOAD,
            clock_reload: DEFAULT_CLOCK_RELOAD,
            audlock: false,
            eti_reads: Box::new([0; 256]),
            dma_per_channel: [0; offsets::CHANNEL_COUNT],
            clock_delay: 0,
            reload_readback: None,
        }
    }

    /// Apply the one- or two-tick Ext_Reset pulse selected by DSPPRST0/1.
    pub fn tick_reset(&mut self, two_ticks: bool) {
        //! Authority: WO 94/16383, RAM/IO reset logic, printed pp.19-20;
        //! Opera Hardware Addresses, section 2.4, printed p.33.
        // Register names specify pulse duration, not written data. Each
        // asserted tick loads the prior reload into the counter and sets
        // reload to 565. One tick preserves the selected COUNTER period,
        // not reload itself; two ticks propagate 565 into the counter.
        // This follows the patent over Brief 042's conflicting end values.
        for _ in 0..if two_ticks { 2 } else { 1 } {
            self.clock_counter = self.clock_reload;
            self.clock_reload = DEFAULT_CLOCK_RELOAD;
        }
        if two_ticks {
            self.reload_readback = None;
        }
        self.clock_delay = 0;
        self.audlock = false;
        self.eo[usize::from(offsets::AUDLOCK - 0x300)] = 0;
        self.cpu_interrupt_pending = false;
        self.reset_execution();
        // Leave noise, channels and semaphore alone: the corpus does not
        // map its general clearing of processor registers/latches to these
        // peripheral states. Their reset mapping needs documentation or a
        // trace. No executing PC/enable/pipeline state is owned here; that
        // documented processor reset awaits a DSP executor. Dsp::reset is
        // the separate, unchanged full-chip policy, not a tick reset.
    }

    /// Last DSP-written reload word, or invalid CPU readback.
    pub fn reload_readback(&self) -> Option<u16> {
        //! Authority: Opera Hardware Addresses, section 2.4, printed p.34.
        self.reload_readback
    }

    /// Reset the DSPP.
    ///
    /// The corpus does not describe what a DSPP reset leaves in the
    /// noise register or in the channels -- the patent's DSPP reset is
    /// a tick reset of the processor, not a description of these
    /// registers -- so this puts the noise source back to its seed and
    /// empties the channels and semaphore. Semaphore reset values are also
    /// unspecified. A hardware trace has to confirm these choices.
    pub fn reset(&mut self) {
        self.noise = Noise::new();
        self.cpu_interrupt_pending = false;
        self.init_fifos(0x000f_7fff);
        self.semaphore = Semaphore::default();
        self.reset_execution();
    }

    /// Perform one complete, isolated DSPP data-port read.
    /// A consuming input read returns the held word before completing its refill.
    pub fn read(&mut self, addr: u16) -> u16 {
        let word = self.read_data(addr);
        if self.input_refills != 0 {
            self.refill_inputs();
        }
        word
    }

    fn read_data(&mut self, addr: u16) -> u16 {
        //! Authority: WO 94/16383, RAM/IO subsystem, printed pp.16–17, 23–24.
        match addr {
            offsets::ETI_FIRST..=offsets::ETI_LAST => match Dsp::classify(addr) {
                Some(Target::Noise) => self.noise.read(),
                Some(Target::Input(index)) => {
                    read_input(&mut self.channels, &mut self.input_refills, index)
                }
                Some(Target::Peek(index)) => self.channels[index].peek(),
                Some(Target::FifoStatus(index)) => self
                    .channels
                    .get(index)
                    .map_or(0, |channel| channel.status()),
                Some(Target::OutputStatus(index)) => self.output_fifos[index].status(),
                Some(Target::SemaphoreStatus) => self.semaphore.status(),
                Some(Target::SemaphoreData) => self.semaphore.read(),
                Some(Target::ClockCounter) => self.clock_counter,
                None => self.eti[usize::from(addr & 0x7f)],
            },
            0x100..=0x2ff => self.iram[usize::from((addr - 0x100) & 0xff)],
            // EO is write-only from the DSPP's data port.
            _ => DEFAULT_READ,
        }
    }

    /// Read the DSPP's data space without consuming anything.
    ///
    /// The corpus gives the non-consuming read to the 070h-07Eh window
    /// only. For the noise register this returns the value the register
    /// holds without generating a new one, which is a choice: the
    /// corpus describes no non-consuming read of the noise register.
    pub fn peek(&self, addr: u16) -> u16 {
        //! Authority: WO 94/16383, RAM/IO subsystem, printed pp.16-17, 20.
        match addr {
            offsets::ETI_FIRST..=offsets::ETI_LAST => match Dsp::classify(addr) {
                Some(Target::Noise) => self.noise.peek(),
                Some(Target::Input(index)) => self.channels[index].peek(),
                Some(Target::Peek(index)) => self.channels[index].peek(),
                Some(Target::FifoStatus(index)) => self
                    .channels
                    .get(index)
                    .map_or(0, |channel| channel.status()),
                Some(Target::OutputStatus(index)) => self.output_fifos[index].status(),
                Some(Target::SemaphoreStatus) => self.semaphore.status(),
                Some(Target::SemaphoreData) => self.semaphore.read(),
                Some(Target::ClockCounter) => self.clock_counter,
                None => self.eti[usize::from(addr & 0x7f)],
            },
            0x100..=0x2ff => self.iram[usize::from((addr - 0x100) & 0xff)],
            _ => DEFAULT_READ,
        }
    }

    /// The CPU's write path into the DSPP's external-input space.
    ///
    /// The patent does not say which external address the CPU writes to
    /// reach a particular FIFO: it says only that "the EI FIFO control
    /// unit 356 monitors external address and data bus lines, chip
    /// selects and read/write strobes" (page 24). The only
    /// address-to-channel correspondence the corpus gives is the FIFO's
    /// own: "one corresponding to each of the addresses 0F0h - 0FEh"
    /// (page 23). So a write to an input FIFO's address is taken as a
    /// write to that channel, which is an inference, and a hardware
    /// trace has to confirm it.
    ///
    /// A word written this way waits in the control unit's temporary
    /// storage; it is not put in the FIFO. A read arbitrates the two.
    pub fn write_external(&mut self, addr: u16, word: u16) {
        if let Some(index) = Dsp::input_channel(addr) {
            self.channels[index].write_cpu_word(word);
        } else if (offsets::ETI_FIRST..=offsets::ETI_LAST).contains(&addr) {
            self.eti[usize::from(addr & 0x7f)] = word;
        }
    }

    /// Direct DSP writes to EO ports.
    pub fn write(&mut self, addr: u16, word: u16) {
        //! Authority: WO 94/16383, RAM/IO subsystem, printed pp.16-17, 20;
        //! Opera Hardware Addresses, section 2.4, printed p.34.
        if !(0x300..=0x3ff).contains(&addr) {
            return;
        }
        self.eo[usize::from(addr - 0x300)] = word;
        write_output(&mut self.output_fifos, &mut self.dma_requests, addr, word);
        match addr {
            offsets::CPU_INTERRUPT => self.cpu_interrupt_pending = true,
            offsets::AUDLOCK => self.audlock = word & 0x8000 != 0,
            offsets::SEMAPHORE_WRITE => self.semaphore.write(Participant::Dsp, word),
            offsets::SEMAPHORE_ACK => self.semaphore.acknowledge(Participant::Dsp),
            offsets::CLOCK_RELOAD => {
                self.clock_reload = word;
                self.reload_readback = Some(word);
                // A direct write changes reload, not the current counter.
                // No width mask beyond the 16-bit data word is specified.
            }
            _ => {}
        }
    }

    #[inline]
    fn fetch_group(
        fetch: &mut Fetch,
        program: &[u16; 1024],
        groups: &[Result<OperandGroup, &'static str>; 1024],
    ) -> Result<OperandGroup, &'static str> {
        let address = usize::from(fetch.pc());
        fetch.word(program);
        groups[address]
    }

    /// Write one physical N-RAM word through the CPU's CLIO window.
    pub fn write_code(&mut self, addr: u16, word: u16) {
        //! Authority: Opera Hardware Addresses, section 2.4, printed p.33.
        if addr < 512 {
            self.n_ram[usize::from(addr)] = word;
            self.plans.generation = self.plans.generation.wrapping_add(1);
            self.operand_groups[usize::from(addr)] = OperandGroup::decode(word);
        }
    }

    /// Whether AUDLOCK selects the audio left/right clock as the cyclic
    /// restart, in place of the DSPP's own down counter.
    /// Authority: Opera Hardware Specification, section 3.13.1, p.73.
    pub fn audlock(&self) -> bool {
        self.audlock
    }

    /// Apply the externally supplied AUDWS edge when AUDLOCK selects it.
    /// Authority: WO 94/16383, printed p.21: reload the counter with the
    /// current reload value as well as restarting execution. This is a
    /// cyclic reset; it does not replace reload with 565 or clear AUDLOCK.
    pub fn audio_clock_edge(&mut self) {
        if self.audlock {
            self.clock_counter = self.clock_reload;
            self.clock_delay = 0;
            self.reset_execution();
        }
    }

    /// One word of the DSPP's internal RAM, for a host reporting what the
    /// program has computed. Pure read.
    pub fn iram_word(&self, index: usize) -> u16 {
        self.iram.get(index & 0xff).copied().unwrap_or(0)
    }

    /// The word sitting in the external-input store at `addr`, for a host
    /// reporting what the program is working from. Pure read: it does not
    /// consume a FIFO or disturb the channel arbitration the way a real
    /// read would.
    pub fn eti_word(&self, addr: u16) -> u16 {
        self.eti[usize::from(addr & 0x7f)]
    }

    /// DMA halfwords delivered to input FIFO `channel`.
    pub fn dma_words_for(&self, channel: usize) -> u64 {
        self.dma_per_channel.get(channel).copied().unwrap_or(0)
    }

    /// How many times the running program read `addr` in its
    /// external-input space. Pure read; never alters DSPP state.
    pub fn eti_read_count(&self, addr: u16) -> u32 {
        self.eti_reads.get(usize::from(addr)).copied().unwrap_or(0)
    }

    /// One word of the loaded DSPP program, for a host that is reporting
    /// what the machine is running. Pure read; never alters DSPP state.
    pub fn program_word(&self, index: usize) -> Option<u16> {
        self.n_ram.get(index).copied()
    }

    /// Read one EO latch through the CPU's CLIO window.
    pub fn read_eo(&self, addr: u16) -> u16 {
        //! Authority: WO 94/16383, RAM/IO subsystem, printed pp.15-17.
        if (0x300..=0x3ff).contains(&addr) {
            self.eo[usize::from(addr - 0x300)]
        } else {
            DEFAULT_READ
        }
    }

    /// Current signed 16-bit stereo sample latched at EO `0x3FE` (Left) and
    /// `0x3FF` (Right). Pure read; never alters DSPP state.
    pub fn audio_output(&self) -> [i16; 2] {
        //! Authority: WO 94/16383, RAM/IO special register locations, printed p.17.
        [
            self.eo[usize::from(offsets::AUDIO_LEFT - 0x300)] as i16,
            self.eo[usize::from(offsets::AUDIO_RIGHT - 0x300)] as i16,
        ]
    }

    /// Advance the DSPP's cyclic sample clock by one system tick (M25M).
    /// Returns `true` on counter reload. Underflow restarts execution only
    /// when AUDLOCK has not selected the external serializer clock.
    ///
    /// Authority: WO 94/16383, RAM/IO reset logic, printed pp.19-20:
    /// `clock_counter` counts down to zero, followed by 3 pipeline delay
    /// ticks (565 + 3 = 568 ticks total), then reloads from `clock_reload`
    /// and resets DSPP execution when `clock_reload != 0`.
    pub fn tick_clock(&mut self) -> bool {
        if self.clock_counter > 0 {
            self.clock_counter -= 1;
            return false;
        }
        if self.clock_reload == 0 {
            return false;
        }
        self.clock_delay += 1;
        if self.clock_delay >= 3 {
            self.clock_delay = 0;
            self.clock_counter = self.clock_reload;
            // AUDLOCK selects the serializer edge instead of this counter.
            // Opera Hardware Specification §3.13.1 p.73.
            if !self.audlock {
                self.reset_execution();
            }
            return true;
        }
        false
    }

    /// Advance the DSPP's cyclic sample clock by two system ticks (one 12.5 MHz CPU cycle).
    /// Returns `true` if the counter reloaded during either tick.
    #[inline]
    pub fn tick_clock_2(&mut self) -> bool {
        if self.clock_counter >= 2 {
            self.clock_counter -= 2;
            return false;
        }
        let first = self.tick_clock();
        let second = self.tick_clock();
        first || second
    }

    /// How many whole CPU cycles (two system ticks each) the sample clock
    /// can be advanced by `skip_clock_cycles` with no reload in them.
    ///
    /// Authority: host scheduling for overclock modes only (CLEAN-ROOM.md
    /// section 6); not the documented machine.
    pub(crate) fn quiet_clock_cycles(&self) -> u32 {
        if self.clock_counter >= 2 {
            u32::from(self.clock_counter / 2)
        } else if self.clock_reload == 0 {
            // A zero reload never restarts: the counter only runs down.
            u32::MAX
        } else {
            0
        }
    }

    /// Advance the sample clock by `cycles` quiet cycles, as `tick_clock_2`
    /// would that many times. Caller keeps within `quiet_clock_cycles`.
    ///
    /// Authority: host scheduling for overclock modes only (CLEAN-ROOM.md
    /// section 6); not the documented machine.
    pub(crate) fn skip_clock_cycles(&mut self, cycles: u32) {
        let ticks = u16::try_from(cycles.saturating_mul(2)).unwrap_or(u16::MAX);
        self.clock_counter = self.clock_counter.saturating_sub(ticks);
    }

    /// `run_ticks` for a span of any length: the same credit, the same
    /// instructions, one call.
    ///
    /// Authority: host scheduling for overclock modes only (CLEAN-ROOM.md
    /// section 6); not the documented machine.
    pub(crate) fn run_ticks_span(&mut self, ticks: u32) -> Result<(), &'static str> {
        if self.asleep {
            return Ok(());
        }
        self.tick_credit += i32::try_from(ticks).unwrap_or(i32::MAX);
        while self.tick_credit > 0 {
            self.step()?;
            if self.asleep {
                self.tick_credit = 0;
                break;
            }
            self.tick_credit -= i32::from(self.step_ticks);
        }
        Ok(())
    }

    /// Current ten-bit program counter.
    pub fn pc(&self) -> u16 {
        self.fetch.pc()
    }

    /// Most recently fetched instruction/operand word.
    pub fn nrc(&self) -> u16 {
        self.fetch.nrc()
    }

    /// Run the DSPP for `ticks` system ticks.
    ///
    /// An instruction is executed whole, at the tick it starts on, and the
    /// ticks it takes are then waited out: one for each program word loaded
    /// into NRC (the instruction and each operand word), one for each
    /// further operand a registered word names, and one more for each
    /// indirect operand. A sleeping DSPP uses none.
    ///
    /// Authority: WO 94/16383, printed pp.19 (the counter counts system
    /// clock ticks; 568 ticks' worth of operations per sample), 30 (mode 00
    /// instructions execute in a single clock tick except the moves) and
    /// 42-43 (an immediate or direct operand needs one tick to fetch and
    /// load, an indirect one two).
    pub fn run_ticks(&mut self, ticks: u8) -> Result<(), &'static str> {
        if self.asleep {
            return Ok(());
        }
        self.tick_credit += i32::from(ticks);
        while self.tick_credit > 0 {
            self.step()?;
            if self.asleep {
                self.tick_credit = 0;
                break;
            }
            self.tick_credit -= i32::from(self.step_ticks);
        }
        Ok(())
    }

    /// Execute one DSPP instruction.
    pub fn step(&mut self) -> Result<(), &'static str> {
        //! Authority: WO 94/16383, Figs.2-3,7-10, printed pp.6-15,27-48;
        //! Appendices I-III, printed pp.49-72.
        if self.asleep {
            return Ok(());
        }
        let result = self.execute_awake();
        // The board advances two M25 ticks per instruction. Operand reads
        // within one modeled instruction see the held word before refill
        // (WO 94/16383, p.24). The individual data-port ticks are not modeled.
        if self.input_refills != 0 {
            self.refill_inputs();
        }
        result
    }

    #[inline(never)]
    fn refill_inputs(&mut self) {
        let mut refills = std::mem::take(&mut self.input_refills);
        while refills != 0 {
            let index = refills.trailing_zeros() as usize;
            refills &= refills - 1;
            let channel = &mut self.channels[index];
            channel.refill();
            if channel.fifo.len <= 2 {
                self.dma_requests |= 1 << index;
            }
        }
    }

    // Keep the operand decoder's stack frame off the per-cycle sleep path.
    #[inline(never)]
    fn execute_awake(&mut self) -> Result<(), &'static str> {
        self.counters.instructions += 1;
        self.step_ticks = 1;

        let branch_word = self.branches.fetch(&mut self.fetch, &self.n_ram);
        // An arithmetic word is decoded and run here, ahead of the control
        // match, so that its fields are never packed into an `Instruction`.
        // Host speed only; emulated behaviour unchanged.
        if branch_word.word & 0x8000 == 0 {
            if !branch_word.delay_slot {
                let arithmetic = Arithmetic::decode(branch_word.word);
                let first = self.fetch.pc();
                let key = self.plans.key(branch_word.word, self.computation.mask);
                let plan = &mut self.plans.list[usize::from(first) & 0x3ff];
                if plan.key != key {
                    *plan = Plan::walk(
                        key,
                        arithmetic,
                        self.computation.mask,
                        first,
                        &self.operand_groups,
                    );
                }
                // The plan and the computation are copied out so that the
                // data port is `self` itself, with no borrow struct to build
                // per instruction. Host speed only; emulated behaviour
                // unchanged.
                let plan = *plan;
                self.step_ticks = plan.ticks;
                self.fetch.words(u16::from(plan.words), &self.n_ram);
                let mut computation = self.computation.clone();
                let result = computation.execute_steps(
                    arithmetic,
                    self.register_map,
                    self,
                    &plan.steps[..usize::from(plan.len)],
                    plan.fail,
                );
                self.computation = computation;
                result?;
            }
            return Ok(());
        }
        match Instruction::decode(branch_word.word) {
            Instruction::Arithmetic(_) => {}
            Instruction::Control(control) if control.mode != 0 => {
                self.branches.conditional(control, self.computation.status);
            }
            Instruction::Control(control) => {
                let special_op = (u8::from(control.flag_select) << 2) | control.flag_mask;
                match special_op {
                    0 => match ((control.address >> 7) & 7) as u8 {
                        0 => {}
                        1 => self.branches.accumulator(self.computation.accumulator),
                        2 => self.register_map.base = (control.address & 0x3f) as u8,
                        3 => self.register_map.map = (control.address & 7) as u8,
                        4 => self.branches.rts(),
                        5 => {
                            // The patent orders the five request bits as
                            // MULT1, MULT2, ALU1, ALU2, BS but does not number
                            // them individually. Map that printed order to
                            // NRC(4:0), high to low.
                            let mask = (control.address & 0x1f) as u8;
                            self.computation.mask = OperandMask {
                                m1: mask & 0x10 != 0,
                                m2: mask & 0x08 != 0,
                                a1: mask & 0x04 != 0,
                                a2: mask & 0x02 != 0,
                                barrel: mask & 0x01 != 0,
                            };
                        }
                        7 if !branch_word.delay_slot => self.asleep = true,
                        _ => {}
                    },
                    1 => self.branches.jump(control.address),
                    2 => self.branches.jsr(&self.fetch, control.address),
                    3 => self.branches.branch_from(control.address),
                    4 if !branch_word.delay_slot => {
                        let operand =
                            Self::fetch_group(&mut self.fetch, &self.n_ram, &self.operand_groups)?
                                .operands
                                .into_iter()
                                .next()
                                .ok_or("move register has no operand")?;
                        self.step_ticks =
                            1 + operand_ticks(operand) + u8::from(control.address & 0x10 != 0);
                        let loaded = operand.load(self.register_map, self);
                        let destination = Operand::Register {
                            number: (control.address & 0xf) as u8,
                            indirect: control.address & 0x10 != 0,
                            write_back: false,
                        }
                        .destination(self.register_map, self)?;
                        <Dsp as instructions::DataMemory>::write(self, destination, loaded.value);
                    }
                    6 | 7 if !branch_word.delay_slot => {
                        let operand =
                            Self::fetch_group(&mut self.fetch, &self.n_ram, &self.operand_groups)?
                                .operands
                                .into_iter()
                                .next()
                                .ok_or("move has no operand")?;
                        self.step_ticks = 1 + operand_ticks(operand) + u8::from(special_op == 7);
                        let loaded = operand.load(self.register_map, self);
                        let destination = Operand::Address {
                            address: control.address,
                            indirect: special_op == 7,
                            write_back: false,
                        }
                        .destination(self.register_map, self)?;
                        <Dsp as instructions::DataMemory>::write(self, destination, loaded.value);
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }

    /// CPU-side access, separate from the existing channel-write API.
    pub fn semaphore(&self) -> &Semaphore {
        &self.semaphore
    }

    pub fn semaphore_mut(&mut self) -> &mut Semaphore {
        &mut self.semaphore
    }

    /// The DMA's path into a channel.
    ///
    /// This is the EIO controller's output port, "which is connected to
    /// the write port of a dual port EIFIFO FIFO array 314" (page 23).
    pub fn push_dma_word(&mut self, channel: usize, word: u16) {
        if self.channels[channel].push_dma_word(word) {
            self.dma_per_channel[channel] += 1;
        }
        if self.channels[channel].fifo.len > 2 {
            self.dma_requests &= !(1 << channel);
        }
    }

    pub(crate) fn take_cpu_interrupt(&mut self) -> bool {
        std::mem::take(&mut self.cpu_interrupt_pending)
    }

    pub(crate) fn dma_requests(&self) -> u32 {
        self.dma_requests & !self.dma_stopped
    }

    pub(crate) fn rearm_dma(&mut self, channel: usize) {
        self.dma_stopped &= !(1 << channel);
        if channel < 13 {
            self.channels[channel].fifo.end = false;
        }
    }

    pub(crate) fn stop_dma(&mut self, channel: usize) {
        self.dma_stopped |= 1 << channel;
        if channel < 13 {
            self.channels[channel].fifo.end = true;
        } else if (16..20).contains(&channel) {
            self.output_fifos[channel - 16].end = false;
        }
    }

    pub(crate) fn fifo_status(&self, channel: usize) -> u16 {
        match channel {
            0..=14 => self.channels[channel].status(),
            16..=19 => self.output_fifos[channel - 16].status(),
            _ => 0,
        }
    }

    pub(crate) fn defer_dma_interrupt(&mut self, channel: usize) {
        self.pending_dma_interrupts |= 1 << channel;
    }

    #[inline]
    pub(crate) fn take_dma_interrupts(&mut self) -> u32 {
        if self.pending_dma_interrupts == 0 {
            return 0;
        }
        self.completed_dma_interrupts()
    }

    #[inline(never)]
    fn completed_dma_interrupts(&mut self) -> u32 {
        let mut pending = self.pending_dma_interrupts;
        let mut completed = 0;
        while pending != 0 {
            let channel = pending.trailing_zeros() as usize;
            pending &= pending - 1;
            if self.channels[channel].fifo.len == 0 {
                self.pending_dma_interrupts &= !(1 << channel);
                completed |= 1 << (16 + channel);
            }
        }
        completed
    }

    pub(crate) fn output_words(&self, channel: usize) -> usize {
        usize::from(self.output_fifos[channel].len)
    }

    pub(crate) fn pop_output(&mut self, channel: usize) -> u16 {
        let fifo = &mut self.output_fifos[channel];
        let word = fifo.pop().expect("DMA checks output FIFO count");
        if fifo.len < 6 && !(fifo.end && fifo.len >= 2) {
            self.dma_requests &= !(1 << (16 + channel));
        }
        word
    }

    pub(crate) fn init_fifos(&mut self, mask: u32) {
        for index in 0..offsets::CHANNEL_COUNT {
            if mask & (1 << index) != 0 {
                self.channels[index] = Channel::new();
                self.dma_requests |= 1 << index;
            }
        }
        for index in 0..4 {
            if mask & (1 << (16 + index)) != 0 {
                self.output_fifos[index] = Fifo::default();
                self.dma_requests &= !(1 << (16 + index));
            }
        }
        self.input_refills &= !(mask as u16);
        self.dma_stopped &= !mask;
        self.pending_dma_interrupts &= !mask;
    }

    /// The noise source, for a caller that wants it directly.
    pub fn noise(&mut self) -> u16 {
        self.noise.read()
    }

    /// One of the input FIFO channels.
    pub fn channel(&self, index: usize) -> &Channel {
        &self.channels[index]
    }

    /// One of the input FIFO channels, mutably.
    pub fn channel_mut(&mut self, index: usize) -> &mut Channel {
        &mut self.channels[index]
    }

    /// The index of the channel an input FIFO address names.
    fn input_channel(addr: u16) -> Option<usize> {
        if (offsets::INPUT_FIFO_FIRST..=offsets::INPUT_FIFO_LAST).contains(&addr) {
            Some((addr - offsets::INPUT_FIFO_FIRST) as usize)
        } else {
            None
        }
    }

    /// Reset DSPP execution (PC=0, clear branch/sleep/register-map/computation state).
    /// Triggered by the internal clock counter reload (WO 94/16383, pp.19-21:
    /// "All sequential logic will be zeroed and the DSP program will start afresh")
    /// and by CLIO's AUDOUT right->left L/R clock edge (Opera Hardware
    /// Addresses, section 2.4, p.22).
    pub fn reset_execution(&mut self) {
        //! Authority: WO 94/16383, pp.19-21; Opera Hardware Addresses, section 2.4, p.22, 33.
        self.fetch = Fetch::default();
        self.branches = Branches::default();
        self.computation = Computation::default();
        self.register_map = RegisterMap::default();
        self.asleep = false;
        self.tick_credit = 0;
    }

    /// What an address in the DSPP's data space names.
    ///
    /// The document's own assignments are taken first, and the mirror
    /// rule is applied only to what is left: "locations 000h - 07Fh are
    /// equivalent to locations 080h - 0FFh" (page 17) would make
    /// 070h-07Eh an alias of 0F0h-0FEh, but the document gives the
    /// lower window its own meaning, and the specific text wins.
    fn classify(addr: u16) -> Option<Target> {
        //! Authority: WO 94/16383, RAM/IO special register locations and
        //! address mirrors, printed pp.16-17.
        // Preserve the separately specified peek window, then apply the
        // ETI mirror to all other special registers, including FIFO status.
        let addr = if addr < offsets::PEEK_FIRST {
            addr | offsets::MIRROR_FIRST
        } else {
            addr
        };
        match addr {
            offsets::SEMAPHORE_STATUS => return Some(Target::SemaphoreStatus),
            offsets::SEMAPHORE_DATA => return Some(Target::SemaphoreData),
            offsets::CLOCK_COUNTER => return Some(Target::ClockCounter),
            _ => {}
        }
        if addr == offsets::NOISE {
            return Some(Target::Noise);
        }
        if (offsets::PEEK_FIRST..=offsets::PEEK_LAST).contains(&addr) {
            return Some(Target::Peek((addr - offsets::PEEK_FIRST) as usize));
        }
        if let Some(index) = Dsp::input_channel(addr) {
            return Some(Target::Input(index));
        }
        if (offsets::FIFO_STATUS_FIRST..=offsets::FIFO_STATUS_LAST).contains(&addr) {
            return Some(Target::FifoStatus(
                (addr - offsets::FIFO_STATUS_FIRST) as usize,
            ));
        }
        if (0xe0..=0xe3).contains(&addr) {
            return Some(Target::OutputStatus(usize::from(addr - 0xe0)));
        }
        None
    }
}

/// Ticks to fetch and load one operand: one, and one more to resolve an
/// indirect address. Authority: WO 94/16383, printed pp.42-43.
fn operand_ticks(operand: Operand) -> u8 {
    1 + u8::from(matches!(
        operand,
        Operand::Address { indirect: true, .. } | Operand::Register { indirect: true, .. }
    ))
}

/// One arithmetic instruction with its operand words already walked, so
/// that executing it again repeats the reads without re-deriving which
/// operand feeds which latch. Host cache: derived from N-RAM and OP_MASK
/// alone, rebuilt whenever either differs, and never emulated state.
#[derive(Clone, Copy)]
struct Plan {
    /// Instruction word, OP_MASK and N-RAM generation this was walked for.
    key: u64,
    steps: [(Operand, u8); 5],
    len: u8,
    /// Operand words the walk fetched, including one it failed on.
    words: u8,
    /// Ticks the instruction takes: one for its own word and each
    /// operand's.
    ticks: u8,
    fail: Option<&'static str>,
}

impl Plan {
    /// Walk the operand words that follow `instruction` at `first`, as
    /// `Computation::execute_groups` does, recording instead of reading.
    /// Authority: WO 94/16383, pp.37-45; Appendix II pp.57-58, 61.
    #[cold]
    #[inline(never)]
    fn walk(
        key: u64,
        instruction: fetch::Arithmetic,
        mask: OperandMask,
        first: u16,
        groups: &[Result<OperandGroup, &'static str>; 1024],
    ) -> Self {
        let mut plan = Plan {
            key,
            steps: [(Operand::Immediate(0), 0); 5],
            len: 0,
            words: 0,
            ticks: 1,
            fail: None,
        };
        let requests = instruction.requests(mask);
        let count = instruction.operand_count(mask) + usize::from(requests[4]);
        let required = requests.iter().filter(|&&r| r).count();
        if count < required || count > required + 1 {
            plan.fail = Some("operand count does not match computation and optional destination");
            return plan;
        }
        let mut request = requests.iter().enumerate().filter(|(_, r)| **r);
        let mut destinations = 0;
        let mut loaded = 0;
        while loaded < count {
            let address = (first + u16::from(plan.words)) & fetch::ADDRESS_MASK;
            plan.words += 1;
            let group = match groups[usize::from(address)] {
                Ok(group) => group,
                Err(error) => {
                    plan.fail = Some(error);
                    return plan;
                }
            };
            if loaded + group.operands.len() > count {
                plan.fail = Some("operand group exceeds remaining operand count");
                return plan;
            }
            for &operand in group.operands.iter() {
                let (role, writes) = match request.next() {
                    Some((index, _)) => (
                        index as u8,
                        matches!(
                            operand,
                            Operand::Address {
                                write_back: true,
                                ..
                            } | Operand::Register {
                                write_back: true,
                                ..
                            }
                        ),
                    ),
                    None if matches!(operand, Operand::Immediate(_)) => {
                        plan.fail = Some("immediate write address");
                        return plan;
                    }
                    None => (DESTINATION, true),
                };
                plan.steps[usize::from(plan.len)] = (operand, role);
                plan.len += 1;
                plan.ticks += operand_ticks(operand);
                if writes {
                    if destinations == 2 {
                        plan.fail = Some("write destinations exceed WRITE0/WRITE1");
                        return plan;
                    }
                    destinations += 1;
                }
                loaded += 1;
            }
        }
        plan
    }
}

#[derive(Clone)]
struct Plans {
    list: Box<[Plan; 1024]>,
    /// Counts N-RAM writes; a plan from an earlier count is stale.
    generation: u32,
}

impl Plans {
    fn key(&self, word: u16, mask: OperandMask) -> u64 {
        let mask = u64::from(mask.m1) << 4
            | u64::from(mask.m2) << 3
            | u64::from(mask.a1) << 2
            | u64::from(mask.a2) << 1
            | u64::from(mask.barrel);
        u64::from(self.generation) << 24 | u64::from(word) << 8 | mask
    }
}

impl Default for Plans {
    fn default() -> Self {
        Plans {
            list: Box::new(
                [Plan {
                    // No instruction word has bits above the generation.
                    key: u64::MAX,
                    steps: [(Operand::Immediate(0), 0); 5],
                    len: 0,
                    words: 0,
                    ticks: 1,
                    fail: None,
                }; 1024],
            ),
            generation: 0,
        }
    }
}

// A cache holds nothing a DSPP has: two chips in the same state are equal
// whatever either has cached.
impl PartialEq for Plans {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for Plans {}

impl fmt::Debug for Plans {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Plans")
    }
}

impl instructions::DataMemory for Dsp {
    #[inline]
    fn read(&mut self, address: u16) -> u16 {
        // I-RAM has no read side effect and no host count (the counts cover
        // addresses below 0x100 only), so it is served directly.
        if (0x100..=0x2ff).contains(&address) {
            return self.iram[usize::from((address - 0x100) & 0xff)];
        }
        let word = self.read_data(address);
        if let Some(slot) = self.eti_reads.get_mut(usize::from(address)) {
            *slot = slot.saturating_add(1);
        }
        if matches!(Dsp::classify(address), Some(Target::Input(_))) {
            self.counters.channel_reads += 1;
            if word != 0 {
                self.counters.channel_reads_nonzero += 1;
            }
        }
        word
    }

    #[inline]
    fn write(&mut self, address: u16, value: u16) {
        match address {
            0x100..=0x2ff => self.iram[usize::from((address - 0x100) & 0xff)] = value,
            0x300..=0x3ff => {
                // MOVE and arithmetic write-back use separate data ports;
                // both must contribute to the same host diagnostics.
                if matches!(address, offsets::AUDIO_LEFT | offsets::AUDIO_RIGHT) {
                    self.counters.audio_writes += 1;
                    if value != 0 {
                        self.counters.audio_writes_nonzero += 1;
                    }
                }
                Dsp::write(self, address, value);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arithmetic_reads_rewritten_operands_at_execution_time() {
        let mut dsp = Dsp::new();
        dsp.write_code(0, 0x4400);
        dsp.write_code(2, 0x83fe); // Write left DAC.
        for value in [0x123, 0x456] {
            dsp.write_code(1, 0xc000 | value);
            dsp.fetch.jump(0);
            dsp.step().unwrap();
            assert_eq!(dsp.audio_output()[0], value as i16);
        }
        dsp.write_code(1, 0xbc00); // Invalid pair of write-back operands.
        dsp.fetch.jump(0);
        assert!(dsp.step().is_err());
        assert_eq!(dsp.pc(), 2);
    }

    #[test]
    fn program_counters_include_move_reads_and_arithmetic_audio_writes() {
        // Host diagnostics must count both execution data ports. The program
        // uses MOVE and arithmetic transfers from the same FIFO to the DAC.
        let mut dsp = Dsp::new();
        dsp.push_dma_word(0, 0x0123);
        dsp.push_dma_word(0, 0x0456);
        for (index, word) in [
            0x2400, 0x80f0, // Prime FIFO 0's held word.
            0x9bfe, 0x80f0, // MOVE FIFO 0 -> left.
            0x4400, 0x80f0, 0x83ff, // Arithmetic transfer FIFO 0 -> right.
            0x4400, 0xc000, 0x83fe, // Arithmetic zero -> left.
            0x9bee, 0xc001, // Non-audio EO write.
        ]
        .into_iter()
        .enumerate()
        {
            dsp.write_code(index as u16, word);
        }
        for _ in 0..5 {
            dsp.step().unwrap();
        }
        assert_eq!(dsp.audio_output(), [0, 0x0456]);
        assert_eq!(dsp.counters.audio_writes, 3);
        assert_eq!(dsp.counters.audio_writes_nonzero, 2);
        assert_eq!(dsp.counters.channel_reads, 3);
        assert_eq!(dsp.counters.channel_reads_nonzero, 2);
        assert_eq!(dsp.eti_read_count(0xf0), 3);
    }

    #[test]
    fn operand_reads_share_the_held_word_until_the_instruction_finishes() {
        let mut dsp = Dsp::new();
        dsp.push_dma_word(0, 0x1234);
        dsp.push_dma_word(0, 0x2345);
        for (address, word) in [
            0x2400, 0x80f0, // Prime without a destination.
            0x6620, 0x80f0, 0x80f0, 0x8100, // Add two same-instruction reads.
        ]
        .into_iter()
        .enumerate()
        {
            dsp.write_code(address as u16, word);
        }
        dsp.step().unwrap();
        assert_eq!(dsp.peek(0x70), 0x1234);
        assert_eq!(dsp.fifo_status(0), 1);
        dsp.step().unwrap();
        assert_eq!(dsp.iram_word(0), 0x2468);
        assert_eq!(dsp.peek(0x70), 0x2345);
        assert_eq!(dsp.fifo_status(0), 0);
    }

    #[test]
    fn fifo_preserves_eight_samples_and_rejects_overflow_without_replacing_them() {
        let mut channel = Channel::new();
        for word in 1..=8 {
            assert!(channel.push_dma_word(word));
        }
        assert!(!channel.push_dma_word(0xffff));
        assert_eq!(channel.read(), 0);
        for word in 1..=8 {
            assert_eq!(channel.peek(), word);
            assert_eq!(channel.read(), word);
        }
        assert_eq!(channel.read(), 8);
        assert_eq!(channel.status(), 0x10);
    }

    #[test]
    fn instructions_take_a_tick_for_each_word_and_each_indirection() {
        //! Authority: WO 94/16383, printed pp.30 and 42-43.
        let mut dsp = Dsp::new();
        for (address, word) in [
            0x2400, // ACC = A1, one operand ...
            0x8100, // ... direct at 100h: two ticks.
            0x2400, // The same ...
            0x8500, // ... indirect through 100h: three ticks.
            0x9b00, // MOVE to EO 300h ...
            0xc123, // ... of an immediate: two ticks.
            0x0000, // NOP: one tick.
        ]
        .into_iter()
        .enumerate()
        {
            dsp.write_code(address as u16, word);
        }
        dsp.iram[0] = 0x101;
        let mut starts = Vec::new();
        for _ in 0..9 {
            dsp.run_ticks(1).unwrap();
            starts.push(dsp.pc());
        }
        // The PC after each tick: an instruction's words are consumed on
        // the tick it starts, and the next starts when its ticks are up.
        assert_eq!(starts, [2, 2, 4, 4, 4, 6, 6, 7, 8]);
        assert_eq!(dsp.read_eo(0x300), 0x0123);
    }

    #[test]
    fn step_executes_move_iram_eo_and_branches() {
        //! Authority: WO 94/16383, printed pp.15-17,29-34; Appendix I,
        //! printed pp.51-54.
        let mut dsp = Dsp::new();

        // MOVE immediate -> IRAM, then MOVE IRAM -> EO.
        dsp.write_code(0, 0x9900); // MOVE direct 100h.
        dsp.write_code(1, 0xc123); // 0123h immediate operand.
        dsp.write_code(2, 0x9b00); // MOVE direct 300h.
        dsp.write_code(3, 0x8100); // Direct operand at 100h.
        dsp.step().unwrap();
        assert_eq!(dsp.iram[0], 0x0123);
        assert_eq!(dsp.pc(), 2);
        dsp.step().unwrap();
        assert_eq!(dsp.read_eo(0x300), 0x0123);
        assert_eq!(dsp.pc(), 4);

        // JUMP retains one latency word, suppresses its arithmetic work, and
        // resumes at the absolute ten-bit target.
        dsp.write_code(4, 0x8408); // JUMP 008h.
        dsp.write_code(5, 0x0000); // Arithmetic latency word.
        dsp.write_code(8, 0x9901); // MOVE direct 101h.
        dsp.write_code(9, 0xc456); // 0456h immediate operand.
        dsp.step().unwrap();
        assert_eq!(dsp.pc(), 5);
        dsp.step().unwrap();
        assert_eq!(dsp.pc(), 8);
        dsp.step().unwrap();
        assert_eq!(dsp.iram[1], 0x0456);
        assert_eq!(dsp.pc(), 10);

        // General ETI locations share the documented low/high mirror.
        dsp.write_external(0x80, 0xabcd);
        assert_eq!(dsp.read(0), 0xabcd);

        // DSPPRST restarts execution and wakes SLEEP without clearing RAM.
        dsp.write_code(0, 0x8380); // Super-special SLEEP (bits 9:7 = 111).
        dsp.reset();
        dsp.step().unwrap();
        assert!(dsp.asleep);
        assert_eq!(dsp.pc(), 1);
        dsp.tick_reset(false);
        assert!(!dsp.asleep);
        assert_eq!(dsp.pc(), 0);
        assert_eq!(dsp.iram[0], 0x0123);

        // Super-special sub-opcode lives in NRC(9:7), leaving NRC(5:0) for RBASE,
        // NRC(2:0) for RMAP, and NRC(4:0) for OP_MASK without colliding.
        dsp.write_code(0, 0x8105); // RBASE 5 (low 3 bits == 5 must NOT trigger OP_MASK).
        dsp.write_code(1, 0x8183); // RMAP 3.
        dsp.write_code(2, 0x8285); // OP_MASK 0b00101 (a1 + barrel).
        dsp.write_code(3, 0x8280); // OP_MASK 0 (clear).
        dsp.reset();
        dsp.step().unwrap();
        assert_eq!(dsp.register_map.base, 5);
        assert_eq!(dsp.computation.mask, OperandMask::default());
        dsp.step().unwrap();
        assert_eq!(dsp.register_map.map, 3);
        dsp.step().unwrap();
        assert!(dsp.computation.mask.a1 && dsp.computation.mask.barrel);
        assert!(!dsp.computation.mask.m1 && !dsp.computation.mask.m2 && !dsp.computation.mask.a2);
        dsp.step().unwrap();
        assert_eq!(dsp.computation.mask, OperandMask::default());
    }
}

impl Default for Dsp {
    fn default() -> Self {
        Dsp::new()
    }
}

impl fmt::Display for Channel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "cpu={:?} dma={:?} last={:04X}",
            self.cpu_word,
            self.dma_word(),
            self.last_read
        )
    }
}

#[cfg(test)]
mod tick_reset {
    use super::*;

    #[test]
    fn fifo_status_mirrors_are_nonconsuming_and_reach_arithmetic_operands() {
        // WO 94/16383, pp.15-17: 000h-07Fh mirrors 080h-0FFh,
        // with the separately specified non-consuming 070h-07Eh window.
        let mut dsp = Dsp::new();
        for channel in 0..offsets::CHANNEL_COUNT {
            dsp.push_dma_word(channel, 0x1234 + channel as u16);
            assert_eq!(dsp.read(0x50 + channel as u16), 1);
            assert_eq!(dsp.read(0xd0 + channel as u16), 1);
            assert_eq!(dsp.read(0x70 + channel as u16), 0);
        }
        for channel in 0..4u16 {
            dsp.write(0x3f0 + channel, 0xabcd);
            assert_eq!(dsp.read(0x60 + channel), 1);
            assert_eq!(dsp.read(0xe0 + channel), 1);
        }
        // Transfer low-mirror EI status through the arithmetic data port.
        for (index, word) in [0x4400, 0x8050, 0x8100].into_iter().enumerate() {
            dsp.write_code(index as u16, word);
        }
        dsp.step().unwrap();
        assert_eq!(dsp.iram_word(0), 1);
        assert_eq!(dsp.read(0xf0), 0);
        assert_eq!(dsp.read(0x70), 0x1234);
        assert_eq!(dsp.read(0xf0), 0x1234); // The empty refill sets underflow.
        assert_eq!(dsp.read(0x50), 0x10);
        assert_eq!(dsp.read(0xd0), 0x10);
    }

    #[test]
    fn an_input_fifo_reports_what_it_holds_and_whether_it_ran_dry() {
        //! Authority: WO 94/16383, printed pp.15-16 ("0D0h - 0DE  EIFIFO
        //! status words") and p.23 ("If the corresponding FIFO in EIFIFO
        //! array 314 is empty, then the last-read value is repeated. A
        //! FIFO underflow bit is also set in the FIFO status word");
        //! Opera Hardware Addresses (1993-10-20) pp.29-30 for the layout,
        //! "bit 0->3 Count(0->3), bit 4-> Under flow(EI)".
        //!
        //! A voice asks this word whether its channel has a sample before
        //! it fetches one. Answer zero and the voice skips its decode and
        //! mixes silence, which is what this tree did for every title.
        let mut dsp = Dsp::new();
        let status = |dsp: &mut Dsp| dsp.read(offsets::FIFO_STATUS_FIRST + 4);

        assert_eq!(status(&mut dsp), 0, "an untouched channel holds nothing");

        dsp.push_dma_word(4, 0x1234);
        assert_eq!(status(&mut dsp), 1, "one word waiting");

        assert_eq!(dsp.read(offsets::INPUT_FIFO_FIRST + 4), 0);
        assert_eq!(status(&mut dsp), 0, "the queued word moved into EIRAM");
        assert_eq!(dsp.peek(offsets::PEEK_FIRST + 4), 0x1234);

        // Reading an empty channel repeats the last value and raises the
        // underflow bit.
        assert_eq!(dsp.read(offsets::INPUT_FIFO_FIRST + 4), 0x1234);
        assert_eq!(
            status(&mut dsp),
            1 << 4,
            "empty, with the underflow bit raised"
        );

        // A fresh word restores the count; FIFOINIT clears the sticky fault.
        dsp.push_dma_word(4, 0x5678);
        assert_eq!(status(&mut dsp), 0x11);
        dsp.init_fifos(1 << 4);
        assert_eq!(status(&mut dsp), 0);
        assert_eq!(dsp.peek(offsets::PEEK_FIRST + 4), 0);

        // Every channel has its own word at its own address.
        dsp.push_dma_word(0, 0x9abc);
        assert_eq!(dsp.read(offsets::FIFO_STATUS_FIRST), 1);
        assert_eq!(dsp.read(offsets::FIFO_STATUS_FIRST + 7), 0);
    }

    #[test]
    fn audlock_edge_discards_counter_delay_and_preserves_reload_selection() {
        // WO 94/16383, printed pp.20-21: AUDWS reloads the current period.
        let mut dsp = Dsp::new();
        dsp.write(offsets::CLOCK_RELOAD, 1);
        dsp.tick_reset(false);
        dsp.write(offsets::CLOCK_RELOAD, 1);
        dsp.write_code(0, 0x8380);
        dsp.step().unwrap();
        dsp.tick_clock(); // Counter reaches zero.
        dsp.tick_clock(); // First of the three underflow delay ticks.
        dsp.audio_clock_edge(); // AUDLOCK is clear: no effect.
        assert_eq!(dsp.pc(), 1);
        assert_eq!(dsp.clock_delay, 1);
        dsp.write(offsets::AUDLOCK, 0x8000);
        dsp.audio_clock_edge();
        assert_eq!(dsp.read(offsets::CLOCK_COUNTER), 1);
        assert_eq!(dsp.clock_delay, 0);
        assert_eq!(dsp.reload_readback(), Some(1));
        assert_eq!(dsp.pc(), 0);
        dsp.step().unwrap(); // The sleeping program woke.
        assert_eq!(dsp.counters.instructions, 2);
        dsp.write(offsets::CLOCK_RELOAD, 0);
        dsp.audio_clock_edge();
        assert_eq!(dsp.read(offsets::CLOCK_COUNTER), 0);
        assert_eq!(dsp.reload_readback(), Some(0));
        assert!(dsp.audlock());
        for _ in 0..8 {
            assert!(!dsp.tick_clock());
        }
    }

    #[test]
    fn audlock_suppresses_counter_resets_without_stopping_the_counter() {
        let mut dsp = Dsp::new();
        dsp.write(offsets::CLOCK_RELOAD, 1);
        dsp.tick_reset(false);
        dsp.write(offsets::CLOCK_RELOAD, 1);
        dsp.write(offsets::AUDLOCK, 0x8000);
        dsp.write_code(0, 0x8380); // SLEEP leaves PC at 1.
        dsp.step().unwrap();
        let mut reloads = 0;
        for _ in 0..16 {
            reloads += u32::from(dsp.tick_clock());
        }
        assert!(reloads > 1, "the down-counter still clocks and reloads");
        assert_eq!(
            dsp.pc(),
            1,
            "counter expiry must not restart AUDLOCK execution"
        );
        dsp.step().unwrap();
        assert_eq!(
            dsp.counters.instructions, 1,
            "still asleep until the selected edge"
        );
        dsp.write(offsets::AUDLOCK, 0);
        for _ in 0..568 {
            dsp.tick_clock();
        }
        assert_eq!(dsp.pc(), 0);
        dsp.step().unwrap();
        assert_eq!(dsp.counters.instructions, 2);
    }

    #[test]
    fn audlock_is_the_msb_of_a_write_to_3eb() {
        //! Authority: WO 94/16383, printed p.16 ("Write AUDLOCK; MSB
        //! sets/clears") and pp.19-20 (the audlock bit at address 3EB
        //! enables the externally supplied cyclic reset).
        let mut dsp = Dsp::new();
        assert!(!dsp.audlock(), "a machine starts on its own down counter");

        dsp.write(offsets::AUDLOCK, 0x8000);
        assert!(dsp.audlock(), "the MSB sets it");

        dsp.write(offsets::AUDLOCK, 0x7fff);
        assert!(!dsp.audlock(), "and clears it, whatever the lower bits say");

        dsp.write(offsets::AUDLOCK, 0xffff);
        assert!(dsp.audlock());
    }

    #[test]
    fn a_program_that_zeroes_its_reload_still_restarts_under_audlock() {
        //! A program that selects audlock disables its own down counter
        //! ("if the value in reload register 336 is zero, cycling is
        //! disabled", WO 94/16383 pp.19-20) and relies on the left/right
        //! edge instead. Without that edge it sleeps once and for good,
        //! which is silence.
        let mut dsp = Dsp::new();
        dsp.write(offsets::CLOCK_RELOAD, 0);
        dsp.write(offsets::AUDLOCK, 0x8000);

        // The down counter is no longer a restart source.
        for _ in 0..4096 {
            assert!(!dsp.tick_clock(), "a zero reload disables cycling");
        }

        // The board's left/right edge is, and it wakes a sleeping program.
        dsp.reset_execution();
        assert!(dsp.audlock(), "the selection survives the restart");
    }

    #[test]
    fn reset_pulses_propagate_reload_and_select_cycle() {
        //! Authority: WO 94/16383, RAM/IO subsystem, printed pp.16-17,
        //! 19-20; Opera Hardware Addresses, section 2.4, printed pp.33-34.
        let mut dsp = Dsp::new();
        assert_eq!(dsp.clock_reload, 565);
        assert_eq!(dsp.read(offsets::CLOCK_COUNTER), 565);
        assert_eq!(dsp.reload_readback(), None);

        // DSP direct writes change reload without immediately resetting time.
        dsp.write(offsets::CLOCK_RELOAD, 321);
        dsp.write(offsets::CLOCK_COUNTER, 999); // DSP counter is read-only.
        dsp.write_external(offsets::CLOCK_RELOAD, 999); // No CPU write port.
        assert_eq!(dsp.read(offsets::CLOCK_COUNTER), 565);
        assert_eq!(dsp.reload_readback(), Some(321));
        let mut two_ticks = dsp.clone();

        dsp.tick_reset(false);
        assert_eq!(dsp.read(offsets::CLOCK_COUNTER), 321);
        assert_eq!(dsp.peek(0x06F), 321); // ETI mirror, not a CPU window.
        assert_eq!(dsp.clock_reload, 565); // Even ONE tick sets reload to 565.
        assert_eq!(dsp.reload_readback(), Some(321)); // Last DSP write survives.

        two_ticks.tick_reset(true);
        assert_eq!(two_ticks.clock_reload, 565);
        assert_eq!(two_ticks.read(offsets::CLOCK_COUNTER), 565);
        // The patent's three delay ticks, not a simulated tick executor.
        assert_eq!(u32::from(two_ticks.read(offsets::CLOCK_COUNTER)) + 3, 568);
        assert_eq!(two_ticks.reload_readback(), None);

        // A second asserted tick must propagate the 565 written by the first.
        dsp.tick_reset(false);
        assert_eq!(dsp.read(offsets::CLOCK_COUNTER), 565);
        two_ticks.write(offsets::CLOCK_RELOAD, 777);
        assert_eq!(two_ticks.reload_readback(), Some(777));
        assert_eq!(two_ticks.read(offsets::CLOCK_COUNTER), 565);
        two_ticks.tick_reset(false);
        assert_eq!(two_ticks.read(offsets::CLOCK_COUNTER), 777);

        // Zero reload disables cycling (p.19); do not clamp it to a minimum.
        dsp.write(offsets::CLOCK_RELOAD, 0);
        dsp.tick_reset(false);
        assert_eq!(dsp.read(offsets::CLOCK_COUNTER), 0);
        assert_eq!(dsp.clock_reload, 565);
    }

    #[test]
    fn cyclic_568_tick_clock_resets_execution_and_zero_reload_disables_cycling() {
        //! Authority: WO 94/16383, RAM/IO reset logic, printed pp.19-20.
        let mut dsp = Dsp::new();
        dsp.write_code(0, 0x8402); // JUMP 2
        dsp.write_code(1, 0x8402); // delay slot JUMP 2
        dsp.write_code(2, 0x8402); // idle loop at 2
        dsp.step().unwrap();
        dsp.step().unwrap();
        assert_eq!(dsp.pc(), 2);

        for _ in 0..567 {
            dsp.tick_clock();
        }
        assert_eq!(dsp.pc(), 2);

        dsp.tick_clock(); // 568th tick completes the 565 + 3 cycle.
        assert_eq!(dsp.pc(), 0);
        assert_eq!(dsp.read(offsets::CLOCK_COUNTER), 565);

        // Zero reload disables cycling when counter reaches zero.
        dsp.write(offsets::CLOCK_RELOAD, 0);
        dsp.tick_reset(false);
        dsp.write(offsets::CLOCK_RELOAD, 0);
        dsp.step().unwrap();
        dsp.step().unwrap();
        assert_eq!(dsp.pc(), 2);
        for _ in 0..10 {
            dsp.tick_clock();
        }
        assert_eq!(dsp.pc(), 2);
    }

    #[test]
    fn tick_reset_preserves_peripherals_by_explicit_policy() {
        //! Authority: WO 94/16383, RAM/IO reset logic, printed pp.20-21;
        //! Brief 042, deliberate policy where peripheral reset mapping is absent.
        let mut dsp = Dsp::new();
        dsp.noise();
        dsp.write_external(offsets::INPUT_FIFO_FIRST, 0x1234);
        dsp.push_dma_word(0, 0xabcd);
        dsp.semaphore_mut().write(Participant::Cpu, 0x5678);
        let before = dsp.clone();
        for two_ticks in [false, true] {
            dsp.tick_reset(two_ticks);
            assert_eq!(dsp.noise, before.noise);
            assert_eq!(dsp.channels, before.channels);
            assert_eq!(dsp.semaphore, before.semaphore);
        }
    }
}

#[cfg(test)]
mod semaphore_ports {
    use super::*;

    #[test]
    fn dsp_ports_and_mirrors_share_the_cpu_handshake() {
        let mut dsp = Dsp::new();
        dsp.semaphore_mut().write(Participant::Cpu, 0x1234);
        assert_eq!(dsp.read(offsets::SEMAPHORE_DATA), 0x1234);
        assert_eq!(dsp.read(0x06D), 0x1234);
        assert_eq!(dsp.read(offsets::SEMAPHORE_STATUS), Semaphore::CPU_WROTE);
        dsp.write(offsets::SEMAPHORE_ACK, 0xffff);
        assert_eq!(dsp.peek(0x06C), Semaphore::CPU_WROTE | Semaphore::DSP_ACK);
        dsp.write(offsets::SEMAPHORE_WRITE, 0xabcd);
        assert_eq!(dsp.semaphore().cpu_word(), 0x4abcd);
        dsp.semaphore_mut().acknowledge(Participant::Cpu);
        assert_eq!(
            dsp.read(offsets::SEMAPHORE_STATUS),
            Semaphore::DSP_WROTE | Semaphore::CPU_ACK
        );
    }
}

#[cfg(test)]
mod noise {
    use super::*;

    /// The routine `dsp.noise` covers: reads of the DSPP noise register
    /// return pseudo-random sixteen-bit values, and successive reads
    /// differ.
    #[test]
    fn successive_reads_differ() {
        let mut dsp = Dsp::new();
        let mut previous = dsp.read(offsets::NOISE);
        for _ in 0..10_000 {
            let value = dsp.read(offsets::NOISE);
            assert_ne!(value, previous, "the noise register repeated a value");
            previous = value;
        }
    }

    /// The register is sixteen bits wide, and this project's generator
    /// does not repeat itself within a short window.
    ///
    /// The corpus says the register is sixteen bits and that its
    /// successive reads differ; it says nothing about how far apart two
    /// values may repeat. This test therefore holds this project's own
    /// generator to the claim its documentation makes of it, and does
    /// not claim anything about the hardware.
    #[test]
    fn the_generator_does_not_repeat_within_a_short_window() {
        let mut dsp = Dsp::new();
        let mut values = Vec::new();
        for _ in 0..256 {
            // The register is sixteen bits wide: the corpus says so, and
            // the type says it here.
            let value: u16 = dsp.read(offsets::NOISE);
            values.push(value);
        }
        // 256 distinct values out of 256 reads: not a counter, not a
        // repeated pattern.
        let mut sorted = values.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(sorted.len(), 256);
        // The high and low halves are both used.
        assert!(values.iter().any(|v| v & 0x8000 != 0));
        assert!(values.iter().any(|v| v & 0x8000 == 0));
    }

    /// The generator has the full period the primitive polynomial
    /// gives it, so no value repeats within 65535 reads.
    ///
    /// The corpus says nothing about a period. This test proves the
    /// polynomial *this project* chose is primitive, and it is what
    /// makes "successive reads differ" true for any window a program
    /// would plausibly read.
    #[test]
    fn the_period_is_the_full_65535() {
        let mut noise = Noise::new();
        let mut seen = vec![false; 1 << 16];
        for count in 1..=65535usize {
            let value = noise.read();
            assert!(
                !seen[value as usize],
                "the sequence repeated after {count} reads"
            );
            seen[value as usize] = true;
        }
        assert_eq!(seen.iter().filter(|seen| **seen).count(), 65535);
        // And the register is back where it started.
        assert_eq!(noise.peek(), Noise::SEED);
    }

    /// The seed is not zero: zero is the fixed point of the feedback
    /// network, and a register started there would return zero forever.
    ///
    /// The corpus does not say what a reset leaves in the register; this
    /// project chose the seed, and this is the constraint the choice
    /// has to meet.
    #[test]
    fn the_seed_is_not_the_fixed_point() {
        assert_ne!(Noise::SEED, 0);
        let mut noise = Noise::new();
        assert_ne!(noise.read(), 0);
    }

    /// The first value the register returns is the seed, and the
    /// second is its successor.
    ///
    /// This project's seed: the corpus fixes the register's address
    /// and width, not its first value.
    #[test]
    fn the_first_value_is_the_seed() {
        let mut dsp = Dsp::new();
        assert_eq!(dsp.read(offsets::NOISE), Noise::SEED);
        assert_eq!(dsp.read(offsets::NOISE), 0xB5BF);
    }

    /// The noise register is mirrored: "locations 000h - 07Fh are
    /// equivalent to locations 080h - 0FFh" (page 17). So 06Ah is the
    /// same register as 0EAh.
    #[test]
    fn the_noise_register_is_mirrored() {
        let mut dsp = Dsp::new();
        assert_eq!(dsp.read(0x06A), Noise::SEED);
        assert_eq!(dsp.read(offsets::NOISE), 0xB5BF);
    }

    /// The DSPP's noise register is not the CLIO's `NOISE` register.
    ///
    /// The two are separate registers in this project, with separate
    /// state, and nothing here advances the CLIO's.
    #[test]
    fn the_clio_window_register_is_not_this_one() {
        let mut dsp = Dsp::new();
        // The CLIO's window offset for its `NOISE` register, from
        // "Opera Hardware Addresses" page 32. It is not an address in
        // the DSPP's own data space.
        assert_eq!(dsp.read(0x17F0), DEFAULT_READ);
        // And reading the DSPP's register does not change that.
        dsp.read(offsets::NOISE);
        assert_eq!(dsp.read(0x17F0), DEFAULT_READ);
    }
}

#[cfg(test)]
mod fifo {
    use super::*;

    /// The routine `dsp.fifo_cpu_word` covers: when the CPU writes a
    /// word into a channel's CPU-write slot, the next read of that
    /// channel returns that word.
    #[test]
    fn the_cpus_word_comes_back() {
        let mut dsp = Dsp::new();
        dsp.write_external(offsets::INPUT_FIFO_FIRST, 0xBEEF);
        assert_eq!(dsp.read(offsets::INPUT_FIFO_FIRST), 0xBEEF);
    }

    /// A read does not discard the CPU's word, and does not substitute
    /// something else for it.
    #[test]
    fn a_read_does_not_discard_the_cpus_word() {
        let mut dsp = Dsp::new();
        dsp.write_external(offsets::INPUT_FIFO_FIRST, 0x1234);
        assert_eq!(dsp.read(offsets::INPUT_FIFO_FIRST), 0x1234);
        assert_eq!(dsp.read(offsets::INPUT_FIFO_FIRST), 0x1234);
        assert_eq!(dsp.read(offsets::INPUT_FIFO_FIRST), 0x1234);
        // The word is still the CPU's, still waiting.
        assert_eq!(dsp.channel(0).cpu_word(), Some(0x1234));
    }

    /// The CPU's word wins the arbitration over the FIFO's word, and
    /// the FIFO keeps what it holds.
    #[test]
    fn the_cpus_word_wins_the_arbitration() {
        let mut dsp = Dsp::new();
        dsp.push_dma_word(0, 0xAAAA);
        dsp.write_external(offsets::INPUT_FIFO_FIRST, 0xBBBB);
        assert_eq!(dsp.read(offsets::INPUT_FIFO_FIRST), 0xBBBB);
        // The FIFO's word was not given up: the CPU's word was
        // arbitrated in its place.
        assert_eq!(dsp.channel(0).dma_word(), Some(0xAAAA));
    }

    /// The routine `dsp.fifo_peek` covers: a peek of a channel leaves
    /// the channel's contents in place, and returns the CPU's word if
    /// one is waiting.
    #[test]
    fn a_peek_leaves_the_channel_alone() {
        let mut dsp = Dsp::new();
        dsp.push_dma_word(0, 0xAAAA);
        dsp.push_dma_word(0, 0xBBBB);
        assert_eq!(dsp.peek(offsets::PEEK_FIRST), 0);
        assert_eq!(dsp.read(offsets::INPUT_FIFO_FIRST), 0);
        assert_eq!(dsp.peek(offsets::PEEK_FIRST), 0xAAAA);
        assert_eq!(dsp.peek(offsets::PEEK_FIRST), 0xAAAA);
        assert_eq!(dsp.read(offsets::INPUT_FIFO_FIRST), 0xAAAA);
        assert_eq!(dsp.peek(offsets::PEEK_FIRST), 0xBBBB);
    }

    /// A peek returns the CPU's word when one is waiting, and leaves it
    /// waiting.
    #[test]
    fn a_peek_returns_the_cpus_word() {
        let mut dsp = Dsp::new();
        dsp.write_external(offsets::INPUT_FIFO_FIRST, 0x5678);
        assert_eq!(dsp.peek(offsets::PEEK_FIRST), 0x5678);
        assert_eq!(dsp.peek(offsets::PEEK_FIRST), 0x5678);
        assert_eq!(dsp.channel(0).cpu_word(), Some(0x5678));
    }

    /// Read the held EIRAM word before moving the first queued word into it.
    #[test]
    fn a_read_consumes_the_fifos_word() {
        let mut dsp = Dsp::new();
        dsp.push_dma_word(0, 0x1111);
        assert_eq!(dsp.read(offsets::INPUT_FIFO_FIRST), 0);
        assert_eq!(dsp.channel(0).dma_word(), None);
        assert_eq!(dsp.read(offsets::INPUT_FIFO_FIRST), 0x1111);
    }

    /// "If the corresponding FIFO in EIFIFO array 314 is empty, then the
    /// last-read value is repeated" (page 23). A channel that has never
    /// been read has no last-read value, and reads zero.
    #[test]
    fn an_empty_channel_repeats_its_last_read_value() {
        let mut dsp = Dsp::new();
        assert_eq!(dsp.read(offsets::INPUT_FIFO_FIRST), 0);
        dsp.push_dma_word(3, 0x2222);
        assert_eq!(dsp.read(offsets::INPUT_FIFO_FIRST + 3), 0);
        assert_eq!(dsp.read(offsets::INPUT_FIFO_FIRST + 3), 0x2222);
        assert_eq!(dsp.read(offsets::INPUT_FIFO_FIRST + 3), 0x2222);
    }

    /// The fifteen channels are separate, and the address windows
    /// select them.
    #[test]
    fn the_channels_are_separate() {
        let mut dsp = Dsp::new();
        dsp.write_external(offsets::INPUT_FIFO_FIRST + 14, 0x0F0F);
        dsp.push_dma_word(0, 0x0A0A);

        assert_eq!(dsp.read(offsets::INPUT_FIFO_FIRST), 0);
        assert_eq!(dsp.read(offsets::INPUT_FIFO_FIRST + 14), 0x0F0F);
        // And the peek window selects the same channel.
        assert_eq!(dsp.peek(offsets::PEEK_FIRST + 14), 0x0F0F);
        assert_eq!(dsp.peek(offsets::PEEK_FIRST), 0x0A0A);
    }

    /// A new DMA word supersedes an earlier CPU word after the held read.
    #[test]
    fn dma_transfer_supersedes_earlier_cpu_word() {
        let mut dsp = Dsp::new();
        dsp.write_external(offsets::INPUT_FIFO_FIRST, 0x4567);
        assert_eq!(dsp.read(offsets::INPUT_FIFO_FIRST), 0x4567);
        dsp.push_dma_word(0, 0x1311);
        assert_eq!(dsp.peek(offsets::PEEK_FIRST), 0x4567);
        assert_eq!(dsp.read(offsets::INPUT_FIFO_FIRST), 0x4567);
        assert_eq!(dsp.read(offsets::INPUT_FIFO_FIRST), 0x1311);
    }

    /// WO 94/16383, p.17: "locations 100h - 1FFh are equivalent to 200h - 2FFh".
    #[test]
    fn iram_mirrors_100_to_200() {
        let mut dsp = Dsp::new();
        <Dsp as instructions::DataMemory>::write(&mut dsp, 0x123, 0xBEEF);
        assert_eq!(dsp.read(0x223), 0xBEEF);
        <Dsp as instructions::DataMemory>::write(&mut dsp, 0x223, 0xCAFE);
        assert_eq!(dsp.read(0x123), 0xCAFE);
    }

    /// The peek window is not an alias of the input FIFO window.
    ///
    /// The mirror rule would make "locations 000h - 07Fh are equivalent
    /// to locations 080h - 0FFh" (page 17), but the document gives
    /// 070h-07Eh its own meaning -- a read that does not remove the
    /// input word -- and the specific text wins.
    #[test]
    fn the_peek_window_is_not_an_alias() {
        let mut dsp = Dsp::new();
        dsp.push_dma_word(0, 0x9999);
        // Only the consuming port moves the queued word into the held slot.
        assert_eq!(dsp.read(offsets::PEEK_FIRST), 0);
        assert_eq!(dsp.channel(0).dma_word(), Some(0x9999));
        assert_eq!(dsp.read(offsets::INPUT_FIFO_FIRST), 0);
        assert_eq!(dsp.read(offsets::PEEK_FIRST), 0x9999);
        assert_eq!(dsp.channel(0).dma_word(), None);
    }

    /// The channels this project models are the fifteen the patent
    /// gives: "an array of 15 16-bit wide, 8-word deep FIFOs, one
    /// corresponding to each of the addresses 0F0h - 0FEh" (page 23).
    #[test]
    fn there_are_fifteen_channels() {
        assert_eq!(offsets::CHANNEL_COUNT, 15);
        assert_eq!(offsets::INPUT_FIFO_LAST - offsets::INPUT_FIFO_FIRST + 1, 15);
        assert_eq!(offsets::PEEK_LAST - offsets::PEEK_FIRST + 1, 15);
    }
}
