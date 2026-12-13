// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0
//! Authority: Brief 036, harness.selftest; Opera Hardware Specification,
//! §§2.2–2.2.1, 2.3.0.0, 2.5, 3.2.4, 3.5, 3.15.5–3.15.6 and 6.1.2;
//! Opera Hardware Addresses, §2.4; SDK hardware_addrs.h, ROM_ADDR.
//!
//! Host diagnostic policy, not additional hardware: poll physical RAM without
//! CPU cycles, stop on publication, an instruction bound or an explicit core
//! refusal. Capture a frozen, native 320×240 field through CLIO's functional
//! scanout, in top-to-bottom/left-to-right presentation order. This is not a
//! timed interlaced recording or proof that a PASS word produced correct art.

use std::num::NonZeroU32;

use retro3do_core::{
    clio::{scanout, BlueLsb, Clio, ClutBank, Revision, TransparencyControl},
    machine::{Machine, Run, Stop, Timing, VideoTiming},
    memory::{Device, Devices, Width},
    oma::request::Memory,
    rom,
};

/// Host choice: enough for the ROM's 2^20-iteration startup and normal work.
/// Not a measured hardware timeout. Callers may supply another positive bound.
pub const DEFAULT_INSTRUCTION_LIMIT: u64 = 16_000_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Completion {
    RomPass,
    RomFail,
    InstructionLimit,
    Stopped(Stop),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameError {
    NotDrawn,
    UnmappedWord(u32),
    UnsupportedDisplayList,
    Scanout(scanout::Error),
}

/// Native PEN words and resolved RGB8, both row-major; ready for presentation
/// or a PPM writer. Pixels come from scanout, never from the source cel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<u16>,
    pub rgb: Vec<[u8; 3]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Report {
    pub completion: Completion,
    pub instructions: u64,
    pub cycles: u64,
    pub word: u32,
    pub probe: u32,
    pub failures: u32,
    pub passed_checks: u32,
    pub clio_revision: u32,
    pub madam_revision: u32,
    pub pad: u32,
    pub phase: u32,
    /// Retain frame errors separately so they cannot hide the execution result.
    pub frame: Result<Frame, FrameError>,
}

impl Report {
    pub fn passed(&self) -> bool {
        //! Authority: Brief 036, What the test asserts; rom/rom.s, diagnostic ABI.
        // Bit 1 is the ROM's readable-register/alias/SEMAACK check, not a host
        // probe of W-only registers. Picture dimensions do not verify its art.
        self.completion == Completion::RomPass
            && self.word == rom::PASS
            && self.probe == rom::MAGIC
            && self.failures == 0
            && self.passed_checks == 0x1f
            && self.frame.as_ref().is_ok_and(|frame| {
                frame.width == 320
                    && frame.height == 240
                    && frame.pixels.len() == 320 * 240
                    && frame.rgb.len() == 320 * 240
            })
    }
}

pub fn run(machine: &mut Machine, instruction_limit: u64) -> Result<Report, &'static str> {
    //! Authority: Opera Hardware Specification, §§2.2–2.2.1, 2.3.0.0, 6.1.2;
    //! Briefs 036 and 041.
    // Install/reset/start the image with machine.boot, then run and inspect.
    // Caller supplies population; the harness supplies the video clock below.
    execute(machine, instruction_limit)
}

