// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0
//! Authority: Zarlink ARM60 Data Sheet, DS3553 issue 4.2, sections 3-5 and 7.
//!
//! ARM6 integer execution in the six 32-bit modes (PROG32=DATA32=1).
//! GEC issue 0.81 and VLSI ARM60 were cross-checked; see docs/modules/arm60.md
//! for disagreements, deliberately unspecified cases, and timing limits.
//! No Thumb, long multiply, halfword instructions, or attached coprocessors.

pub(crate) mod decoded;

pub const N: u32 = 1 << 31;
pub const Z: u32 = 1 << 30;
pub const C: u32 = 1 << 29;
pub const V: u32 = 1 << 28;
pub const I: u32 = 1 << 7;
pub const F: u32 = 1 << 6;
const FLAGS: u32 = N | Z | C | V;

/// Authority: DS3553 section 3.3, table 2 (mode bits).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    User = 0x10,
    Fiq = 0x11,
    Irq = 0x12,
    Supervisor = 0x13,
    Abort = 0x17,
    Undefined = 0x1b,
}

/// Table 2's six encodings, placed at their own discriminants, with every
/// other five-bit value left unsupported.
///
/// `decode` is asked for the mode several times in every instruction — by
/// `mode`, by each banked register read and write, and by every fetch's
/// privilege flag — and the comparison chain the six-arm match compiled to
/// was 3.1% of the whole emulator's host instructions. The decode is the
/// same decode; it is read out of a 32-entry table instead of walked.
/// `decode_from_table_2` below is the literal transcription, and the test
/// `every_five_bit_mode_field_decodes_as_table_2_says` compares the two
/// across all thirty-two values.
const MODES: [Option<Mode>; 32] = {
    let mut modes = [None; 32];
    modes[Mode::User as usize & 31] = Some(Mode::User);
    modes[Mode::Fiq as usize & 31] = Some(Mode::Fiq);
    modes[Mode::Irq as usize & 31] = Some(Mode::Irq);
    modes[Mode::Supervisor as usize & 31] = Some(Mode::Supervisor);
    modes[Mode::Abort as usize & 31] = Some(Mode::Abort);
    modes[Mode::Undefined as usize & 31] = Some(Mode::Undefined);
    modes
};

/// The bank each mode's private R13/R14 pair lives in, indexed the same way.
/// Authority: DS3553 section 3.3, figure 3 (register banking).
const BANKS: [usize; 32] = {
    let mut banks = [0; 32];
    banks[Mode::User as usize & 31] = 0;
    banks[Mode::Fiq as usize & 31] = 1;
    banks[Mode::Irq as usize & 31] = 2;
    banks[Mode::Supervisor as usize & 31] = 3;
    banks[Mode::Abort as usize & 31] = 4;
    banks[Mode::Undefined as usize & 31] = 5;
    banks
};

impl Mode {
    #[inline]
    fn decode(psr: u32) -> Option<Self> {
        //! Authority: DS3553 section 3.3, table 2 (mode bits).
        MODES[(psr & 31) as usize]
    }

    /// The literal transcription of table 2, kept as the thing `MODES` is
    /// tested against.
    #[cfg(test)]
    fn decode_from_table_2(psr: u32) -> Option<Self> {
        match psr & 31 {
            0x10 => Some(Self::User),
            0x11 => Some(Self::Fiq),
            0x12 => Some(Self::Irq),
            0x13 => Some(Self::Supervisor),
            0x17 => Some(Self::Abort),
            0x1b => Some(Self::Undefined),
            _ => None,
        }
    }

    #[inline]
    fn bank(self) -> usize {
        BANKS[self as usize & 31]
    }

    /// The literal transcription of figure 3's banking, kept as the thing
    /// `BANKS` is tested against.
    #[cfg(test)]
    fn bank_from_figure_3(self) -> usize {
        match self {
            Self::User => 0,
            Self::Fiq => 1,
            Self::Irq => 2,
            Self::Supervisor => 3,
            Self::Abort => 4,
            Self::Undefined => 5,
        }
    }
}

/// Authority: DS3553 sections 3.1, 4.7.3 and 4.7.6.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Configuration {
    pub big_endian: bool,
    pub late_abort: bool,
}

impl Default for Configuration {
    fn default() -> Self {
        // Board strapping is not established by these CPU sheets. Deliberate
        // defaults: little endian, late abort; caller may select either input.
        Self {
            big_endian: false,
            late_abort: true,
        }
    }
}

/// Authority: DS3553 section 5.1, table 6. No C cycles with coprocessors absent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cycle {
    NonSequential,
    Sequential,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Width {
    Byte,
    Word,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    Fetch,
    Read,
    Write(u32),
}

/// Authority: DS3553 sections 4.7-4.9 and 5.1-5.5.
/// Addresses retain A[1:0], even for word transfers. Read data is the entire
/// aligned bus word, in D[31:0] order, including byte reads. Byte write data
/// repeats the byte across all four lanes; memory selects the addressed lane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Access {
    pub address: u32,
    pub cycle: Cycle,
    pub operation: Operation,
    pub width: Width,
    pub privileged: bool,
    pub locked: bool,
    /// The write phase of a SWP whose read aborted: report the cycle but do
    /// not commit data. Software bus contract, not an additional ARM60 pin.
    pub suppress_write: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Reply {
    pub data: u32,
    pub abort: bool,
    /// Additional whole MCLK cycles inserted by the external memory system.
    pub wait_cycles: u32,
}

/// Authority: DS3553 sections 5.1-5.6 and 7, cycle operation tables.
/// The board owns wait states, page boundaries, and DMA arbitration. An aborted
/// write must be suppressed by the bus (section 4.8.7). Accesses are in order.
pub trait Bus {
    fn access(&mut self, access: Access) -> Reply;

    /// Fetch an instruction word, using the same access contract as a data read.
    fn fetch(&mut self, address: u32, cycle: Cycle, privileged: bool) -> Reply {
        self.access(Access {
            address,
            cycle,
            operation: Operation::Fetch,
            width: Width::Word,
            privileged,
            locked: false,
            suppress_write: false,
        })
    }

    /// No memory request; address is the address held on A[31:0].
    /// A board may use this interval for DMA or memory-cycle merging.
    fn internal(&mut self, _address: u32, _cycles: u32) {}
}

/// Actual bus cycles issued, rather than attribution to overlapping instructions.
/// A store makes the *following* fetch N; see DS3553 section 7.5.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cycles {
    pub non_sequential: u64,
    pub sequential: u64,
    pub internal: u64,
    pub waits: u64,
}

impl Cycles {
    pub fn total(self) -> u64 {
        self.non_sequential + self.sequential + self.internal + self.waits
    }
}

/// Authority: DS3553 section 3.4, table 3.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exception {
    Undefined,
    SoftwareInterrupt,
    PrefetchAbort,
    DataAbort,
    Irq,
    Fiq,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub address: u32,
    /// None if the instruction fetch aborted.
    pub instruction: Option<u32>,
    pub cycles: Cycles,
    /// Last exception entered; a data abort can be followed immediately by FIQ.
    pub exception: Option<Exception>,
    /// Prohibited/unsettled encoding: stop at this address, without inventing
    /// hardware exception behaviour. Caller must stop execution when set.
    pub stopped: Option<&'static str>,
}

#[derive(Clone, Copy, Default)]
struct Prefetch {
    data: u32,
    abort: bool,
}

/// Authority: DS3553 sections 3.3-3.5 and 7.1-7.16.
pub struct Arm60 {
    shared: [u32; 13],
    fiq_high: [u32; 5],
    sp_lr: [[u32; 2]; 6],
    spsr: [u32; 5],
    cpsr: u32,
    pc: u32,
    pipeline: Option<[Prefetch; 2]>,
    next_fetch: Cycle,
    pub configuration: Configuration,
    irq: bool,
    fiq: bool,
}

impl Default for Arm60 {
    fn default() -> Self {
        Self::new(Configuration::default())
    }
}

impl Arm60 {
    pub fn new(configuration: Configuration) -> Self {
        // Power-on register contents are not specified. Zero is a reproducible
        // host initialisation choice, not an ARM60 reset guarantee.
        Self {
            shared: [0; 13],
            fiq_high: [0; 5],
            sp_lr: [[0; 2]; 6],
            spsr: [0; 5],
            cpsr: Mode::Supervisor as u32 | I | F,
            pc: 0,
            pipeline: None,
            next_fetch: Cycle::Sequential,
            configuration,
            irq: false,
            fiq: false,
        }
    }

    pub fn mode(&self) -> Mode {
        Mode::decode(self.cpsr).expect("CPSR mode validated on every write")
    }

    pub fn cpsr(&self) -> u32 {
        self.cpsr
    }

