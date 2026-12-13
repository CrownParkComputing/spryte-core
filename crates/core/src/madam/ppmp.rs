// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0

//! Authority: WO 94/10643, Tables 1.2–1.3, printed pp.26–27; claim 23,
//! printed pp.83–84; Figs. 1B, 2A and 2B, drawing sheets 2/4, 3/4 and 4/4,
//! PDF pp.92–94; the pixel-processor description, printed pp.48–62.
//! Authority: Opera Hardware Addresses, 1993-10-20, section 2.1, p.12
//! (PPMPC at x'0120') and p.17.
//!
//! The pixel processor: one decoded source pixel in, one framebuffer word
//! out. The corpus describes one pipeline per colour component, so this
//! module runs the three pipes of a single pixel and joins their outputs
//! into the oPEN colour field. It does not fetch memory, load the palette,
//! walk the cel list, choose the subposition bits or write the framebuffer.
//!
//! The palette is not a separate input: `pixel::decode` has already resolved
//! the PIP entry into the pixel's colour, D-bit and multiplier fields. The
//! corpus's Source-B data is frame-buffer data, and reaches this routine
//! through the decoded pixel's `secondary` field.

use super::ccb::{DMode, Flags};
use super::pixel::{Color, Pixel};

/// The decoded fields of one sixteen-bit half of the PPMP control word.
///
/// Authority: WO 94/10643, Table 1.2, printed p.26.
///
/// Table 1.2 numbers the upper half's fields B31:B16 and says the lower half
/// "has identical structure", so the same positions apply inside each half
/// of the thirty-two-bit PPMPC word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Half {
    /// B31, S1: zero uses the IPN (Source A), one uses the cFB data
    /// (Source B).
    pub source_b: bool,
    /// B30:B29, MS: the multiply-factor selector. Zero selects MxF, one MUL,
    /// two IPNM and three the reserved "xx" default.
    pub multiplier_select: u8,
    /// B28:B26, MxF: the multiply factor, encoded zero to seven for times
    /// one to eight.
    pub multiply_factor: u8,
    /// B25:B24, Dv1: the first divide-by scaling factor. One divides by two,
    /// two by four, three by eight and zero by sixteen.
    pub first_divide: u8,
    /// B23:B22, S2: the secondary input selector.
    pub secondary_select: u8,
    /// B21:B17, AV: the adder value.
    pub adder_value: u8,
    /// B16, Dv2: the post-addition divider. One divides by two.
    pub third_divide: bool,
}

impl Half {
    /// Authority: WO 94/10643, Table 1.2, printed p.26.
    pub const fn decode(word: u16) -> Self {
        Self {
            source_b: word & 0x8000 != 0,
            multiplier_select: ((word >> 13) & 3) as u8,
            multiply_factor: ((word >> 10) & 7) as u8,
            first_divide: ((word >> 8) & 3) as u8,
            secondary_select: ((word >> 6) & 3) as u8,
            adder_value: ((word >> 1) & 0x1f) as u8,
            third_divide: word & 1 != 0,
        }
    }
}

/// The UV0:4 control signal, which the AV word supplies when USEAV is set.
///
/// Authority: WO 94/10643, Table 1.3, printed p.27; the selector 213
/// description, printed p.56; drawing sheet 4/4.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Uv {
    /// UV0, AV0: negate the right side and set the adder's carry-in.
    pub negate: bool,
    /// UV1, AV1: sign-extend the right side.
    pub xtend: bool,
    /// UV2, AV2: disable the wrap limiter.
    pub clip: bool,
    /// UV3:UV4, AV3:AV4: the right-side divider select, zero to three.
    pub divide: u8,
}

/// The value the pixel processor produces for one source pixel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value {
    /// The colour field of the sixteen-bit oPEN word: red in bits 14:10,
    /// green in 9:5 and blue in 4:0. The subposition bits are chosen by the
    /// engine control word and are not the PPMP's output.
    Rgb555(u16),
    /// An eight-bit source value, for a source the corpus does not resolve
    /// into the three five-bit components.
    Linear8(u8),
}

