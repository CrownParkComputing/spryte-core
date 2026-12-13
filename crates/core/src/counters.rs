// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0

//! Host instrumentation counters, never emulated behaviour.
//!
//! Every counter here is a plain saturating-free `u64` incremented on the
//! event it names. Nothing in the machine reads them: they cannot change
//! emulated behaviour or timing, only observe it. Increments are a few
//! integer adds per event; reads happen once per host repaint.

/// ARM60 CPU execution.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cpu {
    /// Whole instructions executed by `Machine::step`.
    pub instructions: u64,
}

/// MADAM cel engine activity.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Madam {
    /// Cels whose CCB was fetched and processed (skipped cels included).
    pub cels: u64,
    /// Rasterised pixel requests passed to the paint path.
    pub pixels: u64,
    /// Cel refusals, one count per reason.
    pub refusals: Refusals,
    /// Writes to the cel engine's command registers (0x100-0x10C): how
    /// often the title asked the engine to do something at all.
    pub commands: u64,
    /// Those commands the engine declined to act on, so "never asked" and
    /// "asked and did nothing" can be told apart.
    pub commands_idle: u64,
    /// Maths engine start commands the core has no arithmetic for: a title
    /// that counts here is getting no answer from documented hardware.
    pub maths_unimplemented: u64,
}

/// Why the cel engine refused work. The first five mirror
/// `madam::raster::Error`; `PAIRED`-specific and host-side refusals land in
/// the remaining buckets.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Refusals {
    pub missing_registers: u64,
    pub invalid_height: u64,
    pub arithmetic_overflow: u64,
    pub parallel_engines: u64,
    pub munkee_only: u64,
    pub missing_cel: u64,
    pub cel_limit: u64,
    /// Any other cel-pipeline refusal (preamble, source fetch, budgets).
    pub other: u64,
}

impl Refusals {
    pub fn total(&self) -> u64 {
        self.missing_registers
            + self.invalid_height
            + self.arithmetic_overflow
            + self.parallel_engines
            + self.munkee_only
            + self.missing_cel
            + self.cel_limit
            + self.other
    }
}

/// CLIO system-controller activity.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Clio {
    /// Timer pulses delivered to the sixteen timer counters.
    pub timer_ticks: u64,
    /// Interrupt bits raised towards the ARM60.
    pub interrupts_raised: u64,
    /// Interrupt bits cleared through the clear registers.
    pub interrupts_cleared: u64,
}

/// CLIO expansion-bus activity.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Xbus {
    /// Byte transactions across the expansion bus.
    pub transactions: u64,
    /// Transactions that reached no responder: an absent device, or a cycle
    /// DIPIR refused. A title that stalls on the bus shows it here.
    pub denied: u64,
    /// Device-selection writes, which bracket an enumeration sweep.
    pub selections: u64,
    /// Writes to the expansion poll register, and every bit any of them
    /// ever set. The endpoint's per-FIFO interrupt enables live in D0-D2,
    /// so this says whether a title ever arms EXINT at all.
    pub poll_writes: u64,
    pub poll_bits_seen: u32,
}

/// Bus aborts, counted by the bit each sets in MADAM's `AbortBits`.
/// A title whose writes are being refused leaves its picture unwritten,
/// so a rendering fault with no cels behind it is read from here too.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Aborts {
    pub rom_write: u64,
    pub cliot: u64,
    pub user_access: u64,
    pub out_of_range: u64,
    pub byte_write: u64,
    pub bad_decode: u64,
    pub byte_address: u64,
}

impl Aborts {
    pub fn total(&self) -> u64 {
        self.rom_write
            + self.cliot
            + self.user_access
            + self.out_of_range
            + self.byte_write
            + self.bad_decode
            + self.byte_address
    }
}

/// SPORT, the VRAM page engine. A title that blits its picture rather
/// than drawing it with cels does its work here, so a picture fault with
/// no cels behind it is read from these counts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sport {
    /// Page transfers (a VRAM page read into, or written from, the SPORT).
    pub transfers: u64,
    /// Colour-register loads.
    pub colour_loads: u64,
    /// Flash writes (a page filled from the colour register).
    pub flash_writes: u64,
    /// CBR cycles (the row address strobe that latches a page).
    pub cbr: u64,
    /// Accesses refused because the shutdown rule was not satisfied.
    pub refused: u64,
}

/// DSPP execution.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Dsp {
    /// DSPP instructions executed (asleep ticks are not counted).
    pub instructions: u64,
    /// Words delivered into the DSPP's input FIFOs by RAM->DSPP DMA. A
    /// mixer with no input words can only produce silence, so this
    /// separates "the DSP never ran" from "the DSP was starved".
    pub dma_words_in: u64,
    /// Writes the running program made to the audio output latches
    /// (EO 0x3FE/0x3FF). Zero means the program never reached its output.
    pub audio_writes: u64,
    /// Input-FIFO words the running program consumed. A mixer that never
    /// reads its channels cannot produce anything but silence.
    pub channel_reads: u64,
    /// Those reads that returned a non-zero word.
    pub channel_reads_nonzero: u64,
    /// Those writes that carried a non-zero sample. All-zero writes mean
    /// the mixer reached its output with silence to say, which is a
    /// different fault from a latch cleared before the host reads it.
    pub audio_writes_nonzero: u64,
}

/// Host-medium drive reads. The drive model itself is command-level; these
/// count the host-medium refills that stream bytes into its FIFO.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Drive {
    /// Completed medium refills; each begins with a fresh seek.
    pub reads: u64,
    /// Bytes streamed from the medium.
    pub bytes: u64,
    /// Refills refused or failed (I/O error, invalid state, bad range).
    pub errors: u64,
    /// Commands the endpoint refused because the previous command's reply
    /// was still in its FIFOs. A refusal is held: until the host clears it
    /// the drive accepts no further command byte at all.
    pub refused_commands: u64,
}

