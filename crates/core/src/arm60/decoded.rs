// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0
//! Authority: host enhancement for overclock modes only (CLEAN-ROOM.md section 6); not the documented machine.

use super::{condition, nz, shift, Arm60, Cycle, Mode, Prefetch, C, F, FLAGS, N, V};

const CACHE_WORDS: usize = 16 * 1024;
const CONDITIONS: [u16; 16] = {
    let mut masks = [0; 16];
    let mut code = 0;
    while code < 16 {
        let mut flags = 0;
        while flags < 16 {
            if condition(code, flags << 28) {
                masks[code as usize] |= 1 << flags;
            }
            flags += 1;
        }
        code += 1;
    }
    masks
};

#[derive(Clone, Copy)]
enum Operand {
    Immediate(u32, bool),
    Register(u8),
    Shifted(u8, u8, u8),
}

#[derive(Clone, Copy)]
enum Operation {
    Other,
    Branch {
        offset: u32,
        link: bool,
    },
    Transfer {
        rn: u8,
        rd: u8,
        offset: u32,
        pre: bool,
        write_back: bool,
        load: bool,
        byte: bool,
    },
    Block {
        rn: u8,
        list: u16,
        count: u8,
        load: bool,
        write_back: bool,
        up: bool,
        pre: bool,
    },
    Alu {
        opcode: u8,
        rn: u8,
        rd: u8,
        operand: Operand,
        test: bool,
        flags: bool,
    },
}

#[derive(Clone, Copy)]
struct Decoded {
    word: u32,
    condition: u16,
    operation: Operation,
}

impl Decoded {
    /// Decode instructions eligible for execution wholly within fitted linear RAM.
    #[cold]
    fn new(word: u32) -> Self {
        let immediate = word & (1 << 25) != 0;
        let rn = ((word >> 16) & 15) as u8;
        let rd = ((word >> 12) & 15) as u8;
        let rm = (word & 15) as u8;
        let operation = if (word >> 25) & 7 == 5 {
            Operation::Branch {
                offset: 8u32.wrapping_add(((word << 8) as i32 >> 6) as u32),
                link: word & (1 << 24) != 0,
            }
        } else if word & 0x0e00_0000 == 0x0400_0000 && rd != 15 {
            let pre = word & (1 << 24) != 0;
            let write_back = !pre || word & (1 << 21) != 0;
            let offset = word & 0xfff;
            if rn == 15 && write_back {
                Operation::Other
            } else {
                Operation::Transfer {
                    rn,
                    rd,
                    offset: if word & (1 << 23) != 0 {
                        offset
                    } else {
                        offset.wrapping_neg()
                    },
                    pre,
                    write_back,
                    load: word & (1 << 20) != 0,
                    byte: word & (1 << 22) != 0,
                }
            }
        } else if word & 0x0e40_8000 == 0x0800_0000 && rn != 15 && word & 0xffff != 0 {
            let list = word as u16;
            Operation::Block {
                rn,
                list,
                count: list.count_ones() as u8,
                load: word & (1 << 20) != 0,
                write_back: word & (1 << 21) != 0,
                up: word & (1 << 23) != 0,
                pre: word & (1 << 24) != 0,
            }
        } else if word & 0x0c00_0000 == 0
            && word & 0x0190_0000 != 0x0100_0000
            && (immediate || word & 16 == 0 && rm < 13)
            && rn < 13
            && rd < 13
        {
            let kind = (word >> 5) & 3;
            let amount = (word >> 7) & 31;
            let operand = if immediate {
                let rotate = ((word >> 8) & 15) * 2;
                Operand::Immediate((word & 255).rotate_right(rotate), rotate == 0)
            } else if kind == 0 && amount == 0 {
                Operand::Register(rm)
            } else {
                Operand::Shifted(rm, kind as u8, amount as u8)
            };
            let opcode = ((word >> 21) & 15) as u8;
            Operation::Alu {
                opcode,
                rn,
                rd,
                operand,
                test: (8..=11).contains(&opcode),
                flags: word & (1 << 20) != 0,
            }
        } else {
            Operation::Other
        };
        Self {
            word,
            condition: CONDITIONS[(word >> 28) as usize],
            operation,
        }
    }
}

pub(crate) struct Cache(Box<[Decoded; CACHE_WORDS]>);

impl Cache {
    /// Allocate a bounded direct-mapped instruction cache only when overclock is enabled.
    pub(crate) fn new() -> Self {
        Self(
            vec![Decoded::new(0); CACHE_WORDS]
                .into_boxed_slice()
                .try_into()
                .ok()
                .expect("fixed cache capacity"),
        )
    }

    /// Revalidate against the live word at this virtual address. Writes through
    /// any alias or device, remaps, overlay and endianness changes all pass
    /// through this check. Identical words can share the address-independent decode.
    #[inline]
    fn get(&mut self, address: u32, word: u32) -> Decoded {
        let entry = &mut self.0[(address as usize / 4) & (CACHE_WORDS - 1)];
        if entry.word != word {
            *entry = Decoded::new(word);
        }
        *entry
    }
}