    /// Host state setup, not an MSR instruction. Rejects unsupported 26-bit modes.
    pub fn set_cpsr(&mut self, value: u32) -> Result<(), &'static str> {
        Mode::decode(value).ok_or("invalid or unsupported 26-bit processor mode")?;
        self.cpsr = value;
        Ok(())
    }

    pub fn spsr(&self) -> Option<u32> {
        self.mode().bank().checked_sub(1).map(|b| self.spsr[b])
    }

    pub fn set_spsr(&mut self, value: u32) -> Result<(), &'static str> {
        let bank = self.mode().bank().checked_sub(1).ok_or("no User SPSR")?;
        self.spsr[bank] = value;
        Ok(())
    }

    /// Address at the head of the execution pipeline, without the PC read bias.
    pub fn instruction_address(&self) -> u32 {
        self.pc
    }

    /// Between steps, R15 reads as the next instruction's address plus eight.
    pub fn register(&self, register: usize) -> u32 {
        self.read_bank(register, self.mode(), self.pc.wrapping_add(8))
    }

    pub fn set_register(&mut self, register: usize, value: u32) {
        if register == 15 {
            self.pc = value & !3;
            self.pipeline = None;
        } else {
            self.write_bank(register, self.mode(), value);
        }
    }

    #[inline]
    fn read_bank(&self, register: usize, mode: Mode, pc: u32) -> u32 {
        match register {
            0..=7 => self.shared[register],
            8..=12 if mode == Mode::Fiq => self.fiq_high[register - 8],
            8..=12 => self.shared[register],
            13..=14 => self.sp_lr[mode.bank()][register - 13],
            15 => pc,
            _ => panic!("register index must be in 0..16"),
        }
    }

    #[inline]
    fn write_bank(&mut self, register: usize, mode: Mode, value: u32) {
        match register {
            0..=7 => self.shared[register] = value,
            8..=12 if mode == Mode::Fiq => self.fiq_high[register - 8] = value,
            8..=12 => self.shared[register] = value,
            13..=14 => self.sp_lr[mode.bank()][register - 13] = value,
            _ => panic!("banked write requires a register in 0..15"),
        }
    }

    /// Synchronised, active-high requests at instruction boundaries. Electrical
    /// synchroniser latency is deliberately outside this instruction-level core.
    pub fn set_interrupts(&mut self, irq: bool, fiq: bool) {
        self.irq = irq;
        self.fiq = fiq;
    }

    /// Authority: DS3553 section 3.5. Models reset release, not nRESET held low.
    pub fn reset(&mut self) {
        self.sp_lr[Mode::Supervisor.bank()][1] = self.pc;
        self.spsr[Mode::Supervisor.bank() - 1] = self.cpsr;
        self.cpsr = (self.cpsr & !31) | Mode::Supervisor as u32 | I | F;
        self.pc = 0;
        self.pipeline = None;
        self.next_fetch = Cycle::Sequential;
    }

    fn access(&self, bus: &mut impl Bus, access: Access, cycles: &mut Cycles) -> Reply {
        match access.cycle {
            Cycle::NonSequential => cycles.non_sequential += 1,
            Cycle::Sequential => cycles.sequential += 1,
        }
        let reply = bus.access(access);
        cycles.waits += u64::from(reply.wait_cycles);
        reply
    }

    fn fetch(
        &self,
        bus: &mut impl Bus,
        address: u32,
        cycle: Cycle,
        cycles: &mut Cycles,
    ) -> Prefetch {
        match cycle {
            Cycle::NonSequential => cycles.non_sequential += 1,
            Cycle::Sequential => cycles.sequential += 1,
        }
        let reply = bus.fetch(address & !3, cycle, self.mode() != Mode::User);
        cycles.waits += u64::from(reply.wait_cycles);
        Prefetch {
            data: reply.data,
            abort: reply.abort,
        }
    }

    fn internal(bus: &mut impl Bus, address: u32, count: u32, cycles: &mut Cycles) {
        cycles.internal += u64::from(count);
        bus.internal(address, count);
    }

    /// Fill the first two pipeline slots. This initial N+S startup cost is
    /// separate from warm incremental instruction timings. `step` calls it
    /// automatically when necessary and includes that cost in its result.
    pub fn fill_pipeline(&mut self, bus: &mut impl Bus) -> Cycles {
        let mut cycles = Cycles::default();
        if self.pipeline.is_none() {
            self.refill(bus, &mut cycles);
        }
        cycles
    }

    fn refill(&mut self, bus: &mut impl Bus, cycles: &mut Cycles) {
        self.pipeline = Some([
            self.fetch(bus, self.pc, Cycle::NonSequential, cycles),
            self.fetch(bus, self.pc.wrapping_add(4), Cycle::Sequential, cycles),
        ]);
        self.next_fetch = Cycle::Sequential;
    }

    /// Authority: DS3553 sections 3.4, 4.1-4.14, and 7.1-7.16.
    #[inline]
    pub fn step(&mut self, bus: &mut impl Bus) -> Step {
        let mut cycles = self.fill_pipeline(bus);
        let address = self.pc;
        let [current, next] = self.pipeline.expect("filled pipeline");
        let mut result = Step {
            address,
            instruction: (!current.abort).then_some(current.data),
            cycles,
            exception: None,
            stopped: None,
        };
        // Even a taken branch/SWI has this speculative fetch (section 7.1).
        let prefetched = self.fetch(bus, address.wrapping_add(8), self.next_fetch, &mut cycles);
        self.next_fetch = Cycle::Sequential;
        let synchronous = if current.abort {
            Some(Exception::PrefetchAbort)
        } else if (current.data >> 28) != 0xE && !condition(current.data >> 28, self.cpsr) {
            None
        } else {
            match self.execute(current.data, address, bus, &mut cycles) {
                Ok(exception) => exception,
                Err(reason) => {
                    result.stopped = Some(reason);
                    result.cycles = cycles;
                    return result;
                }
            }
        };
        if synchronous.is_none() && self.pipeline.is_some() {
            self.pc = address.wrapping_add(4);
            self.pipeline = Some([next, prefetched]);
        } else if synchronous.is_none() {
            self.refill(bus, &mut cycles);
        }

        if synchronous == Some(Exception::DataAbort) {
            // Data abort outranks FIQ. FIQ may then preempt its handler before
            // any handler instruction executes (section 3.4.7).
            self.fetch(bus, address.wrapping_add(12), self.next_fetch, &mut cycles);
            self.enter(Exception::DataAbort, address, bus, &mut cycles);
            result.exception = synchronous;
            if self.fiq && self.cpsr & F == 0 {
                let handler = self.pc;
                self.fetch(bus, handler.wrapping_add(8), self.next_fetch, &mut cycles);
                self.enter(Exception::Fiq, handler, bus, &mut cycles);
                result.exception = Some(Exception::Fiq);
            }
        } else {
            let interrupt = if self.fiq && self.cpsr & F == 0 {
                Some(Exception::Fiq)
            } else if self.irq && self.cpsr & I == 0 {
                Some(Exception::Irq)
            } else {
                None
            };
            if let Some(exception) = interrupt.or(synchronous) {
                let resume = if synchronous.is_some() {
                    address
                } else {
                    self.pc
                };
                if synchronous.is_none() {
                    self.fetch(bus, resume.wrapping_add(8), self.next_fetch, &mut cycles);
                }
                self.enter(exception, resume, bus, &mut cycles);
                result.exception = Some(exception);
            }
        }
        result.cycles = cycles;
        result
    }

    fn enter(
        &mut self,
        exception: Exception,
        address: u32,
        bus: &mut impl Bus,
        cycles: &mut Cycles,
    ) {
        let (mode, vector, link) = match exception {
            Exception::Undefined => (Mode::Undefined, 4, address.wrapping_add(4)),
            Exception::SoftwareInterrupt => (Mode::Supervisor, 8, address.wrapping_add(4)),
            Exception::PrefetchAbort => (Mode::Abort, 12, address.wrapping_add(4)),
            Exception::DataAbort => (Mode::Abort, 16, address.wrapping_add(8)),
            Exception::Irq => (Mode::Irq, 24, address.wrapping_add(4)),
            Exception::Fiq => (Mode::Fiq, 28, address.wrapping_add(4)),
        };
        if exception == Exception::Undefined {
            // Table 21 has an extra I cycle absent from summary table 23.
            Self::internal(bus, address.wrapping_add(8), 1, cycles);
        }
        self.spsr[mode.bank() - 1] = self.cpsr;
        self.sp_lr[mode.bank()][1] = link;
        self.cpsr = (self.cpsr & !31) | mode as u32 | I;
        if exception == Exception::Fiq {
            self.cpsr |= F;
        }
        self.pc = vector;
        self.refill(bus, cycles);
    }

    fn execute(
        &mut self,
        instruction: u32,
        address: u32,
        bus: &mut impl Bus,
        cycles: &mut Cycles,
    ) -> Result<Option<Exception>, &'static str> {
        match (instruction >> 25) & 7 {
            0 | 1 => {
                if instruction & 0x0fc0_00f0 == 0x0000_0090 {
                    self.multiply(instruction, address, bus, cycles)?;
                } else if instruction & 0x0fb0_0ff0 == 0x0100_0090 {
                    return self.swap(instruction, address, bus, cycles);
                } else if instruction & 0x0e00_0090 == 0x0000_0090 {
                    // Section 4.4.2: register shift with bit 7 set is multiply
                    // or undefined; ARMv4 long/halfword encodings are not added.
                    return Ok(Some(Exception::Undefined));
                } else if instruction & 0x0190_0000 == 0x0100_0000 {
                    self.psr_transfer(instruction)?;
                } else {
                    self.data_processing(instruction, address, bus, cycles)?;
                }
            }
            2 | 3 => {
                if instruction & 0x0e00_0010 == 0x0600_0010 {
                    return Ok(Some(Exception::Undefined));
                }
                return self.single_transfer(instruction, address, bus, cycles);
            }
            4 => return self.block_transfer(instruction, address, bus, cycles),
            5 => {
                if instruction & (1 << 24) != 0 {
                    self.write_bank(14, self.mode(), address.wrapping_add(4));
                }
                let offset = ((instruction << 8) as i32 >> 6) as u32;
                self.pc = address.wrapping_add(8).wrapping_add(offset);
                // Invalidate even when branching back to the current address.
                self.pipeline = None;
            }
            6 | 7 => {
                return Ok(Some(if instruction & 0x0f00_0000 == 0x0f00_0000 {
                    Exception::SoftwareInterrupt
                } else {
                    Exception::Undefined
                }));
            }
            _ => unreachable!(),
        }
        Ok(None)
    }

    /// Authority: DS3553 section 4.5, figure 15; ARM Opcode Reference (MRS/MSR field masks);
    /// DS3553 section 4.5.2 (preserve reserved PSR[27:8,5]).
    fn psr_transfer(&mut self, instruction: u32) -> Result<(), &'static str> {
        let saved = instruction & (1 << 22) != 0;
        let old = if saved {
            self.spsr()
                .ok_or("SPSR access in User mode is prohibited")?
        } else {
            self.cpsr
        };
        if instruction & 0x0fbf_0fff == 0x010f_0000 {
            let rd = ((instruction >> 12) & 15) as usize;
            if rd == 15 {
                return Err("MRS to R15 is prohibited");
            }
            self.write_bank(rd, self.mode(), old);
            return Ok(());
        }
        let field_mask = (instruction >> 16) & 15;
        let register_msr = instruction & 0x0fb0_fff0 == 0x0120_f000 && field_mask != 0;
        let flags_immediate = instruction & 0x0fbf_f000 == 0x0328_f000;
        if !register_msr && !flags_immediate {
            return Err("encoding outside documented ARM60 PSR transfers");
        }
        let source = if flags_immediate {
            (instruction & 255).rotate_right(((instruction >> 8) & 15) * 2)
        } else {
            let rm = (instruction & 15) as usize;
            if rm == 15 {
                return Err("MSR from R15 is prohibited");
            }
            self.register(rm)
        };
        let mut mask = if field_mask & 8 != 0 { FLAGS } else { 0 };
        if register_msr && (field_mask & 1 != 0) && (saved || self.mode() != Mode::User) {
            mask |= I | F | 31;
        }
        let value = (old & !mask) | (source & mask);
        if saved {
            self.set_spsr(value)
        } else {
            self.set_cpsr(value)
        }
    }

    /// Authority: DS3553 sections 4.4.1-4.4.7 and 7.2, table 8.
    fn data_processing(
        &mut self,
        instruction: u32,
        address: u32,
        bus: &mut impl Bus,
        cycles: &mut Cycles,
    ) -> Result<(), &'static str> {
        let register_shift = instruction & (1 << 25) == 0 && instruction & 16 != 0;
        let pc = address.wrapping_add(if register_shift { 12 } else { 8 });
        let mode = self.mode();
        let rd = ((instruction >> 12) & 15) as usize;
        let opcode = (instruction >> 21) & 15;
        let set_flags = instruction & (1 << 20) != 0;
        let test = (8..=11).contains(&opcode);
        if register_shift && (instruction >> 8) & 15 == 15 {
            return Err("R15 as shift-count register is prohibited");
        }
        let restore = rd == 15 && set_flags;
        // DS3553 §7.3.4: the flag-setting write to R15 "shall not be used in
        // User mode"; what the processor does then is not stated. §7.3.6
        // gives the same operation for TEQP as "do nothing if in User mode",
        // and §7.4 says no SPSR exists there. Reading: R15 is written and the
        // CPSR is left alone. Star Fighter returns with MOVS PC in User mode.
        if restore && mode != Mode::User {
            let saved = self.spsr().ok_or("flag-setting PC write without an SPSR")?;
            Mode::decode(saved).ok_or("SPSR contains unsupported processor mode")?;
        }
        let a = self.read_bank(((instruction >> 16) & 15) as usize, mode, pc);
        let (b, shifter_carry) = if instruction & (1 << 25) != 0 {
            let rotate = ((instruction >> 8) & 15) * 2;
            let value = (instruction & 255).rotate_right(rotate);
            (
                value,
                if rotate == 0 {
                    self.cpsr & C != 0
                } else {
                    value & N != 0
                },
            )
        } else {
            let value = self.read_bank((instruction & 15) as usize, mode, pc);
            let amount = if register_shift {
                self.register(((instruction >> 8) & 15) as usize) & 255
            } else {
                (instruction >> 7) & 31
            };
            shift(
                value,
                (instruction >> 5) & 3,
                amount,
                !register_shift,
                self.cpsr & C != 0,
            )
        };
        if register_shift {
            Self::internal(bus, address.wrapping_add(12), 1, cycles);
        }
        let carry_in = self.cpsr & C != 0;
        let (value, carry, overflow) =
            alu(opcode, a, b, carry_in, shifter_carry, self.cpsr & V != 0);
        if restore {
            if mode != Mode::User {
                self.set_cpsr(self.spsr().expect("checked saved PSR"))?;
            }
        } else if set_flags {
            self.cpsr = (self.cpsr & !FLAGS)
                | nz(value)
                | if carry { C } else { 0 }
                | if overflow { V } else { 0 };
        }
        if !test {
            if rd == 15 {
                self.pc = value & !3;
                self.pipeline = None;
            } else {
                self.write_bank(rd, mode, value);
            }
        }
        Ok(())
    }

    /// Authority: DS3553 sections 4.6 and 7.3.
    fn multiply(
        &mut self,
        instruction: u32,
        address: u32,
        bus: &mut impl Bus,
        cycles: &mut Cycles,
    ) -> Result<(), &'static str> {
        let rd = ((instruction >> 16) & 15) as usize;
        let rn = ((instruction >> 12) & 15) as usize;
        let rs = ((instruction >> 8) & 15) as usize;
        let rm = (instruction & 15) as usize;
        let accumulate = instruction & (1 << 21) != 0;
        if rd == 15 || rs == 15 || rm == 15 || (accumulate && rn == 15) {
            return Err("R15 in multiply is prohibited");
        }
        if accumulate && rd == rm {
            return Err("MLA with Rd=Rm has a meaningless result");
        }
        let multiplier = self.register(rs);
        let mut value = if rd == rm {
            0
        } else {
            self.register(rm).wrapping_mul(multiplier)
        };
        if accumulate {
            value = value.wrapping_add(self.register(rn));
        }
        let m = multiply_cycles(multiplier);
        Self::internal(bus, address.wrapping_add(12), m, cycles);
        self.write_bank(rd, self.mode(), value);
        if instruction & (1 << 20) != 0 {
            // C is explicitly meaningless. Deliberate choice: preserve it;
            // hardware measurements would be required to model its value.
            self.cpsr = (self.cpsr & !(N | Z)) | nz(value);
        }
        Ok(())
    }

    fn data_access(
        &self,
        address: u32,
        instruction: u32,
        operation: Operation,
        cycle: Cycle,
        locked: bool,
    ) -> Access {
        Access {
            address,
            cycle,
            operation,
            width: if instruction & (1 << 22) != 0 {
                Width::Byte
            } else {
                Width::Word
            },
            privileged: self.mode() != Mode::User,
            locked,
            suppress_write: false,
        }
    }

    fn load_value(&self, data: u32, address: u32, byte: bool) -> u32 {
        if byte {
            let lane = if self.configuration.big_endian {
                3 - (address & 3)
            } else {
                address & 3
            };
            (data >> (lane * 8)) & 255
        } else {
            // Section 4.7.3: big endian offsets 1/3 put the addressed byte in
            // bits 15:8; the same bus-word rotate right covers both byte orders.
            data.rotate_right((address & 3) * 8)
        }
    }

    /// Authority: DS3553 sections 4.7 and 7.4-7.5.
    fn single_transfer(
        &mut self,
        instruction: u32,
        address: u32,
        bus: &mut impl Bus,
        cycles: &mut Cycles,
    ) -> Result<Option<Exception>, &'static str> {
        let rn = ((instruction >> 16) & 15) as usize;
        let rd = ((instruction >> 12) & 15) as usize;
        let pre = instruction & (1 << 24) != 0;
        let write_back = !pre || instruction & (1 << 21) != 0;
        let load = instruction & (1 << 20) != 0;
        let byte = instruction & (1 << 22) != 0;
        if rn == 15 && write_back {
            return Err("single transfer write-back to R15 is prohibited");
        }
        let offset = if instruction & (1 << 25) != 0 {
            let rm = (instruction & 15) as usize;
            if rm == 15 || (!pre && rm == rn) {
                return Err("prohibited single transfer offset register");
            }
            shift(
                self.register(rm),
                (instruction >> 5) & 3,
                (instruction >> 7) & 31,
                true,
                self.cpsr & C != 0,
            )
            .0
        } else {
            instruction & 0xfff
        };
        let base = self.read_bank(rn, self.mode(), address.wrapping_add(8));
        let modified = if instruction & (1 << 23) != 0 {
            base.wrapping_add(offset)
        } else {
            base.wrapping_sub(offset)
        };
        let transfer_address = if pre { modified } else { base };
        let source = self.read_bank(rd, self.mode(), address.wrapping_add(12));
        let source = if byte {
            (source & 255) * 0x0101_0101
        } else {
            source
        };
        let operation = if load {
            Operation::Read
        } else {
            Operation::Write(source)
        };
        let mut access = self.data_access(
            transfer_address,
            instruction,
            operation,
            Cycle::NonSequential,
            false,
        );
        if !pre && instruction & (1 << 21) != 0 {
            access.privileged = false;
        }
        let reply = self.access(bus, access, cycles);
        if write_back && (!reply.abort || self.configuration.late_abort) {
            self.write_bank(rn, self.mode(), modified);
        }
        if load {
            Self::internal(bus, address.wrapping_add(12), 1, cycles);
            if !reply.abort {
                let value = self.load_value(reply.data, transfer_address, byte);
                if rd == 15 {
                    self.pc = value & !3;
                    self.pipeline = None;
                } else {
                    self.write_bank(rd, self.mode(), value);
                }
            }
        } else {
            self.next_fetch = Cycle::NonSequential;
        }
        Ok(reply.abort.then_some(Exception::DataAbort))
    }

    /// Authority: DS3553 sections 4.8 and 7.6-7.7.
    fn block_transfer(
        &mut self,
        instruction: u32,
        address: u32,
        bus: &mut impl Bus,
        cycles: &mut Cycles,
    ) -> Result<Option<Exception>, &'static str> {
        let rn = ((instruction >> 16) & 15) as usize;
        let list = instruction & 0xffff;
        let count = list.count_ones();
        let load = instruction & (1 << 20) != 0;
        let write_back = instruction & (1 << 21) != 0;
        let pc_in_list = list & 0x8000 != 0;
        let mode = self.mode();
        // DS3553 §7.7.4: "The S bit should only be set if the instruction is
        // to execute in a privileged mode"; its effect in User mode is not
        // stated. Both of its jobs are empty there: the User bank is the
        // current bank, and no SPSR exists to move to the CPSR. Reading: the
        // bit has no effect in User mode. Star Fighter returns with
        // LDM ...,PC^ in User mode.
        let s = instruction & (1 << 22) != 0 && mode != Mode::User;
        let user = s && !(load && pc_in_list);
        if rn == 15 || count == 0 || (user && write_back) {
            return Err("prohibited block transfer base/list/S/write-back combination");
        }
        if s && load && pc_in_list {
            Mode::decode(self.spsr().expect("privileged SPSR"))
                .ok_or("SPSR contains unsupported processor mode")?;
        }
        let base = self.register(rn);
        let up = instruction & (1 << 23) != 0;
        let pre = instruction & (1 << 24) != 0;
        let modified = if up {
            base.wrapping_add(count * 4)
        } else {
            base.wrapping_sub(count * 4)
        };
        let mut transfer_address = if up {
            base.wrapping_add(if pre { 4 } else { 0 })
        } else {
            modified.wrapping_add(if pre { 0 } else { 4 })
        };
        let bank = if user { Mode::User } else { mode };
        let mut aborted = false;
        let mut first = true;
        for register in 0..16 {
            if list & (1 << register) == 0 {
                continue;
            }
            let source = if write_back && register == rn && !first {
                modified
            } else {
                self.read_bank(register, bank, address.wrapping_add(12))
            };
            let reply = self.access(
                bus,
                Access {
                    address: transfer_address,
                    cycle: if first {
                        Cycle::NonSequential
                    } else {
                        Cycle::Sequential
                    },
                    operation: if load {
                        Operation::Read
                    } else {
                        Operation::Write(source)
                    },
                    width: Width::Word,
                    privileged: mode != Mode::User,
                    locked: false,
                    suppress_write: false,
                },
                cycles,
            );
            // Write-back precedes subsequent transfers; LDM data may overwrite
            // it, with restoration below if any later transfer aborts.
            if first && write_back {
                self.write_bank(rn, mode, modified);
            }
            first = false;
            aborted |= reply.abort;
            if load && !aborted {
                if register == 15 {
                    self.pc = reply.data & !3;
                    self.pipeline = None;
                } else {
                    self.write_bank(register, bank, reply.data);
                }
            }
            transfer_address = transfer_address.wrapping_add(4);
        }
        if load {
            Self::internal(bus, address.wrapping_add(12), 1, cycles);
            if aborted {
                // Restore even if Rn was loaded before the abort; section 4.8.7.
                self.write_bank(rn, mode, if write_back { modified } else { base });
            } else if s && pc_in_list {
                self.set_cpsr(self.spsr().expect("checked saved PSR"))?;
            }
        } else {
            self.next_fetch = Cycle::NonSequential;
        }
        Ok(aborted.then_some(Exception::DataAbort))
    }

    /// Authority: DS3553 sections 4.9 and 7.8, table 14.
    fn swap(
        &mut self,
        instruction: u32,
        address: u32,
        bus: &mut impl Bus,
        cycles: &mut Cycles,
    ) -> Result<Option<Exception>, &'static str> {
        let rn = ((instruction >> 16) & 15) as usize;
        let rd = ((instruction >> 12) & 15) as usize;
        let rm = (instruction & 15) as usize;
        if rn == 15 || rd == 15 || rm == 15 {
            return Err("R15 in SWP is prohibited");
        }
        let byte = instruction & (1 << 22) != 0;
        let source = self.register(rm);
        let source = if byte {
            (source & 255) * 0x0101_0101
        } else {
            source
        };
        let transfer_address = self.register(rn);
        let read = self.access(
            bus,
            self.data_access(
                transfer_address,
                instruction,
                Operation::Read,
                Cycle::NonSequential,
                true,
            ),
            cycles,
        );
        // Retain table 14's cycle shape, but never commit a write following an
        // aborted read: section 3.4.3 says SWP aborts as if it had not executed.
        // Abort-specific pin timing is not tabulated; see ledger notes.
        let mut write_access = self.data_access(
            transfer_address,
            instruction,
            Operation::Write(source),
            Cycle::NonSequential,
            true,
        );
        write_access.suppress_write = read.abort;
        let write = self.access(bus, write_access, cycles);
        Self::internal(bus, address.wrapping_add(12), 1, cycles);
        if read.abort || write.abort {
            Ok(Some(Exception::DataAbort))
        } else {
            let value = self.load_value(read.data, transfer_address, byte);
            self.write_bank(rd, self.mode(), value);
            Ok(None)
        }
    }
}

