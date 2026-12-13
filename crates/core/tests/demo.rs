// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0
//! Boots the bundled Crown Park Computing demonstration ROM with no BIOS and
//! no disc, and reports what the emulated machine actually presented.
//!
//! Authority: Opera Hardware Specification (1993-08-18), sections 2.2, 2.5,
//! 3.2.4, 3.15.5-3.15.6 and 6.1.2; Brief 036, harness.selftest (host policy:
//! supply a video clock and run to a bound); rom/demo, project-owned
//! demonstration. The core interprets no image contents.

use std::num::NonZeroU32;

use retro3do_core::{
    clio::Revision,
    machine::{Machine, Stop, Timing, VideoTiming},
    memory::MemoryMap,
    profile::Profile,
    rom::DEMO,
};

/// The front end's population for a machine with no BIOS and no disc.
fn boot() -> Machine {
    let mut machine = Machine::new(
        Profile::Original,
        Revision::Red,
        0x0102_0000,
        MemoryMap::default(),
    );
    machine.cpu.configuration.big_endian = true;
    machine.set_timing(Timing {
        timer_period: None,
        video: Some(VideoTiming {
            period: NonZeroU32::new(12_500_000_u32.div_ceil(24_545_400)).unwrap(),
            counts_per_line: 1560,
            lines_per_field: 1 << 11,
        }),
    });
    machine.enable_picture();
    machine.load_rom(DEMO).unwrap();
    machine.reset();
    machine
}

#[test]
fn demo_rom_boots_without_a_disc_and_draws_a_picture() {
    let mut machine = boot();
    let mut frames = 0;
    let mut instructions = 0;
    let mut stopped: Option<Stop> = None;
    let mut audio = Vec::new();
    // Host bound, not a measured hardware timeout. The demonstration clears
    // its field and draws its text with CPU pixel writes, so it needs well
    // over one field; 60 slices of 1M cycles is ample and still terminates.
    for _ in 0..60 {
        let run = machine.run(1_000_000);
        machine.drain_audio(&mut audio);
        frames += run.frames;
        instructions += run.instructions;
        stopped = run.stopped;
        if stopped.is_some() {
            break;
        }
    }

    let frame = machine.picture().expect("a picture was published");
    assert_eq!(
        (frame.mode.width, frame.height),
        (320, 480),
        "native woven field"
    );
    assert_eq!(frame.pixels.len(), 320 * 480);

    let mut black = 0;
    let mut colours = std::collections::BTreeSet::new();
    for pixel in frame.pixels {
        if *pixel == [0, 0, 0] {
            black += 1;
        } else {
            colours.insert(*pixel);
        }
    }
    let non_black = frame.pixels.len() - black;
    // The marker is a 10x10 white square at source (152, 204); a native
    // 240-line field occupies two presentation rows per source line.
    let marker = frame.pixels[408 * 320 + 152];

    // The demonstration uploads a DSP program and starts it. This core runs it
    // (a decoder refusal would have stopped the machine) but latches no DAC
    // samples, because the demonstration never sets CLIO AUDOUT bit 31.
    let dsp = machine.statistics().dsp.instructions;

    println!(
        "frames={frames} instructions={instructions} cycles={} picture=320x480 \
         non_black={non_black} colours={} marker={marker:?} dsp_instructions={dsp} \
         audio_samples={} stopped={stopped:?} pc={:#010x}",
        machine.cycles(),
        colours.len(),
        audio.len(),
        machine.program_counter(),
    );
    if let Some(Stop::UnsupportedAccess { device, offset }) = stopped {
        println!("unsupported access: device {device:?}, device offset {offset:#010x}");
    }

    assert_eq!(stopped, None, "the demonstration must keep running");
    assert!(
        frames >= 16,
        "the machine must keep publishing fields: {frames}"
    );
    assert_eq!(
        black, 0,
        "the field is filled, not left blank: {black} black"
    );
    // Background, three test bars, the text and the marker are distinct.
    assert!(
        colours.len() >= 6,
        "distinct colours drawn: {}",
        colours.len()
    );
    assert_eq!(
        marker,
        [248, 248, 240],
        "the white marker is drawn at its authored position"
    );
    // The three test bars are at source rows 16, 28 and 40.
    for (row, expected) in [(32, [248, 0, 0]), (56, [0, 248, 0]), (80, [0, 0, 240])] {
        assert_eq!(
            frame.pixels[row * 320],
            expected,
            "bar at presentation row {row}"
        );
    }
}

/// Run `slices` million-cycle slices, failing if the machine ever stops.
fn advance(machine: &mut Machine, slices: usize) {
    let mut audio = Vec::new();
    for _ in 0..slices {
        let run = machine.run(1_000_000);
        machine.drain_audio(&mut audio);
        assert_eq!(run.stopped, None, "the demonstration must keep running");
    }
}

/// The marker's authored position: source (152, 204) is presentation row 408.
fn marker(machine: &Machine) -> [u8; 3] {
    let frame = machine.picture().expect("a picture was published");
    frame.pixels[408 * 320 + 152]
}

#[test]
fn demo_rom_recolours_the_marker_while_a_b_or_c_is_held() {
    use retro3do_core::pbus::{ControlPad, Report};

    let mut machine = boot();
    advance(&mut machine, 40);
    assert_eq!(
        marker(&machine),
        [248, 248, 240],
        "with no pad held the marker is white"
    );

    // The host loads one control-pad report and the end marker, exactly as
    // the front end does for a single pad.
    for (name, pad, expected) in [
        ("A", ControlPad { a: true, ..Default::default() }, [248, 0, 0]),
        ("B", ControlPad { b: true, ..Default::default() }, [0, 248, 0]),
        ("C", ControlPad { c: true, ..Default::default() }, [0, 0, 240]),
    ] {
        machine
            .load_pad_reports(&[pad.report(), Report::no_device()])
            .expect("one pad and an end marker fit the field");
        advance(&mut machine, 4);
        assert_eq!(marker(&machine), expected, "{name} recolours the marker");

        machine
            .load_pad_reports(&[ControlPad::default().report(), Report::no_device()])
            .expect("one pad and an end marker fit the field");
        advance(&mut machine, 4);
        assert_eq!(
            marker(&machine),
            [248, 248, 240],
            "released, the marker is white again"
        );
    }
}

#[test]
fn demo_rom_image_is_the_authored_binary() {
    // The committed image is the authored bytes only; the machine zero-fills
    // the rest of the aperture. A padded megabyte would not fit this bound.
    assert!(
        DEMO.len() > 1024 && DEMO.len() < 16 * 1024,
        "{} bytes",
        DEMO.len()
    );
    // Absolute reset vector: LDR PC, [PC, #24], so the first fetch works both
    // through the reset overlay and at the ROM's high mapping.
    assert_eq!(&DEMO[..4], &0xe59f_f018u32.to_be_bytes());
}
