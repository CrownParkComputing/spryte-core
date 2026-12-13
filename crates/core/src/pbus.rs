// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0

//! Authority: WO 94/10636, Detailed Description, pp.17–24 and Fig.4.
//! Opera Hardware Specification §§3.19.3,3.19.5–3.19.6, pp.98–99,
//! supplies the distinct production baseline control-pad report.
//!
//! Logical input stream; callers load at the scan-line 8/9 boundary and
//! shift from line 17. Clock waveforms, DMA and analog audio are not modelled.

/// The described embodiment transfers at most 448 bits per field (p.17).
pub const FIELD_BITS: usize = 448;

/// Low nibble in transmission order: down, up, right, left, all inverted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Stick {
    #[default]
    Centre = 0b1111,
    Up = 0b1101,
    Down = 0b1110,
    Right = 0b1011,
    Left = 0b0111,
    UpRight = 0b1001,
    UpLeft = 0b0101,
    DownRight = 0b1010,
    DownLeft = 0b0110,
    /// Wire sequence 1100, the explicit escape code (p.23).
    Escape = 0b0011,
}

/// The patent's eight-bit joystick, with true meaning pressed.
/// No analog axes or additional pad buttons are specified.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pad {
    pub stick: Stick,
    pub switch_2: bool,
    pub switch_1: bool,
    pub fire_2: bool,
    pub fire_1: bool,
}

impl Pad {
    pub fn report(self) -> Report {
        //! Authority: WO 94/10636, Detailed Description, pp.18,22–23.
        let buttons = u8::from(self.switch_2) << 4
            | u8::from(self.switch_1) << 5
            | u8::from(self.fire_2) << 6
            | u8::from(self.fire_1) << 7;
        let byte = self.stick as u8 | (!buttons & 0xf0);
        Report {
            bits: (0..8).map(|bit| byte & (1 << bit) != 0).collect(),
        }
    }
}

/// Production baseline pad, distinct from the patent's earlier joystick.
/// Authority: Opera Hardware Specification, §§3.19.3,3.19.6, pp.98–99.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ControlPad {
    pub stick: Stick,
    pub a: bool,
    pub b: bool,
    pub c: bool,
    pub play: bool,
    pub stop: bool,
    pub right_shift: bool,
    pub left_shift: bool,
}

impl ControlPad {
    pub fn report(self) -> Report {
        // §3.19.6 gives transmission order; §3.19.3 makes pressed bits one.
        let directions = !(self.stick as u8);
        Report {
            bits: vec![
                true,
                false,
                false,
                directions & 1 != 0,
                directions & 2 != 0,
                directions & 4 != 0,
                directions & 8 != 0,
                self.a,
                self.b,
                self.c,
                self.play,
                self.stop,
                self.right_shift,
                self.left_shift,
                false,
                false,
            ],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExtensionKind {
    Glasses,
    /// Gun, steering wheel, mouse or keyboard share this prefix.
    Pointer,
    Expansion,
}

/// Bits in wire order. Report lengths beyond the basic pad are caller supplied:
/// the patent gives prefixes, but no complete extension format/length table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    bits: Vec<bool>,
}

impl Report {
    /// Opera Hardware Specification §3.19.5, p.99: all ones means no device.
    pub fn no_device() -> Self {
        Self {
            bits: vec![true; 8],
        }
    }

    /// `escape_bit` is the raw fifth bit: its active polarity is not specified.
    /// Payload includes any additional identification bits; no padding is added.
    pub fn extension(
        kind: ExtensionKind,
        escape_bit: bool,
        payload: &[bool],
    ) -> Result<Self, &'static str> {
        //! Authority: WO 94/10636, Detailed Description, pp.21–23.
        // Each device sends at least eight bits. Reject incomplete reports or
        // reports exceeding a field, rather than inventing padding/truncation.
        if !(3..=FIELD_BITS - 5).contains(&payload.len()) {
            return Err("extension must contain 8..=448 bits including its header");
        }
        let mut bits = match kind {
            ExtensionKind::Glasses => vec![false, false, false, true],
            ExtensionKind::Pointer => vec![false, false, true, false],
            ExtensionKind::Expansion => vec![false, false, true, true],
        };
        bits.push(escape_bit);
        bits.extend_from_slice(payload);
        Ok(Self { bits })
    }

    pub fn bits(&self) -> &[bool] {
        //! Authority: WO 94/10636, Detailed Description, pp.18,22–24.
        &self.bits
    }
}

/// Snapshot of device shift registers, nearest the host first. Devices have
/// positions/bit offsets, not numeric selection addresses in this patent.
#[derive(Clone)]
pub struct Chain {
    bits: [bool; FIELD_BITS],
    next: usize,
}

impl Chain {
    pub fn load(reports: &[Report]) -> Result<Self, &'static str> {
        //! Authority: WO 94/10636, Detailed Description, pp.17–18,21–24; Fig.4.
        let mut chain = Self {
            bits: [false; FIELD_BITS],
            next: 0,
        };
        let mut offset = 0;
        for report in reports {
            if report.bits.len() > FIELD_BITS - offset {
                // The patent gives no over-capacity behaviour; reject it.
                return Err("reports exceed the 448-bit field");
            }
            chain.bits[offset..offset + report.bits.len()].copy_from_slice(&report.bits);
            offset += report.bits.len();
        }
        Ok(chain)
    }

    /// One logical serial bit. All-zero host output is harmless to these pads;
    /// output commands to other devices are outside this input-only model.
    pub fn shift(&mut self) -> bool {
        //! Authority: WO 94/10636, Detailed Description, pp.18,22–24.
        // Trailing nulls/end-of-input are documented, but the open chain's
        // electrical idle level is not. Choose zero, including after a field.
        let bit = self.bits.get(self.next).copied().unwrap_or(false);
        self.next = (self.next + 1).min(FIELD_BITS);
        bit
    }
}

