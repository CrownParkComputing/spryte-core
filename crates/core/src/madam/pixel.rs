// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0

//! Authority: WO 94/10643, Tables 1.1, 1.6–1.7 and description pp.37–42, Fig. 1A.
//!
//! Source unpacking and IPS inputs/outputs, before PPMP arithmetic. Words are
//! supplied in hardware bit order, without preambles. See the module page for
//! unresolved LINEAR8 wiring and the deliberately chosen serial bit convention.

use super::ccb::{ColorSource, DMode, Flags, Preamble};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sample {
    pub pin: u16,
    pub transparent: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Color {
    /// The fifteen colour bits, before downstream blue-LSB selection.
    Rgb555(u16),
    /// Table 1.6 specifies replication/zero fill but does not assign individual
    /// LINEAR8 PIN bits to RGB positions. Preserve that request without guessing.
    Linear8 { pin: u8, replicate: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pixel {
    pub color: Color,
    /// None only for LINEAR8 without DOVER: its bypassed PIP D-bit is unresolved.
    pub d: Option<bool>,
    /// Encoded alternate multiplier fields; PPMP interprets these later.
    pub multipliers: [u8; 3],
    pub transparent: bool,
    /// Preserve PIP[15:0] for downstream PIPPOS and blue-LSB selection.
    pub palette_word: Option<u16>,
    pub secondary: Option<u16>,
}

/// Host input refusals and resource bounds, not claims about hardware traps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    InvalidFormat,
    TruncatedSource,
    PixelLimit,
    InvalidPin,
    ReservedDMode,
}

/// Authority: WO 94/10643, Tables 1.6–1.7.
///
/// Decode exactly VCNT+1 rows. Packed rows terminate at EOL, never at the
/// placeholder packed width from `ccb::source_width`. The caller's per-row
/// allocation bound fails explicitly; it does not manufacture a hardware EOL.
pub fn unpack(
    preamble: Preamble,
    words: &[u32],
    max_pixels_per_row: usize,
) -> Result<Vec<Vec<Sample>>, Error> {
    validate(preamble)?;
    let bpp = usize::from(preamble.bits_per_pixel);
    let mut rows = Vec::new();
    let mut start = 0;
    // Opera Hardware Specification, §3.7.11: LRFORM's source is in frame
    // buffer format, each memory word holding two vertically adjacent pixels.
    // The corner engines lock and render the pair as two consecutive scan
    // lines (§3.9). Preamble.height already expands the VCNT fetch count to
    // display rows. The left halfword is the even (upper) line, the right
    // halfword the odd line. Without the split the engine "would have to
    // fetch the source data twice and alternately discard half of each word".
    let paired = preamble.literal.is_some_and(|layout| layout.left_right);
    let source_rows = if paired {
        preamble.height.div_ceil(2)
    } else {
        preamble.height
    };
    for _ in 0..source_rows {
        let (row_words, header_bits) = if let Some(layout) = preamble.literal {
            (usize::from(layout.row_words), 0)
        } else {
            let first = *words.get(start).ok_or(Error::TruncatedSource)?;
            if bpp <= 6 {
                (((first >> 24) as usize) + 2, 8)
            } else {
                ((((first >> 16) & 0x3ff) as usize) + 2, 16)
            }
        };
        // Table 1.6 permits cropping within a larger rectangle. Padding and
        // unused final-row words need not be present; only consumed bits do.
        let end = start.checked_add(row_words).ok_or(Error::TruncatedSource)?;
        let data = words
            .get(start..end.min(words.len()))
            .ok_or(Error::TruncatedSource)?;
        let mut bits = Bits {
            words: data,
            position: header_bits,
        };
        let mut row = Vec::new();
        let mut odd_row = Vec::new();
        if let Some(layout) = preamble.literal {
            let count = usize::from(preamble.width);
            if count > max_pixels_per_row {
                return Err(Error::PixelLimit);
            }
            row.reserve_exact(count);
            if paired {
                odd_row.reserve_exact(count);
            }
            for _ in 0..count {
                let pin = bits.read(bpp)?;
                row.push(Sample {
                    pin,
                    transparent: false,
                });
                if layout.left_right {
                    odd_row.push(Sample {
                        pin: bits.read(16)?,
                        transparent: false,
                    });
                }
            }
        } else {
            loop {
                // Table 1.7 gives the line offset a second job: it is also the
                // DMA length of the line, so the unpacker never sees bytes
                // beyond it. A line whose runs exactly fill its fetched words
                // ends at that boundary without an EOL control; observed in a
                // retail title's LINEAR16 background rows (two-word lines of
                // two packed runs, no trailing control). EOL proper only ends
                // a line early inside its word allotment.
                if bits.position == bits.words.len() * 32 {
                    break;
                }
                // Opera Hardware Specification §3.6.3.2 p.50: "This 'end of
                // data in the middle of a pixel or control packet' event will
                // cause the unpacker to be 'DONE'", and §3.7.14 lists "when
                // the unpacker runs out of data" as a source line completion.
                // So when the line's whole word allotment was fetched, a
                // packet that runs past it ends the line; pixels already
                // unpacked stand. Only a source shorter than the allotment is
                // an error.
                let whole_line = data.len() == row_words;
                let mut packet = || -> Result<bool, Error> {
                    let code = bits.read(2)?;
                    if code == 0 {
                        return Ok(false); // The count bits need not be present.
                    }
                    let count = usize::from(bits.read(6)?) + 1;
                    if count > max_pixels_per_row.saturating_sub(row.len()) {
                        return Err(Error::PixelLimit);
                    }
                    let repeated = if code == 3 { bits.read(bpp)? } else { 0 };
                    for _ in 0..count {
                        row.push(Sample {
                            pin: if code == 1 { bits.read(bpp)? } else { repeated },
                            transparent: code == 2,
                        });
                    }
                    Ok(true)
                };
                match packet() {
                    Ok(true) => {}
                    Ok(false) => break,
                    Err(Error::TruncatedSource) if whole_line => break,
                    Err(error) => return Err(error),
                }
            }
        }
        rows.push(row);
        if paired && rows.len() < usize::from(preamble.height) {
            rows.push(odd_row);
        }
        start = end;
    }
    Ok(rows)
}

/// Authority: Opera Hardware Specification, section 3.7.5 (IPN selection):
/// "If less than 5 bits have been specified, then the remaining bits
/// required to address the PIP are taken from the CCoB"; WO 94/10643,
/// Table 1.1: PIPA B3:B0 "pad the 5-bit wide PIP address input signal".
///
/// Reading: four PIPA bits and a one-bit PIN make exactly five address
/// bits, so PIPA[3:0] is taken as wired to address bits 4:1 and a wider
/// PIN replaces the low ones. Returns the bits above the PIN.
pub const fn padding(flags: Flags, bits_per_pixel: u8) -> u8 {
    if bits_per_pixel < 5 {
        (flags.palette_address_bits() << 1) >> bits_per_pixel
    } else {
        0
    }
}

/// Authority: WO 94/10643, Table 1.6 and description pp.38–42, Fig. 1A.
///
/// Palette is already fetched: 32 entries of sixteen bits. Palette RAM loading
/// and partial DMA bursts belong to the caller. For narrow PINs, `padding` is
/// the high palette-address bits from [`padding`]. It is ignored for BPP >= 5 and LINEAR sources.
pub fn decode(
    sample: Sample,
    preamble: Preamble,
    flags: Flags,
    palette: &[u16; 32],
    padding: u8,
) -> Result<Pixel, Error> {
    validate(preamble)?;
    let bpp = preamble.bits_per_pixel;
    if bpp != 16 && u32::from(sample.pin) >= (1 << bpp) {
        return Err(Error::InvalidPin);
    }
    let linear8 = preamble.color_source == ColorSource::Linear && bpp == 8;
    let palette_word = if preamble.color_source == ColorSource::Palette || linear8 {
        // Opera Hardware Specification, section 3.7.5 (IPN selection): in
        // linear 8 the D-mode bit still comes from bit 15 of the PIP output,
        // so the PIP remains addressed by the low five PIN bits even though
        // its colour output is bypassed. Sixteen-bit linear bypasses it.
        let index = if bpp < 5 {
            if padding >= (1 << (5 - bpp)) {
                return Err(Error::InvalidPin);
            }
            (u16::from(padding) << bpp) | sample.pin
        } else {
            sample.pin & 31
        };
        Some(palette[usize::from(index)])
    } else {
        None
    };
    let color = if linear8 {
        // Opera Hardware Specification, section 3.7.5: the eight-bit PIN is
        // a 3/3/2 RGB value "spread linearly across the IPN" (WO 94/10643,
        // Table 1.6); REP8 replicates the source bits into the expansion
        // bits instead of filling them with zero. Red/green grow three to
        // five bits, blue two to five.
        let pin = sample.pin;
        // MSB-first replication: the source pattern occupies the high bits
        // and its most significant bits repeat into the remaining low bits.
        let expand = |value: u16, bits: u16| {
            let base = value << (5 - bits);
            if !preamble.replicate_8 {
                return base;
            }
            let mut out = 0;
            for position in (0..5u16).rev() {
                let source = (i32::from(position) - 5).rem_euclid(i32::from(bits)) as u16;
                out |= ((value >> source) & 1) << position;
            }
            out
        };
        let red = expand(pin >> 5, 3);
        let green = expand((pin >> 2) & 7, 3);
        let blue = expand(pin & 3, 2);
        Color::Rgb555((red << 10) | (green << 5) | blue)
    } else if let Some(word) = palette_word {
        Color::Rgb555(word & 0x7fff)
    } else {
        Color::Rgb555(sample.pin & 0x7fff)
    };
    let d = match flags.d_mode() {
        DMode::InputA => Some(false),
        DMode::InputB => Some(true),
        DMode::Reserved => return Err(Error::ReservedDMode),
        DMode::PixelDecoder => match bpp {
            6 => Some(sample.pin & 32 != 0),
            16 => Some(sample.pin & 0x8000 != 0),
            _ => palette_word.map(|word| word & 0x8000 != 0),
        },
    };
    let multipliers = match bpp {
        8 => [(sample.pin >> 5) as u8; 3],
        16 => [
            ((sample.pin >> 11) & 7) as u8,
            ((sample.pin >> 8) & 7) as u8,
            ((sample.pin >> 5) & 7) as u8,
        ],
        _ => [0; 3],
    };
    // Opera Specification §§3.7.4–3.7.5: the transparent detector sees
    // the 15 colour bits after PIN selection. BGND bypasses only this
    // detector; an unpacker transparent run always inhibits the write.
    let transparent =
        sample.transparent || (color == Color::Rgb555(0) && !flags.contains(Flags::BGND));
    Ok(Pixel {
        color,
        d,
        multipliers,
        transparent,
        palette_word,
        secondary: None,
    })
}

/// Authority: WO 94/10643, Table 1.6 (valid BPP, LINEAR and LRFORM).
fn validate(preamble: Preamble) -> Result<(), Error> {
    let paired = preamble.literal.is_some_and(|layout| layout.left_right);
    let max_height = if paired { 2048 } else { 1024 };
    if !matches!(preamble.bits_per_pixel, 0 | 1 | 2 | 4 | 6 | 8 | 16)
        || (preamble.color_source == ColorSource::Linear
            && !matches!(preamble.bits_per_pixel, 8 | 16))
        || !(1..=max_height).contains(&preamble.height)
        || (paired && preamble.height & 1 != 0)
        || !(1..=2048).contains(&preamble.width)
        || (preamble.replicate_8
            && (preamble.bits_per_pixel != 8 || preamble.color_source != ColorSource::Linear))
        || preamble.literal.is_some_and(|layout| {
            layout.row_words < 2 || (layout.left_right && preamble.bits_per_pixel != 16)
        })
    {
        return Err(Error::InvalidFormat);
    }
    Ok(())
}

struct Bits<'a> {
    words: &'a [u32],
    position: usize,
}

impl Bits<'_> {
    /// Authority: WO 94/10643, Table 1.7 (successive control and PIN bits).
    ///
    /// Deliberate convention: high bits first, contiguous across word boundaries.
    /// The patent places offset bytes first but does not give a complete serial
    /// bit-wiring diagram. A known source-data hardware trace would settle it.
    fn read(&mut self, count: usize) -> Result<u16, Error> {
        if count == 0 {
            return Ok(0); // A zero-bit pixel takes nothing from the source.
        }
        let index = self.position / 32;
        let available = 32 - self.position % 32;
        let word = *self.words.get(index).ok_or(Error::TruncatedSource)?;
        let value = if count <= available {
            word >> (available - count)
        } else {
            let next = *self.words.get(index + 1).ok_or(Error::TruncatedSource)?;
            let extra = count - available;
            (word << extra) | (next >> (32 - extra))
        };
        self.position += count;
        Ok((value & ((1 << count) - 1)) as u16)
    }
}

