// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0
//! Authority: Opera Hardware Addresses (1993-10-20), sections 1.0, 2.0–2.4;
//! ARM60 DS3553, sections 3.5, 4.7–4.9, 5 and 7; Brief 015;
//! CLEAN-ROOM.md, section 6.
//!
//! Project wiring, not a board schematic supplied by the corpus. CPU accesses
//! pass through memory::Bus, then reach shared RAM, CLIO or the DSP semaphore
//! and input ports. Byte reads are replicated across ARM data lanes. Aborts
//! reach the CPU; suppressed SWP writes have no device or abort-latch effects.
//! Each access completes before one board cycle; internal cycles advance the
//! same clock. There are no invented wait states or DMA arbitration delays.
//! Enabled control-port streams complete atomically after a MADAM write,
//! through OMA one-word exchanges, fitted RAM and CLIO PLYINT; no field timing
//! or production controller encoding is inferred.
//!
//! A cycle advances supplied timer pulses, supplied video counts, then any
//! attached literal-frame capture. CLIO's operational interrupt request drives
//! FIQ, sampled before the next instruction; IRQ is unconnected in production
//! hardware (Opera Hardware Specification, section 3.11, p.69). These choices
//! give deterministic ordering without claiming undocumented board clock ratios
//! or pin routing.
//! No clocks run by default: their periods must be supplied. Trace idle pauses
//! the CPU while advancing the board; run executes whole instructions and may
//! exceed its cycle budget by the final instruction. A stopped CPU stays stopped.
//!
//! Both profiles use exactly this hardware path; no hardware work is skipped,
//! retimed or scaled. Brief 051 adds a separate host cel rendering in Optimised.
//! `machine.picture` follows the MADAM video DMA stack and RAM VDL through
//! CLIO scanout/colour translation to completed woven RGB frames. Its optional
//! nominal clock source is explicitly approximate. Legacy caller-address literal
//! capture remains a separate diagnostic seam, never the front-end picture.
//! Frame capture reads caller-resolved pixel addresses into the existing literal
//! Framebuffer. This is host extraction, not a model of VDL/CLUT DMA or
//! interlace. The cel adapter writes paired RAM words through PPMP separately.
//! The caller supplies every capture pixel address,
//! capture period, format, height and initial pixel; none is inferred at reset.
//!
//! Authority: Opera Hardware Specification (1993-08-18), sections 2.3.1, 6.0–6.2.
//!
//! Five reset events share the running board. Held reset suppresses CPU bus
//! strobes, timer/video advancement and capture. Hardware release resets the
//! CPU into ROM overlaid at zero and applies the event's status-bit effects.
//! R/ROD reuse full chip resets; DR/SR/DIP preserve unrelated chip state.
//! RAM, ROM and literal pixels are host-retained, not guaranteed hardware
//! retention. Unknown initial RAM/MADAM latches are host-zero; raster groups
//! remain None. SPORT keeps one mode latch per VRAM set. Unsupported
//! protocols stop execution. Device has no error return, so unsupported trace
//! accesses fail by panic.

use std::num::NonZeroU32;

use crate::arm60::{self, Arm60};
use crate::clio::{self, Clio, Revision};
use crate::drive::Drive;
use crate::dsp::{semaphores::Participant, Dsp};
use crate::madam::fence_fifo::FenceFifo;
use crate::madam::player_bus::PlayerBus;
use crate::madam::{frame::Framebuffer, raster::Registers};
use crate::memory::{self, Access, Devices, MemoryMap, Outcome, Width};
use crate::profile::Profile;
use crate::slowbus::SlowBus;
use crate::sport;

mod cel;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResetKind {
    /// R: the physical PON/reset input, including manufacturing reset.
    Reset,
    /// ROD: an event from the hardware-enabled watchdog, not a software command.
    RollOverDoggie,
    /// DR: the falling edge of MADAM's DIAG-RESTART-BAR pin.
    DiagRestart,
    /// SR: a CLIO command executed from DRAM, VRAM or ROM, never CLIO code space.
    SoftReset,
    /// DIP: a CLIO SOFTRES command with CLRDIP set.
    DipirReset,
}

/// Logical bits, not a packed register: DIAGRESBIT resides in MADAM, the
/// other three in CLIO (Opera Hardware Addresses, sections 2.1 and 2.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResetStatus {
    pub ponbit: bool,
    pub rodbit: bool,
    pub diagresbit: bool,
    pub dipires: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResetPhase {
    WaitingForCpuCycle,
    Held,
    Released,
}

/// Section 6.1 says four "ticks" for ROD and four "MCLK" for DR.
/// Their equivalence is not specified; callers must keep the domains distinct.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResetClock {
    Tick,
    Mclk,
}

/// Section 6.1, "Silicon State During Reset". Clock frequencies and the
/// unnamed counter/timer exceptions marked TODO are deliberately not supplied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DuringReset {
    pub mclk_cycle_ticks: u8,
    pub cpu_strobes_ignored: bool,
    pub amy_reset: bool,
    pub only_v25m_active: bool,
    pub h_sync_active: bool,
    pub v_sync_active: bool,
    pub madam_h_clio_hv_counting: bool,
    pub counters_and_timers_counting: bool,
    pub refresh_active: bool,
    pub rom_overlay: bool,
    pub cpu_reset: bool,
    pub tmuxsel_running: bool,
}

/// Hardware release boundary, before the ROM performs initialization.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResetRelease {
    pub status: ResetStatus,
    /// None means unresolved, including section 6.1's DIP "WD???? [TODO]".
    pub watchdog_active: Option<bool>,
    pub dipir_logic_cleared: bool,
    pub rom_overlay: bool,
    pub cpu_reset: bool,
    pub first_instruction_address: u32,
    pub supervisor_mode: bool,
    pub interrupts_disabled: bool,
    pub madam_and_clio_operating: bool,
    pub io_non_harmful: bool,
    pub video_sync_stable: bool,
    /// Section 6.1.2: refresh is only "possibly functional" at release.
    pub refresh_active: Option<bool>,
    /// The post-release strobe delay is explicitly TODO in section 6.1.
    pub cpu_strobes_ignored: Option<bool>,
}

#[derive(Debug)]
pub struct ResetProcess {
    kind: ResetKind,
    status: ResetStatus,
    watchdog_active: Option<bool>,
    phase: ResetPhase,
    remaining: u8,
}

pub fn reset(kind: ResetKind, status: ResetStatus, watchdog_active: Option<bool>) -> ResetProcess {
    //! Authority: Opera Hardware Specification (1993-08-18), sections 6.1 and 6.1.1.
    //!
    //! Accept an already-decoded event, not a CPU instruction to assert a pin.
    //! The caller validates CLIO command origin and watchdog hardware enable.
    //! Prior status/watchdog state is explicit: no invented power-on defaults.
    ResetProcess {
        kind,
        status,
        watchdog_active,
        phase: match kind {
            ResetKind::Reset | ResetKind::RollOverDoggie => ResetPhase::Held,
            // SR/DIP are ORed with DR in MADAM, so use its CPU-cycle boundary
            // and four-MCLK pulse. A hung non-CPU function never reaches it.
            _ => ResetPhase::WaitingForCpuCycle,
        },
        // R is externally held; its minimum duration is not specified here.
        remaining: if kind == ResetKind::Reset { 0 } else { 4 },
    }
}

impl ResetProcess {
    pub fn phase(&self) -> ResetPhase {
        //! Authority: Opera Hardware Specification (1993-08-18), section 6.1.
        self.phase
    }

    pub fn cpu_cycle_end(&mut self) {
        //! Authority: Opera Hardware Specification (1993-08-18), section 6.1, DR/SR/DIP.
        if self.phase == ResetPhase::WaitingForCpuCycle {
            self.phase = ResetPhase::Held;
        }
    }

    pub fn advance(&mut self, clock: ResetClock, edges: u8) {
        //! Authority: Opera Hardware Specification (1993-08-18), section 6.1, ROD/DR.
        let required = match self.kind {
            ResetKind::Reset => return,
            ResetKind::RollOverDoggie => ResetClock::Tick,
            _ => ResetClock::Mclk,
        };
        if self.phase == ResetPhase::Held && clock == required {
            self.remaining = self.remaining.saturating_sub(edges);
        }
    }

    pub fn during_reset(&self) -> Option<DuringReset> {
        //! Authority: Opera Hardware Specification (1993-08-18), section 6.1, Silicon State During Reset.
        (self.phase == ResetPhase::Held).then_some(DuringReset {
            mclk_cycle_ticks: 2,
            cpu_strobes_ignored: true,
            amy_reset: true,
            only_v25m_active: true,
            h_sync_active: false,
            v_sync_active: false,
            madam_h_clio_hv_counting: false,
            // The exceptions list is TODO. Choose no additional running
            // counters; a completed specification or reset trace must settle it.
            counters_and_timers_counting: false,
            refresh_active: false,
            rom_overlay: true,
            cpu_reset: true,
            tmuxsel_running: true,
        })
    }

    pub fn release(&mut self) -> Option<ResetRelease> {
        //! Authority: Opera Hardware Specification (1993-08-18), sections 6.1–6.1.3.
        //!
        //! Caller supplies the clock-qualified trailing edge. No numeric
        //! propagation delay is invented for R. Preserve status until release,
        //! and leave ROM-owned clearing/initialization to the actual software.
        if self.phase != ResetPhase::Held || self.remaining != 0 {
            return None;
        }
        match self.kind {
            ResetKind::Reset | ResetKind::RollOverDoggie => {
                self.status = ResetStatus {
                    ponbit: self.kind == ResetKind::Reset,
                    rodbit: self.kind == ResetKind::RollOverDoggie,
                    diagresbit: false,
                    dipires: false,
                };
                self.watchdog_active = Some(false);
            }
            ResetKind::DiagRestart => self.status.diagresbit = true,
            ResetKind::SoftReset => {
                self.status.diagresbit = false;
                self.watchdog_active = Some(false);
            }
            ResetKind::DipirReset => {
                // The explicit DIP release paragraph preserves DIAGRESBIT,
                // despite DIP also following the SR path through MADAM.
                self.status.dipires = true;
                self.watchdog_active = None;
            }
        }
        self.phase = ResetPhase::Released;
        Some(ResetRelease {
            status: self.status,
            watchdog_active: self.watchdog_active,
            dipir_logic_cleared: self.kind == ResetKind::DipirReset,
            rom_overlay: true,
            cpu_reset: false,
            first_instruction_address: 0,
            supervisor_mode: true,
            interrupts_disabled: true,
            madam_and_clio_operating: true,
            io_non_harmful: true,
            video_sync_stable: false,
            refresh_active: None,
            cpu_strobes_ignored: None,
        })
    }
}

/// The trace harness contract; re-exported by retro3do_harness::Device.
pub trait Device {
    /// Read address-order bytes, using aligned word cycles where possible.
    fn read(&mut self, addr: u32, len: usize) -> Vec<u8>;
    /// Write address-order bytes through the bus.
    fn write(&mut self, addr: u32, bytes: &[u8]);
    /// Advance peripherals while the trace supplies no CPU memory access.
    fn idle(&mut self, cycles: u64);
}

/// Caller-supplied CPU-cycle divisors, not asserted hardware frequencies.
#[derive(Clone, Copy, Debug, Default)]
pub struct Timing {
    pub timer_period: Option<NonZeroU32>,
    pub video: Option<VideoTiming>,
}

#[derive(Clone, Copy, Debug)]
pub struct VideoTiming {
    pub period: NonZeroU32,
    pub counts_per_line: u32,
    pub lines_per_field: u32,
}

/// Host stop conditions. These are not additional hardware aborts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    ResetHeld,
    Cpu(&'static str),
    /// DSPP instruction decoder/executor refusal, not a CPU exception.
    Dsp(&'static str),
    /// A CD transaction needs a protocol value absent from the corpus.
    CdRom {
        offset: u32,
        reason: &'static str,
    },
    UnsupportedAccess {
        device: memory::Device,
        offset: u32,
    },
    /// Functional cel adapter refusal, not a hardware exception.
    Cel(&'static str),
    Picture(picture::Error),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Run {
    pub instructions: u64,
    pub cycles: u64,
    pub frames: u64,
    pub stopped: Option<Stop>,
}

/// MADAM latches and the functional single-engine cel adapter.
/// Reset initialization of the retained latches is unspecified; zero is host
/// initialization. Registers::default keeps its uninitialized groups as None.
pub struct Madam {
    revision: u32,
    words: [u32; 0x160 / 4],
    pub raster: Registers,
    cel_dma: [u32; 8],
    palette: [u16; 32],
    pub fence_fifo: FenceFifo,
    oma_stack: [u32; 128],
    /// Which MADAM registers the guest writes, by word offset, for a host
    /// reporting what a title asks the chip to do. Diagnostic only.
    pub write_hist: Box<[u32; 0x400]>,
    cel_next: Option<u32>,
    // Authority: Brief 051; CLEAN-ROOM.md §6. Host-only rendering state.
    internal_scale: Option<usize>,
    internal: Option<crate::madam::internal::Surface>,
    internal_target: Option<(u32, u32)>,
    internal_native: Vec<u16>,
    /// Host surfaces of the other framebuffers a title flips between, kept
    /// so a buffer on display still has its enhanced picture while the next
    /// is drawn. Authority: host presentation only (CLEAN-ROOM.md section 6,
    /// SCOPE.md two products); the documented machine is unchanged.
    internal_parked: Vec<crate::madam::internal::Parked>,
    /// The last SPORT page read, for pairing with the transfer that writes it.
    /// Authority: host presentation only (CLEAN-ROOM.md section 6, SCOPE.md
    /// two products); the documented machine is unchanged.
    internal_sport_read: Option<u32>,
    /// Recent byte offsets between a page SPORT read and the page it was then
    /// written to, most recent first: a title that draws offscreen and copies
    /// the result to the display shows a buffer that is a shifted copy of one
    /// the cels drew. Candidates only; the picture is checked against RAM.
    internal_sport_deltas: Vec<i64>,
    internal_error: Option<crate::madam::internal::Error>,
    // No reset values are specified for this stack; host initialization is zero.
    video_stack: [u32; 8],
    video_pointer_writes: u32,
    clut_control_written: bool,
    /// Bus time other requesters have taken that the CPU has not yet
    /// waited out, in ninths of a tick. MADAM generates the ARM clock and
    /// gives the CPU the bus only when no one else wants it.
    ///
    /// The cel engine: 44 ticks for each cel's control block and 25/9 of a
    /// tick for each rendered pixel. Each scan line: a refresh burst of 20
    /// ticks, and 18 for the start-of-line video transfer or 25 when a CLUT
    /// is loaded with it.
    ///
    /// Authority: Opera Hardware Specification (1993-08-18), section 3.5
    /// ("approximately 9 million rendered pixels per second"; once a render
    /// has started the CPU "just can't get any cycles"), section 3.18 p.91
    /// (priorities), section 3.20 (refresh: four cycles every horizontal
    /// period, 20 ticks), section 3.21 (MADAM to RAM cycle times) and the
    /// performance notes ("the normal 44" ticks per CCB processed).
    pub(crate) bus_hold_x9: u64,
    /// Ticks of video transfer on the scan line just processed.
    line_video_ticks: u8,
    /// A CPU command started or continued the cel list and the board has
    /// yet to run it.
    cel_pending: bool,
    // Opera Hardware Specification, section 3.15.5 (p.82): VDL bit 22
    // enables H-time SlipStream capture.
    vdl_slipstream_capture: bool,
    pub player_bus: PlayerBus,
    // MADAM+0x600-0x7FC: matrix stack, B0_B1 and the multiplier controls
    // (MathControlSet/Clear/Status/StartProcess). Opera Specification §3.16.1.
    math: [u32; 0x200 / 4],
    /// Host cel-span collection for the GPU renderer (brief 089). `None`
    /// collects nothing. Never read by emulated behaviour.
    pub cel_trace: Option<crate::madam::trace::Trace>,
    /// Host instrumentation; never read by emulated behaviour.
    pub counters: crate::counters::Madam,
}

impl Madam {
    fn new(revision: u32) -> Self {
        //! Authority: Opera Hardware Addresses, section 2.1, pp.8–13.
        assert!(matches!(
            revision,
            0x40 | 0x44 | 0x0101_0000 | 0x0101_0001 | 0x0102_0000 | 0x0102_1000 | 0x0102_2000
        ));
        Self {
            revision,
            words: [0; 0x160 / 4],
            raster: Registers::default(),
            cel_dma: [0; 8],
            palette: [0; 32],
            fence_fifo: FenceFifo::default(),
            oma_stack: [0; 128],
            write_hist: Box::new([0; 0x400]),
            cel_next: None,
            internal_scale: None,
            internal: None,
            internal_target: None,
            internal_native: Vec::new(),
            internal_parked: Vec::new(),
            internal_sport_read: None,
            internal_sport_deltas: Vec::new(),
            internal_error: None,
            video_stack: [0; 8],
            video_pointer_writes: 0,
            clut_control_written: false,
            bus_hold_x9: 0,
            line_video_ticks: 0,
            cel_pending: false,
            vdl_slipstream_capture: false,
            player_bus: PlayerBus::default(),
            math: [0; 0x200 / 4],
            cel_trace: None,
            counters: crate::counters::Madam::default(),
        }
    }

    fn reset(&mut self) {
        //! Authority: Opera Hardware Addresses, section 2.1, pp.9–15, (R) markers.
        reset::madam(self.revision, &mut self.words);
        // Fence FIFO: (R)-> no change (Opera Hardware Addresses, p.15).
        self.fence_fifo.reset();
        self.cel_next = None;
        self.clut_control_written = false;
        self.vdl_slipstream_capture = false;
        // Control-port stack reset values are unspecified. Full R/ROD chooses
        // fresh host-zero state and an empty chain; DR/SR/DIP retain it.
        self.player_bus = PlayerBus::default();
    }

    // Opera Specification §3.16.1 and Hardware Addresses pp.18–20.
    // Each of input, output and auxiliary storage has two four-word banks.
    fn math_index(&self, offset: u32) -> usize {
        let index = ((offset - 0x600) / 4) as usize;
        if (0x640..=0x69c).contains(&offset) && self.math[0x1f0 / 4] & 16 != 0 {
            index ^ 4
        } else {
            index
        }
    }

    fn start_math(&mut self, command: u32) {
        let green = self.revision >= 0x0102_0000;
        let input = self.math_index(0x640);
        let output = self.math_index(0x660);
        let control = self.math[0x1f0 / 4];
        self.math[0x1f0 / 4] ^= 16;
        let mut status = if green { (command & 15) << 4 } else { 0 };
        // Hardware Addresses p.19: Green 3 and Red 2 are "3x3 MAC with
        // divide and multiply". The stack table (p.18) puts N(MSB), N(LSB)
        // and N/Z in the three words after the output vector of the same
        // bank; operamath.h gives the result as {x*n/z, y*n/z, z} with a
        // 16.16 n. Reading: the 16.16 n sits in N(MSB), so the 64-bit
        // quotient N/z carries 32 fraction bits; its middle word is the
        // 16.16 N/Z, and x and y are multiplied by the whole quotient.
        let divide =
            (green && command == 3) || (!green && command == 2 && self.revision >= 0x0101_0000);
        // Opera Specification §3.16.1 calls the 4x4 result 32.32, and the
        // stack table (Hardware Addresses p.18) names OUTX..OUTW at 18h-1Bh
        // and OUTX*..OUTW* at 20h-23h without saying which bits each holds.
        // Reading: OUTX..OUTW hold the same 16.16 slice of the accumulator
        // as the 3x3 result; the starred words are left untouched. The
        // Portfolio matrix multiply reads only OUTX..OUTW after this command
        // and stores them as 16.16 (seen with BattleSport: identity rows
        // come back as 0001_0000h only under this reading).
        let size = if (green && command == 1) || (!green && command == 0) {
            4
        } else {
            3
        };
        if divide
            || size == 4
            || (green && command == 2)
            || (!green && command == 1 && self.revision >= 0x0101_0000)
        {
            let mut sums = [0i128; 4];
            for (row, sum) in sums.iter_mut().enumerate().take(size) {
                for col in 0..size {
                    *sum += i128::from(self.math[4 * row + col] as i32)
                        * i128::from(self.math[input + col] as i32);
                }
                *sum >>= 16;
            }
            if divide {
                let n = i128::from(
                    ((u64::from(self.math[output + 8]) << 32) | u64::from(self.math[output + 9]))
                        as i64,
                );
                if sums[2] == 0 {
                    // Green status bit 3, DivZero. The results of a divide
                    // by zero are not documented; x and y are left as the
                    // undivided products.
                    if green {
                        status |= 8;
                    }
                } else {
                    let quotient = n / sums[2];
                    self.math[output + 10] = (quotient >> 16) as u32;
                    sums[0] = (sums[0] * quotient) >> 32;
                    sums[1] = (sums[1] * quotient) >> 32;
                }
            }
            for (row, &sum) in sums.iter().enumerate().take(size) {
                let mut result = sum;
                if i32::try_from(result).is_err() {
                    status |= 4;
                    if green && control & (1 << 6) != 0 {
                        result = result.clamp(-i128::from(i32::MAX), i128::from(i32::MAX));
                    }
                }
                self.math[output + row] = result as u32;
            }
        }
        // Swap alone is Green 0; Red's is not settled ("SWAP??", p.19).
        else if !(green && command == 0) {
            self.counters.maths_unimplemented += 1;
        }
        // Functional completion. The corpus gives no operation tick count.
        self.math[0x1f8 / 4] = status;
    }

    #[doc(hidden)]
    pub fn read_register(&self, offset: u32) -> Option<u32> {
        self.read(offset)
    }

    fn read(&self, offset: u32) -> Option<u32> {
        //! Authority: Opera Hardware Addresses, section 2.1, pp.8–15,17.
        let offset = offset & !3;
        Some(match offset {
            0 => self.revision,
            0x580..=0x59c if offset & 3 == 0 => self.video_stack[(offset as usize - 0x580) / 4],
            4 if self.revision < 0x0102_0000 => 0, // Write-only.
            4 | 8 | 0xc | 0x24 | 0x28 | 0x40 | 0x110 | 0x120 | 0x130..=0x15c => {
                self.words[offset as usize / 4]
            }
            // PIP reads expose one halfword per CPU word address. The map
            // leaves the other data lanes unspecified; choose zero there.
            0x180..=0x1fc => u32::from(self.palette[(offset as usize - 0x180) / 4]),
            0x200..=0x27c => return self.fence_fifo.read(offset),
            0x400..=0x56c | 0x5c0..=0x5fc => self.oma_stack[(offset as usize - 0x400) / 4],
            0x5a0..=0x5bc => self.cel_dma[(offset as usize - 0x5a0) / 4],
            0x7f4 => self.math[0x1f0 / 4],
            0x600..=0x7fc => self.math[self.math_index(offset)],
            0x570 | 0x574 | 0x578 | 0x57c => return self.player_bus.read(offset),
            _ => return None,
        })
    }

    fn write(&mut self, offset: u32, value: u32) -> bool {
        //! Authority: Opera Hardware Addresses, section 2.1, pp.8–15,17.
        // Authority: Opera Hardware Addresses, DMA stack map, p.17.
        // Stack data occupies bus bits 23..2; 0x584 is CLUT video, not PPMP.
        let offset = offset & !3;
        if (0x580..=0x59c).contains(&offset) {
            self.video_stack[(offset as usize - 0x580) / 4] = value & 0x00ff_fffc;
            match offset {
                0x580 => self.clut_control_written = true,
                0x584 => self.clut_control_written = false,
                _ => {}
            }
            self.video_pointer_writes |= match offset {
                0x590 => 1 << 15,
                0x594 => 1 << 16,
                _ => 0,
            };
            return true;
        }
        match offset {
            0x180..=0x1bc => {
                // L then R: high halfword first, as in the patent's source
                // unpacker. A CPU PIP-port lane trace would confirm this order.
                let index = (offset as usize - 0x180) / 2;
                self.palette[index] = (value >> 16) as u16;
                self.palette[index + 1] = value as u16;
                return true;
            }
            0x200..=0x27c => return self.fence_fifo.write(offset, value),
            0x400..=0x56c => {
                let index = (offset as usize - 0x400) / 4;
                self.oma_stack[index] = value & 0x00ff_fffc;
                // Opera Hardware Specification, section 3.18.2 (p.95): CPU writes
                // to CurrentAddress (offset & 0xc == 0) or RemainingLength
                // (offset & 0xc == 4) on standard DMA channels zero the paired
                // NextAddress / NextLength slot (offset + 8).
                if offset & 0xc <= 4 {
                    self.oma_stack[index + 2] = 0;
                }
                return true;
            }
            0x5a0..=0x5bc => {
                self.cel_dma[(offset as usize - 0x5a0) / 4] = value & 0x00ff_fffc;
                return true;
            }
            0x5c0..=0x5fc => {
                self.oma_stack[(offset as usize - 0x400) / 4] = value & 0x00ff_fffc;
                return true;
            }
            0x600..=0x69c => {
                let index = self.math_index(offset);
                self.math[index] = value;
                return true;
            }
            0x7f0 => {
                self.math[(0x7f0 - 0x600) / 4] |= value;
                return true;
            }
            0x7f4 => {
                self.math[(0x7f0 - 0x600) / 4] &= !value;
                return true;
            }
            0x7f8 => return true, // Read-only status.
            0x7fc => {
                self.start_math(value);
                return true;
            }
            _ => (),
        }
        let value = match offset {
            0 => return true, // Documented diagnostic trigger has no chip effect.
            4 => match self.revision {
                0x40 => value & 0x1fff,
                0x44 => value & 0x002e_ffff,
                0x0101_0000 | 0x0101_0001 => value & 0x1e00,
                _ => value & 0xffff_1e7f,
            },
            8 if self.revision >= 0x0101_0000 => {
                let mask = match self.revision {
                    0x0101_0000 | 0x0101_0001 => 0x002b_e07f,
                    0x0102_2000 => 0x003b_e000,
                    _ => 0x002b_e000,
                };
                value & mask
            }
            0xc if self.revision >= 0x0101_0000 => value & 0x007f_ffff,
            0x24 => 0, // Same clear-on-successful-write choice as AbortBits.
            0x28 => (self.words[0x28 / 4] & (value | !1) & !0xc) | (value & 0xc),
            0x40 => value & if self.revision == 0x40 { 0xfff } else { 0x1fff },
            0x134 => value & crate::madam::cel::CLIP_MASK,
            0x110 | 0x120 | 0x130 | 0x138..=0x15c => value,
            0x570 | 0x574 | 0x578 | 0x57c => return self.player_bus.write(offset, value),
            _ => return false,
        };
        self.words[offset as usize / 4] = value;
        self.load_raster(offset);
        true
    }

    fn player_bus_enabled(&self) -> bool {
        //! Authority: Opera Hardware Addresses, §2.1, pp.8–10 (PLAYXEN).
        match self.revision {
            0x40 => self.words[1] & (1 << 8) != 0,
            0x44 => self.words[1] & (1 << 15) != 0,
            _ => self.words[2] & (1 << 15) != 0,
        }
    }
}

/// DMA accesses fitted RAM directly; CPU ROM overlay and CPU abort latches
/// do not route these accesses. The caller validates both complete spans.
struct PlayerRam<'a> {
    map: &'a MemoryMap,
    dram: &'a mut [u8],
    vram: &'a mut [u8],
    big_endian: bool,
}

impl PlayerRam<'_> {
    fn word(&mut self, address: u32) -> &mut [u8] {
        //! Authority: Opera Hardware Addresses, §2.0; Opera Specification, §3.19.
        let resolution = self.map.resolve(address).expect("validated DMA address");
        let bytes = match resolution.device {
            memory::Device::Dram => &mut self.dram,
            memory::Device::Vram => &mut self.vram,
            _ => unreachable!("DMA spans were validated as RAM"),
        };
        let offset = resolution.offset as usize;
        &mut bytes[offset..offset + 4]
    }
}

impl crate::oma::request::Memory for PlayerRam<'_> {
    fn read_word(&mut self, address: u32) -> u32 {
        //! Authority: Opera Hardware Specification, §§2.3.0.0,3.19.
        let big_endian = self.big_endian;
        decode(self.word(address).try_into().unwrap(), big_endian)
    }

    fn write_word(&mut self, address: u32, word: u32) {
        //! Authority: Opera Hardware Specification, §§2.3.0.0,3.19.
        let bytes = encode(word, self.big_endian);
        self.word(address).copy_from_slice(&bytes);
    }
}

pub struct Chips {
    pub clio: Clio,
    pub dsp: Dsp,
    /// The CLIO window's NOISE register (Hardware Addresses p.32, "Read
    /// the noise value"). The corpus does not say it is the DSPP's 0EAh
    /// generator, so it keeps its own state; see `dsp.rs`.
    clio_noise: crate::dsp::Noise,
    pub madam: Madam,
    /// The slow-bus windows: colour encoder, expansion, unique ID, NVRAM.
    pub slowbus: SlowBus,
    /// The VRAM sets' special-function mode latches.
    sport: sport::VramModes,
    /// Host instrumentation for the VRAM page engine; nothing emulated
    /// reads it.
    pub sport_counters: crate::counters::Sport,
    #[doc(hidden)]
    pub dram: Vec<u8>,
    vram: Vec<u8>,
    rom: Vec<u8>,
    big_endian: bool,
    rom_overlay: bool,
    stopped: Option<Stop>,
    /// The access in progress is the CPU's, so a cel command is run by
    /// the board in bus time and not at once.
    cel_timed: bool,
    xbus_denied: bool,
}

impl Chips {
    /// The VRAM array, for host diagnostics that diff it across steps.
    pub fn vram(&self) -> &[u8] {
        &self.vram
    }

    /// Host diagnostic: cel DMA stack, next CCB and engine status word.
    #[doc(hidden)]
    pub fn cel_state(&self) -> ([u32; 8], Option<u32>, u32) {
        (
            self.madam.cel_dma,
            self.madam.cel_next,
            self.madam.words[0x28 / 4],
        )
    }

    fn check_cd_rom(&mut self, offset: u32) {
        //! Authority: Panasonic FZ-1 Technical Guide (US), §4-3-3;
        //! Opera Hardware Addresses (1993-10-20), §2.4, pp.31–32.
        if self.clio.xbus_mut().take_denied() {
            self.xbus_denied = true;
        }
        if let Some(reason) = self.clio.xbus_mut().error() {
            self.stopped.get_or_insert(Stop::CdRom { offset, reason });
        }
    }

    fn unsupported(&mut self, device: memory::Device, offset: u32) {
        //! Authority: Brief 015, corpus-silent choices and limits.
        // Keep the first unsupported operation. Zero returned by a read is
        // only a host placeholder while the current CPU step unwinds.
        self.stopped
            .get_or_insert(Stop::UnsupportedAccess { device, offset });
    }

    /// Perform an SVF access (CBR reset, page read/write transfer, colour
    /// register load, or flash write) against the selected VRAM set.
    fn sport_access(&mut self, offset: u32, write: Option<u32>) -> bool {
        //! Authority: Opera Hardware Addresses (1993-10-20), section 2.3 (p.21);
        //! Opera Hardware Specification (1993-08-18), sections 2.3.4 (p.24),
        //! 3.1.1 and 3.1.1.1 (pp.32-33).
        let Some(selection) = sport::decode(offset) else {
            return false;
        };
        // Opera Hardware Specification, sections 2.4.1 (p.27), 3.1.1/3.1.1.1
        // (pp.32-33) and 3.15.5 (p.82); Opera Hardware Addresses, section 2.1
        // (pp.9-10): Video SC is gated by MCTL bit 14 (VSCTXEN, from VDL bit 21);
        // H-time SlipStream SC requires both MCTL bit 17 (SLIPXEN) and VDL bit 22.
        let mctl = self.madam.words[8 / 4];
        let video_sc = mctl & (1 << 14) != 0;
        let slipstream_sc = (mctl & (1 << 17) != 0) && self.madam.vdl_slipstream_capture;
        let sc_shutdown_complete = !video_sc && !slipstream_sc;
        let page_bytes = sport::PAGE_WORDS * 4;
        let vram_set_offset = usize::from(selection.set) * 0x10_0000;
        let page_byte_offset = vram_set_offset + usize::from(selection.page) * page_bytes;

        match selection.function {
            sport::Function::Cbr => {
                sport::cbr(&mut self.sport, &selection);
                self.sport_counters.cbr += 1;
                true
            }
            sport::Function::Colour => {
                if let Some(color) = write {
                    sport::write_color(&mut self.sport, &selection, color);
                    self.sport_counters.colour_loads += 1;
                }
                true
            }
            sport::Function::Transfer | sport::Function::FlashWrite => {
                if page_byte_offset + page_bytes > self.vram.len() {
                    if let Err(abort) = sport::check_shutdown(sc_shutdown_complete) {
                        self.madam.words[0x20 / 4] |= abort as u32;
                        self.sport_counters.refused += 1;
                    }
                    return true;
                }
                let mut page_words = [0u32; sport::PAGE_WORDS];
                for (dst, chunk) in page_words
                    .iter_mut()
                    .zip(self.vram[page_byte_offset..page_byte_offset + page_bytes].chunks_exact(4))
                {
                    *dst = decode(chunk.try_into().unwrap(), self.big_endian);
                }
                let result = match (selection.function, write) {
                    (sport::Function::Transfer, None) => sport::read_transfer(
                        &mut self.sport,
                        &selection,
                        &page_words,
                        sc_shutdown_complete,
                    ),
                    (sport::Function::Transfer, Some(mask)) => sport::write_transfer(
                        &self.sport,
                        &selection,
                        &mut page_words,
                        mask,
                        sc_shutdown_complete,
                    ),
                    (sport::Function::FlashWrite, Some(mask)) => sport::flash_write(
                        &self.sport,
                        &selection,
                        &mut page_words,
                        mask,
                        sc_shutdown_complete,
                    ),
                    // Corpus defines flash_write as a write transaction; ignore read.
                    (sport::Function::FlashWrite, None) => Ok(()),
                    _ => unreachable!(),
                };
                match (&result, selection.function) {
                    (Ok(()), sport::Function::FlashWrite) => self.sport_counters.flash_writes += 1,
                    (Ok(()), _) => self.sport_counters.transfers += 1,
                    (Err(_), _) => self.sport_counters.refused += 1,
                }
                match result {
                    Ok(()) => {
                        if selection.function == sport::Function::Transfer {
                            self.madam.note_sport_page(
                                memory::VRAM_ADDR + page_byte_offset as u32,
                                write,
                            );
                        }
                        if write.is_some() {
                            for (chunk, &word) in self.vram
                                [page_byte_offset..page_byte_offset + page_bytes]
                                .chunks_exact_mut(4)
                                .zip(page_words.iter())
                            {
                                chunk.copy_from_slice(&encode(word, self.big_endian));
                            }
                        }
                    }
                    Err(abort) => {
                        self.madam.words[0x20 / 4] |= abort as u32;
                    }
                }
                true
            }
        }
    }

    fn memory(&self, device: memory::Device) -> Option<&[u8]> {
        //! Authority: Opera Hardware Addresses, section 2.0; Brief 015, wiring.
        match device {
            memory::Device::Dram => Some(&self.dram),
            memory::Device::Vram => Some(&self.vram),
            memory::Device::Rom => Some(&self.rom),
            _ => None,
        }
    }
}

impl Devices for Chips {
    fn read(&mut self, device: memory::Device, offset: u32, width: Width) -> u32 {
        //! Authority: Opera Hardware Addresses, sections 1.0, 2.0, 2.1 and 2.4.
        if let Some(bytes) = self.memory(device) {
            return match width {
                Width::Byte => u32::from(bytes[offset as usize]),
                Width::Word => decode(
                    bytes[offset as usize..offset as usize + 4]
                        .try_into()
                        .unwrap(),
                    self.big_endian,
                ),
            };
        }
        match device {
            memory::Device::Clio if (0x380..0x3d0).contains(&offset) => {
                u32::from(self.dsp.fifo_status(((offset - 0x380) / 4) as usize))
            }
            memory::Device::Clio if offset == clio::offsets::SEMAPHORE => {
                self.dsp.semaphore().cpu_word()
            }
            memory::Device::Clio if offset == clio::offsets::DSPP_NOISE => {
                u32::from(self.clio_noise.read())
            }
            memory::Device::Clio if offset == clio::offsets::DSPP_PC => u32::from(self.dsp.pc()),
            memory::Device::Clio if offset == clio::offsets::DSPP_NR => u32::from(self.dsp.nrc()),
            memory::Device::Clio if offset == crate::dsp::offsets::CPU_CLOCK_RELOAD => {
                // Authority: Opera Hardware Addresses, section 2.4, p.34.
                // Invalid readback has no specified bus value; choose zero,
                // not the live 565 reset value. A bus trace would settle it.
                u32::from(self.dsp.reload_readback().unwrap_or(0))
            }
            memory::Device::Clio if (0x3800..=0x39fc).contains(&offset) => {
                // Authority: Opera Hardware Addresses, section 2.4, p.33.
                let address = 0x300 + ((offset - 0x3800) / 2) as u16;
                let first = self.dsp.read_eo(address);
                let second = self.dsp.read_eo(address + 1);
                if self.big_endian {
                    (u32::from(first) << 16) | u32::from(second)
                } else {
                    (u32::from(second) << 16) | u32::from(first)
                }
            }
            memory::Device::Clio if (0x3c00..=0x3ffc).contains(&offset) => {
                // Authority: Opera Hardware Addresses, section 2.4, p.34.
                u32::from(self.dsp.read_eo(0x300 + ((offset - 0x3c00) / 4) as u16))
            }
            memory::Device::Clio => {
                let value = self.clio.read(memory::CLIO_ADDR + offset);
                self.check_cd_rom(offset);
                value
            }
            memory::Device::Madam => {
                if let Some(value) = self.madam.read(offset) {
                    return value;
                }
                self.unsupported(device, offset);
                0
            }
            memory::Device::Sport => {
                // The corpus documents no read data for the SVF functions;
                // CBR and read transfers perform their side effects and return 0.
                if !self.sport_access(offset, None) {
                    self.unsupported(device, offset);
                }
                0
            }
            memory::Device::SlowBus | memory::Device::Nvram => {
                if device == memory::Device::Nvram {
                    self.slowbus.note_nvram_read();
                }
                self.slowbus.read(device, offset)
            }
            // Opera Hardware Addresses, section 2.7 (p.35): UNCLE is an optional
            // expansion cartridge (e.g. FMV WOODY); absent hardware does not
            // present bits 31:24 = 0x03 at UNCLEREV.
            memory::Device::Uncle => 0,
            _ => {
                self.unsupported(device, offset);
                0
            }
        }
    }

    fn write(&mut self, device: memory::Device, offset: u32, width: Width, value: u32) {
        //! Authority: Opera Hardware Addresses, sections 1.0, 2.0, 2.1 and 2.4.
        let bytes = match device {
            memory::Device::Dram => Some(&mut self.dram),
            memory::Device::Vram => Some(&mut self.vram),
            _ => None,
        };
        if let Some(bytes) = bytes {
            match width {
                Width::Byte => bytes[offset as usize] = value as u8,
                Width::Word => bytes[offset as usize..offset as usize + 4]
                    .copy_from_slice(&encode(value, self.big_endian)),
            }
            return;
        }
        match device {
            memory::Device::Clio => match offset {
                clio::offsets::FIFO_INIT => {
                    self.dsp.init_fifos(value);
                    self.clio.write(memory::CLIO_ADDR + offset, value);
                }
                clio::offsets::SEMAPHORE => {
                    self.dsp
                        .semaphore_mut()
                        .write(Participant::Cpu, value as u16);
                }
                clio::offsets::SEMAPHORE_ACK => {
                    self.dsp.semaphore_mut().acknowledge(Participant::Cpu);
                }
                // Authority: Opera Hardware Addresses, section 2.4, pp.33-34.
                0x1800..=0x1bfc => {
                    let address = ((offset - 0x1800) / 2) as u16;
                    let (first, second) = if self.big_endian {
                        ((value >> 16) as u16, value as u16)
                    } else {
                        (value as u16, (value >> 16) as u16)
                    };
                    self.dsp.write_code(address, first);
                    self.dsp.write_code(address + 1, second);
                }
                0x2000..=0x27fc => {
                    self.dsp
                        .write_code(((offset - 0x2000) / 4) as u16, value as u16);
                }
                0x3400..=0x35fc => self
                    .dsp
                    .write_external(0x80 + ((offset - 0x3400) / 4) as u16, value as u16),
                0x3000..=0x30fc => {
                    let address = 0x80 + ((offset - 0x3000) / 2) as u16;
                    let (first, second) = if self.big_endian {
                        ((value >> 16) as u16, value as u16)
                    } else {
                        (value as u16, (value >> 16) as u16)
                    };
                    self.dsp.write_external(address, first);
                    self.dsp.write_external(address + 1, second);
                }
                clio::offsets::DSPP_RESET0 | clio::offsets::DSPP_RESET1 => {
                    // Authority: Opera Hardware Addresses, section 2.4, p.33.
                    // Address selects pulse duration; written data is ignored.
                    self.dsp.tick_reset(offset == clio::offsets::DSPP_RESET1);
                    // Non-cyclic reset clears primary enable (patent pp.20–21).
                    let control = self.clio.dspp_gw() & !1;
                    self.clio
                        .write(memory::CLIO_ADDR + clio::offsets::DSPP_GW, control);
                }
                _ => {
                    self.clio.write(memory::CLIO_ADDR + offset, value);
                    self.check_cd_rom(offset);
                }
            },
            memory::Device::Madam => {
                if let Some(slot) = self.madam.write_hist.get_mut((offset / 4) as usize) {
                    *slot = slot.saturating_add(1);
                }
                if (0x400..=0x53c).contains(&offset) {
                    let channel = ((offset - 0x400) / 16) as usize;
                    if channel < 13 || (16..20).contains(&channel) {
                        self.dsp.rearm_dma(channel);
                    }
                }
                if (0x100..=0x10c).contains(&offset) {
                    if let Err(reason) = self.cel_command(offset) {
                        self.stopped.get_or_insert(Stop::Cel(reason));
                    }
                } else if !self.madam.write(offset, value) {
                    self.unsupported(device, offset);
                }
            }
            memory::Device::Sport => {
                if !self.sport_access(offset, Some(value)) {
                    self.unsupported(device, offset);
                }
            }
            memory::Device::SlowBus | memory::Device::Nvram => {
                self.slowbus.write(device, offset, value);
            }
            memory::Device::Uncle => {}
            _ => self.unsupported(device, offset),
        }
    }
}

fn decode(bytes: [u8; 4], big_endian: bool) -> u32 {
    //! Authority: ARM60 DS3553, section 4.7.3; Brief 015, bus adapter.
    if big_endian {
        u32::from_be_bytes(bytes)
    } else {
        u32::from_le_bytes(bytes)
    }
}

fn encode(word: u32, big_endian: bool) -> [u8; 4] {
    //! Authority: ARM60 DS3553, section 4.7.3; Brief 015, bus adapter.
    if big_endian {
        word.to_be_bytes()
    } else {
        word.to_le_bytes()
    }
}

pub mod picture {
    //! Machine-owned VDL, DMA-channel and resolved-frame join.
    //! Authority: Opera Hardware Specification (1993-08-18), sections 2.2, 2.5,
    //! 3.2.3–3.2.4, 3.5.3–3.5.4, 3.15.1–3.15.6, 3.18.1 and 4.0;
    //! Opera Hardware Addresses (1993-10-20), DMA stack map p.17, section 2.4;
    //! US 5,502,462, columns 17–18, Table II and Figure 3.
    //!
    //! Functional SPORT delivery, without invented CPU accesses or arbitration.
    //! The nominal clock uses 24.5454 MHz / 12.5 MHz and 1560 vicks per H.
    //! Approximate AMY V sync on H boundaries at alternating 262/263 line
    //! intervals. CLIO reloads V to four independently. GenLock and the
    //! half-line phase are outside this whole-line approximation. No boxed
    //! old 1592/1593 decode is asserted as current silicon timing.
    //!
    //! Publish only fully fetched, two-field woven pictures, routing
    //! scanout PENs through CLIO's CLUT/bypass, CVBS transparency and
    //! positional interpolator (`clio::interpolator`). External SlipStream
    //! overlay, PAL/S640 and random bypass stop explicitly.

    use super::{decode, Madam};
    use crate::clio::{interpolator, scanout, Clio};
    use crate::enhance::{present::Frame, resolution::OutputMode};
    use crate::memory::{Device, MemoryMap};
    use crate::oma::{
        channels::Requester,
        request::{self, Channel, Direction, InterruptMode, Memory},
    };

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum Error {
        Scanout(scanout::Error),
        SourceAddress(u32),
        PaletteBoundary,
        UninitializedPointers,
        UnsupportedDisplay(u32),
        MixedWidth,
    }

    pub(super) struct Ram<'a> {
        map: &'a MemoryMap,
        vram: &'a [u8],
        big_endian: bool,
        error: Option<Error>,
    }

    impl Memory for Ram<'_> {
        fn read_word(&mut self, address: u32) -> u32 {
            //! Authority: Opera Hardware Specification, sections 3.2, 3.15.5, 4.0.
            let bytes = self.map.resolve(address).and_then(|at| {
                (address & 3 == 0 && at.device == Device::Vram)
                    .then(|| self.vram.get(at.offset as usize..at.offset as usize + 4))
                    .flatten()
            });
            match bytes {
                Some(bytes) => decode(bytes.try_into().unwrap(), self.big_endian),
                None => {
                    // Invalid DMA source behaviour is unspecified. Record a host
                    // stop; this placeholder can never become a published frame.
                    self.error.get_or_insert(Error::SourceAddress(address));
                    0
                }
            }
        }

        fn write_word(&mut self, _: u32, _: u32) {
            //! Authority: Opera Hardware Specification, sections 3.2, 3.15.5.
            unreachable!("video/CLUT fetch never writes RAM")
        }
    }

    #[derive(Default)]
    struct Words(Vec<u32>);

    impl request::Device for Words {
        fn read_word(&mut self) -> u32 {
            //! Authority: Opera Hardware Specification, section 3.18.1.
            unreachable!("CLUT DMA direction is from RAM")
        }
        fn write_word(&mut self, word: u32) {
            //! Authority: Opera Hardware Specification, section 3.18.1.
            self.0.push(word);
        }
        fn fifo_words(&self) -> usize {
            //! Authority: Opera Hardware Specification, section 3.18.1 (no CLUT FIFO).
            0
        }
    }

    struct Palette {
        header: [u32; 4],
        commands: Vec<u32>,
    }

    struct Resolved {
        mode: OutputMode,
        height: usize,
        pixels: Vec<[u8; 3]>,
    }

    impl Resolved {
        fn publish_into(&self, slot: &mut Option<Self>) {
            let dest = slot.get_or_insert_with(|| Self {
                mode: self.mode,
                height: self.height,
                pixels: Vec::new(),
            });
            dest.mode = self.mode;
            dest.height = self.height;
            dest.pixels.clone_from(&self.pixels);
        }
    }

    struct LineInputs {
        mode: OutputMode,
        display: u32,
        clut: [[u8; 66]; 3],
        pens: Vec<scanout::Pixels>,
    }

    // Source halfwords and resolved display control for each visible line.
    type FieldLayout = Vec<Option<([u32; 2], u32)>>;

    /// Host reconstruction for 240-line pictures scanned by both field parities.
    /// Opera §§3.5.3–3.5.4 allow true interlace with two separate 240-line buffers.
    #[derive(Default)]
    struct FieldPresentation {
        field_number: u64,
        last_published: Option<(u64, usize)>,
        has_480: [bool; 2],
        layouts: [FieldLayout; 2],
        repeated: Vec<FieldLayout>,
        corrected: Vec<[u8; 3]>,
        from_internal: bool,
        repeats_native_rows: bool,
    }

    impl FieldPresentation {
        fn begin(&mut self, parity: usize) {
            self.field_number = self.field_number.wrapping_add(1);
            self.has_480[parity] = false;
            self.layouts[parity].resize(240, None);
            self.layouts[parity].fill(None);
        }

        fn publish(&mut self, frame: &Resolved, parity: usize, internal: bool) {
            let previous = self.last_published.replace((self.field_number, parity));
            self.from_internal = internal;
            self.repeats_native_rows = false;
            self.corrected.clear();
            if self.has_480 != [false; 2]
                || frame.mode.vdl_480res
                || frame.mode.vdl_640sc
                || previous
                    .is_some_and(|last| last != (self.field_number.wrapping_sub(1), parity ^ 1))
            {
                self.repeated.clear();
                return;
            }

            // A layout used by both parities supplies one 240-line picture.
            // Remember two such layouts so flipping between draw buffers works
            // even when the game changes buffers on consecutive fields.
            let current = &self.layouts[parity];
            let opposite = &self.layouts[parity ^ 1];
            if current == opposite {
                // The documented two-buffer 480-line mode disables vertical
                // interpolation, possibly for only part of the picture.
                // Remember shared layouts only while every active row enables it.
                if !self.repeated.contains(current)
                    && current
                        .iter()
                        .flatten()
                        .all(|&(_, display)| interpolator::vertical_interpolation_enabled(display))
                {
                    if self.repeated.len() == 2 {
                        self.repeated.remove(0);
                    }
                    self.repeated.push(current.clone());
                }
            } else if !self.repeated.contains(current) || !self.repeated.contains(opposite) {
                return;
            }

            self.repeats_native_rows =
                !internal && frame.height == 480 && self.repeated.contains(current);

            // Internally rasterised cels contribute several rows per field line.
            let block = usize::from(frame.mode.width) * (frame.height / 480);
            let pairs = frame.pixels.chunks_exact(2 * block);
            if pairs.clone().all(|rows| rows[..block] == rows[block..]) {
                return;
            }
            self.corrected.reserve(frame.pixels.len());
            for rows in pairs {
                let current = &rows[parity * block..(parity + 1) * block];
                self.corrected.extend_from_slice(current);
                self.corrected.extend_from_slice(current);
            }
        }
    }

    /// How much of a published host picture came from a host surface, for
    /// judging whether the enhancement added anything.
    ///
    /// Authority: host presentation only (CLEAN-ROOM.md section 6, SCOPE.md
    /// two products); the documented machine is unchanged.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct InternalCoverage {
        /// Native pixels of the picture taken from a host surface.
        pub covered: u64,
        /// Native pixels in the picture.
        pub total: u64,
        /// Host samples that differ from the native pixel they stand in for:
        /// the detail the surface added.
        pub detailed: u64,
        /// Host samples in the picture.
        pub samples: u64,
    }

    impl InternalCoverage {
        fn sum(rows: &[[u32; 2]; 480], width: usize, scale: usize) -> Self {
            Self {
                covered: rows.iter().map(|row| u64::from(row[0])).sum(),
                total: (rows.len() * width) as u64,
                detailed: rows.iter().map(|row| u64::from(row[1])).sum(),
                samples: (rows.len() * width * scale * scale) as u64,
            }
        }
    }

    pub(super) struct Picture {
        scan: scanout::Scanout,
        pen_line: Vec<scanout::Pixels>,
        line_inputs: Box<[Option<LineInputs>]>,
        /// Host presentation choice, not hardware state: resolve colours
        /// with the display interpolators held off, so each framebuffer
        /// pixel keeps a hard edge. The stored control word is untouched.
        crisp: bool,
        field_presentation: FieldPresentation,
        control: u32,
        display: u32,
        pointers: u32,
        wait: u16,
        delayed: Option<Palette>,
        working: Option<Resolved>,
        published: Option<Resolved>,
        internal_working: Option<Resolved>,
        internal_published: Option<Resolved>,
        internal_rows: [bool; 480],
        internal_fetched_rows: [bool; 480],
        /// Per row: native pixels taken from a host surface, and the host
        /// samples among them that differ from the native pixel they stand in for.
        internal_row_stats: [[u32; 2]; 480],
        /// What the published host picture drew from a host surface.
        pub(super) internal_coverage: Option<InternalCoverage>,
        /// Some scanned pixel differed from every host surface this field.
        internal_stale: bool,
        pub(super) rows: [bool; 480],
        fetched_rows: [bool; 480],
        pub(super) frames: u64,
        pub(super) presentations: u64,
        clock_phase: u32,
        lines_until_vsync: u16,
        /// This line's refresh burst has not yet been requested.
        refresh_due: bool,
        long_field: bool,
        pub(super) field: u8,
        failed: bool,
    }

    impl Picture {
        pub(super) fn new(field: u8) -> Self {
            //! Authority: Opera Hardware Specification, sections 2.5, 3.15.5–3.15.6.
            // Power-on display settings are unspecified. Zero host latches, with
            // DMA disabled and pointer validity tracked separately; no default CLUT.
            let mut field_presentation = FieldPresentation::default();
            field_presentation.begin(usize::from(field & 1 == 0));
            Self {
                scan: scanout::Scanout::new(field, 0, 0, 0).unwrap(),
                pen_line: Vec::new(),
                line_inputs: (0..480).map(|_| None).collect(),
                crisp: false,
                field_presentation,
                control: 0,
                display: 0,
                pointers: 0,
                wait: 0,
                delayed: None,
                working: None,
                published: None,
                internal_working: None,
                internal_published: None,
                internal_rows: [false; 480],
                internal_fetched_rows: [false; 480],
                internal_row_stats: [[0; 2]; 480],
                internal_coverage: None,
                internal_stale: false,
                rows: [false; 480],
                fetched_rows: [false; 480],
                frames: 0,
                presentations: 0,
                clock_phase: 0,
                lines_until_vsync: 262 + u16::from(field & 1),
                refresh_due: true,
                long_field: field & 1 != 0,
                field,
                failed: false,
            }
        }

        pub(super) fn source_pointers(&self) -> [u32; 2] {
            self.scan.source_pointers()
        }

        pub(super) fn frame(&self) -> Option<Frame<'_>> {
            //! Authority: Opera Hardware Specification, section 3.2.4, item 10.
            let frame = self.published.as_ref()?;
            Some(Frame {
                mode: frame.mode,
                height: frame.height,
                pixels: &frame.pixels,
            })
        }

        pub(super) fn reset(&mut self, field: u8) {
            let frames = self.frames;
            *self = Self::new(field);
            self.frames = frames;
        }

        pub(super) fn presentation_frame(&self, has_internal: bool) -> Option<Frame<'_>> {
            let internal = has_internal.then(|| self.internal_frame()).flatten();
            let mut frame = internal.or_else(|| self.frame())?;
            let host = &self.field_presentation;
            if host.from_internal == internal.is_some() && !host.corrected.is_empty() {
                frame.pixels = &host.corrected;
            }
            Some(frame)
        }

        pub(super) fn presentation_repeats_native_rows(&self) -> bool {
            self.field_presentation.repeats_native_rows
        }

        pub(super) fn set_crisp(&mut self, crisp: bool) {
            //! Authority: CLEAN-ROOM.md §6 (host presentation choice).
            if self.crisp != crisp {
                self.crisp = crisp;
                self.line_inputs.iter_mut().for_each(|line| *line = None);
            }
        }

        /// The control word colour resolution runs under.
        fn resolve_display(&self) -> u32 {
            if self.crisp {
                interpolator::without_interpolation(self.display)
            } else {
                self.display
            }
        }

        pub(super) fn clear_internal(&mut self) {
            //! Authority: Brief 051; CLEAN-ROOM.md §6 (host image lifetime).
            self.internal_working = None;
            self.internal_published = None;
            self.internal_rows.fill(false);
            self.internal_fetched_rows.fill(false);
            self.internal_row_stats.fill([0; 2]);
            self.internal_coverage = None;
        }

        pub(super) fn internal_frame(&self) -> Option<Frame<'_>> {
            //! Authority: Brief 051; CLEAN-ROOM.md §6 (extra host image).
            let frame = self.internal_published.as_ref()?;
            Some(Frame {
                mode: frame.mode,
                height: frame.height,
                pixels: &frame.pixels,
            })
        }

        fn internal_line(
            &mut self,
            row: usize,
            pointers: [u32; 2],
            native: &[scanout::Pixels],
            clio: &Clio,
            madam: &Madam,
        ) -> Result<(), crate::madam::internal::Error> {
            //! Authority: Brief 051; CLEAN-ROOM.md §6; Opera Hardware
            //! Specification, §§3.5.3–3.5.4,3.15.2–3.15.5 (existing CLUT path).
            use crate::madam::internal::Error;
            // The title may be scanning out a buffer other than the one its
            // cels now draw into, and its cels may cover only a window of it:
            // take the host surface that covers most of this line, the
            // drawing one first, and leave the rest of the line native.
            let candidates = madam.internal_candidates();
            let Some(first) = candidates.first() else {
                return Err(Error::Source("no internal surface"));
            };
            let scale = first.surface.scale();
            // A scanned buffer may also be a SPORT copy of one the cels drew,
            // so each surface is tried where it was drawn and where it was
            // copied. CPU/SPORT writes and other producers are native inputs:
            // a pixel whose recorded words differ from what is scanned is
            // stale and never stands in for it, so no change made after the
            // cels is hidden; it stays native. Of the surfaces, the one with
            // most fresh pixels on this line wins, the drawing one first.
            let mut best: Option<(crate::madam::internal::View<'_>, Vec<Option<_>>, usize)> = None;
            for view in candidates {
                let (Some(previous), Some(current)) = (
                    view.spots(pointers[0], native.len()),
                    view.spots(pointers[1], native.len()),
                ) else {
                    continue;
                };
                let logical_width = view.surface.width() / scale;
                let mut changed = false;
                let placed: Vec<_> = previous
                    .into_iter()
                    .zip(current)
                    .zip(native)
                    .map(|((previous, current), words)| {
                        let (previous, current) = (previous?, current?);
                        let fresh = view.native[current.1 * logical_width + current.0]
                            == words.current
                            && view.native[previous.1 * logical_width + previous.0]
                                == words.previous;
                        changed |= !fresh;
                        fresh.then_some((previous, current))
                    })
                    .collect();
                let covered = placed.iter().flatten().count();
                self.internal_stale |= changed;
                if covered > best.as_ref().map_or(0, |(_, _, most)| *most) {
                    best = Some((view, placed, covered));
                }
            }
            let covering = best.as_ref().map(|(view, placed, _)| (view, placed));
            let width = native.len().checked_mul(scale).ok_or(Error::Dimensions)?;
            let height = 480usize.checked_mul(scale).ok_or(Error::Dimensions)?;
            let mode = OutputMode {
                width: u16::try_from(width).map_err(|_| Error::Dimensions)?,
                ..self.scan.mode()
            };
            if self
                .internal_working
                .as_ref()
                .is_some_and(|f| f.mode != mode || f.height != height)
            {
                self.clear_internal();
            }
            if self.internal_working.is_none() {
                let count = width
                    .checked_mul(height)
                    .filter(|&n| n <= 16_777_216)
                    .ok_or(Error::Dimensions)?;
                let mut pixels = Vec::new();
                pixels
                    .try_reserve_exact(count)
                    .map_err(|_| Error::Allocation)?;
                pixels.resize(count, [0; 3]);
                self.internal_working = Some(Resolved {
                    mode,
                    height,
                    pixels,
                });
            }
            let resolve_display = self.resolve_display();
            let frame = self.internal_working.as_mut().unwrap();
            let mut samples = vec![scanout::Pixels::default(); width];
            let mut differing = 0u32;
            for dy in 0..scale {
                for (x, sample) in samples.iter_mut().enumerate() {
                    let words = native[x / scale];
                    *sample = match covering.and_then(|(view, placed)| {
                        placed[x / scale].map(|spot| (view.surface, spot))
                    }) {
                        Some((surface, ((px, py), (cx, cy)))) => {
                            let at = |sx: usize, sy: usize| {
                                (sy * scale + dy) * surface.width() + sx * scale + x % scale
                            };
                            scanout::Pixels {
                                previous: surface.pixels()[at(px, py)],
                                current: surface.pixels()[at(cx, cy)],
                            }
                        }
                        // Outside the cels' window the native words stand.
                        None => words,
                    };
                    differing += u32::from(*sample != words);
                }
                let start = (row * scale + dy) * width;
                interpolator::interpolate_line(
                    clio,
                    resolve_display,
                    &samples,
                    &mut frame.pixels[start..start + width],
                )
                .map_err(|_| Error::Source("internal display colour resolution unsupported"))?;
            }
            self.internal_rows[row] = true;
            self.internal_fetched_rows[row] = covering.is_some();
            self.internal_row_stats[row] = [
                covering.map_or(0, |(_, placed)| placed.iter().flatten().count() as u32),
                differing,
            ];
            if row >= 478 && self.internal_rows.iter().all(|&ready| ready) {
                if self.internal_fetched_rows.iter().any(|&fetched| fetched) {
                    frame.publish_into(&mut self.internal_published);
                    self.internal_coverage = Some(InternalCoverage::sum(
                        &self.internal_row_stats,
                        native.len(),
                        scale,
                    ));
                } else {
                    // Nothing the picture shows is in any host surface.
                    return Err(Error::Source(if self.internal_stale {
                        "framebuffer changed after internal rendering"
                    } else {
                        "previous scanout outside internal target"
                    }));
                }
            }
            Ok(())
        }

        fn disabled_line_rgb(&self, clio: &Clio) -> [u8; 3] {
            //! Authority: Opera Hardware Specification (1993-08-18),
            //! §§3.15.1–3.15.2 (CLUT background register) and §3.15.9
            //! (Force Null AMY control, display control bit 28 forces blank).
            if self.display & (1 << 28) != 0 {
                [0, 0, 0]
            } else {
                clio.translate_pen(
                    0,
                    crate::clio::ClutBank::Current,
                    crate::clio::BlueLsb::Zero,
                    crate::clio::TransparencyControl::from_display_control(self.display),
                )
                .rgb
            }
        }

        fn internal_disabled_line(
            &mut self,
            row: usize,
            native_width: usize,
            fill: [u8; 3],
            madam: &Madam,
        ) -> Result<(), crate::madam::internal::Error> {
            use crate::madam::internal::Error;
            let surface = madam
                .internal_views()
                .next()
                .ok_or(Error::Source("no internal surface"))?
                .surface;
            let scale = surface.scale();
            let width = native_width.checked_mul(scale).ok_or(Error::Dimensions)?;
            let height = 480usize.checked_mul(scale).ok_or(Error::Dimensions)?;
            let mode = OutputMode {
                width: u16::try_from(width).map_err(|_| Error::Dimensions)?,
                ..self.scan.mode()
            };
            if self
                .internal_working
                .as_ref()
                .is_some_and(|f| f.mode != mode || f.height != height)
            {
                self.clear_internal();
            }
            if self.internal_working.is_none() {
                let count = width
                    .checked_mul(height)
                    .filter(|&n| n <= 16_777_216)
                    .ok_or(Error::Dimensions)?;
                let mut pixels = Vec::new();
                pixels
                    .try_reserve_exact(count)
                    .map_err(|_| Error::Allocation)?;
                pixels.resize(count, [0; 3]);
                self.internal_working = Some(Resolved {
                    mode,
                    height,
                    pixels,
                });
            }
            let frame = self.internal_working.as_mut().unwrap();
            for dy in 0..scale {
                let start = (row * scale + dy) * width;
                frame.pixels[start..start + width].fill(fill);
            }
            self.internal_rows[row] = true;
            self.internal_fetched_rows[row] = false;
            self.internal_row_stats[row] = [0; 2];
            if row >= 478
                && self.internal_rows.iter().all(|&ready| ready)
                && self.internal_fetched_rows.iter().any(|&fetched| fetched)
            {
                frame.publish_into(&mut self.internal_published);
                self.internal_coverage = Some(InternalCoverage::sum(
                    &self.internal_row_stats,
                    native_width,
                    scale,
                ));
            }
            Ok(())
        }

        #[inline]
        pub(super) fn tick(
            &mut self,
            map: &MemoryMap,
            clio: &mut Clio,
            madam: &mut Madam,
            vram: &[u8],
            big_endian: bool,
        ) -> Result<(), Error> {
            //! Authority: Opera Hardware Specification, sections 2.2, 2.2.1, 2.5, 3.2.4.
            if self.failed {
                return Ok(());
            }
            // 24_545_400 / 12_500_000 is always 1 or 2 HCOUNT ticks per CPU cycle.
            self.clock_phase += 24_545_400;
            let ticks = if self.clock_phase >= 25_000_000 {
                self.clock_phase -= 25_000_000;
                2
            } else {
                self.clock_phase -= 12_500_000;
                1
            };
            // Fast path: 794 of 795 cycles stay strictly below HCOUNT 1560.
            if clio.advance_video_subline(ticks) {
                if self.refresh_due && clio.h_count() >= 640 {
                    self.refresh(madam);
                }
                return Ok(());
            }
            self.tick_slow(ticks, map, clio, madam, vram, big_endian)
        }

        /// `tick` for `cycles` CPU cycles at once: the same clock phase and
        /// the same total of HCOUNT ticks, delivered as one span.
        ///
        /// Authority: host scheduling for overclock modes only (CLEAN-ROOM.md
        /// section 6); not the documented machine.
        pub(super) fn tick_cycles(
            &mut self,
            cycles: u32,
            map: &MemoryMap,
            clio: &mut Clio,
            madam: &mut Madam,
            vram: &[u8],
            big_endian: bool,
        ) -> Result<(), Error> {
            if self.failed {
                return Ok(());
            }
            // One cycle is 24_545_400 / 12_500_000 ticks; the phase is the
            // remainder, as `tick` keeps it.
            let total = u64::from(self.clock_phase) + u64::from(cycles) * 24_545_400;
            let ticks = (total / 12_500_000) as u32;
            self.clock_phase = (total % 12_500_000) as _;
            if clio.advance_video_subline(ticks) {
                if self.refresh_due && clio.h_count() >= 640 {
                    self.refresh(madam);
                }
                return Ok(());
            }
            self.tick_slow(ticks, map, clio, madam, vram, big_endian)
        }

        #[cold]
        fn tick_slow(
            &mut self,
            mut ticks: u32,
            map: &MemoryMap,
            clio: &mut Clio,
            madam: &mut Madam,
            vram: &[u8],
            big_endian: bool,
        ) -> Result<(), Error> {
            // The beam is quiet until HCOUNT reaches 1560, where one tick both
            // completes the count and processes the line. Advance whole quiet
            // spans at once rather than one MCLK tick at a time; the sequence
            // of counter states and line events is unchanged.
            while ticks != 0 {
                if clio.h_count() < 1560 {
                    let step = ticks.min(1560 - clio.h_count());
                    clio.advance_video(step);
                    ticks -= step;
                } else {
                    clio.advance_video(1);
                    ticks -= 1;
                }
                if self.refresh_due && clio.h_count() >= 640 {
                    self.refresh(madam);
                }
                if clio.h_count() < 1560 {
                    continue;
                }
                self.refresh_due = true;
                self.lines_until_vsync -= 1;
                let vsync = self.lines_until_vsync == 0;
                if vsync {
                    self.long_field = !self.long_field;
                    self.lines_until_vsync = 262 + u16::from(self.long_field);
                }
                let mut ram = Ram {
                    map,
                    vram,
                    big_endian,
                    error: None,
                };
                let ending = (clio.v_count() & 0x7ff) as u16;
                if let Err(error) = self.line_end(ending, clio, madam, &mut ram) {
                    self.failed = true;
                    return Err(error);
                }
                let parity = clio.v_count() & 0x800;
                clio.sync_video(true, vsync);
                if clio.v_count() & 0x800 != parity {
                    self.next_field();
                }
                let line = (clio.v_count() & 0x7ff) as u16;
                let mut ram = Ram {
                    map,
                    vram,
                    big_endian,
                    error: None,
                };
                if let Err(error) = self.line(line, clio, madam, &mut ram) {
                    self.failed = true;
                    return Err(error);
                }
                // Opera Hardware Specification, section 3.21.
                let video = u64::from(std::mem::take(&mut madam.line_video_ticks));
                madam.bus_hold_x9 += video * 9;
            }
            Ok(())
        }

        /// The line's burst of four refresh cycles, 20 ticks.
        ///
        /// Authority: Opera Hardware Specification, section 3.20, p.102:
        /// "Refresh requests should now happen at the middle of the visible
        /// screen. Use H count of 640 to start the request process"; section
        /// 3.21, p.103 (burst of 4 = 20 ticks).
        #[cold]
        fn refresh(&mut self, madam: &mut Madam) {
            self.refresh_due = false;
            madam.bus_hold_x9 += 20 * 9;
        }

        fn next_field(&mut self) {
            self.scan.vertical_interval();
            self.field = (self.field + 1) & 3;
            self.field_presentation
                .begin(usize::from(self.field & 1 == 0));
        }

        fn request(
            requester: Requester,
            madam: &mut Madam,
            ram: &mut Ram<'_>,
        ) -> Result<Vec<u32>, Error> {
            //! Authority: Opera Hardware Specification, section 3.18.1;
            //! Opera Hardware Addresses, DMA stack map p.17.
            let slots = std::array::from_fn(|i| madam.video_stack[i] >> 2);
            let mut channel =
                Channel::new(requester, 0, slots, InterruptMode::EndOfLength).unwrap();
            let mut words = Words::default();
            channel
                .request(Direction::FromRam, ram, &mut words)
                .unwrap();
            for (to, from) in madam.video_stack.iter_mut().zip(channel.slots()) {
                *to = from << 2;
            }
            ram.error.map_or(Ok(words.0), Err)
        }

        fn palette(
            &mut self,
            clio: &mut Clio,
            madam: &mut Madam,
            ram: &mut Ram<'_>,
        ) -> Result<Palette, Error> {
            //! Authority: Opera Hardware Specification, sections 3.15.5–3.15.6;
            //! US 5,502,462, columns 17–18, Table II.
            // Register 1 is the next CLUT address (including the first forced load);
            // a CPU write to register 0 (0x580) redirects the next load to the
            // newly written VDL (e.g. Portfolio Graphics Folio replacing the BIOS VDL).
            let base = if madam.clut_control_written || madam.video_stack[1] == 0 {
                madam.clut_control_written = false;
                madam.video_stack[0]
            } else {
                madam.video_stack[1]
            };
            madam.video_stack[0] = base;
            let header: [u32; 4] = Self::request(Requester::ClutControl, madam, ram)?
                .try_into()
                .unwrap();
            let length = (header[0] >> 9) & 63;
            // "About 50" is not an exact hardware cutoff; accept the six-bit
            // encoded length, refusing a physical page crossing instead.
            let last = base
                .checked_add(15 + length * 4)
                .ok_or(Error::PaletteBoundary)?;
            if base >> 20 != last >> 20 {
                return Err(Error::PaletteBoundary);
            }
            let colours = madam.video_stack[0]; // four words after original palette
            madam.video_stack[1] = colours;
            let mut commands = Vec::new();
            let mut colours_only = false;
            for _ in 0..length {
                let address = madam.video_stack[1];
                let requester = if address & 0x7ff == 0 {
                    madam.video_stack[2] = address;
                    Requester::ClutMidLine
                } else {
                    Requester::ClutVideo
                };
                let word = Self::request(requester, madam, ram)?[0];
                if requester == Requester::ClutMidLine {
                    madam.video_stack[1] = madam.video_stack[2];
                }
                if word & 0x8000_0000 == 0 || word & 0xe000_0000 == 0xe000_0000 {
                    clio.load_clut_word(word);
                } else if !colours_only {
                    // US 5,502,462, Table 6: ignore subsequent non-colour
                    // optional words after ColrsOnly, within this palette.
                    colours_only = word & 0xc000_0002 == 0xc000_0002;
                    commands.push(word);
                }
            }
            // The PDF's "original address + 4" counts words: the base is the
            // colour words after the four mandatory words, i.e. +16 bytes.
            let next = if header[0] & (1 << 18) != 0 {
                colours.wrapping_add(header[3])
            } else {
                header[3]
            };
            if next & 3 != 0 || next & !0x00ff_fffc != 0 {
                return Err(Error::SourceAddress(next));
            }
            madam.video_stack[1] = next;
            Ok(Palette { header, commands })
        }

        fn apply(&mut self, palette: Palette, madam: &mut Madam) -> Result<(), Error> {
            //! Authority: Opera Hardware Specification, sections 3.15.5–3.15.6.
            let [control, current, previous, _] = palette.header;
            self.scan
                .load_control(control, current, previous)
                .map_err(Error::Scanout)?;
            self.control = control;
            self.pointers |= control & (3 << 15);
            self.wait = (control & 511) as u16;
            // VSCTXEN mirrors the VDL video-enable bit, not CLIO DMAREQEN.
            madam.words[8 / 4] = (madam.words[8 / 4] & !(1 << 14)) | ((control >> 7) & (1 << 14));
            // Opera Hardware Specification, section 3.15.5 (p.82): VDL bit 22
            // enables H-time SlipStream capture (delayed by PFL control).
            madam.vdl_slipstream_capture = control & (1 << 22) != 0;
            for word in palette.commands {
                if word & 0xc000_0000 == 0x8000_0000 {
                    if word & 0x3fff_ffff != 0 {
                        return Err(Error::UnsupportedDisplay(word));
                    }
                    continue; // null AMY control; production AMY needs no setup
                }
                // The 11 codes retain the prior two-bit source setting.
                let mut merged = word;
                for shift in [4, 6, 8, 15, 17, 19] {
                    if word >> shift & 3 == 3 {
                        merged = (merged & !(3 << shift)) | (self.display & (3 << shift));
                    }
                }
                self.display = merged;
            }
            Ok(())
        }

        fn line(
            &mut self,
            number: u16,
            clio: &mut Clio,
            madam: &mut Madam,
            ram: &mut Ram<'_>,
        ) -> Result<(), Error> {
            //! Authority: Opera Hardware Specification, sections 3.2.3–3.2.4,
            //! 3.5.3–3.5.4, 3.15.5–3.15.6, 3.18.1 and 4.0.
            // MCTL is CPU-writable as well as updated by the VDL. Reapply
            // enables without reloading VDL-valid pointers on every line.
            let written = madam.video_pointer_writes;
            let effective = (self.control & !((3 << 15) | (1 << 21)))
                | (self.control & ((madam.words[8 / 4] << 7) & (1 << 21)))
                | written;
            self.scan
                .load_control(effective, madam.video_stack[5], madam.video_stack[4])
                .map_err(Error::Scanout)?;
            self.pointers |= written;
            madam.video_pointer_writes = 0;
            if effective & (1 << 21) != 0 && self.pointers != 3 << 15 {
                return Err(Error::UninitializedPointers);
            }
            let mode = self.scan.mode();
            let width = usize::from(mode.width);
            let internal_pointers = self.scan.source_pointers();
            let mut pixels = std::mem::take(&mut self.pen_line);
            pixels.resize(width, scanout::Pixels::default());
            self.scan.horizontal_sync(number).map_err(Error::Scanout)?;
            let line = self
                .scan
                .fetch_line(
                    ram,
                    &mut |transfer| {
                        let slot = if transfer.requester == Requester::Video {
                            4
                        } else {
                            6
                        };
                        madam.video_stack[slot] = transfer.previous_address & 0x00ff_fffc;
                        madam.video_stack[slot + 1] = transfer.current_address & 0x00ff_fffc;
                    },
                    &mut pixels,
                )
                .map_err(Error::Scanout)?;
            if let Some(error) = ram.error {
                return Err(error);
            }
            if number == 22 {
                // A missing/disabled line must not inherit an older field's row.
                for row in (usize::from(self.field & 1 == 0)..480).step_by(2) {
                    self.rows[row] = false;
                    self.fetched_rows[row] = false;
                    self.internal_rows[row] = false;
                    self.internal_fetched_rows[row] = false;
                }
                self.internal_stale = false;
            }
            if let Some(row) = line.output_row {
                let row = usize::from(row);
                if line.fetched {
                    madam.line_video_ticks = madam.line_video_ticks.max(18);
                    if self.pointers != 3 << 15 {
                        return Err(Error::UninitializedPointers);
                    }
                    if let Some(frame) = &self.working {
                        if usize::from(frame.mode.width) != width {
                            return Err(Error::MixedWidth);
                        }
                    } else {
                        self.working = Some(Resolved {
                            mode,
                            height: 480,
                            pixels: vec![[0; 3]; width * 480],
                        });
                    }
                    let resolve_display = self.resolve_display();
                    let inputs = &mut self.line_inputs[row];
                    let clut = clio.clut_state();
                    // The working frame retains this woven row until it is overwritten.
                    if !inputs.as_ref().is_some_and(|cached| {
                        cached.mode == mode
                            && cached.display == self.display
                            && cached.clut == *clut
                            && cached.pens == pixels
                    }) {
                        let frame = self.working.as_mut().unwrap();
                        let rgb = &mut frame.pixels[row * width..(row + 1) * width];
                        interpolator::interpolate_line(clio, resolve_display, &pixels, rgb)
                            .map_err(|err| match err {
                                interpolator::Error::UnsupportedDisplay(word) => {
                                    Error::UnsupportedDisplay(word)
                                }
                                interpolator::Error::LengthMismatch => {
                                    Error::UnsupportedDisplay(self.display)
                                }
                            })?;
                        let cached = inputs.get_or_insert_with(|| LineInputs {
                            mode,
                            display: self.display,
                            clut: *clut,
                            pens: Vec::new(),
                        });
                        cached.mode = mode;
                        cached.display = self.display;
                        cached.clut = *clut;
                        cached.pens.clone_from(&pixels);
                    }
                    let host = &mut self.field_presentation;
                    host.has_480[row & 1] |= mode.vdl_480res;
                    host.layouts[row & 1][row / 2] = Some((internal_pointers, self.display));
                    self.rows[row] = true;
                    self.fetched_rows[row] = true;
                    if madam.has_internal() {
                        if let Err(error) =
                            self.internal_line(row, internal_pointers, &pixels, clio, madam)
                        {
                            madam.discard_all_internal(Some(error));
                            self.clear_internal();
                        }
                    }
                } else if madam.words[8 / 4] & (1 << 13) != 0 {
                    // Opera Hardware Specification, §§3.2.4, 3.15.2, 3.15.5, 3.15.9:
                    // When a VDL band disables video DMA (bit 21 = 0) on a visible
                    // scanline (22..=261), no VRAM pixels are fetched; output the
                    // CLUT background (or blank under Force Null AMY control) so
                    // partial-height/trailing-blank VDLs still complete the frame.
                    let fill = self.disabled_line_rgb(clio);
                    if let Some(frame) = &self.working {
                        if usize::from(frame.mode.width) != width {
                            return Err(Error::MixedWidth);
                        }
                    } else {
                        self.working = Some(Resolved {
                            mode,
                            height: 480,
                            pixels: vec![[0; 3]; width * 480],
                        });
                    }
                    let frame = self.working.as_mut().unwrap();
                    frame.pixels[row * width..(row + 1) * width].fill(fill);
                    self.line_inputs[row] = None;
                    self.rows[row] = true;
                    self.fetched_rows[row] = false;
                    if madam.has_internal() {
                        if let Err(error) = self.internal_disabled_line(row, width, fill, madam) {
                            madam.discard_all_internal(Some(error));
                            self.clear_internal();
                        }
                    }
                }
                // Publish the most recent two complete fields on every field
                // boundary. Keep the whole-frame counter at its original rate.
                // This changes host delivery only; no guest clocks change.
                if row >= 478
                    && self.rows.iter().all(|&ready| ready)
                    && self.fetched_rows.iter().any(|&fetched| fetched)
                {
                    let frame = self.working.as_ref().unwrap();
                    frame.publish_into(&mut self.published);
                    let internal = self
                        .internal_published
                        .as_ref()
                        .filter(|_| madam.has_internal());
                    self.field_presentation.publish(
                        internal.unwrap_or(frame),
                        row & 1,
                        internal.is_some(),
                    );
                    self.presentations = self.presentations.wrapping_add(1);
                    if row == 479 {
                        self.frames = self.frames.wrapping_add(1);
                    }
                }
            }
            self.pen_line = pixels;
            clio.finish_clut_line();
            // Expire the old line's override before delivering next-line commands.
            self.display &= !1;
            Ok(())
        }

        /// The CLUT transfer at the end of scan line `number`.
        ///
        /// Authority: Opera Hardware Specification, section 3.15.6, p.84:
        /// "CLUT transfers occur near the END of the specified line number
        /// and thus applies to the display data on the NEXT line". The
        /// document gives no count for "near the end"; it is made as the
        /// horizontal count completes, before the next line's video
        /// transfer.
        pub(super) fn line_end(
            &mut self,
            number: u16,
            clio: &mut Clio,
            madam: &mut Madam,
            ram: &mut Ram<'_>,
        ) -> Result<(), Error> {
            if let Some(palette) = self.delayed.take() {
                self.apply(palette, madam)?;
            } else if madam.words[8 / 4] & (1 << 13) != 0 {
                let forced = number == self.scan.forced_clut_line();
                let due = if self.wait != 0 {
                    self.wait -= 1;
                    self.wait == 0
                } else {
                    false
                };
                if forced || due {
                    let palette = self.palette(clio, madam, ram)?;
                    madam.line_video_ticks = 25;
                    if forced && self.field & 1 == 0 {
                        // Early even-field load: colours now; non-colour effects
                        // delayed to line 5, hence first affect line 6 (§3.15.6).
                        self.delayed = Some(palette);
                    } else {
                        self.apply(palette, madam)?;
                    }
                }
            }
            Ok(())
        }
    }
    #[cfg(test)]
    mod tests {
        //! Authority: Opera Hardware Specification, sections 3.2.4, 3.5.3–3.5.4,
        //! 3.15.5–3.15.6, 3.18.1 and 4.0; Hardware Addresses, p.17.
        //! Real register latches, OMA channels, VRAM and CLIO colour tables;
        //! no CPU, raster, drive, ROM fixture or rest-of-machine execution.
        use super::*;
        use crate::clio::Revision;

        const BLANK: u32 = 0x0020_0100;
        const ACTIVE: u32 = 0x0020_0200;
        const BUFFER: u32 = 0x0020_1000;
        const COLOURS: [[u8; 3]; 4] = [
            [17, 34, 51],
            [68, 85, 102],
            [119, 136, 153],
            [170, 187, 204],
        ];

        struct Fixture {
            map: MemoryMap,
            clio: Clio,
            madam: Madam,
            vram: Vec<u8>,
            big_endian: bool,
        }

        impl Fixture {
            fn new(big_endian: bool, mode480: bool, relative: bool) -> Self {
                //! Authority: Opera Hardware Addresses, p.17; Specification, sections 3.15.5–3.15.6.
                let mut f = Self {
                    map: MemoryMap::default(),
                    clio: Clio::new(Revision::Red),
                    madam: Madam::new(0x0101_0000),
                    vram: vec![0; 1 << 20],
                    big_endian,
                };
                f.put(BLANK, 16 | if relative { 1 << 18 } else { 0 });
                f.put(
                    BLANK + 12,
                    if relative {
                        ACTIVE - (BLANK + 16)
                    } else {
                        ACTIVE
                    },
                );
                f.put(
                    ACTIVE,
                    (1 << 21) | (3 << 15) | (5 << 9) | if mode480 { 1 << 19 } else { 0 },
                );
                f.put(ACTIVE + 4, BUFFER);
                f.put(ACTIVE + 8, BUFFER);
                f.put(ACTIVE + 12, BLANK);
                f.put(ACTIVE + 16, 0xc000_0020); // blue LSB uses data bit 0; no interpolation
                for (i, colour) in COLOURS.iter().enumerate() {
                    f.put(
                        ACTIVE + 20 + i as u32 * 4,
                        ((i as u32 + 1) << 24)
                            | (u32::from(colour[0]) << 16)
                            | (u32::from(colour[1]) << 8)
                            | u32::from(colour[2]),
                    );
                }
                // Alternating horizontal pens and distinct vertically paired halves.
                for y in 0..240 {
                    for x in 0..320 {
                        let upper = if (x + y) & 1 == 0 { 0x0421 } else { 0x0c63 };
                        let lower = if (x + y) & 1 == 0 { 0x0842 } else { 0x1084 };
                        f.put(BUFFER + (y * 320 + x) * 4, (upper << 16) | lower);
                    }
                }
                assert!(f.madam.write(0x584, BLANK));
                assert!(f.madam.write(8, 1 << 13));
                f
            }

            fn put(&mut self, address: u32, word: u32) {
                //! Authority: Opera Hardware Specification, section 4.0; ARM60 DS3553, section 4.7.3.
                let at = (address - 0x0020_0000) as usize;
                self.vram[at..at + 4].copy_from_slice(&super::super::encode(word, self.big_endian));
            }

            fn line(&mut self, picture: &mut Picture, number: u16) -> Result<(), Error> {
                //! Authority: Opera Hardware Specification, sections 3.2.3–3.2.4, 3.15.6.
                let mut ram = Ram {
                    map: &self.map,
                    vram: &self.vram,
                    big_endian: self.big_endian,
                    error: None,
                };
                picture.line(number, &mut self.clio, &mut self.madam, &mut ram)?;
                picture.line_end(number, &mut self.clio, &mut self.madam, &mut ram)
            }

            fn field(&mut self, picture: &mut Picture) {
                //! Authority: Opera Hardware Specification, section 3.2.4, item 7.
                picture.next_field();
            }
        }

        #[test]
        fn repeated_layouts_reconstruct_consecutive_buffer_flips_at_both_scales() {
            for scale in [1, 2] {
                let mut host = FieldPresentation::default();
                let mut frame = Resolved {
                    mode: crate::enhance::resolution::OutputMode {
                        width: 2,
                        vdl_480res: false,
                        vdl_640sc: false,
                    },
                    height: 480 * scale,
                    pixels: vec![[16; 3]; 960 * scale],
                };
                let block = 2 * scale;
                for (field, address) in [8, 8, 24, 24, 8, 24, 8].into_iter().enumerate() {
                    let parity = field & 1;
                    host.begin(parity);
                    host.layouts[parity][0] = Some(([address, address + 2], 1 << 3));
                    for group in frame.pixels.chunks_exact_mut(2 * block) {
                        for (i, px) in group[parity * block..(parity + 1) * block]
                            .iter_mut()
                            .enumerate()
                        {
                            *px = [field as u8 * 16 + i as u8; 3];
                        }
                    }
                    host.publish(&frame, parity, scale > 1);
                    if field == 0 || field == 2 {
                        assert!(host.corrected.is_empty());
                        assert!(!host.repeats_native_rows);
                        continue;
                    }
                    assert_eq!(host.repeats_native_rows, scale == 1);
                    assert_eq!(host.corrected.len(), frame.pixels.len());
                    for (actual, source) in host
                        .corrected
                        .chunks_exact(2 * block)
                        .zip(frame.pixels.chunks_exact(2 * block))
                    {
                        assert_eq!(actual[..block], actual[block..]);
                        assert_eq!(
                            actual[..block],
                            source[parity * block..(parity + 1) * block]
                        );
                    }
                }
            }
        }

        #[test]
        fn field_reconstruction_keeps_independent_interlaced_bands_and_requires_adjacent_fields() {
            let mode = crate::enhance::resolution::OutputMode {
                width: 1,
                vdl_480res: false,
                vdl_640sc: false,
            };
            for (gap, parity, mixed_480, independent_band, display) in [
                (2, 1, false, false, 1 << 3),
                (1, 0, false, false, 1 << 3),
                (1, 1, true, false, 1 << 3),
                (1, 1, false, true, 1 << 3),
                (1, 1, false, false, 0),
            ] {
                let mut host = FieldPresentation::default();
                let mut frame = Resolved {
                    mode,
                    height: 480,
                    pixels: vec![[0; 3]; 480],
                };
                for (parity, address) in [(0, 16), (1, 16), (0, 8), (1, 8), (0, 8)] {
                    host.begin(parity);
                    host.layouts[parity][0] = Some(([address, address + 2], 1 << 3));
                    host.publish(&frame, parity, false);
                }
                if gap == 2 {
                    host.begin(parity);
                }
                host.begin(parity);
                host.layouts[parity][0] = Some(([16, 18], display));
                frame.pixels[2 * 120 + parity] = [255; 3];
                host.has_480[parity] = mixed_480;
                if independent_band {
                    host.layouts[parity][120] = Some(([12, 14], 0));
                    host.layouts[parity ^ 1][120] = Some(([16, 18], 0));
                }
                host.publish(&frame, parity, false);
                assert!(host.corrected.is_empty());
                assert!(!host.repeats_native_rows);
            }
        }

        #[test]
        fn completed_upper_fields_publish_without_advancing_whole_frames() {
            let mut f = Fixture::new(true, false, false);
            let mut p = Picture::new(1);
            for n in 4..=261 {
                f.line(&mut p, n).unwrap();
            }
            assert!(p.frame().is_none());
            assert_eq!((p.frames, p.presentations), (0, 0));
            f.field(&mut p);
            for n in 4..=261 {
                f.line(&mut p, n).unwrap();
            }
            let before = p.frame().unwrap().pixels.to_vec();
            assert_eq!((p.frames, p.presentations), (1, 1));
            assert_eq!(p.presentation_frame(false).unwrap().pixels, before);
            f.put(BUFFER, 0x1084_1084);
            f.field(&mut p);
            for n in 4..=261 {
                f.line(&mut p, n).unwrap();
            }
            assert_eq!((p.frames, p.presentations), (1, 2));
            let native = p.frame().unwrap();
            let presented = p.presentation_frame(false).unwrap();
            assert_eq!((presented.mode.width, presented.height), (320, 480));
            assert_ne!(native.pixels, before);
            assert_eq!(native.pixels[0], COLOURS[3]);
            assert_eq!(native.pixels[320], before[320]);
            assert_eq!(presented.pixels[0], COLOURS[3]);
            assert_eq!(presented.pixels[320], COLOURS[3]);
            f.field(&mut p);
            for n in 4..=261 {
                f.line(&mut p, n).unwrap();
            }
            assert_eq!((p.frames, p.presentations), (2, 3));
            assert_eq!(
                p.presentation_frame(false).unwrap().pixels,
                p.frame().unwrap().pixels
            );
        }

        #[test]
        fn picture_follows_vdl_channels_and_vertical_word_order() {
            //! Authority: Opera Hardware Specification, sections 3.2.4, 3.5.3–3.5.4,
            //! 3.15.5–3.15.6 and 4.0; US 5,502,462, Table II.
            for big_endian in [false, true] {
                for relative in [false, true] {
                    let mut f = Fixture::new(big_endian, false, relative);
                    let mut p = Picture::new(1);
                    for n in 4..=21 {
                        f.line(&mut p, n).unwrap();
                    }
                    assert_eq!(f.madam.read(0x580), Some(ACTIVE + 16));
                    assert_eq!(f.madam.read(0x584), Some(BLANK));
                    assert_ne!(f.madam.read(8).unwrap() & (1 << 14), 0);
                    assert!(p.frame().is_none());
                    for n in 22..=261 {
                        f.line(&mut p, n).unwrap();
                    }
                    assert_eq!(p.frames, 0); // One field cannot complete a weave.
                    assert_eq!(f.madam.read(0x594), Some(BUFFER + 119 * 1280));
                    f.field(&mut p);
                    for n in 4..261 {
                        f.line(&mut p, n).unwrap();
                    }
                    assert!(p.frame().is_none());
                    f.line(&mut p, 261).unwrap();
                    let frame = p.frame().unwrap();
                    assert_eq!((frame.mode.width, frame.height, p.frames), (320, 480, 1));
                    assert_eq!(&frame.pixels[..2], &[COLOURS[0], COLOURS[2]]);
                    assert_eq!(&frame.pixels[320..322], &[COLOURS[0], COLOURS[2]]);
                    assert_eq!(&frame.pixels[640..642], &[COLOURS[1], COLOURS[3]]);
                    assert_eq!(&frame.pixels[960..962], &[COLOURS[1], COLOURS[3]]);
                    assert_eq!(frame.pixels[479 * 320], COLOURS[3]);
                }
            }
        }

        #[test]
        fn scan_lines_report_their_video_transfer_time() {
            //! Authority: Opera Hardware Specification, section 3.21: start
            //! of line video transfer 18 ticks, CLUT DMA and video transfer
            //! 25 ticks.
            let mut f = Fixture::new(false, false, false);
            let mut p = Picture::new(1);
            let mut seen = Vec::new();
            for n in 4..=261 {
                f.line(&mut p, n).unwrap();
                seen.push(std::mem::take(&mut f.madam.line_video_ticks));
            }
            let count = |ticks| seen.iter().filter(|&&t| t == ticks).count();
            // Two CLUTs load in vertical blank, 240 lines are displayed and
            // the other 16 blank lines transfer nothing.
            assert_eq!((count(0), count(18), count(25)), (16, 240, 2));
        }

        #[test]
        fn internal_presentation_uses_scanout_cluts_and_keeps_native_frame() {
            //! Authority: Brief 051; CLEAN-ROOM.md §6; Opera Hardware
            //! Specification, §§3.2.4,3.5.3–3.5.4,3.15.2–3.15.5.
            use crate::{
                madam::{
                    ccb::{Ccb, Flags, SizeSlope},
                    internal::Surface,
                    pixel::Sample,
                    raster,
                },
                profile::Profile,
            };
            for big_endian in [false, true] {
                let mut f = Fixture::new(big_endian, false, false);
                let mut p = Picture::new(1);
                let native: Vec<u16> = (0..480)
                    .flat_map(|y| {
                        let f = &f;
                        (0..320).map(move |x| {
                            let at = (BUFFER - 0x0020_0000) as usize + (y / 2 * 320 + x) * 4;
                            let word = decode(f.vram[at..at + 4].try_into().unwrap(), big_endian);
                            (word >> if y & 1 == 0 { 16 } else { 0 }) as u16
                        })
                    })
                    .collect();
                f.madam.internal = Surface::new(Profile::Optimised, 320, 480, 2, &native).unwrap();
                f.madam.internal_native = native;
                f.madam.internal_target = Some((BUFFER, 320));
                // Detail in the extra pass differs from the native framebuffer.
                let mut ccb = Ccb::decode(&[0; 13]);
                ccb.flags = Flags(Flags::LAST | Flags::ACW | Flags::ACCW);
                ccb.position = Some([0, 0]);
                ccb.size = Some(SizeSlope {
                    dx: 1 << 19,
                    dy: 0,
                    line_dx: 0,
                    line_dy: 1 << 16,
                });
                ccb.perspective = Some([0, 0]);
                ccb.pixel_control = Some(0x1f00_1f00);
                let rows = vec![vec![0x0842, 0x0421, 0x1084, 0x0c63]
                    .into_iter()
                    .map(|pin| Sample {
                        pin,
                        transparent: false,
                    })
                    .collect()];
                f.madam
                    .internal
                    .as_mut()
                    .unwrap()
                    .render(
                        raster::Cel { ccb, rows: &rows },
                        raster::Registers::default(),
                        |r| Ok(Some(r.sample.pin)),
                    )
                    .unwrap();
                for n in 4..=261 {
                    f.line(&mut p, n).unwrap();
                }
                assert!(p.internal_frame().is_none());
                f.field(&mut p);
                for n in 4..=261 {
                    f.line(&mut p, n).unwrap();
                }
                assert_eq!(f.madam.internal_error, None);
                let hardware = p.frame().unwrap();
                let internal = p.internal_frame().unwrap();
                assert_eq!((hardware.mode.width, hardware.height), (320, 480));
                assert_eq!((internal.mode.width, internal.height), (640, 960));
                for y in 0..480 {
                    for x in 0..320 {
                        for dy in 0..2 {
                            for dx in 0..2 {
                                let expected = if y < 2 && x < 2 {
                                    [COLOURS[1], COLOURS[0], COLOURS[3], COLOURS[2]][x * 2 + dx]
                                } else {
                                    hardware.pixels[y * 320 + x]
                                };
                                assert_eq!(
                                    internal.pixels[(y * 2 + dy) * 640 + x * 2 + dx],
                                    expected
                                );
                            }
                        }
                    }
                }
                // A write outside the CEL path is native: its pixels show what
                // the console shows, and the cels' detail stays everywhere else.
                f.put(BUFFER, 0);
                f.field(&mut p);
                for n in 4..=261 {
                    f.line(&mut p, n).unwrap();
                }
                assert_eq!(f.madam.internal_error, None);
                let hardware = p.frame().unwrap();
                let internal = p.internal_frame().unwrap();
                for dy in 0..2 {
                    for dx in 0..2 {
                        assert_eq!(internal.pixels[dy * 640 + dx], hardware.pixels[0]);
                        assert_eq!(
                            internal.pixels[dy * 640 + 2 + dx],
                            [COLOURS[3], COLOURS[2]][dx]
                        );
                    }
                }
                let mut original = super::super::Machine::new(
                    Profile::Original,
                    Revision::Red,
                    0x0101_0000,
                    MemoryMap::default(),
                );
                original.board.picture = Some(p);
                let hardware = original.picture().unwrap();
                let presented = original.presentation_picture().unwrap();
                assert_eq!(
                    (presented.mode, presented.height),
                    (hardware.mode, hardware.height)
                );
                assert_eq!(presented.pixels, hardware.pixels);
                assert!(std::ptr::eq(
                    presented.pixels.as_ptr(),
                    hardware.pixels.as_ptr()
                ));
                assert!(original.internal_cel_frame().unwrap().is_none());
            }
        }

        #[test]
        fn internal_presentation_covers_a_window_and_leaves_the_rest_native() {
            //! Authority: Brief 051; CLEAN-ROOM.md §6; Opera Hardware
            //! Specification, §§3.2.4,3.5.3–3.5.4,3.15.2–3.15.5.
            //! Authority: host presentation only (CLEAN-ROOM.md section 6, SCOPE.md
            //! two products); the documented machine is unchanged.
            // A title may clip its cels to a window of the buffer it shows,
            // offset from the buffer's start. The window is enhanced; every
            // pixel outside it is what the console shows.
            use crate::{
                madam::{
                    ccb::{Ccb, Flags, SizeSlope},
                    internal::Surface,
                    pixel::Sample,
                    raster,
                },
                profile::Profile,
            };
            const LEFT: usize = 10;
            for big_endian in [false, true] {
                let mut f = Fixture::new(big_endian, false, false);
                let mut p = Picture::new(1);
                let native: Vec<u16> = (0..200)
                    .flat_map(|y| {
                        let f = &f;
                        (0..100).map(move |x| {
                            let at = (BUFFER - 0x0020_0000) as usize + (y / 2 * 320 + LEFT + x) * 4;
                            let word = decode(f.vram[at..at + 4].try_into().unwrap(), big_endian);
                            (word >> if y & 1 == 0 { 16 } else { 0 }) as u16
                        })
                    })
                    .collect();
                f.madam.internal = Surface::new(Profile::Optimised, 100, 200, 2, &native).unwrap();
                f.madam.internal_native = native;
                f.madam.internal_target = Some((BUFFER + LEFT as u32 * 4, 320));
                let mut ccb = Ccb::decode(&[0; 13]);
                ccb.flags = Flags(Flags::LAST | Flags::ACW | Flags::ACCW);
                ccb.position = Some([0, 0]);
                ccb.size = Some(SizeSlope {
                    dx: 1 << 19,
                    dy: 0,
                    line_dx: 0,
                    line_dy: 1 << 16,
                });
                ccb.perspective = Some([0, 0]);
                ccb.pixel_control = Some(0x1f00_1f00);
                let rows = vec![vec![0x0842, 0x0421, 0x1084, 0x0c63]
                    .into_iter()
                    .map(|pin| Sample {
                        pin,
                        transparent: false,
                    })
                    .collect()];
                f.madam
                    .internal
                    .as_mut()
                    .unwrap()
                    .render(
                        raster::Cel { ccb, rows: &rows },
                        raster::Registers::default(),
                        |r| Ok(Some(r.sample.pin)),
                    )
                    .unwrap();
                for n in 4..=261 {
                    f.line(&mut p, n).unwrap();
                }
                f.field(&mut p);
                for n in 4..=261 {
                    f.line(&mut p, n).unwrap();
                }
                assert_eq!(f.madam.internal_error, None);
                let hardware = p.frame().unwrap();
                let internal = p.internal_frame().unwrap();
                assert_eq!((internal.mode.width, internal.height), (640, 960));
                for y in 0..480 {
                    for x in 0..320 {
                        for dy in 0..2 {
                            for dx in 0..2 {
                                let expected = if y < 2 && (LEFT..LEFT + 2).contains(&x) {
                                    [COLOURS[1], COLOURS[0], COLOURS[3], COLOURS[2]]
                                        [(x - LEFT) * 2 + dx]
                                } else {
                                    hardware.pixels[y * 320 + x]
                                };
                                assert_eq!(
                                    internal.pixels[(y * 2 + dy) * 640 + x * 2 + dx],
                                    expected,
                                    "({x}, {y})"
                                );
                            }
                        }
                    }
                }
            }
        }

        #[test]
        fn a_sport_copy_of_the_drawn_buffer_is_scanned_with_its_host_surface() {
            //! Authority: host presentation only (CLEAN-ROOM.md section 6, SCOPE.md
            //! two products); the documented machine is unchanged.
            // A title that draws offscreen and copies the buffer to the one it
            // displays: the scan is of the copy, whose pixels are the ones the
            // cels left, so the host surface stands for it.
            use crate::{
                madam::{
                    ccb::{Ccb, Flags, SizeSlope},
                    internal::Surface,
                    pixel::Sample,
                    raster,
                },
                profile::Profile,
            };
            const DRAWN: u32 = BUFFER - 0x5_0000;
            for big_endian in [false, true] {
                let mut f = Fixture::new(big_endian, false, false);
                let mut p = Picture::new(1);
                let native: Vec<u16> = (0..480)
                    .flat_map(|y| {
                        let f = &f;
                        (0..320).map(move |x| {
                            let at = (BUFFER - 0x0020_0000) as usize + (y / 2 * 320 + x) * 4;
                            let word = decode(f.vram[at..at + 4].try_into().unwrap(), big_endian);
                            (word >> if y & 1 == 0 { 16 } else { 0 }) as u16
                        })
                    })
                    .collect();
                f.madam.internal = Surface::new(Profile::Optimised, 320, 480, 2, &native).unwrap();
                f.madam.internal_native = native;
                f.madam.internal_target = Some((DRAWN, 320));
                let mut ccb = Ccb::decode(&[0; 13]);
                ccb.flags = Flags(Flags::LAST | Flags::ACW | Flags::ACCW);
                ccb.position = Some([0, 0]);
                ccb.size = Some(SizeSlope {
                    dx: 1 << 19,
                    dy: 0,
                    line_dx: 0,
                    line_dy: 1 << 16,
                });
                ccb.perspective = Some([0, 0]);
                ccb.pixel_control = Some(0x1f00_1f00);
                let rows = vec![vec![0x0842, 0x0421, 0x1084, 0x0c63]
                    .into_iter()
                    .map(|pin| Sample {
                        pin,
                        transparent: false,
                    })
                    .collect()];
                f.madam
                    .internal
                    .as_mut()
                    .unwrap()
                    .render(
                        raster::Cel { ccb, rows: &rows },
                        raster::Registers::default(),
                        |r| Ok(Some(r.sample.pin)),
                    )
                    .unwrap();
                assert_eq!(f.madam.internal_candidates().len(), 1);
                // Pages copied from the drawn buffer to BUFFER.
                f.madam.note_sport_page(DRAWN, None);
                f.madam.note_sport_page(BUFFER, Some(0));
                assert_eq!(f.madam.internal_candidates().len(), 2);
                f.field(&mut p);
                for n in 4..=261 {
                    f.line(&mut p, n).unwrap();
                }
                f.field(&mut p);
                for n in 4..=261 {
                    f.line(&mut p, n).unwrap();
                }
                assert_eq!(f.madam.internal_error, None);
                let hardware = p.frame().unwrap();
                let internal = p.internal_frame().unwrap();
                for y in 0..2 {
                    for x in 0..2 {
                        for dy in 0..2 {
                            for dx in 0..2 {
                                assert_eq!(
                                    internal.pixels[(y * 2 + dy) * 640 + x * 2 + dx],
                                    [COLOURS[1], COLOURS[0], COLOURS[3], COLOURS[2]][x * 2 + dx],
                                );
                            }
                        }
                    }
                }
                assert_eq!(
                    internal.pixels[(100 * 2) * 640 + 200 * 2],
                    hardware.pixels[100 * 320 + 200]
                );
            }
        }

        #[test]
        fn coverage_counts_what_the_host_surface_added_to_the_picture() {
            //! Authority: host presentation only (CLEAN-ROOM.md section 6, SCOPE.md
            //! two products); the documented machine is unchanged.
            // A sheared cel has edges that fall between native pixels, so
            // drawn at four times the pitch it adds samples that no replicated
            // native pixel holds; the picture reports that, and every pixel of
            // it still stands for what the console scans.
            use crate::{
                madam::{
                    ccb::{Ccb, Flags, SizeSlope},
                    internal::Surface,
                    pixel::Sample,
                    raster,
                },
                profile::Profile,
            };
            let mut f = Fixture::new(true, false, false);
            let mut p = Picture::new(1);
            let native: Vec<u16> = (0..480)
                .flat_map(|y| {
                    let f = &f;
                    (0..320).map(move |x| {
                        let at = (BUFFER - 0x0020_0000) as usize + (y / 2 * 320 + x) * 4;
                        let word = decode(f.vram[at..at + 4].try_into().unwrap(), true);
                        (word >> if y & 1 == 0 { 16 } else { 0 }) as u16
                    })
                })
                .collect();
            f.madam.internal = Surface::new(Profile::Optimised, 320, 480, 4, &native).unwrap();
            f.madam.internal_native = native;
            f.madam.internal_target = Some((BUFFER, 320));
            let mut ccb = Ccb::decode(&[0; 13]);
            ccb.flags = Flags(Flags::LAST | Flags::ACW | Flags::ACCW);
            ccb.position = Some([40 << 16, 40 << 16]);
            ccb.size = Some(SizeSlope {
                dx: 3 << 18,
                dy: 0,
                line_dx: 1 << 17,
                line_dy: 3 << 16,
            });
            ccb.perspective = Some([0, 0]);
            ccb.pixel_control = Some(0x1f00_1f00);
            let rows = vec![vec![0x0842, 0x0421, 0x1084, 0x0c63]; 8]
                .into_iter()
                .map(|row: Vec<u16>| {
                    row.into_iter()
                        .map(|pin| Sample {
                            pin,
                            transparent: false,
                        })
                        .collect()
                })
                .collect::<Vec<Vec<Sample>>>();
            f.madam
                .internal
                .as_mut()
                .unwrap()
                .render(
                    raster::Cel { ccb, rows: &rows },
                    raster::Registers::default(),
                    |r| Ok(Some(r.sample.pin)),
                )
                .unwrap();
            for _ in 0..2 {
                f.field(&mut p);
                for n in 4..=261 {
                    f.line(&mut p, n).unwrap();
                }
            }
            assert_eq!(f.madam.internal_error, None);
            let coverage = p.internal_coverage.expect("a host picture was published");
            assert_eq!(coverage.covered, coverage.total);
            assert!(coverage.detailed > 0 && coverage.detailed < coverage.samples);
            // Some hi-res pixel of a native pixel differs from its neighbour
            // within that same native pixel: a finer edge than native has.
            let internal = p.internal_frame().unwrap();
            let width = internal.mode.width as usize;
            let finer = (0..internal.height).any(|y| {
                (0..width / 4).any(|x| {
                    let row = &internal.pixels[y * width + x * 4..y * width + x * 4 + 4];
                    row[1] != row[2]
                })
            });
            assert!(finer);
        }

        #[test]
        fn scanout_outside_internal_target_falls_back_to_the_native_picture() {
            //! Authority: Brief 051; CLEAN-ROOM.md §6 (host refusal cannot
            //! change hardware execution); Opera Hardware Specification, §§3.2.4,
            //! 3.5.3–3.5.4,3.15.2–3.15.5.
            use crate::{madam::internal::Surface, profile::Profile};
            for big_endian in [false, true] {
                let mut f = Fixture::new(big_endian, false, false);
                let mut p = Picture::new(1);
                let native = vec![0; 320 * 480];
                f.madam.internal = Surface::new(Profile::Optimised, 320, 480, 2, &native).unwrap();
                f.madam.internal_native = native;
                // The enhancement surface is valid, but the VDL scans a
                // different framebuffer. That refuses only the enhancement.
                f.madam.internal_target = Some((BUFFER + 480 * 320 * 4, 320));
                for n in 4..=261 {
                    f.line(&mut p, n).unwrap();
                }
                f.field(&mut p);
                for n in 4..=261 {
                    f.line(&mut p, n).unwrap();
                }
                assert_eq!(
                    f.madam.internal_error,
                    Some(crate::madam::internal::Error::Source(
                        "previous scanout outside internal target"
                    ))
                );
                assert!(p.internal_frame().is_none());
                let hardware = p.frame().unwrap();
                let expected = (hardware.mode, hardware.height, hardware.pixels.to_vec());
                let mut optimised = super::super::Machine::new(
                    Profile::Optimised,
                    Revision::Red,
                    0x0101_0000,
                    MemoryMap::default(),
                );
                optimised.board.picture = Some(p);
                optimised.board.chips.madam.internal_error = f.madam.internal_error;
                let presented = optimised.presentation_picture().unwrap();
                assert_eq!((presented.mode, presented.height), (expected.0, expected.1));
                assert_eq!(presented.pixels, expected.2);
            }
        }

        #[test]
        fn presentation_picture_falls_back_when_internal_surface_refused() {
            //! Authority: Brief 051; CLEAN-ROOM.md §6; SCOPE.md, Two products
            //! from one core.
            use crate::{madam::internal::Surface, profile::Profile};
            let mut f = Fixture::new(false, false, false);
            let mut p = Picture::new(1);
            // Complete one full native woven frame so picture.frame() is Some.
            for n in 4..=261 {
                f.line(&mut p, n).unwrap();
            }
            f.field(&mut p);
            for n in 4..=261 {
                f.line(&mut p, n).unwrap();
            }
            let hardware = p.frame().unwrap();
            let expected = (hardware.mode, hardware.height, hardware.pixels.to_vec());
            // Seed a valid internal surface mid-frame (or after an earlier refusal)
            // so madam.internal is Some while picture.internal_frame() is still None.
            let native = vec![0; 320 * 480];
            let surface = Surface::new(Profile::Optimised, 320, 480, 2, &native).unwrap();
            assert!(surface.is_some());
            assert!(p.internal_frame().is_none());

            let mut optimised = super::super::Machine::new(
                Profile::Optimised,
                Revision::Red,
                0x0101_0000,
                MemoryMap::default(),
            );
            optimised.board.picture = Some(p);
            optimised.board.chips.madam.internal = surface;
            optimised.board.chips.madam.internal_native = native;
            optimised.board.chips.madam.internal_target = Some((BUFFER, 320));

            let presented = optimised
                .presentation_picture()
                .expect("Optimised must fall back to the native frame when internal_frame is None");
            assert_eq!((presented.mode, presented.height), (expected.0, expected.1));
            assert_eq!(presented.pixels, expected.2);
        }

        #[test]
        fn mode480_keeps_field_half_and_advances_each_fetch() {
            //! Authority: Opera Hardware Specification, section 3.5.4; section 3.2.4, item 10.
            let mut f = Fixture::new(true, true, false);
            let mut p = Picture::new(1);
            for n in 4..=261 {
                f.line(&mut p, n).unwrap();
            }
            assert_eq!(f.madam.read(0x594), Some(BUFFER + 239 * 1280));
            f.put(ACTIVE + 4, BUFFER + 2); // ROM/software selects lower half for even field.
            f.field(&mut p);
            for n in 4..=261 {
                f.line(&mut p, n).unwrap();
            }
            let frame = p.frame().unwrap();
            assert_eq!(frame.pixels[0], COLOURS[0]);
            assert_eq!(frame.pixels[320], COLOURS[1]);
            assert_eq!(frame.pixels[640], COLOURS[2]);
            assert_eq!(frame.pixels[960], COLOURS[3]);
            assert_eq!(f.madam.read(0x59c).unwrap() & 3, 0);
        }

        #[test]
        fn disabled_or_missing_rows_never_publish_a_picture() {
            //! Authority: Opera Hardware Specification, sections 3.15.5–3.15.6.
            let mut f = Fixture::new(false, false, false);
            let mut p = Picture::new(1);
            f.madam.write(8, 0); // No CLUT transfer means no initialized video.
            for n in 4..=261 {
                f.line(&mut p, n).unwrap();
            }
            assert!(p.frame().is_none());
            assert_eq!(f.madam.read(0x584), Some(BLANK));
            f.madam.write(8, 1 << 13);
            f.field(&mut p);
            for n in 4..=261 {
                f.line(&mut p, n).unwrap();
            }
            assert_eq!(p.frames, 0);
            f.field(&mut p);
            for n in 4..=260 {
                f.line(&mut p, n).unwrap();
            }
            // Skip line 261 (missing row) rather than fabricating it.
            f.field(&mut p);
            for n in 4..=261 {
                f.line(&mut p, n).unwrap();
            }
            assert_eq!(p.frames, 0);
            assert!(p.frame().is_none());
            // Start a separate acquisition: an all-disabled pair must not
            // publish. A previous complete pair remains available otherwise.
            f = Fixture::new(false, false, false);
            p = Picture::new(1);
            f.put(ACTIVE, (3 << 15) | (5 << 9));
            f.field(&mut p);
            for n in 4..=261 {
                f.line(&mut p, n).unwrap();
            }
            f.field(&mut p);
            for n in 4..=261 {
                f.line(&mut p, n).unwrap();
            }
            assert_eq!(p.frames, 0);
            assert!(p.frame().is_none());
        }

        #[test]
        fn padded_vdl_band_keeps_the_ntsc_picture_width() {
            // Opera §§3.5.2, 3.15.9: pitch can change with both pointer loads.
            const BAND: u32 = 0x0020_0300;
            const PADDED: u32 = 0x0028_0000;
            let mut f = Fixture::new(true, false, false);
            f.put(ACTIVE, (1 << 21) | (3 << 15) | (5 << 9) | 1);
            f.put(ACTIVE + 12, BAND);
            f.put(BAND, (1 << 23) | (1 << 21) | (3 << 15));
            f.put(BAND + 4, PADDED);
            f.put(BAND + 8, PADDED);
            f.put(BAND + 12, BLANK);
            f.put(PADDED, 0x0842_0c63);
            f.put(PADDED + 320 * 4, 0x0421_0421); // offscreen padding
            f.put(PADDED + 384 * 4, 0x1084_1084);
            let mut p = Picture::new(1);
            for _ in 0..2 {
                for line in 4..=261 {
                    f.line(&mut p, line).unwrap();
                }
                f.field(&mut p);
            }
            let frame = p.frame().unwrap();
            assert_eq!((frame.mode.width, frame.height), (320, 480));
            for (row, colour) in [(0, 0), (2, 1), (4, 2), (6, 3)] {
                assert_eq!(frame.pixels[row * 320], COLOURS[colour]);
                assert_eq!(frame.pixels[(row + 1) * 320], COLOURS[colour]);
            }
        }

        #[test]
        fn vdl_with_dma_disabled_visible_line_publishes_background_row() {
            //! Authority: Opera Hardware Specification (1993-08-18),
            //! sections 3.2.4 (lines 22–261 visible), 3.15.2 (background),
            //! 3.15.5–3.15.6 (per-VDL bit 21 video DMA enable, line waits)
            //! and 3.15.9 (Force Null AMY control blanking).
            // A VDL band that enables video DMA for lines 22..=260 (wait = 239)
            // and links to a 1-line DMA-disabled band for line 261 still scans
            // out a complete two-field woven picture, filling the disabled line
            // with the CLUT background colour rather than discarding the frame.
            const TRAIL: u32 = 0x0020_0300;
            let bg = [0x11u8, 0x22, 0x33];
            let mut f = Fixture::new(false, false, false);
            // ACTIVE covers 239 lines (22..=260), then links to TRAIL.
            f.put(ACTIVE, (1 << 21) | (3 << 15) | (5 << 9) | 239);
            f.put(ACTIVE + 12, TRAIL);
            // TRAIL disables video DMA (bit 21 = 0) for line 261 and sets
            // a distinct background colour, then links to BLANK (wait 0).
            f.put(TRAIL, (3 << 15) | (1 << 9) | 1);
            f.put(TRAIL + 4, BUFFER);
            f.put(TRAIL + 8, BUFFER);
            f.put(TRAIL + 12, BLANK);
            f.put(
                TRAIL + 16,
                0xe000_0000 | (u32::from(bg[0]) << 16) | (u32::from(bg[1]) << 8) | u32::from(bg[2]),
            );
            let mut p = Picture::new(1);
            for n in 4..=261 {
                f.line(&mut p, n).unwrap();
            }
            assert_eq!(p.frames, 0);
            f.field(&mut p);
            for n in 4..=261 {
                f.line(&mut p, n).unwrap();
            }
            assert_eq!(p.frames, 1);
            let frame = p.frame().expect("two-field picture published");
            assert_eq!(frame.pixels[0], COLOURS[0]);
            // Line 261 produces rows 478 (odd field) and 479 (even field).
            assert_eq!(frame.pixels[478 * 320], bg);
            assert_eq!(frame.pixels[479 * 320], bg);
        }

        #[test]
        fn channel_masks_link_wait_and_next_line_effects_are_observable() {
            //! Authority: Opera Hardware Addresses, p.17; Specification, sections 3.15.5–3.15.6.
            let mut f = Fixture::new(false, false, true);
            f.madam.write(0x584, 0xff20_0103);
            assert_eq!(f.madam.read(0x584), Some(BLANK));
            let mut p = Picture::new(2);
            f.line(&mut p, 4).unwrap();
            assert_eq!(f.madam.read(0x584), Some(ACTIVE));
            assert_eq!(p.wait, 0); // Even field non-colour effects delayed one line.
            f.line(&mut p, 5).unwrap();
            assert_eq!(p.wait, 16);
            for n in 6..=20 {
                f.line(&mut p, n).unwrap();
            }
            assert_eq!(f.madam.read(0x584), Some(ACTIVE));
            f.line(&mut p, 21).unwrap();
            assert_eq!(f.madam.read(0x584), Some(BLANK));
            assert!(p.working.is_none()); // Transfer at end of 21 affects 22.
            f.line(&mut p, 22).unwrap();
            assert_eq!(p.working.as_ref().unwrap().pixels[320], COLOURS[0]);
        }

        #[test]
        fn palette_continues_through_midline_channel_but_not_physical_boundary() {
            //! Authority: Opera Hardware Specification, sections 3.15.5, 3.18.1;
            //! Opera Hardware Addresses, DMA stack map p.17.
            let mut f = Fixture::new(false, false, false);
            // Put optional colour words across a 512-word SPORT page edge.
            let palette = f.vram[0x200..0x224].to_vec();
            f.vram[0x7e0..0x804].copy_from_slice(&palette);
            f.put(BLANK + 12, 0x0020_07e0);
            let mut p = Picture::new(1);
            for n in 4..=23 {
                f.line(&mut p, n).unwrap();
            }
            assert_eq!(f.madam.read(0x588), Some(0x0020_0804));
            assert_eq!(f.madam.read(0x584), Some(BLANK));
            assert_eq!(p.working.as_ref().unwrap().pixels[641], COLOURS[3]);

            let mut f = Fixture::new(false, false, false);
            // Four mandatory words fit; the optional words cross a physical part.
            f.vram[0xffff0..0x100000].copy_from_slice(&palette[..16]);
            f.madam.write(0x584, 0x002f_fff0);
            let mut p = Picture::new(1);
            assert_eq!(f.line(&mut p, 5), Err(Error::PaletteBoundary));
            assert!(p.frame().is_none());
        }

        #[test]
        fn retained_vdl_pointers_use_cpu_dma_registers_and_colour_only_commands() {
            //! Authority: Opera Hardware Addresses, p.17; Specification, section 3.15.5;
            //! US 5,502,462, Table 6, ColrsOnly.
            let mut f = Fixture::new(false, false, false);
            f.madam.write(0x590, BUFFER);
            f.madam.write(0x594, BUFFER | 3); // Bus bits 1..0 do not exist in stack.
            assert_eq!(f.madam.read(0x594), Some(BUFFER));
            f.put(ACTIVE, (1 << 21) | (6 << 9)); // Both pointer-valid bits clear.
            f.put(ACTIVE + 4, 0xffff_ffff); // Invalid words must not replace pointers.
            f.put(ACTIVE + 8, 0xffff_ffff);
            f.put(ACTIVE + 16, 0xc000_0022); // Set ColrsOnly.
            f.put(ACTIVE + 36, 0xc400_0020); // Following S640 command ignored.
            let mut p = Picture::new(1);
            for n in 4..=23 {
                f.line(&mut p, n).unwrap();
            }
            let pixels = &p.working.as_ref().unwrap().pixels;
            assert_eq!(pixels[0], COLOURS[0]);
            assert_eq!(pixels[640], COLOURS[1]);
            assert_eq!(p.display, 0xc000_0022);
            assert_eq!(f.madam.read(0x594), Some(BUFFER));
        }

        #[test]
        fn nominal_clock_advances_real_counters_without_a_completion_timer() {
            //! Authority: Opera Hardware Specification, sections 2.2, 2.2.1, 2.5.
            let f = Fixture::new(false, false, false);
            let mut clio = f.clio;
            let mut madam = f.madam;
            let mut p = Picture::new(0);
            for _ in 0..794 {
                p.tick(&f.map, &mut clio, &mut madam, &f.vram, false)
                    .unwrap();
            }
            assert_eq!((clio.h_count(), clio.v_count()), (1559, 4));
            p.tick(&f.map, &mut clio, &mut madam, &f.vram, false)
                .unwrap();
            assert_eq!((clio.h_count(), clio.v_count()), (1, 5));
            assert_eq!(p.frames, 0);
            assert!(p.frame().is_none());
        }

        #[test]
        fn cpu_write_to_clut_control_switches_active_vdl() {
            //! Authority: Opera Hardware Addresses, DMA stack map p.17 (`0x580`
            //! CLUT Control vs `0x584` CLUT Video). Writing a new VDL address to
            //! `0x580` while `0x584` already holds a prior chain's next pointer
            //! must switch the next palette load to the newly written VDL.
            let mut f = Fixture::new(false, false, false);
            let mut p = Picture::new(1);
            // Seed the initial chain (`BLANK -> ACTIVE`) and advance one forced load
            // so `0x584` holds a non-zero prior link (`ACTIVE`).
            f.line(&mut p, 5).unwrap();
            assert_eq!(f.madam.read(0x584), Some(ACTIVE));

            // Build a second VDL at `NEW_VDL` linking to `NEW_NEXT` and write
            // `NEW_VDL` to `0x580` (as Portfolio's Graphics Folio does when
            // taking over from the BIOS logo VDL).
            const NEW_VDL: u32 = 0x0020_0300;
            const NEW_NEXT: u32 = 0x0020_0400;
            f.put(NEW_VDL, 16); // length 0, wait 16
            f.put(NEW_VDL + 4, BUFFER);
            f.put(NEW_VDL + 8, BUFFER);
            f.put(NEW_VDL + 12, NEW_NEXT);

            f.madam.write(0x580, NEW_VDL);
            f.line(&mut p, 5).unwrap();
            assert_eq!(f.madam.read(0x584), Some(NEW_NEXT));
        }

        #[test]
        fn invalid_sources_and_unresolved_rgb_modes_refuse_completion() {
            //! Authority: Opera Hardware Specification, sections 3.15.5, 3.15.8.
            let mut f = Fixture::new(false, false, false);
            let mut p = Picture::new(1);
            f.madam.write(0x584, 0); // DRAM is not a serial VRAM source.
            assert_eq!(f.line(&mut p, 5), Err(Error::SourceAddress(0)));
            assert!(p.frame().is_none());
            let mut f = Fixture::new(false, false, false);
            let mut p = Picture::new(1);
            f.put(ACTIVE + 16, 0xc400_0020); // Surprise-640 mode requested.
            for n in 4..=21 {
                f.line(&mut p, n).unwrap();
            }
            assert_eq!(
                f.line(&mut p, 22),
                Err(Error::UnsupportedDisplay(0xc400_0020))
            );
            assert!(p.frame().is_none());
        }

        #[test]
        fn repeated_scanout_row_reflects_palette_and_dma_changes() {
            let mut f = Fixture::new(false, false, false);
            let mut p = Picture::new(1);
            p.control = 1 << 21;
            p.display = 0xc001_002c;
            f.clio.load_clut_word(0x0130_3030);
            f.clio.load_clut_word(0xe010_2030);

            for (previous_pen, dma, expected) in [
                (0x0210_1010, true, [40; 3]),
                (0x0210_1010, true, [40; 3]),
                (0x0220_2020, true, [44; 3]),
                (0x0220_2020, false, [0x10, 0x20, 0x30]),
                (0x0220_2020, true, [44; 3]),
            ] {
                f.clio.load_clut_word(previous_pen);
                f.clio.finish_clut_line();
                f.clio.load_clut_word(0x0210_1010);
                f.madam.write(0x590, BUFFER);
                f.madam.write(0x594, BUFFER);
                f.madam.write(8, (1 << 13) | (u32::from(dma) << 14));
                f.line(&mut p, 22).unwrap();
                assert_eq!(p.working.as_ref().unwrap().pixels[0], expected);
                f.field(&mut p);
                f.field(&mut p);
            }

            p.display |= 1 << 26; // S640 is unsupported even if the PENs are unchanged.
            f.madam.write(0x590, BUFFER);
            f.madam.write(0x594, BUFFER);
            assert_eq!(
                f.line(&mut p, 22),
                Err(Error::UnsupportedDisplay(p.display))
            );
        }

        #[test]
        fn enabled_interpolation_weaves_interpolated_two_field_picture() {
            //! Authority: Opera Hardware Specification, sections 3.15.5, 3.15.8.
            let mut f = Fixture::new(false, false, false);
            let mut p = Picture::new(1);
            f.put(ACTIVE + 16, 0xc001_002c); // Normal H and V interpolation enabled.
            for field in 0..2 {
                for n in 4..=261 {
                    f.line(&mut p, n).unwrap();
                }
                if field < 1 {
                    f.field(&mut p);
                }
            }
            assert_eq!(p.frames, 1);
            let frame = p.frame().expect("interpolated picture published");
            assert_eq!(frame.height, 480);
            // First scanline pixel disables horizontal interpolation; vertical
            // interpolator blends current (COLOURS[0]) and previous (0).
            assert_eq!(
                frame.pixels[0],
                [
                    ((3 * u16::from(COLOURS[0][0]) + 2) / 4) as u8,
                    ((3 * u16::from(COLOURS[0][1]) + 2) / 4) as u8,
                    ((3 * u16::from(COLOURS[0][2]) + 2) / 4) as u8,
                ]
            );
        }
    }
}

/// Explicit host capture of literal pixels at caller-resolved byte addresses.
pub struct Scanout {
    frame: Framebuffer,
    addresses: Vec<u32>,
    period: NonZeroU32,
    phase: u32,
    frames: u64,
}

impl Scanout {
    pub fn frame(&self) -> &Framebuffer {
        //! Authority: Brief 015, literal frame extraction is project wiring.
        &self.frame
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AccessRecord {
    pub cycle: u64,
    pub address: u32,
    pub width: Width,
    pub outcome: Outcome,
    pub device: memory::Device,
    pub offset: u32,
    pub write: bool,
    pub value: u32,
}

/// Board cycles the CPU may run ahead of the board in an overclock mode.
///
/// Authority: host scheduling for overclock modes only (CLEAN-ROOM.md
/// section 6); not the documented machine.
const BLOCK_QUANTUM: u32 = 64;

/// The full fallback interpreter's bus in overclock mode.
struct OverclockBus<'a>(&'a mut Board);

impl arm60::Bus for OverclockBus<'_> {
    /// Retain the regular board routing for data accesses.
    #[inline]
    fn access(&mut self, access: arm60::Access) -> arm60::Reply {
        self.0.access(access)
    }

    /// Avoid constructing and decoding a general access for linear DRAM fetches.
    ///
    /// Authority: host enhancement for overclock modes only (CLEAN-ROOM.md section 6); not the documented machine.
    #[inline]
    fn fetch(&mut self, address: u32, cycle: arm60::Cycle, privileged: bool) -> arm60::Reply {
        let board = &mut self.0;
        let chips = &board.chips;
        if address < board.fast_dram_len
            && !chips.rom_overlay
            && !chips.madam.cel_pending
            && !board.reset_in_progress()
            && (board.ram_config_cache.0, board.ram_config_cache.1)
                == (chips.madam.words[1], chips.madam.words[8 / 4])
        {
            let offset = address as usize;
            let data = decode(
                chips.dram[offset..offset + 4].try_into().unwrap(),
                chips.big_endian,
            );
            return board.finish_fast_cpu_access(data, address, cycle, false);
        }
        board.fetch(address, cycle, privileged)
    }

    /// Keep internal cycles on the same board clock.
    fn internal(&mut self, address: u32, cycles: u32) {
        self.0.internal(address, cycles);
    }
}

/// The ARM bus adapter owns the memory bus and the clocked chips so each
/// reported CPU cycle can advance them without borrowing the CPU twice.
pub struct Board {
    pub bus: memory::Bus,
    /// Which code writes VRAM, bucketed by program counter at 256-byte
    /// granularity. A picture written by the CPU rather than drawn by the
    /// cel engine is attributed here. Diagnostic only.
    pub vram_writers: Box<[u64; 0x2000]>,
    /// Whether to attribute VRAM stores to the code making them. Off by
    /// default: the attribution costs a second address decode per store.
    vram_attribution: bool,
    /// The instruction the CPU is executing, handed down so a VRAM write
    /// can be attributed to the code making it. Diagnostic only; nothing
    /// emulated reads it.
    pub current_pc: u32,
    pub chips: Chips,
    timing: Timing,
    timer_phase: u32,
    /// A tick of bus-cycle length not yet delivered to the board, which
    /// advances in whole 12.5 MHz cycles of two ticks.
    tick_debt: u32,
    /// Overclock, a host choice that is not the documented machine. Zero is
    /// off. At 1 the other bus requesters cost the CPU no time; at 2 the
    /// CPU's own bus cycles are all the two-tick cycle as well.
    overclock: u32,
    /// Board cycles the CPU has used that the board has not yet been
    /// advanced for. Only ever nonzero in an overclock mode, between a
    /// CPU access to RAM or ROM and the next flush.
    owed: u32,
    /// The CPU's last cycle was internal, so the next access was decoded
    /// during it.
    after_internal: bool,
    /// Another requester has had the bus since the CPU's last access, so
    /// the memory address must be re-established for the CPU.
    bus_returned: bool,
    /// Board cycles until CLIO can request its next DMA burst.
    clio_dma_gap: u8,
    /// Host-side queue of stereo DAC samples latched at each 44.1 kHz sample
    /// boundary while `AUDOUT.ENABLE` is set. Write-only from the machine's
    /// perspective; nothing emulated reads it.
    audio_out: Vec<crate::audio::mix::Stereo>,
    video_phase: u32,
    cycles: u64,
    scanout: Option<Scanout>,
    picture: Option<picture::Picture>,
    reset: Option<ResetProcess>,
    watchdog_active: Option<bool>,
    instruction_address: Option<u32>,
    access_trace_enabled: bool,
    access_trace: Vec<AccessRecord>,
    // The RAM-set decode is a pure function of two MADAM words; both change
    // only through CPU writes, so the decode is cached by those words.
    ram_config_cache: (u32, u32, Option<crate::madam::ram_sets::Config>),
    // Direct linear RAM bounds derived from `ram_config_cache` and `bus.map()`:
    // `[0, fast_dram_len)` -> DRAM at same offset; `[fast_vram_start, fast_vram_end)`
    // -> VRAM at `addr - fast_vram_start`.
    fast_dram_len: u32,
    fast_vram_start: u32,
    fast_vram_end: u32,
}

fn compute_fast_ram(
    map: &MemoryMap,
    dram_len: u32,
    vram_len: u32,
    config: Option<crate::madam::ram_sets::Config>,
) -> (u32, u32, u32) {
    let dram_base = map
        .window(memory::Device::Dram)
        .map_or(memory::DRAM_ADDR, |w| w.base);
    let vram_base = map
        .window(memory::Device::Vram)
        .map_or(memory::VRAM_ADDR, |w| w.base);
    if dram_base != 0 {
        return (0, 0, 0);
    }
    match config {
        None => {
            let fast_dram = dram_len.min(memory::ROM_ADDR);
            let (vs, ve) = if vram_len > 0 && vram_base >= fast_dram {
                (
                    vram_base,
                    vram_base.saturating_add(vram_len).min(memory::ROM_ADDR),
                )
            } else {
                (0, 0)
            };
            (fast_dram, vs, ve)
        }
        Some(cfg) => {
            let phys = crate::madam::ram_sets::Physical::from_totals(dram_len, vram_len);
            let fast_dram = if cfg.dram_set2 == phys.dram_set2 && cfg.dram_set3 == phys.dram_set3 {
                cfg.dram_set2.saturating_add(cfg.dram_set3)
            } else {
                0
            };
            let cfg_dram_total = cfg.dram_set2.saturating_add(cfg.dram_set3);
            let (vs, ve) = if vram_len > 0
                && cfg.vram_set0 == phys.vram_set0
                && cfg.vram_set1 == phys.vram_set1
            {
                (
                    cfg_dram_total,
                    cfg_dram_total
                        .saturating_add(cfg.vram_set0)
                        .saturating_add(cfg.vram_set1),
                )
            } else {
                (0, 0)
            };
            (fast_dram, vs, ve)
        }
    }
}

impl Board {
    /// A reset is under way (waiting for its CPU cycle, or held), so the
    /// board must be single-stepped. A released reset leaves the record in
    /// place but asks nothing of the cycle.
    fn reset_in_progress(&self) -> bool {
        self.reset
            .as_ref()
            .is_some_and(|reset| reset.phase() != ResetPhase::Released)
    }

    fn reset_held(&self) -> bool {
        //! Authority: Opera Hardware Specification (1993-08-18), section 6.1.
        self.reset
            .as_ref()
            .is_some_and(|reset| reset.phase() == ResetPhase::Held)
    }

    fn begin_reset(&mut self, kind: ResetKind) -> Result<(), &'static str> {
        //! Authority: Opera Hardware Specification (1993-08-18), sections 6.1–6.1.1.
        // Section 6.1 requires R to recover a DR stuck without a CPU cycle.
        // Otherwise event priority is unspecified: reject overlapping events.
        if self.reset.as_ref().is_some_and(|reset| {
            reset.phase() != ResetPhase::Released
                && !(kind == ResetKind::Reset && reset.phase() == ResetPhase::WaitingForCpuCycle)
        }) {
            return Err("reset already pending or held");
        }
        let bits = self
            .chips
            .clio
            .read(memory::CLIO_ADDR + clio::offsets::CSTATBITS);
        let status = ResetStatus {
            ponbit: bits & 1 != 0,
            rodbit: bits & 2 != 0,
            diagresbit: self.chips.madam.words[0x28 / 4] & 1 != 0,
            dipires: bits & 0x40 != 0,
        };
        self.reset = Some(reset(kind, status, self.watchdog_active));
        if self.reset_held() {
            self.enter_reset();
        }
        Ok(())
    }

    fn enter_reset(&mut self) {
        //! Authority: Opera Hardware Specification (1993-08-18), section 6.1;
        //! Opera Hardware Addresses, sections 2.1 and 2.4, (R)/(DR)/(SR) markers.
        let reset = self.reset.as_ref().unwrap();
        if matches!(reset.kind, ResetKind::Reset | ResetKind::RollOverDoggie) {
            self.bus.clear_abort_bits();
            self.chips.clio.reset();
            self.chips.dsp.reset();
            self.chips.madam.reset();
            // The reset process repeats the CBR to both VRAM banks, so the
            // mode latch does not survive a reset.
            self.chips.sport.reset();
        } else {
            // DR/SR clear CEL activity, not the retained register bank.
            // DIP shares the MADAM SR path, but preserves DIAGRESBIT.
            self.chips.madam.words[0x28 / 4] &= !0xf0;
            self.chips.madam.cel_next = None;
        }
        self.chips.madam.discard_all_internal(None);
        // Cause bits change at release, even when a chip's standalone reset
        // routine chose to clear them. No synthetic ROM status-clearing step.
        let status = reset.status;
        self.chips.clio.apply_reset_status(
            u32::from(status.ponbit)
                | (u32::from(status.rodbit) << 1)
                | (u32::from(status.dipires) << 6),
            false,
        );
        self.chips.madam.words[0x28 / 4] =
            (self.chips.madam.words[0x28 / 4] & !1) | u32::from(status.diagresbit);
        if let Some(picture) = &mut self.picture {
            // Reset video phase is unspecified; discard partial/published host frames.
            picture.reset((self.chips.clio.v_count() >> 11) as u8);
        }
        self.chips.rom_overlay = true;
        // AMY/refresh/TMUXSEL have no running devices here. Their specified
        // held controls remain observable through DuringReset, not new chips.
    }

    /// Count a VRAM store against the 256-byte page of code that made it.
    ///
    /// Host instrumentation only, read by `examples/counters_probe`; nothing
    /// in the machine reads it, so it can neither change behaviour nor
    /// timing. Kept out of line because the decode it needs is not otherwise
    /// on the store path.
    #[inline(never)]
    fn attribute_vram_write(&mut self, address: u32) {
        if matches!(
            self.bus.map().resolve(address).map(|r| r.device),
            Some(memory::Device::Vram)
        ) {
            let slot = ((self.current_pc >> 8) as usize) & 0x1fff;
            self.vram_writers[slot] = self.vram_writers[slot].saturating_add(1);
        }
    }

    fn cpu_cycle_end(&mut self) {
        //! Authority: Opera Hardware Specification (1993-08-18), section 6.1, DR/SR/DIP.
        if let Some(reset) = &mut self.reset {
            if reset.phase() == ResetPhase::WaitingForCpuCycle {
                reset.cpu_cycle_end();
                self.enter_reset();
            }
        }
    }

    fn advance(&mut self, cycles: u64) {
        //! Authority: Brief 015, machine.run; CLEAN-ROOM.md, section 6.
        //! Opera Hardware Specification (1993-08-18), section 2.5, p.29.
        // Project order: timer, beam, capture. No inferred clock ratios.
        for _ in 0..cycles {
            self.advance_one();
        }
    }

    /// One cycle of the board: exactly the body of `advance`'s loop.
    ///
    /// Every bus cycle advances the board by one, and that one call carried a
    /// `for _ in 0..1` whose counter, bound and back edge were 21 of the 73
    /// host instructions the cycle cost. The loop belongs to `advance`, not to
    /// the cycle, so it stays in `advance` and the cycle is this.
    fn advance_one(&mut self) {
        //! Authority: Brief 015, machine.run; CLEAN-ROOM.md, section 6.
        //! Opera Hardware Specification (1993-08-18), section 2.5, p.29.
        self.cycles = self.cycles.wrapping_add(1);
        // No clock ratio to Tick/MCLK is specified: hold advancement is
        // delivered explicitly, never inferred from CPU or host cycles.
        if self.reset_held() {
            return;
        }
        if let Some(period) = self.timing.timer_period {
            self.timer_phase += 1;
            if self.timer_phase == period.get() {
                self.timer_phase = 0;
                self.chips.clio.tick_timers();
            }
        } else {
            // M25M is 25 MHz while the ARM60 is 12.5 MHz: one CPU cycle
            // supplies two system ticks. The timer stack consumes 64 ticks,
            // followed by the programmed Slack interval.
            // These registers are plain stored words: the per-cycle loop
            // reads them without the bus transaction's side-effect path.
            let slack = self.chips.clio.slack();
            let timer_enabled =
                self.chips.clio.timer_control(0) != 0 || self.chips.clio.timer_control(1) != 0;
            if slack != 0 || timer_enabled {
                let period = 64 + slack;
                self.timer_phase += 2;
                if self.timer_phase >= period {
                    self.timer_phase -= period;
                    self.chips.clio.tick_timers();
                }
            }
        }
        self.service_expansion_dma();
        if self.chips.clio.dspp_gw() & 1 != 0 || self.chips.clio.audio_out_enabled() {
            self.service_dspp();
        }
        self.service_audio_dma();
        if let Some(picture) = &mut self.picture {
            if let Err(error) = picture.tick(
                self.bus.map(),
                &mut self.chips.clio,
                &mut self.chips.madam,
                &self.chips.vram,
                self.chips.big_endian,
            ) {
                self.chips.stopped.get_or_insert(Stop::Picture(error));
            }
        } else if let Some(video) = self.timing.video {
            self.video_phase += 1;
            if self.video_phase == video.period.get() {
                self.video_phase = 0;
                // Each due video period still advances one H count here;
                // CLIO now owns counter limits and restarts (section 2.5).
                self.chips.clio.advance_video(1);
            }
        }
        if let Some(scanout) = &mut self.scanout {
            scanout.phase += 1;
            if scanout.phase == scanout.period.get() {
                scanout.phase = 0;
                let width = usize::from(scanout.frame.picture().mode.width);
                for (index, address) in scanout.addresses.iter().copied().enumerate() {
                    // Addresses were validated on attachment. Capture reads
                    // RAM directly: no CPU accesses, aborts or extra clocks.
                    let resolution = self.bus.map().resolve(address).unwrap();
                    let bytes = self.chips.memory(resolution.device).unwrap();
                    let offset = resolution.offset as usize;
                    let pair = [bytes[offset], bytes[offset + 1]];
                    let word = if self.chips.big_endian {
                        u16::from_be_bytes(pair)
                    } else {
                        u16::from_le_bytes(pair)
                    };
                    scanout.frame.line_mut(index / width).unwrap()[index % width] = word;
                }
                scanout.frames = scanout.frames.wrapping_add(1);
            }
        }
    }

    /// The DSPP's share of one CPU cycle: its own clock, one
    /// instruction, the audio sample edge and the folio's tick.
    ///
    /// Kept out of line deliberately. Inlined, its register pressure
    /// gave the per-cycle path a 504-byte stack frame that every
    /// cycle paid for, whether the DSPP was running or not.
    #[inline(never)]
    fn service_dspp(&mut self) {
        // The external DAC clock continues while DSP execution is disabled.
        if self.chips.clio.dspp_gw() & 1 != 0 {
            // M25M runs at 25 MHz (two system ticks per 12.5 MHz CPU cycle).
            let _ = self.chips.dsp.tick_clock_2();
            if let Err(error) = self.chips.dsp.run_ticks(2) {
                self.chips.stopped.get_or_insert(Stop::Dsp(error));
            }
            // The running program supplies both the interrupt and its payload.
            // Authority: WO 94/16383 p.16; Hardware Addresses pp.24–25,33–34.
            if self.chips.dsp.take_cpu_interrupt() {
                self.chips.clio.raise_interrupt(0, 1 << 11);
            }
        }
        if self.chips.clio.audio_out_enabled() {
            // FZ-1 Technical Guide §3-1-8; Hardware Addresses p.22.
            let (word_edge, pcm_edge) = self.chips.clio.audio_edges();
            if word_edge {
                self.chips.clio.dac_latch = self.chips.dsp.audio_output();
                self.chips.dsp.audio_clock_edge();
            }
            if pcm_edge && self.audio_out.len() < 8192 {
                self.audio_out
                    .push(self.chips.clio.dac_latch.map(|s| f64::from(s) / 32768.0));
            }
        }
    }
    /// One board cycle of a CPU access. The documented machine advances the
    /// board now; an overclock mode owes the cycle to a block.
    #[inline(always)]
    fn tick_board(&mut self) {
        if self.overclock == 0 {
            self.advance_one();
        } else {
            self.owe_cycles(1);
        }
    }

    /// Overclock: note `cycles` board cycles the CPU has used, and bring the
    /// board up to date once a quantum is owed. During a reset the board is
    /// single-stepped as in the documented machine.
    ///
    /// Authority: host scheduling for overclock modes only (CLEAN-ROOM.md
    /// section 6); not the documented machine.
    #[inline]
    fn owe_cycles(&mut self, cycles: u32) {
        if self.reset_in_progress() {
            self.flush_owed();
            for _ in 0..cycles {
                self.advance_one();
            }
            return;
        }
        self.cycles = self.cycles.wrapping_add(u64::from(cycles));
        self.owed += cycles;
        if self.owed >= BLOCK_QUANTUM {
            self.flush_owed();
        }
    }

    /// Advance the board for every cycle owed. Called when the quantum is
    /// reached, before any CPU access to a device, and at the end of a run.
    ///
    /// Authority: host scheduling for overclock modes only (CLEAN-ROOM.md
    /// section 6); not the documented machine.
    #[inline]
    fn flush_owed(&mut self) {
        if self.owed != 0 {
            let cycles = std::mem::take(&mut self.owed);
            self.advance_block(cycles);
        }
    }

    /// The board for `cycles` CPU cycles in one call: each device advances
    /// by the whole span, in the order `advance_one` serves them. The cycle
    /// counter was advanced when the cycles were owed. Interleavings inside
    /// the span coarsen (a DMA burst waits for the DSPP's span, an interrupt
    /// for the span's end); every timer, video count, DSPP tick and
    /// serializer edge is still delivered.
    ///
    /// Authority: host scheduling for overclock modes only (CLEAN-ROOM.md
    /// section 6); not the documented machine.
    fn advance_block(&mut self, cycles: u32) {
        if let Some(period) = self.timing.timer_period {
            self.timer_phase += cycles;
            let due = self.timer_phase / period.get();
            self.timer_phase %= period.get();
            for _ in 0..due {
                self.chips.clio.tick_timers();
            }
        } else {
            let slack = self.chips.clio.slack();
            let timer_enabled =
                self.chips.clio.timer_control(0) != 0 || self.chips.clio.timer_control(1) != 0;
            if slack != 0 || timer_enabled {
                let period = 64 + slack;
                self.timer_phase += 2 * cycles;
                while self.timer_phase >= period {
                    self.timer_phase -= period;
                    self.chips.clio.tick_timers();
                }
            }
        }
        self.service_expansion_dma();
        let dsp_running = self.chips.clio.dspp_gw() & 1 != 0;
        let serializing = self.chips.clio.audio_out_enabled();
        if dsp_running || serializing {
            self.service_dspp_block(cycles, dsp_running, serializing);
        }
        self.service_audio_dma_block(cycles);
        if let Some(picture) = &mut self.picture {
            if let Err(error) = picture.tick_cycles(
                cycles,
                self.bus.map(),
                &mut self.chips.clio,
                &mut self.chips.madam,
                &self.chips.vram,
                self.chips.big_endian,
            ) {
                self.chips.stopped.get_or_insert(Stop::Picture(error));
            }
        } else if let Some(video) = self.timing.video {
            self.video_phase += cycles;
            let due = self.video_phase / video.period.get();
            self.video_phase %= video.period.get();
            self.chips.clio.advance_video(due);
        }
        if let Some(scanout) = &mut self.scanout {
            scanout.phase += cycles;
            let due = scanout.phase / scanout.period.get();
            scanout.phase %= scanout.period.get();
            if due != 0 {
                let width = usize::from(scanout.frame.picture().mode.width);
                for (index, address) in scanout.addresses.iter().copied().enumerate() {
                    let resolution = self.bus.map().resolve(address).unwrap();
                    let bytes = self.chips.memory(resolution.device).unwrap();
                    let offset = resolution.offset as usize;
                    let pair = [bytes[offset], bytes[offset + 1]];
                    let word = if self.chips.big_endian {
                        u16::from_be_bytes(pair)
                    } else {
                        u16::from_le_bytes(pair)
                    };
                    scanout.frame.line_mut(index / width).unwrap()[index % width] = word;
                }
                scanout.frames = scanout.frames.wrapping_add(u64::from(due));
            }
        }
    }

    /// The DSPP's and the serializer's share of a block of cycles: the DSPP
    /// runs between serializer edges, each edge is delivered where it falls.
    #[inline(never)]
    fn service_dspp_block(&mut self, cycles: u32, dsp_running: bool, serializing: bool) {
        let mut left = cycles;
        while left != 0 {
            let to_edge = if serializing {
                self.chips.clio.cycles_to_audio_edge()
            } else {
                u32::MAX
            };
            let span = to_edge.min(left);
            if dsp_running {
                self.run_dsp_cycles(span);
            }
            left -= span;
            if !serializing {
                continue;
            }
            if span < to_edge {
                self.chips.clio.skip_audio_cycles(span);
                continue;
            }
            self.chips.clio.skip_audio_cycles(span - 1);
            let (word_edge, pcm_edge) = self.chips.clio.audio_edges();
            if word_edge {
                self.chips.clio.dac_latch = self.chips.dsp.audio_output();
                self.chips.dsp.audio_clock_edge();
            }
            if pcm_edge && self.audio_out.len() < 8192 {
                self.audio_out
                    .push(self.chips.clio.dac_latch.map(|s| f64::from(s) / 32768.0));
            }
        }
    }

    /// The DSPP's clock and instructions for `cycles` CPU cycles, split
    /// only where the sample clock reloads.
    fn run_dsp_cycles(&mut self, mut cycles: u32) {
        while cycles != 0 {
            let quiet = self.chips.dsp.quiet_clock_cycles().min(cycles);
            let result = if quiet != 0 {
                self.chips.dsp.skip_clock_cycles(quiet);
                cycles -= quiet;
                self.chips.dsp.run_ticks_span(2 * quiet)
            } else {
                let _ = self.chips.dsp.tick_clock_2();
                cycles -= 1;
                self.chips.dsp.run_ticks(2)
            };
            if let Err(error) = result {
                self.chips.stopped.get_or_insert(Stop::Dsp(error));
            }
            if self.chips.dsp.take_cpu_interrupt() {
                self.chips.clio.raise_interrupt(0, 1 << 11);
            }
        }
    }

    /// `service_audio_dma` for each cycle of a block: the burst gap counts
    /// down across the span and every burst the gap allows is taken.
    fn service_audio_dma_block(&mut self, cycles: u32) {
        let mut left = cycles;
        loop {
            let interrupts = self.chips.dsp.take_dma_interrupts();
            if interrupts != 0 {
                self.chips.clio.raise_interrupt(0, interrupts);
            }
            if left == 0 {
                return;
            }
            if self.clio_dma_gap != 0 {
                let gap = u32::from(self.clio_dma_gap);
                if gap >= left {
                    self.clio_dma_gap -= left as u8;
                    return;
                }
                left -= gap;
                self.clio_dma_gap = 0;
            }
            let requests =
                self.chips.dsp.dma_requests() & self.chips.clio.dma_request_enable() & 0x000f_1fff;
            if requests == 0 {
                return;
            }
            self.audio_dma_words(requests);
            left -= 1;
        }
    }

    #[inline(never)]
    fn service_player_bus(&mut self) {
        //! Authority: Opera Hardware Specification, §§3.18.1–3.19.2;
        //! Opera Hardware Addresses, §2.1, p.17; §2.4, p.25 (PLYINT).
        let enabled = self.chips.madam.player_bus_enabled();
        let words = match self.chips.madam.player_bus.pending_words(enabled) {
            Ok(0) => return,
            Ok(words) => words,
            Err(_) => {
                self.chips.unsupported(memory::Device::Madam, 0x574);
                return;
            }
        };
        // OMA's infallible memory port cannot report an unfitted target. Refuse
        // the entire stream before writes if either span leaves fitted RAM.
        // DMA fault/PRIVINT timing and partial progress require controller
        // evidence; do not invent CPU aborts or return fabricated source data.
        for register in [0x570, 0x578] {
            let base = self.chips.madam.player_bus.read(register).unwrap();
            for word in 0..words {
                let address = (base + word * 4) & 0x00ff_fffc;
                let valid = self.bus.map().resolve(address).is_some_and(|resolution| {
                    matches!(
                        resolution.device,
                        memory::Device::Dram | memory::Device::Vram
                    ) && self
                        .chips
                        .memory(resolution.device)
                        .is_some_and(|bytes| resolution.offset as usize + 4 <= bytes.len())
                });
                if !valid {
                    self.chips.unsupported(memory::Device::Madam, register);
                    return;
                }
            }
        }
        let chips = &mut self.chips;
        let mut ram = PlayerRam {
            map: self.bus.map(),
            dram: &mut chips.dram,
            vram: &mut chips.vram,
            big_endian: chips.big_endian,
        };
        // Functional policy: service after a delivered MADAM write, completing
        // all one-word exchanges before returning. Field timing, arbiter
        // latency and competing DMA are not modelled. The bus time is
        // charged: each exchange is a player to RAM write, 7 ticks, and a
        // RAM read for the player, 5 (Opera Hardware Specification,
        // section 3.21 p.103).
        chips.madam.bus_hold_x9 += u64::from(words) * (7 + 5) * 9;
        if chips
            .madam
            .player_bus
            .transfer(enabled, &mut ram)
            .expect("validated control-port length")
        {
            chips.clio.raise_interrupt(1, 1);
        }
    }

    /// Request-driven DSPP DMA, independent of the DAC and DSP execution gate.
    /// Authority: Opera Hardware Specification §§3.13.4,3.18.1–3.18.3,
    /// pp.75,93–96; WO 94/16383 pp.22–24. Arbitration latency is still a
    /// functional model; this does not claim a measured bus-cycle schedule.
    #[inline(always)]
    fn service_audio_dma(&mut self) {
        let interrupts = self.chips.dsp.take_dma_interrupts();
        if interrupts != 0 {
            self.chips.clio.raise_interrupt(0, interrupts);
        }
        if self.clio_dma_gap != 0 {
            self.clio_dma_gap -= 1;
            return;
        }
        let requests =
            self.chips.dsp.dma_requests() & self.chips.clio.dma_request_enable() & 0x000f_1fff;
        if requests != 0 {
            self.audio_dma_words(requests);
        }
    }

    /// One CLIO DMA burst, for the lowest requesting channel.
    ///
    /// Authority: Opera Hardware Specification, section 3.18 p.92: "The
    /// CLIO DMA request process is not double buffered. There is a 14 tick
    /// delay between the receipt of the last transfer of a DMA burst and
    /// the receipt of the first transfer of the next burst"; burst rates of
    /// 12 bytes every 9 ticks RAM to CLIO and every 11 ticks CLIO to RAM;
    /// section 3.21 p.103 (non-sequential RAM read 5 ticks, CLIO to RAM
    /// write 7, sequential 2). Which channel goes first when several
    /// request is not stated; the lowest-numbered is taken.
    #[inline(never)]
    fn audio_dma_words(&mut self, requests: u32) {
        {
            let chan = requests.trailing_zeros() as usize;
            let base = chan * 4;
            let mut words = 0u64;
            // A request is a burst of up to three words. EOL ends the burst,
            // including a loop reload (§3.18.2: looping causes a page break).
            for _ in 0..3 {
                let len = self.chips.madam.oma_stack[base + 1] & 0x00ff_fffc;
                if len & 0x0080_0000 != 0 {
                    self.chips.dsp.stop_dma(chan);
                    break;
                }
                if chan >= 16 && self.chips.dsp.output_words(chan - 16) < 2 {
                    break;
                }
                let address = self.chips.madam.oma_stack[base] & 0x00ff_fffc;
                let Some(resolution) = self.bus.map().resolve(address) else {
                    self.chips.dsp.stop_dma(chan);
                    break;
                };
                let device = resolution.device;
                let offset = resolution.offset as usize;
                if !matches!(device, memory::Device::Dram | memory::Device::Vram)
                    || self
                        .chips
                        .memory(device)
                        .map_or(true, |bytes| offset + 4 > bytes.len())
                {
                    self.chips.dsp.stop_dma(chan);
                    break;
                }
                if chan < 13 {
                    let bytes = self.chips.memory(device).unwrap();
                    let first = [bytes[offset], bytes[offset + 1]];
                    let second = [bytes[offset + 2], bytes[offset + 3]];
                    let samples = if self.chips.big_endian {
                        [u16::from_be_bytes(first), u16::from_be_bytes(second)]
                    } else {
                        [u16::from_le_bytes(first), u16::from_le_bytes(second)]
                    };
                    for sample in samples {
                        self.chips.dsp.push_dma_word(chan, sample);
                    }
                    self.chips.dsp.counters.dma_words_in += 1;
                } else {
                    let first = self.chips.dsp.pop_output(chan - 16);
                    let second = self.chips.dsp.pop_output(chan - 16);
                    let raw = if self.chips.big_endian {
                        [first.to_be_bytes(), second.to_be_bytes()]
                    } else {
                        [first.to_le_bytes(), second.to_le_bytes()]
                    };
                    let bytes = match device {
                        memory::Device::Dram => &mut self.chips.dram,
                        memory::Device::Vram => &mut self.chips.vram,
                        _ => unreachable!("DMA RAM span validated"),
                    };
                    bytes[offset..offset + 2].copy_from_slice(&raw[0]);
                    bytes[offset + 2..offset + 4].copy_from_slice(&raw[1]);
                }
                words += 1;
                self.chips.madam.oma_stack[base] = (address + 4) & 0x00ff_fffc;
                self.chips.madam.oma_stack[base + 1] = len.wrapping_sub(4) & 0x00ff_fffc;
                if len == 0 {
                    let looping = self.chips.madam.oma_stack[base + 2] != 0;
                    if looping {
                        self.chips.madam.oma_stack[base] = self.chips.madam.oma_stack[base + 2];
                        self.chips.madam.oma_stack[base + 1] = self.chips.madam.oma_stack[base + 3];
                    } else {
                        self.chips.dsp.stop_dma(chan);
                    }
                    if chan < 13 {
                        let bit = 1 << (16 + chan);
                        if self
                            .chips
                            .clio
                            .read(memory::CLIO_ADDR + clio::offsets::SET_MODE)
                            & bit
                            != 0
                        {
                            self.chips.clio.raise_interrupt(0, bit);
                        } else if !looping {
                            self.chips.dsp.defer_dma_interrupt(chan);
                        }
                    } else {
                        self.chips.clio.raise_interrupt(0, 1 << (12 + chan - 16));
                    }
                    break;
                }
            }
            if words != 0 {
                let first = if chan < 13 { 5 } else { 7 };
                self.chips.madam.bus_hold_x9 += (first + 2 * (words - 1)) * 9;
                // Fourteen ticks: seven board cycles.
                self.clio_dma_gap = 7;
            }
        }
    }

    /// The cheap question, asked every cycle: is there an expansion
    /// transfer to do? The transfer itself is cold and stays out of line.
    #[inline(always)]
    fn service_expansion_dma(&mut self) {
        if !self.chips.clio.expansion_dma_ready() {
            return;
        }
        self.expansion_dma_transfer();
    }

    #[inline(never)]
    fn expansion_dma_transfer(&mut self) {
        //! Authority: Opera Hardware Addresses (1993-10-20), section 2.1, p.17
        //! (`DMAto/fromEXP0`), and section 2.4, pp.24,29-31 (`DMAREQEN`,
        //! `XFRCNT`, expansion DMA control); Brief 050.
        const EXP0_CURRENT_ADDRESS: usize = (0x0540 - 0x0400) / 4;
        const EXP0_REMAINING_LENGTH: usize = (0x0544 - 0x0400) / 4;

        let transfer_count = self.chips.clio.expansion_transfer_count() as usize;
        let available = self.chips.clio.expansion_dma_available();
        let bytes = transfer_count.min(available);
        if bytes == 0 {
            return;
        }

        let address = self.chips.madam.oma_stack[EXP0_CURRENT_ADDRESS] & 0x00ff_fffc;
        // Refuse a whole unavailable RAM span before consuming the device FIFO.
        // The corpus does not define partial-expansion-DMA fault handling.
        for byte in 0..bytes {
            let Some(resolution) = self.bus.map().resolve(address.wrapping_add(byte as u32)) else {
                return;
            };
            let fitted = match resolution.device {
                memory::Device::Dram => (resolution.offset as usize) < self.chips.dram.len(),
                memory::Device::Vram => (resolution.offset as usize) < self.chips.vram.len(),
                _ => false,
            };
            if !fitted {
                return;
            }
        }
        let mut payload = Vec::with_capacity(bytes);
        for _ in 0..bytes {
            let Some(byte) = self.chips.clio.take_expansion_dma_byte() else {
                return;
            };
            payload.push(byte);
        }
        for (offset, value) in payload.into_iter().enumerate() {
            let resolution = self
                .bus
                .map()
                .resolve(address.wrapping_add(offset as u32))
                .expect("validated expansion DMA address");
            match resolution.device {
                memory::Device::Dram => self.chips.dram[resolution.offset as usize] = value,
                memory::Device::Vram => self.chips.vram[resolution.offset as usize] = value,
                _ => unreachable!("validated expansion DMA target"),
            }
        }

        // CLIO to RAM in bursts of three words: 7 ticks for the first write
        // of a burst and 2 for each that follows (Opera Hardware
        // Specification, section 3.18 p.92 and section 3.21 p.103).
        let words = (bytes as u64).div_ceil(4);
        let (bursts, rest) = (words / 3, words % 3);
        let last = if rest == 0 { 0 } else { 7 + 2 * (rest - 1) };
        self.chips.madam.bus_hold_x9 += (bursts * 11 + last) * 9;

        let transferred = bytes as u32;
        self.chips.madam.oma_stack[EXP0_CURRENT_ADDRESS] =
            address.wrapping_add(transferred) & 0x00ff_fffc;
        self.chips.madam.oma_stack[EXP0_REMAINING_LENGTH] = self.chips.madam.oma_stack
            [EXP0_REMAINING_LENGTH]
            .saturating_sub((transferred + 3) & !3)
            & 0x00ff_fffc;
        let remaining = self
            .chips
            .clio
            .expansion_transfer_count()
            .saturating_sub(transferred);
        self.chips.clio.set_expansion_transfer_count(remaining);
        if remaining == 0 {
            self.chips.clio.complete_expansion_dma();
        }
    }

    #[cold]
    #[inline(never)]
    fn refresh_ram_config(&mut self, key: (u32, u32)) {
        let decoded =
            crate::madam::ram_sets::Config::from_registers(self.chips.madam.revision, key.0, key.1);
        self.ram_config_cache = (key.0, key.1, decoded);
        let (fd, vs, ve) = compute_fast_ram(
            self.bus.map(),
            self.chips.dram.len() as u32,
            self.chips.vram.len() as u32,
            decoded,
        );
        self.fast_dram_len = fd;
        self.fast_vram_start = vs;
        self.fast_vram_end = ve;
    }

    #[inline]
    fn transfer(&mut self, access: Access, write: Option<u32>) -> memory::Response {
        //! Authority: Opera Hardware Addresses, section 1.0; Brief 015, loop order.
        //! Authority: Opera Hardware Specification (1993-08-18), sections 2.3.1 and 6.1.
        if self.reset_held() {
            self.tick_board();
            // Ignored strobes produce no bus effects. Zero is only a host
            // placeholder while an already-started instruction unwinds.
            return memory::Response {
                data: 0,
                outcome: Outcome::Unmapped,
            };
        }
        let addr = access.address;
        if addr < memory::ROM_ADDR {
            let key = (self.chips.madam.words[1], self.chips.madam.words[8 / 4]);
            if (self.ram_config_cache.0, self.ram_config_cache.1) != key {
                self.refresh_ram_config(key);
            }
            if addr < self.fast_dram_len {
                match (write, access.width) {
                    (None, Width::Word) if !self.chips.rom_overlay && addr & 3 == 0 => {
                        let off = addr as usize;
                        let data = decode(
                            self.chips.dram[off..off + 4].try_into().unwrap(),
                            self.chips.big_endian,
                        );
                        self.tick_board();
                        return memory::Response {
                            data,
                            outcome: Outcome::Delivered {
                                device: memory::Device::Dram,
                                offset: addr,
                            },
                        };
                    }
                    (Some(value), Width::Word) if addr & 3 == 0 => {
                        let off = addr as usize;
                        self.chips.dram[off..off + 4]
                            .copy_from_slice(&encode(value, self.chips.big_endian));
                        if addr < 0x0010_0000 {
                            self.chips.rom_overlay = false;
                        }
                        self.tick_board();
                        return memory::Response {
                            data: 0,
                            outcome: Outcome::Delivered {
                                device: memory::Device::Dram,
                                offset: addr,
                            },
                        };
                    }
                    (None, Width::Byte) if !self.chips.rom_overlay => {
                        let data = u32::from(self.chips.dram[addr as usize]);
                        self.tick_board();
                        return memory::Response {
                            data,
                            outcome: Outcome::Delivered {
                                device: memory::Device::Dram,
                                offset: addr,
                            },
                        };
                    }
                    (Some(value), Width::Byte) => {
                        self.chips.dram[addr as usize] = value as u8;
                        if addr < 0x0010_0000 {
                            self.chips.rom_overlay = false;
                        }
                        self.tick_board();
                        return memory::Response {
                            data: 0,
                            outcome: Outcome::Delivered {
                                device: memory::Device::Dram,
                                offset: addr,
                            },
                        };
                    }
                    _ => {}
                }
            } else if addr >= self.fast_vram_start && addr < self.fast_vram_end {
                let offset = addr - self.fast_vram_start;
                match (write, access.width) {
                    (None, Width::Word) if !self.chips.rom_overlay && addr & 3 == 0 => {
                        let off = offset as usize;
                        let data = decode(
                            self.chips.vram[off..off + 4].try_into().unwrap(),
                            self.chips.big_endian,
                        );
                        self.tick_board();
                        return memory::Response {
                            data,
                            outcome: Outcome::Delivered {
                                device: memory::Device::Vram,
                                offset,
                            },
                        };
                    }
                    (Some(value), Width::Word) if addr & 3 == 0 => {
                        let off = offset as usize;
                        self.chips.vram[off..off + 4]
                            .copy_from_slice(&encode(value, self.chips.big_endian));
                        if addr < 0x0010_0000 {
                            self.chips.rom_overlay = false;
                        }
                        self.tick_board();
                        return memory::Response {
                            data: 0,
                            outcome: Outcome::Delivered {
                                device: memory::Device::Vram,
                                offset,
                            },
                        };
                    }
                    (None, Width::Byte) if !self.chips.rom_overlay => {
                        let data = u32::from(self.chips.vram[offset as usize]);
                        self.tick_board();
                        return memory::Response {
                            data,
                            outcome: Outcome::Delivered {
                                device: memory::Device::Vram,
                                offset,
                            },
                        };
                    }
                    (Some(value), Width::Byte) => {
                        self.chips.vram[offset as usize] = value as u8;
                        if addr < 0x0010_0000 {
                            self.chips.rom_overlay = false;
                        }
                        self.tick_board();
                        return memory::Response {
                            data: 0,
                            outcome: Outcome::Delivered {
                                device: memory::Device::Vram,
                                offset,
                            },
                        };
                    }
                    _ => {}
                }
            }
        } else if write.is_none()
            && addr >= memory::ROM_ADDR
            && addr < memory::ROM_ADDR + self.chips.rom.len() as u32
        {
            let offset = addr - memory::ROM_ADDR;
            match access.width {
                Width::Word if addr & 3 == 0 => {
                    let off = offset as usize;
                    let data = decode(
                        self.chips.rom[off..off + 4].try_into().unwrap(),
                        self.chips.big_endian,
                    );
                    self.tick_board();
                    return memory::Response {
                        data,
                        outcome: Outcome::Delivered {
                            device: memory::Device::Rom,
                            offset,
                        },
                    };
                }
                Width::Byte => {
                    let data = u32::from(self.chips.rom[offset as usize]);
                    self.tick_board();
                    return memory::Response {
                        data,
                        outcome: Outcome::Delivered {
                            device: memory::Device::Rom,
                            offset,
                        },
                    };
                }
                _ => {}
            }
        }
        self.transfer_slow(access, write)
    }

    /// Everything `transfer` does not serve from fitted RAM or ROM directly:
    /// the chips, the overlay, and the faults. Out of line so the common RAM
    /// cycle does not pay for this body's frame.
    #[inline(never)]
    fn transfer_slow(&mut self, access: Access, write: Option<u32>) -> memory::Response {
        // A device access: the board catches up with the CPU first.
        self.flush_owed();
        let mut routed = access;
        let mut unpopulated_ram = false;
        if write.is_none() && self.chips.rom_overlay && access.address < memory::ROM_ADDR {
            // Entire 48 MiB RAM range reads ROM, including unfitted RAM.
            // Fitted ROM size is unknown: use the existing aperture capacity.
            routed.address = memory::ROM_ADDR + access.address % self.chips.rom.len() as u32;
        } else if access.address < memory::ROM_ADDR {
            use crate::madam::ram_sets::{self, Physical, Resolution, Set};
            let config = self.ram_config_cache.2;
            let physical =
                Physical::from_totals(self.chips.dram.len() as u32, self.chips.vram.len() as u32);
            match ram_sets::resolve(config, physical, access.address) {
                Resolution::Unconfigured => {}
                Resolution::Unpopulated | Resolution::Outside => {
                    unpopulated_ram = true;
                }
                Resolution::Mapped {
                    set,
                    physical_offset,
                } => {
                    let dram_base = self
                        .bus
                        .map()
                        .window(memory::Device::Dram)
                        .map_or(memory::DRAM_ADDR, |w| w.base);
                    let vram_base = self
                        .bus
                        .map()
                        .window(memory::Device::Vram)
                        .map_or(memory::VRAM_ADDR, |w| w.base);
                    routed.address = match set {
                        Set::Dram2 => dram_base + physical_offset,
                        Set::Dram3 => dram_base + physical.dram_set2 + physical_offset,
                        Set::Vram0 => vram_base + physical_offset,
                        Set::Vram1 => vram_base + physical.vram_set0 + physical_offset,
                    };
                }
            }
        }
        let mut response = if unpopulated_ram {
            // Unpopulated/outside RAM windows yield zero and ignore writes.
            memory::Response {
                data: 0,
                outcome: Outcome::Unmapped,
            }
        } else {
            match write {
                Some(value) => self.bus.write(routed, value, &mut self.chips),
                None => self.bus.read(routed, &mut self.chips),
            }
        };
        if self.chips.xbus_denied {
            // A denied DIPIR-protected cycle reaches no endpoint and times
            // out on the bus (CLIOT): the CPU takes a data abort.
            self.chips.xbus_denied = false;
            response = memory::Response {
                data: 0,
                outcome: self.bus.abort(memory::Abort::Cliot),
            };
        }
        if self.access_trace_enabled {
            if let Some(resolution) = self.bus.map().resolve(routed.address) {
                if !matches!(
                    resolution.device,
                    memory::Device::Dram | memory::Device::Vram | memory::Device::Rom
                ) {
                    self.access_trace.push(AccessRecord {
                        cycle: self.cycles,
                        address: access.address,
                        width: access.width,
                        outcome: response.outcome,
                        device: resolution.device,
                        offset: resolution.offset,
                        write: write.is_some(),
                        value: write.unwrap_or(response.data),
                    });
                }
            }
        }
        if matches!(response.outcome, Outcome::Delivered { .. }) {
            if write.is_some()
                && self
                    .bus
                    .map()
                    .resolve(access.address)
                    .is_some_and(|resolution| resolution.device == memory::Device::Madam)
                && self.chips.stopped.is_none()
            {
                self.service_player_bus();
            }
            // Section 2.3.1 specifies any write in 00XXXXX, not only zero.
            if write.is_some() && access.address < 0x0010_0000 {
                self.chips.rom_overlay = false;
            }
            if access.address == memory::CLIO_ADDR + clio::offsets::CSTATBITS {
                if let Some(value) = write.filter(|value| value & 0x10 != 0) {
                    let valid_origin = self.instruction_address.map_or(true, |address| {
                        (self.chips.rom_overlay && address < memory::ROM_ADDR)
                            || self.bus.map().resolve(address).is_some_and(|resolution| {
                                matches!(
                                    resolution.device,
                                    memory::Device::Dram
                                        | memory::Device::Vram
                                        | memory::Device::Rom
                                )
                            })
                    });
                    let kind = if value & 0x20 != 0 {
                        ResetKind::DipirReset
                    } else {
                        ResetKind::SoftReset
                    };
                    if !valid_origin || self.begin_reset(kind).is_err() {
                        self.chips
                            .unsupported(memory::Device::Clio, clio::offsets::CSTATBITS);
                    }
                }
            }
        }
        self.tick_board();
        response
    }
}

impl Board {
    /// How many 25 MHz ticks MADAM holds the ARM clock for one CPU access.
    ///
    /// Authority: Opera Hardware Specification (1993-08-18), section 2.2.1,
    /// p.15 (cycle types and times); section 2.2.4, p.18 (page break at 64
    /// word boundaries); section 3.18, p.92 (a page break adds 3 ticks to a
    /// sequential access); section 3.3 (SlowBus ranges 0 and 2 are 7 ticks,
    /// 1 and 3 are 13).
    ///
    /// A sequential RAM access that follows another requester's use of the
    /// bus also takes the page break: section 3.18, p.92, "the possible
    /// page break needed to return the memory to the CPU".
    ///
    /// The table's "minimum" register times are taken as given. Its "short
    /// non-sequential, 3 ticks; add a double internal for full
    /// non-sequential" is read as: a non-sequential RAM access that follows
    /// an internal cycle is the short one, the two-tick internal cycle
    /// having supplied the rest of the five. An access that reaches no
    /// device is charged as RAM; the table has no entry for it.
    #[inline]
    fn access_ticks(
        &self,
        cycle: arm60::Cycle,
        outcome: &Outcome,
        write: bool,
        address: u32,
    ) -> u32 {
        let sequential = cycle == arm60::Cycle::Sequential;
        let device = match outcome {
            Outcome::Delivered { device, .. } => *device,
            _ => memory::Device::Dram,
        };
        match device {
            memory::Device::Dram | memory::Device::Vram => self.ram_ticks(sequential, address),
            _ => self.hardware_ticks(sequential, device, write, address),
        }
    }

    /// MADAM's RAM cycle length, shared by both CPU bus paths.
    #[inline]
    fn ram_ticks(&self, sequential: bool, address: u32) -> u32 {
        arm60::decoded::ram_ticks(sequential, address, self.after_internal, self.bus_returned)
    }

    #[cold]
    #[inline(never)]
    fn hardware_ticks(
        &self,
        sequential: bool,
        device: memory::Device,
        write: bool,
        address: u32,
    ) -> u32 {
        match device {
            memory::Device::Rom => 35,
            memory::Device::Sport if write => 6,
            memory::Device::Sport => 7,
            memory::Device::Nvram => 13,
            memory::Device::SlowBus => {
                // Quarter-megabyte ranges; odd ranges are the long ones.
                if (address.wrapping_sub(memory::SLOWBUS_ADDR) >> 18) & 1 != 0 {
                    13
                } else {
                    7
                }
            }
            // "Hardware after Internal": pre-decode happens in tick 2.
            _ if self.after_internal || !sequential => 5,
            memory::Device::Madam => 2,
            _ => 3,
        }
    }

    /// Hold the CPU for the rest of a cycle `ticks` long. One board cycle
    /// (two ticks) has been delivered; the remainder is delivered in whole
    /// board cycles, an odd tick carrying over to the next access.
    #[inline]
    fn stretch(&mut self, ticks: u32) -> u32 {
        if ticks == 2 || self.overclock > 1 {
            return 0;
        }
        self.tick_debt += ticks - 2;
        let waits = self.tick_debt / 2;
        self.tick_debt &= 1;
        for _ in 0..waits {
            self.tick_board();
        }
        waits
    }
}

impl Board {
    /// Run the cel list the CPU started or continued, a cel at a time in
    /// bus time: the CPU gets no cycles while it runs. When an interrupt
    /// is present the engine's PAUSE flipflop is held set, so the engine
    /// stops at the end of the cel it is on and the CPU can notice the
    /// interrupt; the CPU continues the list with SPRCNTU.
    ///
    /// Authority: Opera Hardware Specification, section 3.5 ("When an
    /// interrupt is present, the PAUSE flipflop is held in a 'set'
    /// condition. This will allow the CEL engine to pause cleanly";
    /// "Once a render process has started, the CPU is effectively
    /// asleep"); section 3.6.4 (pause, continue).
    #[cold]
    #[inline(never)]
    fn run_cels(&mut self) -> u32 {
        self.chips.madam.cel_pending = false;
        let mut waits = 0;
        let mut pixels_left = cel::CEL_PIXEL_BUDGET;
        for _ in 0..cel::CEL_LIST_BUDGET {
            let more = match self.chips.cel_step(&mut pixels_left) {
                Ok(more) => more,
                Err(reason) => {
                    self.chips.stopped.get_or_insert(Stop::Cel(reason));
                    return waits;
                }
            };
            waits += self.requester_hold();
            if !more {
                return waits;
            }
            if self.chips.clio.interrupt_requested() {
                // STATBITS bit 5: on, and paused.
                self.chips.madam.words[0x28 / 4] |= 0x20;
                return waits;
            }
        }
        if let Err(reason) = self.chips.cel_over_budget() {
            self.chips.stopped.get_or_insert(Stop::Cel(reason));
        }
        waits
    }

    /// Keep the CPU off the bus for the time other requesters took it.
    /// The rest of the board runs on; a fraction of a tick is carried.
    ///
    /// Authority: Opera Hardware Specification, section 3.5 and section
    /// 3.18 p.91 (every requester outranks the CPU for the bus).
    #[cold]
    #[inline(never)]
    fn requester_hold(&mut self) -> u32 {
        let ticks = self.chips.madam.bus_hold_x9 / 9;
        self.chips.madam.bus_hold_x9 %= 9;
        if self.overclock != 0 {
            // Overclocked: the other requesters do not cost the CPU time.
            return 0;
        }
        if ticks != 0 {
            self.bus_returned = true;
        }
        // `stretch` takes a cycle's whole length and has delivered two.
        self.stretch(ticks as u32 + 2)
    }
}

impl Board {
    /// Serve fitted linear memory directly and charge the board at its usual block boundary.
    ///
    /// Authority: host enhancement for overclock modes only (CLEAN-ROOM.md section 6);
    /// not the documented machine.
    #[inline]
    fn fast_cpu_access(&mut self, access: arm60::Access) -> Option<arm60::Reply> {
        if self.reset_in_progress() || access.suppress_write || self.chips.madam.cel_pending {
            return None;
        }
        let address = access.address;
        let write = match access.operation {
            arm60::Operation::Write(value) => Some(value),
            _ => None,
        };
        let word = access.width == arm60::Width::Word;
        if word && address & 3 != 0 {
            return None;
        }
        let rom = address >= memory::ROM_ADDR;
        let (bytes, offset) = if rom {
            if write.is_some() {
                return None;
            }
            (&mut self.chips.rom, address - memory::ROM_ADDR)
        } else {
            if (self.chips.rom_overlay && write.is_none())
                || (self.ram_config_cache.0, self.ram_config_cache.1)
                    != (self.chips.madam.words[1], self.chips.madam.words[8 / 4])
            {
                return None;
            }
            if address < self.fast_dram_len {
                (&mut self.chips.dram, address)
            } else if (self.fast_vram_start..self.fast_vram_end).contains(&address) {
                (&mut self.chips.vram, address - self.fast_vram_start)
            } else {
                return None;
            }
        };
        let offset = offset as usize;
        let data = match (word, write) {
            (true, None) => decode(
                bytes.get(offset..offset + 4)?.try_into().unwrap(),
                self.chips.big_endian,
            ),
            (true, Some(value)) => {
                bytes
                    .get_mut(offset..offset + 4)?
                    .copy_from_slice(&encode(value, self.chips.big_endian));
                0
            }
            (false, None) => u32::from(*bytes.get(offset)?) * 0x0101_0101,
            (false, Some(value)) => {
                *bytes.get_mut(offset)? = value as u8;
                0
            }
        };
        if write.is_some() {
            if self.vram_attribution {
                self.attribute_vram_write(address);
            }
            if address < 0x0010_0000 {
                self.chips.rom_overlay = false;
            }
        }
        Some(self.finish_fast_cpu_access(data, address, access.cycle, rom))
    }

    /// Charge a plain-memory transfer after reading or writing its bytes.
    ///
    /// Authority: host enhancement for overclock modes only (CLEAN-ROOM.md section 6);
    /// not the documented machine.
    #[inline]
    fn finish_fast_cpu_access(
        &mut self,
        data: u32,
        address: u32,
        cycle: arm60::Cycle,
        rom: bool,
    ) -> arm60::Reply {
        self.owe_cycles(1);
        let mut wait_cycles = 0;
        if self.overclock == 1 {
            let ticks = if rom {
                self.hardware_ticks(false, memory::Device::Rom, false, address)
            } else {
                self.ram_ticks(cycle == arm60::Cycle::Sequential, address)
            };
            wait_cycles = self.stretch(ticks);
        }
        self.bus_returned = false;
        if self.chips.madam.bus_hold_x9 != 0 {
            self.requester_hold();
        }
        self.after_internal = false;
        arm60::Reply {
            data,
            abort: false,
            wait_cycles,
        }
    }

    /// Run an ARM access through the complete board bus.
    #[inline(never)]
    fn cpu_access(&mut self, access: arm60::Access) -> arm60::Reply {
        //! Authority: ARM60 DS3553, sections 4.7–4.9 and 5; Brief 015, wiring.
        //! Opera Hardware Specification, section 2.2.1, p.15 (cycle times).
        if access.suppress_write {
            // No device is cycled, and the table has no time for a
            // suppressed write: it is left at the two-tick cycle.
            self.tick_board();
            self.after_internal = false;
            self.cpu_cycle_end();
            return arm60::Reply::default();
        }
        let width = match access.width {
            arm60::Width::Byte => Width::Byte,
            arm60::Width::Word => Width::Word,
        };
        let write = match access.operation {
            arm60::Operation::Write(value) => Some(value),
            _ => None,
        };
        if self.vram_attribution && write.is_some() {
            // Host instrumentation, and a whole second address decode for
            // every store the title makes. It stays off unless a probe asks
            // for it; the machine never reads the counts.
            self.attribute_vram_write(access.address);
        }
        self.chips.cel_timed = true;
        let response = self.transfer(
            Access {
                address: access.address,
                width,
                supervisor: access.privileged,
            },
            write,
        );
        self.chips.cel_timed = false;
        let ticks = self.access_ticks(
            access.cycle,
            &response.outcome,
            write.is_some(),
            access.address,
        );
        let mut wait_cycles = self.stretch(ticks);
        self.bus_returned = false;
        if self.chips.madam.cel_pending {
            wait_cycles += self.run_cels();
        }
        if self.chips.madam.bus_hold_x9 != 0 {
            wait_cycles += self.requester_hold();
        }
        self.after_internal = false;
        self.cpu_cycle_end();
        arm60::Reply {
            // ARM selects the addressed lane; memory::Bus returns the byte
            // in bits 7:0. Replication bridges the two existing contracts.
            data: if width == Width::Byte {
                response.data * 0x0101_0101
            } else {
                response.data
            },
            abort: matches!(response.outcome, Outcome::Aborted(_)),
            wait_cycles,
        }
    }
}

impl arm60::Bus for Board {
    #[inline]
    fn access(&mut self, access: arm60::Access) -> arm60::Reply {
        if self.overclock != 0 {
            if let Some(reply) = self.fast_cpu_access(access) {
                return reply;
            }
        }
        self.cpu_access(access)
    }

    fn internal(&mut self, _address: u32, cycles: u32) {
        //! Authority: ARM60 DS3553, section 5; Brief 015, loop order.
        //! Opera Hardware Specification, section 2.2.1: internal, 2 ticks.
        self.after_internal = true;
        if self.overclock != 0 && !self.reset_in_progress() {
            self.owe_cycles(cycles);
        } else if self.reset.is_none() {
            self.advance(u64::from(cycles));
        } else {
            for _ in 0..cycles {
                self.tick_board();
                self.cpu_cycle_end();
            }
        }
    }
}

pub struct Machine {
    pub cpu: Arm60,
    pub board: Board,
    profile: Profile,
    stopped: Option<Stop>,
    decoded: Option<arm60::decoded::Cache>,
    /// Host instrumentation; never read by emulated behaviour.
    counters: crate::counters::Cpu,
}

impl Machine {
    /// Explicit board population; CPU strapping retains Arm60's defaults.
    pub fn new(
        profile: Profile,
        clio_revision: Revision,
        madam_revision: u32,
        map: MemoryMap,
    ) -> Self {
        //! Authority: Opera Hardware Addresses, sections 2.0–2.4; Brief 015, machine.reset.
        let size = |device| map.window(device).map_or(0, |window| window.size as usize);
        let chips = Chips {
            clio: Clio::new(clio_revision),
            dsp: Dsp::new(),
            clio_noise: crate::dsp::Noise::new(),
            madam: Madam::new(madam_revision),
            slowbus: SlowBus::new(),
            sport: sport::VramModes::new(),
            sport_counters: crate::counters::Sport::default(),
            // No RAM/ROM fill is specified. Zero is reproducible host storage;
            // reset overlays the existing ROM aperture, without filling RAM.
            dram: vec![0; size(memory::Device::Dram)],
            vram: vec![0; size(memory::Device::Vram)],
            rom: vec![0; size(memory::Device::Rom)],
            big_endian: false,
            rom_overlay: false,
            stopped: None,
            cel_timed: false,
            xbus_denied: false,
        };
        let ram_config_cache = (
            chips.madam.words[1],
            chips.madam.words[8 / 4],
            crate::madam::ram_sets::Config::from_registers(
                chips.madam.revision,
                chips.madam.words[1],
                chips.madam.words[8 / 4],
            ),
        );
        let (fast_dram_len, fast_vram_start, fast_vram_end) = compute_fast_ram(
            &map,
            chips.dram.len() as u32,
            chips.vram.len() as u32,
            ram_config_cache.2,
        );
        let mut machine = Self {
            cpu: Arm60::default(),
            board: Board {
                bus: memory::Bus::new(map),
                vram_writers: Box::new([0; 0x2000]),
                vram_attribution: false,
                current_pc: 0,
                chips,
                timing: Timing::default(),
                timer_phase: 0,
                tick_debt: 0,
                overclock: 0,
                owed: 0,
                after_internal: false,
                bus_returned: false,
                clio_dma_gap: 0,
                audio_out: Vec::new(),
                video_phase: 0,
                cycles: 0,
                scanout: None,
                picture: None,
                reset: None,
                watchdog_active: None,
                instruction_address: None,
                access_trace_enabled: false,
                access_trace: Vec::new(),
                ram_config_cache,
                fast_dram_len,
                fast_vram_start,
                fast_vram_end,
            },
            profile,
            stopped: None,
            decoded: None,
            counters: crate::counters::Cpu::default(),
        };
        machine.reset();
        machine.board.chips.madam.internal_scale = profile
            .may_scale_output()
            .then_some(crate::madam::internal::DEFAULT_SCALE);
        machine
    }

    /// The mounted drive is the same instance reached through CLIO device 0.
    pub fn drive(&mut self) -> &mut Drive {
        //! Authority: Panasonic FZ-1 Technical Guide (US), §4-2, p.4-4.
        self.board.chips.clio.xbus_mut().device0_mut().drive()
    }

    /// Battery-backed 32 KiB NVRAM image.
    pub fn nvram(&self) -> &[u8] {
        //! Authority: Panasonic FZ-1 Technical Guide (US), section 3-1-4.
        self.board.chips.slowbus.nvram()
    }

    /// Restore battery-backed NVRAM from a host-persisted byte image.
    pub fn restore_nvram(&mut self, image: &[u8]) {
        //! Authority: Panasonic FZ-1 Technical Guide (US), section 3-1-4.
        self.board.chips.slowbus.restore_nvram(image);
    }

    /// Load a host pad snapshot onto the MADAM player-bus wire.
    /// Authority: WO 94/10636, Detailed Description, pp.17–18,22–23;
    /// Opera Hardware Specification, §3.19, and Hardware Addresses §2.1.
    // The guest shifts from this wire when it arms the control port; the host
    // chooses when to load. No FZ-1 pad codec is inferred: the caller supplies
    // the raw reports.
    pub fn load_pad_reports(
        &mut self,
        reports: &[crate::pbus::Report],
    ) -> Result<(), &'static str> {
        self.board.chips.madam.player_bus.load(reports)
    }

    pub fn profile(&self) -> Profile {
        //! Authority: CLEAN-ROOM.md, section 6.
        self.profile
    }

    /// Host presentation choice: hold the display interpolators off so the
    /// picture keeps hard pixel edges. Changes no hardware state or clock.
    pub fn set_crisp_presentation(&mut self, crisp: bool) {
        //! Authority: CLEAN-ROOM.md, section 6.
        if let Some(picture) = &mut self.board.picture {
            picture.set_crisp(crisp);
        }
    }

    /// Overclock the CPU: zero for the documented machine. At 1 the time
    /// the cel engine, refresh, video and DMA hold the bus is not charged
    /// to the CPU. At 2 the CPU's own cycles are not stretched either (ROM,
    /// register and non-sequential cycle lengths). The rest of the board
    /// keeps its clocks, so fields, timers and sound run at their
    /// documented rates.
    ///
    /// Authority: none. No document describes a faster 3DO; this is a host
    /// choice in the sense of CLEAN-ROOM.md, section 6, and is off unless
    /// asked for.
    pub fn set_overclock(&mut self, factor: u32) {
        let level = factor.min(2);
        if self.board.overclock != level {
            self.board.flush_owed();
            self.board.overclock = level;
            self.board.tick_debt = 0;
            self.decoded = (level != 0).then(arm60::decoded::Cache::new);
        }
    }

    pub fn overclock(&self) -> u32 {
        self.board.overclock
    }

    pub fn set_profile(&mut self, profile: Profile) {
        //! Authority: Brief 028, front.launch; CLEAN-ROOM.md, section 6.
        // Host selection changes no hardware state or clock.
        if self.profile == profile {
            return;
        }
        self.profile = profile;
        self.board.chips.madam.internal_scale = profile
            .may_scale_output()
            .then_some(crate::madam::internal::DEFAULT_SCALE);
        self.board.chips.madam.discard_all_internal(None);
        if let Some(picture) = &mut self.board.picture {
            picture.clear_internal();
        }
    }

    /// Configure host rendering; Original retains no surface at any scale.
    pub fn set_internal_scale(&mut self, scale: usize) -> Result<(), &'static str> {
        //! Authority: Brief 051; CLEAN-ROOM.md §6; SCOPE.md, Two products.
        if scale == 0 || scale > 16 {
            return Err("internal scale must be in 1..=16 (host policy)");
        }
        // At native pitch the hardware cel has already produced these pixels.
        self.board.chips.madam.internal_scale =
            (self.profile.may_scale_output() && scale > 1).then_some(scale);
        self.board.chips.madam.discard_all_internal(None);
        if let Some(picture) = &mut self.board.picture {
            picture.clear_internal();
        }
        Ok(())
    }

    /// Enable or disable host cel-span collection (brief 089). Purely a host
    /// rendering-policy switch; execution is unchanged either way.
    pub fn set_cel_trace(&mut self, enabled: bool) {
        if enabled && self.board.chips.madam.cel_trace.is_none() {
            self.board.chips.madam.cel_trace = Some(crate::madam::trace::Trace::default());
        } else if !enabled {
            self.board.chips.madam.cel_trace = None;
        }
    }

    /// The collected cel spans since the last `clear_cel_trace`, if enabled.
    pub fn cel_trace(&self) -> Option<&crate::madam::trace::Trace> {
        self.board.chips.madam.cel_trace.as_ref()
    }

    /// Take the collected spans out, leaving an empty trace behind. The
    /// front end uses this when a shared borrow of the machine (the
    /// presentation picture) outlives the shading pass.
    pub fn take_cel_trace(&mut self) -> Option<crate::madam::trace::Trace> {
        self.board
            .chips
            .madam
            .cel_trace
            .as_mut()
            .map(std::mem::take)
    }

    /// Consume the collected spans: the front end clears after presenting.
    pub fn clear_cel_trace(&mut self) {
        if let Some(trace) = &mut self.board.chips.madam.cel_trace {
            trace.clear();
        }
    }

    /// What the published host picture drew from a host surface, if one was
    /// published.
    pub fn internal_coverage(&self) -> Option<picture::InternalCoverage> {
        //! Authority: host presentation only (CLEAN-ROOM.md section 6, SCOPE.md
        //! two products); the documented machine is unchanged.
        self.board.picture.as_ref()?.internal_coverage
    }

    /// Host shading codes, or an explicit refusal; never a VRAM mapping.
    pub fn internal_cel_frame(
        &self,
    ) -> Result<Option<&crate::madam::internal::Surface>, crate::madam::internal::Error> {
        //! Authority: Brief 051; CLEAN-ROOM.md §6.
        let madam = &self.board.chips.madam;
        madam
            .internal_error
            .map_or(Ok(madam.internal.as_ref()), Err)
    }

    /// Replace the ROM, perform R assertion/release, then execute its first instruction.
    pub fn boot(&mut self, image: &[u8]) -> Result<Run, &'static str> {
        //! Authority: Opera Hardware Addresses (1993-10-20), section 2.0;
        //! Opera Hardware Specification (1993-08-18), sections 6.1–6.1.3; Brief 028.
        // Host policy: reject an active reset before changing the image. Reset
        // qualification/delay and ROM-owned initialization remain with reset
        // and the supplied program; no image contents are interpreted here.
        if self
            .reset_phase()
            .is_some_and(|phase| phase != ResetPhase::Released)
        {
            return Err("reset already pending or held");
        }
        boot::start(self, image)
    }

    /// Copy of every host-instrumentation counter, for per-repaint reads.
    ///
    /// These counts observe the machine; nothing emulated reads them, so
    /// reading or never reading cannot change behaviour or timing.
    pub fn statistics(&self) -> crate::counters::Statistics {
        crate::counters::Statistics {
            cpu: self.counters,
            aborts: self.board.bus.abort_counts(),
            sport: self.board.chips.sport_counters,
            madam: self.board.chips.madam.counters,
            clio: self.board.chips.clio.counters,
            xbus: self.board.chips.clio.xbus().counters,
            dsp: self.board.chips.dsp.counters,
            drive: self.board.chips.clio.xbus().device0().drive_ref().counters,
            cycles: self.cycles(),
            frames: self.completed_frames(),
        }
    }

    /// ARM60 program counter of the next instruction fetch, for the host
    /// debug readout.
    pub fn program_counter(&self) -> u32 {
        self.cpu.instruction_address()
    }

    pub fn cycles(&self) -> u64 {
        //! Authority: Brief 015, machine.run; ARM60 DS3553, section 5.
        self.board.cycles
    }

    /// Turn VRAM write attribution on or off. Off by default; a probe that
    /// wants `vram_writer_count` must ask for it first.
    /// Authority: host diagnostic only; Brief 055's observation seam.
    pub fn set_vram_attribution(&mut self, enabled: bool) {
        self.board.vram_attribution = enabled;
        if !enabled {
            self.board.vram_writers.fill(0);
        }
    }

    pub fn set_access_trace(&mut self, enabled: bool) {
        //! Authority: Brief 055, bus-decode observation; host diagnostic only.
        self.board.access_trace_enabled = enabled;
        if !enabled {
            self.board.access_trace.clear();
        }
    }

    /// The addresses the display is fetching its two source lines from.
    /// Diagnostic only: a picture written somewhere the display is not
    /// looking shows up as the difference between these and where the
    /// title's writes land.
    pub fn scanout_pointers(&self) -> Option<[u32; 2]> {
        self.board.picture.as_ref().map(|p| p.source_pointers())
    }

    /// How many VRAM writes came from code in the 256-byte page at
    /// `index`, where `index` is `(pc >> 8) & 0x1fff`. Diagnostic only.
    pub fn vram_writer_count(&self, index: usize) -> u64 {
        self.board.vram_writers.get(index).copied().unwrap_or(0)
    }

    pub fn access_trace(&self) -> &[AccessRecord] {
        //! Authority: Brief 055, bus-decode observation; host diagnostic only.
        &self.board.access_trace
    }

    pub fn drain_access_trace(&mut self) -> std::vec::Drain<'_, AccessRecord> {
        //! Authority: Brief 055, bus-decode observation; host diagnostic only.
        self.board.access_trace.drain(..)
    }

    pub fn stopped(&self) -> Option<Stop> {
        //! Authority: Brief 015, corpus-silent choices and limits.
        if self.board.reset_held() {
            Some(Stop::ResetHeld)
        } else {
            self.stopped.or(self.board.chips.stopped)
        }
    }

    /// Set explicit source periods; rephasing is a host configuration operation.
    pub fn set_timing(&mut self, timing: Timing) {
        //! Authority: Brief 015, caller-supplied clocks; Opera Hardware Addresses, section 2.4.
        if let Some(video) = timing.video {
            assert!((1..=2048).contains(&video.counts_per_line));
            assert!((1..=2048).contains(&video.lines_per_field));
        }
        self.board.timing = timing;
        self.board.timer_phase = 0;
        self.board.chips.clio.reset_audio_phase();
        self.board.audio_out.clear();
        self.board.video_phase = 0;
    }

    /// Enable nominal NTSC video clocks and register-derived picture delivery.
    /// Replaces the legacy video count source, retaining timer configuration.
    pub fn enable_picture(&mut self) {
        //! Authority: Opera Hardware Specification, sections 2.2, 2.5, 3.2.3–3.2.4.
        // Opt-in host configuration, not a reset default or measured AMY timing.
        self.board.picture = Some(picture::Picture::new(
            (self.board.chips.clio.v_count() >> 11) as u8,
        ));
    }

    pub fn picture(&self) -> Option<crate::enhance::present::Frame<'_>> {
        //! Authority: Opera Hardware Specification, sections 3.2.4, 3.15.1–3.15.6.
        self.board.picture.as_ref()?.frame()
    }

    /// Drain all stereo DAC samples latched since the last call into `samples`.
    /// Pure host read; never alters emulated state.
    pub fn drain_audio(&mut self, samples: &mut Vec<crate::audio::mix::Stereo>) {
        //! Authority: WO 94/16383, p.17 (3FEh-3FFh); Opera Hardware Addresses,
        //! section 2.4, p.22 (AUDOUT).
        samples.append(&mut self.board.audio_out);
    }

    /// Present completed fields at native detail or with the optional host cel surface.
    /// Hardware inspection remains available through `picture` in both profiles.
    pub fn presentation_picture(&self) -> Option<crate::enhance::present::Frame<'_>> {
        //! Authority: Brief 051; CLEAN-ROOM.md §6; SCOPE.md, Two products.
        self.board.picture.as_ref()?.presentation_frame(
            self.profile.may_scale_output() && self.board.chips.madam.has_internal(),
        )
    }

    /// The Original presentation contains two identical rows per source line.
    pub fn presentation_repeats_native_rows(&self) -> bool {
        self.profile == Profile::Original
            && self
                .board
                .picture
                .as_ref()
                .is_some_and(|picture| picture.presentation_repeats_native_rows())
    }

    /// Host images published from completed fields, separate from woven frames.
    pub fn presentation_frames(&self) -> u64 {
        self.board
            .picture
            .as_ref()
            .map_or_else(|| self.completed_frames(), |picture| picture.presentations)
    }

    fn completed_frames(&self) -> u64 {
        //! Authority: Brief 037, machine.picture; Brief 015, legacy capture seam.
        self.board.picture.as_ref().map_or_else(
            || self.board.scanout.as_ref().map_or(0, |scan| scan.frames),
            |picture| picture.frames,
        )
    }

    /// Load a ROM image into the aperture also used by the reset overlay.
    pub fn load_rom(&mut self, image: &[u8]) -> Result<(), &'static str> {
        //! Authority: Opera Hardware Addresses, section 2.0; Brief 015, host configuration.
        if image.len() > self.board.chips.rom.len() {
            return Err("ROM image exceeds its documented aperture");
        }
        self.board.chips.rom[..image.len()].copy_from_slice(image);
        Ok(())
    }

    /// Each supplied address names the first byte of one literal pixel.
    /// Invalid mappings leave the previous capture configuration intact.
    pub fn attach_scanout(
        &mut self,
        frame: Framebuffer,
        addresses: Vec<u32>,
        period: NonZeroU32,
    ) -> Result<(), &'static str> {
        //! Authority: Brief 015, project frame wiring; CLEAN-ROOM.md, section 6.
        if addresses.len() != frame.picture().pixels.len() {
            return Err("one address is required for each literal pixel");
        }
        for &address in &addresses {
            let Some(resolution) = self.board.bus.map().resolve(address) else {
                return Err("pixel address is not fitted RAM");
            };
            if !matches!(
                resolution.device,
                memory::Device::Dram | memory::Device::Vram
            ) || self.board.chips.memory(resolution.device).unwrap().len()
                <= resolution.offset as usize + 1
            {
                return Err("both pixel bytes must be in the same fitted RAM window");
            }
        }
        self.board.scanout = Some(Scanout {
            frame,
            addresses,
            period,
            phase: 0,
            frames: 0,
        });
        Ok(())
    }

    pub fn scanout(&self) -> Option<&Scanout> {
        //! Authority: Brief 015, project frame wiring.
        self.board.scanout.as_ref()
    }

    /// Convenience R assertion and caller-qualified release, without clocking.
    pub fn reset(&mut self) {
        //! Authority: Opera Hardware Specification (1993-08-18), sections 6.1–6.1.3.
        // Callers needing a held pin use begin_reset/release_reset instead.
        self.begin_reset(ResetKind::Reset)
            .expect("reset already pending or held");
        self.release_reset()
            .expect("R accepts a qualified trailing edge");
        // Preserve the old convenience API's host epoch reset. Event-driven
        // resets freeze phases during hold and preserve this host bookkeeping.
        self.board.cycles = 0;
        self.board.timer_phase = 0;
        self.board.chips.clio.reset_audio_phase();
        self.board.audio_out.clear();
        self.board.video_phase = 0;
        if let Some(scanout) = &mut self.board.scanout {
            scanout.phase = 0;
            scanout.frames = 0;
        }
        if let Some(picture) = &mut self.board.picture {
            picture.frames = 0;
        }
    }

    /// Deliver a decoded hardware event. Caller validates WD hardware enable
    /// and software-command origin; this API does not manufacture pin edges.
    pub fn begin_reset(&mut self, kind: ResetKind) -> Result<(), &'static str> {
        //! Authority: Opera Hardware Specification (1993-08-18), sections 6.1–6.1.1.
        self.board.begin_reset(kind)
    }

    pub fn reset_phase(&self) -> Option<ResetPhase> {
        //! Authority: Opera Hardware Specification (1993-08-18), section 6.1.
        self.board.reset.as_ref().map(ResetProcess::phase)
    }

    pub fn during_reset(&self) -> Option<DuringReset> {
        //! Authority: Opera Hardware Specification (1993-08-18), section 6.1, Silicon State During Reset.
        self.board
            .reset
            .as_ref()
            .and_then(ResetProcess::during_reset)
    }

    /// External CPU-cycle boundary; normal CPU bus cycles also deliver it.
    pub fn cpu_cycle_end(&mut self) {
        //! Authority: Opera Hardware Specification (1993-08-18), section 6.1, DR/SR/DIP.
        self.board.cpu_cycle_end();
    }

    pub fn advance_reset(&mut self, clock: ResetClock, edges: u8) {
        //! Authority: Opera Hardware Specification (1993-08-18), section 6.1, ROD/DR.
        if let Some(reset) = &mut self.board.reset {
            reset.advance(clock, edges);
        }
    }

    /// Caller supplies the qualified trailing edge after the required pulse.
    pub fn release_reset(&mut self) -> Option<ResetRelease> {
        //! Authority: Opera Hardware Specification (1993-08-18), sections 6.1–6.1.3.
        let release = self.board.reset.as_mut()?.release()?;
        self.cpu.reset();
        self.board.chips.clio.apply_reset_status(
            u32::from(release.status.ponbit)
                | (u32::from(release.status.rodbit) << 1)
                | (u32::from(release.status.dipires) << 6),
            release.dipir_logic_cleared,
        );
        self.board.chips.madam.words[0x28 / 4] =
            (self.board.chips.madam.words[0x28 / 4] & !1) | u32::from(release.status.diagresbit);
        self.board.watchdog_active = release.watchdog_active;
        self.board.chips.rom_overlay = release.rom_overlay;
        self.board.chips.stopped = None;
        self.stopped = None;
        // Post-release strobe delay and restart set are TODO in the authority.
        // Resume supplied sources immediately, without claiming sync/refresh
        // readiness or performing the ROM-owned initialization in section 6.2.
        Some(release)
    }

    pub fn step(&mut self) -> Result<arm60::Step, Stop> {
        //! Authority: Brief 015, machine.run; CLEAN-ROOM.md, section 6.
        let step = self.step_inline::<false>();
        self.board.flush_owed();
        step
    }

    /// `step`, inlined into the run loop: the loop reads only the cycle
    /// count, and a `Step` returned through memory is built and copied for
    /// every instruction to deliver it.
    #[inline(always)]
    fn step_inline<const OVERCLOCK: bool>(&mut self) -> Result<arm60::Step, Stop> {
        if self.board.reset_held() {
            return Err(Stop::ResetHeld);
        }
        if let Some(reason) = self.stopped.or(self.board.chips.stopped) {
            return Err(reason);
        }
        self.board.chips.big_endian = self.cpu.configuration.big_endian;
        self.cpu
            .set_interrupts(false, self.board.chips.clio.interrupt_requested());
        self.board.instruction_address = Some(self.cpu.instruction_address());
        self.board.current_pc = self.cpu.instruction_address();
        let step = if OVERCLOCK {
            self.cpu.step(&mut OverclockBus(&mut self.board))
        } else {
            self.cpu.step(&mut self.board)
        };
        self.board.instruction_address = None;
        self.counters.instructions += 1;
        self.stopped = step.stopped.map(Stop::Cpu).or(self.board.chips.stopped);
        match self.stopped {
            Some(reason) => Err(reason),
            None => Ok(step),
        }
    }

    /// Run whole CPU instructions until at least `cycles` have elapsed or stopped.
    pub fn run(&mut self, cycles: u64) -> Run {
        //! Authority: Brief 015, machine.run; CLEAN-ROOM.md, section 6.
        self.run_until_block(cycles, |_| false)
    }

    /// Run to a host boundary that can change only when devices are serviced.
    /// At overclock settings the callback runs after each decoded batch or
    /// full interpreter step. At level 0 it runs after every instruction.
    ///
    /// Authority: host enhancement for overclock modes only (CLEAN-ROOM.md section 6); not the documented machine.
    pub fn run_until_block(
        &mut self,
        cycles: u64,
        mut boundary: impl FnMut(&mut Self) -> bool,
    ) -> Run {
        if self.decoded.is_none() {
            return self.run_until(cycles, boundary);
        }
        let start = self.cycles();
        let frames = self.completed_frames();
        let mut instructions = 0;
        let mut stopped = None;
        while self.cycles().wrapping_sub(start) < cycles {
            let remaining = cycles - self.cycles().wrapping_sub(start);
            let count = self.step_decoded(remaining);
            if count == 0 {
                if let Err(reason) = self.step_inline::<true>() {
                    stopped = Some(reason);
                    break;
                }
                instructions += 1;
            } else if let Some(reason) = self.board.chips.stopped {
                instructions += u64::from(count - 1);
                self.stopped = Some(reason);
                stopped = Some(reason);
                break;
            } else {
                instructions += u64::from(count);
            }
            if boundary(self) {
                break;
            }
        }
        self.board.flush_owed();
        Run {
            instructions,
            stopped,
            cycles: self.cycles().wrapping_sub(start),
            frames: self.completed_frames().wrapping_sub(frames),
        }
    }

    /// Try the cached interpreter while instruction fetches are in linear DRAM.
    /// The normal bus handles ROM overlays, non-linear RAM and device fetches.
    ///
    /// Authority: host enhancement for overclock modes only (CLEAN-ROOM.md section 6); not the documented machine.
    #[inline]
    fn step_decoded(&mut self, remaining: u64) -> u32 {
        let board = &mut self.board;
        let chips = &board.chips;
        if self.stopped.is_some()
            || chips.stopped.is_some()
            || board.reset_in_progress()
            || chips.rom_overlay
            || chips.madam.cel_pending
            || board.access_trace_enabled
            || board.bus_returned
            || chips.madam.bus_hold_x9 >= 9
            || (board.ram_config_cache.0, board.ram_config_cache.1)
                != (chips.madam.words[1], chips.madam.words[8 / 4])
            || self.cpu.fiq_unmasked() && chips.clio.interrupt_requested()
        {
            return 0;
        }
        let pc = self.cpu.instruction_address();
        if pc.wrapping_add(8) >= board.fast_dram_len || pc >= board.fast_dram_len {
            return 0;
        }
        let mut ram = arm60::decoded::Ram {
            dram: &mut board.chips.dram[..board.fast_dram_len as usize],
            vram: &mut board.chips.vram[..(board.fast_vram_end - board.fast_vram_start) as usize],
            vram_base: board.fast_vram_start,
            vram_attribution: board.vram_attribution,
        };
        let budget = remaining.min(u64::from(BLOCK_QUANTUM - board.owed)) as u32;
        let mut timing = arm60::decoded::Timing {
            cycles: 0,
            tick_debt: board.tick_debt,
            after_internal: board.after_internal,
        };
        let cache = self.decoded.as_mut().expect("overclock cache");
        let (count, last) = if board.overclock == 2 {
            self.cpu
                .run_decoded::<true>(cache, &mut ram, budget, &mut timing)
        } else {
            self.cpu
                .run_decoded::<false>(cache, &mut ram, budget, &mut timing)
        };
        if count != 0 {
            board.current_pc = last;
            board.chips.big_endian = self.cpu.configuration.big_endian;
            board.owe_cycles(timing.cycles);
            board.tick_debt = timing.tick_debt;
            if !timing.after_internal && board.chips.madam.bus_hold_x9 != 0 {
                board.requester_hold();
            }
            board.after_internal = timing.after_internal;
            self.counters.instructions += u64::from(count);
        }
        count
    }

    /// Run through the first completed instruction satisfying a host boundary,
    /// or through the normal cycle budget. Check the boundary on every instruction.
    pub fn run_until(&mut self, cycles: u64, mut boundary: impl FnMut(&mut Self) -> bool) -> Run {
        let start = self.cycles();
        let frames = self.completed_frames();
        let (instructions, stopped) = run::instructions(cycles, || {
            let cost = self.step_inline::<false>()?.cycles.total();
            Ok((cost, boundary(self)))
        });
        self.board.flush_owed();
        Run {
            instructions,
            stopped,
            cycles: self.cycles().wrapping_sub(start),
            frames: self.completed_frames().wrapping_sub(frames),
        }
    }
}

impl boot::Target for Machine {
    type First = Run;

    fn rom_window(&mut self) -> &mut [u8] {
        //! Authority: Opera Hardware Addresses (1993-10-20), section 2.0.
        &mut self.board.chips.rom
    }

    fn reset(&mut self) {
        //! Authority: Opera Hardware Specification (1993-08-18), sections 6.1–6.1.3.
        Machine::reset(self);
    }

    fn first_instruction(&mut self) -> Run {
        //! Authority: Opera Hardware Specification (1993-08-18), section 6.1.2; Brief 028.
        // One cycle budget finishes one instruction, including startup prefetch.
        self.run(1)
    }
}

mod boot {
    //! Authority: Opera Hardware Addresses (1993-10-20), section 2.0;
    //! Brief 028, machine.boot.

    // Small boundary for independently checking install/reset/fetch sequencing.
    pub(super) trait Target {
        type First;
        fn rom_window(&mut self) -> &mut [u8];
        fn reset(&mut self);
        fn first_instruction(&mut self) -> Self::First;
    }

    pub(super) fn start<T: Target>(target: &mut T, image: &[u8]) -> Result<T::First, &'static str> {
        //! Authority: Opera Hardware Addresses (1993-10-20), section 2.0;
        //! Opera Hardware Specification (1993-08-18), section 6.1.2; Brief 028, machine.boot.
        // Fitted capacity, short-image fill and host image validation are not
        // specified. Require one complete ARM word and at most the aperture;
        // zero the unused tail rather than retain a previously selected ROM.
        // A ROM population specification and host image contract would settle it.
        let window = target.rom_window();
        if image.len() < 4 || image.len() > window.len() {
            return Err("ROM image must contain at least four bytes and fit its aperture");
        }
        window[..image.len()].copy_from_slice(image);
        window[image.len()..].fill(0);
        target.reset();
        Ok(target.first_instruction())
    }

    #[cfg(test)]
    mod tests {
        use super::{start, Target};

        struct Stub {
            window: Vec<u8>,
            events: Vec<&'static str>,
            installed_at_reset: Vec<u8>,
        }

        impl Target for Stub {
            type First = [u8; 4];

            fn rom_window(&mut self) -> &mut [u8] {
                //! Authority: Brief 028, machine.boot; synthetic endpoint.
                &mut self.window
            }

            fn reset(&mut self) {
                //! Authority: Opera Hardware Specification, section 6.1.2; synthetic endpoint.
                self.events.push("reset");
                self.installed_at_reset = self.window.clone();
            }

            fn first_instruction(&mut self) -> [u8; 4] {
                //! Authority: Opera Hardware Specification, section 6.1.2; synthetic endpoint.
                self.events.push("first fetch");
                self.window[..4].try_into().unwrap()
            }
        }

        #[test]
        fn supplied_rom_fills_the_documented_window() {
            //! Authority: Opera Hardware Addresses (1993-10-20), section 2.0;
            //! Opera Hardware Specification (1993-08-18), section 6.1.2; Brief 028, machine.boot.
            // The decode has twenty variable address bits: 1 MiB. Literal
            // expected extent; no CPU, bus, chip or other core routine.
            let mut stub = Stub {
                window: vec![0xa5; 0x0010_0000],
                events: Vec::new(),
                installed_at_reset: Vec::new(),
            };
            let image: Vec<_> = (0..0x0010_0000).map(|i| (i >> 12) as u8).collect();
            assert_eq!(start(&mut stub, &image).unwrap(), image[..4]);
            assert_eq!(stub.window, image);
            assert_eq!(stub.installed_at_reset, image);
            assert_eq!(stub.events, ["reset", "first fetch"]);

            // Brief/host policies, distinguished from the decode-table fact.
            assert_eq!(start(&mut stub, &[1, 2, 3, 4, 5]).unwrap(), [1, 2, 3, 4]);
            assert_eq!(&stub.window[..5], &[1, 2, 3, 4, 5]);
            assert!(stub.window[5..].iter().all(|&byte| byte == 0));
            assert_eq!(stub.installed_at_reset, stub.window);
            assert_eq!(
                stub.events,
                ["reset", "first fetch", "reset", "first fetch"]
            );
            let saved = stub.window.clone();
            stub.events.clear();
            for invalid in [vec![], vec![0; 3], vec![0; 0x0010_0001]] {
                assert!(start(&mut stub, &invalid).is_err());
                assert_eq!(stub.window, saved);
                assert!(stub.events.is_empty());
            }
        }
    }
}

mod reset {
    //! Authority: Opera Hardware Specification (1993-08-18), sections 6.1–6.2;
    //! Opera Hardware Addresses, section 2.1, pp.9–13, (R) markers.
    #[cfg(test)]
    use super::*;

    #[test]
    fn follows_the_specified_reset_process() {
        //! Authority: Opera Hardware Specification (1993-08-18), sections 6.1–6.1.3, pp.110–115.
        // Columns: R, ROD, DR, SR, DIP. Rows: all prior logical status
        // combinations. Bit packing here is test notation, not register layout.
        let kinds = [
            ResetKind::Reset,
            ResetKind::RollOverDoggie,
            ResetKind::DiagRestart,
            ResetKind::SoftReset,
            ResetKind::DipirReset,
        ];
        let expected = [
            [1, 2, 4, 0, 8],
            [1, 2, 5, 1, 9],
            [1, 2, 6, 2, 10],
            [1, 2, 7, 3, 11],
            [1, 2, 4, 0, 12],
            [1, 2, 5, 1, 13],
            [1, 2, 6, 2, 14],
            [1, 2, 7, 3, 15],
            [1, 2, 12, 8, 8],
            [1, 2, 13, 9, 9],
            [1, 2, 14, 10, 10],
            [1, 2, 15, 11, 11],
            [1, 2, 12, 8, 12],
            [1, 2, 13, 9, 13],
            [1, 2, 14, 10, 14],
            [1, 2, 15, 11, 15],
        ];
        for (bits, row) in expected.into_iter().enumerate() {
            let prior = ResetStatus {
                ponbit: bits & 1 != 0,
                rodbit: bits & 2 != 0,
                diagresbit: bits & 4 != 0,
                dipires: bits & 8 != 0,
            };
            for (kind, expected_bits) in kinds.into_iter().zip(row) {
                for watchdog in [Some(false), Some(true), None] {
                    let mut process = super::reset(kind, prior, watchdog);
                    if matches!(
                        kind,
                        ResetKind::DiagRestart | ResetKind::SoftReset | ResetKind::DipirReset
                    ) {
                        assert_eq!(process.phase(), ResetPhase::WaitingForCpuCycle);
                        assert_eq!(process.during_reset(), None);
                        // No CPU-cycle boundary means no diagnostic recovery.
                        process.advance(ResetClock::Mclk, 255);
                        assert_eq!(process.release(), None);
                        process.cpu_cycle_end();
                    }
                    assert_eq!(process.phase(), ResetPhase::Held);
                    assert_eq!(
                        process.during_reset(),
                        Some(DuringReset {
                            mclk_cycle_ticks: 2,
                            cpu_strobes_ignored: true,
                            amy_reset: true,
                            only_v25m_active: true,
                            h_sync_active: false,
                            v_sync_active: false,
                            madam_h_clio_hv_counting: false,
                            counters_and_timers_counting: false,
                            refresh_active: false,
                            rom_overlay: true,
                            cpu_reset: true,
                            tmuxsel_running: true,
                        })
                    );
                    if kind != ResetKind::Reset {
                        let (clock, other) = if kind == ResetKind::RollOverDoggie {
                            (ResetClock::Tick, ResetClock::Mclk)
                        } else {
                            (ResetClock::Mclk, ResetClock::Tick)
                        };
                        assert_eq!(process.release(), None);
                        process.advance(other, 255);
                        assert_eq!(process.release(), None);
                        process.advance(clock, 3);
                        assert_eq!(process.release(), None);
                        process.cpu_cycle_end(); // Repeated boundaries cannot shorten the pulse.
                        process.advance(clock, 1);
                    }
                    let released = process.release().unwrap();
                    assert_eq!(
                        released.status,
                        ResetStatus {
                            ponbit: expected_bits & 1 != 0,
                            rodbit: expected_bits & 2 != 0,
                            diagresbit: expected_bits & 4 != 0,
                            dipires: expected_bits & 8 != 0,
                        },
                        "{kind:?}, prior={prior:?}"
                    );
                    assert_eq!(
                        released.watchdog_active,
                        match kind {
                            ResetKind::DiagRestart => watchdog,
                            ResetKind::DipirReset => None,
                            _ => Some(false),
                        }
                    );
                    assert_eq!(released.dipir_logic_cleared, kind == ResetKind::DipirReset);
                    assert!(released.rom_overlay);
                    assert!(!released.cpu_reset);
                    assert_eq!(released.first_instruction_address, 0);
                    assert!(released.supervisor_mode);
                    assert!(released.interrupts_disabled);
                    assert!(released.madam_and_clio_operating);
                    assert!(released.io_non_harmful);
                    assert!(!released.video_sync_stable);
                    assert_eq!(released.refresh_active, None);
                    assert_eq!(released.cpu_strobes_ignored, None);
                    assert_eq!(process.phase(), ResetPhase::Released);
                    assert_eq!(process.during_reset(), None);
                    assert_eq!(process.release(), None);
                }
            }
        }
    }

    pub(super) fn madam(revision: u32, words: &mut [u32; 0x160 / 4]) {
        //! Authority: Opera Hardware Addresses, section 2.1, pp.9–13, (R) markers.
        // BROWN MSYSBITS has no reset marker. Later MSYSBITS/MCTL clear.
        if revision != 0x40 {
            words[1] = 0;
        }
        if revision >= 0x0101_0000 {
            words[2] = 0;
            // SLTIME is labelled RED. Applying its layout to later revisions
            // is a project choice, pending a revision-specific register map.
            words[3] = 0x007f_ffff;
        }
        words[0x24 / 4] = 0;
        words[0x28 / 4] &= !0xf1;
        words[0x40 / 4] = 1;
        // CCOBCTL0, PPMPC, REGCTL0..3 and shape groups: (R)-> no change.
    }

    #[cfg(test)]
    mod tests {
        use super::madam;

        #[test]
        fn documented_r_markers_clear_set_and_preserve() {
            for revision in [
                0x40,
                0x44,
                0x0101_0000,
                0x0101_0001,
                0x0102_0000,
                0x0102_1000,
                0x0102_2000,
            ] {
                let mut words = [0xa5a5_a5a5; 0x160 / 4];
                madam(revision, &mut words);
                assert_eq!(words[1], if revision == 0x40 { 0xa5a5_a5a5 } else { 0 });
                if revision >= 0x0101_0000 {
                    assert_eq!(words[2], 0);
                    // Maximum time fields, not the nominal ROM init 00178906.
                    assert_eq!(words[3], 0x007f_ffff);
                }
                assert_eq!(words[0x24 / 4], 0);
                assert_eq!(words[0x28 / 4], 0xa5a5_a504);
                assert_eq!(words[0x40 / 4], 1);
                for offset in [
                    0x110, 0x120, 0x130, 0x134, 0x138, 0x13c, 0x140, 0x144, 0x148, 0x14c, 0x150,
                    0x154, 0x158, 0x15c,
                ] {
                    assert_eq!(words[offset / 4], 0xa5a5_a5a5, "retained {offset:x}");
                }
            }
        }
    }
}

mod run {
    //! Authority: Brief 015, machine.run; CLEAN-ROOM.md, section 6.
    // The single loop has no profile branch. Its cycle-budget mechanics can
    // be verified with a scripted processor, independently of every chip.
    pub(super) fn instructions<E>(
        budget: u64,
        mut step: impl FnMut() -> Result<(u64, bool), E>,
    ) -> (u64, Option<E>) {
        let mut cycles = 0u64;
        let mut instructions = 0;
        while cycles < budget {
            match step() {
                Ok((cost, boundary)) => {
                    assert!(cost != 0, "a CPU instruction must report cycles");
                    cycles = cycles.saturating_add(cost);
                    instructions += 1;
                    if boundary {
                        break;
                    }
                }
                Err(reason) => return (instructions, Some(reason)),
            }
        }
        (instructions, None)
    }

    #[cfg(test)]
    mod tests {
        use super::instructions;

        #[test]
        fn whole_instructions_keep_every_reported_cycle() {
            // Synthetic CPU reports costs including bus/internal/wait cycles.
            // No chip, ROM, or other core routine supplies expected results.
            let mut costs = [3, 2, 4].into_iter();
            let mut observed_cycles = 0;
            let result = instructions::<()>(8, || {
                let cost = costs.next().expect("only three instructions");
                observed_cycles += cost;
                Ok((cost, false))
            });
            assert_eq!(result, (3, None));
            assert_eq!(observed_cycles, 9); // Finish instruction, retain excess.
            assert_eq!(instructions::<()>(0, || panic!("zero budget")), (0, None));
            let mut calls = 0;
            let result = instructions(100, || {
                calls += 1;
                if calls == 1 {
                    Ok((3, false))
                } else {
                    Err("unsupported instruction")
                }
            });
            assert_eq!(result, (1, Some("unsupported instruction")));
            assert_eq!(calls, 2);
        }
    }
}

impl Device for Machine {
    fn read(&mut self, mut addr: u32, len: usize) -> Vec<u8> {
        //! Authority: Brief 015, harness Device; Opera Hardware Addresses, section 1.0.
        self.board.chips.big_endian = self.cpu.configuration.big_endian;
        let mut bytes = Vec::with_capacity(len);
        while bytes.len() < len {
            // Trace bytes are in address order. Use word cycles for aligned
            // groups of four, byte cycles otherwise; do not read a register
            // four times to extract one word. Span overflow wraps u32 by choice.
            let word = addr & 3 == 0 && len - bytes.len() >= 4;
            let response = self.board.transfer(
                Access {
                    address: addr,
                    width: if word { Width::Word } else { Width::Byte },
                    supervisor: true,
                },
                None,
            );
            assert!(
                self.board.chips.stopped.is_none(),
                "unsupported trace read: {:?}",
                self.board.chips.stopped
            );
            if word {
                bytes.extend_from_slice(&encode(response.data, self.board.chips.big_endian));
            } else {
                bytes.push(response.data as u8);
            }
            addr = addr.wrapping_add(if word { 4 } else { 1 });
        }
        bytes
    }

    fn write(&mut self, mut addr: u32, mut bytes: &[u8]) {
        //! Authority: Brief 015, harness Device; Opera Hardware Addresses, section 1.0.
        self.board.chips.big_endian = self.cpu.configuration.big_endian;
        while !bytes.is_empty() {
            let word = addr & 3 == 0 && bytes.len() >= 4;
            let value = if word {
                decode(bytes[..4].try_into().unwrap(), self.board.chips.big_endian)
            } else {
                u32::from(bytes[0])
            };
            self.board.transfer(
                Access {
                    address: addr,
                    width: if word { Width::Word } else { Width::Byte },
                    supervisor: true,
                },
                Some(value),
            );
            assert!(
                self.board.chips.stopped.is_none(),
                "unsupported trace write: {:?}",
                self.board.chips.stopped
            );
            let count = if word { 4 } else { 1 };
            bytes = &bytes[count..];
            addr = addr.wrapping_add(count as u32);
        }
    }

    fn idle(&mut self, cycles: u64) {
        //! Authority: Brief 015, harness Device; CLEAN-ROOM.md, section 6.
        self.board.chips.big_endian = self.cpu.configuration.big_endian;
        self.board.advance(cycles);
    }
}

#[cfg(test)]
mod tests {
    //! Authority: Opera Hardware Addresses, sections 2.1 and 2.4, (R) markers;
    //! Brief 015; CLEAN-ROOM.md, section 6. Synthetic fixtures, no boot ROM.
    use super::*;
    use crate::arm60::Bus as _;
    use crate::enhance::resolution::DisplayControl;
    use crate::madam::frame::PixelFormat;

    fn machine(profile: Profile) -> Machine {
        Machine::new(profile, Revision::Red, 0x0101_0000, MemoryMap::default())
    }

    #[test]
    fn a_dspp_program_can_carry_a_word_to_the_audio_latch_and_out_as_a_sample() {
        //! The whole output path in one program: the CPU puts a word in the
        //! external-input store, the DSPP moves it to EO 0x3FE/0x3FF, and the
        //! board latches it as a stereo sample on the left/right edge.
        //! Authority: WO 94/16383, printed pp.16-17 (3FEh-3FFh Audio Left and
        //! Right outputs; the EI stack), Appendix I pp.51-54 (the move).
        let mut m = machine(Profile::Original);
        m.load_rom(&encode(0xeaff_fffe, false)).unwrap();

        // MOVE [0x08B] -> 0x3FE, MOVE [0x08C] -> 0x3FF, then sleep.
        // 0x9BFE/0x9BFF are the move-to-address form the audio folio's own
        // program uses; 0x808B/0x808C name a source in the EI store.
        for (slot, word) in [
            (0u16, 0x9bfeu16),
            (1, 0x808b),
            (2, 0x9bff),
            (3, 0x808c),
            (4, 0x8380),
        ] {
            m.board.chips.dsp.write_code(slot, word);
        }
        m.board.chips.dsp.write_external(0x08b, 0x1234);
        m.board.chips.dsp.write_external(0x08c, 0xedcc);
        m.board
            .chips
            .dsp
            .write(crate::dsp::offsets::CLOCK_RELOAD, 0);
        m.board
            .chips
            .dsp
            .write(crate::dsp::offsets::AUDLOCK, 0x8000);
        m.board.chips.clio.write(0x0340_17FC, 1);
        m.board.chips.clio.write(0x0340_0024, 0xc005_0f0f);

        let mut samples = Vec::new();
        for _ in 0..200 {
            m.run(1000);
            m.drain_audio(&mut samples);
        }

        assert_eq!(
            m.board.chips.dsp.read_eo(crate::dsp::offsets::AUDIO_LEFT),
            0x1234,
            "the move reached the left latch"
        );
        assert_eq!(
            m.board.chips.dsp.read_eo(crate::dsp::offsets::AUDIO_RIGHT),
            0xedcc,
            "and the right"
        );
        assert!(!samples.is_empty(), "the board latched samples");
        let loud = samples
            .iter()
            .filter(|[l, r]| *l != 0.0 || *r != 0.0)
            .count();
        assert!(
            loud > 0,
            "a non-zero latch must reach the host as a non-zero sample, got {} samples all silent",
            samples.len()
        );
    }

    #[test]
    fn ntsc_sync_counts_elapsed_lines_independently_of_vcnt_reload() {
        for profile in [Profile::Original, Profile::Optimised] {
            let mut m = machine(profile);
            m.enable_picture();
            let b = &mut m.board;
            let mut lines = 0u32;
            let mut cycles = 0u64;
            for count in [262, 263, 262, 263] {
                lines += count;
                let edge = (u64::from(lines) * 1560 * 12_500_000).div_ceil(24_545_400);
                let parity = b.chips.clio.v_count() & 0x800;
                b.advance(edge - cycles - 1);
                assert_eq!(b.chips.clio.v_count() & 0x800, parity);
                b.advance(1);
                assert_eq!(b.chips.clio.v_count(), (parity ^ 0x800) | 4);
                cycles = edge;
            }
            // Force V outside its acceptance window just before AMY's next
            // pulse. The chip rejects that pulse; AMY keeps its cadence.
            let at = |n: u64| (n * 1560 * 12_500_000).div_ceil(24_545_400);
            b.advance(at(1312) - cycles - 1);
            let parity = b.chips.clio.v_count() & 0x800;
            b.chips.clio.write(0x0340_0034, parity | 10);
            b.advance(1);
            assert_eq!(b.chips.clio.v_count(), parity | 11);
            b.advance(at(1575) - at(1312));
            assert_eq!(b.chips.clio.v_count(), (parity ^ 0x800) | 4);
        }
    }

    #[test]
    fn fz1_dac_dividers_drive_the_latch_on_the_external_clock() {
        for profile in [Profile::Original, Profile::Optimised] {
            let mut m = machine(profile);
            let b = &mut m.board;
            b.chips.dsp.write(crate::dsp::offsets::AUDIO_LEFT, 0x4000);
            // Divide the crystal by 768. Host output samples twice per DAC update.
            b.chips.clio.write(0x0340_0024, 0xc005_0f1f);
            b.advance(283);
            assert!(b.audio_out.is_empty());
            b.advance(1);
            assert_eq!(b.audio_out, [[0., 0.]]);
            b.advance(283);
            assert_eq!(b.audio_out, [[0., 0.], [0.5, 0.]]);
            b.chips.clio.write(0x0340_0024, 0);
            b.advance(200);
            assert_eq!(b.audio_out.len(), 2);
            b.audio_out.clear();
            b.chips.clio.write(0x0340_0024, 0xc005_0f0f);
            b.advance(125_000);
            assert_eq!(b.audio_out.len(), 441);
            assert!(b.audio_out.iter().all(|&s| s == [0.5, 0.]));
        }
    }

    #[test]
    fn audlock_edge_reloads_the_counter_from_the_programmed_period() {
        // WO 94/16383, printed p.21: AUDWS resets the DSP and reloads
        // its counter with the current reload value, not the default 565.
        for profile in [Profile::Original, Profile::Optimised] {
            for audlock in [false, true] {
                let mut m = machine(profile);
                let dsp = &mut m.board.chips.dsp;
                dsp.write(crate::dsp::offsets::CLOCK_RELOAD, 1000);
                dsp.tick_reset(false);
                dsp.write(crate::dsp::offsets::CLOCK_RELOAD, 1000);
                dsp.write(
                    crate::dsp::offsets::AUDLOCK,
                    if audlock { 0x8000 } else { 0 },
                );
                dsp.write_code(0, 0x8380); // SLEEP.
                m.board.chips.clio.write(0x0340_17fc, 1);
                m.board.chips.clio.write(0x0340_0024, 0xc005_0f0f);
                for _ in 0..284 {
                    m.board.service_dspp();
                }
                let dsp = &mut m.board.chips.dsp;
                assert_eq!(
                    dsp.read(crate::dsp::offsets::CLOCK_COUNTER),
                    if audlock { 1000 } else { 432 }
                );
                assert_eq!(dsp.reload_readback(), Some(1000));
                assert_eq!(dsp.pc(), u16::from(!audlock));
                assert_eq!(dsp.audlock(), audlock);
            }
        }
    }

    #[test]
    fn the_left_right_edge_restarts_a_sleeping_dspp_when_audlock_selects_it() {
        //! Authority: Opera Hardware Specification, section 3.13.1, p.73
        //! ("one edge of this left/right signal can generate a DSPP
        //! restart"; the selection "is made by AUDLOCK"); WO 94/16383,
        //! pp.19-20 (cyclic reset from the counter underflow or the
        //! externally supplied AUDWS signal, enabled at address 3EB; a zero
        //! reload disables cycling).
        //!
        //! A title that selects audlock zeroes its reload register, so the
        //! down counter is no longer a restart source. Without the edge the
        //! program runs once, sleeps, and never makes another sample.
        fn instructions_after(audlock: bool) -> u64 {
            let mut m = machine(Profile::Original);
            // ROM: B . — an unbounded CPU loop, so the board keeps ticking.
            m.load_rom(&encode(0xeaff_fffe, false)).unwrap();
            // A one-instruction DSPP program that puts itself to sleep.
            m.board.chips.dsp.write_code(0, 0x8380);
            m.board
                .chips
                .dsp
                .write(crate::dsp::offsets::CLOCK_RELOAD, 0);
            if audlock {
                m.board
                    .chips
                    .dsp
                    .write(crate::dsp::offsets::AUDLOCK, 0x8000);
            }
            // DSPP running, AUDOUT enabled so the left/right clock runs.
            m.board.chips.clio.write(0x0340_17FC, 1);
            m.board.chips.clio.write(0x0340_0024, 0xc005_0f0f);
            for _ in 0..200 {
                m.run(1000);
            }
            m.statistics().dsp.instructions
        }

        let asleep = instructions_after(false);
        assert_eq!(
            asleep, 1,
            "with its down counter disabled and no audlock the program runs once and sleeps"
        );
        let locked = instructions_after(true);
        assert!(
            locked > 100,
            "the left/right edge must restart it every sample, got {locked}"
        );
    }

    #[test]
    fn a_byte_written_to_nvram_reads_back_through_the_bus() {
        //! The battery-backed store is one byte per word at 0x03140000
        //! ("only the lower byte of the word meaningful, upper bits read as
        //! zero" -- Panasonic FZ-1 Technical Guide, section 3-1-4). A title
        //! that cannot read back what it wrote decides the store is broken.
        let mut m = machine(Profile::Original);
        let base = memory::NVRAM_ADDR;
        for (index, value) in [(0u32, 0x5au32), (1, 0xa5), (0x7fff, 0x3c)] {
            let address = base + index * 4;
            write_word(&mut m, address, value);
            assert_eq!(
                read_word(&mut m, address),
                value,
                "byte {index} read back through the bus"
            );
            assert_eq!(
                m.nvram()[index as usize],
                value as u8,
                "byte {index} landed in the store itself"
            );
        }
        // One byte per word: the word after byte 0 is byte 1, not byte 0.
        write_word(&mut m, base, 0x11);
        write_word(&mut m, base + 4, 0x22);
        assert_eq!(m.nvram()[0], 0x11);
        assert_eq!(m.nvram()[1], 0x22);
        // Only the low byte is kept, and the upper bits read as zero.
        write_word(&mut m, base, 0xdead_beef);
        assert_eq!(read_word(&mut m, base), 0xef);
    }

    fn write_word(machine: &mut Machine, address: u32, word: u32) {
        machine.write(address, &encode(word, machine.cpu.configuration.big_endian));
    }

    fn read_word(machine: &mut Machine, address: u32) -> u32 {
        let bytes = machine.read(address, 4).try_into().unwrap();
        decode(bytes, machine.cpu.configuration.big_endian)
    }

    fn clear_dipir(machine: &mut Machine) {
        write_word(machine, 0x0340_0500, 0);
        write_word(machine, 0x0340_0540, 0x80);
        machine.board.chips.clio.apply_reset_status(0, true);
        write_word(
            machine,
            memory::CLIO_ADDR + clio::offsets::CLR_INT1_BITS,
            1 << 1,
        );
    }

    fn access(address: u32, width: arm60::Width, operation: arm60::Operation) -> arm60::Access {
        arm60::Access {
            address,
            width,
            operation,
            cycle: arm60::Cycle::NonSequential,
            privileged: true,
            locked: false,
            suppress_write: false,
        }
    }

    #[test]
    fn vram_write_attribution_is_a_switch_the_machine_cannot_see() {
        //! The attribution is host instrumentation, and it costs a second
        //! address decode on every store, so it is off unless a probe asks.
        //! Both settings must leave the machine in the same state, at the
        //! same cycle, with the same words in VRAM; only the host's counts
        //! differ. If the switch ever reached emulated behaviour, the two
        //! halves of this test would stop agreeing.
        use arm60::Bus;
        let run = |attribute: bool| {
            let mut m = machine(Profile::Original);
            m.set_vram_attribution(attribute);
            // A write below 0x100000 lifts the reset ROM overlay so stores
            // and loads reach fitted RAM.
            m.board
                .access(access(0, arm60::Width::Word, arm60::Operation::Write(0)));
            for i in 0..8u32 {
                m.board.current_pc = 0x4000 + i * 0x100;
                m.board.access(access(
                    memory::VRAM_ADDR + i * 4,
                    arm60::Width::Word,
                    arm60::Operation::Write(0xa5a5_0000 | i),
                ));
            }
            let words: Vec<u32> = (0..8)
                .map(|i| {
                    m.board
                        .access(access(
                            memory::VRAM_ADDR + i * 4,
                            arm60::Width::Word,
                            arm60::Operation::Read,
                        ))
                        .data
                })
                .collect();
            let pages: Vec<usize> = (0..0x2000)
                .filter(|&i| m.vram_writer_count(i) != 0)
                .collect();
            let counted: u64 = (0..0x2000).map(|i| m.vram_writer_count(i)).sum();
            (m.cycles(), words, pages, counted)
        };
        let (off_cycles, off_words, off_pages, off_counted) = run(false);
        let (on_cycles, on_words, on_pages, on_counted) = run(true);
        assert_eq!(off_cycles, on_cycles, "attribution changed the cycle count");
        assert_eq!(off_words, on_words, "attribution changed what VRAM holds");
        assert_eq!(off_counted, 0, "attribution counted while switched off");
        assert_eq!(on_counted, 8, "eight stores, eight counts");
        assert!(off_pages.is_empty());
        assert_eq!(on_pages.len(), 8, "one count per distinct code page");
    }

    fn attach_frame(machine: &mut Machine, address: u32, period: u32) {
        let frame = Framebuffer::new(
            DisplayControl::BlueMsysbits(0),
            1,
            PixelFormat::Rgb555,
            0x1357,
        )
        .unwrap();
        machine
            .attach_scanout(frame, vec![address; 320], NonZeroU32::new(period).unwrap())
            .unwrap();
    }

    #[test]
    fn player_bus_synthetic_wire_reaches_ram_and_latches_plyint() {
        //! Authority: Opera Hardware Specification, §§3.18.1–3.19.2;
        //! Opera Hardware Addresses, §2.1, pp.9,17; §2.4, p.25;
        //! WO 94/10636, pp.17–18,21–24 (synthetic raw wire report).
        for (profile, big_endian, destination, source) in [
            (Profile::Original, false, 0x0001_0000, 0x0020_1000),
            (Profile::Optimised, true, 0x0020_1000, 0x0001_0000),
        ] {
            let mut m = machine(profile);
            clear_dipir(&mut m);
            m.cpu.configuration.big_endian = big_endian;
            let input = 0x35ac_910eu32;
            let payload: Vec<_> = (0..27).rev().map(|bit| input & (1 << bit) != 0).collect();
            let report = crate::pbus::Report::extension(
                crate::pbus::ExtensionKind::Expansion,
                false,
                &payload,
            )
            .unwrap();
            m.board.chips.madam.player_bus.load(&[report]).unwrap();
            // Fit both directions and protect the boundary after word sixty.
            for i in 0..=60 {
                write_word(&mut m, destination + i * 4, 0xa5a5_5a5a);
                write_word(&mut m, source + i * 4, 0);
            }
            write_word(
                &mut m,
                memory::CLIO_ADDR + clio::offsets::SET_INT0_ENABLE,
                1 << 31,
            );
            write_word(
                &mut m,
                memory::CLIO_ADDR + clio::offsets::SET_INT1_ENABLE,
                1,
            );
            write_word(&mut m, memory::MADAM_ADDR + 0x570, destination);
            write_word(&mut m, memory::MADAM_ADDR + 0x578, source);
            write_word(&mut m, memory::MADAM_ADDR + 0x574, 59 << 2);
            write_word(&mut m, memory::MADAM_ADDR + 0x57c, u32::MAX);
            assert_eq!(read_word(&mut m, destination), 0xa5a5_5a5a);
            assert_eq!(m.board.chips.clio.interrupt_pending(1) & 1, 0);
            assert_eq!(read_word(&mut m, memory::MADAM_ADDR + 0x574), 59 << 2);

            write_word(&mut m, memory::MADAM_ADDR + 8, 1 << 15);
            for i in 0..60 {
                assert_eq!(
                    read_word(&mut m, destination + i * 4),
                    if i == 1 { input } else { 0 }
                );
            }
            assert_eq!(read_word(&mut m, destination + 240), 0xa5a5_5a5a);
            assert_eq!(
                read_word(&mut m, memory::MADAM_ADDR + 0x570),
                destination + 240
            );
            assert_eq!(read_word(&mut m, memory::MADAM_ADDR + 0x578), source + 240);
            assert_eq!(read_word(&mut m, memory::MADAM_ADDR + 0x574), 0x00ff_fffc);
            assert_eq!(m.board.chips.clio.interrupt_pending(1) & 1, 1);
            assert!(m.board.chips.clio.interrupt_requested());
            write_word(&mut m, memory::CLIO_ADDR + clio::offsets::CLR_INT1_BITS, 1);
            write_word(&mut m, memory::MADAM_ADDR + 8, 0);
            write_word(&mut m, memory::MADAM_ADDR + 8, 1 << 15);
            assert_eq!(read_word(&mut m, destination + 240), 0xa5a5_5a5a);
            assert!(!m.board.chips.clio.interrupt_requested());
        }
    }

    #[test]
    fn player_bus_refuses_unfitted_ram_before_partial_writes() {
        //! Authority: Opera Hardware Specification, §§3.18.1–3.19.2;
        //! Opera Hardware Addresses, §2.0 (fitted RAM); refusal is host policy.
        for (destination, source, register) in
            [(0x1000, 0x00ff_fffc, 0x578), (0x00ff_fffc, 0x1000, 0x570)]
        {
            let mut m = machine(Profile::Original);
            write_word(&mut m, 0x1000, 0xa5a5_5a5a);
            let chips = &mut m.board.chips;
            chips.madam.write(0x570, destination);
            chips.madam.write(0x578, source);
            chips.madam.write(0x574, 4);
            chips.madam.write(8, 1 << 15);
            m.board.service_player_bus();
            assert_eq!(
                m.board.chips.stopped,
                Some(Stop::UnsupportedAccess {
                    device: memory::Device::Madam,
                    offset: register
                })
            );
            assert_eq!(m.board.chips.madam.player_bus.read(0x574), Some(4));
            assert_eq!(
                &m.board.chips.dram[0x1000..0x1004],
                &0xa5a5_5a5au32.to_le_bytes()
            );
            assert_eq!(m.board.chips.clio.interrupt_pending(1) & 1, 0);
        }
    }

    #[test]
    fn boot_replaces_rom_resets_and_fetches_from_zero() {
        //! Authority: Opera Hardware Addresses, section 2.0;
        //! Opera Hardware Specification (1993-08-18), sections 6.1–6.1.3; Brief 028.
        for profile in [Profile::Original, Profile::Optimised] {
            let mut m = machine(profile);
            write_word(&mut m, 0, 0xe3a0_0007); // RAM would MOV r0,#7.
            m.load_rom(&vec![0xa5; 0x0010_0000]).unwrap();
            // Warm-start with a populated pipeline, from a different image.
            m.load_rom(&0xe3a0_0009u32.to_le_bytes()).unwrap();
            m.reset();
            m.step().unwrap();
            assert_eq!(m.cpu.register(0), 9);
            let result = m.boot(&0xe3a0_002au32.to_le_bytes()).unwrap();
            assert_eq!(result.instructions, 1);
            assert_eq!(result.stopped, None);
            assert_eq!(m.cpu.register(0), 42);
            assert_eq!(m.cpu.instruction_address(), 4);
            assert_eq!(m.cpu.cpsr() & 0xdf, 0xd3); // Supervisor; IRQ/FIQ masked.
            assert_eq!(m.reset_phase(), Some(ResetPhase::Released));
            assert_eq!(m.cycles(), result.cycles);
            assert_eq!(read_word(&mut m, 0), 0xe3a0_002a);
            assert_eq!(read_word(&mut m, 0x0300_0000), 0xe3a0_002a);
            assert_eq!(read_word(&mut m, 0x030f_fffc), 0);
            assert_eq!(m.board.chips.dram[..4], 0xe3a0_0007u32.to_le_bytes());
            assert_eq!(m.board.chips.clio.read(0x0340_0028) & 0x43, 1);

            // Invalid input or an externally held reset leaves prior state.
            let cycles = m.cycles();
            assert!(m.boot(&[]).is_err());
            assert_eq!(m.cycles(), cycles);
            assert_eq!(m.cpu.register(0), 42);
            m.begin_reset(ResetKind::Reset).unwrap();
            assert!(m.boot(&0xe3a0_0063u32.to_le_bytes()).is_err());
            assert_eq!(m.reset_phase(), Some(ResetPhase::Held));
            assert_eq!(&m.board.chips.rom[..4], &0xe3a0_002au32.to_le_bytes());
        }
    }

    #[test]
    fn reset_controls_the_running_board_and_releases_into_rom() {
        //! Authority: Opera Hardware Specification (1993-08-18), sections 6.1–6.1.3;
        //! Opera Hardware Addresses, section 2.1, STATBITS and section 2.4, CSTATBITS.
        for profile in [Profile::Original, Profile::Optimised] {
            for (kind, status, diag) in [
                (ResetKind::Reset, 1, 0),
                (ResetKind::RollOverDoggie, 2, 0),
                (ResetKind::DiagRestart, 3, 1),
                (ResetKind::SoftReset, 3, 0),
                (ResetKind::DipirReset, 0x43, 1),
            ] {
                let mut m = machine(profile);
                write_word(&mut m, 0, 0xe3a0_0007); // RAM would MOV r0,#7.
                m.load_rom(&encode(0xe3a0_002a, false)).unwrap(); // ROM MOV r0,#42.
                m.board.chips.clio.write(0x0340_0028, 3);
                m.board.chips.madam.words[0x28 / 4] = 0xf1;
                m.board.chips.clio.write(0x0340_0100, 9);
                m.board.chips.clio.write(0x0340_0200, 1);
                m.board.chips.dsp.push_dma_word(0, 0x1234);
                attach_frame(&mut m, 0x100, 1);
                m.set_timing(Timing {
                    timer_period: NonZeroU32::new(1),
                    video: Some(VideoTiming {
                        period: NonZeroU32::new(1).unwrap(),
                        counts_per_line: 8,
                        lines_per_field: 4,
                    }),
                });
                m.begin_reset(kind).unwrap();
                if matches!(
                    kind,
                    ResetKind::DiagRestart | ResetKind::SoftReset | ResetKind::DipirReset
                ) {
                    assert_eq!(m.reset_phase(), Some(ResetPhase::WaitingForCpuCycle));
                    m.advance_reset(ResetClock::Mclk, 255);
                    assert_eq!(m.release_reset(), None);
                    // A real bus-cycle boundary, without completing an instruction.
                    m.board
                        .access(access(0, arm60::Width::Word, arm60::Operation::Fetch));
                }
                assert!(m.during_reset().unwrap().cpu_reset);
                assert_eq!(m.stopped(), Some(Stop::ResetHeld));
                assert_eq!(m.board.chips.clio.read(0x0340_0028) & 0x43, 3);
                assert_eq!(m.board.chips.madam.words[0x28 / 4] & 1, 1);
                let h = m.board.chips.clio.h_count();
                let v = m.board.chips.clio.v_count();
                let timer = m.board.chips.clio.read(0x0340_0100);
                let frames = m.scanout().unwrap().frames;
                let aborts = m.board.bus.abort_bits();
                let ram = m.board.chips.dram[..4].to_vec();
                let run = m.run(10);
                assert_eq!((run.instructions, run.cycles, run.frames), (0, 0, 0));
                assert_eq!(run.stopped, Some(Stop::ResetHeld));
                m.idle(10);
                write_word(&mut m, 0, 0xdead_beef);
                assert_eq!(m.read(0x0400_0000, 4), [0; 4]); // No abort-latch mutation.
                assert_eq!(m.board.bus.abort_bits(), aborts);
                assert_eq!(&m.board.chips.dram[..4], ram);
                assert_eq!(m.board.chips.clio.h_count(), h);
                assert_eq!(m.board.chips.clio.v_count(), v);
                assert_eq!(m.board.chips.clio.read(0x0340_0100), timer);
                assert_eq!(m.scanout().unwrap().frames, frames);
                if kind != ResetKind::Reset {
                    let (clock, wrong) = if kind == ResetKind::RollOverDoggie {
                        (ResetClock::Tick, ResetClock::Mclk)
                    } else {
                        (ResetClock::Mclk, ResetClock::Tick)
                    };
                    m.advance_reset(wrong, 255);
                    assert_eq!(m.release_reset(), None);
                    m.advance_reset(clock, 3);
                    assert_eq!(m.release_reset(), None);
                    m.advance_reset(clock, 1);
                }
                let release = m.release_reset().unwrap();
                assert_eq!(m.board.chips.clio.read(0x0340_0028) & 0x43, status);
                assert_eq!(m.board.chips.madam.words[0x28 / 4] & 0xf1, diag);
                assert_eq!(m.cpu.instruction_address(), 0);
                assert_eq!(m.cpu.cpsr() & 0xdf, 0xd3);
                assert_eq!(
                    release.watchdog_active,
                    if kind == ResetKind::DipirReset {
                        None
                    } else {
                        Some(false)
                    }
                );
                let full = matches!(kind, ResetKind::Reset | ResetKind::RollOverDoggie);
                assert_eq!(
                    m.board.chips.dsp.channel(0).dma_word(),
                    if full { None } else { Some(0x1234) }
                );
                assert_eq!(m.board.chips.clio.read(0x0340_0200) & 1, u32::from(!full));
                let run = m.run(1);
                assert_eq!(run.instructions, 1);
                assert_eq!(run.stopped, None);
                assert_eq!(m.cpu.register(0), 42); // Real CPU fetch uses the ROM overlay.
                assert!(run.frames > 0); // Existing loop/capture wiring resumes.
                assert_eq!(m.release_reset(), None);
            }
        }
    }

    #[test]
    fn clio_commands_enter_reset_at_the_cpu_cycle_boundary() {
        //! Authority: Opera Hardware Specification (1993-08-18), sections 6.1–6.1.2.
        for (command, dipir) in [(0x10, false), (0x30, true)] {
            for address in [0, 0x0020_0000, memory::ROM_ADDR, 0x0100_0000] {
                let mut m = machine(Profile::Original);
                // STR r0,[r1], from DRAM, VRAM, real ROM or overlaid ROM
                // at an otherwise unfitted RAM address. Writing zero to the
                // cause bits clears them in the same CLIO command.
                if address < 0x0030_0000 {
                    write_word(&mut m, 0, 0); // ROM software first removes overlay.
                    write_word(&mut m, address, 0xe581_0000);
                } else {
                    m.load_rom(&encode(0xe581_0000, false)).unwrap();
                    m.reset();
                }
                m.cpu.set_register(15, address);
                m.cpu.set_register(0, command);
                m.cpu.set_register(1, 0x0340_0028);
                m.board.chips.madam.words[0x28 / 4] = 1;
                m.step().unwrap();
                assert_eq!(m.reset_phase(), Some(ResetPhase::Held));
                assert_eq!(m.run(1).stopped, Some(Stop::ResetHeld));
                assert_eq!(m.release_reset(), None);
                m.advance_reset(ResetClock::Mclk, 4);
                let release = m.release_reset().unwrap();
                assert_eq!(release.status.dipires, dipir);
                assert_eq!(release.status.diagresbit, dipir);
                assert_eq!(
                    m.board.chips.clio.read(0x0340_0028),
                    if dipir { 0x40 } else { 0 }
                );
            }
        }
        let mut m = machine(Profile::Original);
        m.board.chips.clio.write(0x0340_0038, 0xe581_0000); // STR in CLIO SEED.
        m.cpu.set_register(15, 0x0340_0038);
        m.cpu.set_register(0, 0x10);
        m.cpu.set_register(1, 0x0340_0028);
        assert_eq!(
            m.step(),
            Err(Stop::UnsupportedAccess {
                device: memory::Device::Clio,
                offset: clio::offsets::CSTATBITS,
            })
        );
        assert_eq!(m.reset_phase(), Some(ResetPhase::Released)); // Invalid command origin.

        let mut m = machine(Profile::Original);
        write_word(&mut m, 0x0340_0028, 0x10); // Caller-qualified trace command.
        assert_eq!(m.reset_phase(), Some(ResetPhase::WaitingForCpuCycle));
        m.cpu_cycle_end();
        assert_eq!(m.reset_phase(), Some(ResetPhase::Held));

        let mut m = machine(Profile::Original);
        m.begin_reset(ResetKind::DiagRestart).unwrap();
        m.advance_reset(ResetClock::Mclk, 255);
        assert_eq!(m.release_reset(), None); // No CPU cycle, no diagnostic recovery.
        assert!(m.begin_reset(ResetKind::SoftReset).is_err());
        m.begin_reset(ResetKind::Reset).unwrap(); // R can recover the pending DR.
        assert!(m.release_reset().unwrap().status.ponbit);
    }

    #[test]
    fn reset_overlay_covers_all_ram_and_low_writes_remove_it() {
        //! Authority: Opera Hardware Specification (1993-08-18), section 2.3.1.
        let mut m = machine(Profile::Original);
        m.load_rom(&[0x12, 0x34, 0x56, 0x78]).unwrap();
        m.reset();
        assert_eq!(m.read(0, 4), [0x12, 0x34, 0x56, 0x78]);
        assert_eq!(m.read(0x0020_0000, 4), [0x12, 0x34, 0x56, 0x78]);
        assert_eq!(m.read(0x02f0_0000, 4), [0x12, 0x34, 0x56, 0x78]); // Unfitted RAM.
        write_word(&mut m, 0x0020_0000, 0xaabb_ccdd);
        assert_eq!(m.read(0, 4), [0x12, 0x34, 0x56, 0x78]); // Not a low write.
        write_word(&mut m, 0x100, 0x89ab_cdef); // Not necessarily zero to address zero.
        assert_eq!(read_word(&mut m, 0x100), 0x89ab_cdef);
        assert_eq!(read_word(&mut m, 0x0020_0000), 0xaabb_ccdd);
        assert_eq!(m.read(0x0300_0000, 4), [0x12, 0x34, 0x56, 0x78]);
    }

    #[test]
    fn real_reset_applies_r_markers_and_preserves_retained_state() {
        let mut m = machine(Profile::Original);
        // Literal selectors and expectations from the PDF, not constants or
        // reset defaults copied from the chips. Keep source clocks disabled.
        for (offset, value) in [
            (0x4, 0xabc0_0000),
            (0x8, 37),
            (0xc, 99),
            (0x20, 3),
            (0x24, 0x8000_ffff),
            (0x30, 517),
            (0x34, 0x80b),
            (0x38, 0x1234_5678),
            (0x40, 0x1234),
            (0x48, 0x5678),
            (0x50, 0x8765),
            (0x60, 0x1234),
            (0x68, 0x5678),
            (0x84, 0xf0),
            (0x88, 3),
            (0x100, 0x1234),
            (0x104, 0xabcd),
            (0x200, u32::MAX),
            (0x208, u32::MAX),
            (0x220, 0x2a5),
            (0x304, u32::MAX),
        ] {
            write_word(&mut m, 0x0340_0000 + offset, value);
        }
        for (offset, value) in [
            (4, 0x1e00),
            (8, 0x002b_e07f),
            (0xc, 0),
            (0x28, 0xc),
            (0x40, 65),
            (0x110, 0xdead_beef),
            (0x120, 0x1234_5678),
            (0x130, 0x1414),
            (0x134, 0x00ef_013f),
            (0x138, 0x0020_1000),
            (0x13c, 0x0020_2000),
            (0x140, 0x1234_0000),
        ] {
            write_word(&mut m, 0x0330_0000 + offset, value);
        }
        // Hardware-owned status is dirtied directly: CPU cannot set CEL flags.
        m.board.chips.madam.words[0x28 / 4] |= 0xf1;
        m.board.chips.madam.words[0x24 / 4] = 0x78;
        m.board.chips.madam.raster.position = Some([123, 456]);
        write_word(&mut m, 0x100, 0x89ab_cdef);
        write_word(&mut m, 0x0020_0000, 0xfeed_face);
        m.load_rom(&[1, 2, 3, 4]).unwrap();
        attach_frame(&mut m, 0x0020_0000, 100);
        m.board.chips.dsp.noise();
        m.board.chips.dsp.push_dma_word(0, 0x1234);
        write_word(&mut m, 0x0340_17d0, 0xabcd);
        let _ = read_word(&mut m, 0x0400_0000);
        assert_eq!(m.board.bus.abort_bits(), 1 << 7);
        m.cpu.set_register(2, 0x8765_4321);
        m.cpu.set_register(15, 0x100);

        m.reset();
        assert_eq!(m.cycles(), 0);
        assert_eq!(m.cpu.instruction_address(), 0);
        assert_eq!(m.cpu.cpsr() & 0xdf, 0xd3);
        assert_eq!(m.cpu.register(2), 0x8765_4321);
        assert_eq!(m.board.bus.abort_bits(), 0);
        for offset in [0x20, 0x24, 0x40, 0x50, 0x60, 0x68, 0x200, 0x208, 0x304] {
            assert_eq!(
                read_word(&mut m, 0x0340_0000 + offset),
                0,
                "CLIO {offset:x}"
            );
        }
        // RED's enable-word-zero bit 31 reads one even after the latch clears.
        assert_eq!(read_word(&mut m, 0x0340_0048), 0x8000_0000);
        assert_eq!(read_word(&mut m, 0x0340_0084) & 0xf0, 0);
        assert_eq!(read_word(&mut m, 0x0340_0088), 0);
        for (offset, value) in [
            (0x30, 517),
            (0x34, 0x80b),
            (0x38, 0x1234_5678),
            (0x100, 0x1234),
            (0x104, 0xabcd),
            (0x220, 0x2a5),
        ] {
            assert_eq!(read_word(&mut m, 0x0340_0000 + offset), value);
        }
        assert_eq!(m.board.chips.clio.system_bits(), 0xabc0_0000);
        assert_eq!(m.board.chips.clio.vblank0_line(), 37);
        assert_eq!(m.board.chips.clio.vblank1_line(), 99);
        assert_eq!(m.board.chips.clio.random(), 0x1234_5678);
        assert_eq!(read_word(&mut m, 0x0340_0000), 0x0201_0000);
        assert_eq!(read_word(&mut m, 0x0330_0000), 0x0101_0000);
        assert_eq!(read_word(&mut m, 0x0330_0008), 0);
        assert_eq!(read_word(&mut m, 0x0330_000c), 0x007f_ffff);
        assert_eq!(read_word(&mut m, 0x0330_0024), 0);
        assert_eq!(read_word(&mut m, 0x0330_0028), 0xc);
        assert_eq!(read_word(&mut m, 0x0330_0040), 1);
        for (offset, value) in [
            (0x110, 0xdead_beef),
            (0x120, 0x1234_5678),
            (0x130, 0x1414),
            (0x134, 0x00ef_013f),
            (0x138, 0x0020_1000),
            (0x13c, 0x0020_2000),
            (0x140, 0x1234_0000),
        ] {
            assert_eq!(read_word(&mut m, 0x0330_0000 + offset), value);
        }
        assert_eq!(m.board.chips.madam.raster.position, Some([123, 456]));
        assert_eq!(read_word(&mut m, 0x0340_0028), 1); // PON, not all causes clear.
        assert_eq!(m.read(0, 4), [1, 2, 3, 4]); // Release reads ROM, not retained RAM.
        write_word(&mut m, 0, 0); // ROM software's overlay removal.
        assert_eq!(read_word(&mut m, 0x100), 0x89ab_cdef);
        assert_eq!(read_word(&mut m, 0x0020_0000), 0xfeed_face);
        assert_eq!(m.read(0x0300_0000, 4), [1, 2, 3, 4]);
        // Existing DSP reset policy, not a passage-backed FIFO/noise value.
        assert_eq!(m.board.chips.dsp.channel(0).dma_word(), None);
        assert_eq!(m.board.chips.dsp.peek(0xea), 0x6b2d);
        assert_eq!(read_word(&mut m, 0x0340_17d0), 0);
        // There is no reset fill for literal pixels.
        assert!(m
            .scanout()
            .unwrap()
            .frame()
            .picture()
            .pixels
            .iter()
            .all(|&p| p == 0x1357));
    }

    #[test]
    fn run_uses_bus_cycles_and_preserves_profile_observations() {
        //! Authority: ARM60 DS3553, §§7.1,7.4,7.5; Brief 055, passive bus observation.
        let mut observations = Vec::new();
        for profile in [Profile::Original, Profile::Optimised] {
            let mut m = machine(profile);
            // MOV r0,#42; STR r0,[r1]; LDRB r2,[r1]; LDR r4,[r3]; B .
            for (index, word) in [
                0xe3a0_002a,
                0xe581_0000,
                0xe5d1_2000,
                0xe593_4000,
                0xeaff_fffe,
            ]
            .into_iter()
            .enumerate()
            {
                write_word(&mut m, index as u32 * 4, word);
            }
            m.cpu.set_register(1, 0x100);
            m.cpu.set_register(3, 0x0340_0030);
            attach_frame(&mut m, 0x100, 2);
            m.set_timing(Timing {
                timer_period: NonZeroU32::new(3),
                video: Some(VideoTiming {
                    period: NonZeroU32::new(1).unwrap(),
                    counts_per_line: 11,
                    lines_per_field: 7,
                }),
            });
            // Compare enabled and disabled observation on the same program.
            let tracing = profile == Profile::Original;
            m.set_access_trace(tracing);
            let before = m.cycles();
            let result = m.run(40);
            assert_eq!(result.stopped, None);
            assert!(result.cycles >= 40);
            assert_eq!(m.cycles(), before + result.cycles);
            assert_eq!(m.cpu.register(0), 42);
            assert_eq!(m.cpu.register(2), 42);
            // Startup+MOV=3, STR=2, LDRB=3 (including its I cycle), then
            // LDR's prefetch=1: nine CPU cycles before the data read.
            // ARM60 DS3553 section 7.1, 7.4 and 7.5 cycle sequences.
            // Opera Hardware Specification section 2.2.1 gives their
            // lengths: N RAM 5 ticks (the first fetch, the store, the fetch
            // after the store, the byte load), S RAM and internal 2. That is
            // 5+2+2, 2+5, 5+5+2, 2 = 30 ticks: HCNT is 15 at the data read.
            assert_eq!(m.cpu.register(4), 15);
            let records: Vec<_> = m.drain_access_trace().collect();
            assert!(m.access_trace().is_empty());
            if tracing {
                assert_eq!(records.len(), 1);
                assert_eq!(records[0].cycle, before + 15);
                assert_eq!(records[0].address, 0x0340_0030);
                assert_eq!(records[0].width, Width::Word);
                assert_eq!(records[0].device, memory::Device::Clio);
                assert_eq!(
                    records[0].outcome,
                    Outcome::Delivered {
                        device: memory::Device::Clio,
                        offset: 0x30,
                    }
                );
                assert!(!records[0].write);
                assert_eq!(records[0].value, 15);
            } else {
                assert!(records.is_empty());
            }
            assert_eq!(m.board.chips.dram[0x100..0x104], [42, 0, 0, 0]);
            let pixels = m.scanout().unwrap().frame().picture().pixels.to_vec();
            assert_eq!(pixels, vec![42; 320]);
            assert_eq!(result.frames, result.cycles / 2);
            observations.push((
                result,
                m.cpu.register(4),
                m.board.chips.clio.h_count(),
                m.board.chips.clio.v_count(),
                m.board.chips.clio.interrupt_pending(0),
                pixels,
            ));
            assert_eq!(m.run(0), Run::default());
            if tracing {
                // Reserved CLIO accesses must remain visible to the observer.
                m.board.transfer(Access::word(0x0340_0c00), None);
                let rejected: Vec<_> = m.drain_access_trace().collect();
                assert_eq!(rejected.len(), 1);
                assert_eq!(rejected[0].address, 0x0340_0c00);
                assert_eq!(
                    rejected[0].outcome,
                    Outcome::Aborted(memory::Abort::BadDecode)
                );
            }
        }
        assert_eq!(observations[0], observations[1]);
    }

    #[test]
    fn accesses_precede_timer_video_and_frame_events() {
        //! Authority: Opera Hardware Specification (1993-08-18), section 2.5,
        //! p.29; Opera Hardware Addresses, section 2.4, pp.23–24; Brief 015.
        let mut m = machine(Profile::Original);
        m.board
            .chips
            .clio
            .write(memory::CLIO_ADDR + clio::offsets::CLR_INT1_BITS, 1 << 1);
        // Configure directly so setup itself does not consume clock pulses.
        m.board.chips.clio.write(0x0340_0108, 1); // Timer 1: a count of two.
        m.board.chips.clio.write(0x0340_0200, 0x10);
        // Exercise the documented H=1800 / V=2047 safety limits and V=4
        // restart. Caller geometry no longer controls CLIO's counters.
        m.board.chips.clio.write(0x0340_0030, 1799);
        m.board.chips.clio.write(0x0340_0034, 2046);
        m.board.chips.clio.write(0x0340_0008, 2047); // VINT0.
        m.board.chips.clio.write(0x0340_000c, 4); // VINT1.
        attach_frame(&mut m, 0x100, 1);
        m.set_timing(Timing {
            timer_period: NonZeroU32::new(1),
            video: Some(VideoTiming {
                period: NonZeroU32::new(1).unwrap(),
                counts_per_line: 2,
                lines_per_field: 2,
            }),
        });
        write_word(&mut m, 0x100, 0x1234);
        assert_eq!(m.scanout().unwrap().frame().picture().pixels[0], 0x1234);
        assert_eq!(m.board.chips.clio.h_count(), 1800);
        assert_eq!(m.board.chips.clio.interrupt_pending(0), 0);
        // Read sees HCNT=1800 before the next pulse expires timer 1 and
        // enters line 2047. Idle supplies one full H cycle without the CPU.
        assert_eq!(read_word(&mut m, 0x0340_0030), 1800);
        assert_eq!(m.board.chips.clio.h_count(), 0);
        // The vertical interrupt waits for HCOUNT 4 of its line.
        assert_eq!(m.board.chips.clio.interrupt_pending(0), 1 << 10);
        assert_eq!(m.board.chips.clio.v_count(), 2047);
        m.idle(1801);
        assert_eq!(m.cycles(), 1803);
        assert_eq!(m.cpu.instruction_address(), 0);
        assert_eq!(m.board.chips.clio.h_count(), 0);
        assert_eq!(m.board.chips.clio.v_count(), 0x804);
        assert_eq!(m.board.chips.clio.interrupt_pending(0), (1 << 10) | 1);
        assert_eq!(m.scanout().unwrap().frames, 1803);
    }

    #[test]
    fn slack_clock_advances_timers_without_an_explicit_period() {
        //! Authority: Opera Hardware Specification (1993-08-18), sections 2.2,
        //! 3.12, pp.15,72; Brief 050.
        let mut m = machine(Profile::Original);
        m.board.chips.clio.write(0x0340_0100, 2);
        m.board.chips.clio.write(0x0340_0200, 1);
        m.board.chips.clio.write(0x0340_0220, 1);

        m.idle(32); // 64 M25M ticks: Slack holds the timer stack one tick short.
        assert_eq!(m.board.chips.clio.read(0x0340_0100), 2);
        m.idle(1); // 66 ticks: 64 + Slack, one timer pulse.
        assert_eq!(m.board.chips.clio.read(0x0340_0100), 1);

        m.set_timing(Timing {
            timer_period: NonZeroU32::new(1),
            video: None,
        });
        m.idle(1);
        assert_eq!(m.board.chips.clio.read(0x0340_0100), 0);
    }

    #[test]
    fn cd_rom_decode_reaches_only_device_zero_and_the_mounted_drive() {
        //! Authority: Opera Hardware Addresses (1993-10-20), §2.4, pp.31–32;
        //! Panasonic FZ-1 Technical Guide (US), §§4-2,4-3-3.
        use crate::drive::Operation;
        let mut m = machine(Profile::Original);
        m.drive()
            .mount(std::io::Cursor::new([0x71, 0x62, 0x53, 0x44]))
            .unwrap();
        // Every nonzero device, including motherboard buffers, is isolated.
        for device in 1..=15 {
            write_word(&mut m, 0x0340_053c, 0xa0 | device);
            for byte in [0x10, 0, 0, 0, 0, 0, 0] {
                write_word(&mut m, 0x0340_05bc, byte);
            }
            assert_eq!(m.drive().pending_operation(), None);
        }
        write_word(&mut m, 0x0340_0500, 0xdead_be00);
        assert_eq!(read_word(&mut m, 0x0340_053c), 0);
        assert_eq!(read_word(&mut m, 0x0340_0540) & 0x80, 0x80);
        write_word(&mut m, 0x0340_057c, 0x80); // acknowledge media access
        assert_eq!(read_word(&mut m, 0x0340_0540) & 0x80, 0);
        m.board.chips.clio.apply_reset_status(0, true);
        for byte in [0x10, 0, 0, 0, 0, 0] {
            // Upper 24 bits must not enter the command FIFO.
            write_word(&mut m, 0x0340_0580, 0xffffff00 | byte);
        }
        assert_eq!(m.drive().pending_operation(), None);
        write_word(&mut m, 0x0340_05bc, 0);
        assert_eq!(m.drive().pending_operation(), Some(Operation::ReadData));
        m.drive().refill_from_medium(1, 3).unwrap();
        assert_eq!(read_word(&mut m, 0x0340_057c) & 0x30, 0x20);
        for byte in [0x62, 0x53, 0x44] {
            assert_eq!(read_word(&mut m, 0x0340_05fc), byte);
        }
        m.drive().complete(&[], Some(0xd3)).unwrap();
        assert_eq!(read_word(&mut m, 0x0340_0580), 0x10);
        assert_eq!(read_word(&mut m, 0x0340_05bc), 0xd3);
        assert_eq!(read_word(&mut m, 0x0340_0540) & 0x30, 0);
        assert_eq!(m.stopped(), None);
    }

    #[test]
    fn denied_expansion_cycle_aborts_the_cpu_instead_of_stopping_the_machine() {
        //! Authority: Opera Hardware Addresses (1993-10-20), §2.4 pp.30-31;
        //! Opera Hardware Specification, §§3.22.2-3.22.4 pp.105-107. Only the
        //! on-board drive and buffer logic answer an expansion cycle: a select
        //! of an absent device finds no responder and stretches into the CPU's
        //! CLIOT data abort. The kernel's CatchDataAborts handles that during
        //! enumeration, so this must not become a machine stop — the stop is
        //! what stranded the guest before the DataStream folio was created.
        let mut m = machine(Profile::Original);
        m.board.bus.clear_abort_bits();
        // Device zero is the internal drive; every other device is absent.
        write_word(&mut m, 0x0340_053c, 0xa0 | 1);
        // Polling the absent device is the denied cycle.
        assert_eq!(read_word(&mut m, 0x0340_0540), 0);
        // The denial reaches the CPU as a data abort (CLIOT, AbortBits bit 2),
        // the outcome CatchDataAborts expects; execution is still alive.
        assert_ne!(m.board.bus.abort_bits() & (1 << 2), 0, "CLIOT abort raised");
        assert_eq!(m.stopped(), None, "denial must not stop the machine");
        // The abort does not latch: the next, valid access completes cleanly.
        m.board.bus.clear_abort_bits();
        write_word(&mut m, 0x0340_053c, 0);
        assert_eq!(read_word(&mut m, 0x0340_0540) & 0x80, 0x80);
        assert_eq!(m.board.bus.abort_bits(), 0);
        assert_eq!(m.stopped(), None);
    }

    #[test]
    fn cd_rom_undefined_fifo_reads_and_unknown_commands_stop_explicitly() {
        //! Authority: Panasonic FZ-1 Technical Guide (US), §4-3-3;
        //! WO 94/16382, II.D. No empty-FIFO bus value is specified.
        for (offset, reason) in [
            (0x580, "CD-ROM status FIFO is empty; host reply required"),
            (0x5c0, "CD-ROM data FIFO is empty; host byte range required"),
        ] {
            let mut m = machine(Profile::Original);
            clear_dipir(&mut m);
            m.board
                .chips
                .read(memory::Device::Clio, offset, Width::Word);
            assert_eq!(m.board.chips.stopped, Some(Stop::CdRom { offset, reason }));
        }
        let mut m = machine(Profile::Original);
        clear_dipir(&mut m);
        for byte in [0x7f, 0, 0, 0, 0, 0, 0] {
            m.board
                .chips
                .write(memory::Device::Clio, 0x580, Width::Word, byte);
        }
        assert_eq!(m.drive().pending_operation(), None);
        assert_eq!(
            m.board.chips.stopped,
            Some(Stop::CdRom {
                offset: 0x580,
                reason: "empty command or undocumented operation code",
            })
        );
    }

    #[test]
    fn expansion_dma_moves_selected_device_bytes_to_fitted_ram() {
        //! Authority: Opera Hardware Addresses (1993-10-20), section 2.1, p.17;
        //! section 2.4, pp.24,29-31; Brief 050.
        let mut m = machine(Profile::Original);
        write_word(&mut m, 0x0340_0500, 0); // WRSEL device 0.
        m.board
            .chips
            .clio
            .xbus_mut()
            .device0_mut()
            .drive()
            .submit(&[0x10, 0, 0, 0, 0, 0, 0])
            .unwrap();
        m.drive().refill(&[0x12, 0x34, 0x56, 0x78]).unwrap();
        write_word(&mut m, 0x0340_0500, 3);
        write_word(&mut m, 0x0330_0540, 0x100);
        write_word(&mut m, 0x0330_0544, 4);
        write_word(&mut m, 0x0340_040c, 4);
        write_word(&mut m, 0x0340_0304, 1 << 20);
        write_word(&mut m, 0x0340_0400, 1 << 11);
        assert_eq!(m.drive().data_pending(), 4);
        assert_eq!(read_word(&mut m, 0x0340_040c), 4);
        write_word(&mut m, 0x0340_0500, 0);

        assert_eq!(&m.board.chips.dram[0x100..0x104], &[0x12, 0x34, 0x56, 0x78]);
        assert_eq!(read_word(&mut m, 0x0330_0540), 0x104);
        assert_eq!(read_word(&mut m, 0x0330_0544), 0);
        assert_eq!(read_word(&mut m, 0x0340_040c), 0);
        assert_eq!(
            read_word(&mut m, 0x0340_0400) & (1 << 11),
            0,
            "DMAON clears at completion"
        );
        assert_ne!(m.board.chips.clio.interrupt_pending(0) & (1 << 29), 0);
    }

    #[test]
    fn cpu_accesses_take_their_documented_ticks() {
        //! Authority: Opera Hardware Specification (1993-08-18), section
        //! 2.2.1, p.15; section 2.2.4, p.18; section 3.18, p.92; section 3.3.
        use arm60::Cycle::{NonSequential as N, Sequential as S};
        let mut m = machine(Profile::Original);
        let at = |device| Outcome::Delivered { device, offset: 0 };
        let ram = at(memory::Device::Dram);
        let b = &mut m.board;
        assert_eq!(b.access_ticks(S, &ram, false, 0x104), 2);
        assert_eq!(b.access_ticks(S, &ram, true, 0x104), 2);
        assert_eq!(b.access_ticks(N, &ram, false, 0x104), 5);
        // A page break at a 64-word boundary adds three ticks.
        assert_eq!(b.access_ticks(S, &ram, false, 0x200), 5);
        assert_eq!(
            b.access_ticks(S, &at(memory::Device::Vram), false, 0x20_0004),
            2
        );
        assert_eq!(
            b.access_ticks(S, &at(memory::Device::Rom), false, 0x0300_0004),
            35
        );
        assert_eq!(
            b.access_ticks(N, &at(memory::Device::Clio), false, 0x0340_0000),
            5
        );
        assert_eq!(
            b.access_ticks(S, &at(memory::Device::Clio), false, 0x0340_0004),
            3
        );
        assert_eq!(
            b.access_ticks(N, &at(memory::Device::Madam), false, 0x0330_0000),
            5
        );
        assert_eq!(
            b.access_ticks(S, &at(memory::Device::Madam), false, 0x0330_0004),
            2
        );
        assert_eq!(
            b.access_ticks(S, &at(memory::Device::Sport), false, 0x0320_0000),
            7
        );
        assert_eq!(
            b.access_ticks(S, &at(memory::Device::Sport), true, 0x0320_0000),
            6
        );
        assert_eq!(
            b.access_ticks(S, &at(memory::Device::SlowBus), false, 0x0310_0000),
            7
        );
        assert_eq!(
            b.access_ticks(S, &at(memory::Device::Nvram), false, 0x0314_0000),
            13
        );
        assert_eq!(
            b.access_ticks(S, &at(memory::Device::SlowBus), false, 0x0318_0000),
            7
        );
        assert_eq!(
            b.access_ticks(S, &at(memory::Device::SlowBus), false, 0x031c_0000),
            13
        );
        // After an internal cycle RAM takes the short non-sequential and
        // hardware the full five.
        b.after_internal = true;
        assert_eq!(b.access_ticks(N, &ram, false, 0x104), 3);
        assert_eq!(
            b.access_ticks(S, &at(memory::Device::Madam), false, 0x0330_0004),
            5
        );
        b.after_internal = false;
        // The bus coming back from another requester costs the page break.
        b.bus_returned = true;
        assert_eq!(b.access_ticks(S, &ram, false, 0x104), 5);
        b.bus_returned = false;

        // Two five-tick accesses are ten ticks: five board cycles, the odd
        // tick of the first carried into the second.
        // Reset leaves ROM overlaid on RAM, and a ROM read is 35 ticks.
        m.board.chips.rom_overlay = false;
        let before = m.cycles();
        let mut read = access(0x104, arm60::Width::Word, arm60::Operation::Read);
        read.cycle = N;
        assert_eq!(m.board.access(read).wait_cycles, 1);
        assert_eq!(m.board.access(read).wait_cycles, 2);
        assert_eq!(m.cycles(), before + 5);
        read.cycle = S;
        assert_eq!(m.board.access(read).wait_cycles, 0);
        assert_eq!(m.cycles(), before + 6);
    }

    #[test]
    fn overclock_frees_the_bus_and_then_drops_every_wait() {
        //! Authority: none; host choice (CLEAN-ROOM.md, section 6). The
        //! documented machine is the default and is what every other test
        //! runs.
        let mut m = machine(Profile::Original);
        assert_eq!(m.overclock(), 0);
        m.board.chips.rom_overlay = false;
        let mut read = access(0x104, arm60::Width::Word, arm60::Operation::Read);
        read.cycle = arm60::Cycle::NonSequential;

        // Level 1: time another requester held the bus is not charged, and
        // the CPU's own cycles keep their documented five ticks.
        m.set_overclock(1);
        m.board.chips.madam.bus_hold_x9 = 100 * 9;
        let before = m.cycles();
        m.board.access(read);
        m.board.access(read);
        assert_eq!(m.cycles(), before + 5);
        assert_eq!(m.board.chips.madam.bus_hold_x9, 0);

        // Level 2: every access is one board cycle as well.
        m.set_overclock(2);
        m.board.chips.madam.bus_hold_x9 = 100 * 9;
        let before = m.cycles();
        assert_eq!(m.board.access(read).wait_cycles, 0);
        assert_eq!(m.board.access(read).wait_cycles, 0);
        assert_eq!(m.cycles(), before + 2);

        // Off again: the documented machine.
        m.set_overclock(0);
        let before = m.cycles();
        m.board.access(read);
        m.board.access(read);
        assert_eq!(m.cycles(), before + 5);
    }

    /// Direct memory replies and their cycle charges agree with the full bus.
    #[test]
    fn overclock_fast_memory_matches_full_cpu_bus() {
        use arm60::{Operation::*, Width::*};
        for level in [1, 2] {
            for big_endian in [false, true] {
                let mut fast = machine(Profile::Original);
                let mut full = machine(Profile::Original);
                for machine in [&mut fast, &mut full] {
                    machine.set_overclock(level);
                    machine.board.chips.big_endian = big_endian;
                    machine.board.chips.rom[..4].copy_from_slice(&[1, 2, 3, 4]);
                }
                for (region, address) in [memory::DRAM_ADDR, memory::VRAM_ADDR]
                    .into_iter()
                    .enumerate()
                {
                    let requests = [
                        access(address, Word, Write(0x0123_4567)),
                        access(address + 1, Byte, Read),
                        access(address + 2, Byte, Write(0xfefe_fefe)),
                        access(address, Word, Read),
                        access(memory::ROM_ADDR, Word, Fetch),
                        access(memory::ROM_ADDR + 1, Byte, Read),
                    ];
                    for mut request in requests {
                        if region == 1 {
                            request.cycle = arm60::Cycle::Sequential;
                        }
                        assert_eq!(
                            fast.board.fast_cpu_access(request).unwrap(),
                            full.board.cpu_access(request)
                        );
                        assert_eq!(fast.cycles(), full.cycles());
                    }
                }
                let mut suppressed = access(0, Word, Write(0));
                suppressed.suppress_write = true;
                for request in [
                    suppressed,
                    access(1, Word, Read),
                    access(memory::ROM_ADDR, Word, Write(0)),
                    access(memory::ADDRESS_SPACE_SIZE, Word, Fetch),
                ] {
                    assert_eq!(fast.board.access(request), full.board.cpu_access(request));
                }
                assert_eq!(fast.board.chips.dram, full.board.chips.dram);
                assert_eq!(fast.board.chips.vram, full.board.chips.vram);
                assert_eq!(fast.board.bus.abort_bits(), full.board.bus.abort_bits());
                assert_eq!(fast.cycles(), full.cycles());
            }
        }
    }

    /// A guest store replaces an instruction already decoded and prefetched.
    #[test]
    fn overclock_refetches_self_modified_code() {
        for level in [1, 2] {
            let mut m = machine(Profile::Original);
            write_word(&mut m, 0x100, 0xe581_0000); // STR r0,[r1]
            write_word(&mut m, 0x104, 0xe3a0_2001); // MOV r2,#1
            write_word(&mut m, 0x108, 0xeaff_fffd); // B 0x104
            m.cpu.set_register(1, 0x104);
            m.cpu.set_register(15, 0x104);
            m.set_overclock(level);
            m.cpu.fill_pipeline(&mut m.board);
            assert_eq!(m.step_decoded(1), 1); // Warm the old decode.

            m.cpu.set_register(0, 0xe3a0_2002); // MOV r2,#2
            m.cpu.set_register(15, 0x100);
            m.cpu.fill_pipeline(&mut m.board);
            assert_eq!(m.step_decoded(if level == 1 { 4 } else { 2 }), 1);
            assert_eq!(read_word(&mut m, 0x104), 0xe3a0_2002);
            assert_eq!(m.step_decoded(if level == 1 { 3 } else { 1 }), 1);
            assert_eq!(m.cpu.register(2), 1); // The pipeline still holds the old word.
            m.step().unwrap(); // Branch refills from the modified RAM.
            assert_eq!(m.step_decoded(1), 1);
            assert_eq!(m.cpu.register(2), 2);
        }
    }

    /// A branch refill sees code replaced by expansion DMA during a board block.
    #[test]
    fn overclock_refetches_dma_modified_code() {
        for level in [1, 2] {
            let mut m = machine(Profile::Original);
            write_word(&mut m, 0x100, 0xe3a0_2001); // MOV r2,#1
            write_word(&mut m, 0x104, 0xeaff_fffd); // B 0x100
            m.cpu.set_register(15, 0x100);
            m.set_overclock(level);
            m.cpu.fill_pipeline(&mut m.board);
            assert_eq!(m.step_decoded(1), 1);
            assert_eq!(m.cpu.register(2), 1);

            write_word(&mut m, 0x0340_0500, 0);
            m.drive().submit(&[0x10, 0, 0, 0, 0, 0, 0]).unwrap();
            let replacement = encode(0xe3a0_2002, m.cpu.configuration.big_endian);
            m.drive().refill(&replacement).unwrap();
            write_word(&mut m, 0x0340_0540, 3);
            write_word(&mut m, 0x0330_0540, 0x100);
            write_word(&mut m, 0x0330_0544, 4);
            write_word(&mut m, 0x0340_040c, 4);
            write_word(&mut m, 0x0340_0304, 1 << 20);
            write_word(&mut m, 0x0340_0400, 1 << 11);
            m.board.flush_owed();
            assert_eq!(&m.board.chips.dram[0x100..0x104], &replacement);

            m.step().unwrap();
            assert_eq!(m.step_decoded(1), 1);
            assert_eq!(m.cpu.register(2), 2);
        }
    }

    /// An overlay reset changes the code source at a previously decoded address.
    #[test]
    fn overclock_refetches_after_overlay_reset() {
        for level in [1, 2] {
            let mut m = machine(Profile::Original);
            write_word(&mut m, 0, 0xe3a0_2001); // MOV r2,#1 in RAM
            m.load_rom(&encode(0xe3a0_2002, m.cpu.configuration.big_endian))
                .unwrap();
            m.set_overclock(level);
            m.cpu.fill_pipeline(&mut m.board);
            assert_eq!(m.step_decoded(1), 1);
            assert_eq!(m.cpu.register(2), 1);
            m.reset();
            assert_eq!(m.run(1).stopped, None);
            assert_eq!(m.cpu.register(2), 2);
        }
    }

    /// Cached and full execution agree across page waits, transfers, a
    /// conditional self-loop and a board block, in either byte order.
    #[test]
    fn cached_instructions_match_the_full_overclock_interpreter() {
        for level in [1, 2] {
            for big_endian in [false, true] {
                let mut cached = machine(Profile::Original);
                let mut full = machine(Profile::Original);
                for m in [&mut cached, &mut full] {
                    m.cpu.configuration.big_endian = big_endian;
                    for (i, word) in [
                        0xe3a0_0004, // MOV r0,#4
                        0xe3a0_1005, // MOV r1,#5
                        0xe8a3_0003, // STMIA r3!,{r0,r1}
                        0xe914_0060, // LDMDB r4,{r5,r6}
                        0xe5c4_5000, // STRB r5,[r4]
                        0xe5d4_7000, // LDRB r7,[r4]
                        0xe257_7001, // SUBS r7,r7,#1
                        0x1aff_fffd, // BNE back to SUBS
                        0xeaff_fffe, // B .
                    ]
                    .into_iter()
                    .enumerate()
                    {
                        write_word(m, 0xf8 + i as u32 * 4, word);
                    }
                    m.cpu.set_register(3, 0x1fc);
                    m.cpu.set_register(4, 0x204);
                    m.cpu.set_register(15, 0xf8);
                    m.set_overclock(level);
                }
                let actual = cached.run(130);
                let expected = full.run_until(130, |_| false);
                assert_eq!(actual.instructions, expected.instructions);
                assert_eq!(actual.cycles, expected.cycles);
                assert_eq!(actual.stopped, expected.stopped);
                assert_eq!(cached.board.tick_debt, full.board.tick_debt);
                assert_eq!(cached.cpu.cpsr(), full.cpu.cpsr());
                for r in 0..16 {
                    assert_eq!(cached.cpu.register(r), full.cpu.register(r), "r{r}");
                }
                assert_eq!(
                    &cached.board.chips.dram[..0x208],
                    &full.board.chips.dram[..0x208]
                );
                assert_eq!(cached.step(), full.step());
            }
        }
    }

    /// A machine with timers, the picture and a running DSPP and serializer,
    /// for comparing single-stepping with block stepping.
    fn block_fixture() -> Machine {
        let mut m = machine(Profile::Original);
        m.set_timing(Timing {
            timer_period: NonZeroU32::new(7),
            video: None,
        });
        m.enable_picture();
        for (slot, word) in [
            (0u16, 0x9bfeu16),
            (1, 0x808b),
            (2, 0x9bff),
            (3, 0x808c),
            (4, 0x8380),
        ] {
            m.board.chips.dsp.write_code(slot, word);
        }
        m.board.chips.clio.write(0x0340_17fc, 1);
        m.board.chips.clio.write(0x0340_0024, 0xc005_0f0f);
        m
    }

    fn block_state(m: &Machine) -> (u32, u32, u32, u64, u64, usize, u64) {
        (
            m.board.timer_phase,
            m.board.chips.clio.h_count(),
            m.board.chips.clio.v_count(),
            m.completed_frames(),
            m.board.chips.dsp.counters.instructions,
            m.board.audio_out.len(),
            m.cycles(),
        )
    }

    #[test]
    fn block_stepping_matches_single_stepping_over_a_long_span() {
        //! Authority: host scheduling for overclock modes only (CLEAN-ROOM.md
        //! section 6); not the documented machine.
        let mut single = block_fixture();
        let mut blocked = block_fixture();
        blocked.set_overclock(1);
        let total = 2_000_000u32;
        single.board.advance(u64::from(total));
        // Owe the cycles in uneven pieces, as CPU accesses and internal
        // cycles do.
        let mut left = total;
        let mut piece = 1;
        while left != 0 {
            let n = piece.min(left);
            blocked.board.owe_cycles(n);
            left -= n;
            piece = piece % 9 + 1;
        }
        blocked.board.flush_owed();
        assert_eq!(blocked.board.owed, 0);
        assert!(single.board.audio_out.len() > 100);
        assert_eq!(block_state(&single), block_state(&blocked));
        assert_eq!(single.board.chips.stopped, blocked.board.chips.stopped);
    }

    #[test]
    fn the_documented_machine_never_takes_the_block_path() {
        //! Authority: host scheduling for overclock modes only (CLEAN-ROOM.md
        //! section 6); not the documented machine.
        let mut m = machine(Profile::Original);
        m.board.chips.rom_overlay = false;
        let mut read = access(0x104, arm60::Width::Word, arm60::Operation::Read);
        read.cycle = arm60::Cycle::NonSequential;
        for _ in 0..200 {
            m.board.access(read);
            assert_eq!(m.board.owed, 0);
        }
        arm60::Bus::internal(&mut m.board, 0, 20);
        assert_eq!(m.board.owed, 0);
        // At level 1 the same accesses are owed until a quantum or a device.
        m.set_overclock(1);
        m.board.access(read);
        assert_ne!(m.board.owed, 0);
        let cycles = m.cycles();
        m.board.flush_owed();
        assert_eq!(m.board.owed, 0);
        assert_eq!(m.cycles(), cycles);
    }

    #[test]
    fn arm_byte_lanes_abort_and_suppressed_writes_reach_the_bus_correctly() {
        for big_endian in [false, true] {
            let mut m = machine(Profile::Original);
            m.cpu.configuration.big_endian = big_endian;
            m.write(0x100, &[0x12, 0x34, 0x56, 0x78]);
            for (lane, value) in [0x12u32, 0x34, 0x56, 0x78].into_iter().enumerate() {
                let reply = m.board.access(access(
                    0x100 + lane as u32,
                    arm60::Width::Byte,
                    arm60::Operation::Read,
                ));
                assert!(!reply.abort);
                assert_eq!(reply.data, value * 0x0101_0101);
            }
            let mut suppressed = access(0x100, arm60::Width::Word, arm60::Operation::Write(0));
            suppressed.suppress_write = true;
            let before = m.cycles();
            assert!(!m.board.access(suppressed).abort);
            assert_eq!(m.cycles(), before + 1);
            assert_eq!(m.read(0x100, 4), [0x12, 0x34, 0x56, 0x78]);
            assert!(
                m.board
                    .access(access(
                        0x0300_0000,
                        arm60::Width::Word,
                        arm60::Operation::Write(42)
                    ))
                    .abort
            );
            assert_eq!(m.board.bus.abort_bits(), 1 << 1);
            assert!(
                m.board
                    .access(access(0x101, arm60::Width::Word, arm60::Operation::Read))
                    .abort
            );
            assert_eq!(m.board.bus.abort_bits(), (1 << 1) | (1 << 12));
        }
        // Actual CPU load must take the exception, not continue with zero.
        let mut m = machine(Profile::Original);
        write_word(&mut m, 0, 0xe591_0000); // LDR r0,[r1].
        m.cpu.set_register(1, 0x0400_0000);
        assert_eq!(
            m.step().unwrap().exception,
            Some(arm60::Exception::DataAbort)
        );
        assert_eq!(m.cpu.instruction_address(), 0x10);
    }

    #[test]
    fn dsp_reset_writes_select_pulse_duration_and_reload_readback() {
        //! Authority: Opera Hardware Addresses, section 2.4, printed pp.33-34;
        //! WO 94/16383, RAM/IO reset logic, printed pp.19-20.
        let mut m = machine(Profile::Original);
        assert_eq!(read_word(&mut m, 0x0340_3fbc), 0); // Chosen invalid bus value.
        m.board
            .chips
            .dsp
            .write(crate::dsp::offsets::CLOCK_RELOAD, 321);
        write_word(&mut m, 0x0340_17e4, u32::MAX);
        assert!(m.board.chips.stopped.is_none());
        assert_eq!(m.board.chips.dsp.read(0x0ef), 321);
        assert_eq!(read_word(&mut m, 0x0340_3fbc), 321);
        // A second one-tick pulse sees the 565 installed by the first.
        write_word(&mut m, 0x0340_17e4, 0);
        assert_eq!(m.board.chips.dsp.read(0x0ef), 565);
        m.board
            .chips
            .dsp
            .write(crate::dsp::offsets::CLOCK_RELOAD, 777);
        write_word(&mut m, 0x0340_17e8, 0);
        assert!(m.board.chips.stopped.is_none());
        assert_eq!(m.board.chips.dsp.read(0x0ef), 565);
        assert_eq!(read_word(&mut m, 0x0340_3fbc), 0); // Invalidated, not live 565.
        m.board
            .chips
            .dsp
            .write(crate::dsp::offsets::CLOCK_RELOAD, 432);
        assert_eq!(read_word(&mut m, 0x0340_3fbc), 432);
        assert_eq!(m.board.chips.dsp.read(0x0ef), 565); // CPU time is not DSP time.
    }

    #[test]
    fn trace_words_have_one_register_effect_and_dsp_ports_share_state() {
        let mut m = machine(Profile::Original);
        write_word(&mut m, 0x0340_0038, 0x1234_5678);
        let before = m.cycles();
        assert_eq!(read_word(&mut m, 0x0340_003c), 0x1234_5678);
        assert_eq!(m.cycles(), before + 1);
        assert_eq!(
            m.board.chips.clio.random(),
            0x1234_5678u32
                .wrapping_mul(0x0010_0005)
                .wrapping_add(0x1b87_3593)
        );
        write_word(&mut m, 0x0340_17d0, 0xabcd);
        assert_eq!(read_word(&mut m, 0x0340_17d0), 0x0008_abcd);
        m.board
            .chips
            .dsp
            .semaphore_mut()
            .acknowledge(Participant::Dsp);
        assert_eq!(read_word(&mut m, 0x0340_17d0), 0x0009_abcd);
        write_word(&mut m, 0x0340_17d4, 0);
        assert_eq!(read_word(&mut m, 0x0340_17d0), 0x000b_abcd);
        write_word(&mut m, 0x0340_35c0, 0x1234); // EI address 70, FIFO 0.
        assert_eq!(m.board.chips.dsp.read(0xf0), 0x1234);
        write_word(&mut m, 0x0340_30e0, 0x5678_abcd); // Packed EI 70/71.
        assert_eq!(m.board.chips.dsp.read(0xf0), 0xabcd);
        assert_eq!(m.board.chips.dsp.read(0xf1), 0x5678);
    }

    #[test]
    fn dspp_code_ei_eo_windows_follow_cpu_word_order() {
        //! Authority: Opera Hardware Addresses, section 2.4, printed pp.33-34.
        for big_endian in [false, true] {
            let mut m = machine(Profile::Original);
            m.cpu.configuration.big_endian = big_endian;

            // The 16-bit N window writes one physical program word.
            write_word(&mut m, 0x0340_2000, 0x0000); // NOP
            write_word(&mut m, 0x0340_17e4, 0); // Restart at PC 0.
            write_word(&mut m, 0x0340_17fc, 1);
            write_word(&mut m, 0x0340_17fc, 0); // Freeze before CPU reads.
                                                // One CPU cycle is two ticks, and a NOP takes one: two ran.
            assert_eq!(read_word(&mut m, 0x0340_17f4), 2);
            assert_eq!(read_word(&mut m, 0x0340_17f8), 0);

            // The packed N window is in CPU byte order: MOVE 0123h -> EO300.
            let code = if big_endian { 0x9b00_c123 } else { 0xc123_9b00 };
            write_word(&mut m, 0x0340_1800, code);
            write_word(&mut m, 0x0340_17e4, 0);

            write_word(&mut m, 0x0340_3000, 0x1122_3344);
            write_word(&mut m, 0x0340_3400, 0x55aa);
            assert_eq!(m.board.chips.dsp.read(0), 0x55aa);
            assert_eq!(
                m.board.chips.dsp.read(1),
                if big_endian { 0x3344 } else { 0x1122 }
            );

            write_word(&mut m, 0x0340_17fc, 1);
            write_word(&mut m, 0x0340_17fc, 0); // Do not advance while reading windows.
            assert_eq!(read_word(&mut m, 0x0340_17f4), 2);
            assert_eq!(read_word(&mut m, 0x0340_17f8), 0xc123);
            assert_eq!(read_word(&mut m, 0x0340_3c00), 0x0123);
            assert_eq!(
                read_word(&mut m, 0x0340_3800),
                if big_endian { 0x0123_0000 } else { 0x0000_0123 }
            );
        }
    }

    #[test]
    fn fiq_is_sampled_between_instructions_and_unsupported_work_stops() {
        //! Authority: Opera Hardware Specification (1993-08-18), section 3.11 (p.69):
        //! CLIO operational interrupts drive FIQ; IRQ is unconnected in production.
        let mut m = machine(Profile::Original);
        clear_dipir(&mut m);
        write_word(&mut m, 0, 0xe1a0_0000); // MOV r0,r0.
        m.cpu.set_cpsr(m.cpu.cpsr() & !arm60::F).unwrap();
        m.board.chips.clio.write(0x0340_0108, 1);
        m.board.chips.clio.write(0x0340_0200, 0x10);
        m.board.chips.clio.write(0x0340_0048, 1 << 10);
        m.set_timing(Timing {
            timer_period: NonZeroU32::new(1),
            video: None,
        });
        assert_eq!(m.step().unwrap().exception, None);
        assert_eq!(m.step().unwrap().exception, Some(arm60::Exception::Fiq));
        assert_eq!(m.cpu.instruction_address(), 0x1c);

        let mut m = machine(Profile::Original);
        // CPU accesses unwind to a host stop; the trace contract has no
        // Result and fails unsupported accesses instead of comparing zero.
        m.board.access(access(
            0x0320_1000,
            arm60::Width::Word,
            arm60::Operation::Write(0),
        ));
        let reason = Stop::UnsupportedAccess {
            device: memory::Device::Sport,
            offset: 0x1000,
        };
        let before = m.cycles();
        assert_eq!(m.run(100).stopped, Some(reason));
        assert_eq!(m.cycles(), before);
        assert_eq!(m.step(), Err(reason));
        m.reset();
        assert!(m.step().is_ok());
    }

    #[test]
    fn cbr_access_clears_the_named_vram_set_and_does_not_stop() {
        //! Authority: Opera Hardware Specification (1993-08-18), section 3.1.1
        //! (p.32) and section 6.1.2 step 7 (p.113); Opera Hardware Addresses
        //! (1993-10-20), section 2.3 "SVF" (p.21).
        let mut m = machine(Profile::Original);
        // Both sets start latched: the corpus requires the command at VRAM
        // initialisation, so the mode is not something that survives it.
        assert!(m.board.chips.sport.set(0).unwrap().cas_before_ras());
        assert!(m.board.chips.sport.set(1).unwrap().cas_before_ras());

        // A CBR write to set 0 clears set 0 and leaves set 1 alone. The
        // write reaches the window through the bus, so the machine must not
        // stop on it.
        write_word(&mut m, 0x0320_6000, 0);
        assert!(m.board.chips.stopped.is_none());
        assert!(!m.board.chips.sport.set(0).unwrap().cas_before_ras());
        assert!(m.board.chips.sport.set(1).unwrap().cas_before_ras());

        // The other set is reachable and is not a synonym for the first.
        write_word(&mut m, 0x0320_6800, 0);
        assert!(m.board.chips.stopped.is_none());
        assert!(!m.board.chips.sport.set(1).unwrap().cas_before_ras());

        // A read of the same selection performs the reset too: the corpus
        // activates the modes by "performing an access", not by writing.
        m.reset();
        assert!(m.board.chips.sport.set(0).unwrap().cas_before_ras());
        assert_eq!(read_word(&mut m, 0x0320_6000), 0);
        assert!(m.board.chips.stopped.is_none());
        assert!(!m.board.chips.sport.set(0).unwrap().cas_before_ras());

        // Undocumented SVF selections remain refused.
        m.board
            .chips
            .write(memory::Device::Sport, 0x1000, Width::Word, 0);
        assert_eq!(
            m.board.chips.stopped,
            Some(Stop::UnsupportedAccess {
                device: memory::Device::Sport,
                offset: 0x1000,
            })
        );
    }

    #[test]
    fn slowbus_windows_route_eight_bit_stores_and_nvram_retains_on_reset() {
        //! Authority: Opera Hardware Addresses, section 2.2; Technical Guide,
        //! section 3-1-4.
        let mut m = machine(Profile::Original);
        write_word(&mut m, 0x0310_0004, 0xAA34_01FF);
        write_word(&mut m, 0x0314_0010, 0x5578_9A42);
        write_word(&mut m, 0x0318_0020, 0xDEAD_BEEF);
        write_word(&mut m, 0x031C_0008, 0x1234_5678);
        assert_eq!(read_word(&mut m, 0x0310_0004), 0xFF);
        assert_eq!(read_word(&mut m, 0x0314_0010), 0x42);
        assert_eq!(read_word(&mut m, 0x0318_0020), 0xEF);
        assert_eq!(read_word(&mut m, 0x031C_0008), 0x78);

        // NVRAM is battery-backed and survives reset.
        m.reset();
        assert_eq!(read_word(&mut m, 0x0314_0010), 0x42);
        assert_eq!(m.nvram()[4], 0x42);

        // Restoring an exported image into a fresh machine reproduces bus reads.
        let saved = m.nvram().to_vec();
        let mut fresh = machine(Profile::Original);
        assert_eq!(read_word(&mut fresh, 0x0314_0010), 0);
        fresh.restore_nvram(&saved);
        assert_eq!(fresh.nvram(), saved.as_slice());
        assert_eq!(read_word(&mut fresh, 0x0314_0010), 0x42);
    }

    #[test]
    fn sport_transfers_and_flash_writes_modify_vram_pages() {
        //! Authority: Opera Hardware Specification, section 3.1.1; Addresses, section 2.3.
        let mut m = machine(Profile::Original);
        m.cpu.configuration.big_endian = true;
        m.board.chips.big_endian = true;
        // Clear ROM overlay and configure 2M DRAM + 1M VRAM.
        write_word(&mut m, 0x0000_0000, 0);
        write_word(&mut m, 0x0330_0008, 0x29);

        // Write a source word pattern into VRAM page 0 and flash-fill page 1.
        write_word(&mut m, 0x0020_0000, 0x1122_3344);
        write_word(&mut m, 0x0020_0004, 0x5566_7788);
        assert_eq!(read_word(&mut m, 0x0320_0000), 0);
        write_word(&mut m, 0x0320_0004, 0xFFFF_FFFF);
        assert_eq!(read_word(&mut m, 0x0020_0800), 0x1122_3344);
        assert_eq!(read_word(&mut m, 0x0020_0804), 0x5566_7788);

        write_word(&mut m, 0x0320_2000, 0xAABB_CCDD);
        write_word(&mut m, 0x0320_4008, 0x00FF_00FF);
        assert_eq!(read_word(&mut m, 0x0020_1000), 0x00BB_00DD);
    }

    #[test]
    fn audout_enable_alone_does_not_reset_dspp_execution() {
        //! Authority: WO 94/16383, printed pp.19-20 (the cyclic reset occurs
        //! "either in response to the counter 320 underflow output or in
        //! response to an externally supplied AUDWS signal", the selection made
        //! by AUDLOCK at DSPP address 3EBh); Opera Hardware Specification,
        //! section 3.13.1 (p.73: the same selection); Opera Hardware Addresses,
        //! section 2.4, p.22 (the L/R clock edge reset). AUDOUT.ENABLE releases
        //! the output serializer's reset; it does not itself restart the DSPP,
        //! so enabling it must not alter DSPP execution.
        fn pc_trace(audout: bool) -> Vec<u16> {
            let mut m = machine(Profile::Original);
            m.cpu.configuration.big_endian = true;
            m.board.chips.big_endian = true;
            m.load_rom(&encode(0xeaff_fffe, false)).unwrap();
            write_word(&mut m, 0x0000_0000, 0);
            // DSPPGW bit 0 runs the DSPP; AUDOUT bit 31 is ENABLE.
            m.board.chips.clio.write(0x0340_17FC, 1);
            if audout {
                m.board.chips.clio.write(0x0340_0024, 0xc005_0f0f);
            }
            let mut pcs = Vec::new();
            for _ in 0..40 {
                m.run(100);
                pcs.push(m.board.chips.dsp.pc());
            }
            pcs
        }
        assert_eq!(pc_trace(false), pc_trace(true));
    }

    #[test]
    fn road_rash_sport_copy_succeeds_during_vblank_with_slipxen_set() {
        //! Authority: Opera Hardware Specification (1993-08-18), sections 2.4.1 (p.27),
        //! 3.1.1/3.1.1.1 (pp.32-33) and 3.15.5 (p.82); Opera Hardware Addresses
        //! (1993-10-20), sections 2.1 (pp.9-10) and 2.3 (p.21).
        let mut m = machine(Profile::Original);
        m.cpu.configuration.big_endian = true;
        m.board.chips.big_endian = true;
        // Clear ROM overlay and configure 2M DRAM + 1M VRAM, with SLIPXEN
        // (bit 17) and CLUTXEN (bit 13) set as Portfolio OS leaves MCTL during
        // VBLANK while VSCTXEN (bit 14) is 0 and VDL bit 22 is 0.
        write_word(&mut m, 0x0000_0000, 0);
        write_word(&mut m, 0x0330_0008, 0x002b_a029);

        // Source pattern in VRAM page 0 copied via SPORT read + write to page 1.
        write_word(&mut m, 0x0020_0000, 0x1234_5678);
        write_word(&mut m, 0x0020_0800, 0x0400_0400);
        assert_eq!(read_word(&mut m, 0x0320_0000), 0);
        write_word(&mut m, 0x0320_0004, 0xFFFF_FFFF);
        assert_eq!(
            read_word(&mut m, 0x0020_0800),
            0x1234_5678,
            "VBLANK SPORT copy must succeed when VSCTXEN=0 and VDL SlipStream capture=0, even with MCTL.SLIPXEN=1"
        );
        assert_eq!(m.board.chips.madam.words[0x20 / 4] & (1 << 8), 0);

        // When VSCTXEN (bit 14) is set, SPORT must still abort (SPSC = bit 8).
        write_word(&mut m, 0x0330_0008, 0x002b_e029);
        write_word(&mut m, 0x0020_0000, 0xDEAD_BEEF);
        let _ = read_word(&mut m, 0x0320_0000);
        write_word(&mut m, 0x0320_0004, 0xFFFF_FFFF);
        assert_eq!(read_word(&mut m, 0x0020_0800), 0x1234_5678);
        assert_ne!(m.board.chips.madam.words[0x20 / 4] & (1 << 8), 0);

        // When both MCTL.SLIPXEN (bit 17) and VDL bit 22 (H-time SlipStream
        // capture) are set, SPORT must also abort (SPSC = bit 8).
        m.board.chips.madam.words[0x20 / 4] = 0;
        m.board.chips.madam.vdl_slipstream_capture = true;
        write_word(&mut m, 0x0330_0008, 0x002b_a029);
        let _ = read_word(&mut m, 0x0320_0000);
        write_word(&mut m, 0x0320_0004, 0xFFFF_FFFF);
        assert_eq!(read_word(&mut m, 0x0020_0800), 0x1234_5678);
        assert_ne!(m.board.chips.madam.words[0x20 / 4] & (1 << 8), 0);
    }

    #[test]
    fn matrix_mac_swaps_banks_and_returns_signed_dot_products() {
        for profile in [Profile::Original, Profile::Optimised] {
            let mut m = Machine::new(profile, Revision::Red, 0x0102_0000, MemoryMap::default());
            let base = memory::MADAM_ADDR;
            let put = |m: &mut Machine, off, v| write_word(m, base + off, v);
            let get = |m: &mut Machine, off| read_word(m, base + off);
            // Three independent equations, including a half coefficient and a sign.
            for (i, v) in [
                (0x600, 0x8000),
                (0x604, 0x10000),
                (0x618, 0xffff0000),
                (0x620, 0x10000),
                (0x628, 0x20000),
            ] {
                put(&mut m, i, v);
            }
            for (off, value) in [(0x640, 3 << 16), (0x644, 1 << 16), (0x648, 2 << 16)] {
                put(&mut m, off, value);
            }
            put(&mut m, 0x7fc, 2);
            assert_eq!(get(&mut m, 0x7f0) & 16, 16);
            assert_eq!(get(&mut m, 0x7f8) & 0xf3, 0x20);
            put(&mut m, 0x640, 8 << 16);
            put(&mut m, 0x7fc, 2);
            assert_eq!(get(&mut m, 0x660), 0x28000);
            assert_eq!(get(&mut m, 0x664), 0xfffe0000);
            assert_eq!(get(&mut m, 0x668), 7 << 16);
            put(&mut m, 0x7fc, 0);
            assert_eq!(get(&mut m, 0x660), 4 << 16);
            assert_eq!(get(&mut m, 0x668), 8 << 16);
            put(&mut m, 0x7f0, 1 << 6);
            put(&mut m, 0x600, 0x7fff_ffff);
            put(&mut m, 0x7fc, 2);
            assert_ne!(get(&mut m, 0x7f8) & 4, 0);
            put(&mut m, 0x7fc, 0);
            assert_eq!(get(&mut m, 0x660), 0x7fff_ffff);
        }
    }

    #[test]
    fn matrix_mac_with_divide_scales_x_and_y_by_n_over_z() {
        let mut m = Machine::new(
            Profile::Original,
            Revision::Red,
            0x0102_0000,
            MemoryMap::default(),
        );
        let base = memory::MADAM_ADDR;
        let put = |m: &mut Machine, off, v| write_word(m, base + off, v);
        let get = |m: &mut Machine, off| read_word(m, base + off);
        for (off, value) in [
            (0x600, 229 << 16),
            (0x614, 191 << 16),
            (0x628, 1 << 16),
            (0x640, -47i32 as u32),
            (0x644, 285),
            (0x648, 190),
            (0x680, 0x100),
            (0x684, 0),
        ] {
            put(&mut m, off, value);
        }
        put(&mut m, 0x7fc, 3);
        assert_eq!(get(&mut m, 0x7f8) & 0xfc, 0x30);
        put(&mut m, 0x7fc, 0);
        assert_eq!(get(&mut m, 0x660), 0xffffc75a);
        assert_eq!(get(&mut m, 0x664), 0x11e7f);
        assert_eq!(get(&mut m, 0x668), 190);
        assert_eq!(get(&mut m, 0x688), 0x158ed);
        assert_eq!(m.statistics().madam.maths_unimplemented, 0);
        // Commands with no arithmetic are counted, not silently dropped.
        for command in [4, 5, 8, 9, 0xc] {
            put(&mut m, 0x7fc, command);
        }
        assert_eq!(m.statistics().madam.maths_unimplemented, 5);
        // A zero z raises DivZero and leaves the products undivided.
        put(&mut m, 0x648, 0);
        put(&mut m, 0x7fc, 3);
        assert_ne!(get(&mut m, 0x7f8) & 8, 0);
    }

    #[test]
    fn the_clio_noise_register_changes_between_reads() {
        //! Authority: Opera Hardware Addresses p.32 (x'17F0' NOISE, "Read
        //! the noise value").
        let mut m = machine(Profile::Original);
        let address = memory::CLIO_ADDR + clio::offsets::DSPP_NOISE;
        let first = read_word(&mut m, address);
        let second = read_word(&mut m, address);
        assert_ne!(first, second);
        assert_eq!((first | second) >> 16, 0);
    }

    #[test]
    fn four_by_four_mac_uses_the_fourth_row_and_column() {
        //! Authority: Opera Specification §3.16.1 (4 x 4 matrix multiply);
        //! Hardware Addresses pp.18-19 (Green command 1, OUTX..OUTW).
        let mut m = Machine::new(
            Profile::Original,
            Revision::Red,
            0x0102_0000,
            MemoryMap::default(),
        );
        let base = memory::MADAM_ADDR;
        let put = |m: &mut Machine, off, v| write_word(m, base + off, v);
        let get = |m: &mut Machine, off| read_word(m, base + off);
        // Identity with a translation column of (3, -2, 5).
        for (off, value) in [
            (0x600, 1 << 16),
            (0x60c, 3 << 16),
            (0x614, 1 << 16),
            (0x61c, (-2i32 << 16) as u32),
            (0x628, 1 << 16),
            (0x62c, 5 << 16),
            (0x63c, 1 << 16),
            (0x640, 0x0020_0000),
            (0x644, 0x8000),
            (0x648, 0x0014_0000),
            (0x64c, 1 << 16),
        ] {
            put(&mut m, off, value);
        }
        put(&mut m, 0x7fc, 1);
        assert_eq!(get(&mut m, 0x7f8) & 0xf0, 0x10);
        put(&mut m, 0x7fc, 0);
        assert_eq!(get(&mut m, 0x660), 0x0023_0000);
        assert_eq!(get(&mut m, 0x664), 0xfffe_8000);
        assert_eq!(get(&mut m, 0x668), 0x0019_0000);
        assert_eq!(get(&mut m, 0x66c), 1 << 16);
        assert_eq!(m.statistics().madam.maths_unimplemented, 0);
    }

    #[test]
    fn red_madam_uses_opcode_one_for_the_three_component_mac() {
        let mut m = machine(Profile::Original);
        let base = memory::MADAM_ADDR;
        write_word(&mut m, base + 0x600, 0xffff_8000);
        write_word(&mut m, base + 0x640, 0x0001_8000);
        write_word(&mut m, base + 0x7fc, 1);
        // Select the submitted bank directly through the control bit.
        write_word(&mut m, base + 0x7f4, 16);
        assert_eq!(read_word(&mut m, base + 0x660), 0xffff_4000);
        assert_eq!(read_word(&mut m, base + 0x7f8), 0);
    }

    #[test]
    fn madam_ram_sets_route_configured_windows_and_hide_unpopulated_vram1() {
        //! Authority: Opera Hardware Specification, sections 2.3, 2.4, 6.1.2;
        //! Opera Hardware Addresses, section 2.1.
        let mut m = machine(Profile::Original);
        m.cpu.configuration.big_endian = true;
        m.board.chips.big_endian = true;
        // Clear ROM overlay.
        write_word(&mut m, 0x0000_0000, 0xCAFE_BABE);

        // Configure 2 MiB DRAM + 2 MiB VRAM (MCTL=0x2a) on a 1 MiB VRAM board:
        // DRAM lives at 0x0000_0000..0x0020_0000, VRAM0 at 0x0020_0000..0x0030_0000,
        // and unpopulated VRAM1 at 0x0030_0000..0x0040_0000 reads 0 / ignores writes.
        write_word(&mut m, 0x0330_0008, 0x2a);
        write_word(&mut m, 0x0020_0000, 0x1234_5678);
        write_word(&mut m, 0x0030_0000, 0xDEAD_BEEF);
        assert_eq!(read_word(&mut m, 0x0020_0000), 0x1234_5678);
        assert_eq!(read_word(&mut m, 0x0030_0000), 0);

        // Configure 2 MiB DRAM + 1 MiB VRAM (MCTL=0x29): contiguous VRAM0 follows
        // at 0x0020_0000 and addresses >= 0x0030_0000 sit outside configured RAM.
        write_word(&mut m, 0x0330_0008, 0x29);
        assert_eq!(read_word(&mut m, 0x0020_0000), 0x1234_5678);
        assert_eq!(read_word(&mut m, 0x0030_0000), 0);
    }

    #[test]
    fn madam_fence_fifo_and_oma_stack_route_through_bus_and_survive_reset() {
        //! Authority: Opera Hardware Addresses (1993-10-20), section 2.1, pp. 14–15, 17;
        //! Opera Hardware Specification (1993-08-18), sections 2.4.3 (p. 27), 3.18.1–3.18.2 (pp. 93–95).
        let mut m = machine(Profile::Original);

        // Write FENCE0..=FENCE3 at 0x0330_0218, 0x0330_021C, 0x0330_0238, 0x0330_023C.
        write_word(&mut m, 0x0330_0218, 0x1234_5678);
        write_word(&mut m, 0x0330_021c, 0x9abc_def0);
        write_word(&mut m, 0x0330_0238, 0x1357_2468);
        write_word(&mut m, 0x0330_023c, 0xfdb9_7531);
        write_word(&mut m, 0x0330_0240, 0xffff_ffff); // X write slot accepted as no-op.
        assert_eq!(read_word(&mut m, 0x0330_0230), 0x1234);
        assert_eq!(read_word(&mut m, 0x0330_0234), 0x5678);
        assert_eq!(read_word(&mut m, 0x0330_0238), 0x9abc);
        assert_eq!(read_word(&mut m, 0x0330_023c), 0xdef0);
        assert_eq!(read_word(&mut m, 0x0330_0270), 0x1357);
        assert_eq!(read_word(&mut m, 0x0330_0274), 0x2468);
        assert_eq!(read_word(&mut m, 0x0330_0278), 0xfdb9);
        assert_eq!(read_word(&mut m, 0x0330_027c), 0x7531);
        assert_eq!(
            m.board.chips.madam.fence_fifo.fence_words(),
            [0x1234_5678, 0x9abc_def0, 0x1357_2468, 0xfdb9_7531]
        );

        // Standard OMA stack (0x0400..=0x056C): 22 bits on bus bits 23:2, and writing
        // CurrentAddress (xx=0) or RemainingLength (xx=1) clears NextAddress / NextLength (+8).
        write_word(&mut m, 0x0330_0408, 0xff12_3457); // RAMtoDSPP0 NextAddress
        write_word(&mut m, 0x0330_040c, 0xff00_0103); // RAMtoDSPP0 NextLength
        assert_eq!(read_word(&mut m, 0x0330_0408), 0x0012_3454);
        assert_eq!(read_word(&mut m, 0x0330_040c), 0x0000_0100);
        write_word(&mut m, 0x0330_0400, 0xff20_0003); // CurrentAddress -> clears NextAddress
        assert_eq!(read_word(&mut m, 0x0330_0400), 0x0020_0000);
        assert_eq!(read_word(&mut m, 0x0330_0408), 0);
        assert_eq!(read_word(&mut m, 0x0330_040c), 0x0000_0100);
        write_word(&mut m, 0x0330_0404, 0xff00_0043); // RemainingLength -> clears NextLength
        assert_eq!(read_word(&mut m, 0x0330_0404), 0x0000_0040);
        assert_eq!(read_word(&mut m, 0x0330_040c), 0);

        // Last standard channel EXTERNALtoRAM (0x0560..=0x056C) also auto-clears Next*.
        write_word(&mut m, 0x0330_0568, 0x0034_5678);
        write_word(&mut m, 0x0330_056c, 0x0000_0088);
        write_word(&mut m, 0x0330_0560, 0x0010_0000);
        assert_eq!(read_word(&mut m, 0x0330_0568), 0);
        assert_eq!(read_word(&mut m, 0x0330_056c), 0x0000_0088);
        write_word(&mut m, 0x0330_0564, 0x0000_0044);
        assert_eq!(read_word(&mut m, 0x0330_056c), 0);

        // Non-standard OMA stack channels (0x05C0..=0x05FC: Command Grabber, Frame Grabber,
        // UNUSED, UNASSIGNED) mask to bits 23:2 and do NOT clear NextAddress / NextLength.
        for base in [0x05c0, 0x05d0, 0x05e0, 0x05f0] {
            write_word(&mut m, 0x0330_0000 + base + 8, 0xffaa_bbb3);
            write_word(&mut m, 0x0330_0000 + base + 12, 0xff00_1237);
            write_word(&mut m, 0x0330_0000 + base, 0xff11_2223);
            write_word(&mut m, 0x0330_0000 + base + 4, 0xff00_0457);
            assert_eq!(read_word(&mut m, 0x0330_0000 + base), 0x0011_2220);
            assert_eq!(read_word(&mut m, 0x0330_0000 + base + 4), 0x0000_0454);
            assert_eq!(read_word(&mut m, 0x0330_0000 + base + 8), 0x00aa_bbb0);
            assert_eq!(read_word(&mut m, 0x0330_0000 + base + 12), 0x0000_1234);
        }

        // Fence FIFO survives real reset ((R)-> no change).
        m.reset();
        assert_eq!(read_word(&mut m, 0x0330_0230), 0x1234);
        assert_eq!(read_word(&mut m, 0x0330_0234), 0x5678);
        assert_eq!(read_word(&mut m, 0x0330_0278), 0xfdb9);
        assert_eq!(read_word(&mut m, 0x0330_027c), 0x7531);
    }

    #[test]
    fn audio_dma_ram_to_dspp_feeds_the_input_fifo_channel() {
        // §3.13.4 / §3.18.1: eight samples, three-word bursts. Byte order
        // changes halfword decoding, never sample order or channel routing.
        for big_endian in [false, true] {
            let mut m = machine(Profile::Original);
            write_word(&mut m, 0x0330_0008, 0x29);
            m.board.chips.big_endian = big_endian;
            let samples: Vec<u16> = (0..12).map(|n| 0x1200 + n).collect();
            for (index, sample) in samples.iter().enumerate() {
                let raw = if big_endian {
                    sample.to_be_bytes()
                } else {
                    sample.to_le_bytes()
                };
                m.board.chips.dram[0x100 + index * 2..0x102 + index * 2].copy_from_slice(&raw);
            }
            m.board.chips.madam.write(0x400, 0x100);
            m.board.chips.madam.write(0x404, 20); // six words, count minus one.
            m.board.chips.clio.write(0x0340_0304, 1);
            m.board.clio_dma_gap = 0; // Fourteen ticks on.
            m.board.service_audio_dma();
            assert_eq!(m.board.chips.dsp.fifo_status(0), 6);
            assert_eq!(m.board.chips.madam.oma_stack[0], 0x10c);
            m.board.clio_dma_gap = 0; // Fourteen ticks on.
            m.board.service_audio_dma(); // Backpressure: no unread samples replaced.
            assert_eq!(m.board.chips.madam.oma_stack[0], 0x10c);
            assert_eq!(m.board.chips.dsp.read(0xf0), 0);
            for sample in &samples[..3] {
                assert_eq!(m.board.chips.dsp.read(0xf0), *sample);
            }
            m.board.clio_dma_gap = 0; // Fourteen ticks on.
            m.board.service_audio_dma();
            assert_eq!(m.board.chips.dsp.fifo_status(0), 8 | 0x20);
            for sample in &samples[3..] {
                assert_eq!(m.board.chips.dsp.read(0x70), *sample);
                assert_eq!(m.board.chips.dsp.read(0xf0), *sample);
            }
            assert_eq!(m.board.chips.dsp.read(0xf0), samples[11]);
            assert_eq!(m.board.chips.dsp.fifo_status(0), 0x30);
            assert_eq!(m.board.chips.madam.oma_stack[1], 0x00ff_fffc);
        }
    }

    #[test]
    fn audio_dma_final_word_interrupt_waits_for_fifo_empty_unless_mode_is_set() {
        // Hardware Addresses pp.24–25; Hardware Specification pp.94–96.
        for immediate in [false, true] {
            let mut m = machine(Profile::Original);
            write_word(&mut m, 0x0330_0008, 0x29);
            m.board.chips.big_endian = true;
            m.board.chips.dram[0x100..0x104].copy_from_slice(&[0x12, 0x34, 0x56, 0x78]);
            m.board.chips.madam.write(0x400, 0x100);
            m.board.chips.madam.write(0x404, 0); // Zero still transfers one word.
            if immediate {
                m.board.chips.clio.write(0x0340_0050, 1 << 16);
            }
            m.board.chips.clio.write(0x0340_0304, 1);
            m.board.clio_dma_gap = 0; // Fourteen ticks on.
            m.board.service_audio_dma();
            assert_eq!(m.board.chips.dsp.fifo_status(0), 0x22);
            assert_eq!(
                m.board.chips.clio.read(0x0340_0040) & (1 << 16) != 0,
                immediate
            );
            assert_eq!(m.board.chips.dsp.read(0xf0), 0);
            m.board.clio_dma_gap = 0; // Fourteen ticks on.
            m.board.service_audio_dma();
            assert_eq!(
                m.board.chips.clio.read(0x0340_0040) & (1 << 16) != 0,
                immediate
            );
            assert_eq!(m.board.chips.dsp.read(0xf0), 0x1234);
            m.board.clio_dma_gap = 0; // Fourteen ticks on.
            m.board.service_audio_dma();
            assert_ne!(m.board.chips.clio.read(0x0340_0040) & (1 << 16), 0);
            assert_eq!(m.board.chips.dsp.peek(0x70), 0x5678);
            assert_eq!(m.board.chips.madam.oma_stack[0], 0x104);
        }
    }

    #[test]
    fn audio_dma_loops_by_next_address_and_keeps_next_registers() {
        let mut m = machine(Profile::Original);
        write_word(&mut m, 0x0330_0008, 0x29);
        m.board.chips.madam.write(0x400, 0x100);
        m.board.chips.madam.write(0x404, 0);
        m.board.chips.madam.write(0x408, 0x200);
        m.board.chips.madam.write(0x40c, 0); // A one-word next parcel is valid.
        m.board.chips.clio.write(0x0340_0304, 1);
        m.board.clio_dma_gap = 0; // Fourteen ticks on.
        m.board.service_audio_dma();
        assert_eq!(&m.board.chips.madam.oma_stack[..4], &[0x200, 0, 0x200, 0]);
        assert_eq!(m.board.chips.dsp.fifo_status(0), 2);
        m.board.clio_dma_gap = 0; // Fourteen ticks on.
        m.board.service_audio_dma();
        assert_eq!(&m.board.chips.madam.oma_stack[..4], &[0x200, 0, 0x200, 0]);
        assert_eq!(m.board.chips.dsp.fifo_status(0), 4);
    }

    #[test]
    fn clio_dma_bursts_are_fourteen_ticks_apart_and_take_the_bus() {
        //! Authority: Opera Hardware Specification, section 3.18 p.92 (14
        //! tick delay between bursts; 12 bytes every 9 ticks RAM to CLIO)
        //! and section 3.21 p.103.
        let mut m = machine(Profile::Original);
        write_word(&mut m, 0x0330_0008, 0x29);
        m.board.chips.madam.write(0x400, 0x100);
        m.board.chips.madam.write(0x404, 44); // Twelve words.
        m.board.chips.clio.write(0x0340_0304, 1);
        m.board.chips.madam.bus_hold_x9 = 0;
        m.board.service_audio_dma();
        // Three words: a non-sequential read and two sequential, 9 ticks.
        assert_eq!(m.board.chips.madam.oma_stack[0], 0x10c);
        assert_eq!(m.board.chips.madam.bus_hold_x9, 9 * 9);
        // Drain the FIFO so the channel requests again at once.
        for _ in 0..6 {
            m.board.chips.dsp.read(0xf0);
        }
        // No burst in the next seven board cycles, fourteen ticks.
        for _ in 0..7 {
            m.board.service_audio_dma();
            assert_eq!(m.board.chips.madam.oma_stack[0], 0x10c);
        }
        m.board.service_audio_dma();
        assert_eq!(m.board.chips.madam.oma_stack[0], 0x118);
        assert_eq!(m.board.chips.madam.bus_hold_x9, 18 * 9);
    }

    #[test]
    fn audio_dma_dspp_to_ram_drains_the_eo_output_word() {
        // Patent pp.16–17,22: output channel 0 is 3F0h, not Quick-Out 300h.
        for big_endian in [false, true] {
            let mut m = machine(Profile::Original);
            write_word(&mut m, 0x0330_0008, 0x29);
            m.board.chips.big_endian = big_endian;
            m.board.chips.madam.write(0x500, 0x100);
            m.board.chips.madam.write(0x504, 0); // One word, even at zero.
            m.board.chips.clio.write(0x0340_0304, 1 << 16);
            m.board.chips.dsp.write(0x300, 0xdead);
            m.board.chips.dsp.write(0x301, 0xbeef);
            m.board.clio_dma_gap = 0; // Fourteen ticks on.
            m.board.service_audio_dma();
            assert_eq!(&m.board.chips.dram[0x100..0x104], &[0; 4]);
            // Exercise the executed MOVE path as well as direct writes.
            m.board.chips.dsp.write_code(0, 0x9bf0);
            m.board.chips.dsp.write_code(1, 0xc123);
            m.board.chips.dsp.write_code(2, 0x9bf0);
            m.board.chips.dsp.write_code(3, 0xc456);
            m.board.chips.dsp.step().unwrap();
            m.board.chips.dsp.step().unwrap();
            m.board.clio_dma_gap = 0; // Fourteen ticks on.
            m.board.service_audio_dma(); // Below normal burst threshold.
            assert_eq!(&m.board.chips.dram[0x100..0x104], &[0; 4]);
            m.board.chips.dsp.write(0x3fd, 1); // Flush the short tail.
            assert_eq!(m.board.chips.dsp.read(0xe0), 0x22);
            m.board.clio_dma_gap = 0; // Fourteen ticks on.
            m.board.service_audio_dma();
            let expected = if big_endian {
                [0x01, 0x23, 0x04, 0x56]
            } else {
                [0x23, 0x01, 0x56, 0x04]
            };
            assert_eq!(&m.board.chips.dram[0x100..0x104], &expected);
            assert_eq!(m.board.chips.madam.oma_stack[64], 0x104);
            assert_eq!(m.board.chips.madam.oma_stack[65], 0x00ff_fffc);
            assert_ne!(m.board.chips.clio.read(0x0340_0040) & (1 << 12), 0);
        }
    }

    #[test]
    fn fifo_init_discards_selected_data_and_disables_selected_dma() {
        let mut m = machine(Profile::Original);
        m.board.chips.dsp.push_dma_word(0, 0x1111);
        m.board.chips.dsp.read(0xf0); // Leave 1111h in the held slot.
        m.board.chips.dsp.push_dma_word(0, 0x4444);
        m.board.chips.dsp.push_dma_word(1, 0x2222);
        m.board.chips.dsp.write(0x3f0, 0x3333);
        m.board
            .chips
            .clio
            .write(0x0340_0304, 3 | (1 << 16) | (1 << 20));
        m.board.chips.write(
            memory::Device::Clio,
            0x300,
            Width::Word,
            1 | (1 << 16) | (1 << 20),
        );
        assert_eq!(m.board.chips.clio.dma_request_enable(), 2 | (1 << 20));
        assert_eq!(m.board.chips.dsp.fifo_status(0), 0);
        assert_eq!(m.board.chips.dsp.fifo_status(16), 0);
        assert_eq!(m.board.chips.dsp.peek(0x70), 0);
        assert_eq!(m.board.chips.dsp.read(0xf1), 0);
        assert_eq!(m.board.chips.dsp.peek(0x71), 0x2222);
        assert_eq!(
            m.board.chips.read(memory::Device::Clio, 0x384, Width::Word),
            0
        );
    }

    #[test]
    fn noncyclic_dsp_reset_clears_run_and_audlock_but_dac_keeps_clocking() {
        let mut m = machine(Profile::Original);
        m.board
            .chips
            .dsp
            .write(crate::dsp::offsets::AUDLOCK, 0x8000);
        m.board
            .chips
            .dsp
            .write(crate::dsp::offsets::CLOCK_RELOAD, 321);
        m.board.chips.clio.write(0x0340_17fc, 1);
        m.board.chips.clio.write(0x0340_0024, 0xc005_0f0f);
        m.board
            .chips
            .write(memory::Device::Clio, 0x17e4, Width::Word, 0);
        assert_eq!(m.board.chips.clio.dspp_gw() & 1, 0);
        assert!(!m.board.chips.dsp.audlock());
        assert_eq!(m.board.chips.dsp.read(0xef), 321);
        let before = m.board.chips.dsp.counters.instructions;
        m.board.advance(568);
        assert_eq!(m.board.chips.dsp.counters.instructions, before);
        assert_eq!(m.board.audio_out.len(), 2);
        m.board.chips.clio.write(0x0340_17fc, 1);
        m.board.advance(1);
        assert!(m.board.chips.dsp.counters.instructions > before);
    }

    #[test]
    fn dspp_interrupt_delivers_the_programs_word_through_both_cpu_windows() {
        // WO 94/16383 p.16; Hardware Addresses pp.24–25,33–34.
        let mut m = machine(Profile::Original);
        m.board.chips.dsp.write_code(0, 0x9bee); // MOVE immediate -> 3EEh.
        m.board.chips.dsp.write_code(1, 0xc123);
        m.board.chips.dsp.write_code(2, 0x8380); // SLEEP.
        m.board.chips.clio.write(0x0340_17fc, 1);
        m.board.service_dspp();
        assert_ne!(m.board.chips.clio.interrupt_pending(0) & (1 << 11), 0);
        assert_eq!(read_word(&mut m, 0x0340_3fb8), 0x123);
        // Default fixture is little-endian: interrupt occupies the low half.
        assert_eq!(read_word(&mut m, 0x0340_39dc) & 0xffff, 0x123);
        m.board.chips.clio.write(0x0340_0044, 1 << 11);
        m.board
            .chips
            .dsp
            .write(crate::dsp::offsets::CLOCK_RELOAD, 0);
        m.board.advance(125_000);
        assert_eq!(m.board.chips.clio.interrupt_pending(0) & (1 << 11), 0);
        assert_eq!(read_word(&mut m, 0x0340_3fb8), 0x123);

        // Arithmetic write-back must assert the same interrupt, including zero.
        m.board.chips.dsp.reset_execution();
        m.board.chips.dsp.write_code(0, 0x4400); // ALU1 plus explicit write address.
        m.board.chips.dsp.write_code(1, 0xc000);
        m.board.chips.dsp.write_code(2, 0x83ee);
        m.board.service_dspp();
        assert_ne!(m.board.chips.clio.interrupt_pending(0) & (1 << 11), 0);
        assert_eq!(read_word(&mut m, 0x0340_3fb8), 0);
    }

    #[test]
    fn invalid_scanout_inputs_do_not_replace_the_previous_mapping() {
        let mut m = machine(Profile::Original);
        attach_frame(&mut m, 0x100, 1);
        for addresses in [
            vec![0x100; 319],
            vec![0x0340_0030; 320],
            vec![0x002f_ffff; 320],
        ] {
            let frame =
                Framebuffer::new(DisplayControl::BlueMsysbits(0), 1, PixelFormat::Rgb555, 0)
                    .unwrap();
            assert!(m
                .attach_scanout(frame, addresses, NonZeroU32::new(1).unwrap())
                .is_err());
            assert_eq!(m.scanout().unwrap().addresses, vec![0x100; 320]);
        }
        assert!(m.load_rom(&vec![0; memory::ROM_SIZE as usize + 1]).is_err());
    }

    #[test]
    #[should_panic(expected = "unsupported trace read")]
    fn unsupported_trace_reads_cannot_validate_placeholder_zero() {
        let mut m = machine(Profile::Original);
        let _ = m.read(0x0320_1000, 4);
    }

    #[test]
    fn statistics_reads_never_change_machine_output() {
        //! Counters are host instrumentation: write-only inside the machine.
        //! The same workload with `statistics()` read after every quantum and
        //! with it never read must produce identical cycles, instructions,
        //! program counter, frames, stop state and counter values.
        fn workload(
            observing: bool,
        ) -> (
            u64,
            u64,
            u32,
            u64,
            Option<Stop>,
            crate::counters::Statistics,
        ) {
            let mut m = machine(Profile::Original);
            // ROM: B . — an unbounded CPU loop, so timers, the DSPP clock,
            // audio DMA and video all advance underneath it.
            m.load_rom(&encode(0xeaff_fffe, false)).unwrap();
            m.set_timing(Timing {
                timer_period: NonZeroU32::new(3),
                video: Some(VideoTiming {
                    period: NonZeroU32::new(5).unwrap(),
                    counts_per_line: 8,
                    lines_per_field: 4,
                }),
            });
            // Enable timer 0 in decrement-reload mode so CLIO timer pulses
            // and their interrupts fire during the run.
            write_word(&mut m, 0x0340_0108, 0x0000_0004);
            write_word(&mut m, 0x0340_010c, 0x0000_0004);
            m.board.chips.clio.write(0x0340_0200, 0x0000_0030);
            for _ in 0..200 {
                m.run(1000);
                if observing {
                    let _ = m.statistics();
                }
            }
            (
                m.cycles(),
                m.statistics().cpu.instructions,
                m.cpu.register(15),
                m.completed_frames(),
                m.stopped(),
                m.statistics(),
            )
        }
        let observed = workload(true);
        let silent = workload(false);
        assert_eq!(observed, silent);
        // The workload must actually exercise the counters, or the equality
        // above proves nothing.
        let statistics = observed.5;
        assert!(statistics.cpu.instructions > 0);
        assert!(statistics.clio.timer_ticks > 0);
        assert!(statistics.clio.interrupts_raised > 0);
    }

    #[test]
    fn drain_audio_latches_stereo_samples_when_audout_is_enabled() {
        //! Authority: WO 94/16383, p.17 (3FEh-3FFh Audio Left/Right);
        //! Opera Hardware Addresses, section 2.4, p.22 (AUDOUT).
        let mut m = machine(Profile::Original);
        m.load_rom(&encode(0xeaff_fffe, false)).unwrap();
        // Write signed left (+16384 = +0.5) and right (-16384 = -0.5) into EO 0x3FE/0x3FF.
        m.board
            .chips
            .dsp
            .write(crate::dsp::offsets::AUDIO_LEFT, 0x4000);
        m.board
            .chips
            .dsp
            .write(crate::dsp::offsets::AUDIO_RIGHT, 0xC000);
        // Enable DSPP execution (DSPP_GW bit 0 = 1) with AUDOUT disabled first.
        m.board.chips.clio.write(0x0340_17FC, 1);
        m.run(600);
        let mut samples = Vec::new();
        m.drain_audio(&mut samples);
        assert!(
            samples.is_empty(),
            "AUDOUT disabled must not emit audio samples"
        );

        // Enable AUDOUT (bit 31 = ENABLE) and advance past at least one FZ-1 stereo word boundary.
        m.board.chips.clio.write(0x0340_0024, 0xc005_0f0f);
        m.run(600);
        m.drain_audio(&mut samples);
        assert!(
            !samples.is_empty(),
            "AUDOUT enabled must latch stereo samples at each sample boundary"
        );
        for [left, right] in &samples {
            assert!((*left - 0.5).abs() < 1e-6, "left sample was {left}");
            assert!((*right - -0.5).abs() < 1e-6, "right sample was {right}");
        }
        // Subsequent drain without stepping must be empty.
        let mut again = Vec::new();
        m.drain_audio(&mut again);
        assert!(again.is_empty());
    }
}
