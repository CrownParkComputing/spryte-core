// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0

//! Fractional ALU, multiplier, barrel shifter, operand routing and write-back.
//! Authority: WO 94/16383, Fig.3, printed pp.10-15, 28, 36-45,
//! Appendix II pp.57, 61-64; Appendix III pp.70-71.
//!
//! Corpus gaps: subtraction C is chosen as no-borrow (the assumption explicitly
//! stated in Appendix III); SUBB subtracts !C at bit 4. Logical/transfer C and V
//! are chosen clear. Rotate feeds old C into bit 4, sends bit 19 into C and
//! preserves bits 3:0; the prose fixes the outgoing bit but not the incoming
//! bit or low nibble. Ordinary shifts preserve ALU flags. Initial operand and
//! status latches are chosen zero. FNX/shifter truth tables or hardware traces
//! would settle these choices. OP_MASK uses named booleans because the patent
//! does not give the five mask bits' numeric assignments.

use super::fetch::{Arithmetic, Fetch, Operand, OperandGroup, RegisterMap};
use super::DataMemory;

pub const WORD_MASK: u32 = 0xfffff;
const SIGN: u32 = 0x80000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Status {
    pub negative: bool,
    pub overflow: bool,
    pub carry: bool,
    pub zero: bool,
    pub exact: bool,
}

fn signed(value: u32) -> i32 {
    ((value << 12) as i32) >> 12
}

/// Twenty-bit result and the ALU's flags, before barrel shifting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResultWord {
    pub value: u32,
    pub status: Status,
}

pub fn operate(function: u8, a: u32, b: u32, carry: bool) -> Result<ResultWord, &'static str> {
    let a = a & WORD_MASK;
    let b = b & WORD_MASK;
    let (value, arithmetic, carry_out) = match function {
        0 | 8 => (a, None, false),
        1 => (0u32.wrapping_sub(b), Some(-signed(b)), b == 0),
        2 => (a + b, Some(signed(a) + signed(b)), a + b > WORD_MASK),
        3 => {
            let c = u32::from(carry) << 4;
            (a + c, Some(signed(a) + c as i32), a + c > WORD_MASK)
        }
        4 => (a.wrapping_sub(b), Some(signed(a) - signed(b)), a >= b),
        5 => {
            let borrow = u32::from(!carry) << 4;
            (
                a.wrapping_sub(borrow),
                Some(signed(a) - borrow as i32),
                a >= borrow,
            )
        }
        6 => (a + 1, Some(signed(a) + 1), a == WORD_MASK),
        7 => (a.wrapping_sub(1), Some(signed(a) - 1), a != 0),
        9 => (!a, None, false),
        10 => (a & b, None, false),
        11 => (!(a & b), None, false),
        12 => (a | b, None, false),
        13 => (!(a | b), None, false),
        14 => (a ^ b, None, false),
        15 => (!(a ^ b), None, false),
        _ => return Err("ALU function exceeds four bits"),
    };
    let value = value & WORD_MASK;
    Ok(ResultWord {
        value,
        status: Status {
            negative: value & SIGN != 0,
            overflow: arithmetic.is_some_and(|n| !(-0x80000..=0x7ffff).contains(&n)),
            carry: carry_out,
            zero: value >> 4 == 0,
            exact: value & 15 == 0,
        },
    })
}

/// BSEL and T after any operand load. T=1 selects logical shifting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Shift {
    pub select: u8,
    pub logical: bool,
}

impl Shift {
    pub fn operand(word: u16) -> Self {
        Self {
            select: (word & 15) as u8,
            logical: word & 16 != 0,
        }
    }

    pub fn apply(self, result: ResultWord, old_carry: bool) -> Result<ResultWord, &'static str> {
        let ResultWord { value, mut status } = result;
        let value = value & WORD_MASK;
        let shifted = match self.select {
            0 => value,
            1..=6 => value << [0, 1, 2, 3, 4, 5, 8][usize::from(self.select)],
            7 if status.overflow => {
                if status.negative {
                    0x7ffff
                } else {
                    0x80000
                }
            }
            7 => value,
            8 => {
                status.carry = value & SIGN != 0;
                ((value << 1) & 0xffff0) | (u32::from(old_carry) << 4) | (value & 15)
            }
            9..=15 => {
                let count = [16, 8, 5, 4, 3, 2, 1][usize::from(self.select - 9)];
                if self.logical {
                    value >> count
                } else {
                    (signed(value) >> count) as u32
                }
            }
            _ => return Err("barrel selection exceeds four bits"),
        };
        // N,V,Z,X describe ALU output, not the shifted accumulator (pp.28,40).
        Ok(ResultWord {
            value: shifted & WORD_MASK,
            status,
        })
    }
}