#[cfg(test)]
mod pixel_decode {
    //! Authority: WO 94/10643, Tables 1.1, 1.6–1.7, pp.30–32, 38–42.

    use super::*;

    fn sample(pin: u16) -> Sample {
        Sample {
            pin,
            transparent: false,
        }
    }

    #[test]
    fn formats_palettes_and_packed_controls_follow_tables() {
        // Literal PIN fixtures in word order. Six-bit PINs cross bit 31/32;
        // there is no control byte in a totally literal source (Table 1.5).
        for (code, words, count, expected) in [
            (1, [0xa000_0000, 0], 3, vec![1, 0, 1]),
            (2, [0x6c00_0000, 0], 3, vec![1, 2, 3]),
            (3, [0x1af0_0000, 0], 3, vec![1, 10, 15]),
            (4, [0x0420_c414, 0x6000_0000], 6, vec![1, 2, 3, 4, 5, 6]),
            (5, [0x1234_ab00, 0], 3, vec![0x12, 0x34, 0xab]),
            (
                6,
                [0x1234_abcd, 0x8000_0000],
                3,
                vec![0x1234, 0xabcd, 0x8000],
            ),
        ] {
            let preamble = Preamble::decode(Flags(0), code, Some(count - 1)).unwrap();
            assert_eq!(
                unpack(preamble, &words, 16).unwrap(),
                vec![expected.into_iter().map(sample).collect::<Vec<_>>()]
            );
        }

        // Offset 1 means THREE words. 01/1: two literal PINs; 10/1: two
        // transparent positions; 11/2: three copies of 0x56; then 00/EOL.
        let packed = Preamble::decode(Flags(0x200), 5, None).unwrap();
        let words = [0x0001_4112, 0x3481_c256, 0];
        let mut expected = vec![sample(0x12), sample(0x34)];
        expected.extend(
            [Sample {
                transparent: true,
                ..sample(0)
            }; 2],
        );
        expected.extend([sample(0x56); 3]);
        assert_eq!(unpack(packed, &words, 7).unwrap(), vec![expected]);

        // One offset byte for <=6 BPP, then an unaligned literal run:
        // 01/2 => three six-bit PINs (1,33,63), followed immediately by EOL.
        let packed6 = Preamble::decode(Flags(0x200), 4, None).unwrap();
        assert_eq!(
            unpack(packed6, &[0x0042_061f, 0xc000_0000], 3).unwrap(),
            vec![vec![sample(1), sample(33), sample(63)]]
        );

        // EOL requires only two bits. Fourteen literal one-bit PINs end at
        // bit 30, leaving exactly two bits in the final word for EOL.
        let packed1 = Preamble::decode(Flags(0x200), 1, None).unwrap();
        assert_eq!(unpack(packed1, &[0x0000_0000], 0).unwrap(), vec![vec![]]);
        assert_eq!(
            unpack(packed1, &[0x004d_aaa8], 14).unwrap(),
            vec![vec![
                sample(1),
                sample(0),
                sample(1),
                sample(0),
                sample(1),
                sample(0),
                sample(1),
                sample(0),
                sample(1),
                sample(0),
                sample(1),
                sample(0),
                sample(1),
                sample(0)
            ]]
        );
        // Repeat/1 => two one-bit PINs; then transparent/0 => one position.
        assert_eq!(
            unpack(packed1, &[0x00c1_c000], 3).unwrap(),
            vec![vec![
                sample(1),
                sample(1),
                Sample {
                    transparent: true,
                    ..sample(0)
                }
            ]]
        );

        // Two source lines use WOFFSET+2, not the first EOL's bit position.
        let two_rows = Preamble::decode(Flags(0x200), 0x45, None).unwrap();
        assert_eq!(
            unpack(two_rows, &[0x0000_c011, 0, 0x0000_c022, 0], 1).unwrap(),
            vec![vec![sample(0x11)], vec![sample(0x22)]]
        );
        // A packed line whose runs exactly fill its WOFFSET+2 word allotment
        // ends at the word boundary without an explicit EOL control (Table 1.7).
        let packed16 = Preamble::decode(Flags(0x200), 0x16, None).unwrap();
        assert_eq!(
            unpack(packed16, &[0x0000_c112, 0x34c0_5678], 8).unwrap(),
            vec![vec![sample(0x1234), sample(0x1234), sample(0x5678)]]
        );
        let literal = Preamble::decode(Flags(0), 0x45, Some(0)).unwrap();
        assert_eq!(
            unpack(literal, &[0x1100_0000, 0xffff_ffff, 0x2200_0000], 1).unwrap(),
            vec![vec![sample(0x11)], vec![sample(0x22)]]
        );

        // PIPA[3:0] sit on address bits 4:1; the PIN replaces the low ones.
        assert_eq!(padding(Flags(0xf), 1), 15);
        assert_eq!(padding(Flags(0xa), 2), 5);
        assert_eq!(padding(Flags(0x8), 4), 1);
        assert_eq!(padding(Flags(0x7), 4), 0);
        assert_eq!(padding(Flags(0xf), 8), 0);
        // 32-entry PIP; narrow PINs supply their low address bits and the
        // caller passes the bits above them.
        let mut palette = [0; 32];
        palette[19] = 0x9234;
        palette[3] = 0x4567;
        for (code, pin, padding, color, d, mul) in [
            (1, 1, 9, 0x9234, true, [0, 0, 0]),
            (2, 3, 4, 0x9234, true, [0, 0, 0]),
            (3, 3, 1, 0x9234, true, [0, 0, 0]),
            (4, 0x23, 0, 0x4567, true, [0, 0, 0]),
            (5, 0xb3, 0, 0x9234, true, [5, 5, 5]),
            (6, 0xab13, 0, 0x9234, true, [5, 3, 0]),
        ] {
            let preamble = Preamble::decode(Flags(0), code, Some(0)).unwrap();
            let pixel = decode(sample(pin), preamble, Flags(0), &palette, padding).unwrap();
            assert_eq!(pixel.color, Color::Rgb555(color & 0x7fff));
            assert_eq!(pixel.palette_word, Some(color));
            assert_eq!(pixel.d, Some(d));
            assert_eq!(pixel.multipliers, mul);
        }
        // D is PIN[5] in six-bit mode and PIN[15] in sixteen-bit mode,
        // even when the palette's D-bit has the opposite value.
        palette[3] |= 0x8000;
        for (code, pin) in [(4, 3), (6, 19)] {
            let p = Preamble::decode(Flags(0), code, Some(0)).unwrap();
            assert_eq!(
                decode(sample(pin), p, Flags(0), &palette, 0).unwrap().d,
                Some(false)
            );
        }
        let linear16 = Preamble::decode(Flags(0), 0x16, Some(0)).unwrap();
        let pixel = decode(sample(0x9234), linear16, Flags(0), &palette, 255).unwrap();
        assert_eq!(pixel.color, Color::Rgb555(0x1234));
        assert_eq!(pixel.palette_word, None);
        assert_eq!(pixel.d, Some(true));
        assert!(
            decode(sample(0), linear16, Flags(0), &palette, 0)
                .unwrap()
                .transparent
        );
        assert!(
            !decode(sample(0), linear16, Flags(Flags::BGND), &palette, 0)
                .unwrap()
                .transparent
        );
        for replicate in [false, true] {
            let p =
                Preamble::decode(Flags(0), if replicate { 0x1d } else { 0x15 }, Some(0)).unwrap();
            let pixel = decode(sample(0xe3), p, Flags(0), &palette, 0).unwrap();
            // 0xe3 = red 111, green 000, blue 11, spread into RGB555. REP8
            // replicates source MSBs into the expansion bits; without it the
            // expansion bits are zero.
            assert_eq!(
                pixel.color,
                Color::Rgb555(if replicate {
                    (31 << 10) | 31
                } else {
                    (28 << 10) | 24
                })
            );
            // Linear 8 still answers its unforced D-bit from PIP[15]: the PIP
            // is addressed by the low five PIN bits even when LINEAR bypasses
            // its colour output.
            assert_eq!(pixel.palette_word, Some(palette[0xe3 & 31]));
            assert_eq!(pixel.d, Some(palette[0xe3 & 31] & 0x8000 != 0));
            assert_eq!(
                decode(sample(0xe3), p, Flags(0x100), &palette, 0)
                    .unwrap()
                    .d,
                Some(false)
            );
            assert_eq!(
                decode(sample(0xe3), p, Flags(0x180), &palette, 0)
                    .unwrap()
                    .d,
                Some(true)
            );
        }
        // LRFORM: the left halfword is the even line's pixel and the right
        // halfword the vertically adjacent odd line's pixel, split by the
        // unpacker into two consecutive rows (Specification, section 3.7.11).
        let paired = Preamble::decode(Flags(0), 0x16, Some(0x801)).unwrap();
        assert_eq!(
            unpack(paired, &[0x1234_abcd, 0x5678_ef01], 2).unwrap(),
            vec![
                vec![sample(0x1234), sample(0x5678)],
                vec![sample(0xabcd), sample(0xef01)]
            ]
        );
        let two_pairs = Preamble::decode(Flags(0), 0x56, Some(0x801)).unwrap();
        assert_eq!(
            unpack(
                two_pairs,
                &[0x1234_abcd, 0x5678_ef01, 0x0001_0002, 0x0003_0004],
                2
            )
            .unwrap(),
            vec![
                vec![sample(0x1234), sample(0x5678)],
                vec![sample(0xabcd), sample(0xef01)],
                vec![sample(1), sample(3)],
                vec![sample(2), sample(4)],
            ]
        );
        assert_eq!(
            unpack(
                Preamble {
                    height: 3,
                    ..two_pairs
                },
                &[0; 4],
                2
            ),
            Err(Error::InvalidFormat)
        );
    }

