// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0
//! Project-owned ROM image and standalone instruction/transaction checks.
//! Authority: Brief 022, rom.build; SDK hardware_addrs.h, ROM_ADDR.

pub const ROM_ADDR: u32 = 0x0300_0000;
pub const IMAGE: &[u8; 65536] = include_bytes!("../../../rom/rom.bin");

/// The bundled Crown Park Computing demonstration: a static screen, a movable
/// marker and A/B/C colour changes, with no BIOS and no disc. Authored bytes
/// only; the machine zero-fills the rest of the ROM aperture.
pub const DEMO: &[u8] = include_bytes!("../../../rom/demo/retro3do-demo.bin");

// Project diagnostic ABI from rom/rom.s, not hardware-defined addresses/values.
pub const RESULT: u32 = 0x0000_1000;
pub const MAGIC: u32 = 0x524f_4d21;
pub const PASS: u32 = 0x5041_5353;
pub const FAIL: u32 = 0x4641_494c;
pub const VDL: u32 = 0x0020_0800;

#[cfg(test)]
mod tests {
    use super::{FAIL, IMAGE, MAGIC, PASS, RESULT, ROM_ADDR, VDL};
    use std::{collections::BTreeMap, path::Path, process::Command};

    const CLIO: u32 = 0x0340_0000;
    const MADAM: u32 = 0x0330_0000;
    const FRAME: u32 = 0x0021_0000;
    const SOURCE: u32 = 0x0020_1000;

    #[derive(Default, Clone, Copy)]
    struct Faults {
        memory: bool,
        endian: bool,
        timer: bool,
        ack: bool,
        raster: bool,
        dsp: bool,
        pad: bool,
        final_raster: bool,
    }

    struct Fixture {
        ram: Vec<u8>,
        regs: BTreeMap<u32, u32>,
        overlay: bool,
        faults: Faults,
        writes: Vec<(u32, u32)>,
        phases: Vec<u32>,
        samples: Vec<i16>,
        renders: usize,
        safe: u32,
    }

    impl Fixture {
        // Reset/restart timing is deliberately supplied by this fixture, not
        // claimed measured. No existing CPU, raster, DSP or PBUS code is used.
        fn new(faults: Faults, green: bool) -> Self {
            //! Authority: SDK hardware_addrs.h; Hardware Addresses 2.1,2.4.
            Self {
                ram: vec![0; 0x0030_0000],
                regs: BTreeMap::from([
                    (MADAM, if green { 0x0102_0000 } else { 0x0101_0000 }),
                    (CLIO, if green { 0x0202_0000 } else { 0x0201_0000 }),
                ]),
                overlay: true,
                faults,
                writes: Vec::new(),
                phases: Vec::new(),
                samples: Vec::new(),
                renders: 0,
                safe: 0,
            }
        }

        fn byte(&self, address: u32) -> u8 {
            //! Authority: Opera Specification 2.3.0.0,6.1.2.
            if address >= ROM_ADDR && address < ROM_ADDR + IMAGE.len() as u32 {
                IMAGE[(address - ROM_ADDR) as usize]
            } else if self.overlay && address < IMAGE.len() as u32 {
                IMAGE[address as usize]
            } else {
                let byte = self.ram[address as usize];
                if self.faults.endian && address == RESULT + 4 {
                    byte ^ 1
                } else {
                    byte
                }
            }
        }

        fn word(&self, address: u32) -> u32 {
            //! Authority: Opera Specification 2.3.0.0; ARM60 datasheet 4.7.
            u32::from_be_bytes(std::array::from_fn(|i| self.byte(address + i as u32)))
        }

