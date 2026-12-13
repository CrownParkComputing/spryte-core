// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0

//! Word fetch, field decoding, and operand address resolution.
//! Authority: WO 94/16383, Figs. 2, 7, 9-10, printed pp.6-8, 27, 36-48,
//! Appendix II pp.57-58 (operand order and register mapping).
//!
//! Fig.7B prints bit 15 as 1; pp.27 and 36 and Appendix I identify arithmetic
//! by 0. We follow those mutually consistent descriptions. Reserved control
//! fields remain raw: this decoder does not invent special-opcode bit positions.

use super::DataMemory;

pub const ADDRESS_MASK: u16 = 0x3ff;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Arithmetic {
    pub num_ops: u8,
    pub m2_select: bool,
    pub mux_a: u8,
    pub mux_b: u8,
    pub function: u8,
    pub barrel: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Control {
    pub mode: u8,
    pub flag_select: bool,
    pub flag_mask: u8,
    pub address: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Instruction {
    Arithmetic(Arithmetic),
    Control(Control),
}

impl Arithmetic {
    /// Decode an arithmetic instruction word (bit 15 clear).
    #[inline(always)]
    pub fn decode(word: u16) -> Self {
        Arithmetic {
            num_ops: ((word >> 13) & 3) as u8,
            m2_select: word & 0x1000 != 0,
            mux_a: ((word >> 10) & 3) as u8,
            mux_b: ((word >> 8) & 3) as u8,
            function: ((word >> 4) & 15) as u8,
            barrel: (word & 15) as u8,
        }
    }
}

impl Instruction {
    /// Decode an instruction word; operand words use a separate decoder.
    pub fn decode(word: u16) -> Self {
        if word & 0x8000 == 0 {
            Self::Arithmetic(Arithmetic::decode(word))
        } else {
            Self::Control(Control {
                mode: ((word >> 13) & 3) as u8,
                flag_select: word & 0x1000 != 0,
                flag_mask: ((word >> 10) & 3) as u8,
                address: word & ADDRESS_MASK,
            })
        }
    }
}

/// Program storage is supplied by the caller; its hardware port is 1k words.
/// Default PC/NRC are chosen zero; NRC initialization needs reset evidence.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Fetch {
    pc: u16,
    nrc: u16,
}

impl Fetch {
    pub fn pc(&self) -> u16 {
        self.pc
    }

    pub fn nrc(&self) -> u16 {
        self.nrc
    }

    pub fn jump(&mut self, address: u16) {
        self.pc = address & ADDRESS_MASK;
    }

    /// Latch one word and increment the ten-bit PC, including for operands.
    pub fn word(&mut self, program: &[u16; 1024]) -> u16 {
        self.nrc = program[usize::from(self.pc)];
        self.pc = (self.pc + 1) & ADDRESS_MASK;
        self.nrc
    }

    /// Latch `words` consecutive words at once: the state `word` leaves
    /// after that many calls.
    pub(crate) fn words(&mut self, words: u16, program: &[u16; 1024]) {
        if words != 0 {
            self.pc = (self.pc + words) & ADDRESS_MASK;
            self.nrc = program[usize::from(self.pc.wrapping_sub(1) & ADDRESS_MASK)];
        }
    }
}

/// Power-up RBASE and RMAP are both zero (p.46).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RegisterMap {
    pub base: u8,
    pub map: u8,
}

