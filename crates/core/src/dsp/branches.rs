// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0

//! Branch predicates and word sequencing, including the branch latency word.
//! Authority: WO 94/16383, Fig.8, printed pp.27-33, 35; Appendix I pp.50-54.
//!
//! Branch addresses are absolute words, not skip counts (contrary to Brief 010).
//! The caller supplies completed ALU status: concurrent-computation waits are
//! outside this instruction-level component. Special-control execution is left
//! to the caller; the patent does not locate SUPER_SPECIAL_OP within NRC(9:0).

use super::alu::Status;
use super::fetch::{Control, Fetch, ADDRESS_MASK};

impl Control {
    /// Test modes 1-3, including the zero-mask all-zero/not-all-zero cases.
    /// Mode 0 is special control and never tests ALU status.
    pub fn condition(self, status: Status) -> bool {
        let Status {
            negative: n,
            overflow: v,
            carry: c,
            zero: z,
            exact: x,
        } = status;
        match (self.mode, self.flag_select, self.flag_mask) {
            (1, false, 0) => z && x,
            (1, true, 0) => !(z && x),
            // Appendix I defines no mode-2 zero-mask condition.
            (1 | 2, select, mask @ 1..=3) => {
                let (first, second) = if select { (c, z) } else { (n, v) };
                let desired = self.mode == 1;
                (mask & 2 == 0 || first == desired) && (mask & 1 == 0 || second == desired)
            }
            (3, false, 0) => n != v,
            (3, false, 1) => n != v || z,
            (3, false, 2) => n == v,
            (3, false, 3) => n == v && !z,
            (3, true, 0) => c && !z,
            (3, true, 1) => !c || z,
            (3, true, 2) => x,
            (3, true, 3) => !x,
            _ => false,
        }
    }
}

/// A fetched instruction can be the latency word following a taken branch.
/// In that slot ordinary instructions/branches are suppressed. The caller may
/// execute the specified special controls (Appendix I pp.53-54) or call BFM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BranchWord {
    pub word: u16,
    pub delay_slot: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Branches {
    /// Redirect after the next sequential word has entered NRC.
    pending: Option<(u16, bool)>,
    delay_slot: bool,
    /// One level of subroutine storage. Initial value is a project choice;
    /// return before JSR is unspecified and would need hardware evidence.
    subroutine: u16,
}

impl Branches {
    pub fn fetch(&mut self, fetch: &mut Fetch, program: &[u16; 1024]) -> BranchWord {
        let word = fetch.word(program);
        self.delay_slot = false;
        if let Some((target, suppress)) = self.pending.take() {
            fetch.jump(target);
            self.delay_slot = suppress;
        }
        BranchWord {
            word,
            delay_slot: self.delay_slot,
        }
    }

    pub fn conditional(&mut self, control: Control, status: Status) -> bool {
        if !self.delay_slot && control.condition(status) {
            self.pending = Some((control.address & ADDRESS_MASK, true));
            true
        } else {
            false
        }
    }

    pub fn jump(&mut self, address: u16) {
        if !self.delay_slot {
            self.pending = Some((address & ADDRESS_MASK, true));
        }
    }

    pub fn jsr(&mut self, fetch: &Fetch, address: u16) {
        if !self.delay_slot {
            // PC already names the word after JSR, as specified on p.30.
            self.subroutine = fetch.pc();
            self.jump(address);
        }
    }

    pub fn accumulator(&mut self, accumulator: u32) {
        self.jump(((accumulator >> 4) as u16) & ADDRESS_MASK);
    }

    pub fn rts(&mut self) {
        // Appendix I p.53 explicitly permits RTS even in a branch delay slot.
        self.pending = Some((self.subroutine, true));
    }