fn video_timing() -> Timing {
    //! Authority: Opera Hardware Specification (1993-08-18), §§2.2–2.2.1, 2.5.
    // The reported CPU cycles are MCLK cycles: 12.5 MHz, 80 ns (two 40 ns
    // ticks). AMY's nominal NTSC V25M is 24.5454 MHz, twice the pixel clock:
    // one H count needs 12_500_000 / 24_545_400 = ~0.50926 CPU cycles.
    // Choose the closest expressible period, ceil(ratio) = 1 CPU cycle,
    // rather than refuse: 80 ns (12.5 MHz) is ~49.1% slower than nominal.
    // This is a host approximation, outside even the stated GenLock range.
    // The slack-timer suggestion supplies no CPU/video synchronization rule;
    // a synchronized counter/CPU capture or complete clock-domain spec would
    // settle it. No AMY sync is supplied: CLIO owns safety limits/restarts.
    Timing {
        // No timer frequency is established here; deliberately replace the
        // supplied timing with video only, including on a configured machine.
        timer_period: None,
        video: Some(VideoTiming {
            period: NonZeroU32::new(12_500_000_u32.div_ceil(24_545_400)).unwrap(),
            // API hints: 1560 vclks per nominal horizontal time; V is 11 bits.
            // The current machine ignores both: these do not generate sync
            // or assert a 2048-line field. Without sync H spans 0..=1800.
            counts_per_line: 1560,
            lines_per_field: 1 << 11,
        }),
    }
}

// A narrow inspection/execution seam keeps the runner's unit oracle independent
// of the ARM, bus, CLIO, DSP, raster and pad implementations.
trait Target {
    fn set_timing(&mut self, timing: Timing);
    fn boot(&mut self) -> Result<Run, &'static str>;
    fn step(&mut self) -> Result<(), Stop>;
    fn cycles(&self) -> u64;
    fn word(&mut self, address: u32) -> Option<u32>;
    fn frame(&mut self, phase: u32) -> Result<Frame, FrameError>;
}

fn execute(target: &mut impl Target, limit: u64) -> Result<Report, &'static str> {
    //! Authority: Brief 036, run until done or bound; rom/rom.s, publication ABI.
    //! Authority: Opera Hardware Specification, §§2.2–2.2.1; Brief 041.
    if limit == 0 {
        return Err("self-test instruction limit must be positive");
    }
    target.set_timing(video_timing());
    let boot = target.boot()?;
    let mut instructions = boot.instructions;
    let mut stopped = boot.stopped;
    let completion = loop {
        if let Some(reason) = stopped {
            break Completion::Stopped(reason);
        }
        match target.word(rom::RESULT).ok_or("result is not fitted RAM")? {
            rom::PASS => break Completion::RomPass,
            rom::FAIL => break Completion::RomFail,
            // Unknown words are not completion: a damaged program must still
            // be bounded. Publication on the last permitted instruction wins.
            _ if instructions >= limit => break Completion::InstructionLimit,
            _ => {}
        }
        // Count attempted instructions too: a core refusal consumed this slot.
        instructions += 1;
        stopped = target.step().err();
    };
    let mut record = [0; 8];
    for (index, word) in record.iter_mut().enumerate() {
        *word = target
            .word(rom::RESULT + 4 * index as u32)
            .ok_or("diagnostic record is not fitted RAM")?;
    }
    Ok(Report {
        completion,
        instructions,
        cycles: target.cycles(),
        word: record[0],
        probe: record[1],
        failures: record[2],
        passed_checks: record[3],
        clio_revision: record[4],
        madam_revision: record[5],
        pad: record[6],
        phase: record[7],
        frame: target.frame(record[7]),
    })
}

impl Target for Machine {
    fn set_timing(&mut self, timing: Timing) {
        //! Authority: Opera Hardware Specification, §§2.2–2.2.1; Brief 041.
        Machine::set_timing(self, timing);
    }