        fn read(&mut self, address: u32) -> u32 {
            //! Authority: Hardware Addresses 2.1 pp.12,17; 2.4 pp.22,27,33-34.
            assert_eq!(address & 3, 0, "unaligned ROM access {address:08x}");
            if address < 0x0030_0000 || (ROM_ADDR..ROM_ADDR + 65536).contains(&address) {
                if self.faults.memory && address == RESULT + 4 {
                    return 0;
                }
                // Word accesses remain correct in the byte-lane fault case.
                if self.faults.endian && address == RESULT + 4 {
                    return u32::from_be_bytes(
                        self.ram[address as usize..address as usize + 4]
                            .try_into()
                            .unwrap(),
                    );
                }
                return self.word(address);
            }
            if address == CLIO + 0x34 {
                let line = self.regs.entry(address).or_default();
                *line = (*line + 1) & 0xfff;
                // The passage defines count/F0, not the other driven data bits.
                return *line | 0xa5a5_0000;
            }
            if address == CLIO + 0x3800 {
                if !self.faults.dsp {
                    self.dsp_frame();
                }
                return *self.regs.get(&address).unwrap_or(&0);
            }
            if address == CLIO + 0x204 {
                return *self.regs.get(&(CLIO + 0x200)).unwrap_or(&0);
            }
            if address == CLIO + 0x4c {
                return *self.regs.get(&(CLIO + 0x48)).unwrap_or(&0);
            }
            if address == MADAM + 0x28 {
                return 0; // Fixture completes each cel synchronously.
            }
            if self.faults.timer && address == CLIO + 0x17c {
                return 0; // Fault in timer 15's backup, not the first timer.
            }
            match address {
                MADAM | CLIO => self.regs[&address],
                a if a == MADAM + 8 || a == MADAM + 0x574 => *self.regs.get(&a).unwrap_or(&0),
                a if (CLIO + 0x100..=CLIO + 0x17c).contains(&a)
                    || a == CLIO + 0x200
                    || a == CLIO + 0x48
                    || a == CLIO + 0x17d0 =>
                {
                    *self.regs.get(&a).unwrap_or(&0)
                }
                _ => panic!("unexpected/undefined MMIO read {address:08x}"),
            }
        }

        fn write(&mut self, address: u32, value: u32) {
            //! Authority: Opera Specification 6.1.2; Hardware Addresses 2.1,2.3,2.4.
            assert_eq!(address & 3, 0, "unaligned store {address:08x}");
            if address == 0 && self.overlay {
                self.overlay = false;
            }
            if address < 0x0030_0000 {
                self.ram[address as usize..address as usize + 4]
                    .copy_from_slice(&value.to_be_bytes());
                if address == RESULT + 28 && value != 0 {
                    self.phases.push(value);
                }
                return;
            }
            self.writes.push((address, value));
            match address {
                MADAM => self.safe = value, // Safe write never changes MADAMREV.
                a if a == CLIO + 0x204 || a == CLIO + 0x20c || a == CLIO + 0x4c => {
                    *self.regs.entry(a - 4).or_default() &= !value;
                }
                a if a == CLIO + 0x200 || a == CLIO + 0x208 || a == CLIO + 0x48 => {
                    *self.regs.entry(a).or_default() |= value;
                }
                a if a == CLIO + 0x17d0 => {
                    self.regs.insert(a, (value & 0xffff) | 0x80000);
                }
                a if a == CLIO + 0x17d4 => {
                    if !self.faults.ack {
                        *self.regs.entry(a - 4).or_default() |= 0x20000;
                    }
                }
                a if a == MADAM + 0x100 => self.render(),
                a if a == MADAM + 0x574 => {
                    assert_eq!(value, 59 << 2);
                    self.regs.insert(a, value);
                    if !self.faults.pad {
                        let input = self.regs[&(MADAM + 0x570)];
                        let output = self.regs[&(MADAM + 0x578)];
                        for offset in (0..240).step_by(4) {
                            assert_eq!(self.word(output + offset), 0);
                        }
                        self.write(input, 0xdead_beef); // Documented first garbage word.
                        self.write(input + 4, 0x1234_5678);
                        self.regs.insert(a, 0x00ff_fffc); // 22-bit underflow, bits 23:2.
                    }
                }
                // No other register is synthesized. Unused accesses fail the test.
                0x0320_6000 | 0x0320_6800 => {}
                a if a == MADAM + 4
                    || a == MADAM + 8
                    || a == MADAM + 0x104
                    || a == MADAM + 0x110
                    || (MADAM + 0x130..=MADAM + 0x13c).contains(&a)
                    || a == MADAM + 0x570
                    || a == MADAM + 0x578
                    || a == MADAM + 0x584
                    || a == MADAM + 0x5a4
                    || a == CLIO + 0x24
                    || a == CLIO + 0x2c
                    || a == CLIO + 0x80
                    || a == CLIO + 0x84
                    || (CLIO + 0x100..=CLIO + 0x17c).contains(&a)
                    || a == CLIO + 0x17e8
                    || a == CLIO + 0x17fc
                    || (CLIO + 0x1800..CLIO + 0x1818).contains(&a)
                    || a == CLIO + 0x3000 =>
                {
                    self.regs.insert(a, value);
                }
                _ => panic!("unexpected MMIO write {address:08x}={value:08x}"),
            }
        }

