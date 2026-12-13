// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0
//! Authority: Brief 036, harness.selftest; Opera Hardware Specification,
//! §2.3.0.0; Opera Hardware Addresses, §2.4 (explicit RED fixture).

use std::{fs::File, io::Write, process::ExitCode};

use retro3do_core::{clio::Revision, machine::Machine, memory::MemoryMap, profile::Profile};
use retro3do_harness::selftest::{run, DEFAULT_INSTRUCTION_LIMIT};

fn main() -> ExitCode {
    //! Authority: Brief 036; host CLI/file-output policy, not hardware.
    match demonstrate() {
        Ok(passed) => {
            if passed {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}

fn demonstrate() -> Result<bool, Box<dyn std::error::Error>> {
    //! Authority: Briefs 036 and 041; Opera Hardware Specification,
    //! §§2.2–2.2.1, 2.3, 3.5.
    // Explicit example population, not a claim about every production FZ-1.
    // The library supplies its documented video-clock approximation (Brief 041).
    let mut args = std::env::args().skip(1);
    let output = args.next().unwrap_or_else(|| "selftest.ppm".into());
    let limit = args
        .next()
        .map(|arg| arg.parse())
        .transpose()?
        .unwrap_or(DEFAULT_INSTRUCTION_LIMIT);
    if args.next().is_some() {
        return Err("usage: selftest [frame.ppm] [instruction-limit]".into());
    }
    let mut machine = Machine::new(
        Profile::Original,
        Revision::Red,
        0x0102_0000,
        MemoryMap::default(),
    );
    let report = run(&mut machine, limit)?;
    println!(
        "{:?}: word={:08x}, probe={:08x}, failures={:02x}, passed={:02x}, phase={}, instructions={}, cycles={}",
        report.completion, report.word, report.probe, report.failures,
        report.passed_checks, report.phase, report.instructions, report.cycles
    );
    match &report.frame {
        Ok(frame) => {
            let mut file = File::create(&output)?;
            write!(file, "P6\n{} {}\n255\n", frame.width, frame.height)?;
            for pixel in &frame.rgb {
                file.write_all(pixel)?;
            }
            println!("frame={}x{}: {output}", frame.width, frame.height);
        }
        Err(error) => println!("frame unavailable: {error:?}"),
    }
    Ok(report.passed())
}