/// What the pixel processor produced for one source pixel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Output {
    /// The value for the framebuffer.
    pub value: Value,
    /// The pixel is transparent and is not written at all.
    pub transparent: bool,
}

/// Host refusals, not hardware exception conditions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// The D-mode override is the reserved `01` selection.
    ReservedDMode,
    /// The pixel carries no D-bit, so no control half can be selected.
    MissingD,
    /// The right-side divider's reserved `11` selection.
    ReservedDivide,
    /// The controls select the B side and the pixel carries no B-side data.
    MissingSourceB,
}

/// Authority: WO 94/10643, Tables 1.1–1.2, printed pp.25–26; Fig. 1B,
/// drawing sheet 2/4; DMUX/CMUX description, printed pp.33–34 (PDF pp.35–36).
///
/// Opera Hardware Specification §3.6.2, pp.45–46: D=0 selects bits 15:0,
/// D=1 selects bits 31:16. DOVER can force either mode.
pub(crate) fn select_half(pixel: &Pixel, mode: DMode, control: u32) -> Result<Half, Error> {
    let high = match mode {
        DMode::PixelDecoder => pixel.d.ok_or(Error::MissingD)?,
        DMode::InputA => false,
        DMode::InputB => true,
        DMode::Reserved => return Err(Error::ReservedDMode),
    };
    let word = if high {
        (control >> 16) as u16
    } else {
        control as u16
    };
    Ok(Half::decode(word))
}

/// Authority: WO 94/10643, Table 1.3, printed p.27; printed p.56.
///
/// With USEAV clear, selector 213 "uses a set of fixed default values (e.g.,
/// all zeroes) for UV as its output". With USEAV set, the AV word supplies
/// UV0:UV4. AV3:AV4 = `11` is the reserved divider selection and is refused.
fn uv_signals(flags: Flags, half: Half) -> Result<Uv, Error> {
    if !flags.contains(Flags::USEAV) {
        return Ok(Uv {
            negate: false,
            xtend: false,
            clip: false,
            divide: 0,
        });
    }
    let av = half.adder_value;
    let divide = (av >> 3) & 3;
    if divide == 3 {
        return Err(Error::ReservedDivide);
    }
    Ok(Uv {
        negate: av & 1 != 0,
        xtend: av & 2 != 0,
        clip: av & 4 != 0,
        divide,
    })
}

/// One colour component's inputs to the pipe.
///
/// Authority: WO 94/10643, Fig. 2A, drawing sheet 3/4; the IPN code
/// structure 155, printed p.39.
#[derive(Clone, Copy, Debug)]
struct Component {
    /// The five-bit Source-A component: R_I, G_I or B_I.
    source_a: u8,
    /// The five-bit Source-B component: R_O, G_O or B_O.
    source_b: Option<u8>,
    /// The three most-significant bits of the Source-A component: IPNM.
    ipnm: u8,
    /// The three-bit alternate multiplier field: MUL.
    mul: u8,
}

