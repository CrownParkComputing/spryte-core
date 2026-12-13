// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0

//! Authority: WO 94/10644, Tables 1.0–1.1, Table 1.4 notes, Tables 1.5–1.7.
//! Authority: WO 94/10643, Tables 1.0–1.1, Table 1.4 notes, Tables 1.5–1.7.
//!
//! CCB decoding follows the patents' SCoB format. The caller supplies the thirteen
//! descriptor words and separately fetched preambles, in hardware word order;
//! this module neither fetches memory nor runs the cel engine. Fixed point values
//! retain their fractional bits. Unselected register groups are `None`, meaning
//! retain the previous hardware value, not clear it.

/// FLAGS, with every raw bit retained, including reserved bits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Flags(pub u32);

impl Flags {
    /// Skip this cel.
    pub const SKIP: u32 = 1 << 31;
    /// Last CCB in the list.
    pub const LAST: u32 = 1 << 30;
    /// NEXTPTR is absolute; otherwise relative.
    pub const NPABS: u32 = 1 << 29;
    /// SOURCEPTR is absolute; otherwise relative.
    pub const SPABS: u32 = 1 << 28;
    /// PIPPTR is absolute; otherwise relative.
    pub const PPABS: u32 = 1 << 27;
    /// Load DX, DY, LINEDX and LINEDY.
    pub const LDSIZE: u32 = 1 << 26;
    /// Load DDX and DDY.
    pub const LDPRS: u32 = 1 << 25;
    /// Load the PPMP control word (SDK: LDPIXC).
    pub const LDPPMP: u32 = 1 << 24;
    /// Load the pen index palette (SDK: LDPLUT).
    pub const LDPIP: u32 = 1 << 23;
    /// Preambles are at the end of the CCB; otherwise at the source start.
    pub const CCBPRE: u32 = 1 << 22;
    /// Load/translate XPOS and YPOS, unless SKIP is set.
    pub const YOXY: u32 = 1 << 21;
    // The patents reserve B20:B19. SDK hardware.h names these ACSC/ALSC but
    // supplies no behaviour. Retain them without assigning rendering effects.
    pub const RESERVED: u32 = 3 << 19;
    /// Allow clockwise destination pixels.
    pub const ACW: u32 = 1 << 18;
    /// Allow counterclockwise destination pixels.
    pub const ACCW: u32 = 1 << 17;
    /// Terminate this cel when a disallowed direction is encountered.
    pub const TWD: u32 = 1 << 16;
    /// Lock the two corner engines together at a horizontal change.
    pub const LCE: u32 = 1 << 15;
    /// Allow the second corner engine to function.
    pub const ACE: u32 = 1 << 14;
    /// Local super-clipping enable, ANDed with the engine's ASCALL.
    // Patent meaning; SDK hardware.h instead marks B13 reserved. Which
    // hardware revision uses which layout is not settled by this corpus.
    pub const ASC: u32 = 1 << 13;
    /// Use only Munkee decisions, disabling full-math region fill.
    pub const MARIA: u32 = 1 << 12;
    /// XOR the PPMP A/B sources and disable its adder.
    pub const PXOR: u32 = 1 << 11;
    /// Interpret PPMP AV bits as math controls.
    pub const USEAV: u32 = 1 << 10;
    /// Packed primary source; otherwise totally literal. Secondary is literal.
    pub const PACKED: u32 = 1 << 9;
    /// D-mode override field (SDK: POVER).
    pub const DOVER: u32 = 3 << 7;
    /// Use palette subposition bits instead of engine B15POS/B0POS selectors.
    pub const PIPPOS: u32 = 1 << 6;
    /// Background cel type.
    pub const BGND: u32 = 1 << 5;
    /// No-black cel type.
    pub const NOBLK: u32 = 1 << 4;
    /// Palette address padding for sources narrower than five bits.
    pub const PIPA: u32 = 0xf;

    /// Authority: WO 94/10644, Table 1.1, FLAGS Data Structure.
    pub const fn contains(self, mask: u32) -> bool {
        self.0 & mask == mask
    }

    /// Authority: WO 94/10644, Table 1.1, ACW and ACCW.
    pub const fn allows_winding(self, winding: Winding) -> bool {
        self.contains(match winding {
            Winding::Clockwise => Self::ACW,
            Winding::Counterclockwise => Self::ACCW,
        })
    }