/// Authority: DS3553 section 4.2, figure 6.
const fn condition(code: u32, psr: u32) -> bool {
    let n = psr & N != 0;
    let z = psr & Z != 0;
    let c = psr & C != 0;
    let v = psr & V != 0;
    match code {
        0 => z,
        1 => !z,
        2 => c,
        3 => !c,
        4 => n,
        5 => !n,
        6 => v,
        7 => !v,
        8 => c && !z,
        9 => !c || z,
        10 => n == v,
        11 => n != v,
        12 => !z && n == v,
        13 => z || n != v,
        14 => true,
        _ => false, // NV is prohibited; figure 6 explicitly labels it "never".
    }
}

fn nz(value: u32) -> u32 {
    (value & N) | if value == 0 { Z } else { 0 }
}

/// Evaluate an ALU operation and compute the arithmetic or shifter flags.
/// Authority: DS3553 sections 4.4.1–4.4.2.
#[inline(always)]
fn alu(
    opcode: u32,
    a: u32,
    b: u32,
    carry_in: bool,
    shifter_carry: bool,
    overflow_in: bool,
) -> (u32, bool, bool) {
    let arithmetic = match opcode {
        2 | 10 => Some(add(a, !b, true)),
        3 => Some(add(b, !a, true)),
        4 | 11 => Some(add(a, b, false)),
        5 => Some(add(a, b, carry_in)),
        6 => Some(add(a, !b, carry_in)),
        7 => Some(add(b, !a, carry_in)),
        _ => None,
    };
    arithmetic.unwrap_or_else(|| {
        let value = match opcode {
            0 | 8 => a & b,
            1 | 9 => a ^ b,
            12 => a | b,
            13 => b,
            14 => a & !b,
            15 => !b,
            _ => unreachable!(),
        };
        (value, shifter_carry, overflow_in)
    })
}

