// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0
//
// The CLIO: the 3DO's system controller.
//
// The register map is transcribed from The 3DO Company's own address map,
// "Opera Hardware Addresses", 20 October 1993, section 2.4 "CLIO". The
// base address is the SDK's.
//
// Authority: "Opera Hardware Addresses", section 2.4; 3DO SDK
// `hardware_addrs.h`.

//! The CLIO's registers, timing, colour tables and background transparency.
//!
//! The CLIO is the 3DO's system controller. It owns the interrupt
//! controller, the timers, the audio word registers, the beam counters and
//! the random source that software uses for seeds, and it decodes the
//! addresses of the DMA engine, the expansion bus and the DSPP.
//!
//! Authority: The 3DO Company, *Opera Hardware Addresses*, 20 October
//! 1993, section 2.4 "CLIO", pages 20-33; and the 3DO SDK header
//! `hardware_addrs.h` for the base address.
//!
//! Three things in that document are worth stating before the code, because
//! they decide how a read and a write are dispatched:
//!
//! - Offsets are **byte** offsets from the base, and the hardware answers
//!   only to word accesses: "All of these addresses are BYTE offsets from
//!   the appropriate hardware base. [...] The hardware at these addresses
//!   will only respond correctly to WORD accesses. The bottom 2 bits are
//!   shown as 'zz'. These bottom 2 address bits are never available to the
//!   address decoders" (page 4). So the register select is A15:A2, and the
//!   two low bits of an address are ignored rather than rejected.
//! - "(R)" in that document means a **real reset**, one of the four the
//!   hardware has: "There are four kinds of reset, real reset (R),
//!   roll-over-doggie (ROD), Diag-restart (DA), and soft-reset (SR)"
//!   (page 5). An entry marked "(R)-> no change" is one a reset does not
//!   disturb.
//! - A register the document marks `W` or `R` alone has no defined read
//!   or write value. A read of one returns [`DEFAULT_READ`]; a write to one
//!   is dropped.

use std::fmt;

pub mod interpolator;
pub mod scanout;
pub mod xbus;

/// The CLIO's base address in the system address space.
///
/// `corpus/sdk/hardware_addrs.h:10`:
///
/// ```c
/// #define CLIO_ADDR    0x03400000
/// ```
///
/// The register test in this file checks this constant against the header
/// it was transcribed from.
pub const CLIO_ADDR: u32 = 0x0340_0000;

/// The size of the CLIO's window.
///
/// "CLIO has A 15 through A2 available to it" and "A 15:A 14=00 for CLIO"
/// (page 20), so the CLIO answers A15:A2 and its window is sixteen
/// kilobytes: `CLIO_ADDR` .. `CLIO_ADDR + 0x4000`.
pub const CLIO_WINDOW_SIZE: u32 = 0x4000;

/// The first address past the CLIO's window.
pub const CLIO_WINDOW_END: u32 = CLIO_ADDR + CLIO_WINDOW_SIZE;

/// What a read of an address with no documented register returns.
///
/// The document does not say what an unmapped read gives, so this is a
/// choice, made to agree with the document's own conventions: it requires
/// the undefined bits of the data bus to be driven ("Whenever the data bus
/// data source is not defined for the full 32 bits, the undefined bits MUST
/// BE DRIVEN TOO", page 4), and every register whose value it does give
/// starts at zero -- "(R)-> set to all 0", "(R)-> go to 0", "Init to: 0" --
/// so an undriven word reads as zero.
///
/// A hardware trace has to confirm it.
pub const DEFAULT_READ: u32 = 0;

/// The CLIO's hardware identification.
///
/// The document lists five: "Bits x'02000000' BLUE, Bits x'02010000' RED,
/// Bits x'02010001' RED Wirewrap, Bits x'02020000' GREEN, Bits x'02022000'
/// PREEN" (page 22). Which one a machine carries is a property of the
/// machine rather than of the document, so it is a parameter of [`Clio`]
/// and not a constant here. Which one an FZ-1 carries is not settled by
/// the corpus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Revision {
    /// x'02000000'.
    Blue,
    /// x'02010000'.
    Red,
    /// x'02010001'.
    RedWirewrap,
    /// x'02020000'.
    Green,
    /// x'02022000'.
    Preen,
}

impl Revision {
    /// The value `CLIOREV` reads for this revision.
    pub fn id(self) -> u32 {
        match self {
            Revision::Blue => 0x0200_0000,
            Revision::Red => 0x0201_0000,
            Revision::RedWirewrap => 0x0201_0001,
            Revision::Green => 0x0202_0000,
            Revision::Preen => 0x0202_2000,
        }
    }

    /// Whether a write clears the bad-bits privilege/NFW fields.
    ///
    /// "RED: The following bits are cleared by the act of clearing the
    /// BadBits interrupt bit. GREEN: The following bits are cleared by any
    /// write to the badbits word (x58)" (page 25).
    ///
    /// The document lists the revisions oldest first -- BLUE, RED, RED
    /// wirewrap, GREEN, PREEN -- so PREEN is treated as belonging to the
    /// GREEN family. The document does not say so; a hardware trace has to
    /// confirm it.
    pub fn clears_bad_bits_on_write(self) -> bool {
        matches!(self, Revision::Green | Revision::Preen)
    }

    /// Whether this revision has a second disk-inserted information word.
    ///
    /// The document gives `DIPIR1` at x'0410' and `DIPIR2` at x'0414' to
    /// GREEN hardware, and a single, differently laid out `DIPIR` at
    /// x'0410' to RED hardware (page 31).
    pub fn has_dipir2(self) -> bool {
        matches!(self, Revision::Green | Revision::Preen)
    }
}

/// The CLIO's documented register offsets, in bytes from [`CLIO_ADDR`].
///
/// Every offset here is transcribed from *Opera Hardware Addresses*,
/// section 2.4, where each register appears as `x'NNNN'` beside the bit
/// pattern of its address (`A15:A0`, the low two bits shown as `zz`). The
/// bit pattern and the offset always agree: the pattern is the offset with
/// its low two bits cleared.
pub mod offsets {
    // Basic control words (page 22).
    pub const CLIOREV: u32 = 0x0000;
    pub const CSYSBITS: u32 = 0x0004;
    pub const VINT0: u32 = 0x0008;
    pub const VINT1: u32 = 0x000C;
    pub const AUDIN: u32 = 0x0020;
    pub const AUDOUT: u32 = 0x0024;
    pub const CSTATBITS: u32 = 0x0028;
    pub const WDOG: u32 = 0x002C;

    // Beam counters and the random source (page 23).
    pub const HCNT: u32 = 0x0030;
    pub const VCNT: u32 = 0x0034;
    pub const SEED: u32 = 0x0038;
    pub const RAND: u32 = 0x003C;

    // Interrupt words (page 24).
    pub const SET_INT0_BITS: u32 = 0x0040;
    pub const CLR_INT0_BITS: u32 = 0x0044;
    pub const SET_INT0_ENABLE: u32 = 0x0048;
    pub const CLR_INT0_ENABLE: u32 = 0x004C;
    pub const SET_MODE: u32 = 0x0050;
    pub const CLR_MODE: u32 = 0x0054;
    pub const BAD_BITS: u32 = 0x0058;
    pub const SPARE: u32 = 0x005C;
    pub const SET_INT1_BITS: u32 = 0x0060;
    pub const CLR_INT1_BITS: u32 = 0x0064;
    pub const SET_INT1_ENABLE: u32 = 0x0068;
    pub const CLR_INT1_ENABLE: u32 = 0x006C;

    // HSYNC delay and the controller bus (page 26).
    pub const HDELAY: u32 = 0x0080;
    pub const ADBIO: u32 = 0x0084;
    pub const ADBCTL: u32 = 0x0088;

    // Timers (page 27). Timer n is at `TIMER0 + 8 * n` and its backup
    // register at `TIMER0 + 8 * n + 4`.
    pub const TIMER0: u32 = 0x0100;
    /// The span of the timer block: sixteen timers, each with a register
    /// and a backup register.
    pub const TIMER_SPAN: u32 = 0x0080;

    // Timer control and the slack register (page 28).
    pub const SET_TIMER0: u32 = 0x0200;
    pub const CLR_TIMER0: u32 = 0x0204;
    pub const SET_TIMER1: u32 = 0x0208;
    pub const CLR_TIMER1: u32 = 0x020C;
    pub const SLACK: u32 = 0x0220;

    // DMA request control and the FIFO status words (page 29).
    pub const FIFO_INIT: u32 = 0x0300;
    pub const DMA_REQUEST_ENABLE: u32 = 0x0304;
    pub const DMA_REQUEST_DISABLE: u32 = 0x0308;
    pub const FIFO_STATUS0: u32 = 0x0380;
    /// The span of the FIFO status words: thirteen DMA-to-DSPP words, two
    /// audio-in words and one unnamed word, then four DSPP-to-DMA words.
    pub const FIFO_STATUS_SPAN: u32 = 0x0050;

    // Expansion bus control (page 30).
    pub const SET_EXPANSION_CONTROL: u32 = 0x0400;
    pub const CLR_EXPANSION_CONTROL: u32 = 0x0404;
    pub const EXPANSION_TYPE: u32 = 0x0408;
    pub const XFR_COUNT: u32 = 0x040C;
    pub const DIPIR: u32 = 0x0410;
    /// `DIPIR2`, which the document gives only to GREEN hardware (page 31).
    pub const DIPIR2: u32 = 0x0414;

    // The DSPP's own registers, reached through the CLIO's window
    // (page 32).
    pub const SEMAPHORE: u32 = 0x17D0;
    pub const SEMAPHORE_ACK: u32 = 0x17D4;
    pub const DSPP_DMA: u32 = 0x17E0;
    pub const DSPP_RESET0: u32 = 0x17E4;
    pub const DSPP_RESET1: u32 = 0x17E8;
    pub const DSPP_NOISE: u32 = 0x17F0;
    pub const DSPP_PC: u32 = 0x17F4;
    pub const DSPP_NR: u32 = 0x17F8;
    pub const DSPP_GW: u32 = 0x17FC;
}

/// The bits of `CSYSBITS` the document gives a name to: "bits 8->0 spare",
/// "bits 9->11 BIST", "bits 15->12 spare", "bits 31->16 SoftRev" (page 22).
const CSYSBITS_MASK: u32 = 0xFFFF_0000 | 0x0000_0E00;

/// The bits of `AUDOUT` the document gives a name to: bit 31 ENABLE, bit 30
/// LEFTHIGH, bit 29 POSHIGH, bits 19->16 BITCLKR, bits 15->8 WRDSTRT, bits
/// 7->0 WRDREL (page 22).
const AUDOUT_MASK: u32 = 0xE000_0000 | 0x000F_0000 | 0x0000_FFFF;

/// The bits of `CSTATBITS` software writes: PONBIT, RODBIT, SOFTRES,
/// CLRDIP and DIPIRES (page 23). Bits 2 and 3 are the state of the
/// watchdog pin and of the watchdog counter, which the hardware drives.
const CSTATBITS_WRITE_MASK: u32 = 0x0000_0073;

/// The CLIO's register file.
///
/// The register map is the CLIO's own: a read and a write at a documented
/// offset reach the register the document names there, and a read at an
/// offset with no documented register returns [`DEFAULT_READ`].
///
/// Timer pulses and beam timing are supplied by the caller: the corpus
/// does not specify their relationship to the CPU clock.
#[derive(Debug)]
pub struct Clio {
    /// The hardware identification `CLIOREV` reads.
    revision: Revision,

    /// `CSYSBITS`: software revision and built-in self test bits.
    system_bits: u32,
    /// `Vint0`: the scan line of the next vertical blank interrupt.
    vblank0_line: u32,
    /// `Vint1`: the scan line of the next vertical blank interrupt.
    vblank1_line: u32,
    /// `AUDIN`: audio input format select.
    audio_in: u32,
    /// `AUDOUT`: audio output control word.
    audio_out: u32,
    // FZ-1 serializer and fixed-rate host PCM phases, in CPU/XACLK ratio units.
    dac_period: u32,
    dac_phase: u32,
    pcm_phase: u32,
    pub(crate) dac_latch: [i16; 2],
    /// `CSTATBITS`: the CLIO's system bits.
    status_bits: u32,
    /// `HCNT`: the horizontal beam count.
    h_count: u32,
    /// The line's vertical-interrupt compare has not yet been made.
    vint_due: bool,
    /// `VCNT`: the vertical beam count and the field flag.
    v_count: u32,

    /// `SEED`: the seed the random source is loaded from.
    seed: u32,
    /// `RAND`: the running random value.
    random: u32,

    /// Three eight-bit CLUTs in the physical layout of section 3.15.1:
    /// previous pens 0..31, current pens 32..63, backgrounds 64 and 65.
    cluts: [[u8; 66]; 3],

    /// The two interrupt words: `SetInt0Bits`/`ClrInt0Bits` and their
    /// word-one counterparts.
    interrupt_bits: [u32; 2],
    /// The two interrupt enable words.
    interrupt_enable: [u32; 2],
    /// External level-sensitive inputs (EXINT and SlowBus).
    interrupt_levels: [u32; 2],
    /// The interrupt mode word.
    interrupt_mode: u32,
    /// The bad-bits word.
    bad_bits: u32,
    /// The spare word at x'005C'.
    spare: u32,

    /// `HDELAY`: the HSYNC delay into the CLIO.
    hdelay: u32,
    /// `ADBIO`: the controller bus pads and their direction.
    adbio: u32,
    /// `ADBCTL`: the controller bus control bits.
    adbctl: u32,