    /// Authority: WO 94/10644, Table 1.1, DOVER.
    pub const fn d_mode(self) -> DMode {
        match (self.0 >> 7) & 3 {
            0 => DMode::PixelDecoder,
            // The corpus gives no behaviour for 01 ("01=xx"; WO 94/10643:
            // "another signal (not yet specified)"). Reading: bit 8 is the
            // override enable and bit 7 the forced value, as 10 and 11
            // show, so with bit 8 clear the D-bit is not overridden. Shock
            // Wave draws cels with 01.
            1 => DMode::PixelDecoder,
            2 => DMode::InputA,
            _ => DMode::InputB,
        }
    }

    /// Authority: WO 94/10644, Table 1.1, PIPA.
    pub const fn palette_address_bits(self) -> u8 {
        (self.0 & Self::PIPA) as u8
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Winding {
    Clockwise,
    Counterclockwise,
}

/// CMUX selection; this does not execute the PPMP or decode its math controls.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DMode {
    PixelDecoder,
    Reserved,
    InputA,
    InputB,
}

/// A 24-bit pointer field. Relative payloads remain encoded, not resolved.
/// Table 1.4 note 1 gives REL = Target - PC - 4 but also calls it a "word
/// distance". Address units/sign extension need clarification or a hardware
/// trace before adding a resolver; this decoder preserves the 24-bit payload.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pointer {
    Absolute(u32),
    Relative(u32),
}

impl Pointer {
    /// Authority: WO 94/10644, Tables 1.0–1.1, pointer widths and ABS flags.
    const fn decode(word: u32, absolute: bool) -> Self {
        let payload = word & 0x00ff_ffff;
        if absolute {
            Self::Absolute(payload)
        } else {
            Self::Relative(payload)
        }
    }
}

/// Source-to-destination increments; no rounding or floating point conversion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SizeSlope {
    /// DX: horizontal pixel step, signed 12.20.
    pub dx: i32,
    /// DY: vertical pixel step, signed 12.20.
    pub dy: i32,
    /// LINEDX: horizontal row step, signed 16.16.
    pub line_dx: i32,
    /// LINEDY: vertical row step, signed 16.16.
    pub line_dy: i32,
}

/// Decoded register load requests, not a memory layout or engine state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ccb {
    pub flags: Flags,
    pub next_ptr: Pointer,
    pub source_ptr: Pointer,
    pub palette_ptr: Pointer,
    /// XPOS, YPOS: signed 16.16; absent when SKIP=1 or YOXY=0.
    pub position: Option<[i32; 2]>,
    pub size: Option<SizeSlope>,
    /// DDX, DDY: signed 12.20 increments to DX/DY for each successive row.
    pub perspective: Option<[i32; 2]>,
    /// PPMPC: two 16-bit control words, retained without executing pixel math.
    pub pixel_control: Option<u32>,
}

impl Ccb {
    /// Authority: WO 94/10644, Table 1.0 and Table 1.4 note 3 (SCoB loading).
    ///
    /// Decode the six mandatory words and seven optional-group words in the
    /// patents' table order. The latter are supplied as the documented burst,
    /// even for groups whose load bits are clear. Only position has an explicit
    /// SKIP gate in that passage; other groups report their load-bit requests.
    pub fn decode(words: &[u32; 13]) -> Self {
        let flags = Flags(words[0]);
        Self {
            flags,
            next_ptr: Pointer::decode(words[1], flags.contains(Flags::NPABS)),
            source_ptr: Pointer::decode(words[2], flags.contains(Flags::SPABS)),
            palette_ptr: Pointer::decode(words[3], flags.contains(Flags::PPABS)),
            position: (flags.contains(Flags::YOXY) && !flags.contains(Flags::SKIP))
                .then_some([words[4] as i32, words[5] as i32]),
            size: flags.contains(Flags::LDSIZE).then_some(SizeSlope {
                dx: words[6] as i32,
                dy: words[7] as i32,
                line_dx: words[8] as i32,
                line_dy: words[9] as i32,
            }),
            perspective: flags
                .contains(Flags::LDPRS)
                .then_some([words[10] as i32, words[11] as i32]),
            pixel_control: flags.contains(Flags::LDPPMP).then_some(words[12]),
        }
    }
}

/// Source colour selection, before the pixel processor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ColorSource {
    Palette,
    Linear,
}