        // Oracle for this untransformed cel only; no timing/raster core dependency.
        fn render(&mut self) {
            //! Authority: WO 94/10644 7.0 Tables 1.0-1.6; WO 94/10643 Basic Mode.
            self.renders += 1;
            if self.faults.raster || (self.faults.final_raster && self.renders == 2) {
                return;
            }
            let ccb = self.regs[&(MADAM + 0x5a4)];
            let words: Vec<_> = (0..15).map(|i| self.word(ccb + 4 * i)).collect();
            assert_eq!(words[0], 0x7f66_0030);
            assert_eq!(&words[1..6], &[0, SOURCE, 0, 0, 0]);
            assert_eq!(&words[6..12], &[1 << 20, 0, 0, 1 << 16, 0, 0]);
            assert_eq!(words[12], 0x1f00_1f00);
            assert_eq!((words[13] >> 6) & 1023, 63);
            assert_eq!(words[13] & 31, 0x16);
            assert_eq!(words[14], (158 << 16) | 0x1000 | 319);
            assert_eq!(self.regs[&(MADAM + 0x130)], 0x1414);
            assert_eq!(self.regs[&(MADAM + 0x134)], 0x00ef_013f);
            assert_eq!(self.regs[&(MADAM + 0x13c)], FRAME);
            for y in 0..64 {
                for x in 0..320 {
                    let src = (SOURCE + (y * 320 + x) * 2) as usize;
                    let dst = (FRAME + (y / 2) * 1280 + x * 4 + (y % 2) * 2) as usize;
                    let pixel: [u8; 2] = self.ram[src..src + 2].try_into().unwrap();
                    self.ram[dst..dst + 2].copy_from_slice(&pixel);
                }
            }
        }