/// Authority: DS3553 section 4.4.1, arithmetic flags (carry means no borrow).
fn add(a: u32, b: u32, carry: bool) -> (u32, bool, bool) {
    let sum = u64::from(a) + u64::from(b) + u64::from(carry);
    let result = sum as u32;
    (result, sum >> 32 != 0, (!(a ^ b) & (a ^ result) & N) != 0)
}

/// Authority: DS3553 section 4.4.2, including all seven large-shift cases.
fn shift(value: u32, kind: u32, mut amount: u32, immediate: bool, carry: bool) -> (u32, bool) {
    if immediate && amount == 0 {
        match kind {
            0 => return (value, carry),
            1 | 2 => amount = 32,
            3 => return ((u32::from(carry) << 31) | (value >> 1), value & 1 != 0),
            _ => unreachable!(),
        }
    }
    if amount == 0 {
        return (value, carry);
    }
    match kind {
        0 if amount < 32 => (value << amount, value & (1 << (32 - amount)) != 0),
        0 => (0, amount == 32 && value & 1 != 0),
        1 if amount < 32 => (value >> amount, value & (1 << (amount - 1)) != 0),
        1 => (0, amount == 32 && value & N != 0),
        2 => (
            ((value as i32) >> amount.min(31)) as u32,
            value & (1 << (amount.min(32) - 1)) != 0,
        ),
        3 => {
            let result = value.rotate_right(amount);
            (result, result & N != 0)
        }
        _ => unreachable!(),
    }
}