    fn boot(&mut self) -> Result<Run, &'static str> {
        //! Authority: Opera Hardware Specification, §§2.3.0.0, 6.1.2; Brief 036.
        // Validate the full record before ROM/CPU mutation. Physical RAM inspection
        // bypasses the reset overlay; Device::read would advance board clocks.
        for address in (rom::RESULT..rom::RESULT + 32).step_by(4) {
            self.word(address)
                .ok_or("diagnostic record is not fitted RAM")?;
        }
        self.cpu.configuration.big_endian = true;
        let first = Machine::boot(self, rom::IMAGE)?;
        // Reset retains RAM. Clear the host-owned record after boot's first
        // instruction (the image's LDR PC) so a previous PASS cannot finish a
        // new run. No CPU write: overlay and clock state remain ROM-owned.
        for address in (rom::RESULT..rom::RESULT + 32).step_by(4) {
            self.board
                .chips
                .write(Device::Dram, address, Width::Word, 0);
        }
        Ok(first)
    }

    fn step(&mut self) -> Result<(), Stop> {
        //! Authority: Brief 036; ARM60 datasheet, §5 (whole instructions).
        Machine::step(self).map(|_| ())
    }

    fn cycles(&self) -> u64 {
        //! Authority: Brief 036, bounded execution accounting.
        Machine::cycles(self)
    }

    fn word(&mut self, address: u32) -> Option<u32> {
        //! Authority: Opera Hardware Specification, §2.3.0.0; Brief 036.
        let resolution = self.board.bus.map().resolve(address)?;
        let window = self.board.bus.map().window(resolution.device)?;
        (address & 3 == 0
            && matches!(resolution.device, Device::Dram | Device::Vram)
            && resolution.offset.checked_add(4)? <= window.size)
            .then(|| {
                self.board
                    .chips
                    .read(resolution.device, resolution.offset, Width::Word)
            })
    }

    fn frame(&mut self, phase: u32) -> Result<Frame, FrameError> {
        //! Authority: Opera Hardware Specification, §§3.5, 3.15.5–3.15.6; Brief 036.
        if phase < 3 {
            return Err(FrameError::NotDrawn);
        }
        capture(&mut |address| self.word(address))
    }
}

struct Snapshot(Vec<u32>);

impl Memory for Snapshot {
    fn read_word(&mut self, address: u32) -> u32 {
        //! Authority: Opera Hardware Specification, §3.5, vertical word pairs.
        self.0[address as usize / 4]
    }

    fn write_word(&mut self, _: u32, _: u32) {
        //! Authority: Brief 036, read-only host frame extraction.
        unreachable!("scanout only reads its frozen source")
    }
}

fn capture(read: &mut impl FnMut(u32) -> Option<u32>) -> Result<Frame, FrameError> {
    //! Authority: Opera Hardware Specification, §§3.2.4, 3.5, 3.15.5–3.15.6;
    //! US 5,502,462, Table 1, col.20; Brief 036, picture in presentation order.
    // Capture policy is corpus-silent: freeze RAM at termination, feed one
    // native 240-line field (field 1), and compact its woven row metadata.
    // No half-line timing, interpolation, 640x480 reconstruction or scaling.
    // Accept only the ROM's single VLCB with identity CLUT/no interpolation;
    // never turn an uninitialized or unsupported list into an invented image.
    let mut list = [0; 38];
    for (index, word) in list.iter_mut().enumerate() {
        let address = rom::VDL + index as u32 * 4;
        *word = read(address).ok_or(FrameError::UnmappedWord(address))?;
    }
    if list[0] != 0x0021_c4ef
        || list[1] & 3 != 0
        || list[2] != list[1]
        || list[3] != rom::VDL
        || list[36..] != [0xc000_0020, 0xe000_0000]
    {
        return Err(FrameError::UnsupportedDisplayList);
    }
    let mut colours = Clio::new(Revision::Red);
    for pen in 0..32 {
        let shade = (pen << 3) | (pen >> 2);
        if list[4 + pen] != ((pen as u32) << 24) | (shade as u32 * 0x010101) {
            return Err(FrameError::UnsupportedDisplayList);
        }
        colours.load_clut_word(list[4 + pen]);
    }
    colours.load_clut_word(list[37]);
    let mut words = Vec::with_capacity(320 * 120);
    for index in 0..320 * 120 {
        let address = list[1]
            .checked_add(index * 4)
            .ok_or(FrameError::UnsupportedDisplayList)?;
        words.push(read(address).ok_or(FrameError::UnmappedWord(address))?);
    }
    // Rebase frozen VRAM to zero without changing halfword order. Pointer
    // parity and mode come from the actual VDL, not the source cel's width.
    let mut memory = Snapshot(words);
    let mut scan = scanout::Scanout::new(1, list[0], 0, 0).map_err(FrameError::Scanout)?;
    let width = usize::from(scan.mode().width);
    let mut frame = Frame {
        width,
        height: 240,
        pixels: vec![0; width * 240],
        rgb: vec![[0; 3]; width * 240],
    };
    let mut line = vec![scanout::Pixels::default(); width];
    for number in 22..=261 {
        scan.horizontal_sync(number).map_err(FrameError::Scanout)?;
        let metadata = scan
            .fetch_line(&mut memory, &mut |_| {}, &mut line)
            .map_err(FrameError::Scanout)?;
        let row = usize::from(metadata.output_row.expect("visible NTSC line")) / 2;
        for (x, pixel) in line.iter().enumerate() {
            frame.pixels[row * width + x] = pixel.current;
            frame.rgb[row * width + x] = colours
                .translate_pen(
                    pixel.current,
                    ClutBank::Current,
                    BlueLsb::Blue,
                    TransparencyControl::from_display_control(list[36]),
                )
                .rgb;
        }
    }
    Ok(frame)
}