        // Execute the uploaded MOVE/operand/JUMP stream. One frame is supplied
        // per Quick-Out poll, a test scheduling seam rather than hardware timing.
        fn dsp_frame(&mut self) {
            //! Authority: WO 94/16383 Fig.7, pp.16-17,29,34,41, Appendix I p.52.
            if self.regs.get(&(CLIO + 0x24)).copied().unwrap_or(0) & 0x8000_0000 == 0 {
                return;
            }
            let mut outputs = BTreeMap::new();
            let mut pc = 0;
            loop {
                let packed = self.regs[&(CLIO + 0x1800 + (pc / 2) * 4)];
                let instruction = (packed >> (if pc % 2 == 0 { 16 } else { 0 })) as u16;
                assert_eq!(instruction & 0xe000, 0x8000); // Control, mode 00.
                pc += 1;
                match (instruction >> 10) & 31 {
                    6 => {
                        let pair = self.regs[&(CLIO + 0x1800 + (pc / 2) * 4)];
                        let operand = (pair >> (if pc % 2 == 0 { 16 } else { 0 })) as u16;
                        pc += 1;
                        let value = if operand & 0xc000 == 0xc000 {
                            assert_ne!(operand & 0x2000, 0);
                            operand << 3
                        } else {
                            match operand {
                                0x8000 => (self.regs[&(CLIO + 0x3000)] >> 16) as u16,
                                0x8100 => outputs[&0x100], // Direct latched IRAM sample.
                                _ => panic!("unexpected DSP operand {operand:04x}"),
                            }
                        };
                        outputs.insert(instruction & 1023, value);
                    }
                    1 => {
                        assert_eq!(instruction & 1023, 10);
                        break;
                    }
                    _ => panic!("unexpected DSP instruction {instruction:04x}"),
                }
            }
            assert_eq!(outputs[&0x3eb], 0x8000);
            assert_eq!(outputs[&0x3fe], outputs[&0x3ff]);
            assert_eq!(outputs[&0x300], outputs[&0x3fe]);
            self.samples.push(outputs[&0x3fe] as i16);
            self.regs
                .insert(CLIO + 0x3800, u32::from(outputs[&0x300]) << 16);
        }
    }

    // Deliberately small ARMv3 executor for the ROM's instruction subset. This
    // tests the assembled artifact, including branches, byte lanes and addresses;
    // it is not linked to or imported from the project's ARM implementation.
    struct Arm {
        r: [u32; 16],
        z: bool,
        n: bool,
        c: bool,
        v: bool,
        bus: Fixture,
    }

    impl Arm {
        fn new(faults: Faults, green: bool) -> Self {
            //! Authority: ARM60 datasheet (Zarlink), 3.4.6 (reset vector).
            Self {
                r: [0; 16],
                z: false,
                n: false,
                c: false,
                v: false,
                bus: Fixture::new(faults, green),
            }
        }

        fn condition(&self, code: u32) -> bool {
            //! Authority: ARM60 datasheet (Zarlink), 4.2.
            match code {
                0 => self.z,
                1 => !self.z,
                2 => self.c,
                3 => !self.c,
                14 => true,
                _ => panic!("condition outside ROM subset {code}"),
            }
        }

        fn reg(&self, index: u32) -> u32 {
            //! Authority: ARM60 datasheet (Zarlink), 4.4 (register R15=PC+8).
            self.r[index as usize].wrapping_add(if index == 15 { 8 } else { 0 })
        }

