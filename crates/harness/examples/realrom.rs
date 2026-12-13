// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0
//! Authority: Opera Hardware Specification (1993-08-18), sections 2.2–2.2.1,
//! 2.3.0.0, 2.5, 6.1–6.1.3; Opera Hardware Addresses (1993-10-20), sections
//! 2.0–2.4; Brief 041 (nominal video clock); Brief 044 (retail ROM input).
//!
//! Host demonstration, not additional hardware: run a real FZ-1 ROM image to
//! its own boot animation, publish the register-derived picture, and report
//! the stop reason honestly. The ROM image is a read-only library input; no
//! ROM contents are interpreted here.

use std::{fs::File, io::Write, path::Path, process::ExitCode};

use retro3do_core::{
    clio::Revision,
    machine::{Machine, Timing},
    memory::MemoryMap,
    profile::Profile,
};

/// One NTSC field at the nominal 24.5454 MHz pixel rate is about 208,000 CPU
/// cycles; a slice is a few fields so progress lines mean something.
const SLICE_CYCLES: u64 = 1_000_000;

fn main() -> ExitCode {
    match demonstrate() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn demonstrate() -> Result<(), Box<dyn std::error::Error>> {
    //! Authority: Brief 044; Opera Hardware Specification, sections 2.2–2.5.
    let mut args = std::env::args().skip(1);
    let rom = args
        .next()
        .ok_or("usage: realrom <rom.bin> [max-cycles] [frame-prefix]")?;
    let max_cycles = args
        .next()
        .map(|arg| arg.parse())
        .transpose()?
        .unwrap_or(50_000_000);
    let prefix = args.next().unwrap_or_else(|| "realrom-frame".into());
    if args.next().is_some() {
        return Err("usage: realrom <rom.bin> [max-cycles] [frame-prefix]".into());
    }

    let image = std::fs::read(&rom)?;
    if image.len()
        > MemoryMap::default()
            .window(retro3do_core::memory::Device::Rom)
            .unwrap()
            .size as usize
    {
        return Err("ROM image exceeds its documented aperture".into());
    }
    // Production FZ-1 uses GREEN MADAM (0x0102_0000, where VRAMSIZE/DRAMSIZE
    // reside in MSYSBits at 0x0004) and GREEN CLIO (0x0202_0000) (Hardware
    // Addresses, sections 2.1 pp.8-10 and 2.4 p.22). Opera Specification,
    // section 2.3.0.0: the FZ-1 CPU is strapped big-endian.
    let mut machine = Machine::new(
        Profile::Original,
        Revision::Green,
        0x0102_0000,
        MemoryMap::default(),
    );
    machine.cpu.configuration.big_endian = true;
    // Register-derived picture delivery with the nominal NTSC video clock
    // (Brief 041) and nominal 16 us (200 MCLK cycles = 64 + 336 ticks at 2
    // ticks/MCLK, Opera Specification §§2.2.1, 3.12) CLIO timer clock.
    machine.set_timing(Timing {
        timer_period: std::num::NonZeroU32::new(200),
        video: None,
    });
    machine.enable_picture();
    let boot = machine.boot(&image)?;
    println!(
        "boot: instructions={}, cycles={}",
        boot.instructions, boot.cycles
    );

    machine.set_access_trace(true);
    let mut cycles = 0u64;
    let mut published = 0u64;
    let mut saved = 0u64;
    loop {
        let run = machine.run(SLICE_CYCLES);
        cycles += run.cycles;
        let frames = run.frames;
        published += frames;
        println!(
            "cycles={}, instructions={}, pc={:08x}, frames=+{} ({}), stopped={:?}",
            cycles,
            run.instructions,
            machine.cpu.instruction_address(),
            frames,
            published,
            run.stopped
        );
        if let Some(reason) = run.stopped {
            println!("stopped: {reason:?}");
            println!("final pc: {:08x}", machine.cpu.instruction_address());
            print_trace_summary(machine.access_trace());
            break;
        }
        // Save the first five published frames and the latest one.
        if let Some(frame) = machine.picture() {
            if published > saved && (saved < 5 || frames > 0) {
                let path = format!("{prefix}.{saved:04}.ppm");
                write_ppm(&path, frame.mode.width.into(), frame.height, frame.pixels)?;
                println!(
                    "frame {saved}: {path} ({}x{})",
                    frame.mode.width, frame.height
                );
                saved += 1;
            }
        }
        if cycles >= max_cycles {
            println!("reached the caller-supplied cycle bound");
            print_trace_summary(machine.access_trace());
            if let Some(frame) = machine.picture() {
                let path = format!("{prefix}.latest.ppm");
                write_ppm(&path, frame.mode.width.into(), frame.height, frame.pixels)?;
                println!("latest frame: {path}");
            }
            break;
        }
    }
    Ok(())
}

fn print_trace_summary(trace: &[retro3do_core::machine::AccessRecord]) {
    println!("access_trace len = {}", trace.len());
    let mut non_nvram = Vec::new();
    for r in trace {
        if matches!(
            r.device,
            retro3do_core::memory::Device::SlowBus | retro3do_core::memory::Device::Nvram
        ) {
            continue;
        }
        if non_nvram.last().is_some_and(
            |(prev, count): &(retro3do_core::machine::AccessRecord, usize)| {
                let same_vcnt_poll = prev.address == 0x0340_0034
                    && r.address == 0x0340_0034
                    && !prev.write
                    && !r.write;
                (same_vcnt_poll
                    || (prev.address == r.address
                        && prev.write == r.write
                        && prev.value == r.value))
                    && *count > 0
            },
        ) {
            let last = non_nvram.last_mut().unwrap();
            last.0.value = r.value;
            last.1 += 1;
        } else {
            non_nvram.push((*r, 1));
        }
    }
    println!("coalesced non-SlowBus/Nvram events = {}", non_nvram.len());
    for (r, count) in non_nvram.iter().take(400) {
        println!(
            "  {:08x} {} {:?}+{:#06x} = {:#x} (x{})",
            r.address,
            if r.write { "W" } else { "R" },
            r.device,
            r.offset,
            r.value,
            count
        );
    }
    if non_nvram.len() > 400 {
        println!("  ... ({} omitted) ...", non_nvram.len() - 400);
        let start = non_nvram.len().saturating_sub(60);
        for (r, count) in &non_nvram[start..] {
            println!(
                "  {:08x} {} {:?}+{:#06x} = {:#x} (x{})",
                r.address,
                if r.write { "W" } else { "R" },
                r.device,
                r.offset,
                r.value,
                count
            );
        }
    }
}

fn write_ppm(
    path: &str,
    width: usize,
    height: usize,
    pixels: &[[u8; 3]],
) -> Result<(), Box<dyn std::error::Error>> {
    //! Authority: Brief 037, picture-out; host file policy, not hardware.
    let mut file = File::create(Path::new(path))?;
    write!(file, "P6\n{width} {height}\n255\n")?;
    let mut bytes = Vec::with_capacity(pixels.len() * 3);
    for pixel in pixels {
        bytes.extend_from_slice(pixel);
    }
    file.write_all(&bytes)?;
    Ok(())
}