#[cfg(test)]
mod tests {
    use super::*;

    // A standalone diagnostic publisher, not an ARM/chip emulator. Literal
    // expectations are from the ROM ABI and the cited readable-register check.
    struct Fixture {
        timing: Timing,
        wait_for_video: bool,
        saw_v10: bool,
        record: [u32; 8],
        publish: [u32; 8],
        after: u64,
        steps: u64,
        clocks: u64,
        stop: Option<Stop>,
        frame: Result<Frame, FrameError>,
    }

    impl Fixture {
        fn new() -> Self {
            //! Authority: Brief 036; rom/rom.s, project diagnostic ABI.
            Self {
                timing: Timing::default(),
                wait_for_video: false,
                saw_v10: false,
                record: [0x5041_5353; 8], // Stale previous-run data.
                publish: [
                    0x5041_5353,
                    0x524f_4d21,
                    0,
                    31,
                    0x0201_0000,
                    0x0102_0000,
                    0x1234_5678,
                    6,
                ],
                after: 2,
                steps: 0,
                clocks: 0,
                stop: None,
                frame: Ok(Frame {
                    width: 320,
                    height: 240,
                    pixels: vec![0; 76800],
                    rgb: vec![[0; 3]; 76800],
                }),
            }
        }

        fn beam(&self) -> (u64, u64) {
            //! Authority: Opera Hardware Specification, §2.5, H=0..1800/V>=4.
            // Independent missing-sync oracle, used only before a field wraps.
            let counts = self
                .timing
                .video
                .map_or(0, |video| self.clocks / u64::from(video.period.get()));
            (counts % 1801, 4 + counts / 1801)
        }
    }

    impl Target for Fixture {
        fn set_timing(&mut self, timing: Timing) {
            //! Authority: Opera Hardware Specification, §§2.2–2.2.1; Brief 041.
            self.timing = timing;
        }

        fn boot(&mut self) -> Result<Run, &'static str> {
            //! Authority: Brief 036; synthetic reset/start boundary.
            //! Authority: Opera Hardware Specification, §§2.2–2.2.1; Brief 041.
            assert!(self.timing.video.is_some(), "supply video before boot");
            self.record.fill(0);
            self.steps = 0;
            self.clocks = 7;
            Ok(Run {
                instructions: 1,
                cycles: 7,
                ..Run::default()
            })
        }

        fn step(&mut self) -> Result<(), Stop> {
            //! Authority: Brief 036; synthetic instruction/publication boundary.
            //! Authority: Opera Hardware Specification, §2.5; Brief 041.
            self.steps += 1;
            self.clocks += 3;
            if let Some(stop) = self.stop {
                return Err(stop);
            }
            let publish = if self.wait_for_video {
                // Synthetic ROM waits: see V=10, then see V change again.
                let (_, vertical) = self.beam();
                self.saw_v10 |= vertical == 10;
                self.saw_v10 && vertical > 10
            } else {
                self.steps == self.after
            };
            if publish {
                self.record = self.publish;
            }
            Ok(())
        }