    #[test]
    fn a_packet_that_runs_past_the_line_ends_the_line() {
        //! Authority: Opera Hardware Specification §3.6.3.2 p.50.
        // One-bit packed line of two words: offset 0, then a literal run of
        // 64 pixels of which only 16 bits remain in the line's allotment.
        let p = Preamble::decode(Flags(0x200), 1, None).unwrap();
        let rows = unpack(p, &[0x007f_ffff, 0x0000_ffff], 2048).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].len(), 48);
        assert!(rows[0][..16].iter().all(|sample| sample.pin == 1));
        assert!(rows[0][16..32].iter().all(|sample| sample.pin == 0));
        assert!(rows[0][32..].iter().all(|sample| sample.pin == 1));
    }

    #[test]
    fn packed_eol_limits_and_truncation_are_explicit() {
        let p = Preamble::decode(Flags(0x200), 5, None).unwrap();
        assert_eq!(unpack(p, &[0x0000_4112], 8), Err(Error::TruncatedSource));
        assert_eq!(unpack(p, &[0x0000_8112], 1), Err(Error::PixelLimit));
        assert_eq!(
            unpack(p, &[0x0000_4112, 0x3400_0000], 1),
            Err(Error::PixelLimit)
        );

        // Thirty-three repeat/63 packets expand to 2112 pixels: PRE1's
        // absent 2048-position literal count must never truncate packed runs.
        let mut words = vec![0x0012_ffff]; // Twenty words; offset+2 covers data.
        words.extend([0xffff_ffff; 16]);
        words.push(0x0000_0000);
        assert_eq!(unpack(p, &words, 2200).unwrap()[0].len(), 2112);
        assert_eq!(unpack(p, &words, 2048), Err(Error::PixelLimit));
        let p = Preamble::decode(Flags(0), 1, Some(0)).unwrap();
        assert_eq!(
            decode(sample(2), p, Flags(0), &[0; 32], 0),
            Err(Error::InvalidPin)
        );
        assert_eq!(
            decode(sample(0), p, Flags(0), &[0; 32], 16),
            Err(Error::InvalidPin)
        );
        // DOVER 01 leaves the decoder's D-bit in charge, as 00 does.
        assert_eq!(
            decode(sample(0), p, Flags(0x80), &[0; 32], 0),
            decode(sample(0), p, Flags(0), &[0; 32], 0)
        );
    }
}