impl RegisterMap {
    pub fn address(self, register: u8) -> u16 {
        let x = register & 4 != 0;
        let y = register & 8 != 0;
        let twiddle = match self.map & 7 {
            0..=3 => x,
            4 => y,
            5 => !y,
            6 => x & y,
            _ => x | y,
        };
        (u16::from(register & 8) << 6)
            | (u16::from(twiddle) << 8)
            | (u16::from(self.base & 0x3e) << 2)
            | u16::from((register ^ ((self.base & 1) << 2)) & 7)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operand {
    Immediate(u16),
    Address {
        address: u16,
        indirect: bool,
        write_back: bool,
    },
    Register {
        number: u8,
        indirect: bool,
        write_back: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoadedOperand {
    pub value: u16,
    /// Final address, after indirection; absent for immediate data.
    pub address: Option<u16>,
    pub write_back: bool,
}

impl Operand {
    /// Resolve a destination without reading its contents (Appendix II p.61).
    #[inline(always)]
    pub fn destination(
        self,
        map: RegisterMap,
        memory: &mut impl DataMemory,
    ) -> Result<u16, &'static str> {
        let (address, indirect) = match self {
            Self::Immediate(_) => return Err("immediate write address"),
            Self::Address {
                address, indirect, ..
            } => (address & ADDRESS_MASK, indirect),
            Self::Register {
                number, indirect, ..
            } => (map.address(number), indirect),
        };
        Ok(if indirect {
            memory.read(address) & ADDRESS_MASK
        } else {
            address
        })
    }

    #[inline(always)]
    pub fn load(self, map: RegisterMap, memory: &mut impl DataMemory) -> LoadedOperand {
        let (mut address, indirect, write_back) = match self {
            Self::Immediate(value) => {
                return LoadedOperand {
                    value,
                    address: None,
                    write_back: false,
                };
            }
            Self::Address {
                address,
                indirect,
                write_back,
            } => (address & ADDRESS_MASK, indirect, write_back),
            Self::Register {
                number,
                indirect,
                write_back,
            } => (map.address(number), indirect, write_back),
        };
        if indirect {
            address = memory.read(address) & ADDRESS_MASK;
        }
        LoadedOperand {
            value: memory.read(address),
            address: Some(address),
            write_back,
        }
    }
}

/// One to three decoded operands, without a heap allocation: a word carries
/// at most three register operands, so the storage is inline. It indexes,
/// iterates and compares like the `Vec` it replaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Operands {
    list: [Operand; 3],
    len: usize,
}

impl Operands {
    fn one(operand: Operand) -> Self {
        Self {
            list: [operand, Operand::Immediate(0), Operand::Immediate(0)],
            len: 1,
        }
    }
}

impl std::ops::Deref for Operands {
    type Target = [Operand];
    fn deref(&self) -> &[Operand] {
        &self.list[..self.len]
    }
}

impl IntoIterator for Operands {
    type Item = Operand;
    type IntoIter = std::iter::Take<std::array::IntoIter<Operand, 3>>;
    fn into_iter(self) -> Self::IntoIter {
        self.list.into_iter().take(self.len)
    }
}

impl PartialEq<Vec<Operand>> for Operands {
    fn eq(&self, other: &Vec<Operand>) -> bool {
        self.as_ref() == other.as_slice()
    }
}

/// A packed operand word, in load order (R3, R2, R1 or R2, R1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OperandGroup {
    pub operands: Operands,
}

impl OperandGroup {
    /// Format E NUM_RGS=1 means two registers (Appendix II, p.58).
    /// Two WB bits are illegal (p.45); reject rather than choose a winner.
    pub fn decode(word: u16) -> Result<Self, &'static str> {
        let register = |shift: u8, write_back| Operand::Register {
            number: ((word >> shift) & 15u16) as u8,
            indirect: word & (1u16 << (shift + 4)) != 0,
            write_back,
        };
        let operands = if word & 0x8000 == 0 {
            Operands {
                list: [register(10, false), register(5, false), register(0, false)],
                len: 3,
            }
        } else if word & 0xc000 == 0xc000 {
            let value = if word & 0x2000 != 0 {
                (word & 0x1fff) << 3
            } else {
                (((word & 0x1fff) << 3) as i16 >> 3) as u16
            };
            Operands::one(Operand::Immediate(value))
        } else if word & 0x2000 == 0 {
            Operands::one(Operand::Address {
                address: word & ADDRESS_MASK,
                indirect: word & 0x400 != 0,
                write_back: word & 0x800 != 0,
            })
        } else {
            if word & 0x1800 == 0x1800 {
                return Err("multiple write-back operands");
            }
            let mut registers = Operands::one(register(0, word & 0x800 != 0));
            if word & 0x400 != 0 {
                // Printed order is R2 then R1: a two-register group lists the
                // shift-5 register first, so rebuild it in front.
                registers.list[1] = registers.list[0];
                registers.list[0] = register(5, word & 0x1000 != 0);
                registers.len = 2;
            }
            registers
        };
        Ok(Self { operands })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fetches_words_and_decodes_published_formats() {
        let mut program = [0; 1024];
        program[1023] = 0x7658;
        program[0] = 0xbe55;
        let mut fetch = Fetch::default();
        fetch.jump(1023);
        assert_eq!(fetch.word(&program), 0x7658);
        assert_eq!(fetch.nrc(), 0x7658);
        assert_eq!(fetch.pc(), 0);
        assert_eq!(
            Instruction::decode(fetch.nrc()),
            Instruction::Arithmetic(Arithmetic {
                num_ops: 3,
                m2_select: true,
                mux_a: 1,
                mux_b: 2,
                function: 5,
                barrel: 8,
            })
        );
        assert_eq!(
            Instruction::decode(fetch.word(&program)),
            Instruction::Control(Control {
                mode: 1,
                flag_select: true,
                flag_mask: 3,
                address: 0x255,
            })
        );
        assert_eq!(fetch.pc(), 1);
        assert_eq!(
            OperandGroup::decode(0xdfff).unwrap().operands,
            vec![Operand::Immediate(0xffff)]
        );
        assert_eq!(
            OperandGroup::decode(0xe123).unwrap().operands,
            vec![Operand::Immediate(0x918)]
        );
        assert_eq!(
            OperandGroup::decode(0x9d23).unwrap().operands,
            vec![Operand::Address {
                address: 0x123,
                indirect: true,
                write_back: true,
            }]
        );
        assert_eq!(
            OperandGroup::decode(0xb64f).unwrap().operands,
            vec![
                Operand::Register {
                    number: 2,
                    indirect: true,
                    write_back: true
                },
                Operand::Register {
                    number: 15,
                    indirect: false,
                    write_back: false
                },
            ]
        );
        assert_eq!(
            OperandGroup::decode(0xa81f).unwrap().operands,
            vec![Operand::Register {
                number: 15,
                indirect: true,
                write_back: true
            },]
        );
        assert_eq!(
            OperandGroup::decode(0x5543).unwrap().operands,
            vec![
                Operand::Register {
                    number: 5,
                    indirect: true,
                    write_back: false
                },
                Operand::Register {
                    number: 10,
                    indirect: false,
                    write_back: false
                },
                Operand::Register {
                    number: 3,
                    indirect: false,
                    write_back: false
                },
            ]
        );
        assert!(OperandGroup::decode(0xbc00).is_err());
        let expected = [
            0, 1, 2, 3, 0x104, 0x105, 0x106, 0x107, 0x200, 0x201, 0x202, 0x203, 0x304, 0x305,
            0x306, 0x307,
        ];
        for (register, address) in expected.into_iter().enumerate() {
            assert_eq!(RegisterMap::default().address(register as u8), address);
        }
        // Fig.10's counts, independently of address-bit construction.
        for (map, expected) in [
            [4, 8, 4],
            [4, 8, 4],
            [4, 8, 4],
            [4, 8, 4],
            [8, 0, 8],
            [0, 16, 0],
            [8, 4, 4],
            [4, 4, 8],
        ]
        .into_iter()
        .enumerate()
        {
            for base in 0..64 {
                let mut counts = [0; 3];
                for register in 0..16 {
                    let address = RegisterMap {
                        map: map as u8,
                        base,
                    }
                    .address(register);
                    counts[match address >> 8 {
                        0 => 0,
                        1 | 2 => 1,
                        _ => 2,
                    }] += 1;
                    assert_eq!((address >> 3) & 31, u16::from(base >> 1));
                    assert_eq!(address & 4, u16::from((register ^ ((base & 1) << 2)) & 4));
                }
                assert_eq!(counts, expected);
            }
        }
    }
}