    /// In the latency slot only, redirect after fetching one target word.
    /// That target is executable only if it takes one tick (pp.32-33); caller
    /// must enforce that restriction, including no following operand words.
    pub fn branch_from(&mut self, address: u16) {
        if self.delay_slot {
            self.pending = Some((address & ADDRESS_MASK, false));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conditions_and_branch_latency_follow_the_patent() {
        for bits in 0..32 {
            let s = Status {
                negative: bits & 16 != 0,
                overflow: bits & 8 != 0,
                carry: bits & 4 != 0,
                zero: bits & 2 != 0,
                exact: bits & 1 != 0,
            };
            // Appendix I pp.50-51, laid out in increasing condition field.
            let expected = [
                s.zero && s.exact,
                s.overflow,
                s.negative,
                s.negative && s.overflow,
                !(s.zero && s.exact),
                s.zero,
                s.carry,
                s.carry && s.zero,
                false,
                !s.overflow,
                !s.negative,
                !s.negative && !s.overflow,
                false,
                !s.zero,
                !s.carry,
                !s.carry && !s.zero,
                s.negative != s.overflow,
                (s.negative != s.overflow) || s.zero,
                s.negative == s.overflow,
                (s.negative == s.overflow) && !s.zero,
                s.carry && !s.zero,
                !s.carry || s.zero,
                s.exact,
                !s.exact,
            ];
            for (index, expected) in expected.into_iter().enumerate() {
                let code = index as u8 + 8;
                let control = Control {
                    mode: code >> 3,
                    flag_select: code & 4 != 0,
                    flag_mask: code & 3,
                    address: 0x123,
                };
                assert_eq!(
                    control.condition(s),
                    expected,
                    "condition {code:05b}, flags {bits:05b}"
                );
            }
        }
        let mut program = [0; 1024];
        program[0] = 0x880a; // JSR 10
        program[1] = 0x8c14; // BFM 20
        program[10] = 0x8000; // one-tick NOP
        program[20] = 0x8001;
        let mut fetch = Fetch::default();
        let mut branches = Branches::default();
        assert_eq!(branches.fetch(&mut fetch, &program).word, 0x880a);
        branches.jsr(&fetch, 10);
        assert_eq!(
            branches.fetch(&mut fetch, &program),
            BranchWord {
                word: 0x8c14,
                delay_slot: true
            }
        );
        assert_eq!(fetch.pc(), 10);
        branches.jump(99); // ordinary branches in the latency slot are ignored
        branches.branch_from(20);
        assert_eq!(
            branches.fetch(&mut fetch, &program),
            BranchWord {
                word: 0x8000,
                delay_slot: false
            }
        );
        assert_eq!(fetch.pc(), 20);
        assert_eq!(branches.fetch(&mut fetch, &program).word, 0x8001);
        branches.rts();
        branches.fetch(&mut fetch, &program); // latency word
        assert_eq!(fetch.pc(), 1); // BFM did not disturb SUBR
        assert_eq!(branches.fetch(&mut fetch, &program).word, 0x8c14);
        branches.branch_from(40); // BFM without a preceding taken branch is ignored
        branches.fetch(&mut fetch, &program);
        assert_eq!(fetch.pc(), 3);
        let control = Control {
            mode: 1,
            flag_select: false,
            flag_mask: 2,
            address: 100,
        };
        assert!(!branches.conditional(control, Status::default()));
        branches.fetch(&mut fetch, &program);
        assert_eq!(fetch.pc(), 4); // unsatisfied condition continues sequentially
        assert!(branches.conditional(
            control,
            Status {
                negative: true,
                ..Status::default()
            }
        ));
        let delay = branches.fetch(&mut fetch, &program);
        assert!(delay.delay_slot);
        assert_eq!(fetch.pc(), 100); // absolute address, not a skip of 100 words
        assert!(!branches.conditional(
            control,
            Status {
                negative: true,
                ..Status::default()
            }
        ));
        branches.fetch(&mut fetch, &program);
        branches.accumulator(0x12340);
        branches.fetch(&mut fetch, &program);
        assert_eq!(fetch.pc(), 0x234);
    }
}