/// Authority: WO 94/10643, claim 23, printed pp.83–84; Figs. 2A and 2B,
/// drawing sheets 3/4 and 4/4; the description, printed pp.48–62.
///
/// One component's journey through the pipe: primary input, multiply factor,
/// multiply, first divide, secondary select and second divide, combine,
/// third divide, wrap limit.
fn pipe(component: Component, half: Half, uv: Uv, pxor: bool) -> Result<u8, Error> {
    // Primary input: the first input selector 211.
    let primary = if half.source_b {
        component.source_b.ok_or(Error::MissingSourceB)?
    } else {
        component.source_a
    };

    // Multiply factor: the multiply-factor selector 222.
    let code = match half.multiplier_select {
        0 => half.multiply_factor,
        1 => component.mul,
        2 => component.ipnm,
        // Table 1.2 calls this selection "xx (multiply by default value,
        // 1 or 0)" and does not say which. Deliberate choice: the neutral
        // factor, so the pipeline still passes the source through.
        _ => 0,
    };
    // The MV signal "represents a multiplying factor in the integer range,
    // one to eight", and Table 1.2 encodes MxF zero to seven as times one
    // to eight, so the three-bit code counts from one.
    let factor = u16::from(code) + 1;

    // Multiplier 225: the eight-bit product, with the least significant bit
    // always forced to zero. The first divider shifts right by at least one,
    // so that bit is never observed.
    let product = (u16::from(primary) * factor) & 0xfe;

    // First divider 231: a right shift by one to four bit positions. Dv1
    // selects the shift directly, except that its zero selects sixteen.
    let shift = if half.first_divide == 0 {
        4
    } else {
        u32::from(half.first_divide)
    };
    let left = product >> shift;

    // Secondary input selector 212, then the right-side divider 233.
    let secondary = match half.secondary_select {
        0 => 0,
        1 => u16::from(half.adder_value),
        2 => u16::from(component.source_b.ok_or(Error::MissingSourceB)?),
        _ => u16::from(component.source_a),
    };
    let right = secondary >> u32::from(uv.divide);

    // Combine: the OR gates 243 and the XOR gates 240. PXOR zeroes the
    // adder's A port and passes the five least-significant bits of the left
    // side to the exclusive OR instead.
    let gated = if pxor { left & 0x1f } else { 0 };
    let inverted = gated | if uv.negate { 0x1f } else { 0 };
    let exclusive = inverted ^ right;

    // Register 253: the sign bit of the adder's B port.
    let sign = (uv.xtend && (exclusive & 0x10) != 0) || (!uv.xtend && uv.negate);
    let sign_bit = if sign { 1u16 } else { 0 };

    // Adder 260: register 251 at port A, register 252 at port B.
    let a = if pxor { 0 } else { left };
    let b = (sign_bit << 6) | (sign_bit << 5) | exclusive;
    let carry = if uv.negate { 1u16 } else { 0 };
    let sum = a + b + carry;

    // Third divider 270: a right shift by one position, or none.
    let scaled = if half.third_divide { sum >> 1 } else { sum };

    // Wrap limiter 280, with the clip-logic unit 285. CLIP+/- is the adder
    // output's most significant bit together with a zero sign bit.
    let negative = (sum & 0x80) != 0;
    let limited = if uv.clip {
        scaled & 0x1f
    } else if negative && !sign {
        if scaled > 31 {
            31
        } else {
            scaled & 0x1f
        }
    } else if negative {
        0
    } else {
        scaled & 0x1f
    };
    Ok(limited as u8)
}

pub fn process(pixel: &Pixel, flags: Flags, control: u32) -> Result<Output, Error> {
    //! Authority: WO 94/10643, Tables 1.2–1.3, printed pp.26–27; claim 23,
    //! printed pp.83–84; Figs. 1B, 2A and 2B, drawing sheets 2/4, 3/4 and 4/4;
    //! the pixel-processor description, printed pp.48–62.
    //!
    //! Run one decoded source pixel through the three colour pipes and join
    //! their outputs into the oPEN colour field. The transparent flag is the
    //! source pixel's own; the corpus's palette-induced transparency bit lives
    //! in the IPS output and not in the sixteen-bit palette entry this routine
    //! can see.
    //!
    //! The multiplier's width description is ambiguous: seven physical signal
    //! lines represent an eight-bit product, with bit zero forced to zero and
    //! no wire needed for it because divider 231 discards it (printed p.50).
    //! Preserve that eight-bit numeric range as bits 7:1 with bit zero implicit,
    //! rather than narrowing the numeric product to seven bits. This supports
    //! the documented integer factors one through eight and 1/8 through 8/8
    //! scaling (printed pp.50–51). The ledger records this wiring interpretation.
    //! MS=11's unspecified default factor is deliberately one.
    //!
    //! Authority: WO 94/10643, Table 1.4 note 2: standalone B0POS=2 assumption.
    process_with_blue_lsb(pixel, flags, control, true)
}

