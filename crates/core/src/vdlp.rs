// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0

//! Authority: US 5,502,462, Detailed Description, cols. 14–20, Tables 1–4;
//! Source-Code Section, cols. 119–120, relative VLCB links.
//!
//! One call to `line_order` describes one scan line: optional download words
//! precede its current/previous video streams. The caller supplies field
//! boundaries, field-specific top pointers, initial addresses and byte modulos.
//! Pixel transfers, CLUTs, interpolation, SlipStream and bus timing belong to
//! the downstream engines; their control bits are retained in `dma_control`.

/// One scan line, with downloads to apply before using the video addresses.
#[derive(Debug, PartialEq, Eq)]
pub struct Line {
    pub current: u32,
    pub previous: u32,
    pub dma_control: u32,
    /// Empty on lines that do not load a new VLCB.
    pub commands: Vec<u32>,
}

impl Line {
    pub fn video_dma_enabled(&self) -> bool {
        //! Authority: US 5,502,462, Table 1, EnVDMA (bit 21).
        self.dma_control & (1 << 21) != 0
    }

    pub fn incoming_lines(&self) -> u16 {
        //! Authority: US 5,502,462, Table 1, VRes (bit 19).
        if self.dma_control & (1 << 19) == 0 {
            240
        } else {
            480
        }
    }

    pub fn pixels_per_line(&self) -> Option<u16> {
        //! Authority: US 5,502,462, Table 1, Dmode (bits 25:23).
        [320, 384, 512, 640, 1024]
            .get(((self.dma_control >> 23) & 7) as usize)
            .copied()
    }
}