        fn step(&mut self) {
            //! Authority: ARM60 datasheet (Zarlink), 4.3-4.5,4.7-4.8.
            let pc = self.r[15];
            let instruction = self.bus.read(pc);
            let mut next = pc.wrapping_add(4);
            if !self.condition(instruction >> 28) {
                self.r[15] = next;
                return;
            }
            let rn = (instruction >> 16) & 15;
            let rd = ((instruction >> 12) & 15) as usize;
            match (instruction >> 25) & 7 {
                5 => {
                    if instruction & (1 << 24) != 0 {
                        self.r[14] = next;
                    }
                    let offset = ((instruction << 8) as i32 >> 6) as u32;
                    next = pc.wrapping_add(8).wrapping_add(offset);
                }
                4 => {
                    let list = instruction & 0xffff;
                    let count = list.count_ones() * 4;
                    let base = self.reg(rn);
                    let up = instruction & (1 << 23) != 0;
                    let before = instruction & (1 << 24) != 0;
                    assert_eq!(up, !before); // Only STM decrement-before/LDM increment-after.
                    let mut address = if up { base } else { base - count };
                    for index in 0..16 {
                        if list & (1 << index) != 0 {
                            if instruction & (1 << 20) != 0 {
                                let value = self.bus.read(address);
                                if index == 15 {
                                    next = value;
                                } else {
                                    self.r[index] = value;
                                }
                            } else {
                                self.bus.write(address, self.r[index]);
                            }
                            address += 4;
                        }
                    }
                    assert_ne!(instruction & (1 << 21), 0);
                    self.r[rn as usize] = if up { base + count } else { base - count };
                }
                2 | 3 => {
                    let base = self.reg(rn);
                    let offset = if instruction & (1 << 25) == 0 {
                        instruction & 0xfff
                    } else {
                        assert_eq!(instruction & 0xff0, 0);
                        self.reg(instruction & 15)
                    };
                    let adjusted = if instruction & (1 << 23) != 0 {
                        base.wrapping_add(offset)
                    } else {
                        base.wrapping_sub(offset)
                    };
                    let pre = instruction & (1 << 24) != 0;
                    let address = if pre { adjusted } else { base };
                    let byte = instruction & (1 << 22) != 0;
                    if instruction & (1 << 20) != 0 {
                        let value = if byte {
                            u32::from(self.bus.byte(address))
                        } else {
                            self.bus.read(address)
                        };
                        if rd == 15 {
                            next = value;
                        } else {
                            self.r[rd] = value;
                        }
                    } else if byte {
                        self.bus.ram[address as usize] = self.r[rd] as u8;
                    } else {
                        self.bus.write(address, self.r[rd]);
                    }
                    if !pre || instruction & (1 << 21) != 0 {
                        self.r[rn as usize] = adjusted;
                    }
                }
                0 | 1 => {
                    if instruction == 0xe10f_0000 {
                        // Reset CPSR, with no interrupts supplied by this fixture.
                        self.r[0] = 0xd3;
                        self.r[15] = next;
                        return;
                    }
                    if instruction == 0xe129_f000 {
                        // ARM60 4.5 Fig.15: register form writes flags/control.
                        assert_eq!(self.reg(0), 0xd3);
                        // Specified supervisor/IRQ/FIQ mask; no IRQs supplied.
                        self.r[15] = next;
                        return;
                    }
                    let operand = if instruction & (1 << 25) != 0 {
                        (instruction & 255).rotate_right(((instruction >> 8) & 15) * 2)
                    } else {
                        assert_eq!(instruction & (1 << 4), 0);
                        let value = self.reg(instruction & 15);
                        let shift = (instruction >> 7) & 31;
                        match (instruction >> 5) & 3 {
                            0 => value << shift,
                            1 => {
                                if shift == 0 {
                                    0
                                } else {
                                    value >> shift
                                }
                            }
                            _ => panic!("shift outside ROM subset"),
                        }
                    };
                    let lhs = self.reg(rn);
                    let opcode = (instruction >> 21) & 15;
                    let value = match opcode {
                        0 => lhs & operand,
                        2 | 10 => lhs.wrapping_sub(operand),
                        3 => operand.wrapping_sub(lhs),
                        4 => lhs.wrapping_add(operand),
                        8 => lhs & operand,
                        12 => lhs | operand,
                        13 => operand,
                        14 => lhs & !operand,
                        15 => !operand,
                        _ => panic!("opcode outside ROM subset {instruction:08x} at {pc:08x}"),
                    };
                    if instruction & (1 << 20) != 0 {
                        self.z = value == 0;
                        self.n = value >> 31 != 0;
                        if opcode == 2 || opcode == 10 {
                            self.c = lhs >= operand;
                            self.v = ((lhs ^ operand) & (lhs ^ value)) >> 31 != 0;
                        }
                    }
                    if opcode != 8 && opcode != 10 {
                        if rd == 15 {
                            next = value;
                        } else {
                            self.r[rd] = value;
                        }
                    }
                }
                _ => panic!("non-ARMv3 ROM instruction {instruction:08x} at {pc:08x}"),
            }
            self.r[15] = next;
        }