    /// The sixteen timer counters.
    timers: [u32; 16],
    /// The sixteen timer backup registers.
    timer_backups: [u32; 16],
    /// The two timer control words.
    timer_control: [u32; 2],
    /// `Slack`: the timer slack reload register.
    slack: u32,

    /// `DMAREQEN`: the DMA request enable bits.
    dma_request_enable: u32,
    /// The FIFO status words.
    fifo_status: [u32; 20],

    /// The expansion bus control word.
    expansion_control: u32,
    /// The expansion bus type registers.
    expansion_type: u32,
    /// `XFRCNT`: the transfer count.
    transfer_count: u32,
    /// `DIPIR`: the disk-inserted information word.
    dipir: u32,
    /// `DIPIR2`: the second disk-inserted information word, which the
    /// document gives only to GREEN hardware.
    dipir2: u32,

    /// Expansion-bus device selection and transaction bridge.
    xbus: xbus::Xbus,

    /// `SEMAPHORE`: the DSPP's semaphore word.
    semaphore: u32,
    /// `DSPPDMA`: the DSPP's OMA write address.
    dspp_dma: u32,
    /// `DSPPPC`: the DSPP's program counter.
    dspp_pc: u32,
    /// `DSPPNR`: the DSPP's number of registers.
    dspp_nr: u32,
    /// `DSPPGW`: the DSPP's general purpose write register.
    dspp_gw: u32,

    /// Host instrumentation; never read by emulated behaviour.
    pub counters: crate::counters::Clio,
}

impl Clio {
    /// A CLIO of the given hardware revision, in its power-on state.
    ///
    // Hardware Addresses p.22: WS divides XACLK by both (2*(b+1)) and
    // (2*(r+1)). WRDSTRT sets the serial data offset, not the WS period.
    const CPU_RATIO: u32 = 12_500_000 / 800;
    const CRYSTAL_RATIO: u32 = crate::audio::clock::FZ1_XACLK_HZ / 800;

    fn set_audio_out(&mut self, value: u32) {
        let value = value & AUDOUT_MASK;
        if value & (1 << 31) == 0 {
            self.reset_audio_phase();
        } else if (self.audio_out ^ value) & 0x000f_00ff != 0 {
            // Phase across a live divider change is unspecified. Start a
            // new word period, keeping the independent host PCM timeline.
            self.dac_phase = 0;
        }
        let bit_div = 2 * (((value >> 16) & 15) + 1);
        let word_div = 2 * ((value & 255) + 1);
        self.dac_period = Self::CPU_RATIO * bit_div * word_div;
        self.audio_out = value;
    }

    pub(crate) fn reset_audio_phase(&mut self) {
        self.dac_phase = 0;
        self.pcm_phase = 0;
        self.dac_latch = [0; 2];
    }

    /// Advance an enabled serializer by one CPU cycle. The second edge
    /// samples its held stereo output on the host's 44.1 kHz grid.
    pub(crate) fn audio_edges(&mut self) -> (bool, bool) {
        let advance = |phase: &mut u32, period| {
            *phase += Self::CRYSTAL_RATIO;
            let edge = *phase >= period;
            if edge {
                *phase -= period;
            }
            edge
        };
        let dac = advance(&mut self.dac_phase, self.dac_period);
        let pcm = advance(&mut self.pcm_phase, Self::CPU_RATIO * 384);
        (dac, pcm)
    }

    /// How many CPU cycles until either serializer edge is next due, at
    /// least one: `audio_edges` called that many times returns an edge on
    /// the last and none before it.
    ///
    /// Authority: host scheduling for overclock modes only (CLEAN-ROOM.md
    /// section 6); not the documented machine.
    pub(crate) fn cycles_to_audio_edge(&self) -> u32 {
        let until = |phase: u32, period: u32, ratio: u32| {
            period.saturating_sub(phase).div_ceil(ratio).max(1)
        };
        until(self.dac_phase, self.dac_period, Self::CRYSTAL_RATIO).min(until(
            self.pcm_phase,
            Self::CPU_RATIO * 384,
            Self::CRYSTAL_RATIO,
        ))
    }

    /// Advance both serializer phases by `cycles` cycles that hold no edge
    /// (fewer than `cycles_to_audio_edge`).
    ///
    /// Authority: host scheduling for overclock modes only (CLEAN-ROOM.md
    /// section 6); not the documented machine.
    pub(crate) fn skip_audio_cycles(&mut self, cycles: u32) {
        self.dac_phase += Self::CRYSTAL_RATIO * cycles;
        self.pcm_phase += Self::CRYSTAL_RATIO * cycles;
    }

    /// The revision is the one `CLIOREV` reads; which revision a given
    /// machine carries is not settled by the corpus, so the caller chooses.
    pub fn new(revision: Revision) -> Self {
        let mut clio = Clio {
            revision,
            system_bits: 0,
            vblank0_line: 0,
            vblank1_line: 0,
            audio_in: 0,
            audio_out: 0,
            dac_period: 0,
            dac_phase: 0,
            pcm_phase: 0,
            dac_latch: [0; 2],
            status_bits: 0,
            h_count: 0,
            vint_due: false,
            v_count: 4,
            seed: 0,
            random: 0,
            // Section 3.15 does not specify power-on contents. Start at
            // zero; reset preserves them pending hardware evidence.
            cluts: [[0; 66]; 3],
            interrupt_bits: [0; 2],
            interrupt_enable: [0; 2],
            interrupt_levels: [0; 2],
            interrupt_mode: 0,
            bad_bits: 0,
            spare: 0,
            hdelay: 0,
            adbio: 0,
            adbctl: 0,
            timers: [0; 16],
            timer_backups: [0; 16],
            timer_control: [0; 2],
            slack: 0,
            dma_request_enable: 0,
            fifo_status: [0; 20],
            expansion_control: 0,
            expansion_type: 0,
            transfer_count: 0,
            dipir: 0,
            dipir2: 0,
            xbus: xbus::Xbus::new(),
            semaphore: 0,
            dspp_dma: 0,
            dspp_pc: 0,
            dspp_nr: 0,
            dspp_gw: 0,
            counters: crate::counters::Clio::default(),
        };
        clio.latch_dipir();
        clio
    }

    /// The hardware revision this CLIO reports.
    pub fn revision(&self) -> Revision {
        self.revision
    }

    /// Whether `addr` is in the CLIO's window.
    pub fn contains(addr: u32) -> bool {
        addr.wrapping_sub(CLIO_ADDR) < CLIO_WINDOW_SIZE
    }

    /// The offset of the register at `addr`, or `None` if the address is
    /// not the CLIO's.
    ///
    /// The two low bits of an address are not available to the decoders,
    /// so they are masked off rather than rejected.
    fn offset_of(addr: u32) -> Option<u32> {
        let offset = addr.wrapping_sub(CLIO_ADDR);
        if offset >= CLIO_WINDOW_SIZE {
            return None;
        }
        Some(offset & !3)
    }

    /// Read the register at `addr`.
    ///
    /// An address outside the CLIO's window reads as [`DEFAULT_READ`], and
    /// so does a register the document marks write-only. `BadBits` is read
    /// and cleared, as the document says it is.
    pub fn read(&mut self, addr: u32) -> u32 {
        let Some(offset) = Clio::offset_of(addr) else {
            return DEFAULT_READ;
        };
        if (xbus::SEL..=0x053f).contains(&offset) {
            return u32::from(self.xbus.selected_device());
        }
        if let Some((value, exint)) = self.xbus.transact(offset, None) {
            self.set_interrupt_level(0, exint);
            return value;
        }
        match offset {
            // Basic control words (page 22).
            offsets::CLIOREV => self.revision.id(),
            offsets::CSYSBITS | offsets::VINT0 | offsets::VINT1 | offsets::WDOG => DEFAULT_READ,
            offsets::AUDIN => self.audio_in,
            offsets::AUDOUT => self.audio_out,
            offsets::CSTATBITS => self.status_bits,

            // Beam counters and the random source (page 23).
            offsets::HCNT => self.h_count,
            offsets::VCNT => self.v_count,
            offsets::SEED => self.seed,
            offsets::RAND => self.next_random(),

            // Interrupt words (page 24).
            offsets::SET_INT0_BITS | offsets::CLR_INT0_BITS => self.interrupt_pending(0),
            offsets::SET_INT0_ENABLE | offsets::CLR_INT0_ENABLE => self.interrupt_enable(0),
            offsets::SET_MODE | offsets::CLR_MODE => self.interrupt_mode,
            offsets::BAD_BITS => {
                // "BadBits  A/Clear  Read the BadBits, clear" (page 24).
                let bits = self.bad_bits;
                self.bad_bits = 0;
                bits
            }
            offsets::SPARE => self.spare,
            offsets::SET_INT1_BITS | offsets::CLR_INT1_BITS => self.interrupt_pending(1),
            offsets::SET_INT1_ENABLE | offsets::CLR_INT1_ENABLE => self.interrupt_enable[1],

            // HSYNC delay and the controller bus (page 26).
            offsets::HDELAY => self.hdelay,
            offsets::ADBIO => self.adbio,
            offsets::ADBCTL => self.adbctl,

            // Timer control and the slack register (page 28).
            offsets::SET_TIMER0 | offsets::CLR_TIMER0 => self.timer_control[0],
            offsets::SET_TIMER1 | offsets::CLR_TIMER1 => self.timer_control[1],
            offsets::SLACK => self.slack,

            // DMA request control (page 29).
            offsets::DMA_REQUEST_ENABLE => self.dma_request_enable,

            // Expansion bus control (page 30).
            offsets::SET_EXPANSION_CONTROL | offsets::CLR_EXPANSION_CONTROL => {
                self.expansion_control
                    | (u32::from(self.expansion_control & xbus::DMAON != 0) * xbus::DMAACT)
            }
            offsets::EXPANSION_TYPE => self.expansion_type,
            offsets::XFR_COUNT => self.transfer_count,
            offsets::DIPIR => self.dipir,
            offsets::DIPIR2 => {
                // The document gives `DIPIR2` at x'0414' to GREEN hardware
                // only (page 31), so on the other revisions the address
                // holds no register.
                if self.revision.has_dipir2() {
                    self.dipir2
                } else {
                    DEFAULT_READ
                }
            }

            // The DSPP's registers, through the CLIO's window (page 32).
            offsets::SEMAPHORE => self.semaphore,
            offsets::DSPP_DMA => self.dspp_dma,
            offsets::DSPP_PC => self.dspp_pc,
            offsets::DSPP_NR => self.dspp_nr,
            offsets::DSPP_GW => self.dspp_gw,

            // The timers (page 27).
            o if (offsets::TIMER0..offsets::TIMER0 + offsets::TIMER_SPAN).contains(&o) => {
                let index = ((o - offsets::TIMER0) / 4) as usize;
                if index % 2 == 0 {
                    self.timers[index / 2]
                } else {
                    self.timer_backups[index / 2]
                }
            }

            // The FIFO status words (page 29).
            o if (offsets::FIFO_STATUS0..offsets::FIFO_STATUS0 + offsets::FIFO_STATUS_SPAN)
                .contains(&o) =>
            {
                self.fifo_status[((o - offsets::FIFO_STATUS0) / 4) as usize]
            }

            _ => DEFAULT_READ,
        }
    }