/// Host-side rejection of inputs outside this model's documented domain.
/// The patent does not specify hardware fault responses for these inputs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    UnalignedListAddress(u32),
    UnmappedWord(u32),
    InvalidControl(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Vdlp {
    current: u32,
    previous: u32,
    control: u32,
    next: u32,
    /// None means NoLines=0: no more VLCB transfers until the next field.
    remaining: Option<u16>,
}

impl Vdlp {
    /// Start at a caller-selected field's top VLCB, with caller-supplied seeds.
    pub fn new(top: u32, current: u32, previous: u32) -> Self {
        //! Authority: US 5,502,462, cols. 17–18, Table II and top-of-field transfer.
        // Power-on address values are unspecified; there is no invented reset.
        Self {
            current,
            previous,
            control: 0,
            next: top,
            remaining: Some(0),
        }
    }

    /// Restart at the active VDL, including when its chain loops or has stopped.
    pub fn begin_field(&mut self, top: u32) {
        //! Authority: US 5,502,462, cols. 17–18, top-of-field transfer and restart.
        // The text gives scan line 5 or 4 without assigning either to odd/even.
        // The caller supplies that event and may select a different top pointer.
        // Unreloaded video addresses survive: no field reset is specified.
        self.next = top;
        self.remaining = Some(0);
    }

    /// Fetch a due VLCB, then emit one line. `modulo` is a byte address step.
    /// `read_word` supplies logical 32-bit words at byte addresses, in fetch order.
    pub fn line_order(
        &mut self,
        mut read_word: impl FnMut(u32) -> Option<u32>,
        modulo: u32,
    ) -> Result<Line, Error> {
        //! Authority: US 5,502,462, cols. 14–20, Tables 1–4;
        //! Source-Code Section, cols. 119–120, relative VLCB links.
        // No memory fault protocol is specified. Reject incomplete/malformed
        // lists without advancing state, so a host can repair and retry a line.
        let mut state = *self;
        let mut commands = Vec::new();
        if state.remaining == Some(0) {
            let mut fetch = |offset| {
                // Address overflow is unspecified; choose 32-bit wrapping.
                let address = state.next.wrapping_add(offset);
                if address & 3 != 0 {
                    return Err(Error::UnalignedListAddress(address));
                }
                read_word(address).ok_or(Error::UnmappedWord(address))
            };
            // All four preamble words are mandatory, even with validity bits off.
            let control = fetch(0)?;
            let current = fetch(4)?;
            let previous = fetch(8)?;
            let next = fetch(12)?;
            let length = (control >> 9) & 0x3f;
            // Table 1 reserves bits 31:27 and Dmode=5..7; col. 14 permits up
            // to 50 optional words. Responses to violations are unspecified.
            if control & 0xf800_0000 != 0 || (control >> 23) & 7 >= 5 || length > 50 {
                return Err(Error::InvalidControl(control));
            }
            for index in 0..length {
                commands.push(fetch(16 + index * 4)?);
            }
            if control & (1 << 16) != 0 {
                state.current = current;
            }
            if control & (1 << 15) != 0 {
                state.previous = previous;
            }
            state.next = if control & (1 << 18) == 0 {
                next
            } else {
                // The patent's proofer resolves a byte displacement from the
                // end of the four-word preamble, independent of ListLen.
                state.next.wrapping_add(16).wrapping_add(next)
            };
            state.control = control;
            let count = (control & 0x1ff) as u16;
            // Table 1 says ADDITIONAL lines; col. 20 says 239 spans 240.
            // Choose count+1 for positive counts over col. 18's looser wording
            // and the appendix's count-per-line examples. Zero is separately
            // specified in col. 18 to stop VLCB transfers until the next field.
            state.remaining = (count != 0).then_some(count + 1);
        }
        let line = Line {
            current: state.current,
            previous: state.previous,
            dma_control: state.control,
            commands,
        };
        // Table 1 specifies both NexPline behaviours but not their polarity.
        // Deliberate choice: 0 adds modulo; 1 copies the prior current address.
        // Modulo values, VRes/parity-dependent stepping and disabled-DMA address
        // evolution are not given. Caller supplies modulo; this model advances
        // on every scan line, even with EnVDMA=0, without inventing pixel data.
        state.previous = if state.control & (1 << 17) == 0 {
            state.previous.wrapping_add(modulo)
        } else {
            state.current
        };
        state.current = state.current.wrapping_add(modulo);
        state.remaining = state.remaining.map(|count| count - 1);
        *self = state;
        Ok(line)
    }
}

#[cfg(test)]
mod line_order {
    use super::*;

    #[test]
    fn emits_lines_in_documented_order() {
        //! Authority: US 5,502,462, Tables 1–4, cols. 18, 20 (239 spans 240).
        // Physical order is A, C, B. Links require A, B, C; adjacent words after
        // ListLen are not extra commands, nor an implicit next VLCB.
        let memory = [
            0x0021_8201,
            0x1000,
            0x2000,
            40,
            0x0001_0203,
            0xdead_beef,
            0x0020_8000,
            0xbad0,
            0x4000,
            0,
            0x0020_0001,
            0xbad1,
            0xbad2,
            24,
        ];
        let mut reads = Vec::new();
        let mut read = |address| {
            reads.push(address);
            memory.get((address / 4) as usize).copied()
        };
        let mut vdlp = Vdlp::new(0, 0xaaaa, 0xbbbb);
        let lines: Vec<_> = (0..6)
            .map(|_| vdlp.line_order(&mut read, 0x20).unwrap())
            .collect();
        assert_eq!(
            lines.iter().map(|line| line.current).collect::<Vec<_>>(),
            [0x1000, 0x1020, 0x1040, 0x1060, 0x1080, 0x10a0]
        );
        assert_eq!(
            lines.iter().map(|line| line.previous).collect::<Vec<_>>(),
            [0x2000, 0x2020, 0x2040, 0x2060, 0x4000, 0x4020]
        );
        assert_eq!(lines[0].commands, [0x0001_0203]);
        assert!(lines[1..].iter().all(|line| line.commands.is_empty()));
        assert_eq!(reads, [0, 4, 8, 12, 16, 40, 44, 48, 52, 24, 28, 32, 36]);
        assert!(lines.iter().all(Line::video_dma_enabled));
        assert_eq!(lines[0].incoming_lines(), 240);
        assert_eq!(lines[0].pixels_per_line(), Some(320));
    }

    #[test]
    fn full_screen_and_each_field_restart_at_the_active_top() {
        //! Authority: US 5,502,462, cols. 18, 20, NoLines and field restart.
        let memory = [0x0021_80ef, 0x1000, 0x2000, 0x100, 0x0001_8000, 7, 9, 0];
        let mut vdlp = Vdlp::new(0, 0, 0);
        let mut reads = Vec::new();
        for _ in 0..240 {
            let line = vdlp
                .line_order(
                    |address| {
                        reads.push(address);
                        memory.get((address / 4) as usize).copied()
                    },
                    4,
                )
                .unwrap();
            assert!(line.video_dma_enabled());
        }
        assert_eq!(reads, [0, 4, 8, 12]);
        // A field boundary preempts the pending (unmapped) next VLCB.
        // Same top can be used in both fields, or the caller can replace it.
        for top in [0, 16, 16, 0] {
            vdlp.begin_field(top);
            let line = vdlp
                .line_order(|a| memory.get((a / 4) as usize).copied(), 4)
                .unwrap();
            assert_eq!(line.current, if top == 0 { 0x1000 } else { 7 });
            assert_eq!(line.previous, if top == 0 { 0x2000 } else { 9 });
            assert_eq!(line.video_dma_enabled(), top == 0);
        }
    }

    #[test]
    fn zero_holds_the_list_and_a_field_escapes_a_loop() {
        //! Authority: US 5,502,462, col. 18, zero count and cyclic VLCB chains.
        let memory = [0x0021_8000, 10, 20, 0x100, 0x0021_8001, 30, 40, 16];
        let mut vdlp = Vdlp::new(0, 0, 0);
        let mut reads = Vec::new();
        for index in 0..600 {
            let line = vdlp
                .line_order(
                    |a| {
                        reads.push(a);
                        memory.get((a / 4) as usize).copied()
                    },
                    4,
                )
                .unwrap();
            assert_eq!(line.current, 10 + index * 4);
        }
        assert_eq!(reads, [0, 4, 8, 12]);
        vdlp.begin_field(16);
        for index in 0..6 {
            let line = vdlp
                .line_order(|a| memory.get((a / 4) as usize).copied(), 4)
                .unwrap();
            assert_eq!(line.current, 30 + (index % 2) * 4);
        }
        vdlp.begin_field(0);
        assert_eq!(
            vdlp.line_order(|a| memory.get((a / 4) as usize).copied(), 4)
                .unwrap()
                .current,
            10
        );
    }

    #[test]
    fn relative_links_start_after_the_preamble_and_can_go_backwards() {
        //! Authority: US 5,502,462, Table 4 and Source-Code Section, col. 120.
        let memory = [
            0x0025_8201,
            10,
            20,
            8,
            0x0102_0304,
            0xdead_beef,
            0x0025_8001,
            30,
            40,
            (-40_i32) as u32,
        ];
        let mut vdlp = Vdlp::new(0, 0, 0);
        for expected in [10, 14, 30, 34, 10] {
            let line = vdlp
                .line_order(|a| memory.get((a / 4) as usize).copied(), 4)
                .unwrap();
            assert_eq!(line.current, expected);
        }
    }

    #[test]
    fn mode_and_dma_flags_preserve_the_download_order() {
        //! Authority: US 5,502,462, Table 1, Dmode, VRes, EnVDMA and ListLen.
        for (mode, width) in [320, 384, 512, 640, 1024].into_iter().enumerate() {
            for flags in [0, 1 << 19, 1 << 21, (1 << 19) | (1 << 21)] {
                let control = ((mode as u32) << 23) | flags | 0x0001_8600;
                let memory = [
                    control,
                    10,
                    20,
                    0x100,
                    0x0102_0304,
                    0xc000_0000,
                    0xe011_2233,
                ];
                let mut vdlp = Vdlp::new(0, 0, 0);
                let line = vdlp
                    .line_order(|a| memory.get((a / 4) as usize).copied(), 4)
                    .unwrap();
                assert_eq!(line.video_dma_enabled(), flags & (1 << 21) != 0);
                assert_eq!(
                    line.incoming_lines(),
                    if flags & (1 << 19) == 0 { 240 } else { 480 }
                );
                assert_eq!(line.pixels_per_line(), Some(width));
                assert_eq!(line.dma_control, control);
                assert_eq!(line.commands, memory[4..]);
            }
        }
    }

    #[test]
    fn chosen_nexpline_polarity_and_unreloaded_field_addresses() {
        //! Authority: US 5,502,462, Table 1, NexPline, CAValid and PAValid.
        // The two NexPline operations are specified; their 0/1 assignment is
        // this model's documented choice, rather than a hardware claim.
        for (flag, expected_previous) in [(0, 0x2040), (1 << 17, 0x1020)] {
            let memory = [
                0x0021_8001 | flag,
                0x1000,
                0x2000,
                16,
                0x0020_0000 | flag,
                7,
                9,
                0,
            ];
            let mut vdlp = Vdlp::new(0, 0, 0);
            for _ in 0..2 {
                vdlp.line_order(|a| memory.get((a / 4) as usize).copied(), 0x20)
                    .unwrap();
            }
            let line = vdlp
                .line_order(|a| memory.get((a / 4) as usize).copied(), 0x20)
                .unwrap();
            assert_eq!((line.current, line.previous), (0x1040, expected_previous));
            vdlp.begin_field(16);
            let line = vdlp
                .line_order(|a| memory.get((a / 4) as usize).copied(), 0x20)
                .unwrap();
            assert_eq!(line.current, 0x1060);
        }
    }

    #[test]
    fn malformed_lists_do_not_commit_a_partial_line() {
        //! Authority: US 5,502,462, col. 14, Table 1, documented input domain.
        // Error values and retry semantics are host policy, not hardware faults.
        let mut vdlp = Vdlp::new(0, 10, 20);
        let original = vdlp;
        assert_eq!(vdlp.line_order(|_| None, 4), Err(Error::UnmappedWord(0)));
        let memory = [0x0021_8201, 100, 200, 0];
        assert_eq!(
            vdlp.line_order(|a| memory.get((a / 4) as usize).copied(), 4),
            Err(Error::UnmappedWord(16))
        );
        for control in [1 << 31, 5 << 23, 51 << 9] {
            assert_eq!(
                vdlp.line_order(|a| Some(if a == 0 { control } else { 0 }), 4),
                Err(Error::InvalidControl(control))
            );
            assert_eq!(vdlp, original);
        }
        vdlp.begin_field(2);
        assert_eq!(
            vdlp.line_order(|_| unreachable!(), 4),
            Err(Error::UnalignedListAddress(2))
        );
    }
}