/// Authority: DS3553 sections 4.6.3 and 7.17 (Rs is unsigned for timing).
fn multiply_cycles(multiplier: u32) -> u32 {
    if multiplier <= 1 {
        1
    } else {
        ((32 - multiplier.leading_zeros()) / 2 + 1).min(16)
    }
}

#[cfg(test)]
mod test_bus {
    use super::*;
    use std::collections::BTreeMap;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Event {
        Access(Access),
        Internal(u32, u32),
    }

    #[derive(Default)]
    pub struct Memory {
        pub words: BTreeMap<u32, u32>,
        pub events: Vec<Event>,
        pub abort: Option<(u32, Operation)>,
        pub n_wait: u32,
        pub s_wait: u32,
        pub big_endian: bool,
    }

    impl Bus for Memory {
        fn access(&mut self, access: Access) -> Reply {
            self.events.push(Event::Access(access));
            let aligned = access.address & !3;
            let data = self.words.get(&aligned).copied().unwrap_or(0);
            let abort = self.abort == Some((access.address, access.operation));
            if let Operation::Write(value) = access.operation {
                if !abort && !access.suppress_write {
                    let value = match access.width {
                        Width::Word => value,
                        Width::Byte => {
                            let lane = if self.big_endian {
                                3 - (access.address & 3)
                            } else {
                                access.address & 3
                            };
                            let mask = 255 << (lane * 8);
                            (data & !mask) | (value & mask)
                        }
                    };
                    self.words.insert(aligned, value);
                }
            }
            Reply {
                data,
                abort,
                wait_cycles: match access.cycle {
                    Cycle::NonSequential => self.n_wait,
                    Cycle::Sequential => self.s_wait,
                },
            }
        }

        fn internal(&mut self, address: u32, cycles: u32) {
            self.events.push(Event::Internal(address, cycles));
        }
    }

    pub fn setup(instructions: &[u32]) -> (Arm60, Memory) {
        let mut cpu = Arm60::default();
        let mut bus = Memory::default();
        for (index, instruction) in instructions.iter().enumerate() {
            bus.words.insert(0x100 + index as u32 * 4, *instruction);
        }
        cpu.set_register(15, 0x100);
        cpu.fill_pipeline(&mut bus);
        bus.events.clear();
        (cpu, bus)
    }

    pub fn run(cpu: &mut Arm60, bus: &mut Memory) -> Step {
        let step = cpu.step(bus);
        assert_eq!(step.stopped, None, "{:08x?}", step.instruction);
        step
    }

    pub fn accesses(bus: &Memory) -> Vec<Access> {
        bus.events
            .iter()
            .filter_map(|event| match event {
                Event::Access(access) => Some(*access),
                Event::Internal(..) => None,
            })
            .collect()
    }
}

#[cfg(test)]
mod core {
    //! Authority: Zarlink DS3553 issue 4.2, sections 3.3-3.5 and 4.2-4.14.
    use super::test_bus::*;
    use super::*;

    #[test]
    fn documented_instructions_and_exceptions() {
        // Section 4.4.1: ADCS overflows signed positive range; section 3.4.4:
        // SWI banks LR/SPSR, preserves F/flags and returns through MOVS PC,LR.
        let (mut cpu, mut bus) = setup(&[0xe0b0_1002, 0xef12_3456, 0xe1a0_0000]);
        cpu.set_cpsr(Mode::User as u32 | C | F).unwrap();
        cpu.set_register(0, 0x7fff_ffff);
        cpu.set_register(2, 0);
        cpu.set_register(14, 0xfeed);
        assert_eq!(run(&mut cpu, &mut bus).exception, None);
        assert_eq!(cpu.register(1), 0x8000_0000);
        assert_eq!(cpu.cpsr(), Mode::User as u32 | N | V | F);
        let saved = cpu.cpsr();
        let step = run(&mut cpu, &mut bus);
        assert_eq!(step.exception, Some(Exception::SoftwareInterrupt));
        assert_eq!(cpu.instruction_address(), 8);
        assert_eq!(cpu.register(14), 0x108);
        assert_eq!(cpu.spsr(), Some(saved));
        assert_eq!(cpu.cpsr(), (saved & !31) | Mode::Supervisor as u32 | I);
        bus.words.insert(8, 0xe1b0_f00e); // MOVS PC,LR
        cpu.set_register(15, 8); // Reload newly installed vector.
        run(&mut cpu, &mut bus);
        assert_eq!(cpu.instruction_address(), 0x108);
        assert_eq!(cpu.cpsr(), saved);
        assert_eq!(cpu.register(14), 0xfeed);
    }

    #[test]
    fn movs_pc_in_user_mode_writes_r15_and_keeps_the_cpsr() {
        //! Authority: DS3553 §7.3.4 and §7.3.6 (no SPSR in User mode).
        let (mut cpu, mut bus) = setup(&[0xe1b0_f00e]); // MOVS PC,LR
        cpu.set_cpsr(Mode::User as u32 | C | F).unwrap();
        cpu.set_register(14, 0x200);
        assert_eq!(run(&mut cpu, &mut bus).exception, None);
        assert_eq!(cpu.instruction_address(), 0x200);
        assert_eq!(cpu.cpsr(), Mode::User as u32 | C | F);
    }

    #[test]
    fn ldm_with_s_in_user_mode_loads_like_a_plain_ldm() {
        //! Authority: DS3553 §7.7.4 (S bit; no SPSR and no other bank in
        //! User mode).
        let (mut cpu, mut bus) = setup(&[0xe8fd_8001]); // LDMIA SP!,{R0,PC}^
        bus.words.insert(0x400, 7);
        bus.words.insert(0x404, 0x200);
        cpu.set_cpsr(Mode::User as u32 | C | F).unwrap();
        cpu.set_register(13, 0x400);
        assert_eq!(run(&mut cpu, &mut bus).exception, None);
        assert_eq!(cpu.register(0), 7);
        assert_eq!(cpu.register(13), 0x408);
        assert_eq!(cpu.instruction_address(), 0x200);
        assert_eq!(cpu.cpsr(), Mode::User as u32 | C | F);
    }

    #[test]
    fn all_data_processing_opcodes_and_flags() {
        // Table 4, operands 5 and 3, incoming C=1, V=1.
        let expected = [
            1,
            6,
            2,
            0xffff_fffe,
            8,
            9,
            2,
            0xffff_fffe,
            1,
            6,
            2,
            8,
            7,
            3,
            4,
            !3,
        ];
        for opcode in 0..16 {
            let instruction = 0xe010_1002 | (opcode << 21);
            let (mut cpu, mut bus) = setup(&[instruction]);
            cpu.set_cpsr(Mode::Supervisor as u32 | C | V).unwrap();
            cpu.set_register(0, 5);
            cpu.set_register(1, 0x1234);
            cpu.set_register(2, 3);
            run(&mut cpu, &mut bus);
            let value = expected[opcode as usize];
            let test = (8..=11).contains(&opcode);
            assert_eq!(
                cpu.register(1),
                if test { 0x1234 } else { value },
                "opcode {opcode}"
            );
            let flags = match opcode {
                2 | 6 | 10 => C,
                3 | 7 => N,
                4 | 5 | 11 => 0,
                _ => (value & N) | C | V,
            };
            assert_eq!(cpu.cpsr() & FLAGS, flags, "opcode {opcode}");
        }
        for (instruction, a, b, carry, value, flags) in [
            (0xe090_1002, u32::MAX, 1, false, 0, Z | C), // ADDS
            (0xe050_1002, 0, 1, false, u32::MAX, N),     // SUBS borrow
            (0xe050_1002, 0x8000_0000, 1, false, 0x7fff_ffff, C | V),
            (0xe0d0_1002, 0, u32::MAX, false, 0, Z), // SBCS incl borrow
            (0xe0b0_1002, u32::MAX, 0, true, 0, Z | C),
        ] {
            let (mut cpu, mut bus) = setup(&[instruction]);
            cpu.set_cpsr(Mode::Supervisor as u32 | if carry { C } else { 0 })
                .unwrap();
            cpu.set_register(0, a);
            cpu.set_register(2, b);
            run(&mut cpu, &mut bus);
            assert_eq!((cpu.register(1), cpu.cpsr() & FLAGS), (value, flags));
        }
    }

    #[test]
    fn condition_codes_control_side_effects() {
        // Figure 6: representative false and true flag sets for every condition.
        for (code, false_flags, true_flags) in [
            (0, 0, Z),
            (1, Z, 0),
            (2, 0, C),
            (3, C, 0),
            (4, 0, N),
            (5, N, 0),
            (6, 0, V),
            (7, V, 0),
            (8, C | Z, C),
            (9, C, Z),
            (10, N, N | V),
            (11, 0, V),
            (12, Z, N | V),
            (13, 0, N),
        ] {
            for (flags, expected) in [(false_flags, 9), (true_flags, 1)] {
                let (mut cpu, mut bus) = setup(&[(code << 28) | 0x03a0_0001]);
                cpu.set_cpsr(Mode::Supervisor as u32 | flags).unwrap();
                cpu.set_register(0, 9);
                run(&mut cpu, &mut bus);
                assert_eq!(
                    cpu.register(0),
                    expected,
                    "condition {code}, flags {flags:x}"
                );
            }
        }
        let (mut cpu, mut bus) = setup(&[0x0f00_0000, 0xf3a0_0001]);
        assert_eq!(run(&mut cpu, &mut bus).exception, None); // SWIEQ, Z=0
        run(&mut cpu, &mut bus); // NV never
        assert_eq!(cpu.register(0), 0);
        assert_eq!(accesses(&bus).len(), 2);
    }