    /// Write `value` to the register at `addr`.
    ///
    /// An address outside the CLIO's window is not the CLIO's, and a
    /// register the document marks read-only takes no write.
    pub fn write(&mut self, addr: u32, value: u32) {
        let Some(offset) = Clio::offset_of(addr) else {
            return;
        };
        if (xbus::SEL..=0x053f).contains(&offset) {
            let exint = self.xbus.select(value as u8, &mut self.expansion_control);
            self.set_interrupt_level(0, exint);
            return;
        }
        if let Some((_, exint)) = self.xbus.transact(offset, Some(value as u8)) {
            self.latch_dipir();
            self.set_interrupt_level(0, exint);
            return;
        }
        match offset {
            // Basic control words (page 22).
            offsets::CLIOREV => {
                // "While the hardware identification address is declared
                // read-only, writes to this address are allowed by the
                // hardware and software, and have absolutely no effect on
                // the hardware that contains that address" (page 6).
            }
            offsets::CSYSBITS => self.system_bits = value & CSYSBITS_MASK,
            offsets::VINT0 => self.vblank0_line = value & 0x07FF,
            offsets::VINT1 => self.vblank1_line = value & 0x07FF,
            offsets::AUDIN => self.audio_in = value & 0x0003,
            offsets::AUDOUT => self.set_audio_out(value),
            offsets::CSTATBITS => {
                // Bits 2 and 3 are the state of the watchdog pin and of the
                // watchdog counter, which the hardware drives, so a write
                // leaves them alone.
                self.status_bits =
                    (self.status_bits & !CSTATBITS_WRITE_MASK) | (value & CSTATBITS_WRITE_MASK);
            }
            offsets::WDOG => {
                // "A write with data value 'B' in the lower nybble will
                // re-start the watchdog timer, a read will do nothing"
                // (page 23). The watchdog timer itself is not modelled.
            }

            // Beam counters and the random source (page 23).
            offsets::HCNT => self.h_count = value & 0x07FF,
            offsets::VCNT => self.v_count = value & 0x0FFF,
            offsets::SEED => {
                // The loading edge is unspecified. Project choice: a
                // SEED write immediately loads RAND; reset preserves both.
                self.seed = value;
                self.random = value;
            }
            offsets::RAND => {}

            // Interrupt words (page 24). Each pair sets and clears the
            // same word, and a read of either returns it.
            offsets::SET_INT0_BITS => self.interrupt_bits[0] |= value,
            offsets::CLR_INT0_BITS => {
                self.counters.interrupts_cleared +=
                    u64::from((self.interrupt_bits[0] & value).count_ones());
                self.interrupt_bits[0] &= !value;
            }
            offsets::SET_INT0_ENABLE => self.interrupt_enable[0] |= value,
            offsets::CLR_INT0_ENABLE => self.interrupt_enable[0] &= !value,
            offsets::SET_MODE => self.interrupt_mode |= value,
            offsets::CLR_MODE => self.interrupt_mode &= !value,
            offsets::BAD_BITS => {
                // The document gives the clearing rule per revision: under
                // GREEN "the following bits are cleared by any write to the
                // badbits word (x58)", and under RED "the following bits
                // are cleared by the act of clearing the BadBits interrupt
                // bit" (page 25). Only bits 20..27 follow this rule;
                // FIFO errors have separate clear rules.
                if self.revision.clears_bad_bits_on_write() {
                    self.bad_bits &= !0x0FF0_0000;
                }
            }
            offsets::SPARE => self.spare = value,
            // §3.22.1: only the expansion interface can set DIPIR.
            offsets::SET_INT1_BITS => self.interrupt_bits[1] |= value & !(1 << 1),
            offsets::CLR_INT1_BITS => {
                self.counters.interrupts_cleared +=
                    u64::from((self.interrupt_bits[1] & value).count_ones());
                self.interrupt_bits[1] &= !value;
                if value & (1 << 1) != 0 {
                    self.xbus.clear_dipir_interrupt();
                }
                if matches!(self.revision, Revision::Red | Revision::RedWirewrap)
                    && value & (1 << 8) != 0
                {
                    // Page 25: RED acknowledges PRIV/DMANFW this way.
                    self.bad_bits &= !0x0FF0_0000;
                }
            }
            offsets::SET_INT1_ENABLE => self.interrupt_enable[1] |= value,
            offsets::CLR_INT1_ENABLE => self.interrupt_enable[1] &= !value,

            // HSYNC delay and the controller bus (page 26).
            offsets::HDELAY => self.hdelay = value & 0x0000_00FF,
            offsets::ADBIO => self.adbio = value & 0x0000_00FF,
            offsets::ADBCTL => self.adbctl = value & 0x0000_0003,

            // The timers (page 27). "Only the lower 16 bits are
            // functional. The upper 16 bits of the timer registers must be
            // zero on write and will be zero on read."
            o if (offsets::TIMER0..offsets::TIMER0 + offsets::TIMER_SPAN).contains(&o) => {
                let index = ((o - offsets::TIMER0) / 4) as usize;
                if index % 2 == 0 {
                    self.timers[index / 2] = value & 0xFFFF;
                } else {
                    self.timer_backups[index / 2] = value & 0xFFFF;
                }
            }

            // Timer control and the slack register (page 28).
            offsets::SET_TIMER0 => self.timer_control[0] |= value,
            offsets::CLR_TIMER0 => self.timer_control[0] &= !value,
            offsets::SET_TIMER1 => self.timer_control[1] |= value,
            offsets::CLR_TIMER1 => self.timer_control[1] &= !value,
            offsets::SLACK => self.slack = value & 0x03FF,

            // DMA request control (page 29). `DMAREQEN` and `DMAREQDIS`
            // are a set and a clear pair, like the interrupt words.
            offsets::FIFO_INIT => {
                // Only implemented audio FIFOs own these request enables;
                // reserved init bits must not disable expansion DMA.
                self.dma_request_enable &= !(value & 0x000f_1fff);
                for (index, status) in self.fifo_status.iter_mut().enumerate() {
                    if value & (1 << index) != 0 {
                        *status = 0;
                    }
                }
            }
            offsets::DMA_REQUEST_ENABLE => self.dma_request_enable |= value,
            offsets::DMA_REQUEST_DISABLE => self.dma_request_enable &= !value,

            // Expansion bus control (page 30).
            offsets::SET_EXPANSION_CONTROL => {
                self.expansion_control |= value;
                if self.xbus.set_control(value, &mut self.expansion_control) {
                    self.latch_dipir();
                }
                self.set_interrupt_level(0, self.xbus.exint_asserted());
            }
            offsets::CLR_EXPANSION_CONTROL => {
                self.expansion_control &= !value;
                self.set_interrupt_level(0, self.xbus.exint_asserted());
            }
            offsets::EXPANSION_TYPE => self.expansion_type = value,
            offsets::XFR_COUNT => self.transfer_count = value & 0x00FF_FFFF,
            offsets::DIPIR | offsets::DIPIR2 => {}

            // The DSPP's registers, through the CLIO's window (page 32).
            offsets::SEMAPHORE => self.semaphore = value,
            offsets::SEMAPHORE_ACK => {}
            offsets::DSPP_DMA => self.dspp_dma = value,
            offsets::DSPP_RESET0 | offsets::DSPP_RESET1 => {}
            offsets::DSPP_NOISE => {}
            offsets::DSPP_PC => {}
            offsets::DSPP_NR => {}
            offsets::DSPP_GW => self.dspp_gw = value,

            _ => {}
        }
        self.latch_second_priority();
    }

    /// The system bits (`CSYSBITS`).
    ///
    /// The document marks this register write-only, so a read of its
    /// address gives [`DEFAULT_READ`]; this is its value.
    pub fn system_bits(&self) -> u32 {
        self.system_bits
    }

    /// The scan line of the next vertical blank interrupt (`Vint0`).
    pub fn vblank0_line(&self) -> u32 {
        self.vblank0_line
    }

    /// The scan line of the next vertical blank interrupt (`Vint1`).
    pub fn vblank1_line(&self) -> u32 {
        self.vblank1_line
    }

    /// The horizontal beam count (`HCNT`).
    pub fn h_count(&self) -> u32 {
        self.h_count
    }

    /// The vertical beam count and the field flag (`VCNT`).
    pub fn v_count(&self) -> u32 {
        self.v_count
    }

    /// The HSYNC delay into the CLIO (`HDELAY`).
    pub fn hdelay(&self) -> u32 {
        self.hdelay
    }

    /// The timer slack reload (`Slack`), without a bus-cycle side effect.
    pub(crate) fn slack(&self) -> u32 {
        self.slack
    }

    /// A timer control word (`Timer0`/`Timer1`), without a bus-cycle side effect.
    pub(crate) fn timer_control(&self, index: usize) -> u32 {
        self.timer_control[index]
    }

    /// The DSPP gate-word register (`DSPP_GW`), without a bus-cycle side effect.
    pub(crate) fn dspp_gw(&self) -> u32 {
        self.dspp_gw
    }

    /// Expansion DMA is active only for device-to-RAM transfers with its
    /// requester enabled in `DMAREQEN` (bit 20).
    pub(crate) fn expansion_dma_ready(&self) -> bool {
        self.xbus.dma_from_device(self.expansion_control)
            && self.dma_request_enable & (1 << 20) != 0
    }

    pub(crate) fn dma_request_enable(&self) -> u32 {
        self.dma_request_enable
    }

    pub(crate) fn expansion_dma_available(&self) -> usize {
        self.xbus.available_dma_data()
    }

    pub(crate) fn take_expansion_dma_byte(&mut self) -> Option<u8> {
        let byte = self.xbus.take_dma_data();
        self.set_interrupt_level(0, self.xbus.exint_asserted());
        byte
    }

    pub(crate) fn expansion_transfer_count(&self) -> u32 {
        self.transfer_count
    }

    pub(crate) fn set_expansion_transfer_count(&mut self, value: u32) {
        self.transfer_count = value & 0x00ff_ffff;
    }

    pub(crate) fn complete_expansion_dma(&mut self) {
        //! Authority: Opera Hardware Addresses, section 2.4, pp.24,30-31.
        self.expansion_control &= !xbus::DMAON;
        self.raise_interrupt(0, 1 << 29);
    }

    pub fn xbus(&self) -> &xbus::Xbus {
        &self.xbus
    }

    pub fn xbus_mut(&mut self) -> &mut xbus::Xbus {
        &mut self.xbus
    }

    fn latch_dipir(&mut self) {
        //! Authority: Opera Hardware Specification, §3.22.1, pp.103–104;
        //! Opera Hardware Addresses, section 2.4, p.31.
        [self.dipir, self.dipir2] = self.xbus.dipir_words();
        if self.xbus.dipir_interrupt_pending() {
            self.raise_interrupt(1, 1 << 1);
        }
    }

    /// Set the bad-bits word.
    ///
    /// The hardware raises the bad bits -- an underflow or an overflow in
    /// a FIFO -- and the bus only reads and clears them, so this is the
    /// seam the DMA engine writes through.
    pub fn set_bad_bits(&mut self, bits: u32) {
        self.bad_bits = bits;
        self.latch_second_priority();
    }

    /// The seed the random source is loaded from (`SEED`).
    pub fn seed(&self) -> u32 {
        self.seed
    }

    /// The running random value (`RAND`).
    ///
    /// Inspect without advancing; a bus read of RAND uses `next_random`.
    pub fn random(&self) -> u32 {
        self.random
    }

    /// Set the running random value.
    ///
    /// This is the seam the `clio.noise` routine writes through as it
    /// produces values.
    pub fn set_random(&mut self, value: u32) {
        self.random = value;
    }

    /// The interrupt enable word for one of the two interrupt words.
    ///
    /// Word 0 is at x'0048'/x'004C' and word 1 at x'0068'/x'006C'.
    pub fn interrupt_enable(&self, word: usize) -> u32 {
        // Page 24: bit 31 reads as one on RED. Project choice: it also
        // enables the second-priority path; later revisions follow RED.
        self.interrupt_enable[word]
            | if word == 0 && self.revision != Revision::Blue {
                1 << 31
            } else {
                0
            }
    }

    /// The interrupt mask for one of the two interrupt words: the sources
    /// that are blocked.
    ///
    /// The document clears the stored enable words at a reset ("The bits in the
    /// interrupt words (0 and 1), the enable words (0 and 1), the mode bits,
    /// and the bad bits, are cleared by (R)", page 24), so after a reset
    /// ordinary sources are blocked. RED's bit 31 still reads one.
    pub fn interrupt_mask(&self, word: usize) -> u32 {
        !self.interrupt_enable(word)
    }

    pub(crate) fn apply_reset_status(&mut self, bits: u32, clear_dipir: bool) {
        //! Authority: Opera Hardware Specification (1993-08-18), section 6.1;
        //! Opera Hardware Addresses, section 2.4, CSTATBITS and DIPIR.
        // Hardware release replaces cause bits and consumes command strobes.
        self.status_bits = (self.status_bits & !0x73) | (bits & 0x43);
        if clear_dipir {
            // The exact expansion state-machine reset is not specified here.
            // Clear system protection only; the information words keep the
            // diverting address so the post-reset dipir reader learns the
            // boot unit (Portfolio's dipir() reads xb_DIPIR/xb_DIPIR2).
            self.xbus.clear_dipir();
            self.latch_dipir();
        }
    }

    /// Reset the CLIO.
    ///
    /// This is the document's real reset, "(R)": "At release from real
    /// reset, all of the bits in the hardware will be at either a specified
    /// state or a non-harmful and soon to be initialized state" (page 5).
    ///
    /// What a reset does is given register by register in the document, and
    /// this follows it:
    ///
    /// - The interrupt words, the enable words, the mode bits and the bad
    ///   bits are cleared (page 24), and so are the timer control bits
    ///   ("These timer control bits are all set to zero by the (R)",
    ///   page 27).
    /// - `AUDIN` goes to zero and `AUDOUT` is set to zero and stops
    ///   counting (page 22).
    /// - SEED, RAND, timer values/backups and Slack are unchanged
    ///   (pages 23, 27-28).
    ///
    /// The document also marks `CSYSBITS`, `Vint0`, `Vint1`, `HCNT`,
    /// `VCNT` and `HDELAY` "(R)-> no change" -- and those
    /// are left alone, because the document says a reset does not disturb
    /// them. A hardware trace has to confirm that the same is true of the
    /// registers the document does not mention, which are cleared here.
    /// CLUT contents instead remain unchanged as the explicit policy in
    /// `clut`; section 3.15 supplies no real-reset rule for those tables.
    pub fn reset(&mut self) {
        // The interrupt words, the enable words, the mode bits and the bad
        // bits (page 24).
        self.interrupt_bits = [0; 2];
        self.interrupt_enable = [0; 2];
        self.interrupt_mode = 0;
        self.bad_bits = 0;
        self.spare = 0;

        // Only timer control bits clear; timer values/backups and Slack
        // are marked "(R)-> no change" (pages 27-28).
        self.timer_control = [0; 2];

        // "AUDIN (R)-> go to 0", "AUDOUT (R)-> set to 0, and disable from
        // counting" (page 22).
        self.audio_in = 0;
        self.set_audio_out(0);

        // Page 26 explicitly resets ADBIO direction bits (not the pad
        // inputs) and ADBCTL. Keep the existing pad-value model unchanged.
        self.adbio &= 0x0f;
        self.adbctl = 0;

        // This standalone chip reset clears the local status latch. Machine
        // reset supplies the event-specific cause bits from Opera Hardware
        // Specification section 6.1 through apply_reset_status.
        self.status_bits = 0;

        // The DMA and expansion bus registers, and the DSPP's window.
        self.dma_request_enable = 0;
        self.fifo_status = [0; 20];
        self.expansion_control = 0;
        self.expansion_type = 0;
        self.transfer_count = 0;
        self.dipir = 0;
        self.dipir2 = 0;
        self.xbus.reset();
        self.latch_dipir();
        self.semaphore = 0;
        self.dspp_dma = 0;
        self.dspp_pc = 0;
        self.dspp_nr = 0;
        self.dspp_gw = 0;
    }
}