pub(crate) fn process_with_blue_lsb(
    pixel: &Pixel,
    flags: Flags,
    control: u32,
    blue_lsb_is_color: bool,
) -> Result<Output, Error> {
    //! Authority: WO 94/10643, Tables 1.2–1.4, claim 23, printed pp.49,62.
    //! The engine supplies whether B0POS uses the blue arithmetic LSB as colour.
    // The reserved D-mode override is refused whatever the source is.
    let mode = flags.d_mode();
    if mode == DMode::Reserved {
        return Err(Error::ReservedDMode);
    }
    let color = match pixel.color {
        Color::Rgb555(word) => word,
        // A LINEAR8 source is not resolved into the three five-bit
        // components by the corpus, so no pipe arithmetic is possible and
        // the eight-bit value is carried through unchanged.
        Color::Linear8 { pin, .. } => {
            return Ok(Output {
                value: Value::Linear8(pin),
                transparent: pixel.transparent,
            });
        }
    };
    let half = select_half(pixel, mode, control)?;
    let uv = uv_signals(flags, half)?;
    let pxor = flags.contains(Flags::PXOR);

    // 0x1f00 multiplies by eight, divides by eight, and adds zero.
    let mut word = if half == Half::decode(0x1f00) && !pxor {
        color & 0x7fff
    } else {
        let source_a = [
            ((color >> 10) & 0x1f) as u8,
            ((color >> 5) & 0x1f) as u8,
            (color & 0x1f) as u8,
        ];
        let source_b = pixel.secondary.map(|word| {
            [
                ((word >> 10) & 0x1f) as u8,
                ((word >> 5) & 0x1f) as u8,
                (word & 0x1f) as u8,
            ]
        });

        let mut components = [0u8; 3];
        for (index, component) in components.iter_mut().enumerate() {
            let pipe_input = Component {
                source_a: source_a[index],
                source_b: source_b.map(|values| values[index]),
                ipnm: source_a[index] >> 2,
                mul: pixel.multipliers[index],
            };
            *component = pipe(pipe_input, half, uv, pxor)?;
        }

        (u16::from(components[0]) << 10)
            | (u16::from(components[1]) << 5)
            | u16::from(components[2])
    };
    // Black converter 295: detector 296 sees zero in all selected colour bits
    // and the converter inverts the least significant bit of oPENR.
    let color_mask = if blue_lsb_is_color { 0x7fff } else { 0x7ffe };
    if black_conversion(flags) && word & color_mask == 0 {
        word |= 1 << 10;
    }
    Ok(Output {
        value: Value::Rgb555(word),
        transparent: pixel.transparent,
    })
}

/// Authority: WO 94/10643, Table 1.1, printed p.25; the black-converter
/// description, printed pp.49 and 62.
///
/// The black converter is "selectively enabled ... when special background
/// effects are desired", and the flag table calls BGND the "background
/// SPRYTE type" and NOBLK the "no black SPRYTE type". Deliberate reading:
/// the converter runs for a background cel that is not a no-black cel. The
/// corpus never joins these flags to the converter's enable, so a flag
/// truth table or a hardware trace would settle it.
fn black_conversion(flags: Flags) -> bool {
    flags.contains(Flags::BGND) && !flags.contains(Flags::NOBLK)
}

#[cfg(test)]
mod ppmp_pipeline {
    //! Authority: WO 94/10643, Tables 1.2–1.3, printed pp.26–27; claim 23,
    //! printed pp.83–84; Figs. 2A–2B, drawing sheets 3/4 and 4/4; the
    //! pixel-processor description, printed pp.48–62.

    use super::*;

    /// Authority: WO 94/10643, Table 1.2, printed p.26.
    ///
    /// Build one control half at the bit positions Table 1.2 gives, so the
    /// fixtures do not depend on the decoder's own shifts.
    fn control(source_b: bool, ms: u8, mxf: u8, dv1: u8, s2: u8, av: u8, dv2: bool) -> u32 {
        let mut word = 0u32;
        if source_b {
            word |= 1 << 31;
        }
        word |= u32::from(ms & 3) << 29;
        word |= u32::from(mxf & 7) << 26;
        word |= u32::from(dv1 & 3) << 24;
        word |= u32::from(s2 & 3) << 22;
        word |= u32::from(av & 0x1f) << 17;
        if dv2 {
            word |= 1 << 16;
        }
        word
    }