    #[test]
    fn shifter_boundaries_follow_section_4_4_2() {
        // MOVS R0,R1,<shift> R2: checks actual instruction results and carry.
        for (kind, amount, value, carry) in [
            (0, 0, 0x8000_0001, true),
            (0, 31, 0x8000_0000, false),
            (0, 32, 0, true),
            (0, 33, 0, false),
            (0, 255, 0, false),
            (1, 0, 0x8000_0001, true),
            (1, 31, 1, false),
            (1, 32, 0, true),
            (1, 33, 0, false),
            (2, 31, u32::MAX, false),
            (2, 32, u32::MAX, true),
            (2, 255, u32::MAX, true),
            (3, 0, 0x8000_0001, true),
            (3, 1, 0xc000_0000, true),
            (3, 32, 0x8000_0001, true),
            (3, 33, 0xc000_0000, true),
            (3, 64, 0x8000_0001, true),
            (3, 256, 0x8000_0001, true),
        ] {
            let (mut cpu, mut bus) = setup(&[0xe1b0_0211 | (kind << 5)]);
            cpu.set_cpsr(Mode::Supervisor as u32 | C | V).unwrap();
            cpu.set_register(1, 0x8000_0001);
            cpu.set_register(2, amount);
            run(&mut cpu, &mut bus);
            assert_eq!(
                (cpu.register(0), cpu.cpsr() & (C | V)),
                (value, V | if carry { C } else { 0 }),
                "kind {kind}, amount {amount}"
            );
        }
        for (instruction, value, carry) in [
            (0xe1b0_0001, 0x8000_0001, true), // LSL #0
            (0xe1b0_0021, 0, true),           // LSR #32
            (0xe1b0_0041, u32::MAX, true),    // ASR #32
            (0xe1b0_0061, 0xc000_0000, true), // RRX
            (0xe3b0_0102, 0x8000_0000, true), // rotated immediate
            (0xe3b0_0002, 2, true),           // unrotated immediate preserves C
        ] {
            let (mut cpu, mut bus) = setup(&[instruction]);
            cpu.set_cpsr(Mode::Supervisor as u32 | C).unwrap();
            cpu.set_register(1, 0x8000_0001);
            run(&mut cpu, &mut bus);
            assert_eq!((cpu.register(0), cpu.cpsr() & C != 0), (value, carry));
        }
    }

    #[test]
    fn pc_reads_branches_and_self_branches() {
        let (mut cpu, mut bus) = setup(&[0xe1a0_000f, 0xe1a0_121f, 0xeb00_0000]);
        cpu.set_register(2, 0);
        run(&mut cpu, &mut bus);
        assert_eq!(cpu.register(0), 0x108);
        run(&mut cpu, &mut bus);
        assert_eq!(cpu.register(1), 0x110); // register shift reads PC+12
        run(&mut cpu, &mut bus);
        assert_eq!(cpu.register(14), 0x10c);
        assert_eq!(cpu.instruction_address(), 0x110);
        let (mut cpu, mut bus) = setup(&[0xeaff_fffe]); // B .
        run(&mut cpu, &mut bus);
        assert_eq!(cpu.instruction_address(), 0x100);
        assert_eq!(run(&mut cpu, &mut bus).cycles.total(), 3);
        let (mut cpu, mut bus) = setup(&[0xe1a0_f000]); // MOV PC,R0 to itself
        cpu.set_register(0, 0x103);
        run(&mut cpu, &mut bus);
        assert_eq!(cpu.instruction_address(), 0x100);
    }

    #[test]
    fn register_banks_and_psr_transfers() {
        let mut cpu = Arm60::default();
        for mode in [
            Mode::User,
            Mode::Fiq,
            Mode::Irq,
            Mode::Supervisor,
            Mode::Abort,
            Mode::Undefined,
        ] {
            cpu.set_cpsr(mode as u32).unwrap();
            cpu.set_register(13, mode as u32);
            cpu.set_register(14, mode as u32 + 1);
            if mode != Mode::User {
                cpu.set_spsr(mode as u32 + 0x1000).unwrap();
            }
        }
        for mode in [
            Mode::Undefined,
            Mode::Abort,
            Mode::Supervisor,
            Mode::Irq,
            Mode::Fiq,
            Mode::User,
        ] {
            cpu.set_cpsr(mode as u32).unwrap();
            assert_eq!(
                (cpu.register(13), cpu.register(14)),
                (mode as u32, mode as u32 + 1)
            );
            assert_eq!(
                cpu.spsr(),
                if mode == Mode::User {
                    None
                } else {
                    Some(mode as u32 + 0x1000)
                }
            );
        }
        cpu.set_register(8, 0x88);
        cpu.set_cpsr(Mode::Fiq as u32).unwrap();
        cpu.set_register(8, 0xff);
        cpu.set_cpsr(Mode::Irq as u32).unwrap();
        assert_eq!(cpu.register(8), 0x88);
        let (mut cpu, mut bus) = setup(&[0xe129_f000, 0xe10f_1000, 0xe328_f20f]);
        cpu.set_cpsr(Mode::User as u32).unwrap();
        cpu.set_register(0, N | Mode::Fiq as u32 | I | F);
        run(&mut cpu, &mut bus); // User full MSR changes only flags.
        assert_eq!(cpu.cpsr(), N | Mode::User as u32);
        run(&mut cpu, &mut bus);
        assert_eq!(cpu.register(1), cpu.cpsr());
        run(&mut cpu, &mut bus); // flags-only immediate
        assert_eq!(cpu.cpsr(), FLAGS | Mode::User as u32);
        let (mut cpu, mut bus) = setup(&[0xe169_f000, 0xe14f_1000, 0xe129_f002]);
        cpu.set_register(0, Z | Mode::User as u32);
        cpu.set_register(2, C | Mode::Fiq as u32);
        run(&mut cpu, &mut bus);
        run(&mut cpu, &mut bus);
        assert_eq!(cpu.register(1), Z | Mode::User as u32);
        run(&mut cpu, &mut bus);
        assert_eq!(cpu.cpsr(), C | Mode::Fiq as u32);
        // Control-only register MSR (field_mask = 0001) updates control bits
        // while preserving condition flags and reserved bits (§4.5.2).
        let (mut cpu, mut bus) = setup(&[0xe121_f000, 0xe161_f001]);
        cpu.set_cpsr(Z | 0x0010_0000 | I | F | Mode::Supervisor as u32)
            .unwrap();
        cpu.set_spsr(V | 0x0020_0000 | Mode::User as u32).unwrap();
        cpu.set_register(0, N | 0x00ff_ff00 | Mode::Supervisor as u32);
        cpu.set_register(1, C | 0x00ff_ff00 | I | Mode::Irq as u32);
        run(&mut cpu, &mut bus);
        assert_eq!(cpu.cpsr(), Z | 0x0010_0000 | Mode::Supervisor as u32);
        run(&mut cpu, &mut bus);
        assert_eq!(cpu.spsr(), Some(V | 0x0020_0000 | I | Mode::Irq as u32));
        assert!(cpu.set_cpsr(0).is_err());
    }

    #[test]
    fn multiply_accumulate_and_documented_overlap() {
        for (instruction, expected) in [
            (0xe010_0291, 0xffff_fffe),
            (0xe030_3291, 5),
            (0xe011_0291, 0),
        ] {
            let (mut cpu, mut bus) = setup(&[instruction]);
            cpu.set_register(1, u32::MAX);
            cpu.set_register(2, 2);
            cpu.set_register(3, 7);
            cpu.set_cpsr(Mode::Supervisor as u32 | C | V).unwrap();
            run(&mut cpu, &mut bus);
            let rd = ((instruction >> 16) & 15) as usize;
            assert_eq!(cpu.register(rd), expected);
            assert_eq!(cpu.cpsr() & (C | V), C | V);
            assert_eq!(
                cpu.cpsr() & (N | Z),
                if expected == 0 { Z } else { expected & N }
            );
        }
    }

    #[test]
    fn single_transfers_endianness_rotation_writeback_and_translation() {
        for big_endian in [false, true] {
            for offset in 0..4 {
                for byte in [false, true] {
                    let instruction = 0xe590_1000 | if byte { 1 << 22 } else { 0 };
                    let (mut cpu, mut bus) = setup(&[instruction]);
                    cpu.configuration.big_endian = big_endian;
                    cpu.set_register(0, 0x200 + offset);
                    bus.words.insert(0x200, 0x1122_3344);
                    run(&mut cpu, &mut bus);
                    let expected = if byte {
                        let bytes = if big_endian {
                            [0x11, 0x22, 0x33, 0x44]
                        } else {
                            [0x44, 0x33, 0x22, 0x11]
                        };
                        bytes[offset as usize]
                    } else {
                        [0x1122_3344, 0x4411_2233, 0x3344_1122, 0x2233_4411][offset as usize]
                    };
                    assert_eq!(cpu.register(1), expected);
                    assert_eq!(accesses(&bus)[1].address, 0x200 + offset);
                }
            }
        }
        let (mut cpu, mut bus) = setup(&[0xe4e0_1001, 0xe520_f004]); // STRBT post; STR PC pre-decrement!
        cpu.set_register(0, 0x201);
        cpu.set_register(1, 0xab);
        run(&mut cpu, &mut bus);
        assert_eq!(cpu.register(0), 0x202);
        let access = accesses(&bus)[1];
        assert!(!access.privileged);
        assert_eq!(access.operation, Operation::Write(0xabab_abab));
        assert_eq!(bus.words[&0x200], 0xab00);
        run(&mut cpu, &mut bus);
        assert_eq!(cpu.register(0), 0x1fe);
        assert_eq!(bus.words[&0x1fc], 0x110); // PC = STR address+12
        let (mut cpu, mut bus) = setup(&[0xe59f_0000, 0xe590_f000]);
        bus.words.insert(0x108, 0x200);
        bus.words.insert(0x200, 0x303);
        run(&mut cpu, &mut bus); // base PC = instruction+8
        run(&mut cpu, &mut bus);
        assert_eq!(cpu.instruction_address(), 0x300);
    }