/// The step role of an operand that only names a write address.
pub(crate) const DESTINATION: u8 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct OperandMask {
    pub m1: bool,
    pub m2: bool,
    pub a1: bool,
    pub a2: bool,
    pub barrel: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Computation {
    pub accumulator: u32,
    pub status: Status,
    pub mask: OperandMask,
    m1: u16,
    m2: u16,
    a1: u16,
    a2: u16,
    shift: Shift,
}

impl Arithmetic {
    /// M1, M2, A1, A2, BS priority, after masking (Appendix II p.57).
    pub fn requests(self, mask: OperandMask) -> [bool; 5] {
        let uses = |source| self.mux_a == source || self.mux_b == source;
        [
            uses(3) && !mask.m1,
            uses(3) && self.m2_select && !mask.m2,
            uses(1) && !mask.a1,
            uses(2) && !mask.a2,
            self.barrel == 8 && !mask.barrel,
        ]
    }

    /// NUM_OPS counts operands, not program words; BS is additional (pp.37-38).
    pub fn operand_count(self, mask: OperandMask) -> usize {
        if self.num_ops != 0 {
            usize::from(self.num_ops)
        } else if self.requests(mask)[..4].iter().any(|&r| r) || self.mux_a == 3 || self.mux_b == 3
        {
            // p.37 includes multiplier output; Appendix I p.50 omits it in
            // its count expression. Choose the explicit prose table.
            4
        } else {
            0
        }
    }
}

impl Computation {
    /// Fetch operand groups, compute, and write ACC(19:4) to the chosen address.
    /// This is instruction-level: controller overlap/ticks are not simulated.
    /// Invalid operand counts or multiple destinations return errors; the corpus
    /// gives no recovery behaviour. Reads already issued cannot be rolled back.
    pub fn execute(
        &mut self,
        instruction: Arithmetic,
        fetch: &mut Fetch,
        program: &[u16; 1024],
        map: RegisterMap,
        memory: &mut impl DataMemory,
    ) -> Result<(), &'static str> {
        self.execute_groups(instruction, map, memory, || {
            OperandGroup::decode(fetch.word(program))
        })
    }

    pub(crate) fn execute_groups(
        &mut self,
        instruction: Arithmetic,
        map: RegisterMap,
        memory: &mut impl DataMemory,
        mut next_group: impl FnMut() -> Result<OperandGroup, &'static str>,
    ) -> Result<(), &'static str> {
        if instruction.num_ops > 3
            || instruction.mux_a > 3
            || instruction.mux_b > 3
            || instruction.function > 15
            || instruction.barrel > 15
        {
            return Err("arithmetic field exceeds its width");
        }
        let requests = instruction.requests(self.mask);
        let count = instruction.operand_count(self.mask) + usize::from(requests[4]);
        let required = requests.iter().filter(|&&r| r).count();
        if count < required || count > required + 1 {
            return Err("operand count does not match computation and optional destination");
        }
        let mut next = self.clone();
        if !self.mask.barrel && instruction.barrel != 8 {
            next.shift = Shift {
                select: instruction.barrel,
                logical: instruction.function & 8 != 0,
            };
        }
        // WO 94/16383, printed pp.39-42 and Fig.5: write-back operands and
        // conventional write addresses are latched into the WRITE0/WRITE1
        // address registers 324/326, each with its own DO_WRITE bit. Both can
        // be validly queued by one instruction -- a write-back input does not
        // consume the conventional write-address slot -- so up to two pending
        // writes of the same accumulator result are hardware-shaped. A third
        // has no latch; the corpus gives no recovery behaviour for that.
        // WRITE0/WRITE1 are two latches: two slots of inline storage, no heap.
        let mut destinations = [0u16; 2];
        let mut destination_count = 0usize;
        let mut loaded = 0;
        let mut request = requests.iter().enumerate().filter(|(_, r)| **r);
        while loaded < count {
            let group = next_group()?;
            if loaded + group.operands.len() > count {
                return Err("operand group exceeds remaining operand count");
            }
            for &operand in group.operands.iter() {
                let destination = if let Some((index, _)) = request.next() {
                    let operand = operand.load(map, memory);
                    let write_back = operand.write_back.then(|| operand.address.unwrap());
                    match index {
                        0 => next.m1 = operand.value,
                        1 => next.m2 = operand.value,
                        2 => next.a1 = operand.value,
                        3 => next.a2 = operand.value,
                        _ => next.shift = Shift::operand(operand.value),
                    }
                    write_back
                } else {
                    Some(operand.destination(map, memory)?)
                };
                if let Some(address) = destination {
                    if destination_count == 2 {
                        return Err("write destinations exceed WRITE0/WRITE1");
                    }
                    destinations[destination_count] = address;
                    destination_count += 1;
                }
                loaded += 1;
            }
        }
        self.finish(
            next,
            instruction,
            &destinations[..destination_count],
            memory,
        )
    }

    /// The same instruction with its operand words already walked: `steps`
    /// lists each operand with the latch it loads (0..=4, the request order
    /// M1, M2, A1, A2, BS) or [`DESTINATION`]. `fail` is the error the walk
    /// met after those steps. Reads happen in the order and number
    /// `execute_groups` issues them.
    pub(crate) fn execute_steps(
        &mut self,
        instruction: Arithmetic,
        map: RegisterMap,
        memory: &mut impl DataMemory,
        steps: &[(Operand, u8)],
        fail: Option<&'static str>,
    ) -> Result<(), &'static str> {
        let mut next = self.clone();
        if !self.mask.barrel && instruction.barrel != 8 {
            next.shift = Shift {
                select: instruction.barrel,
                logical: instruction.function & 8 != 0,
            };
        }
        let mut destinations = [0u16; 2];
        let mut destination_count = 0usize;
        for &(operand, role) in steps {
            let destination = if role == DESTINATION {
                Some(operand.destination(map, memory)?)
            } else {
                let operand = operand.load(map, memory);
                match role {
                    0 => next.m1 = operand.value,
                    1 => next.m2 = operand.value,
                    2 => next.a1 = operand.value,
                    3 => next.a2 = operand.value,
                    _ => next.shift = Shift::operand(operand.value),
                }
                operand.write_back.then(|| operand.address.unwrap())
            };
            if let Some(address) = destination {
                if destination_count < 2 {
                    destinations[destination_count] = address;
                    destination_count += 1;
                }
            }
        }
        if let Some(error) = fail {
            return Err(error);
        }
        self.finish(
            next,
            instruction,
            &destinations[..destination_count],
            memory,
        )
    }

    #[inline(always)]
    fn finish(
        &mut self,
        mut next: Computation,
        instruction: Arithmetic,
        destinations: &[u16],
        memory: &mut impl DataMemory,
    ) -> Result<(), &'static str> {
        let use_carry = matches!(instruction.function, 3 | 5);
        let multiplier_b = if instruction.m2_select {
            next.m2
        } else if use_carry {
            u16::from(self.status.carry) << 15
        } else {
            (self.accumulator >> 4) as u16
        };
        let product =
            ((i32::from(next.m1 as i16) * i32::from(multiplier_b as i16)) >> 11) as u32 & WORD_MASK;
        let sources = [
            self.accumulator,
            u32::from(next.a1) << 4,
            u32::from(next.a2) << 4,
            product,
        ];
        let result = operate(
            instruction.function,
            sources[usize::from(instruction.mux_a)],
            sources[usize::from(instruction.mux_b)],
            self.status.carry,
        )?;
        let result = if next.shift.select == 0 {
            result
        } else {
            next.shift.apply(result, self.status.carry)?
        };
        next.accumulator = result.value;
        next.status = result.status;
        for address in destinations {
            memory.write(*address, (next.accumulator >> 4) as u16);
        }
        *self = next;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::super::fetch::Instruction;
    use super::*;

    #[derive(Debug)]
    struct Memory {
        words: [u16; 1024],
        reads: Vec<u16>,
        writes: Vec<(u16, u16)>,
    }
    impl DataMemory for Memory {
        fn read(&mut self, address: u16) -> u16 {
            self.reads.push(address);
            self.words[usize::from(address)]
        }
        fn write(&mut self, address: u16, value: u16) {
            self.writes.push((address, value));
            self.words[usize::from(address)] = value;
        }
    }

    #[test]
    fn zero_shift_preserves_flags_until_the_shift_latch_changes() {
        let mut program = [0; 1024];
        program[..3].copy_from_slice(&[0x0060, 0x0001, 0x0001]);
        let mut fetch = Fetch::default();
        let mut memory = Memory {
            words: [0; 1024],
            reads: vec![],
            writes: vec![],
        };
        let mut computation = Computation {
            accumulator: 0x7ffff,
            ..Computation::default()
        };
        for (masked_barrel, expected) in [(false, 0x80000), (true, 0x80000), (false, 0)] {
            computation.mask.barrel = masked_barrel;
            let Instruction::Arithmetic(instruction) = Instruction::decode(fetch.word(&program))
            else {
                panic!()
            };
            computation
                .execute(
                    instruction,
                    &mut fetch,
                    &program,
                    RegisterMap::default(),
                    &mut memory,
                )
                .unwrap();
            assert_eq!(computation.accumulator, expected);
            assert!(computation.status.negative);
            if fetch.pc() == 1 {
                assert!(computation.status.overflow);
            }
        }
    }

    #[test]
    fn published_operations_shifts_and_write_back() {
        // Literal ASEL table vectors, including 20-bit increment, not 16-bit.
        let expected = [
            0x12345, 0xfff10, 0x12435, 0x12355, 0x12255, 0x12345, 0x12346, 0x12344, 0x12345,
            0xedcba, 0x40, 0xfffbf, 0x123f5, 0xedc0a, 0x123b5, 0xedc4a,
        ];
        for (function, expected) in expected.into_iter().enumerate() {
            assert_eq!(
                operate(function as u8, 0x12345, 0xf0, true).unwrap().value,
                expected
            );
        }
        let add = operate(2, 0x7ffff, 1, false).unwrap();
        assert_eq!(add.value, 0x80000);
        assert!(add.status.negative && add.status.overflow);
        let sub = operate(4, 0x80000, 1, false).unwrap();
        assert_eq!(sub.value, 0x7ffff);
        assert!(sub.status.overflow && !sub.status.negative);
        assert_eq!(
            Shift {
                select: 7,
                logical: false
            }
            .apply(add, false)
            .unwrap()
            .value,
            0x7ffff
        );
        assert_eq!(
            Shift {
                select: 7,
                logical: false
            }
            .apply(sub, false)
            .unwrap()
            .value,
            0x80000
        );
        assert!(operate(2, 0xfffff, 1, false).unwrap().status.carry);
        assert_eq!(operate(3, 0x12340, 0x77777, false).unwrap().value, 0x12340);
        assert_eq!(operate(5, 0x12340, 0x77777, false).unwrap().value, 0x12330);
        assert!(operate(1, 0, 0x80000, false).unwrap().status.overflow);
        assert!(operate(0, 0xf, 0, false).unwrap().status.zero);
        assert!(!operate(0, 0xf, 0, false).unwrap().status.exact);
        assert!(operate(0, 0x10, 0, false).unwrap().status.exact);
        assert!(!operate(0, 0x10, 0, false).unwrap().status.zero);
        let original = operate(0, 0x81234, 0, false).unwrap();
        let logical = [
            0x81234, 0x2468, 0x48d0, 0x91a0, 0x12340, 0x24680, 0x23400, 0x81234, 0x2460, 8, 0x812,
            0x4091, 0x8123, 0x10246, 0x2048d, 0x4091a,
        ];
        for (select, expected) in logical.into_iter().enumerate() {
            let result = Shift {
                select: select as u8,
                logical: true,
            }
            .apply(original, false)
            .unwrap();
            // Rotate's low-nibble choice is deliberately not a hardware claim.
            if select != 8 {
                assert_eq!(result.value, expected, "BSEL {select}");
            }
        }
        for (select, expected) in [
            (9, 0xffff8),
            (10, 0xff812),
            (11, 0xfc091),
            (12, 0xf8123),
            (13, 0xf0246),
            (14, 0xe048d),
            (15, 0xc091a),
        ] {
            assert_eq!(
                Shift {
                    select,
                    logical: false
                }
                .apply(original, false)
                .unwrap()
                .value,
                expected
            );
        }
        let rotated = Shift::operand(8).apply(original, false).unwrap();
        assert!(rotated.status.carry);
        assert_eq!(rotated.value & 0xfffe0, 0x2460);

        // Two registered operands load R2 then R1. Indirection is resolved
        // once; ACC(19:4) is written to the pointed-to word, never the pointer.
        let mut program = [0; 1024];
        program[..2].copy_from_slice(&[0x4620, 0xb628]); // A1+A2; R1=8, R2=1 indirect WB
        let mut memory = Memory {
            words: [0; 1024],
            reads: vec![],
            writes: vec![],
        };
        memory.words[1] = 0xf180; // low 10 bits supply the address
        memory.words[0x180] = 0x2000;
        memory.words[0x200] = 0x1000;
        let mut fetch = Fetch::default();
        let Instruction::Arithmetic(instruction) = Instruction::decode(fetch.word(&program)) else {
            panic!()
        };
        let mut compute = Computation::default();
        compute
            .execute(
                instruction,
                &mut fetch,
                &program,
                RegisterMap::default(),
                &mut memory,
            )
            .unwrap();
        assert_eq!(compute.accumulator, 0x30000);
        assert_eq!(memory.reads, [1, 0x180, 0x200]);
        assert_eq!(memory.writes, [(0x180, 0x3000)]);
        assert_eq!(memory.words[1], 0xf180);
        assert_eq!(fetch.pc(), 2);

        // Masked A1 is reused; a separate last destination is not read.
        compute.mask.a1 = true;
        program[2] = 0x2420; // one operand, A1 + ACC
        program[3] = 0x8190; // explicit direct write address
        let Instruction::Arithmetic(instruction) = Instruction::decode(fetch.word(&program)) else {
            panic!()
        };
        compute
            .execute(
                instruction,
                &mut fetch,
                &program,
                RegisterMap::default(),
                &mut memory,
            )
            .unwrap();
        assert_eq!(compute.accumulator, 0x50000);
        assert_eq!(memory.reads.len(), 3);
        assert_eq!(memory.writes.last(), Some(&(0x190, 0x5000)));

        // Multiplier signed 16x16, result bits 30:11; BS adds an operand.
        program[4..8].copy_from_slice(&[0x5c08, 0xe800, 0xf000, 0xc01f]);
        let Instruction::Arithmetic(instruction) = Instruction::decode(fetch.word(&program)) else {
            panic!()
        };
        compute.mask = OperandMask::default();
        compute
            .execute(
                instruction,
                &mut fetch,
                &program,
                RegisterMap::default(),
                &mut memory,
            )
            .unwrap();
        assert_eq!(compute.accumulator, 0x60000); // 0x4000 * -0x8000 -> -0x40000, logical >>1
        assert!(compute.status.negative); // N describes the ALU output before shifting
        assert_eq!(fetch.pc(), 8);

        // NUM_OPS=00 means four when a multiplier is selected. A format-F
        // group supplies three values in R3,R2,R1 order, then a destination.
        program[8..11].copy_from_slice(&[0x1d20, 0x0022, 0x8195]);
        memory.words[..3].copy_from_slice(&[0x4000, 0x4000, 0x1000]);
        let Instruction::Arithmetic(instruction) = Instruction::decode(fetch.word(&program)) else {
            panic!()
        };
        assert_eq!(instruction.operand_count(compute.mask), 4);
        compute
            .execute(
                instruction,
                &mut fetch,
                &program,
                RegisterMap::default(),
                &mut memory,
            )
            .unwrap();
        assert_eq!(compute.accumulator, 0x30000);
        assert_eq!(&memory.reads[3..], &[0, 1, 2]);
        assert_eq!(memory.writes.last(), Some(&(0x195, 0x3000)));
        assert_eq!(fetch.pc(), 11);

        // Zero operands with accumulator inputs consumes no program word.
        let Instruction::Arithmetic(instruction) = Instruction::decode(0) else {
            panic!()
        };
        assert_eq!(instruction.operand_count(compute.mask), 0);
        compute
            .execute(
                instruction,
                &mut fetch,
                &program,
                RegisterMap::default(),
                &mut memory,
            )
            .unwrap();
        assert_eq!(fetch.pc(), 11);
        assert_eq!(compute.accumulator, 0x30000);

        // WRITE0/WRITE1 latches permit a write-back input operand plus an
        // explicit destination on one instruction; a third destination fails.
        memory.words[0x180] = 0x1200;
        memory.words[0x181] = 0x0300;
        memory.writes.clear();
        program[11..15].copy_from_slice(&[0x6620, 0x8980, 0x8181, 0x8192]);
        let Instruction::Arithmetic(instruction) = Instruction::decode(fetch.word(&program)) else {
            panic!()
        };
        compute
            .execute(
                instruction,
                &mut fetch,
                &program,
                RegisterMap::default(),
                &mut memory,
            )
            .unwrap();
        assert_eq!(compute.accumulator, 0x15000);
        assert_eq!(memory.writes, [(0x180, 0x1500), (0x192, 0x1500)]);

        program[15..19].copy_from_slice(&[0x6620, 0x8980, 0x8981, 0x8192]);
        let Instruction::Arithmetic(instruction) = Instruction::decode(fetch.word(&program)) else {
            panic!()
        };
        assert_eq!(
            compute.execute(
                instruction,
                &mut fetch,
                &program,
                RegisterMap::default(),
                &mut memory,
            ),
            Err("write destinations exceed WRITE0/WRITE1")
        );
    }
}