    /// Opera §3.6.2. The fixtures encode each control in the upper 16 bits.
    fn ppmpc(mode0: u32, mode1: u32) -> u32 {
        (mode0 >> 16) | (mode1 & 0xffff_0000)
    }

    /// Authority: WO 94/10643, Fig. 2A, drawing sheet 3/4.
    ///
    /// A source pixel whose red component is `value` and whose green and
    /// blue components are zero.
    fn source(value: u8) -> Pixel {
        let colour = u16::from(value) << 10;
        Pixel {
            color: Color::Rgb555(colour),
            d: Some(false),
            multipliers: [0; 3],
            transparent: false,
            palette_word: Some(colour),
            secondary: None,
        }
    }

    /// The value of one processed pixel, when it is not transparent.
    fn word(pixel: &Pixel, flags: Flags, control: u32) -> u16 {
        let output = process(pixel, flags, control).unwrap();
        assert!(!output.transparent);
        match output.value {
            Value::Rgb555(word) => word,
            other => panic!("expected an RGB555 value, got {other:?}"),
        }
    }

    #[test]
    fn mode_zero_draws_the_source_and_mode_one_averages_the_framebuffer() {
        // Literal PIXC: lower 0x1f00 copies the source, upper 0x1f81 averages it with CFBD.
        let control = 0x1f81_1f00;
        let mut pixel = source(24);
        pixel.secondary = Some(8 << 10);
        assert_eq!(word(&pixel, Flags(0), control), 24 << 10);
        pixel.d = Some(true);
        assert_eq!(word(&pixel, Flags(0), control), 16 << 10);
        assert_eq!(word(&pixel, Flags(2 << 7), control), 24 << 10);
        pixel.d = Some(false);
        assert_eq!(word(&pixel, Flags(3 << 7), control), 16 << 10);
    }