mod noise {
    //! Authority: Opera Hardware Addresses (1993-10-20), section 2.4, page 23.
    //!
    //! The corpus names SEED and RAND but gives no sequence or clock.
    //! Project choice: return RAND, then advance a 32-bit LCG once per
    //! RAND read, using multiplier 0x00100005 and increment 0x1B873593.
    //! The multiplier is 1 mod 4 and the increment odd: all 2^32 states,
    //! including zero, participate. SEED reads do not advance it. This
    //! state has no connection to the DSPP's separate noise register.

    use super::Clio;

    impl Clio {
        /// Sample RAND and advance the project's chosen sequence.
        pub fn next_random(&mut self) -> u32 {
            let value = self.random;
            self.random = value.wrapping_mul(0x0010_0005).wrapping_add(0x1B87_3593);
            value
        }
    }

    #[cfg(test)]
    mod tests {
        use super::super::*;

        #[test]
        fn seed_and_running_number_are_separate_registers() {
            let mut clio = Clio::new(Revision::Red);
            clio.write(CLIO_ADDR + offsets::SEED, 0xDEAD_BEEF);
            assert_eq!(clio.read(CLIO_ADDR + offsets::SEED), 0xDEAD_BEEF);
            assert_eq!(clio.read(CLIO_ADDR + offsets::RAND), 0xDEAD_BEEF);
            let running = clio.random();
            assert_ne!(running, 0xDEAD_BEEF);
            assert_eq!(clio.read(CLIO_ADDR + offsets::SEED), 0xDEAD_BEEF);

            // Page 23 explicitly protects both registers across (R).
            clio.reset();
            assert_eq!(clio.random(), running);
            assert_eq!(clio.seed(), 0xDEAD_BEEF);
            clio.write(CLIO_ADDR + offsets::RAND, 0);
            assert_eq!(clio.read(CLIO_ADDR + offsets::RAND), running);

            // Project policy, not a claim about the hardware's sequence.
            let mut reference = Clio::new(Revision::Red);
            reference.seed = clio.seed;
            reference.random = clio.random;
            for _ in 0..16 {
                clio.read(CLIO_ADDR + offsets::DSPP_NOISE);
                clio.write(CLIO_ADDR + offsets::DSPP_NOISE, 0xFFFF_FFFF);
                assert_eq!(
                    clio.read(CLIO_ADDR + offsets::RAND),
                    reference.read(CLIO_ADDR + offsets::RAND)
                );
            }
            clio.write(CLIO_ADDR + offsets::SEED, 0);
            assert_eq!(clio.next_random(), 0);
            assert_ne!(clio.next_random(), 0);
        }
    }
}

mod interrupts {
    //! Authority: Opera Hardware Specification (1993-08-18), §§3.11–3.11.2,
    //! pp.69–71; Opera Hardware Addresses (1993-10-20), section 2.4,
    //! pages 22, 24-25; WO 94/10641, page 32 and figure 6 (controller 610).
    //!
    //! Pending bits survive masking; acknowledging clears only written
    //! bits. EXINT, SlowBus and bad-bit sources are level sensitive.
    //! BLUE holds the second-priority bit until software clears it after
    //! word one; RED does not hold it. The primary summary is the raw OR of
    //! word-one storage, while each secondary channel retains its own enable
    //! gate on the CPU path. Project choices where unspecified: GREEN/PREEN
    //! follow RED, and writes do not trigger a vertical comparison. Line entry
    //! does.
    //! The CPU pin routing and DMA consumption timing are outside this
    //! controller; callers raise an edge or drive a level explicitly.

    use super::{Clio, Revision};

    impl Clio {
        /// Pending flags, including currently asserted level inputs.
        ///
        /// `word` must be 0 or 1.
        pub fn interrupt_pending(&self, word: usize) -> u32 {
            let mut bits = self.interrupt_bits[word] | self.interrupt_levels[word];
            if word == 1 {
                if self.bad_bits != 0 {
                    bits |= self.bad_bit_summaries();
                }
            } else if self.revision != Revision::Blue {
                bits &= !(1 << 31);
                // §3.11.1's channel diagram gates every secondary channel
                // with its own INT1 enable before the ungated primary
                // summary: a pending-but-disabled source shows no cascade.
                if self.secondary_requested() {
                    bits |= 1 << 31;
                }
            }
            bits
        }

        /// The INT1 bits the bad-bit register summarises.
        ///
        /// Three masks on a register that is almost always zero were three
        /// tests on every pending read; the caller asks once whether any bad
        /// bit is set and comes here only if one is. Nothing else changes.
        /// Authority: Opera Hardware Addresses (1993-10-20), §2.4, pp.23-24.
        #[cold]
        fn bad_bit_summaries(&self) -> u32 {
            if self.revision == Revision::Blue {
                return 1 << 8;
            }
            let mut bits = 0;
            if self.bad_bits & 0x0030_0000 != 0 {
                bits |= 1 << 8;
            }
            if self.bad_bits & 0x0000_7FFF != 0 {
                bits |= 1 << 9;
            }
            if self.bad_bits & 0x000F_0000 != 0 {
                bits |= 1 << 10;
            }
            bits
        }

        /// Whether any enabled INT1 source is pending: the cascade condition.
        fn secondary_requested(&self) -> bool {
            let mut bits = self.interrupt_bits[1] | self.interrupt_levels[1];
            if self.bad_bits != 0 {
                bits |= self.bad_bit_summaries();
            }
            bits & self.interrupt_enable[1] != 0
        }

        /// Whether an enabled interrupt channel requests CPU service.
        ///
        /// Asked once for every CPU instruction, so it is asked directly
        /// rather than through two nested `interrupt_pending` calls whose
        /// cascade bit it then masks off again. On a non-Blue CLIO the
        /// primary term already excludes bit 31, so the cascade `pending(0)`
        /// computes is discarded; the second term is that same cascade.
        /// `interrupt_requested_the_long_way_round` is the test that keeps
        /// the two readings equal.
        pub fn interrupt_requested(&self) -> bool {
            if self.revision == Revision::Blue {
                self.interrupt_pending(0) & self.interrupt_enable(0) != 0
            } else {
                let primary =
                    (self.interrupt_bits[0] | self.interrupt_levels[0]) & self.interrupt_enable[0];
                primary & !(1 << 31) != 0 || self.secondary_requested()
            }
        }

        /// The reading `interrupt_requested` is derived from, kept so the
        /// derivation stays checkable.
        #[cfg(test)]
        pub fn interrupt_requested_the_long_way_round(&self) -> bool {
            let primary = self.interrupt_pending(0) & self.interrupt_enable(0);
            if self.revision == Revision::Blue {
                primary != 0
            } else {
                primary & !(1 << 31) != 0
                    || self.interrupt_pending(1) & self.interrupt_enable[1] != 0
            }
        }

        /// Latch an edge from a peripheral; `word` must be 0 or 1.
        pub fn raise_interrupt(&mut self, word: usize, bits: u32) {
            self.counters.interrupts_raised +=
                u64::from((bits & !self.interrupt_bits[word]).count_ones());
            self.interrupt_bits[word] |= bits;
            self.latch_second_priority();
        }

        /// Drive EXINT (word 0, bit 2) or SlowBus (word 1, bit 2).
        ///
        /// `word` must be 0 or 1. Acknowledge
        /// cannot remove an asserted level. Reset leaves external inputs
        /// alone, a project choice until reset-with-input traces exist.
        pub fn set_interrupt_level(&mut self, word: usize, asserted: bool) {
            self.interrupt_levels[word] = if asserted { 1 << 2 } else { 0 };
            self.latch_second_priority();
        }

        pub(super) fn latch_second_priority(&mut self) {
            if self.revision == Revision::Blue
                && self.interrupt_pending(1) & self.interrupt_enable[1] != 0
            {
                self.interrupt_bits[0] |= 1 << 31;
            }
        }

        /// Authority: Opera Hardware Specification, section 3.11, p.70:
        /// vertical interrupts "occur at the HCOUNT(4->6) position in scan
        /// line aa"; a position already passed in this field does not
        /// interrupt until the next. The compare is made when the count
        /// reaches 4.
        #[cold]
        pub(super) fn compare_vertical_interrupts(&mut self) {
            self.vint_due = false;
            let line = self.v_count & 0x07FF;
            if line == self.vblank0_line {
                self.raise_interrupt(0, 1);
            }
            if line == self.vblank1_line {
                self.raise_interrupt(0, 2);
            }
        }

        /// `AUDOUT` control word (CLIO+0x0024).
        /// Authority: Opera Hardware Addresses (1993-10-20), section 2.4, p.22.
        pub fn audio_out(&self) -> u32 {
            self.audio_out
        }

        /// True when `AUDOUT` bit 31 (`ENABLE`: release reset) is set.
        /// Authority: Opera Hardware Addresses (1993-10-20), section 2.4, p.22.
        pub fn audio_out_enabled(&self) -> bool {
            self.audio_out & (1 << 31) != 0
        }
    }

    #[cfg(test)]
    mod tests {
        use super::super::*;