/// Whole-machine aggregate, copied out once per host repaint.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Statistics {
    pub cpu: Cpu,
    pub aborts: Aborts,
    pub sport: Sport,
    pub madam: Madam,
    pub clio: Clio,
    pub xbus: Xbus,
    pub dsp: Dsp,
    pub drive: Drive,
    /// Machine cycles elapsed (the board's own clock count).
    pub cycles: u64,
    /// Complete RGB frames acquired by the picture path.
    pub frames: u64,
}

impl Statistics {
    /// Counters as deltas from an earlier snapshot; field-wise saturating
    /// subtraction so a reset baseline never underflows.
    pub fn since(&self, baseline: &Statistics) -> Statistics {
        fn sub(a: u64, b: u64) -> u64 {
            a.saturating_sub(b)
        }
        Statistics {
            aborts: Aborts {
                rom_write: sub(self.aborts.rom_write, baseline.aborts.rom_write),
                cliot: sub(self.aborts.cliot, baseline.aborts.cliot),
                user_access: sub(self.aborts.user_access, baseline.aborts.user_access),
                out_of_range: sub(self.aborts.out_of_range, baseline.aborts.out_of_range),
                byte_write: sub(self.aborts.byte_write, baseline.aborts.byte_write),
                bad_decode: sub(self.aborts.bad_decode, baseline.aborts.bad_decode),
                byte_address: sub(self.aborts.byte_address, baseline.aborts.byte_address),
            },
            sport: Sport {
                transfers: sub(self.sport.transfers, baseline.sport.transfers),
                colour_loads: sub(self.sport.colour_loads, baseline.sport.colour_loads),
                flash_writes: sub(self.sport.flash_writes, baseline.sport.flash_writes),
                cbr: sub(self.sport.cbr, baseline.sport.cbr),
                refused: sub(self.sport.refused, baseline.sport.refused),
            },
            cpu: Cpu {
                instructions: sub(self.cpu.instructions, baseline.cpu.instructions),
            },
            madam: Madam {
                cels: sub(self.madam.cels, baseline.madam.cels),
                pixels: sub(self.madam.pixels, baseline.madam.pixels),
                commands: sub(self.madam.commands, baseline.madam.commands),
                commands_idle: sub(self.madam.commands_idle, baseline.madam.commands_idle),
                maths_unimplemented: sub(
                    self.madam.maths_unimplemented,
                    baseline.madam.maths_unimplemented,
                ),
                refusals: Refusals {
                    missing_registers: sub(
                        self.madam.refusals.missing_registers,
                        baseline.madam.refusals.missing_registers,
                    ),
                    invalid_height: sub(
                        self.madam.refusals.invalid_height,
                        baseline.madam.refusals.invalid_height,
                    ),
                    arithmetic_overflow: sub(
                        self.madam.refusals.arithmetic_overflow,
                        baseline.madam.refusals.arithmetic_overflow,
                    ),
                    parallel_engines: sub(
                        self.madam.refusals.parallel_engines,
                        baseline.madam.refusals.parallel_engines,
                    ),
                    munkee_only: sub(
                        self.madam.refusals.munkee_only,
                        baseline.madam.refusals.munkee_only,
                    ),
                    missing_cel: sub(
                        self.madam.refusals.missing_cel,
                        baseline.madam.refusals.missing_cel,
                    ),
                    cel_limit: sub(
                        self.madam.refusals.cel_limit,
                        baseline.madam.refusals.cel_limit,
                    ),
                    other: sub(self.madam.refusals.other, baseline.madam.refusals.other),
                },
            },
            clio: Clio {
                timer_ticks: sub(self.clio.timer_ticks, baseline.clio.timer_ticks),
                interrupts_raised: sub(
                    self.clio.interrupts_raised,
                    baseline.clio.interrupts_raised,
                ),
                interrupts_cleared: sub(
                    self.clio.interrupts_cleared,
                    baseline.clio.interrupts_cleared,
                ),
            },
            xbus: Xbus {
                transactions: sub(self.xbus.transactions, baseline.xbus.transactions),
                denied: sub(self.xbus.denied, baseline.xbus.denied),
                selections: sub(self.xbus.selections, baseline.xbus.selections),
                poll_writes: sub(self.xbus.poll_writes, baseline.xbus.poll_writes),
                poll_bits_seen: self.xbus.poll_bits_seen,
            },
            dsp: Dsp {
                instructions: sub(self.dsp.instructions, baseline.dsp.instructions),
                dma_words_in: sub(self.dsp.dma_words_in, baseline.dsp.dma_words_in),
                audio_writes: sub(self.dsp.audio_writes, baseline.dsp.audio_writes),
                channel_reads: sub(self.dsp.channel_reads, baseline.dsp.channel_reads),
                channel_reads_nonzero: sub(
                    self.dsp.channel_reads_nonzero,
                    baseline.dsp.channel_reads_nonzero,
                ),
                audio_writes_nonzero: sub(
                    self.dsp.audio_writes_nonzero,
                    baseline.dsp.audio_writes_nonzero,
                ),
            },
            drive: Drive {
                reads: sub(self.drive.reads, baseline.drive.reads),
                bytes: sub(self.drive.bytes, baseline.drive.bytes),
                errors: sub(self.drive.errors, baseline.drive.errors),
                refused_commands: sub(self.drive.refused_commands, baseline.drive.refused_commands),
            },
            cycles: sub(self.cycles, baseline.cycles),
            frames: sub(self.frames, baseline.frames),
        }
    }
}