/// The API declines unspecified/invalid formats; these are not hardware faults.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DecodeError {
    ReservedBpp(u8),
    InvalidLinearBpp(u8),
    MissingLiteralPreamble,
}

/// PRE1 controls, present only for totally literal sources.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiteralLayout {
    /// WOFFSET + 2 memory words per source row.
    pub row_words: u16,
    /// NOSWAP disables the engine's SWAPHV setting.
    pub no_swap: bool,
    /// TLLSB: 0=None (constant zero), 1=IPN[0], 2=IPN[4], 3=IPN[5].
    pub blue_lsb_bit: Option<u8>,
    /// Frame buffer format; also forces the two corner engines to lock.
    pub left_right: bool,
}

/// Opera §§3.6.2–3.6.3.1: IPNLSB, CFBDLSB and literal TLLSB share this selector.
pub(crate) fn blue_lsb_source(selector: u32) -> Option<u8> {
    match selector & 3 {
        0 => None,
        1 => Some(0),
        2 => Some(4),
        _ => Some(5),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Preamble {
    pub bits_per_pixel: u8,
    pub color_source: ColorSource,
    /// REP8 is effective only for linear eight-bit sources.
    pub replicate_8: bool,
    /// Decoded display rows: VCNT+1 fetch rows, doubled for 16-bit LRFORM.
    pub height: u16,
    /// Literal pixel count or the derived packed decoding span; not packed EOL.
    pub width: u16,
    pub literal: Option<LiteralLayout>,
}

impl Preamble {
    /// Authority: WO 94/10644, Tables 1.5–1.7; WO 94/10643, Tables 1.5–1.7.
    ///
    /// CCB PACKED selects the format. PRE0 B20 is documented as its duplicate;
    /// disagreement is unspecified, so this API follows CCB PACKED. Other PRE0
    /// reserved bits have no decoded effect. SDK-only PRE0 LITERAL/BGND/SKIPX
    /// meanings conflict with the patents' reserved layout and are not inferred.
    pub fn decode(flags: Flags, pre0: u32, pre1: Option<u32>) -> Result<Self, DecodeError> {
        let bpp_code = (pre0 & 7) as u8;
        let bits_per_pixel = match bpp_code {
            // Code 0 is "reserved" with "4 PIP words" and no PIN bits named
            // (Opera Hardware Specification §3.6.3.1 p.48). Reading: the
            // unpacker takes no bits for a pixel and every PIN is zero.
            // Super Street Fighter II Turbo clears the screen with such a
            // cel and Syndicate lists an empty one.
            0 => 0,
            1 => 1,
            2 => 2,
            3 => 4,
            4 => 6,
            5 => 8,
            6 => 16,
            _ => return Err(DecodeError::ReservedBpp(bpp_code)),
        };
        let color_source = if pre0 & 0x10 == 0 {
            ColorSource::Palette
        } else if matches!(bits_per_pixel, 8 | 16) {
            ColorSource::Linear
        } else {
            return Err(DecodeError::InvalidLinearBpp(bits_per_pixel));
        };
        let packed = flags.contains(Flags::PACKED);
        let literal = if packed {
            None
        } else {
            let word = pre1.ok_or(DecodeError::MissingLiteralPreamble)?;
            let offset = if matches!(bits_per_pixel, 8 | 16) {
                (word >> 16) & 0x3ff
            } else {
                word >> 24
            };
            Some(LiteralLayout {
                row_words: (offset + 2) as u16,
                no_swap: word & (1 << 14) != 0,
                blue_lsb_bit: blue_lsb_source(word >> 12),
                // Opera Hardware Specification §3.6.3.1 p.49: LRFORM is "only
                // useful for 16 BPP totally literal", and §3.7.11 says the
                // mechanism works only for a 16-bit cel. What narrower cels
                // do with the bit set is not documented; the reading taken
                // here is that the bit has no effect on them. Alone in the
                // Dark 2 draws a 1-bit cel with the bit set.
                left_right: bits_per_pixel == 16 && word & (1 << 11) != 0,
            })
        };
        Ok(Self {
            bits_per_pixel,
            color_source,
            replicate_8: color_source == ColorSource::Linear
                && bits_per_pixel == 8
                && pre0 & 8 != 0,
            // Opera §3.6.3.1 pp.48-49: VCNT counts fetched source rows.
            // LRFORM sends each row's two vertical halves to locked engines,
            // producing two display rows per fetch (§3.7.11 p.64).
            height: (((pre0 >> 6) & 0x3ff) + 1) as u16
                * if bits_per_pixel == 16 && literal.is_some_and(|layout| layout.left_right) {
                    2
                } else {
                    1
                },
            width: source_width(packed, pre1.unwrap_or(0)),
            literal,
        })
    }
}

/// Authority: WO 94/10643, Tables 1.6–1.7; WO 94/10644, "SPRYTE Packed
/// Data Formats", p.83, and preamble word two notes, pp.81–82.
///
/// Packed PRE1 is gated away. Model its decoding span as the maximum eleven-bit
/// count: (2^11 - 1) + 1. The patents independently equate the ten-bit word span
/// to 2048 positions at 16 BPP: 2^10 * 32 / 16. This is not a measured packed
/// row length or a bound on decompressed runs; EOL remains in the packed data.
/// The corpus does not explicitly prescribe a packed width-register value;
/// choosing the full span is documented in docs/modules/madam.md and the ledger.
pub const fn source_width(packed: bool, pre1: u32) -> u16 {
    if packed {
        1 << 11
    } else {
        ((pre1 & 0x7ff) + 1) as u16
    }
}

#[cfg(test)]
mod ccb_decode {
    //! Authority: WO 94/10644, Tables 1.0–1.1 and Table 1.4 note 3.
    //! Authority: WO 94/10643, Tables 1.5–1.6.

    use super::*;

    #[test]
    fn decodes_documented_fields_and_flags() {
        // Numeric fixture from Table 1.0, not built from implementation masks.
        let mut words = [
            0x7fe7_ffff,
            0xab12_3456,
            0xcd23_4567,
            0xef34_5678,
            0x0001_8000,
            0xfffe_c000, // X/Y = 1.5, -1.25 (16.16).
            0x0018_0000,
            0xfff8_0000, // DX/DY = 1.5, -0.5 (12.20).
            0x0000_8000,
            0x0002_0000, // Row steps = 0.5, 2 (16.16).
            0x0004_0000,
            0xfffc_0000, // DDX/DDY = 0.25, -0.25 (12.20).
            0x1234_abcd,
        ];
        let decoded = Ccb::decode(&words);
        assert_eq!(decoded.next_ptr, Pointer::Absolute(0x12_3456));
        assert_eq!(decoded.source_ptr, Pointer::Absolute(0x23_4567));
        assert_eq!(decoded.palette_ptr, Pointer::Absolute(0x34_5678));
        assert_eq!(decoded.position, Some([98_304, -81_920]));
        assert_eq!(
            decoded.size,
            Some(SizeSlope {
                dx: 1_572_864,
                dy: -524_288,
                line_dx: 32_768,
                line_dy: 131_072,
            })
        );
        assert_eq!(decoded.perspective, Some([262_144, -262_144]));
        assert_eq!(decoded.pixel_control, Some(0x1234_abcd));
        assert!(decoded.flags.allows_winding(Winding::Clockwise));
        assert!(decoded.flags.allows_winding(Winding::Counterclockwise));
        assert_eq!(decoded.flags.d_mode(), DMode::InputB);
        assert_eq!(decoded.flags.palette_address_bits(), 15);

        // Clear each download request independently. Unselected groups must
        // retain previous register state, represented by None, not zero loads.
        for (bit, position, size, perspective, ppmp) in [
            (21, false, true, true, true),
            (26, true, false, true, true),
            (25, true, true, false, true),
            (24, true, true, true, false),
        ] {
            words[0] = 0x7fe7_ffff & !(1 << bit);
            let cel = Ccb::decode(&words);
            assert_eq!(cel.position.is_some(), position);
            assert_eq!(cel.size.is_some(), size);
            assert_eq!(cel.perspective.is_some(), perspective);
            assert_eq!(cel.pixel_control.is_some(), ppmp);
        }
        words[0] = 0x8020_0000; // SKIP overrides YOXY.
        assert_eq!(Ccb::decode(&words).position, None);
        words[0] = 0;
        let cel = Ccb::decode(&words);
        assert_eq!(cel.next_ptr, Pointer::Relative(0x12_3456));
        assert_eq!(cel.source_ptr, Pointer::Relative(0x23_4567));
        assert_eq!(cel.palette_ptr, Pointer::Relative(0x34_5678));
        for (bit, next, source, palette) in [
            (
                29,
                Pointer::Absolute(0x12_3456),
                Pointer::Relative(0x23_4567),
                Pointer::Relative(0x34_5678),
            ),
            (
                28,
                Pointer::Relative(0x12_3456),
                Pointer::Absolute(0x23_4567),
                Pointer::Relative(0x34_5678),
            ),
            (
                27,
                Pointer::Relative(0x12_3456),
                Pointer::Relative(0x23_4567),
                Pointer::Absolute(0x34_5678),
            ),
        ] {
            words[0] = 1 << bit;
            let cel = Ccb::decode(&words);
            assert_eq!(
                (cel.next_ptr, cel.source_ptr, cel.palette_ptr),
                (next, source, palette)
            );
        }
        words[0] = 0xffff_ffff;
        assert_eq!(Ccb::decode(&words).flags.0, 0xffff_ffff);

        // FLAGS Table 1.1 independently locates every single-bit flag.
        for (bit, mask) in [
            (31, Flags::SKIP),
            (30, Flags::LAST),
            (29, Flags::NPABS),
            (28, Flags::SPABS),
            (27, Flags::PPABS),
            (26, Flags::LDSIZE),
            (25, Flags::LDPRS),
            (24, Flags::LDPPMP),
            (23, Flags::LDPIP),
            (22, Flags::CCBPRE),
            (21, Flags::YOXY),
            (18, Flags::ACW),
            (17, Flags::ACCW),
            (16, Flags::TWD),
            (15, Flags::LCE),
            (14, Flags::ACE),
            (13, Flags::ASC),
            (12, Flags::MARIA),
            (11, Flags::PXOR),
            (10, Flags::USEAV),
            (9, Flags::PACKED),
            (6, Flags::PIPPOS),
            (5, Flags::BGND),
            (4, Flags::NOBLK),
        ] {
            assert_eq!(mask, 1 << bit);
            assert!(Flags(1 << bit).contains(mask));
            assert!(!Flags(!(1 << bit)).contains(mask));
        }
        for cw in [false, true] {
            for ccw in [false, true] {
                let flags = Flags((u32::from(cw) << 18) | (u32::from(ccw) << 17));
                assert_eq!(flags.allows_winding(Winding::Clockwise), cw);
                assert_eq!(flags.allows_winding(Winding::Counterclockwise), ccw);
            }
        }
        for (bits, mode) in [
            (0, DMode::PixelDecoder),
            (1, DMode::PixelDecoder),
            (2, DMode::InputA),
            (3, DMode::InputB),
        ] {
            assert_eq!(Flags(bits << 7).d_mode(), mode);
        }
        assert_eq!(Flags::DOVER, 0x180);
        assert_eq!(Flags::RESERVED, 0x18_0000);
        assert_eq!(Flags(0xffff_fff0).palette_address_bits(), 0);
    }

    #[test]
    fn lrform_counter_counts_paired_source_rows() {
        let paired = Preamble::decode(Flags(0), 0x1dd6, Some(0x013e_193f)).unwrap();
        assert_eq!(paired.height, 240); // 120 fetched rows, two display rows each.
        assert_eq!(paired.width, 320);
        assert_eq!(paired.literal.unwrap().row_words, 320);
        assert_eq!(
            Preamble::decode(Flags(0), 0x1dd6, Some(0x013e_113f))
                .unwrap()
                .height,
            120
        );
        assert_eq!(
            Preamble::decode(Flags(0), 0xffd6, Some(0x801))
                .unwrap()
                .height,
            2048
        );
    }

    #[test]
    fn lrform_has_no_effect_below_sixteen_bits() {
        //! Authority: Opera Hardware Specification §3.6.3.1 p.49 (LRFORM
        //! "only useful for 16 BPP totally literal").
        // Alone in the Dark 2's one-bit cel: 79 rows of 68 pixels, six words
        // a row, LRFORM set.
        let cel = Preamble::decode(Flags(0), 0x1381, Some(0x043e_a843)).unwrap();
        assert_eq!(cel.bits_per_pixel, 1);
        assert_eq!((cel.width, cel.height), (68, 79));
        let layout = cel.literal.unwrap();
        assert_eq!(layout.row_words, 6);
        assert!(!layout.left_right);
    }

    #[test]
    fn preambles_select_documented_source_formats() {
        for (code, bpp) in [(1, 1), (2, 2), (3, 4), (4, 6), (5, 8), (6, 16)] {
            let source = Preamble::decode(Flags(0), code, Some(0)).unwrap();
            assert_eq!(source.bits_per_pixel, bpp);
            assert_eq!(source.color_source, ColorSource::Palette);
            assert_eq!(source.height, 1);
            assert_eq!(source.width, 1);
            assert_eq!(
                source.literal,
                Some(LiteralLayout {
                    row_words: 2,
                    no_swap: false,
                    blue_lsb_bit: None,
                    left_right: false,
                })
            );
            if bpp < 8 {
                assert_eq!(
                    Preamble::decode(Flags(0), code | 0x10, Some(0)),
                    Err(DecodeError::InvalidLinearBpp(bpp))
                );
            }
        }
        assert_eq!(
            Preamble::decode(Flags(0), 0, Some(0))
                .unwrap()
                .bits_per_pixel,
            0
        );
        assert_eq!(
            Preamble::decode(Flags(0), 7, Some(0)),
            Err(DecodeError::ReservedBpp(7))
        );
        for code in [5, 6] {
            let source =
                Preamble::decode(Flags(0), 0xffc0 | 0x18 | code, Some(0x03ff_7fff)).unwrap();
            assert_eq!(source.color_source, ColorSource::Linear);
            assert_eq!(source.replicate_8, code == 5);
            assert_eq!(source.height, if code == 6 { 2048 } else { 1024 });
            assert_eq!(source.width, 2048);
            assert_eq!(
                source.literal,
                Some(LiteralLayout {
                    row_words: 1025,
                    no_swap: true,
                    blue_lsb_bit: Some(5),
                    left_right: code == 6,
                })
            );
        }
        assert!(
            !Preamble::decode(Flags(0), 5 | 8, Some(0))
                .unwrap()
                .replicate_8
        );
        assert!(
            !Preamble::decode(Flags(0), 5 | 0x10, Some(0))
                .unwrap()
                .replicate_8
        );
        let source = Preamble::decode(Flags(0), 4, Some(0xff00_0000)).unwrap();
        assert_eq!(source.literal.unwrap().row_words, 257);
        for (selector, bit) in [(0, None), (1, Some(0)), (2, Some(4)), (3, Some(5))] {
            assert_eq!(
                Preamble::decode(Flags(0), 6, Some(selector << 12))
                    .unwrap()
                    .literal
                    .unwrap()
                    .blue_lsb_bit,
                bit
            );
        }
        assert_eq!(
            Preamble::decode(Flags(0), 6, None),
            Err(DecodeError::MissingLiteralPreamble)
        );
    }
}

#[cfg(test)]
mod packed_cel_width {
    //! Authority: WO 94/10643, Tables 1.6–1.7, pp.30–32.
    //! Authority: WO 94/10644, "SPRYTE Packed Data Formats", p.83.

    use super::*;

    #[test]
    fn derives_full_span_and_ignores_literal_count() {
        // Ten-bit word span, 32-bit words, sixteen bits per pixel (Table 1.7).
        let patent_span = (1_u16 << 10) * (32 / 16);
        assert_eq!(patent_span, 2048);
        assert_eq!(patent_span, 0x7ff + 1); // Table 1.6: eleven-bit count minus one.
        for count in 0..=0x7ff {
            assert_eq!(source_width(true, count), patent_span);
            assert_eq!(source_width(true, count | 0xffff_f800), patent_span);
            assert_eq!(source_width(false, count), (count + 1) as u16);
            assert_eq!(source_width(false, count | 0xffff_f800), (count + 1) as u16);
        }
        for code in 1..=6 {
            let packed = Preamble::decode(Flags(0x200), (1 << 20) | code, None).unwrap();
            assert_eq!(packed.width, patent_span);
            assert_eq!(packed.literal, None);
            // Packed has no PRE1. Even supplied/stale literal state is gated away.
            for stale in [0, 1, 319, 0x7ff, u32::MAX] {
                assert_eq!(
                    Preamble::decode(Flags(0x200), (1 << 20) | code, Some(stale)).unwrap(),
                    packed
                );
            }
        }
    }
}