#[cfg(test)]
mod pad {
    use super::*;

    #[test]
    fn baseline_pad_has_the_documented_id_and_independent_buttons() {
        let word = |pad: ControlPad| {
            pad.report()
                .bits()
                .iter()
                .fold(0u16, |n, &bit| (n << 1) | u16::from(bit))
        };
        assert_eq!(ControlPad::default().report().bits().len(), 16);
        assert_eq!(word(ControlPad::default()), 0x8000);
        for (pad, expected) in [
            (
                ControlPad {
                    stick: Stick::Down,
                    ..ControlPad::default()
                },
                0x9000,
            ),
            (
                ControlPad {
                    stick: Stick::Up,
                    ..ControlPad::default()
                },
                0x8800,
            ),
            (
                ControlPad {
                    stick: Stick::Right,
                    ..ControlPad::default()
                },
                0x8400,
            ),
            (
                ControlPad {
                    stick: Stick::Left,
                    ..ControlPad::default()
                },
                0x8200,
            ),
            (
                ControlPad {
                    a: true,
                    ..ControlPad::default()
                },
                0x8100,
            ),
            (
                ControlPad {
                    b: true,
                    ..ControlPad::default()
                },
                0x8080,
            ),
            (
                ControlPad {
                    c: true,
                    ..ControlPad::default()
                },
                0x8040,
            ),
            (
                ControlPad {
                    play: true,
                    ..ControlPad::default()
                },
                0x8020,
            ),
            (
                ControlPad {
                    stop: true,
                    ..ControlPad::default()
                },
                0x8010,
            ),
            (
                ControlPad {
                    right_shift: true,
                    ..ControlPad::default()
                },
                0x8008,
            ),
            (
                ControlPad {
                    left_shift: true,
                    ..ControlPad::default()
                },
                0x8004,
            ),
        ] {
            assert_eq!(word(pad), expected);
        }
        assert_eq!(Report::no_device().bits(), &[true; 8]);
    }

    #[test]
    fn reports_are_inverted_lsb_first_and_chained() {
        //! Authority: WO 94/10636, Detailed Description, pp.17–18,21–24.
        // Expected wire nibbles read directly from pp.22–23, in time order.
        for (stick, expected) in [
            (Stick::Centre, [true, true, true, true]),
            (Stick::Up, [true, false, true, true]),
            (Stick::Down, [false, true, true, true]),
            (Stick::Right, [true, true, false, true]),
            (Stick::Left, [true, true, true, false]),
            (Stick::UpRight, [true, false, false, true]),
            (Stick::UpLeft, [true, false, true, false]),
            (Stick::DownRight, [false, true, false, true]),
            (Stick::DownLeft, [false, true, true, false]),
            (Stick::Escape, [true, true, false, false]),
        ] {
            let report = Pad {
                stick,
                ..Pad::default()
            }
            .report();
            assert_eq!(&report.bits()[..4], &expected);
            assert_eq!(&report.bits()[4..], &[true; 4]);
        }
        for (switch_2, switch_1, fire_2, fire_1, expected) in [
            (true, false, false, false, [false, true, true, true]),
            (false, true, false, false, [true, false, true, true]),
            (false, false, true, false, [true, true, false, true]),
            (false, false, false, true, [true, true, true, false]),
        ] {
            let report = Pad {
                switch_2,
                switch_1,
                fire_2,
                fire_1,
                ..Pad::default()
            }
            .report();
            assert_eq!(&report.bits()[4..], &expected);
        }
        for (kind, prefix) in [
            (ExtensionKind::Glasses, [false, false, false, true]),
            (ExtensionKind::Pointer, [false, false, true, false]),
            (ExtensionKind::Expansion, [false, false, true, true]),
        ] {
            let report = Report::extension(kind, true, &[true, false, true]).unwrap();
            assert_eq!(&report.bits()[..4], &prefix);
            assert_eq!(&report.bits()[4..], &[true, true, false, true]);
        }
        let first = Pad {
            stick: Stick::DownRight,
            switch_2: true,
            fire_2: true,
            ..Pad::default()
        }
        .report();
        let extension =
            Report::extension(ExtensionKind::Expansion, false, &[true, false, true, true]).unwrap();
        let mut chain = Chain::load(&[first, extension, Pad::default().report()]).unwrap();
        let expected = [
            false, true, false, true, false, true, false, true, false, false, true, true, false,
            true, false, true, true, true, true, true, true, true, true, true, true,
        ];
        for bit in expected {
            assert_eq!(chain.shift(), bit);
        }
        for _ in expected.len()..FIELD_BITS + 8 {
            assert!(!chain.shift());
        }
        // The loaded register snapshot survives subsequent host input changes.
        let mut pad = Pad::default();
        let mut chain = Chain::load(&[pad.report()]).unwrap();
        pad.fire_1 = true;
        assert!(!pad.report().bits()[7]);
        for _ in 0..8 {
            assert!(chain.shift());
        }
        let reports = vec![Pad::default().report(); 56];
        let mut full = Chain::load(&reports).unwrap();
        for _ in 0..448 {
            assert!(full.shift());
        }
        assert!(!full.shift());
        assert!(Chain::load(&vec![Pad::default().report(); 57]).is_err());
        assert!(Report::extension(ExtensionKind::Expansion, false, &[false; 2]).is_err());
        assert!(Report::extension(ExtensionKind::Expansion, false, &[false; 444]).is_err());
        let mut empty = Chain::load(&[]).unwrap();
        for _ in 0..8 {
            assert!(!empty.shift());
        }
    }
}
