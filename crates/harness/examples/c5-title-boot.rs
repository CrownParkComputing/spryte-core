// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0

//! C5 evidence: analyse a headless frame capture.
//!
//! Authority: SCOPE.md, milestone C5 (First title boots) and its gate; Brief
//! 044, machine.boot_title, Constraints and deliverables.
//!
//!   cargo run -p retro3do-harness --example c5-title-boot -- --dir DIR [--copy PATH]
//!
//! The tool reads only the captured frames. It never reads ROM or disc bytes,
//! never names a title and never claims what a picture shows: it reports where
//! the captured sequence stopped changing and keeps that frame if asked.

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use retro3do_harness::title;

fn main() -> ExitCode {
    let mut dir: Option<PathBuf> = None;
    let mut copy: Option<PathBuf> = None;
    let mut args = env::args().skip(1);
    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--dir" => match args.next() {
                Some(value) => dir = Some(PathBuf::from(value)),
                None => return usage("--dir needs a directory"),
            },
            "--copy" => match args.next() {
                Some(value) => copy = Some(PathBuf::from(value)),
                None => return usage("--copy needs a path"),
            },
            "--help" => return usage(""),
            _ => return usage(&format!("unknown argument {argument}")),
        }
    }
    let Some(dir) = dir else {
        return usage("--dir is required");
    };
    let (screen, settled) = match title::analyse_dir(&dir) {
        Ok(analysis) => analysis,
        Err(error) => {
            eprintln!("title screen: cannot read {}: {error}", dir.display());
            return ExitCode::FAILURE;
        }
    };
    println!("frames: {}", screen.frames);
    println!(
        "first frame differing from the first: {:?}",
        screen.changed_at
    );
    println!("settled frame: {:?}", screen.settled);
    println!(
        "settled picture differs from the first: {}",
        screen.settled_differs
    );
    println!("steady to the end of the capture: {}", screen.steady_to_end);
    println!(
        "last frame differs from the first: {}",
        screen.final_differs
    );
    println!(
        "settled on a new picture: {}",
        screen.settled_on_a_new_picture()
    );
    // The settled frame is the evidence; a capture too short to settle keeps
    // its last frame, which is still what the machine last showed.
    let frames = match title::captured_frames(&dir) {
        Ok(frames) => frames,
        Err(error) => {
            eprintln!("title screen: cannot read {}: {error}", dir.display());
            return ExitCode::FAILURE;
        }
    };
    let evidence = settled.or_else(|| frames.last().cloned());
    if let Some(path) = &evidence {
        println!("evidence frame file: {}", path.display());
        match title::frame_facts(path) {
            Ok(facts) => println!(
                "evidence frame: {}x{}, {} distinct colours, black: {}",
                facts.width, facts.height, facts.colours, facts.black
            ),
            Err(error) => {
                eprintln!("title screen: cannot read {}: {error}", path.display());
                return ExitCode::FAILURE;
            }
        }
        if let Some(destination) = &copy {
            if let Err(error) = fs::copy(path, destination) {
                eprintln!(
                    "title screen: cannot keep {}: {error}",
                    destination.display()
                );
                return ExitCode::FAILURE;
            }
            println!("kept: {}", destination.display());
        }
    }
    ExitCode::SUCCESS
}

fn usage(error: &str) -> ExitCode {
    if error.is_empty() {
        println!(
            "Usage: c5-title-boot --dir DIR [--copy PATH]\n\n\
             Analyse a headless frame capture: report the first settled picture\n\
             and, with --copy, keep that frame as the milestone evidence."
        );
        return ExitCode::SUCCESS;
    }
    eprintln!("c5-title-boot: {error}");
    ExitCode::FAILURE
}