/// Fitted linear memory for a batch, with instruction fetches restricted to DRAM.
pub(crate) struct Ram<'a> {
    pub dram: &'a mut [u8],
    pub vram: &'a mut [u8],
    pub vram_base: u32,
    pub vram_attribution: bool,
}

impl Ram<'_> {
    /// Route a whole transfer to one bank, deferring traced VRAM stores.
    #[inline]
    fn transfer(&mut self, address: u32, len: usize, load: bool) -> Option<&mut [u8]> {
        if (address as usize) < self.dram.len() {
            self.dram
                .get_mut(address as usize..(address as usize).wrapping_add(len))
        } else if load || !self.vram_attribution {
            let offset = address.wrapping_sub(self.vram_base) as usize;
            self.vram.get_mut(offset..offset.wrapping_add(len))
        } else {
            None
        }
    }
}

/// Timing carried across the fast and full bus paths at the end of a batch.
pub(crate) struct Timing {
    pub cycles: u32,
    pub tick_debt: u32,
    pub after_internal: bool,
}

impl Arm60 {
    /// Run cached instructions in fitted linear RAM. Device accesses, mode
    /// changes, exceptions and instructions that cross a board boundary use
    /// the full interpreter. Keep the actual prefetched words across writes.
    pub(crate) fn run_decoded<const NO_WAITS: bool>(
        &mut self,
        cache: &mut Cache,
        ram: &mut Ram<'_>,
        budget: u32,
        timing: &mut Timing,
    ) -> (u32, u32) {
        let Some([head, next]) = self.pipeline else {
            return (0, self.pc);
        };
        if head.abort || next.abort || self.cpsr & 31 == Mode::Fiq as u32 {
            return (0, self.pc);
        }

        let big_endian = self.configuration.big_endian;
        let read = |bytes| {
            if big_endian {
                u32::from_be_bytes(bytes)
            } else {
                u32::from_le_bytes(bytes)
            }
        };
        let write = |value: u32| {
            if big_endian {
                value.to_be_bytes()
            } else {
                value.to_le_bytes()
            }
        };
        let mode = self.mode();
        let mut pc = self.pc;
        let mut head = head.data;
        let mut next = next.data;
        let mut instructions = 0;
        let mut last = pc;
        let mut sequential = self.next_fetch == Cycle::Sequential;
        let mut after_internal = timing.after_internal;
        let mut ticks = timing.tick_debt;
        let max_ticks = budget * 2;
        while ticks < max_ticks {
            let fetch = pc.wrapping_add(8);
            let fetch_offset = fetch as usize;
            let Some(prefetch) = ram.dram.get(fetch_offset..fetch_offset.wrapping_add(4)) else {
                break;
            };
            let prefetched = read(prefetch.try_into().unwrap());
            let op = cache.get(pc, head);
            let mut target = pc.wrapping_add(4);
            let mut taken = false;
            let mut is_store = false;
            let mut is_internal = false;
            let mut cost = if NO_WAITS {
                2
            } else {
                ram_ticks(sequential, fetch, after_internal, false)
            };
            if ticks + cost > max_ticks + 1 {
                break;
            }
            if op.condition & (1 << (self.cpsr >> 28)) != 0 {
                match op.operation {
                    Operation::Other => break,
                    Operation::Branch { offset, link } => {
                        target = pc.wrapping_add(offset);
                        let index = target as usize;
                        let Some(refill) = ram.dram.get(index..index.wrapping_add(8)) else {
                            break;
                        };
                        cost += if NO_WAITS {
                            4
                        } else {
                            5 + ram_ticks(true, target.wrapping_add(4), false, false)
                        };
                        if ticks + cost > max_ticks + 1 {
                            break;
                        }
                        if link {
                            self.write_bank(14, mode, pc.wrapping_add(4));
                        }
                        head = read(refill[..4].try_into().unwrap());
                        next = read(refill[4..].try_into().unwrap());
                        taken = true;
                    }
                    Operation::Transfer {
                        rn,
                        rd,
                        offset,
                        pre,
                        write_back,
                        load,
                        byte,
                    } => {
                        cost += if NO_WAITS { 2 } else { 5 };
                        cost += if load { 2 } else { 0 };
                        if ticks + cost > max_ticks + 1 {
                            break;
                        }
                        let address = self.read_bank(rn as usize, mode, fetch);
                        let modified = address.wrapping_add(offset);
                        let address = if pre { modified } else { address } as usize;
                        let aligned = address & !3;
                        if !byte && address != aligned {
                            break;
                        }
                        let Some(word) = ram.transfer(aligned as u32, 4, load) else {
                            break;
                        };
                        let value = if load {
                            if byte {
                                u32::from(word[address & 3])
                            } else {
                                read((&*word).try_into().unwrap())
                            }
                        } else {
                            let source = self.read_bank(rd as usize, mode, 0);
                            if byte {
                                word[address & 3] = source as u8;
                            } else {
                                word.copy_from_slice(&write(source));
                            }
                            0
                        };
                        if write_back {
                            self.write_bank(rn as usize, mode, modified);
                        }
                        if load {
                            self.write_bank(rd as usize, mode, value);
                        }
                        is_store = !load;
                        is_internal = load;
                    }
                    Operation::Block {
                        rn,
                        mut list,
                        count,
                        load,
                        write_back,
                        up,
                        pre,
                    } => {
                        let rn = rn as usize;
                        let count = u32::from(count);
                        let address = self.read_bank(rn, mode, fetch);
                        let len = count * 4;
                        let modified = if up {
                            address.wrapping_add(len)
                        } else {
                            address.wrapping_sub(len)
                        };
                        let start = if up {
                            address.wrapping_add(if pre { 4 } else { 0 })
                        } else {
                            modified.wrapping_add(if pre { 0 } else { 4 })
                        };
                        if start & 3 != 0 {
                            break;
                        }
                        cost += 2 * count + if load { 2 } else { 0 };
                        // The first word is non-sequential. At most one
                        // 256-byte page boundary occurs among later words.
                        if !NO_WAITS {
                            cost += 3;
                            if (start & 255) + len > 256 {
                                cost += 3;
                            }
                        }
                        if ticks + cost > max_ticks + 1 {
                            break;
                        }
                        let Some(words) = ram.transfer(start, len as usize, load) else {
                            break;
                        };
                        for (index, word) in words.chunks_exact_mut(4).enumerate() {
                            let register = list.trailing_zeros() as usize;
                            list &= list - 1;
                            if load {
                                if index == 0 && write_back {
                                    self.write_bank(rn, mode, modified);
                                }
                                self.write_bank(register, mode, read((&*word).try_into().unwrap()));
                            } else {
                                let value = self.read_bank(register, mode, fetch);
                                word.copy_from_slice(&write(value));
                                if index == 0 && write_back {
                                    self.write_bank(rn, mode, modified);
                                }
                            }
                        }
                        is_store = !load;
                        is_internal = load;
                    }
                    Operation::Alu {
                        opcode,
                        rn,
                        rd,
                        operand,
                        test,
                        flags,
                    } => {
                        let carry = self.cpsr & C != 0;
                        let (b, shifter_carry) = match operand {
                            Operand::Immediate(value, keep_carry) => {
                                (value, if keep_carry { carry } else { value & N != 0 })
                            }
                            Operand::Register(rm) => (self.shared[rm as usize], carry),
                            Operand::Shifted(rm, kind, amount) => shift(
                                self.shared[rm as usize],
                                u32::from(kind),
                                u32::from(amount),
                                true,
                                carry,
                            ),
                        };
                        let a = self.shared[rn as usize];
                        let (value, carry_out, overflow) = super::alu(
                            u32::from(opcode),
                            a,
                            b,
                            carry,
                            shifter_carry,
                            self.cpsr & V != 0,
                        );
                        if flags {
                            self.cpsr = (self.cpsr & !FLAGS)
                                | nz(value)
                                | if carry_out { C } else { 0 }
                                | if overflow { V } else { 0 };
                        }
                        if !test {
                            self.shared[rd as usize] = value;
                        }
                    }
                }
            }
            if !taken {
                head = next;
                next = prefetched;
            }
            sequential = !is_store;
            after_internal = is_internal;
            instructions += 1;
            ticks += cost;
            last = pc;
            pc = target;
        }
        if instructions != 0 {
            self.pipeline = Some([
                Prefetch {
                    data: head,
                    abort: false,
                },
                Prefetch {
                    data: next,
                    abort: false,
                },
            ]);
            self.pc = pc;
            self.next_fetch = if sequential {
                Cycle::Sequential
            } else {
                Cycle::NonSequential
            };
            timing.cycles = ticks / 2;
            timing.tick_debt = ticks & 1;
            timing.after_internal = after_internal;
        }
        (instructions, last)
    }

    /// Whether the board's interrupt line could interrupt a decoded instruction.
    pub(crate) fn fiq_unmasked(&self) -> bool {
        self.cpsr & F == 0
    }
}

/// Charge a fitted RAM access using the last cycle and the RAM page boundary.
/// Authority: Opera Hardware Specification (1993-08-18), sections 2.2 and 3.18.
#[inline]
pub(crate) fn ram_ticks(
    sequential: bool,
    address: u32,
    after_internal: bool,
    bus_returned: bool,
) -> u32 {
    if sequential && address & 0xfc != 0 && !bus_returned {
        2
    } else if !sequential && after_internal {
        3
    } else {
        5
    }
}
