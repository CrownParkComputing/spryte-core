// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0

use retro3do_core::clio::{offsets, Revision};
use retro3do_core::machine::{Device, Machine};
use retro3do_core::memory::{MemoryMap, CLIO_ADDR, MADAM_ADDR};
use retro3do_core::profile::Profile;

#[test]
fn dspp_primes_each_input_before_interleaving_oma_output() {
    // WO 94/16383 pp.22–24: an EI read returns the current EIRAM word
    // and requests a FIFO refill. Opera Hardware Addresses pp.17, 33–34.
    let mut machine = Machine::new(
        Profile::Original,
        Revision::Red,
        0x0102_0000,
        MemoryMap::default(),
    );
    machine.cpu.configuration.big_endian = true;
    let idle = 0xeaff_fffeu32.to_be_bytes(); // ARM branch to self.
    machine.boot(&idle).unwrap();
    machine.write(0, &idle); // Keep executing the branch after RAM replaces the reset overlay.

    let code = [
        0x2400u16, 0x80f0, // Prime EI channel 0.
        0x2400, 0x80f1, // Prime EI channel 1.
        0x9bf0, 0x80f0, // Move EI channel 0 to EO channel 16.
        0x9bf0, 0x80f1, // Move EI channel 1 to EO channel 16.
        0x9bf0, 0x80f0, // Move the remaining word from channel 0.
        0x9bf0, 0x80f1, // Move the remaining word from channel 1.
        0x9bfd, 0xc001, // Flush the short EO tail.
        0x8380, 0, // Sleep.
    ];
    // CLIO's bursts are at least 14 ticks apart (Opera Hardware
    // Specification, section 3.18), and a read of an empty FIFO repeats the
    // last value (WO 94/16383, p.24). Idle until both channels have filled
    // before priming them.
    let mut code = code.to_vec();
    code.splice(0..0, [0x8000u16; 64]); // NOPs.
    let program: Vec<_> = code.into_iter().flat_map(u16::to_be_bytes).collect();
    machine.write(CLIO_ADDR + 0x1800, &program);
    let output = 0x1200;
    for (address, value) in [
        (0x1000, 0x1122_3344u32),
        (0x1100, 0x5566_7788),
        (MADAM_ADDR + 0x0400, 0x1000), // Input 0, one 32-bit RAM word.
        (MADAM_ADDR + 0x0404, 0),
        (MADAM_ADDR + 0x0410, 0x1100), // Input 1, one 32-bit RAM word.
        (MADAM_ADDR + 0x0414, 0),
        (MADAM_ADDR + 0x0500, output), // Output 16, two 32-bit RAM words.
        (MADAM_ADDR + 0x0504, 4),
        (CLIO_ADDR + offsets::DMA_REQUEST_ENABLE, (1 << 16) | 3),
        (CLIO_ADDR + offsets::DSPP_GW, 1),
    ] {
        machine.write(address, &value.to_be_bytes());
    }

    assert_eq!(machine.run(256).stopped, None);
    assert_eq!(
        machine.read(output, 8),
        [0x11, 0x22, 0x55, 0x66, 0x33, 0x44, 0x77, 0x88]
    );
}