    #[test]
    fn control_fields_scaling_and_limits_follow_the_patent() {
        // Table 1.2's field positions. Every combination of the two-bit and
        // three-bit fields decodes back to itself.
        let half = Half::decode((control(true, 3, 7, 2, 3, 0x15, true) >> 16) as u16);
        assert!(half.source_b);
        assert_eq!(half.multiplier_select, 3);
        assert_eq!(half.multiply_factor, 7);
        assert_eq!(half.first_divide, 2);
        assert_eq!(half.secondary_select, 3);
        assert_eq!(half.adder_value, 0x15);
        assert!(half.third_divide);
        for ms in 0..4u8 {
            for mxf in 0..8u8 {
                for dv1 in 0..4u8 {
                    for s2 in 0..4u8 {
                        for av in 0..32u8 {
                            for source_b in [false, true] {
                                for dv2 in [false, true] {
                                    let word = control(source_b, ms, mxf, dv1, s2, av, dv2);
                                    let half = Half::decode((word >> 16) as u16);
                                    assert_eq!(half.source_b, source_b);
                                    assert_eq!(half.multiplier_select, ms);
                                    assert_eq!(half.multiply_factor, mxf);
                                    assert_eq!(half.first_divide, dv1);
                                    assert_eq!(half.secondary_select, s2);
                                    assert_eq!(half.adder_value, av);
                                    assert_eq!(half.third_divide, dv2);
                                }
                            }
                        }
                    }
                }
            }
        }

        let flags = Flags(0);

        // The scaling factors. MxF selects times one to eight and the first
        // divider divides by eight, so the documented factors run from one
        // eighth to eight eighths.
        for mxf in 0..8u8 {
            let control = ppmpc(control(false, 0, mxf, 3, 0, 0, false), 0);
            assert_eq!(
                word(&source(31), flags, control),
                (31u16 * u16::from(mxf + 1) / 8) << 10,
                "MxF {mxf} must scale 31 by {} over eight",
                mxf + 1
            );
        }
        // The first divider's own four encodings: two, four, eight, sixteen.
        for (dv1, expected) in [(1u8, 15u16), (2, 7), (3, 3), (0, 1)] {
            let control = ppmpc(control(false, 0, 0, dv1, 0, 0, false), 0);
            assert_eq!(word(&source(31), flags, control), expected << 10);
        }
        // The two alternate multiplier sources: IPNM is the three most
        // significant bits of the component, MUL is the pixel's own field.
        let mut pixel = source(27);
        pixel.multipliers = [5, 0, 0];
        let ipnm = ppmpc(control(false, 2, 0, 3, 0, 0, false), 0);
        assert_eq!(word(&pixel, flags, ipnm), (27 * 7 / 8) << 10);
        let mul = ppmpc(control(false, 1, 0, 3, 0, 0, false), 0);
        assert_eq!(word(&pixel, flags, mul), (27 * 6 / 8) << 10);

        // The adder's two sources: the AV word, the B side and the IPS
        // output. The primary side is eight, so the sums are eight, thirteen,
        // fifteen and twenty-four.
        let pixel = source(16);
        let primary = ppmpc(control(false, 0, 0, 1, 0, 0, false), 0);
        assert_eq!(word(&pixel, flags, primary), 8 << 10);
        // The AV word is the SRC-C bus, which "G-pipe unit 202 and B-pipe
        // unit 203 receive the same 5 bits on their respective SRC-C
        // busses", so it reaches all three components.
        let av = ppmpc(control(false, 0, 0, 1, 1, 5, false), 0);
        assert_eq!(word(&pixel, flags, av), (13 << 10) | (5 << 5) | 5);
        let mut paired = pixel;
        paired.secondary = Some(7 << 10);
        let secondary = ppmpc(control(false, 0, 0, 1, 2, 0, false), 0);
        assert_eq!(word(&paired, flags, secondary), 15 << 10);
        let ips = ppmpc(control(false, 0, 0, 1, 3, 0, false), 0);
        assert_eq!(word(&pixel, flags, ips), 24 << 10);

        // PXOR replaces the sum with the exclusive OR of the two sources.
        let mut paired = source(5);
        paired.secondary = Some(3 << 10);
        let pxor = Flags(0x0800);
        let exclusive = ppmpc(control(false, 0, 0, 1, 2, 0, false), 0);
        assert_eq!(word(&paired, pxor, exclusive), 1 << 10);

        // The wrap limiter. A sum above 127 with a zero sign bit is a
        // positive overflow and is limited to 31.
        let mut paired = source(31);
        paired.secondary = Some(31 << 10);
        let overflow = ppmpc(control(false, 0, 7, 1, 2, 0, false), 0);
        assert_eq!(word(&paired, flags, overflow), 31 << 10);
        // With the wrap limiter disabled the same overflow keeps only the
        // five least significant bits.
        let unclipped = ppmpc(control(false, 0, 7, 1, 2, 4, false), 0);
        assert_eq!(word(&paired, Flags(0x0400), unclipped), 27 << 10);
        // A sum whose most significant bit is set with a set sign bit went
        // below zero and is limited to zero.
        let negative = ppmpc(control(false, 0, 0, 3, 0, 1, false), 0);
        assert_eq!(word(&source(0), Flags(0x0400), negative), 0);
        // Sign extension sets the sign bit of the adder's B port, which
        // carries the sum past the seven-bit boundary.
        let extended = ppmpc(control(false, 0, 7, 3, 3, 2, false), 0);
        assert_eq!(word(&source(31), Flags(0x0400), extended), 0);
        assert_eq!(word(&source(31), flags, extended), 30 << 10);

        // The right-side divider's four selections; the reserved one is
        // refused.
        let mut paired = source(16);
        paired.secondary = Some(20 << 10);
        for (av, expected) in [(0u8, 28u16), (8, 18), (16, 13)] {
            let control = ppmpc(control(false, 0, 0, 1, 2, av, false), 0);
            assert_eq!(word(&paired, Flags(0x0400), control), expected << 10);
        }
        let reserved = ppmpc(control(false, 0, 0, 1, 2, 24, false), 0);
        assert_eq!(
            process(&paired, Flags(0x0400), reserved),
            Err(Error::ReservedDivide)
        );

        // The D-mode override chooses the control half.
        let first = control(false, 0, 7, 3, 0, 0, false);
        let second = control(false, 0, 0, 3, 0, 0, false);
        let halves = ppmpc(first, second);
        assert_eq!(word(&source(31), flags, halves), 31 << 10);
        let mut pixel = source(31);
        pixel.d = Some(true);
        assert_eq!(word(&pixel, flags, halves), 3 << 10);
        // DOVER 10 and 11 take the first and the second half outright.
        assert_eq!(word(&source(31), Flags(0x0100), halves), 31 << 10);
        assert_eq!(word(&source(31), Flags(0x0180), halves), 3 << 10);

        // The black converter turns an all-zero colour into red of one.
        let empty = ppmpc(0, 0);
        assert_eq!(word(&source(0), flags, empty), 0);
        assert_eq!(word(&source(0), Flags(0x0020), empty), 1 << 10);
        // A no-black cel is not converted.
        assert_eq!(word(&source(0), Flags(0x0030), empty), 0);

        // Transparency: the source's own flag, and no other.
        let transparent = ppmpc(control(false, 0, 7, 3, 0, 0, false), 0);
        let mut pixel = source(4);
        pixel.transparent = true;
        let output = process(&pixel, flags, transparent).unwrap();
        assert!(output.transparent);
        assert_eq!(output.value, Value::Rgb555(4 << 10));

        // A LINEAR8 source is not resolved into components, so its eight-bit
        // value is carried through.
        let linear = Pixel {
            color: Color::Linear8 {
                pin: 0xa5,
                replicate: false,
            },
            d: None,
            multipliers: [0; 3],
            transparent: false,
            palette_word: None,
            secondary: None,
        };
        assert_eq!(
            process(&linear, flags, empty).unwrap(),
            Output {
                value: Value::Linear8(0xa5),
                transparent: false
            }
        );
        // A control half cannot be chosen without a D-bit.
        let mut without_d = source(4);
        without_d.d = None;
        assert_eq!(process(&without_d, flags, empty), Err(Error::MissingD));

        // The B side has to be present when the controls ask for it.
        let source_b = ppmpc(control(true, 0, 0, 3, 0, 0, false), 0);
        assert_eq!(
            process(&source(0), flags, source_b),
            Err(Error::MissingSourceB)
        );
        let source_b = ppmpc(control(false, 0, 0, 3, 2, 0, false), 0);
        assert_eq!(
            process(&source(0), flags, source_b),
            Err(Error::MissingSourceB)
        );

        // Table 1.2: S1 can multiply actual cFB data; Dv2 divides the sum.
        let mut paired = source(8);
        paired.secondary = Some(12 << 10);
        let primary_b = ppmpc(control(true, 0, 7, 3, 0, 0, false), 0);
        assert_eq!(word(&paired, flags, primary_b), 12 << 10);
        let average = ppmpc(control(false, 0, 7, 3, 2, 0, true), 0);
        assert_eq!(word(&paired, flags, average), 10 << 10);
        // Table 1.4 note 2: only B0POS=2 includes blue LSB in black detection.
        let mut blue_only = source(0);
        blue_only.color = Color::Rgb555(1);
        let identity = ppmpc(control(false, 0, 7, 3, 0, 0, false), 0);
        assert_eq!(word(&blue_only, Flags(Flags::BGND), identity), 1);
        assert_eq!(
            process_with_blue_lsb(&blue_only, Flags(Flags::BGND), identity, false)
                .unwrap()
                .value,
            Value::Rgb555(0x0401)
        );
    }
}
