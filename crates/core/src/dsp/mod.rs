// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0

//! Instruction-level DSPP components, independent of the rest of the core.
//! Authority: WO 94/16383, Figs. 2-3, 7-10, printed pp.6-17, 27-48.
//!
//! These expose word fetch, operand loading/computation, branch sequencing,
//! and the semaphore handshake. They do not model concurrent controllers,
//! clock timing, MOVE execution, or the special-control instruction executor.

pub mod alu;
pub mod branches;
pub mod fetch;
pub mod semaphores;

/// The operand loader's 10-bit, 16-bit-word data port (patent pp.7-8).
pub trait DataMemory {
    fn read(&mut self, address: u16) -> u16;
    fn write(&mut self, address: u16, value: u16);
}