    #[test]
    fn block_addressing_and_base_in_list() {
        for (bits, addresses, modified) in [
            (0x0080_0000, [0x200, 0x204, 0x208], 0x20c), // IA
            (0x0180_0000, [0x204, 0x208, 0x20c], 0x20c), // IB
            (0, [0x1f8, 0x1fc, 0x200], 0x1f4),           // DA
            (0x0100_0000, [0x1f4, 0x1f8, 0x1fc], 0x1f4), // DB
        ] {
            let (mut cpu, mut bus) = setup(&[0xe820_8082 | bits]); // STM R0!,{R1,R7,PC}
            cpu.set_register(0, 0x200);
            cpu.set_register(1, 0x11);
            cpu.set_register(7, 0x77);
            run(&mut cpu, &mut bus);
            for (address, value) in addresses.into_iter().zip([0x11, 0x77, 0x10c]) {
                assert_eq!(bus.words[&address], value);
            }
            assert_eq!(cpu.register(0), modified);
        }
        for (base, expected) in [(0, 0x200), (1, 0x208)] {
            let (mut cpu, mut bus) = setup(&[0xe8a0_0003 | (base << 16)]);
            cpu.set_register(base as usize, 0x200);
            run(&mut cpu, &mut bus);
            assert_eq!(bus.words[&(0x200 + base * 4)], expected);
        }
        let (mut cpu, mut bus) = setup(&[0xe8b0_0003]); // LDM R0!,{R0,R1}
        cpu.set_register(0, 0x200);
        bus.words.insert(0x200, 0x111);
        bus.words.insert(0x204, 0x222);
        run(&mut cpu, &mut bus);
        assert_eq!((cpu.register(0), cpu.register(1)), (0x111, 0x222));
    }

    #[test]
    fn user_bank_transfers_and_exception_return() {
        let (mut cpu, mut bus) = setup(&[0xe8c0_2100, 0xe8d0_2100, 0xe8f0_a000]);
        cpu.set_cpsr(Mode::User as u32).unwrap();
        cpu.set_register(8, 0x888);
        cpu.set_register(13, 0xddd);
        cpu.set_cpsr(Mode::Fiq as u32).unwrap();
        cpu.set_register(0, 0x200);
        cpu.set_register(8, 0xf88);
        cpu.set_register(13, 0xfdd);
        run(&mut cpu, &mut bus); // STM^ {R8,R13} from user bank
        assert_eq!((bus.words[&0x200], bus.words[&0x204]), (0x888, 0xddd));
        bus.words.insert(0x200, 0x123);
        bus.words.insert(0x204, 0x456);
        run(&mut cpu, &mut bus); // LDM^ writes user bank
        assert_eq!((cpu.register(8), cpu.register(13)), (0xf88, 0xfdd));
        cpu.set_cpsr(Mode::User as u32).unwrap();
        assert_eq!((cpu.register(8), cpu.register(13)), (0x123, 0x456));
        cpu.set_cpsr(Mode::Fiq as u32).unwrap();
        cpu.set_spsr(Mode::User as u32 | Z).unwrap();
        bus.words.insert(0x200, 0x789);
        bus.words.insert(0x204, 0x303);
        run(&mut cpu, &mut bus); // LDM^ {R13,PC}: current bank then restore CPSR
        assert_eq!(cpu.instruction_address(), 0x300);
        assert_eq!(cpu.cpsr(), Mode::User as u32 | Z);
        assert_eq!(cpu.register(13), 0x456);
        cpu.set_cpsr(Mode::Fiq as u32).unwrap();
        assert_eq!(cpu.register(13), 0x789);
        assert_eq!(cpu.register(0), 0x208);
    }

    #[test]
    fn data_aborts_obey_early_late_and_block_recovery_rules() {
        for late_abort in [false, true] {
            let (mut cpu, mut bus) = setup(&[0xe490_1004]); // LDR R1,[R0],#4
            cpu.configuration.late_abort = late_abort;
            cpu.set_register(0, 0x200);
            cpu.set_register(1, 0xabc);
            bus.abort = Some((0x200, Operation::Read));
            let saved = cpu.cpsr();
            assert_eq!(
                run(&mut cpu, &mut bus).exception,
                Some(Exception::DataAbort)
            );
            assert_eq!(cpu.register(0), if late_abort { 0x204 } else { 0x200 });
            assert_eq!(cpu.register(1), 0xabc);
            assert_eq!(
                (cpu.instruction_address(), cpu.register(14), cpu.spsr()),
                (16, 0x108, Some(saved))
            );
        }
        for write_back in [false, true] {
            let (mut cpu, mut bus) = setup(&[0xe890_8007 | if write_back { 1 << 21 } else { 0 }]);
            cpu.set_register(0, 0x200);
            cpu.set_register(1, 0x111);
            cpu.set_register(2, 0x222);
            bus.words.insert(0x200, 0xaaa); // base loaded before abort
            bus.words.insert(0x204, 0xbbb);
            bus.words.insert(0x208, 0xccc);
            bus.abort = Some((0x204, Operation::Read));
            run(&mut cpu, &mut bus);
            assert_eq!(cpu.register(0), if write_back { 0x210 } else { 0x200 });
            assert_eq!((cpu.register(1), cpu.register(2)), (0x111, 0x222));
            assert_eq!(cpu.instruction_address(), 16);
            let transfers: Vec<_> = accesses(&bus)
                .into_iter()
                .filter(|a| a.operation == Operation::Read)
                .map(|a| a.address)
                .collect();
            assert_eq!(transfers, [0x200, 0x204, 0x208, 0x20c]);
        }
    }

    #[test]
    fn swap_is_locked_and_aborts_preserve_destination_and_memory() {
        for fault in [None, Some(Operation::Read), Some(Operation::Write(0x1234))] {
            let (mut cpu, mut bus) = setup(&[0xe100_1091]); // SWP R1,R1,[R0]
            cpu.set_register(0, 0x200);
            cpu.set_register(1, 0x1234);
            bus.words.insert(0x200, 0x5678);
            bus.abort = fault.map(|operation| (0x200, operation));
            let step = run(&mut cpu, &mut bus);
            assert_eq!(step.exception, fault.map(|_| Exception::DataAbort));
            assert_eq!(
                (cpu.register(1), bus.words[&0x200]),
                if fault.is_some() {
                    (0x1234, 0x5678)
                } else {
                    (0x5678, 0x1234)
                }
            );
            let transfers: Vec<_> = accesses(&bus).into_iter().filter(|a| a.locked).collect();
            assert_eq!(transfers.len(), 2);
            assert_eq!(transfers[0].operation, Operation::Read);
            assert_eq!(transfers[1].operation, Operation::Write(0x1234));
            assert_eq!(transfers[1].suppress_write, fault == Some(Operation::Read));
        }
        let (mut cpu, mut bus) = setup(&[0xe140_1092]); // SWPB
        cpu.set_register(0, 0x201);
        cpu.set_register(2, 0xab);
        bus.words.insert(0x200, 0x1122_3344);
        run(&mut cpu, &mut bus);
        assert_eq!((cpu.register(1), bus.words[&0x200]), (0x33, 0x1122_ab44));
    }

    #[test]
    fn prefetch_abort_is_deferred_and_discarded_on_branch() {
        let (mut cpu, mut bus) = setup(&[0xea00_0002]); // B 0x110
        bus.abort = Some((0x108, Operation::Fetch));
        run(&mut cpu, &mut bus);
        assert_eq!(cpu.instruction_address(), 0x110);
        assert_eq!(run(&mut cpu, &mut bus).exception, None);
        let (mut cpu, mut bus) = setup(&[0xe1a0_0000, 0xe1a0_0000]);
        bus.abort = Some((0x108, Operation::Fetch));
        run(&mut cpu, &mut bus);
        run(&mut cpu, &mut bus);
        let saved = cpu.cpsr();
        let step = run(&mut cpu, &mut bus);
        assert_eq!(step.instruction, None);
        assert_eq!(step.exception, Some(Exception::PrefetchAbort));
        assert_eq!(
            (cpu.instruction_address(), cpu.register(14), cpu.spsr()),
            (12, 0x10c, Some(saved))
        );
    }