        fn run(&mut self) {
            //! Authority: Brief 022, result publication and loud failure.
            for _ in 0..40_000_000 {
                self.step();
                if self.bus.word(RESULT) == PASS
                    || self.bus.word(RESULT) == FAIL
                    || self.bus.safe & 0xffff_0000 == 0xbad0_0000
                {
                    return;
                }
            }
            panic!("ROM did not terminate at {:08x}", self.r[15]);
        }
    }

    #[test]
    fn builds_a_reproducible_big_endian_rom_at_rom_addr() {
        //! Authority: Brief 022, rom.build; SDK hardware_addrs.h; ARM60 3.4.6,4.7.
        let script = option_env!("CARGO_MANIFEST_DIR").map_or_else(
            || Path::new("rom/build.sh").to_path_buf(),
            |manifest| Path::new(manifest).join("../../rom/build.sh"),
        );
        let output = Command::new("bash")
            .arg(script)
            .arg("--check")
            .output()
            .unwrap();
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let word = |offset| u32::from_be_bytes(IMAGE[offset..offset + 4].try_into().unwrap());
        assert_eq!(word(0), 0xe59f_f018); // ARM LDR PC,[PC,#24], not Thumb.
        assert_eq!(word(0x40), 0x524f_4d31);
        assert_eq!(word(0x44), 0x0300_0000);
        assert_eq!(ROM_ADDR, 0x0300_0000);
        assert_eq!(word(0x48), 0x1000);
        assert_eq!(word(0x4c), MAGIC);
        assert_eq!(word(0x50), VDL);
        let entry = (word(0x20) - ROM_ADDR) as usize;
        assert_eq!(word(entry), 0xe10f_0000); // MRS R0,CPSR; preserve reserved bits.
        assert_eq!(word(entry + 12), 0xe129_f000); // ARM60 full-register MSR.
        assert_eq!(word(0x64), 24); // Twelve sixteen-bit DSP words.
        assert!((ROM_ADDR..ROM_ADDR + 65536).contains(&word(0x20)));
        // Every exception vector loads the absolute handler, including overlay.
        for offset in (4..32).step_by(4) {
            let instruction = word(offset);
            assert_eq!(instruction >> 12, 0xe59ff);
            assert_eq!(offset + 8 + (instruction & 0xfff) as usize, 0x24);
        }
    }

    #[test]
    fn self_test_obeys_documented_register_and_list_formats() {
        //! Authority: Hardware Addresses 2.1 pp.12-13,17; 2.4 pp.22,24,27,33-34;
        //! WO 94/10644 7.0; WO 94/16383 Fig.7,pp.16-17; Opera Spec 3.18-3.19.
        for green in [false, true] {
            let mut arm = Arm::new(Faults::default(), green);
            arm.run();
            let bus = &arm.bus;
            assert_eq!(bus.word(RESULT), PASS);
            assert_eq!(bus.word(RESULT + 4), 0x524f_4d21);
            assert_eq!(bus.word(RESULT + 8), 0);
            assert_eq!(bus.word(RESULT + 12), 31);
            assert_eq!(bus.word(RESULT + 24), 0x1234_5678); // First garbage word skipped.
            assert_eq!(bus.phases, [1, 2, 3, 4, 5, 6]);
            assert_eq!(bus.renders, 2);
            let vdl = bus.regs[&(MADAM + 0x584)];
            let control = bus.word(vdl);
            assert_eq!(control >> 27, 0); // Reserved bits zero.
            assert_eq!(control & 511, 239); // Additional lines: full 240-line screen.
            assert_eq!((control >> 9) & 63, 34);
            assert_eq!(control & 0x0021_8000, 0x0021_8000);
            assert_eq!(bus.word(vdl + 4), FRAME);
            assert_eq!(bus.word(vdl + 8), FRAME);
            assert_eq!(bus.word(vdl + 12), vdl);
            assert_eq!(vdl / 2048, (vdl + 38 * 4 - 1) / 2048);
            for pen in 0..32 {
                let value = (pen << 3) | (pen >> 2);
                assert_eq!(
                    bus.word(vdl + 16 + pen * 4),
                    (pen << 24) | (value * 0x010101)
                );
            }
            assert_eq!(bus.word(vdl + 144), 0xc000_0020); // No interpolation.
            assert_eq!(bus.word(vdl + 148), 0xe000_0000);
            assert_eq!(bus.word(FRAME), 0x00e0_00e0); // Raster witness, paired scanlines.
            assert_eq!(&bus.ram[0x1040..0x104d], b"PAD 12345678\0");
            // PASS glyph P, top row 11110, first pixel actually reached FRAME.
            assert_eq!(
                &bus.ram[(FRAME + 10 * 1280 + 8 * 4) as usize..][..2],
                &[0x7f, 0xff]
            );
            assert!(bus.samples.contains(&4096));
            assert!(bus.samples.contains(&-4096));
            assert_eq!(bus.samples.last(), Some(&0));
            assert_eq!(bus.regs[&(CLIO + 0x24)], 0);
            assert_eq!(bus.regs[&(MADAM + 8)] & 0xe000, 0xe000);
            assert_eq!(bus.safe, PASS);
            // The state remains published and the watchdog is serviced at halt.
            let before = bus.ram[0x1000..0x1080].to_vec();
            for _ in 0..24 {
                arm.step();
            }
            assert_eq!(&arm.bus.ram[0x1000..0x1080], before);
            assert!(arm.bus.writes.contains(&(CLIO + 0x2c, 11)));
            // Exception vectors remain executable in DRAM after overlay removal.
            arm.r[15] = 4;
            for _ in 0..8 {
                arm.step();
            }
            assert_eq!(arm.bus.safe, 0xbad0_e000);
        }
    }