        #[test]
        fn interrupt_requested_the_long_way_round_agrees_with_the_short_one() {
            //! The short reading exists only because this question is asked
            //! once for every CPU instruction, and it drops a cascade bit
            //! that the long reading computes and then masks off. It must not
            //! be able to answer differently, so both readings are compared
            //! across both revisions, every interesting primary and secondary
            //! bit, their enables, the level inputs and the bad-bit register.
            for revision in [Revision::Red, Revision::Blue] {
                for bits0 in [0u32, 1, 1 << 11, 1 << 30, 1 << 31, u32::MAX] {
                    for enable0 in [0u32, 1, 1 << 11, 1 << 30, 1 << 31, u32::MAX] {
                        for bits1 in [0u32, 1, 1 << 8, 1 << 9, 1 << 10, u32::MAX] {
                            for enable1 in [0u32, 1 << 8, 1 << 9, 1 << 10, u32::MAX] {
                                for bad in [0u32, 1, 0x0010_0000, 0x0000_4000, 0x000F_0000] {
                                    for level in [false, true] {
                                        let mut clio = Clio::new(revision);
                                        clio.interrupt_bits[0] = bits0;
                                        clio.interrupt_bits[1] = bits1;
                                        clio.interrupt_enable[0] = enable0;
                                        clio.interrupt_enable[1] = enable1;
                                        clio.set_bad_bits(bad);
                                        clio.set_interrupt_level(0, level);
                                        clio.set_interrupt_level(1, level);
                                        assert_eq!(
                                            clio.interrupt_requested(),
                                            clio.interrupt_requested_the_long_way_round(),
                                            "{revision:?} bits {bits0:#x}/{bits1:#x} \
                                             enables {enable0:#x}/{enable1:#x} \
                                             bad {bad:#x} level {level}"
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        #[test]
        fn enables_pending_acknowledge_and_vertical_comparisons() {
            let mut clio = Clio::new(Revision::Red);
            clio.write(CLIO_ADDR + offsets::CLR_INT1_BITS, 1 << 1);
            clio.write(CLIO_ADDR + offsets::SET_INT0_BITS, 1 << 30);
            assert!(!clio.interrupt_requested());
            clio.write(CLIO_ADDR + offsets::SET_INT0_ENABLE, 1 << 30);
            assert!(clio.interrupt_requested());
            clio.write(CLIO_ADDR + offsets::CLR_INT0_ENABLE, 1 << 30);
            assert!(!clio.interrupt_requested());
            assert_eq!(clio.read(CLIO_ADDR + offsets::CLR_INT0_BITS), 1 << 30);
            clio.write(CLIO_ADDR + offsets::SET_INT0_BITS, 1 << 11);
            clio.write(CLIO_ADDR + offsets::CLR_INT0_BITS, 1 << 30);
            assert_eq!(clio.read(CLIO_ADDR + offsets::SET_INT0_BITS), 1 << 11);
            assert_eq!(clio.read(CLIO_ADDR + offsets::CLR_INT0_ENABLE), 1 << 31);

            // Hardware Specification pp.69–71: each secondary channel's own
            // enable gate precedes the ungated primary summary, so a
            // pending-but-disabled source shows no cascade.
            clio.write(CLIO_ADDR + offsets::SET_INT1_BITS, 1);
            assert_eq!(clio.interrupt_pending(0) & (1 << 31), 0);
            assert!(!clio.interrupt_requested());
            clio.write(CLIO_ADDR + offsets::SET_INT1_ENABLE, 1);
            assert_ne!(clio.interrupt_pending(0) & (1 << 31), 0);
            assert!(clio.interrupt_requested());
            clio.write(CLIO_ADDR + offsets::CLR_INT0_BITS, 1 << 31);
            assert!(clio.interrupt_requested());
            clio.write(CLIO_ADDR + offsets::CLR_INT1_BITS, 1);
            assert!(!clio.interrupt_requested());

            // BLUE requires the extra acknowledge after word one.
            let mut blue = Clio::new(Revision::Blue);
            blue.write(CLIO_ADDR + offsets::CLR_INT1_BITS, 1 << 1);
            blue.write(CLIO_ADDR + offsets::SET_INT0_ENABLE, 1 << 31);
            blue.write(CLIO_ADDR + offsets::SET_INT1_ENABLE, 1);
            blue.raise_interrupt(1, 1);
            blue.write(CLIO_ADDR + offsets::CLR_INT1_BITS, 1);
            assert!(blue.interrupt_requested());
            blue.write(CLIO_ADDR + offsets::CLR_INT0_BITS, 1 << 31);
            assert!(!blue.interrupt_requested());

            for word in 0..2 {
                clio.set_interrupt_level(word, true);
                let clear = if word == 0 {
                    offsets::CLR_INT0_BITS
                } else {
                    offsets::CLR_INT1_BITS
                };
                clio.write(CLIO_ADDR + clear, 1 << 2);
                assert_ne!(clio.interrupt_pending(word) & (1 << 2), 0);
                clio.set_interrupt_level(word, false);
                assert_eq!(clio.interrupt_pending(word) & (1 << 2), 0);
            }

            // Pages 22/24: each VINT selects its own eleven-bit scan line.
            clio.reset();
            clio.write(CLIO_ADDR + offsets::CLR_INT1_BITS, 1 << 1);
            clio.write(CLIO_ADDR + offsets::HCNT, 0);
            clio.write(CLIO_ADDR + offsets::VCNT, 4);
            clio.write(CLIO_ADDR + offsets::VINT0, 0xFFFF_F806);
            clio.write(CLIO_ADDR + offsets::VINT1, 7);
            clio.write(CLIO_ADDR + offsets::SET_INT0_ENABLE, 3);
            clio.advance_video(3601); // line 5, H=1800
            assert!(!clio.interrupt_requested());
            clio.advance_video(4); // line 6, H=3
                                   // Specification p.70: the edge is at HCOUNT 4 of the line.
            assert_eq!(clio.interrupt_pending(0), 0);
            clio.advance_video(1);
            assert_eq!(clio.interrupt_pending(0), 1);
            clio.write(CLIO_ADDR + offsets::CLR_INT0_BITS, 1);
            clio.advance_video(1800);
            assert_eq!(clio.interrupt_pending(0), 0);
            clio.advance_video(1); // line 7, H=4
            assert_eq!(clio.interrupt_pending(0), 2);
            clio.write(CLIO_ADDR + offsets::CLR_INT0_BITS, 2);
            clio.write(CLIO_ADDR + offsets::VCNT, 260);
            clio.sync_video(false, true); // next field, line 4
            clio.advance_video(3601); // line 5, H=1800
            assert_eq!(clio.interrupt_pending(0), 0);
            clio.advance_video(5);
            assert_eq!(clio.interrupt_pending(0), 1);
        }

        #[test]
        fn bad_bits_acknowledge_only_the_documented_errors() {
            let mut red = Clio::new(Revision::Red);
            red.write(CLIO_ADDR + offsets::CLR_INT1_BITS, 1 << 1);
            red.set_bad_bits(0x0FF1_0001);
            assert_eq!(red.interrupt_pending(1), 0x700);
            red.write(CLIO_ADDR + offsets::CLR_INT1_BITS, 1 << 8);
            assert_eq!(red.interrupt_pending(1), 0x600);
            assert_eq!(red.read(CLIO_ADDR + offsets::BAD_BITS), 0x0001_0001);
            assert_eq!(red.interrupt_pending(1), 0);
        }
    }
}

mod timers {
    //! Authority: Opera Hardware Addresses (1993-10-20), section 2.4,
    //! pages 24, 27-28 (sixteen counters, backups and control nibbles).
    //!
    //! Opera Hardware Specification (1993-08-18), section 3.12, pp.72-73:
    //! the unit is 64 ticks; a timer may decrement only when the
    //! previously processed timer underflows; "A loaded value of 'N' will
    //! result in a count of 'N + 1'. (sequence is 3,2,1,0,3,2,1,0)"; "0 is
    //! not a special case"; "Once a counter underflows but is not enabled
    //! for reload, its resting value is -1"; "At underflow, If the reload
    //! enable bit is off, the decrement enable bit will get cleared"; an
    //! odd-numbered timer's underflow requests an interrupt.
    //!
    //! Timer zero has no previously processed timer in the pass, so its
    //! cascade input never fires; the document says only that timer 0
    //! cascades towards timer 1. Flablode has no documented effect.

    use super::Clio;

    impl Clio {
        /// Supply one timer-source pulse, independently of CPU/video time.
        pub fn tick_timers(&mut self) {
            self.counters.timer_ticks += 1;
            let mut expired = false;
            for timer in 0..16 {
                let control = (self.timer_control[timer / 8] >> ((timer % 8) * 4)) & 0xF;
                let clocked = control & 4 == 0 || expired;
                expired = false;
                if control & 1 == 0 || !clocked {
                    continue;
                }
                if self.timers[timer] != 0 {
                    self.timers[timer] -= 1;
                    continue;
                }
                // Underflow: the pulse after zero.
                expired = true;
                if control & 2 != 0 {
                    self.timers[timer] = self.timer_backups[timer];
                } else {
                    self.timers[timer] = 0xFFFF;
                    self.timer_control[timer / 8] &= !(1 << ((timer % 8) * 4));
                }
                if timer % 2 == 1 {
                    self.raise_interrupt(0, 1 << (10 - timer / 2));
                }
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::super::*;

        #[test]
        fn decrement_reload_and_control_nibbles() {
            let mut clio = Clio::new(Revision::Red);
            clio.write(CLIO_ADDR + offsets::CLR_INT1_BITS, 1 << 1);
            for timer in 0..16 {
                let address = CLIO_ADDR + offsets::TIMER0 + 8 * timer;
                clio.write(address, 0xFFFF_0002);
                clio.write(address + 4, 0xFFFF_0003);
            }
            clio.tick_timers();
            assert_eq!(clio.read(CLIO_ADDR + offsets::TIMER0), 2);
            clio.write(CLIO_ADDR + offsets::SET_TIMER0, 0x3333_3333);
            clio.write(CLIO_ADDR + offsets::SET_TIMER1, 0x3333_3333);
            clio.tick_timers();
            for timer in 0..16 {
                assert_eq!(clio.read(CLIO_ADDR + offsets::TIMER0 + 8 * timer), 1);
            }
            clio.tick_timers();
            for timer in 0..16 {
                assert_eq!(clio.read(CLIO_ADDR + offsets::TIMER0 + 8 * timer), 0);
            }
            assert_eq!(clio.interrupt_pending(0), 0);
            clio.tick_timers();
            for timer in 0..16 {
                let address = CLIO_ADDR + offsets::TIMER0 + 8 * timer;
                assert_eq!(clio.read(address), 3);
                assert_eq!(clio.read(address + 4), 3);
            }
            // Page 24 maps timers 1,3,...,15 to bits 10,9,...,3.
            assert_eq!(clio.interrupt_pending(0), 0x7F8);
            clio.write(CLIO_ADDR + offsets::CLR_TIMER1, 0x10);
            clio.tick_timers();
            assert_eq!(clio.read(CLIO_ADDR + offsets::TIMER0 + 8 * 8), 2);
            assert_eq!(clio.read(CLIO_ADDR + offsets::TIMER0 + 8 * 9), 3);

            // Pages 27-28 preserve values/backups and ten-bit Slack on R.
            clio.write(CLIO_ADDR + offsets::SLACK, u32::MAX);
            clio.reset();
            clio.write(CLIO_ADDR + offsets::CLR_INT1_BITS, 1 << 1);
            assert_eq!(clio.read(CLIO_ADDR + offsets::SET_TIMER0), 0);
            assert_eq!(clio.read(CLIO_ADDR + offsets::SET_TIMER1), 0);
            assert_eq!(clio.read(CLIO_ADDR + offsets::TIMER0), 2);
            assert_eq!(clio.read(CLIO_ADDR + offsets::TIMER0 + 4), 3);
            assert_eq!(clio.read(CLIO_ADDR + offsets::SLACK), 0x3FF);

            // Check each named interrupt separately, so a swapped mapping
            // cannot pass the aggregate expiry assertion above (page 24).
            for (timer, bit) in [
                (1, 10),
                (3, 9),
                (5, 8),
                (7, 7),
                (9, 6),
                (11, 5),
                (13, 4),
                (15, 3),
            ] {
                let control = if timer < 8 {
                    offsets::SET_TIMER0
                } else {
                    offsets::SET_TIMER1
                };
                let decrement = 1 << ((timer % 8) * 4);
                clio.write(CLIO_ADDR + offsets::TIMER0 + 8 * timer, 0);
                clio.write(CLIO_ADDR + control, decrement);
                clio.tick_timers();
                assert_eq!(clio.interrupt_pending(0), 1 << bit, "timer {timer}");
                clio.write(CLIO_ADDR + control + 4, decrement);
                clio.write(CLIO_ADDR + offsets::CLR_INT0_BITS, 1 << bit);
            }
        }

        #[test]
        fn underflow_rest_value_and_cascade_follow_the_specification() {
            //! Authority: Opera Hardware Specification, section 3.12,
            //! pp.72-73, features 2 and 6 to 10.
            let mut clio = Clio::new(Revision::Red);
            clio.write(CLIO_ADDR + offsets::CLR_INT1_BITS, 1 << 1);
            // Timer 0 reloads 1 (a count of two); timer 1 cascades from it
            // from a loaded 1, without reload.
            clio.write(CLIO_ADDR + offsets::TIMER0, 1);
            clio.write(CLIO_ADDR + offsets::TIMER0 + 4, 1);
            clio.write(CLIO_ADDR + offsets::TIMER0 + 8, 1);
            clio.write(CLIO_ADDR + offsets::SET_TIMER0, 0x53);
            let mut seen = Vec::new();
            for _ in 0..6 {
                clio.tick_timers();
                seen.push((
                    clio.read(CLIO_ADDR + offsets::TIMER0),
                    clio.read(CLIO_ADDR + offsets::TIMER0 + 8),
                    clio.interrupt_pending(0) != 0,
                ));
            }
            assert_eq!(
                seen,
                [
                    (0, 1, false),
                    (1, 0, false),
                    (0, 0, false),
                    (1, 0xFFFF, true),
                    (0, 0xFFFF, true),
                    (1, 0xFFFF, true),
                ]
            );
            // Its decrement enable was cleared by the hardware.
            assert_eq!(clio.read(CLIO_ADDR + offsets::SET_TIMER0), 0x43);

            // Zero is not a special case: a loaded 0 counts one pulse.
            clio.write(CLIO_ADDR + offsets::CLR_INT0_BITS, 1 << 10);
            clio.write(CLIO_ADDR + offsets::CLR_TIMER0, 0xFF);
            clio.write(CLIO_ADDR + offsets::TIMER0 + 8, 0);
            clio.write(CLIO_ADDR + offsets::SET_TIMER0, 0x10);
            clio.tick_timers();
            assert_eq!(clio.interrupt_pending(0), 1 << 10);
            assert_eq!(clio.read(CLIO_ADDR + offsets::TIMER0 + 8), 0xFFFF);
        }
    }
}

mod fifo {
    //! Authority: Opera Hardware Addresses (1993-10-20), section 2.4, p.29.
    //!
    //! x'0380'->x'03FF' are read-only FIFO status words: "Each word address
    //! reads the status of the related FIFO. Not all words will have a FIFO
    //! attached." The twenty words of the modelled span are DMA->DSPP0..12
    //! (x'0380'..x'03B0'), the two unimplemented AudioIn words (x'03B4',
    //! x'03B8'), one unnamed word (x'03BC'), and DSPP->DMA0..3 (x'03C0'..
    //! x'03CC'). Each word carries Count in bits 0..3, Underflow(EI) /
    //! Overflow(EO) in bit 4, and End-Of-Data(EI) / Flush(EO) in bit 5.
    //! Only those six bits are defined, so updates mask to them.

    use super::Clio;

    impl Clio {
        /// Hardware-facing update of one FIFO status word.
        ///
        /// The bus only reads these words; the DMA engine writes through
        /// this seam, as it does for the bad bits with `set_bad_bits`.
        /// An index outside the twenty-word span is ignored.
        pub fn set_fifo_status(&mut self, index: usize, value: u32) {
            if let Some(word) = self.fifo_status.get_mut(index) {
                *word = value & 0x3F;
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::super::*;

        #[test]
        fn twenty_words_are_independently_addressable() {
            let mut clio = Clio::new(Revision::Red);
            for index in 0..20 {
                assert_eq!(
                    clio.read(CLIO_ADDR + offsets::FIFO_STATUS0 + 4 * index),
                    0,
                    "word {index} starts at zero"
                );
            }
            for index in 0..20 {
                clio.set_fifo_status(index, 0x20 | index as u32);
            }
            for index in 0..20 {
                assert_eq!(
                    clio.read(CLIO_ADDR + offsets::FIFO_STATUS0 + 4 * index),
                    0x20 | index,
                    "word {index} reads its own value"
                );
            }
            clio.set_fifo_status(7, 0x0F);
            for index in 0..20 {
                let expected = if index == 7 { 0x0F } else { 0x20 | index };
                assert_eq!(
                    clio.read(CLIO_ADDR + offsets::FIFO_STATUS0 + 4 * index),
                    expected,
                    "word {index} after a single update"
                );
            }
        }

        #[test]
        fn documented_bits_span_boundaries_and_read_only_bus() {
            let mut clio = Clio::new(Revision::Red);
            // Only bits 0..5 are defined on p.29; higher bits are dropped.
            clio.set_fifo_status(0, u32::MAX);
            assert_eq!(clio.read(CLIO_ADDR + offsets::FIFO_STATUS0), 0x3F);
            assert_eq!(clio.read(CLIO_ADDR + offsets::FIFO_STATUS0 + 4), 0);

            // An out-of-range index is not stored.
            clio.set_fifo_status(20, 0x3F);
            assert_eq!(
                clio.read(CLIO_ADDR + offsets::FIFO_STATUS0 + 4 * 20),
                DEFAULT_READ
            );

            // The low two address bits are not decoded (page 4).
            clio.set_fifo_status(3, 0x1A);
            for low in 0..4 {
                assert_eq!(
                    clio.read(CLIO_ADDR + offsets::FIFO_STATUS0 + 12 + low),
                    0x1A,
                    "low bits {low} alias to word 3"
                );
            }

            // The word before the span and the first word past it hold no
            // FIFO status register.
            for offset in [
                offsets::FIFO_STATUS0 - 4,
                offsets::FIFO_STATUS0 + offsets::FIFO_STATUS_SPAN,
            ] {
                assert_eq!(
                    clio.read(CLIO_ADDR + offset),
                    DEFAULT_READ,
                    "offset {offset:#x}"
                );
                clio.write(CLIO_ADDR + offset, 0x3F);
                assert_eq!(
                    clio.read(CLIO_ADDR + offset),
                    DEFAULT_READ,
                    "offset {offset:#x} after a write"
                );
            }

            // The status words are read-only from the bus.
            clio.write(CLIO_ADDR + offsets::FIFO_STATUS0, 0x2A);
            assert_eq!(clio.read(CLIO_ADDR + offsets::FIFO_STATUS0), 0x3F);
        }

        #[test]
        fn reset_clears_every_status_word() {
            let mut clio = Clio::new(Revision::Red);
            for index in 0..20 {
                clio.set_fifo_status(index, 0x3F);
            }
            clio.reset();
            for index in 0..20 {
                assert_eq!(
                    clio.read(CLIO_ADDR + offsets::FIFO_STATUS0 + 4 * index),
                    0,
                    "word {index} after reset"
                );
            }
        }
    }
}

pub use video_counters::MadamHCounter;

pub use clut::{clut_address, BlueLsb, ClutBank};
pub use transparency::{PenColour, TransparencyControl};

mod clut {
    //! Authority: Opera Hardware Specification (1993-08-18), sections
    //! 3.15.1-3.15.2, pages 78-79; 3.15.5, pages 81-83; 3.15.9, page 89;
    //! 3.5, page 40 (frame-buffer PEN bit layout).
    //!
    //! Logical inputs are five PEN bits, a bank and a background select.
    //! The physical diagram places previous/current pens at 0..31/32..63,
    //! but backgrounds at 64/65: the bank bit moves for background.
    //! No flat CPU register address or CPU write path is invented. Loading
    //! accepts colour words already delivered by SPORT, not a DMA engine.
    //! Invalid background words (reserved bits 28..25 set) are ignored;
    //! the corpus gives no malformed-word behavior. Power-on contents are
    //! chosen zero and real reset preserves the tables; neither is specified.
    //! Schematics or power-on/reset/malformed-word traces would settle these.

    use super::Clio;

    /// The independent colour banks used by the two frame-buffer inputs.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum ClutBank {
        Previous,
        Current,
    }

    /// Resolved blue PEN LSB source (display-control bits 5..4 or 16..15).
    /// The `11` control code retains the previous source, so the caller
    /// supplies that resolved setting rather than an invented fourth source.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum BlueLsb {
        Zero,
        Green,
        Blue,
    }

    /// Convert the logical address inputs to the PDF's physical address.
    /// Only the five PEN address pins exist; background overrides all five.
    pub fn clut_address(bank: ClutBank, pen: u8, background: bool) -> u8 {
        let current = u8::from(bank == ClutBank::Current);
        if background {
            64 + current
        } else {
            (current << 5) | (pen & 31)
        }
    }

    impl Clio {
        /// Both palette banks and their backgrounds at this point in the line.
        pub(crate) fn clut_state(&self) -> &[[u8; 66]; 3] {
            &self.cluts
        }

        /// Inspect the three tables at the same logical address. This is
        /// a core inspection seam, not a memory-mapped CPU read register.
        pub fn clut_colour(&self, bank: ClutBank, pen: u8, background: bool) -> [u8; 3] {
            let address = usize::from(clut_address(bank, pen, background));
            std::array::from_fn(|channel| self.cluts[channel][address])
        }

        /// Apply a colour word delivered by the CLUT load path. Return
        /// false for control words, NULLCLUT and malformed background words.
        /// No CPU register write is connected to this seam (section 3.15.5).
        pub fn load_clut_word(&mut self, word: u32) -> bool {
            let (address, selector) = if word & 0x8000_0000 == 0 {
                (32 + ((word >> 24) & 31) as usize, (word >> 29) & 3)
            } else if word & 0xFF00_0000 == 0xE000_0000 {
                (65, 0)
            } else {
                return false;
            };
            // Selector 00 writes RGB; 01 blue, 10 green, 11 red.
            for (channel, clut) in self.cluts.iter_mut().enumerate() {
                if selector == 0 || selector == 3 - channel as u32 {
                    clut[address] = (word >> (16 - 8 * channel)) as u8;
                }
            }
            true
        }

        /// At the end of processing a scan line, copy ALL current colours
        /// (including background) to previous, rather than swapping banks.
        /// The caller supplies this event; no propagation delay is specified.
        pub fn finish_clut_line(&mut self) {
            for table in &mut self.cluts {
                table.copy_within(32..64, 0);
                table[64] = table[65];
            }
        }

        /// Split PEN into red 14..10, green 9..5 and blue 4..0, resolving
        /// the blue LSB before addressing its table. Outputs are raw bytes:
        /// no gamma, bypass, dither or interpolation is performed here.
        pub fn clut_pen(
            &self,
            pen: u16,
            bank: ClutBank,
            blue_lsb: BlueLsb,
            background: bool,
        ) -> [u8; 3] {
            let blue = (pen & 0x1E)
                | match blue_lsb {
                    BlueLsb::Zero => 0,
                    BlueLsb::Green => (pen >> 5) & 1,
                    BlueLsb::Blue => pen & 1,
                };
            let pens = [(pen >> 10) as u8, (pen >> 5) as u8, blue as u8];
            std::array::from_fn(|channel| {
                self.cluts[channel][usize::from(clut_address(bank, pens[channel], background))]
            })
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::clio::Revision;

        #[test]
        fn triple_tables_addresses_and_line_copy_follow_specification() {
            let mut clio = Clio::new(Revision::Red);
            for pen in 0..32 {
                assert_eq!(clut_address(ClutBank::Previous, pen, false), pen);
                assert_eq!(clut_address(ClutBank::Current, pen, false), 32 + pen);
                assert_eq!(clut_address(ClutBank::Previous, pen, true), 64);
                assert_eq!(clut_address(ClutBank::Current, pen, true), 65);
                let word = (u32::from(pen) << 24)
                    | (u32::from(255 - pen) << 16)
                    | (u32::from(128 + pen) << 8)
                    | u32::from(pen);
                assert!(clio.load_clut_word(word));
                assert_eq!(
                    clio.clut_colour(ClutBank::Current, pen, false),
                    [255 - pen, 128 + pen, pen]
                );
            }
            assert_eq!(clut_address(ClutBank::Current, 255, false), 63);
            assert!(clio.load_clut_word(0xE012_3456));
            clio.finish_clut_line();

            for pen in 0..32_u16 {
                assert_eq!(
                    clio.clut_pen(
                        (pen << 10) | ((31 - pen) << 5) | pen,
                        ClutBank::Current,
                        BlueLsb::Blue,
                        false
                    ),
                    [255 - pen as u8, 159 - pen as u8, pen as u8]
                );
            }

            // Each selector changes only its documented channel, in current.
            for (word, expected) in [
                (0x2701_02FF, [248, 135, 255]),
                (0x4703_FE04, [248, 254, 255]),
                (0x6700_0506, [0, 254, 255]),
            ] {
                assert!(clio.load_clut_word(word));
                assert_eq!(clio.clut_colour(ClutBank::Current, 7, false), expected);
                assert_eq!(
                    clio.clut_colour(ClutBank::Previous, 7, false),
                    [248, 135, 7]
                );
            }
            assert!(clio.load_clut_word(0xE0AB_CDEF));
            assert_eq!(
                clio.clut_colour(ClutBank::Previous, 0, true),
                [0x12, 0x34, 0x56]
            );
            assert_eq!(
                clio.clut_pen(0x7FFF, ClutBank::Current, BlueLsb::Blue, true),
                [0xAB, 0xCD, 0xEF]
            );
            // Different five-bit addresses go to different tables. Bit 15
            // is not a colour address, even when set.
            assert_eq!(
                clio.clut_pen(
                    0x8000 | (2 << 10) | (3 << 5) | 4,
                    ClutBank::Current,
                    BlueLsb::Blue,
                    false
                ),
                [253, 131, 4]
            );
            assert_eq!(
                clio.clut_pen(0x20, ClutBank::Current, BlueLsb::Green, false),
                [255, 129, 1]
            );
            assert_eq!(
                clio.clut_pen(1, ClutBank::Current, BlueLsb::Zero, false),
                [255, 128, 0]
            );
            clio.finish_clut_line();
            for pen in 0..32 {
                assert_eq!(
                    clio.clut_colour(ClutBank::Previous, pen, false),
                    clio.clut_colour(ClutBank::Current, pen, false)
                );
            }
            assert_eq!(
                clio.clut_colour(ClutBank::Previous, 0, true),
                [0xAB, 0xCD, 0xEF]
            );
        }

        #[test]
        fn chosen_initial_reset_and_malformed_word_policies() {
            let mut clio = Clio::new(Revision::Red);
            for bank in [ClutBank::Current, ClutBank::Previous] {
                for pen in 0..32 {
                    assert_eq!(clio.clut_colour(bank, pen, false), [0; 3]);
                }
                assert_eq!(clio.clut_colour(bank, 0, true), [0; 3]);
            }
            clio.load_clut_word(0x00FE_DCBA);
            clio.load_clut_word(0xE001_2345);
            clio.finish_clut_line();
            clio.load_clut_word(0x0012_3456);
            clio.load_clut_word(0xE078_9ABC);
            let saved = clio.cluts;
            // NULLCLUT is explicitly inert on real silicon (p.89).
            for word in [0xE1FF_FFFF, 0xC080_0000, 0x8000_0100, 0xE200_0000] {
                assert!(!clio.load_clut_word(word));
            }
            clio.reset();
            assert_eq!(clio.cluts, saved);
        }
    }
}

mod transparency {
    //! Authority: Opera Hardware Specification (1993-08-18), sections
    //! 3.15.2 and 3.15.4, page 79; 3.15.5, page 83; 3.15.9, page 88.
    //!
    //! Test the original frame-buffer PEN, excluding bit 15, and exclude
    //! bit 0 unless that bit supplies the CLUT blue LSB. Background forces
    //! all three CLUT addresses independently of transparency enable/force.
    //! Each call returns its own background and transparent bits for one
    //! current or previous input, valid for that input's 320-pixel period.
    //! Timing/overlay/AMY integration is left to the caller: the passage
    //! does not settle latch edges or propagation delays. No shared bit,
    //! alpha blend, or host presentation policy is introduced.

    use super::{BlueLsb, Clio, ClutBank};

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct TransparencyControl {
        pub force_transparent: bool,
        pub background_transparent: bool,
    }

    impl TransparencyControl {
        /// Decode bits 23 and 22 from an already classified display-control
        /// word. Other display settings and command dispatch belong to VDLP.
        pub fn from_display_control(word: u32) -> Self {
            Self {
                force_transparent: word & (1 << 23) != 0,
                background_transparent: word & (1 << 22) != 0,
            }
        }
    }

    /// One input's unmodified CLUT colour and independent detector outputs.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct PenColour {
        pub rgb: [u8; 3],
        pub background: bool,
        pub transparent: bool,
    }

    impl Clio {
        /// Translate one current/previous PEN. The caller supplies the
        /// resolved normal/window blue LSB setting and transparency controls.
        #[inline]
        pub fn translate_pen(
            &self,
            pen: u16,
            bank: ClutBank,
            blue_lsb: BlueLsb,
            control: TransparencyControl,
        ) -> PenColour {
            let mask = if blue_lsb == BlueLsb::Blue {
                0x7FFF
            } else {
                0x7FFE
            };
            let background = pen & mask == 0;
            PenColour {
                rgb: self.clut_pen(pen, bank, blue_lsb, background),
                background,
                transparent: control.force_transparent
                    || (control.background_transparent && background),
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::clio::Revision;

        #[test]
        fn watched_bits_background_addresses_and_independent_transparency() {
            let mut clio = Clio::new(Revision::Red);
            clio.load_clut_word(0x0001_0203); // Pen zero differs from background.
            clio.load_clut_word(0xE010_2030);
            clio.finish_clut_line();
            clio.load_clut_word(0xE0A0_B0C0);
            for force in [false, true] {
                for enable in [false, true] {
                    let word = 0xC000_0000 | ((force as u32) << 23) | ((enable as u32) << 22);
                    let control = TransparencyControl::from_display_control(word);
                    assert_eq!(control.force_transparent, force);
                    assert_eq!(control.background_transparent, enable);
                    for source in [BlueLsb::Zero, BlueLsb::Green, BlueLsb::Blue] {
                        for (bank, rgb) in [
                            (ClutBank::Current, [0xA0, 0xB0, 0xC0]),
                            (ClutBank::Previous, [0x10, 0x20, 0x30]),
                        ] {
                            let zero = clio.translate_pen(0, bank, source, control);
                            assert_eq!(zero.rgb, rgb);
                            assert!(zero.background);
                            assert_eq!(zero.transparent, force || enable);
                            // Every watched bit independently prevents zero
                            // detection; bit 15 never participates, bit 0
                            // participates only when used as blue PEN data.
                            for bit in 0..16 {
                                let output = clio.translate_pen(1 << bit, bank, source, control);
                                let background = bit == 15 || (bit == 0 && source != BlueLsb::Blue);
                                assert_eq!(output.background, background);
                                assert_eq!(output.transparent, force || (enable && background));
                                if background {
                                    assert_eq!(output.rgb, rgb);
                                }
                            }
                        }
                    }
                }
            }
            let control = TransparencyControl::from_display_control(0xC040_0000);
            // Either frame input can be transparent without the other.
            for (current, previous) in [(0, 0x7FFF), (0x7FFF, 0)] {
                let current =
                    clio.translate_pen(current, ClutBank::Current, BlueLsb::Blue, control);
                let previous =
                    clio.translate_pen(previous, ClutBank::Previous, BlueLsb::Blue, control);
                assert_ne!(current.transparent, previous.transparent);
                assert_eq!(current.transparent, current.background);
                assert_eq!(previous.transparent, previous.background);
            }
            // Forced transparency does not redirect a nonzero PEN to background.
            let forced = TransparencyControl::from_display_control(0xC080_0000);
            let output = clio.translate_pen(1 << 10, ClutBank::Current, BlueLsb::Blue, forced);
            assert!(output.transparent);
            assert!(!output.background);
            assert_eq!(output.rgb, [0, 2, 3]);
        }
    }
}

mod video_counters {
    //! Authority: Opera Hardware Specification (1993-08-18), section 2.5,
    //! pages 28-29; sections 3.2.3-3.2.4, pages 35-36; Opera Hardware
    //! Addresses (1993-10-20), section 2.4, page 23.
    //!
    //! CLIO runs H=0..1800 and V=4..2047. AMY restarts are accepted only
    //! at H=1400..1800 / V=260..2047; otherwise the maxima self-restart.
    //! Every V restart changes F0 (bit 11, zero = even / left eye).
    //!
    //! The corpus leaves edge ordering and power-on phase unspecified.
    //! Choices: inclusive windows and observable maxima, restarting on
    //! the following count; start CLIO at H=0, V=4, even. Each H restart
    //! advances V once. Sync inputs act on current counts, are discarded
    //! outside their windows, and an accepted V restart overrides a
    //! simultaneous line increment. Line entry compares VINT once.
    //! Register writes retain the map's masks without emitting events;
    //! written V<4 becomes 4 on the next nonzero advance, preserving F0;
    //! written H>1800 self-restarts on the next count. Zero steps do nothing.
    //! MADAM starts at zero and wraps to zero on eleven-bit overflow;
    //! the text specifies only its PCSC reload value, 1.
    //! Clock conversion, AMY/PCSC generation and propagation delays are
    //! caller responsibilities. Section 3.2.4's boxed old timing decodes
    //! are explicitly provisional, not fixed periods for this routine.

    use super::Clio;

    impl Clio {
        /// Fast path for advancing HCOUNT within the active sub-line window
        /// (`h_count + counts < 1560` and `v_count >= 4`). Returns `false` if
        /// the caller must fall back to `advance_video`.
        #[inline]
        pub(crate) fn advance_video_subline(&mut self, counts: u32) -> bool {
            if self.h_count + counts < 1560 && (self.v_count & 0x07FF) >= 4 {
                self.h_count += counts;
                if self.vint_due && self.h_count >= 4 {
                    self.compare_vertical_interrupts();
                }
                true
            } else {
                false
            }
        }

        /// Advance explicit HCOUNT clocks without incoming AMY syncs.
        pub fn advance_video(&mut self, mut counts: u32) {
            if counts == 0 {
                return;
            }
            self.v_count = (self.v_count & 0x0800) | (self.v_count & 0x07FF).max(4);
            // Almost every count lands inside the current line: advance the
            // beam without the line-crossing loop when nothing crosses.
            if counts < 1800_u32.saturating_sub(self.h_count) + 1 {
                self.h_count += counts;
                if self.vint_due && self.h_count >= 4 {
                    self.compare_vertical_interrupts();
                }
                return;
            }
            while counts != 0 {
                let remaining = 1800_u32.saturating_sub(self.h_count) + 1;
                if counts < remaining {
                    self.h_count += counts;
                    if self.vint_due && self.h_count >= 4 {
                        self.compare_vertical_interrupts();
                    }
                    break;
                }
                counts -= remaining;
                self.h_count = 0;
                self.advance_video_line();
            }
        }

        /// Receive AMY H/V sync events at the current counter values.
        ///
        /// No count clock elapses here; call order determines edge order.
        pub fn sync_video(&mut self, horizontal: bool, vertical: bool) {
            let h_restart = horizontal && (1400..=1800).contains(&self.h_count);
            let v_restart = vertical && (260..=2047).contains(&(self.v_count & 0x07FF));
            if h_restart {
                self.h_count = 0;
            }
            if v_restart {
                self.v_count = ((self.v_count ^ 0x0800) & 0x0800) | 4;
                self.vint_due = true;
            } else if h_restart {
                self.advance_video_line();
            }
        }

        fn advance_video_line(&mut self) {
            let line = self.v_count & 0x07FF;
            let field = self.v_count & 0x0800;
            self.v_count = if line == 2047 {
                (field ^ 0x0800) | 4
            } else {
                field | (line + 1).max(4)
            };
            self.vint_due = true;
        }
    }

    /// MADAM's independent eleven-bit H counter; no V counter or field bit.
    ///
    /// Default zero and overflow-to-zero are choices pending hardware traces.
    #[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
    pub struct MadamHCounter {
        count: u32,
    }

    impl MadamHCounter {
        /// Inspect MADAM's own horizontal count.
        pub fn count(&self) -> u32 {
            self.count
        }

        /// Advance explicit MADAM counter clocks, independently of CLIO.
        pub fn advance(&mut self, counts: u32) {
            self.count = self.count.wrapping_add(counts) & 0x07FF;
        }

        /// Receive a PCSC signal from CLIO: reload to 1, without a window.
        pub fn pcsc(&mut self) {
            self.count = 1;
        }
    }

    #[cfg(test)]
    mod tests {
        use super::super::*;

        #[test]
        fn eleven_bit_counts_and_even_field_flag() {
            let mut clio = Clio::new(Revision::Red);
            clio.write(CLIO_ADDR + offsets::HCNT, u32::MAX);
            clio.write(CLIO_ADDR + offsets::VCNT, u32::MAX);
            assert_eq!(clio.read(CLIO_ADDR + offsets::HCNT), 0x7FF);
            assert_eq!(clio.read(CLIO_ADDR + offsets::VCNT), 0xFFF);
            clio.reset();
            assert_eq!(clio.h_count(), 0x7FF);
            assert_eq!(clio.v_count(), 0xFFF);

            clio.write(CLIO_ADDR + offsets::VCNT, 260); // even, left eye
            clio.sync_video(false, true);
            assert_eq!(clio.read(CLIO_ADDR + offsets::VCNT), 0x804);
            clio.write(CLIO_ADDR + offsets::VCNT, 0x800 | 260);
            clio.sync_video(false, true);
            assert_eq!(clio.read(CLIO_ADDR + offsets::VCNT), 4);
        }

        #[test]
        fn sync_windows_restarts_and_madam_counter() {
            // Specification section 2.5, printed p.29: H window / reload.
            for (h, accepted) in [
                (0, false),
                (1399, false),
                (1400, true),
                (1591, true),
                (1799, true),
                (1800, true),
            ] {
                let mut clio = Clio::new(Revision::Red);
                clio.write(CLIO_ADDR + offsets::HCNT, h);
                clio.write(CLIO_ADDR + offsets::VCNT, 10);
                clio.sync_video(true, false);
                assert_eq!(clio.h_count(), if accepted { 0 } else { h }, "H={h}");
                assert_eq!(clio.v_count() & 0x800, 0); // H cannot change F0.
            }

            // V window / reload and field change; V sync need not reset H.
            for field in [0, 0x800] {
                for (v, accepted) in [
                    (4, false),
                    (259, false),
                    (260, true),
                    (261, true),
                    (2046, true),
                    (2047, true),
                ] {
                    let mut clio = Clio::new(Revision::Red);
                    clio.write(CLIO_ADDR + offsets::HCNT, 17);
                    clio.write(CLIO_ADDR + offsets::VCNT, field | v);
                    clio.sync_video(false, true);
                    assert_eq!(
                        clio.v_count(),
                        if accepted {
                            (field ^ 0x800) | 4
                        } else {
                            field | v
                        },
                        "V={v}, F0={field}"
                    );
                    assert_eq!(clio.h_count(), 17);
                }
            }

            // Broken sync: H cannot exceed 1800; V cannot exceed 2047 or
            // run through 0..3 (also section 3.2.3, printed p.35).
            let mut clio = Clio::new(Revision::Red);
            clio.write(CLIO_ADDR + offsets::HCNT, 1799);
            clio.write(CLIO_ADDR + offsets::VCNT, 2046);
            clio.advance_video(1);
            assert_eq!((clio.h_count(), clio.v_count()), (1800, 2046));
            clio.advance_video(1);
            assert_eq!((clio.h_count(), clio.v_count()), (0, 2047));
            clio.advance_video(1801);
            assert_eq!((clio.h_count(), clio.v_count()), (0, 0x804));
            for line in 5..=2047 {
                clio.advance_video(1801);
                assert_eq!(clio.v_count(), 0x800 | line);
            }
            clio.advance_video(1801);
            assert_eq!((clio.h_count(), clio.v_count()), (0, 4));

            // MADAM reloads to 1 on PCSC, not CLIO's 0; its maximum is
            // eleven bits, not CLIO's 1800. No restart window is specified.
            let mut madam = MadamHCounter::default();
            for count in [0, 1, 1399, 1800, 2047] {
                madam.advance(count);
                madam.pcsc();
                assert_eq!(madam.count(), 1);
                madam.advance(2047); // position at zero after a full cycle
            }
            madam.pcsc();
            madam.advance(2046);
            assert_eq!(madam.count(), 2047);
            madam.advance(1);
            assert!(madam.count() < 2047); // overflow restarts
            assert_eq!((clio.h_count(), clio.v_count()), (0, 4));
        }

        #[test]
        fn counter_edge_choices() {
            // Policy assertions, distinct from the passage's requirements.
            let mut clio = Clio::new(Revision::Red);
            assert_eq!((clio.h_count(), clio.v_count()), (0, 4));
            clio.write(CLIO_ADDR + offsets::HCNT, 1400);
            clio.write(CLIO_ADDR + offsets::VCNT, 260);
            clio.sync_video(true, true);
            assert_eq!((clio.h_count(), clio.v_count()), (0, 0x804));

            clio.write(CLIO_ADDR + offsets::HCNT, 1400);
            clio.write(CLIO_ADDR + offsets::VCNT, 259);
            clio.sync_video(true, true); // V tested before the H line increment
            assert_eq!((clio.h_count(), clio.v_count()), (0, 260));
            clio.advance_video(1801); // rejected sync was not queued
            assert_eq!(clio.v_count(), 261);

            for line in 0..4 {
                clio.write(CLIO_ADDR + offsets::VCNT, 0x800 | line);
                clio.write(CLIO_ADDR + offsets::HCNT, 2047);
                let unchanged = format!("{clio:?}");
                clio.advance_video(0);
                assert_eq!(format!("{clio:?}"), unchanged);
                clio.advance_video(1);
                assert_eq!((clio.h_count(), clio.v_count()), (0, 0x805));
            }

            // Attached media are owned I/O streams, so CLIO no longer clones.
            // Replay this test's only retained writes and compare all state.
            let mut one_count_at_a_time = Clio::new(Revision::Red);
            one_count_at_a_time.h_count = clio.h_count;
            one_count_at_a_time.v_count = clio.v_count;
            clio.advance_video(5407);
            for _ in 0..5407 {
                one_count_at_a_time.advance_video(1);
            }
            assert_eq!(format!("{clio:?}"), format!("{one_count_at_a_time:?}"));

            let mut madam = MadamHCounter::default();
            assert_eq!(madam.count(), 0);
            madam.pcsc();
            madam.advance(2047);
            assert_eq!(madam.count(), 0);
            madam.advance(u32::MAX);
            assert_eq!(madam.count(), 2047);
        }
    }
}

impl fmt::Display for Revision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let name = match self {
            Revision::Blue => "BLUE",
            Revision::Red => "RED",
            Revision::RedWirewrap => "RED Wirewrap",
            Revision::Green => "GREEN",
            Revision::Preen => "PREEN",
        };
        f.write_str(name)
    }
}

#[cfg(test)]
mod register_map {
    use super::*;

    fn clio() -> Clio {
        Clio::new(Revision::Red)
    }

    #[test]
    fn reads_rev() {
        let mut clio = clio();
        assert_eq!(clio.read(CLIO_ADDR + offsets::CLIOREV), 0x0201_0000);

        let mut blue = Clio::new(Revision::Blue);
        assert_eq!(blue.read(CLIO_ADDR), 0x0200_0000);

        let mut green = Clio::new(Revision::Green);
        assert_eq!(green.read(CLIO_ADDR), 0x0202_0000);

        let mut preen = Clio::new(Revision::Preen);
        assert_eq!(preen.read(CLIO_ADDR), 0x0202_2000);

        let mut wirewrap = Clio::new(Revision::RedWirewrap);
        assert_eq!(wirewrap.read(CLIO_ADDR), 0x0201_0001);
    }

    #[test]
    fn base_address_comes_from_the_sdk_header() {
        // The constant at the top of this file is a transcription of
        // corpus/sdk/hardware_addrs.h, and this is the test that keeps the
        // transcription honest.
        let header = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../corpus/sdk/hardware_addrs.h");
        let text = std::fs::read_to_string(&header)
            .unwrap_or_else(|e| panic!("{}: {e}", header.display()));
        let define = text
            .lines()
            .find_map(|line| line.trim().strip_prefix("#define CLIO_ADDR"))
            .unwrap_or_else(|| panic!("{}: no CLIO_ADDR", header.display()))
            .trim();
        let value = define
            .strip_prefix("0x")
            .unwrap_or_else(|| panic!("CLIO_ADDR is {define:?}, not a hexadecimal constant"));
        let parsed = u32::from_str_radix(value, 16)
            .unwrap_or_else(|e| panic!("CLIO_ADDR is {define:?}: {e}"));
        assert_eq!(parsed, CLIO_ADDR);
    }

    #[test]
    fn writes_reach_their_registers() {
        let mut clio = clio();
        clio.write(CLIO_ADDR + offsets::AUDIN, 0x3);
        assert_eq!(clio.read(CLIO_ADDR + offsets::AUDIN), 0x3);

        clio.write(CLIO_ADDR + offsets::HDELAY, 0x20);
        assert_eq!(clio.read(CLIO_ADDR + offsets::HDELAY), 0x20);

        clio.write(CLIO_ADDR + offsets::VCNT, 0x800);
        assert_eq!(clio.read(CLIO_ADDR + offsets::VCNT), 0x800);

        clio.write(CLIO_ADDR + offsets::SLACK, 0x1234);
        assert_eq!(clio.read(CLIO_ADDR + offsets::SLACK), 0x0234);
    }

    #[test]
    fn undocumented_offsets_read_the_default() {
        let mut clio = clio();
        // x'0010' -> x'001F' is the multi-chip window, x'0070' -> x'007F'
        // is reserved for extra interrupt words, x'008C' is reserved, and
        // x'0090' -> x'00FE' is reserved (pages 22, 24, 26).
        for offset in [0x0010, 0x0070, 0x0074, 0x008C, 0x0090, 0x00FC] {
            assert_eq!(
                clio.read(CLIO_ADDR + offset),
                DEFAULT_READ,
                "offset x'{offset:04X}'"
            );
        }
        // x'0180' -> x'01FF' is reserved for extra timers, and
        // x'0210' -> x'021C' is reserved (page 28).
        for offset in [0x0180, 0x01FC, 0x0210, 0x021C] {
            assert_eq!(
                clio.read(CLIO_ADDR + offset),
                DEFAULT_READ,
                "offset x'{offset:04X}'"
            );
        }
    }

    #[test]
    fn set_and_clear_registers_share_one_word() {
        let mut clio = clio();
        clio.write(CLIO_ADDR + offsets::CLR_INT1_BITS, 1 << 1);
        clio.write(CLIO_ADDR + offsets::SET_INT0_BITS, 0x0000_0005);
        clio.write(CLIO_ADDR + offsets::SET_INT0_BITS, 0x0000_0080);
        assert_eq!(clio.read(CLIO_ADDR + offsets::SET_INT0_BITS), 0x0000_0085);
        assert_eq!(clio.read(CLIO_ADDR + offsets::CLR_INT0_BITS), 0x0000_0085);

        clio.write(CLIO_ADDR + offsets::CLR_INT0_BITS, 0x0000_0005);
        assert_eq!(clio.read(CLIO_ADDR + offsets::SET_INT0_BITS), 0x0000_0080);

        // Word one is a separate word.
        clio.write(CLIO_ADDR + offsets::SET_INT1_BITS, 0x0000_0001);
        assert_eq!(clio.read(CLIO_ADDR + offsets::SET_INT1_BITS), 0x0000_0001);
        // INT0 bit 31 is the hardware-owned summary of enabled INT1 bits.
        assert_eq!(clio.read(CLIO_ADDR + offsets::SET_INT0_BITS), 0x0000_0080);
        clio.write(CLIO_ADDR + offsets::SET_INT1_ENABLE, 0x0000_0001);
        assert_eq!(
            clio.read(CLIO_ADDR + offsets::SET_INT0_BITS),
            (1 << 31) | 0x0000_0080
        );
    }

    #[test]
    fn bad_bits_are_cleared_by_reading_them() {
        let mut clio = clio();
        // The hardware raises the bad bits; the bus reads and clears them.
        clio.set_bad_bits(0x0000_1000);
        assert_eq!(clio.read(CLIO_ADDR + offsets::BAD_BITS), 0x0000_1000);
        assert_eq!(clio.read(CLIO_ADDR + offsets::BAD_BITS), 0);
    }

    #[test]
    fn a_write_to_the_bad_bits_word_clears_it_on_green_hardware() {
        // "GREEN: The following bits are cleared by any write to the
        // badbits word (x58)" applies to bits 20..27 (page 25).
        // Under RED they are cleared by
        // clearing the BadBits interrupt bit instead, which belongs to
        // the interrupt routine.
        let mut green = Clio::new(Revision::Green);
        green.set_bad_bits(0x0FF0_1000);
        green.write(CLIO_ADDR + offsets::BAD_BITS, 0);
        assert_eq!(green.read(CLIO_ADDR + offsets::BAD_BITS), 0x0000_1000);

        let mut red = Clio::new(Revision::Red);
        red.set_bad_bits(0x0FF0_1000);
        red.write(CLIO_ADDR + offsets::BAD_BITS, 0);
        assert_eq!(red.read(CLIO_ADDR + offsets::BAD_BITS), 0x0FF0_1000);
    }

    #[test]
    fn timer_registers_keep_sixteen_bits() {
        let mut clio = clio();
        // Timer 0 is at x'0100' and its backup at x'0104'.
        clio.write(CLIO_ADDR + offsets::TIMER0, 0xFFFF_FFFF);
        assert_eq!(clio.read(CLIO_ADDR + offsets::TIMER0), 0x0000_FFFF);
        clio.write(CLIO_ADDR + offsets::TIMER0 + 4, 0x1234_5678);
        assert_eq!(clio.read(CLIO_ADDR + offsets::TIMER0 + 4), 0x5678);
        // Timer 1 is eight bytes further on, so the two are not confused.
        clio.write(CLIO_ADDR + offsets::TIMER0 + 8, 0x0000_ABCD);
        assert_eq!(clio.read(CLIO_ADDR + offsets::TIMER0 + 8), 0xABCD);
        assert_eq!(clio.read(CLIO_ADDR + offsets::TIMER0), 0xFFFF);
    }

    #[test]
    fn addresses_outside_the_window_are_not_the_clio() {
        let mut clio = clio();
        assert!(!Clio::contains(CLIO_WINDOW_END));
        assert!(!Clio::contains(CLIO_ADDR - 4));
        assert_eq!(clio.read(CLIO_WINDOW_END), DEFAULT_READ);

        clio.write(CLIO_WINDOW_END, 0xFFFF_FFFF);
        clio.write(CLIO_ADDR - 4, 0xFFFF_FFFF);
        assert_eq!(clio.read(CLIO_ADDR + offsets::AUDIN), 0);
    }

    #[test]
    fn the_low_two_bits_of_an_address_are_not_decoded() {
        // "These bottom 2 address bits are never available to the address
        // decoders" (page 4).
        let mut clio = clio();
        clio.write(CLIO_ADDR + offsets::AUDIN + 2, 0x2);
        assert_eq!(clio.read(CLIO_ADDR + offsets::AUDIN), 0x2);
    }
}

#[cfg(test)]
mod reset {
    use super::*;

    fn clio() -> Clio {
        Clio::new(Revision::Red)
    }

    #[test]
    fn clears_latches() {
        let mut clio = clio();
        clio.write(CLIO_ADDR + offsets::AUDIN, 0x3);
        clio.write(CLIO_ADDR + offsets::AUDOUT, 0xE000_FFFF);
        clio.write(CLIO_ADDR + offsets::SET_INT0_BITS, 0xFFFF_FFFF);
        clio.write(CLIO_ADDR + offsets::SET_INT0_ENABLE, 0xFFFF_FFFF);
        clio.write(CLIO_ADDR + offsets::SET_MODE, 0xFFFF_FFFF);
        clio.write(CLIO_ADDR + offsets::SPARE, 0xFFFF_FFFF);
        clio.write(CLIO_ADDR + offsets::SET_TIMER0, 0xFFFF_FFFF);
        clio.write(CLIO_ADDR + offsets::TIMER0, 0x1234);
        clio.write(CLIO_ADDR + offsets::DMA_REQUEST_ENABLE, 0xFFFF_FFFF);
        clio.write(CLIO_ADDR + offsets::SET_EXPANSION_CONTROL, 0xFFFF_FFFF);
        clio.write(CLIO_ADDR + offsets::ADBIO, 0xF0);
        clio.write(CLIO_ADDR + offsets::ADBCTL, 3);

        clio.reset();

        assert_eq!(clio.read(CLIO_ADDR + offsets::AUDIN), 0);
        assert_eq!(clio.read(CLIO_ADDR + offsets::AUDOUT), 0);
        assert_eq!(clio.read(CLIO_ADDR + offsets::SET_INT0_BITS), 0);
        assert_eq!(clio.read(CLIO_ADDR + offsets::SET_INT0_ENABLE), 1 << 31);
        assert_eq!(clio.read(CLIO_ADDR + offsets::SET_MODE), 0);
        assert_eq!(clio.read(CLIO_ADDR + offsets::SPARE), 0);
        assert_eq!(clio.read(CLIO_ADDR + offsets::SET_TIMER0), 0);
        assert_eq!(clio.read(CLIO_ADDR + offsets::TIMER0), 0x1234);
        assert_eq!(clio.read(CLIO_ADDR + offsets::DMA_REQUEST_ENABLE), 0);
        assert_eq!(clio.read(CLIO_ADDR + offsets::SET_EXPANSION_CONTROL), 0);
        assert_eq!(clio.read(CLIO_ADDR + offsets::ADBIO) & 0xF0, 0);
        assert_eq!(clio.read(CLIO_ADDR + offsets::ADBCTL), 0);
    }

    #[test]
    fn noise_state_survives_reset() {
        let mut clio = clio();
        clio.write(CLIO_ADDR + offsets::SEED, 0x1234_5678);
        assert_eq!(clio.random(), 0x1234_5678);

        // The routine that owns the sequence moves the running value on.
        clio.set_random(0x9ABC_DEF0);
        assert_eq!(clio.read(CLIO_ADDR + offsets::RAND), 0x9ABC_DEF0);
        let running = clio.random();

        clio.reset();
        assert_eq!(clio.random(), running);
        assert_eq!(clio.read(CLIO_ADDR + offsets::RAND), running);
        // The seed itself is one of the registers the document says a
        // reset does not change.
        assert_eq!(clio.seed(), 0x1234_5678);
    }

    #[test]
    fn interrupt_mask_reads_all_ones() {
        let mut clio = Clio::new(Revision::Blue);
        clio.reset();
        assert_eq!(clio.interrupt_mask(0), 0xFFFF_FFFF);
        assert_eq!(clio.interrupt_mask(1), 0xFFFF_FFFF);
        assert_eq!(clio.interrupt_enable(0), 0);

        // Enabling a source takes it out of the mask.
        clio.write(CLIO_ADDR + offsets::SET_INT0_ENABLE, 0x0000_0001);
        assert_eq!(clio.interrupt_enable(0), 0x0000_0001);
        assert_eq!(clio.interrupt_mask(0), 0xFFFF_FFFE);
    }

    #[test]
    fn leaves_the_registers_the_document_protects() {
        // The document marks these "(R)-> no change" (pages 22, 23, 26).
        let mut clio = clio();
        clio.write(CLIO_ADDR + offsets::VINT0, 0x40);
        clio.write(CLIO_ADDR + offsets::VINT1, 0x50);
        clio.write(CLIO_ADDR + offsets::HDELAY, 0x08);
        clio.write(CLIO_ADDR + offsets::HCNT, 0x100);
        clio.write(CLIO_ADDR + offsets::VCNT, 0x200);
        clio.write(CLIO_ADDR + offsets::CSYSBITS, 0x1234_0E00);

        clio.reset();

        assert_eq!(clio.vblank0_line(), 0x40);
        assert_eq!(clio.vblank1_line(), 0x50);
        assert_eq!(clio.hdelay(), 0x08);
        assert_eq!(clio.h_count(), 0x100);
        assert_eq!(clio.v_count(), 0x200);
        assert_eq!(clio.system_bits(), 0x1234_0E00);
    }
}
