// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0
use retro3do_core::{
    clio::Revision,
    machine::{Device as _, Machine, Timing},
    memory::MemoryMap,
    profile::Profile,
};

fn main() {
    let image = std::fs::read(format!(
        "{}/bios/panafz1.bin",
        std::env::var("RETRO3DO_LIBRARY").expect("set RETRO3DO_LIBRARY to the library directory")
    ))
    .unwrap();
    let mut machine = Machine::new(
        Profile::Original,
        Revision::Red,
        0x0102_0000,
        MemoryMap::default(),
    );
    machine.cpu.configuration.big_endian = true;
    machine.set_timing(Timing {
        timer_period: None,
        video: None,
    });
    machine.enable_picture();
    machine.boot(&image).unwrap();
    let mut trace = Vec::new();
    while machine.cycles() < 6_413_000 && machine.stopped().is_none() {
        let pc = machine.cpu.instruction_address();
        let _ = machine.step().unwrap();
        if machine.cycles() >= 6_411_880
            && machine.cycles() <= 6_412_720
            && !(0x158c8..=0x15f1c).contains(&pc)
        {
            trace.push((
                machine.cycles(),
                pc,
                machine.cpu.register(0),
                machine.cpu.register(1),
                machine.cpu.register(2),
                machine.cpu.register(3),
                machine.cpu.register(4),
                machine.cpu.cpsr(),
            ));
        }
    }
    for (c, pc, r0, r1, r2, r3, r4, cpsr) in trace {
        let w = u32::from_be_bytes(machine.read(pc, 4).try_into().unwrap());
        println!(
            "cyc={} {:08x}: {:08x} | r0={:08x} r1={:08x} r2={:08x} r3={:08x} r4={:08x} cpsr={:08x}",
            c, pc, w, r0, r1, r2, r3, r4, cpsr
        );
    }
}