    #[test]
    fn bad_dram_or_byte_lanes_fail_loudly_before_peripheral_tests() {
        //! Authority: Brief 022 step 1; Opera Specification 2.3.0.0,6.1.2.
        for faults in [
            Faults {
                memory: true,
                ..Faults::default()
            },
            Faults {
                endian: true,
                ..Faults::default()
            },
        ] {
            let mut arm = Arm::new(faults, false);
            arm.run();
            assert_eq!(arm.bus.word(RESULT), FAIL);
            assert_eq!(arm.bus.word(RESULT + 8), 1);
            for _ in 0..8 {
                arm.step();
            }
            assert_eq!(arm.bus.safe, 0xbad0_0001);
            assert_eq!(arm.bus.phases, [1]);
            assert!(!arm.bus.writes.iter().any(|(a, _)| *a == MADAM + 0x100));
        }
    }

    #[test]
    fn failures_are_reported_without_suppressing_later_checks() {
        //! Authority: Brief 022 step 6; Hardware Addresses 2.4 p.33 (SEMAACK),p.27.
        for (faults, expected) in [
            (
                Faults {
                    timer: true,
                    ..Faults::default()
                },
                2,
            ),
            (
                Faults {
                    ack: true,
                    ..Faults::default()
                },
                2,
            ),
            (
                Faults {
                    raster: true,
                    ..Faults::default()
                },
                4,
            ),
            (
                Faults {
                    dsp: true,
                    ..Faults::default()
                },
                8,
            ),
            (
                Faults {
                    pad: true,
                    ..Faults::default()
                },
                16,
            ),
            (
                Faults {
                    final_raster: true,
                    ..Faults::default()
                },
                4,
            ),
        ] {
            let mut arm = Arm::new(faults, false);
            arm.run();
            assert_eq!(arm.bus.word(RESULT), FAIL, "failure bit {expected}");
            assert_eq!(arm.bus.word(RESULT + 8), expected);
            assert_eq!(arm.bus.word(RESULT + 12), 31 & !expected);
            assert_eq!(arm.bus.phases, [1, 2, 3, 4, 5, 6]);
            assert_eq!(arm.bus.safe, FAIL);
        }
    }
}