        fn cycles(&self) -> u64 {
            //! Authority: Brief 036; synthetic clock accounting.
            self.clocks
        }

        fn word(&mut self, address: u32) -> Option<u32> {
            //! Authority: Brief 036; rom/rom.s, project diagnostic ABI.
            assert_eq!(address & 3, 0);
            self.record.get(((address - 0x1000) / 4) as usize).copied()
        }

        fn frame(&mut self, _: u32) -> Result<Frame, FrameError> {
            //! Authority: Brief 036; synthetic scanout result, no core dependency.
            self.frame.clone()
        }
    }

    #[test]
    fn supplies_corpus_video_period_before_boot_and_advances_rom_counters() {
        //! Authority: Opera Hardware Specification, §§2.2–2.2.1 (pp.15–16),
        //! 2.5 (p.29); Brief 041, ROM's V=10 and subsequent-change waits.
        let mut fixture = Fixture::new();
        assert_eq!(fixture.beam(), (0, 4)); // No source: counters stand still.
        assert_eq!(
            execute(&mut fixture, 1).unwrap().completion,
            Completion::InstructionLimit
        );
        assert_eq!(fixture.beam(), (7, 4)); // Boot's CPU cycles clock H too.
        fixture.wait_for_video = true;
        let report = execute(&mut fixture, 5000).unwrap();
        let video = fixture.timing.video.unwrap();
        // Nominal period is 12.5/24.5454 CPU cycles, between zero and one.
        // Closest nonzero integer is one; two would halve the chosen rate.
        assert_eq!(video.period.get(), 1);
        assert_eq!((video.counts_per_line, video.lines_per_field), (1560, 2048));
        assert!(fixture.timing.timer_period.is_none());
        assert!(fixture.saw_v10);
        assert_eq!(fixture.beam(), (0, 11));
        assert!(report.passed());
        // Seven boot cycles plus three per synthetic instruction: V=11
        // after seven complete 1801-count missing-sync lines, not 1560.
        assert_eq!((report.instructions, report.cycles), (4201, 12607));
    }

    #[test]
    fn checks_rom_word_readback_register_evidence_and_picture_size() {
        //! Authority: Brief 036, What the test asserts; Opera Specification,
        //! §2.3.0.0; Hardware Addresses, §2.4 pp.22,24,27,33;
        //! US 5,502,462, Table 1, col.20 (native 320×240 ROM mode).
        let mut fixture = Fixture::new();
        let report = execute(&mut fixture, 3).unwrap();
        assert!(report.passed());
        assert_eq!(report.completion, Completion::RomPass);
        assert_eq!(report.word, 0x5041_5353);
        assert_eq!(report.probe, 0x524f_4d21);
        assert_eq!(report.passed_checks & 2, 2); // ROM's CLIO readback evidence.
        assert_eq!(report.clio_revision, 0x0201_0000);
        assert_eq!(report.instructions, 3); // Publication at the bound succeeds.
        assert_eq!(report.cycles, 13); // Inspection contributes no cycles.
        assert_eq!(fixture.steps, 2); // Never run the ROM's infinite halt loop.
        let frame = report.frame.unwrap();
        assert_eq!(
            (frame.width, frame.height, frame.pixels.len()),
            (320, 240, 76800)
        );

        // PASS alone cannot prove the probe, readable CLIO checks or picture.
        for index in [1, 2, 3] {
            let mut fixture = Fixture::new();
            fixture.publish[index] ^= if index == 3 { 2 } else { 1 };
            assert!(!execute(&mut fixture, 3).unwrap().passed());
        }
        for dimensions in [(384, 240), (320, 480)] {
            let mut fixture = Fixture::new();
            let frame = fixture.frame.as_mut().unwrap();
            (frame.width, frame.height) = dimensions;
            assert!(!execute(&mut fixture, 3).unwrap().passed());
        }
        let mut fixture = Fixture::new();
        fixture.frame = Err(FrameError::NotDrawn);
        assert!(!execute(&mut fixture, 3).unwrap().passed());

        let mut fixture = Fixture::new();
        fixture.publish = [0x4641_494c, 0x524f_4d21, 2, 29, 0, 0, 0, 6];
        let failure = execute(&mut fixture, 3).unwrap();
        assert_eq!(failure.completion, Completion::RomFail);
        assert_eq!(failure.failures, 2);
        assert!(!failure.passed());
    }

    #[test]
    fn bounds_stale_results_unknown_words_and_core_stops() {
        //! Authority: Brief 036, run until done or bound; host error policy.
        let mut fixture = Fixture::new();
        assert!(execute(&mut fixture, 0).is_err());
        assert_eq!(fixture.clocks, 0); // Reject before boot.
        let bounded = execute(&mut fixture, 1).unwrap();
        assert_eq!(bounded.completion, Completion::InstructionLimit);
        assert_eq!(
            (bounded.word, bounded.instructions, fixture.steps),
            (0, 1, 0)
        );
        fixture.publish[0] = 0xdead_beef;
        let unknown = execute(&mut fixture, 4).unwrap();
        assert_eq!(unknown.completion, Completion::InstructionLimit);
        assert_eq!(unknown.word, 0xdead_beef);
        assert_eq!((unknown.instructions, fixture.steps), (4, 3));
        fixture.stop = Some(Stop::UnsupportedAccess {
            device: Device::Sport,
            offset: 0x6000,
        });
        let stopped = execute(&mut fixture, 4).unwrap();
        assert_eq!(
            stopped.completion,
            Completion::Stopped(fixture.stop.unwrap())
        );
        assert_eq!((stopped.instructions, fixture.steps), (2, 1));
        assert!(!stopped.passed());
    }

    #[test]
    fn frame_comes_from_scanout_in_rows_not_vram_word_order() {
        //! Authority: Opera Specification, §§3.5 (p.40 diagram), 3.15.5–3.15.6;
        //! US 5,502,462, Table 1, col.20; independent VRAM fixture.
        let mut list = [0; 38];
        list[..4].copy_from_slice(&[0x0021_c4ef, 0x210000, 0x210000, 0x200800]);
        for pen in 0..32 {
            let shade = (pen << 3) | (pen >> 2);
            list[4 + pen] = ((pen as u32) << 24) | (shade as u32 * 0x010101);
        }
        list[36..].copy_from_slice(&[0xc000_0020, 0xe000_0000]);
        let mut read = |address| match address {
            0x200800..=0x200894 => Some(list[((address - 0x200800) / 4) as usize]),
            // High/low halves are vertically adjacent, not adjacent columns.
            0x210000 => Some(0x7c00_03e0),
            0x210004 => Some(0x001f_8123),
            0x2104fc => Some(0x1111_2222),
            0x210500 => Some(0x3333_4444),
            0x2357fc => Some(0xabcd_5678),
            _ if (0x210000..=0x2357fc).contains(&address) => Some(0),
            _ => None,
        };
        let frame = capture(&mut read).unwrap();
        assert_eq!((frame.width, frame.height), (320, 240));
        for (x, y, expected) in [
            (0, 0, 0x7c00),
            (0, 1, 0x03e0),
            (1, 0, 0x001f),
            (1, 1, 0x8123),
            (319, 0, 0x1111),
            (319, 1, 0x2222),
            (0, 2, 0x3333),
            (0, 3, 0x4444),
            (319, 238, 0xabcd),
            (319, 239, 0x5678),
        ] {
            assert_eq!(frame.pixels[y * 320 + x], expected, "({x},{y})");
        }
        assert_eq!(frame.rgb[0], [255, 0, 0]);
        assert_eq!(frame.rgb[1], [0, 0, 255]);
        assert_eq!(frame.rgb[320], [0, 255, 0]);
        assert_eq!(
            capture(&mut |_| None),
            Err(FrameError::UnmappedWord(0x200800))
        );
        list[0] = 0;
        assert_eq!(
            capture(&mut |address| { list.get(((address - 0x200800) / 4) as usize).copied() }),
            Err(FrameError::UnsupportedDisplayList)
        );
    }
}