    #[test]
    fn interrupts_priority_masks_and_return_addresses() {
        let (mut cpu, mut bus) = setup(&[0xe1a0_0000]);
        cpu.set_cpsr(Mode::User as u32).unwrap();
        cpu.set_interrupts(true, true);
        assert_eq!(run(&mut cpu, &mut bus).exception, Some(Exception::Fiq));
        assert_eq!(
            (cpu.instruction_address(), cpu.register(14), cpu.cpsr()),
            (28, 0x108, Mode::Fiq as u32 | I | F)
        );
        let (mut cpu, mut bus) = setup(&[0xef00_0000]);
        cpu.set_cpsr(Mode::User as u32 | F).unwrap();
        cpu.set_interrupts(true, true);
        assert_eq!(run(&mut cpu, &mut bus).exception, Some(Exception::Irq));
        assert_eq!(cpu.register(14), 0x104); // SWI not executed, retry it on return
        assert_eq!(cpu.instruction_address(), 24);
        let (mut cpu, mut bus) = setup(&[0xe590_1000]);
        cpu.set_cpsr(Mode::User as u32).unwrap();
        cpu.set_register(0, 0x200);
        cpu.set_interrupts(true, true);
        bus.abort = Some((0x200, Operation::Read));
        assert_eq!(run(&mut cpu, &mut bus).exception, Some(Exception::Fiq));
        assert_eq!(cpu.register(14), 20); // return into data-abort handler
        assert_eq!(cpu.spsr(), Some(Mode::Abort as u32 | I));
        cpu.set_cpsr(Mode::Abort as u32).unwrap();
        assert_eq!(cpu.register(14), 0x108);
        assert_eq!(cpu.spsr(), Some(Mode::User as u32));
        let (mut cpu, mut bus) = setup(&[0xe1a0_0000]);
        cpu.set_interrupts(true, true); // both masked at reset
        assert_eq!(run(&mut cpu, &mut bus).exception, None);
    }

    #[test]
    fn absent_coprocessors_and_later_isa_encodings_do_not_execute() {
        for instruction in [
            0xee00_0010,
            0xee10_0010,
            0xee00_0000,
            0xec90_0000,
            0xec80_0000,
            0xe600_0010,
            0xe080_1293,
            0xe1d0_10b0,
        ] {
            let (mut cpu, mut bus) = setup(&[instruction]);
            let saved = cpu.cpsr();
            assert_eq!(
                run(&mut cpu, &mut bus).exception,
                Some(Exception::Undefined),
                "{instruction:08x}"
            );
            assert_eq!(
                (cpu.instruction_address(), cpu.register(14), cpu.spsr()),
                (4, 0x104, Some(saved))
            );
            assert!(accesses(&bus)
                .iter()
                .all(|a| a.operation == Operation::Fetch));
        }
        for instruction in [0xe12f_ff10, 0xe8b0_0000, 0xe1a0_0f11] {
            let (mut cpu, mut bus) = setup(&[instruction]);
            assert!(cpu.step(&mut bus).stopped.is_some());
            assert_eq!(cpu.instruction_address(), 0x100);
        }
    }

    #[test]
    fn reset_preserves_general_registers_and_masks_interrupts() {
        let (mut cpu, _) = setup(&[]);
        cpu.set_cpsr(Mode::Fiq as u32 | N).unwrap();
        cpu.set_register(0, 123);
        cpu.set_register(8, 456);
        cpu.reset();
        assert_eq!(cpu.instruction_address(), 0);
        assert_eq!(cpu.cpsr(), Mode::Supervisor as u32 | N | I | F);
        assert_eq!(cpu.register(0), 123);
        cpu.set_cpsr(Mode::Fiq as u32).unwrap();
        assert_eq!(cpu.register(8), 456);
        // Saved reset PC and SPSR are explicitly undefined; do not assert them.
    }
}

#[cfg(test)]
mod timing {
    //! Authority: Zarlink DS3553 issue 4.2, sections 5.1 and 7.1-7.17.
    use super::test_bus::*;
    use super::*;

    #[test]
    fn documented_bus_cycles() {
        // Tables 8 and 10: normal ALU 1S; shifted ALU 1S+1I; LDR 1S+1N+1I.
        for (instruction, n, s, i) in [
            (0xe1a0_0000, 0, 1, 0),
            (0xe1a0_0211, 0, 1, 1),
            (0xe590_1000, 1, 1, 1),
            (0xe590_f000, 2, 2, 1),
            (0xe8b0_0006, 1, 2, 1),
            (0xe8b0_8002, 2, 3, 1),
            (0xe100_1092, 2, 1, 1),
            (0xea00_0000, 1, 2, 0),
            (0xe1a0_f001, 1, 2, 0),
            (0xe1a0_f211, 1, 2, 1),
            (0xef00_0000, 1, 2, 0),
            (0xee00_0000, 1, 2, 1),
        ] {
            let (mut cpu, mut bus) = setup(&[instruction]);
            cpu.set_register(0, 0x200);
            cpu.set_register(1, 0x300);
            bus.words.insert(0x200, 0x300);
            bus.words.insert(0x204, 0x300);
            let step = run(&mut cpu, &mut bus);
            assert_eq!(
                step.cycles,
                Cycles {
                    non_sequential: n,
                    sequential: s,
                    internal: i,
                    waits: 0
                },
                "{instruction:08x}"
            );
        }
        // Table 11: store's initial fetch inherits the preceding cycle; its
        // following fetch is N. Together STR + ordinary ALU gives 2N+1S.
        let (mut cpu, mut bus) = setup(&[0xe580_1000, 0xe1a0_0000]);
        cpu.set_register(0, 0x200);
        let store = run(&mut cpu, &mut bus);
        let following = run(&mut cpu, &mut bus);
        assert_eq!(store.cycles.total() + following.cycles.total(), 3);
        let cycles: Vec<_> = accesses(&bus).iter().map(|a| a.cycle).collect();
        assert_eq!(
            cycles,
            [
                Cycle::Sequential,
                Cycle::NonSequential,
                Cycle::NonSequential
            ]
        );
        // Tables 12/13: STM with three registers + ALU gives 2N+3S.
        let (mut cpu, mut bus) = setup(&[0xe8a0_000e, 0xe1a0_0000]);
        cpu.set_register(0, 0x200);
        let store = run(&mut cpu, &mut bus);
        let following = run(&mut cpu, &mut bus);
        assert_eq!(
            store.cycles.non_sequential + following.cycles.non_sequential,
            2
        );
        assert_eq!(store.cycles.sequential + following.cycles.sequential, 3);
    }

    #[test]
    fn wait_states_startup_and_ordered_prefetch_are_observable() {
        let (mut cpu, mut bus) = setup(&[0xe590_1000]);
        cpu.set_register(0, 0x201);
        bus.n_wait = 3;
        bus.s_wait = 1;
        let step = run(&mut cpu, &mut bus);
        assert_eq!(step.cycles.waits, 4);
        assert_eq!(step.cycles.total(), 7);
        let events = &bus.events;
        assert!(matches!(
            events[0],
            Event::Access(Access {
                operation: Operation::Fetch,
                address: 0x108,
                cycle: Cycle::Sequential,
                ..
            })
        ));
        assert!(matches!(
            events[1],
            Event::Access(Access {
                operation: Operation::Read,
                address: 0x201,
                cycle: Cycle::NonSequential,
                ..
            })
        ));
        assert_eq!(events[2], Event::Internal(0x10c, 1));
        cpu.set_register(15, 0x300);
        let fill = cpu.fill_pipeline(&mut bus);
        assert_eq!(
            fill,
            Cycles {
                non_sequential: 1,
                sequential: 1,
                internal: 0,
                waits: 4
            }
        );
        assert_eq!(cpu.fill_pipeline(&mut bus), Cycles::default());
    }

    #[test]
    fn multiply_termination_boundaries_and_failed_conditions() {
        for (rs, m) in [
            (0, 1),
            (1, 1),
            (2, 2),
            (7, 2),
            (8, 3),
            (31, 3),
            (32, 4),
            (0x1fff_ffff, 15),
            (0x2000_0000, 16),
            (u32::MAX, 16),
        ] {
            let (mut cpu, mut bus) = setup(&[0xe000_0291]);
            cpu.set_register(1, 3);
            cpu.set_register(2, rs);
            let step = run(&mut cpu, &mut bus);
            assert_eq!(step.cycles.internal, m, "Rs={rs:x}");
            assert_eq!(step.cycles.total(), 1 + m);
        }
        let (mut cpu, mut bus) = setup(&[0x0000_0291]); // MULEQ, Z clear
        cpu.set_register(2, u32::MAX);
        assert_eq!(run(&mut cpu, &mut bus).cycles.total(), 1);
    }

    #[test]
    fn every_five_bit_mode_field_decodes_as_table_2_says() {
        //! `MODES` and `BANKS` are tables only so the decode is a load
        //! instead of a comparison chain; they must not be able to change a
        //! single answer. Every one of the thirty-two values a PSR's mode
        //! field can hold is compared against the literal transcription of
        //! table 2, with the high PSR bits set both ways so the mask is
        //! checked too.
        for high in [0u32, !31] {
            for field in 0..32u32 {
                let psr = high | field;
                assert_eq!(
                    Mode::decode(psr),
                    Mode::decode_from_table_2(psr),
                    "mode field {field:#04x} of PSR {psr:#010x}"
                );
            }
        }
        for mode in [
            Mode::User,
            Mode::Fiq,
            Mode::Irq,
            Mode::Supervisor,
            Mode::Abort,
            Mode::Undefined,
        ] {
            assert_eq!(mode.bank(), mode.bank_from_figure_3(), "bank of {mode:?}");
            assert_eq!(Mode::decode(mode as u32), Some(mode));
        }
    }
}
