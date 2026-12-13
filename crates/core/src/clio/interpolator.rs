// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0

//! CLIO positional colour interpolation, CLUT bypass and CVBS transparency.
//!
//! Authority:
//! - *Opera Hardware Specification* (1993-08-18), §§3.2.9 "Overlay Window" (p.38),
//!   3.5.3–3.5.4 (pp.41–42), 3.15.2–3.15.5 (pp.79–83), 3.15.8 "Positional
//!   Interpolation Mechanism" (pp.85–86), 3.15.9 (p.88).
//! - *US 5,502,462*, cols. 11–16 & Table 6.
//! - *WO 94/10641*, pp.18–19; *WO 94/10643*, pp.16–18.
//! - *3DO SDK* `corpus/sdk/hardware.h` (`VDL_DISPCTRL` field masks).
//!
//! Corpus gaps and explicit choices:
//! 1. Section 3.15.8 refers the exact distance-weighted formula to "the silicon
//!    descriptions" (co-pending `PCT/US92/09342`, cited in *WO 94/10643* p.17),
//!    which is absent from `corpus/`. Pending that specification or hardware
//!    pixel-vector captures, this routine uses an explicit deterministic `(3, 1)`
//!    integer blend `(3 * primary + neighbour + 2) / 4` (vertical step first,
//!    then horizontal step).
//! 2. `WO 94/10641` pp.18–19 and `WO 94/10643` pp.16–18 describe expanding
//!    320x240 source pixels to 640x480 pixettes using `(V, H)` quadrant bits.
//!    This routine produces one `[u8; 3]` pixel per input `Pixels` entry
//!    (`output.len() == pixels.len()`) weighted toward the selected `(V, H)`
//!    subposition; 640-wide pixette doubling (`S640` / double-SC) is refused.
//! 3. Section 3.15.3 omits the polynomial/sequence of the video-clocked 3-bit
//!    PRNG for CLUT bypass (`VDL_RANDOMEN`, bit 12). Any sampled pixel
//!    activating `window` while `RANDOMEN` is set returns
//!    `Err(Error::UnsupportedDisplay(display_control))`.
//! 4. Display-control `11` codes ("do not change previous setting" for `VSUB`,
//!    `HSUB`, `BLSB`, and their `WIN*` counterparts) require VDL state across
//!    words; this stateless function treats unresolved `11` codes as `0`
//!    (`false` for subposition, `BlueLsb::Zero` for blue LSB).
//! 5. Section 3.15.5 / §3.15.9 specify bit 0 (`VDL_ONEVINTDIS`) as disabling
//!    vertical interpolation "for this line only" without separately specifying
//!    window pixels; this implementation applies `ONEVINTDIS` line-wide.
//! 6. When `CLUTBYPASSEN` is set, each sampled PEN (`current` and `previous`)
//!    selects CLUT lookup vs linear RGB555 bypass from its own bit 15 (so
//!    window edges across adjacent lines read each line in its native format),
//!    while pixel interpolation controls come from `current`'s window state.
//!    Vertical CVBS transparency propagates `cur.transparent && prev.transparent`
//!    so a non-transparent vertical neighbour supplies an opaque colour to the
//!    horizontal step.

use crate::clio::scanout::Pixels;
use crate::clio::{BlueLsb, Clio, ClutBank, TransparencyControl};

// `VDL_DISPCTRL` bit masks from `corpus/sdk/hardware.h` and `US 5,502,462` Table 6.
const VDL_PALSEL: u32 = 1 << 27;
const VDL_S640SEL: u32 = 1 << 26;
const VDL_CLUTBYPASSEN: u32 = 1 << 25;
const VDL_SLPDCEL: u32 = 1 << 24;
const VDL_WINSWAPHV: u32 = 1 << 21;
const VDL_WINVINTEN: u32 = 1 << 14;
const VDL_WINHINTEN: u32 = 1 << 13;
const VDL_RANDOMEN: u32 = 1 << 12;
const VDL_WINREPEN: u32 = 1 << 11;
const VDL_SWAPHV: u32 = 1 << 10;
const VDL_VINTEN: u32 = 1 << 3;
const VDL_HINTEN: u32 = 1 << 2;
const VDL_ONEVINTDIS: u32 = 1 << 0;

/// `display` with every interpolation enable cleared: the documented
/// no-interpolation setting of the same control word.
/// Authority: Opera Hardware Specification (1993-08-18), §§3.15.5, 3.15.8;
/// `corpus/sdk/hardware.h`.
pub(crate) fn without_interpolation(display: u32) -> u32 {
    display & !(VDL_VINTEN | VDL_HINTEN | VDL_WINVINTEN | VDL_WINHINTEN)
}

/// Whether vertical interpolation is enabled for all pixels on the line.
pub(crate) fn vertical_interpolation_enabled(display: u32) -> bool {
    let controls = LineControls::decode(display);
    controls.normal.v_en && (!controls.bypass_en || controls.window.v_en)
}

/// Host refusals for `interpolate_line`. Errors leave `output` unchanged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    UnsupportedDisplay(u32),
    LengthMismatch,
}

#[derive(Debug, Clone, Copy)]
struct Sample {
    rgb: [u8; 3],
    transparent: bool,
}

#[derive(Debug, Clone, Copy)]
struct PixelControls {
    v_en: bool,
    h_en: bool,
    v_sub: bool,
    h_sub: bool,
}

/// Decode the 2-bit `BLSB` / `WINBLSB` field.
/// Authority: Opera Hardware Specification (1993-08-18), §3.15.5, p.83.
/// Code `11` ("do not change previous setting") falls back to `Zero` when not
/// resolved by a stateful VDL caller.
fn decode_blue_lsb(code: u32) -> BlueLsb {
    match code & 3 {
        0 => BlueLsb::Zero,
        1 => BlueLsb::Green,
        2 => BlueLsb::Blue,
        _ => BlueLsb::Zero,
    }
}

/// Decode a 2-bit `VSUB`/`HSUB` (or `WIN*`) field against a framebuffer bit.
/// Authority: Opera Hardware Specification (1993-08-18), §3.15.5, p.83.
/// Code `11` ("do not change previous setting") falls back to `false` when not
/// resolved by a stateful VDL caller.
fn decode_subpos(code: u32, fb_bit: bool) -> bool {
    match code & 3 {
        0 => false,
        1 => true,
        2 => fb_bit,
        _ => false,
    }
}

/// The same decode for the three codes that do not read the framebuffer bit,
/// so a line whose subposition is fixed need not consult each PEN.
/// `None` is code `10`, the one selection that does read the bit.
fn decode_subpos_constant(code: u32) -> Option<bool> {
    match code & 3 {
        0 => Some(false),
        1 => Some(true),
        2 => None,
        _ => Some(false),
    }
}

/// Resolve per-pixel interpolation and blue-LSB controls from `display_control`
/// and `current` PEN.
/// Authority: Opera Hardware Specification (1993-08-18), §§3.2.9, 3.15.5, 3.15.8;
/// US 5,502,462, Table 6; `corpus/sdk/hardware.h`.
///
/// This is the reference decode, kept as the thing `LineControls` is tested
/// against. The line loop calls `LineControls::pixel_controls`, which decodes
/// the control word once per line instead of once per pixel and must answer
/// identically for every word and PEN.
#[cfg(test)]
fn pixel_controls(display_control: u32, current_pen: u16, window: bool) -> PixelControls {
    let one_vint_dis = display_control & VDL_ONEVINTDIS != 0;
    if window {
        let swap = display_control & VDL_WINSWAPHV != 0;
        let (fb_v, fb_h) = if swap {
            (current_pen & 1 != 0, current_pen & 0x8000 != 0)
        } else {
            (current_pen & 0x8000 != 0, current_pen & 1 != 0)
        };
        PixelControls {
            v_en: (display_control & VDL_WINVINTEN != 0) && !one_vint_dis,
            h_en: display_control & VDL_WINHINTEN != 0,
            v_sub: decode_subpos(display_control >> 19, fb_v),
            h_sub: decode_subpos(display_control >> 17, fb_h),
        }
    } else {
        let swap = display_control & VDL_SWAPHV != 0;
        let (fb_v, fb_h) = if swap {
            (current_pen & 1 != 0, current_pen & 0x8000 != 0)
        } else {
            (current_pen & 0x8000 != 0, current_pen & 1 != 0)
        };
        PixelControls {
            v_en: (display_control & VDL_VINTEN != 0) && !one_vint_dis,
            h_en: display_control & VDL_HINTEN != 0,
            v_sub: decode_subpos(display_control >> 8, fb_v),
            h_sub: decode_subpos(display_control >> 6, fb_h),
        }
    }
}

/// Expand one 5-bit RGB component to 8 bits, replicating MSBs into the 3 LSBs
/// when `replicate` (`VDL_WINREPEN`) is set.
/// Authority: Opera Hardware Specification (1993-08-18), §§3.15.3, 3.15.5, 3.15.9.
fn expand_5bit(val: u16, replicate: bool) -> u8 {
    let c = (val & 0x1F) as u8;
    if replicate {
        (c << 3) | (c >> 2)
    } else {
        c << 3
    }
}

/// Decode one PEN sample via RAM CLUT or linear RGB555 bypass while preserving
/// `clio.translate_pen(...)` background/transparency detection.
/// Authority: Opera Hardware Specification (1993-08-18), §§3.15.2–3.15.5;
/// US 5,502,462, cols. 11–12 & Table 6.
///
/// The reference decode, kept as the thing `LineControls::sample_pen` is
/// tested against: that one reads a control word decoded once per line and
/// must answer identically for every word, PEN and bank.
#[cfg(test)]
fn sample_pen(
    clio: &Clio,
    display_control: u32,
    pen: u16,
    bank: ClutBank,
    transparency: TransparencyControl,
) -> Result<Sample, Error> {
    let bypass_en = display_control & VDL_CLUTBYPASSEN != 0;
    let window = bypass_en && (pen & 0x8000 != 0);
    if window && (display_control & VDL_RANDOMEN != 0) {
        return Err(Error::UnsupportedDisplay(display_control));
    }
    let blue_lsb = if window {
        decode_blue_lsb(display_control >> 15)
    } else {
        decode_blue_lsb(display_control >> 4)
    };
    let pen_colour = clio.translate_pen(pen, bank, blue_lsb, transparency);
    if display_control & VDL_SLPDCEL != 0 && pen_colour.transparent {
        return Err(Error::UnsupportedDisplay(display_control));
    }
    let rgb = if window {
        let replicate = display_control & VDL_WINREPEN != 0;
        let r5 = (pen >> 10) & 0x1F;
        let g5 = (pen >> 5) & 0x1F;
        let blue_lsb_bit = match blue_lsb {
            BlueLsb::Zero => 0,
            BlueLsb::Green => (pen >> 5) & 1,
            BlueLsb::Blue => pen & 1,
        };
        let b5 = (pen & 0x1E) | blue_lsb_bit;
        [
            expand_5bit(r5, replicate),
            expand_5bit(g5, replicate),
            expand_5bit(b5, replicate),
        ]
    } else {
        pen_colour.rgb
    };
    Ok(Sample {
        rgb,
        transparent: pen_colour.transparent,
    })
}

/// Everything a VDL display-control word says that is the same for every
/// pixel in the line it controls.
///
/// `pixel_controls` and `sample_pen` above re-extract these fields from the
/// control word for each of the 320 pixels, twice over where vertical
/// interpolation is on. The word cannot change inside a line — the caller
/// holds it by value for the whole call — so the extraction is decoded once
/// here and the per-pixel work is reduced to the parts that depend on the
/// PEN. Nothing about the answer changes; the tests at the bottom of this
/// file assert that against the reference decodes.
#[derive(Clone, Copy)]
struct LineControls {
    word: u32,
    bypass_en: bool,
    random_en: bool,
    slpdcel: bool,
    replicate: bool,
    transparency: TransparencyControl,
    blue_lsb_window: BlueLsb,
    blue_lsb_normal: BlueLsb,
    /// Window pixels: VINTEN/HINTEN, the H/V swap, and the two subposition
    /// codes, in that word's window positions.
    window: Controls,
    /// The same four fields in the non-window positions.
    normal: Controls,
}

#[derive(Clone, Copy)]
struct Controls {
    v_en: bool,
    h_en: bool,
    swap: bool,
    v_sub_code: u32,
    h_sub_code: u32,
}

impl Controls {
    /// The `(V, H)` framebuffer bits a PEN supplies under this half of the
    /// control word's `SWAPHV`.
    /// Authority: Opera Hardware Specification (1993-08-18), §§3.5, 3.15.5.
    #[inline]
    fn framebuffer_bits(&self, current_pen: u16) -> (bool, bool) {
        if self.swap {
            (current_pen & 1 != 0, current_pen & 0x8000 != 0)
        } else {
            (current_pen & 0x8000 != 0, current_pen & 1 != 0)
        }
    }
}

impl LineControls {
    /// Authority: as `pixel_controls` and `sample_pen` above.
    fn decode(display_control: u32) -> Self {
        let one_vint_dis = display_control & VDL_ONEVINTDIS != 0;
        Self {
            word: display_control,
            bypass_en: display_control & VDL_CLUTBYPASSEN != 0,
            random_en: display_control & VDL_RANDOMEN != 0,
            slpdcel: display_control & VDL_SLPDCEL != 0,
            replicate: display_control & VDL_WINREPEN != 0,
            transparency: TransparencyControl::from_display_control(display_control),
            blue_lsb_window: decode_blue_lsb(display_control >> 15),
            blue_lsb_normal: decode_blue_lsb(display_control >> 4),
            window: Controls {
                v_en: (display_control & VDL_WINVINTEN != 0) && !one_vint_dis,
                h_en: display_control & VDL_WINHINTEN != 0,
                swap: display_control & VDL_WINSWAPHV != 0,
                v_sub_code: display_control >> 19,
                h_sub_code: display_control >> 17,
            },
            normal: Controls {
                v_en: (display_control & VDL_VINTEN != 0) && !one_vint_dis,
                h_en: display_control & VDL_HINTEN != 0,
                swap: display_control & VDL_SWAPHV != 0,
                v_sub_code: display_control >> 8,
                h_sub_code: display_control >> 6,
            },
        }
    }

    /// The per-line equivalent of `pixel_controls`.
    #[inline]
    fn pixel_controls(&self, current_pen: u16, window: bool) -> PixelControls {
        let controls = if window { &self.window } else { &self.normal };
        let (fb_v, fb_h) = controls.framebuffer_bits(current_pen);
        PixelControls {
            v_en: controls.v_en,
            h_en: controls.h_en,
            v_sub: decode_subpos(controls.v_sub_code, fb_v),
            h_sub: decode_subpos(controls.h_sub_code, fb_h),
        }
    }

    /// The per-line equivalent of `sample_pen`.
    #[inline]
    fn sample_pen(&self, clio: &Clio, pen: u16, bank: ClutBank) -> Result<Sample, Error> {
        let window = self.bypass_en && (pen & 0x8000 != 0);
        if window && self.random_en {
            return Err(Error::UnsupportedDisplay(self.word));
        }
        let blue_lsb = if window {
            self.blue_lsb_window
        } else {
            self.blue_lsb_normal
        };
        let pen_colour = clio.translate_pen(pen, bank, blue_lsb, self.transparency);
        if self.slpdcel && pen_colour.transparent {
            return Err(Error::UnsupportedDisplay(self.word));
        }
        let rgb = if window {
            let r5 = (pen >> 10) & 0x1F;
            let g5 = (pen >> 5) & 0x1F;
            let blue_lsb_bit = match blue_lsb {
                BlueLsb::Zero => 0,
                BlueLsb::Green => (pen >> 5) & 1,
                BlueLsb::Blue => pen & 1,
            };
            let b5 = (pen & 0x1E) | blue_lsb_bit;
            [
                expand_5bit(r5, self.replicate),
                expand_5bit(g5, self.replicate),
                expand_5bit(b5, self.replicate),
            ]
        } else {
            pen_colour.rgb
        };
        Ok(Sample {
            rgb,
            transparent: pen_colour.transparent,
        })
    }
}

/// Deterministic `(3, 1)` integer distance-weighted blend:
/// `(3 * primary + secondary + 2) / 4`. Preserves flat colours exactly.
/// Authority: gap-filling choice for §3.15.8 / `WO 94/10643` pp.16–18
/// (missing `PCT/US92/09342`).
fn blend_3_1(primary: [u8; 3], secondary: [u8; 3]) -> [u8; 3] {
    std::array::from_fn(|c| ((3 * u16::from(primary[c]) + u16::from(secondary[c]) + 2) / 4) as u8)
}

/// Interpolate one scan line of `Pixels` into 24-bit RGB output under a VDL
/// display-control word.
///
/// Authority: Opera Hardware Specification (1993-08-18), §§3.2.9, 3.5.3–3.5.4,
/// 3.15.2–3.15.5, 3.15.8–3.15.9; US 5,502,462, cols. 11–16 & Table 6;
/// WO 94/10641, pp.18–19; WO 94/10643, pp.16–18; `corpus/sdk/hardware.h`.
pub fn interpolate_line(
    clio: &Clio,
    display_control: u32,
    pixels: &[Pixels],
    output: &mut [[u8; 3]],
) -> Result<(), Error> {
    if pixels.len() != output.len() {
        return Err(Error::LengthMismatch);
    }
    if display_control & (VDL_PALSEL | VDL_S640SEL) != 0 {
        return Err(Error::UnsupportedDisplay(display_control));
    }

    let line = LineControls::decode(display_control);

    // Fast path: direct CLUT lookup with no bypass, no SlipStream, and no
    // vertical/horizontal interpolation.
    if !line.bypass_en && !line.slpdcel && !line.normal.v_en && !line.normal.h_en {
        for (px, out) in pixels.iter().zip(output.iter_mut()) {
            *out = clio
                .translate_pen(
                    px.current,
                    ClutBank::Current,
                    line.blue_lsb_normal,
                    line.transparency,
                )
                .rgb;
        }
        return Ok(());
    }

    // Vertical interpolation with CLUT bypass off and SlipStream off. With
    // `CLUTBYPASSEN` clear no PEN can open a window (§3.15.2), so every
    // pixel in the line takes the normal controls, the normal blue LSB and
    // the RAM CLUT, and neither of this routine's two refusals — window
    // under `RANDOMEN`, and transparency under `SLPDCEL` — can arise. That
    // is the line every title in the library actually draws, and the second
    // pass is a copy unless `HINTEN` is set, so it is written out straight
    // rather than through the general walker's per-pixel control decode,
    // scratch arrays and `Result`s. `the_straight_line_matches_the_general_
    // walker` asserts the two agree.
    if !line.bypass_en && !line.slpdcel && !line.normal.h_en {
        debug_assert!(line.normal.v_en);
        let blend_toward_previous = decode_subpos_constant(line.normal.v_sub_code);
        for (px, out) in pixels.iter().zip(output.iter_mut()) {
            let cur = clio.translate_pen(
                px.current,
                ClutBank::Current,
                line.blue_lsb_normal,
                line.transparency,
            );
            let prev = clio.translate_pen(
                px.previous,
                ClutBank::Previous,
                line.blue_lsb_normal,
                line.transparency,
            );
            let (c_rgb, p_rgb) = match (cur.transparent, prev.transparent) {
                (true, false) => (prev.rgb, prev.rgb),
                (false, true) => (cur.rgb, cur.rgb),
                _ => (cur.rgb, prev.rgb),
            };
            let toward_previous =
                blend_toward_previous.unwrap_or_else(|| line.normal.framebuffer_bits(px.current).0);
            *out = if toward_previous {
                blend_3_1(p_rgb, c_rgb)
            } else {
                blend_3_1(c_rgb, p_rgb)
            };
        }
        return Ok(());
    }

    let len = pixels.len();
    let mut stack_controls = [PixelControls {
        v_en: false,
        h_en: false,
        v_sub: false,
        h_sub: false,
    }; 320];
    let mut stack_vertical = [Sample {
        rgb: [0; 3],
        transparent: false,
    }; 320];
    let mut heap_controls;
    let mut heap_vertical;
    let (controls, vertical): (&mut [PixelControls], &mut [Sample]) = if len <= 320 {
        (&mut stack_controls[..len], &mut stack_vertical[..len])
    } else {
        heap_controls = vec![stack_controls[0]; len];
        heap_vertical = vec![stack_vertical[0]; len];
        (&mut heap_controls, &mut heap_vertical)
    };

    // Step 1: decode sampled PENs, enforce RANDOMEN/SlipStream refusals before
    // writing `output`, and perform CVBS-aware vertical interpolation.
    for (i, px) in pixels.iter().enumerate() {
        let cur_window = line.bypass_en && (px.current & 0x8000 != 0);
        let ctrl = line.pixel_controls(px.current, cur_window);
        let cur = line.sample_pen(clio, px.current, ClutBank::Current)?;

        let vert_sample = if ctrl.v_en {
            let prev = line.sample_pen(clio, px.previous, ClutBank::Previous)?;
            let (c_rgb, p_rgb, transparent) = match (cur.transparent, prev.transparent) {
                (false, false) => (cur.rgb, prev.rgb, false),
                (true, false) => (prev.rgb, prev.rgb, false),
                (false, true) => (cur.rgb, cur.rgb, false),
                (true, true) => (cur.rgb, prev.rgb, true),
            };
            let rgb = if ctrl.v_sub {
                blend_3_1(p_rgb, c_rgb)
            } else {
                blend_3_1(c_rgb, p_rgb)
            };
            Sample { rgb, transparent }
        } else {
            cur
        };

        controls[i] = ctrl;
        vertical[i] = vert_sample;
    }

    // Step 2: horizontal interpolation on interior pixels only (§3.15.8: turned
    // off for first and last pixel of each scan line).
    for (x, out) in output.iter_mut().enumerate() {
        let center = vertical[x];
        let ctrl = controls[x];
        if ctrl.h_en && x > 0 && x + 1 < len {
            let neighbour_idx = if ctrl.h_sub { x + 1 } else { x - 1 };
            let neighbour = vertical[neighbour_idx];
            *out = match (center.transparent, neighbour.transparent) {
                (true, false) => neighbour.rgb,
                (false, true) => center.rgb,
                _ => blend_3_1(center.rgb, neighbour.rgb),
            };
        } else {
            *out = center.rgb;
        }
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    //! Authority: Opera Hardware Specification (1993-08-18), §§3.2.9, 3.5.3–3.5.4,
    //! 3.15.2–3.15.5, 3.15.8–3.15.9; US 5,502,462, cols. 11–16 & Table 6;
    //! WO 94/10641, pp.18–19; WO 94/10643, pp.16–18; `corpus/sdk/hardware.h`.

    use super::*;
    use crate::clio::Revision;

    // `VDL_DISPCTRL` prefix (`bits 31..29 = 110`).
    const DISPCTRL: u32 = 0xC000_0000;
    const FORCETRANS: u32 = 1 << 23;
    const BACKTRANS: u32 = 1 << 22;

    fn clut_word(pen: u8, rgb: [u8; 3]) -> u32 {
        (u32::from(pen) << 24)
            | (u32::from(rgb[0]) << 16)
            | (u32::from(rgb[1]) << 8)
            | u32::from(rgb[2])
    }

    fn pen_rgb(r: u16, g: u16, b: u16) -> u16 {
        ((r & 31) << 10) | ((g & 31) << 5) | (b & 31)
    }

    #[test]
    fn interpolates_lines_respecting_subposition_edges_window_and_transparency() {
        let mut clio = Clio::new(Revision::Red);
        for i in 0..32_u8 {
            clio.load_clut_word(clut_word(i, [i * 8, i * 4, i * 2]));
        }
        clio.load_clut_word(0xE011_2233);
        clio.finish_clut_line();
        for i in 0..32_u8 {
            clio.load_clut_word(clut_word(i, [i * 8 + 4, i * 4 + 2, i * 2 + 1]));
        }
        clio.load_clut_word(0xE0AA_BBCC);

        // 1. Pass-through equivalence when HINTEN=0, VINTEN=0:
        //    normal CLUT vs linear RGB555 window bypass (with/without WINREPEN),
        //    plus Blue LSB modes (Zero, Green, Blue).
        let p_green_odd = pen_rgb(2, 3, 4); // green=3 (LSB=1), blue=4 (bit0=0)
        let p_blue_odd = pen_rgb(2, 2, 5); // green=2 (LSB=0), blue=5 (bit0=1)
        let p_bit0_only = 0x0001; // background unless BlueLsb::Blue
        let raw_pixels = [
            Pixels {
                previous: pen_rgb(10, 10, 10),
                current: p_green_odd,
            },
            Pixels {
                previous: pen_rgb(10, 10, 10),
                current: p_blue_odd,
            },
            Pixels {
                previous: pen_rgb(10, 10, 10),
                current: p_bit0_only,
            },
        ];
        for (blsb_bits, blue_lsb) in [
            (0 << 4, BlueLsb::Zero),
            (1 << 4, BlueLsb::Green),
            (2 << 4, BlueLsb::Blue),
        ] {
            let ctrl = DISPCTRL | blsb_bits;
            let mut out = [[0; 3]; 3];
            interpolate_line(&clio, ctrl, &raw_pixels, &mut out).unwrap();
            for (x, px) in raw_pixels.iter().enumerate() {
                let expected = clio
                    .translate_pen(
                        px.current,
                        ClutBank::Current,
                        blue_lsb,
                        TransparencyControl::from_display_control(ctrl),
                    )
                    .rgb;
                assert_eq!(out[x], expected);
            }
        }

        // Window RGB555 bypass pass-through with/without WINREPEN and WINBLSB modes.
        let win_pen = 0x8000 | pen_rgb(0b10101, 0b01011, 0b01100); // r=21, g=11 (LSB=1), b4..1=12, bit0=0
        let win_pen_b0 = 0x8000 | pen_rgb(0b10000, 0b00010, 0b11101); // r=16, g=2 (LSB=0), b4..1=28, bit0=1
        let win_pixels = [
            Pixels {
                previous: 0,
                current: win_pen,
            },
            Pixels {
                previous: 0,
                current: win_pen_b0,
            },
        ];
        for (win_rep, r_lsb, g_lsb, b_green_lsb, b_zero_lsb, b_blue_lsb) in [
            (0, 0, 0, 0, 0, 0),
            (
                VDL_WINREPEN,
                0b10101 >> 2,
                0b01011 >> 2,
                0b01101 >> 2,
                0b11100 >> 2,
                0b11101 >> 2,
            ),
        ] {
            let mut out = [[0; 3]; 2];
            // WINBLSB = Green (01 << 15)
            let ctrl = DISPCTRL | VDL_CLUTBYPASSEN | win_rep | (1 << 15);
            interpolate_line(&clio, ctrl, &win_pixels, &mut out).unwrap();
            assert_eq!(
                out[0],
                [
                    (0b10101 << 3) | r_lsb,
                    (0b01011 << 3) | g_lsb,
                    (0b01101 << 3) | b_green_lsb,
                ]
            );
            // WINBLSB = Zero (00 << 15) vs Blue (10 << 15) on win_pen_b0
            let mut out_zero = [[0; 3]; 2];
            interpolate_line(
                &clio,
                DISPCTRL | VDL_CLUTBYPASSEN | win_rep,
                &win_pixels,
                &mut out_zero,
            )
            .unwrap();
            assert_eq!(out_zero[1][2], (0b11100 << 3) | b_zero_lsb);
            let mut out_blue = [[0; 3]; 2];
            interpolate_line(
                &clio,
                DISPCTRL | VDL_CLUTBYPASSEN | win_rep | (2 << 15),
                &win_pixels,
                &mut out_blue,
            )
            .unwrap();
            assert_eq!(out_blue[1][2], (0b11101 << 3) | b_blue_lsb);
        }

        // 2. Vertical interpolation (VINTEN=1, ONEVINTDIS=0 vs ONEVINTDIS=1),
        //    (V=0) vs (V=1) directional weighting and flat-colour preservation.
        let mut v_clio = Clio::new(Revision::Red);
        v_clio.load_clut_word(clut_word(1, [40, 80, 120]));
        v_clio.load_clut_word(clut_word(2, [200, 100, 40]));
        v_clio.finish_clut_line();
        v_clio.load_clut_word(clut_word(1, [40, 80, 120]));
        v_clio.load_clut_word(clut_word(2, [80, 160, 240]));

        let v_pixels = [
            // V=0 (bit 15 = 0)
            Pixels {
                previous: pen_rgb(2, 2, 2),
                current: pen_rgb(1, 1, 1),
            },
            // V=1 (bit 15 = 1)
            Pixels {
                previous: pen_rgb(2, 2, 2),
                current: 0x8000 | pen_rgb(1, 1, 1),
            },
            // Flat colour (same RGB in previous and current)
            Pixels {
                previous: pen_rgb(1, 1, 1),
                current: 0x8000 | pen_rgb(1, 1, 1),
            },
        ];
        // VSUB=10 (framebuffer), BLSB=10 (Blue), VINTEN=1, ONEVINTDIS=0
        let ctrl_v = DISPCTRL | (2 << 8) | (2 << 4) | VDL_VINTEN;
        let mut out_v = [[0; 3]; 3];
        interpolate_line(&v_clio, ctrl_v, &v_pixels, &mut out_v).unwrap();
        // (3 * [40,80,120] + [200,100,40] + 2) / 4 = [80, 85, 100]
        assert_eq!(out_v[0], [80, 85, 100]);
        // ([40,80,120] + 3 * [200,100,40] + 2) / 4 = [160, 95, 60]
        assert_eq!(out_v[1], [160, 95, 60]);
        // Flat colour preserved exactly
        assert_eq!(out_v[2], [40, 80, 120]);

        // ONEVINTDIS=1 disables vertical interpolation for this line only
        let mut out_onevintdis = [[0; 3]; 3];
        interpolate_line(
            &v_clio,
            ctrl_v | VDL_ONEVINTDIS,
            &v_pixels,
            &mut out_onevintdis,
        )
        .unwrap();
        assert_eq!(out_onevintdis, [[40, 80, 120]; 3]);

        // 3. Horizontal interpolation (HINTEN=1):
        //    disabled on first (x==0) and last (x==len-1) pixels,
        //    active on interior pixels with (H=0) vs (H=1), and SWAPHV swapping bit 15 / bit 0.
        let mut h_clio = Clio::new(Revision::Red);
        h_clio.load_clut_word(clut_word(2, [20, 20, 20]));
        h_clio.load_clut_word(clut_word(4, [100, 100, 100]));
        h_clio.load_clut_word(clut_word(6, [180, 180, 180]));
        h_clio.load_clut_word(clut_word(8, [220, 220, 220]));

        let h_pixels = [
            Pixels {
                previous: 0,
                current: pen_rgb(2, 2, 2), // x=0: [20,20,20]
            },
            Pixels {
                previous: 0,
                current: pen_rgb(4, 4, 4), // x=1: [100,100,100], bit15=0, bit0=0 -> H=0
            },
            Pixels {
                previous: 0,
                current: 0x8000 | pen_rgb(6, 6, 6), // x=2: [180,180,180], bit15=1, bit0=0
            },
            Pixels {
                previous: 0,
                current: pen_rgb(8, 8, 8) | 1, // x=3: [220,220,220], bit0=1 ignored for blue under BLSB=Zero
            },
        ];
        // HSUB=10 (framebuffer), BLSB=00 (Zero, so bit 0 doesn't alter blue pen)
        let ctrl_h = DISPCTRL | (2 << 6) | VDL_HINTEN;
        let mut out_h = [[0; 3]; 4];
        interpolate_line(&h_clio, ctrl_h, &h_pixels, &mut out_h).unwrap();
        // Edge pixels x=0 and x=3 keep their own colours
        assert_eq!(out_h[0], [20, 20, 20]);
        assert_eq!(out_h[3], [220, 220, 220]);
        // x=1 (H=0): pairs with x=0 -> (3*100 + 20 + 2)/4 = 80
        assert_eq!(out_h[1], [80, 80, 80]);
        // x=2 (H=0 because bit0=0): pairs with x=1 -> (3*180 + 100 + 2)/4 = 160
        assert_eq!(out_h[2], [160, 160, 160]);

        // With SWAPHV=1, bit 15 feeds H and bit 0 feeds V!
        // Now x=2 has H=1 (bit 15 = 1), so it pairs with x=3!
        let mut out_h_swap = [[0; 3]; 4];
        interpolate_line(&h_clio, ctrl_h | VDL_SWAPHV, &h_pixels, &mut out_h_swap).unwrap();
        assert_eq!(out_h_swap[0], [20, 20, 20]);
        assert_eq!(out_h_swap[1], [80, 80, 80]); // bit15=0 -> still H=0
                                                 // x=2 (H=1 via SWAPHV): pairs with x=3 -> (3*180 + 220 + 2)/4 = 190
        assert_eq!(out_h_swap[2], [190, 190, 190]);
        assert_eq!(out_h_swap[3], [220, 220, 220]);

        // 4. Per-pixel window override (CLUTBYPASSEN=1, WINVINTEN/WINHINTEN vs VINTEN/HINTEN, WINSWAPHV).
        // Normal pixels have VINTEN=1, HINTEN=0; window pixels have WINVINTEN=0, WINHINTEN=1, WINSWAPHV=1.
        let mut mix_clio = Clio::new(Revision::Red);
        mix_clio.load_clut_word(clut_word(2, [40, 40, 40]));
        mix_clio.finish_clut_line();
        mix_clio.load_clut_word(clut_word(2, [120, 120, 120]));

        // Window pixels use linear RGB555 (5-bit values * 8 when WINREPEN=0):
        // x=0: normal CLUT pen 2 (prev=[40,40,40], cur=[120,120,120]) -> VINTEN=1 (V=0) -> [100,100,100]
        // x=1: window RGB(10,10,10) = [80,80,80], bit15=1, bit0=0 -> WINSWAPHV=1 => H=bit15=1 (pairs right with x=2!)
        // x=2: window RGB(20,20,20) = [160,160,160], bit15=1, bit0=0 -> H=1 (pairs right with x=3)
        // x=3: normal CLUT pen 2 (VINTEN=1, V=0) -> [100,100,100]
        let mix_pixels = [
            Pixels {
                previous: pen_rgb(2, 2, 2),
                current: pen_rgb(2, 2, 2),
            },
            Pixels {
                previous: 0x8000 | pen_rgb(30, 30, 30), // ignored because WINVINTEN=0
                current: 0x8000 | pen_rgb(10, 10, 10),
            },
            Pixels {
                previous: 0x8000 | pen_rgb(30, 30, 30),
                current: 0x8000 | pen_rgb(20, 20, 20),
            },
            Pixels {
                previous: pen_rgb(2, 2, 2),
                current: pen_rgb(2, 2, 2),
            },
        ];
        // Normal: VINTEN=1, HINTEN=0, VSUB=00 (0)
        // Window: CLUTBYPASSEN=1, WINVINTEN=0, WINHINTEN=1, WINSWAPHV=1, WINHSUB=10 (fb)
        let ctrl_mix =
            DISPCTRL | VDL_CLUTBYPASSEN | VDL_WINSWAPHV | (2 << 17) | VDL_WINHINTEN | VDL_VINTEN;
        let mut out_mix = [[0; 3]; 4];
        interpolate_line(&mix_clio, ctrl_mix, &mix_pixels, &mut out_mix).unwrap();
        assert_eq!(out_mix[0], [100, 100, 100]);
        // x=1: WINVINTEN=0 -> [80,80,80]; WINHINTEN=1, H=1 -> (3*80 + 160 + 2)/4 = 100
        assert_eq!(out_mix[1], [100, 100, 100]);
        // x=2: WINVINTEN=0 -> [160,160,160]; WINHINTEN=1, H=1 -> (3*160 + 100 + 2)/4 = 145
        assert_eq!(out_mix[2], [145, 145, 145]);
        // x=3: last pixel -> H disabled, VINTEN=1 -> [100,100,100]
        assert_eq!(out_mix[3], [100, 100, 100]);

        // 5. CVBS (SrcSel=0) transparency copying non-transparent neighbour colour,
        //    vs SlipStream (SrcSel=1) transparent error,
        //    and PAL / S640 / RANDOMEN UnsupportedDisplay refusals + LengthMismatch.
        let mut t_clio = Clio::new(Revision::Red);
        t_clio.load_clut_word(clut_word(2, [200, 60, 20]));
        t_clio.load_clut_word(0xE001_0203); // previous background
        t_clio.finish_clut_line();
        t_clio.load_clut_word(clut_word(2, [200, 60, 20]));
        t_clio.load_clut_word(0xE004_0506); // current background

        let t_pixels = [
            // x=0: cur=opaque [200,60,20], prev=transparent bg -> CVBS keeps cur [200,60,20]
            Pixels {
                previous: 0,
                current: pen_rgb(2, 2, 2),
            },
            // x=1: cur=transparent bg, prev=opaque [200,60,20] -> CVBS copies prev [200,60,20]
            Pixels {
                previous: pen_rgb(2, 2, 2),
                current: 0,
            },
            // x=2: both transparent bg, H=0 pairs left with x=1 (opaque after vertical) -> copies [200,60,20]
            Pixels {
                previous: 0,
                current: 0,
            },
            // x=3: cur=opaque [200,60,20], H=1 pairs right with x=4 (transparent) -> keeps [200,60,20]
            Pixels {
                previous: pen_rgb(2, 2, 2),
                current: pen_rgb(2, 2, 2) | 1,
            },
            // x=4: both transparent bg, last pixel (H off) -> blends prev/cur CLUT bg ([1,2,3] and [4,5,6]) = [3,4,5]
            Pixels {
                previous: 0,
                current: 0,
            },
        ];
        // HSUB=10 (framebuffer), BLSB=00 (Zero, so bit 0 doesn't affect pen/bg)
        let ctrl_cvbs = DISPCTRL | BACKTRANS | (2 << 6) | VDL_VINTEN | VDL_HINTEN;
        let mut out_cvbs = [[0; 3]; 5];
        interpolate_line(&t_clio, ctrl_cvbs, &t_pixels, &mut out_cvbs).unwrap();
        assert_eq!(out_cvbs[0], [200, 60, 20]);
        assert_eq!(out_cvbs[1], [200, 60, 20]);
        assert_eq!(out_cvbs[2], [200, 60, 20]);
        assert_eq!(out_cvbs[3], [200, 60, 20]);
        assert_eq!(out_cvbs[4], [3, 4, 5]);

        // SlipStream (SrcSel=1) succeeds when no sampled pixel is transparent
        let opaque_pixels = [Pixels {
            previous: pen_rgb(2, 2, 2),
            current: pen_rgb(2, 2, 2),
        }];
        let mut out_ss = [[0; 3]; 1];
        interpolate_line(
            &t_clio,
            DISPCTRL | VDL_SLPDCEL | BACKTRANS | VDL_VINTEN,
            &opaque_pixels,
            &mut out_ss,
        )
        .unwrap();
        assert_eq!(out_ss[0], [200, 60, 20]);

        // SlipStream (SrcSel=1) fails when current OR sampled previous is transparent
        let ss_prev_trans = [Pixels {
            previous: 0,
            current: pen_rgb(2, 2, 2),
        }];
        // Not sampled when VINTEN=0 -> succeeds
        interpolate_line(
            &t_clio,
            DISPCTRL | VDL_SLPDCEL | BACKTRANS,
            &ss_prev_trans,
            &mut out_ss,
        )
        .unwrap();
        // Sampled when VINTEN=1 -> UnsupportedDisplay
        let ss_v_ctrl = DISPCTRL | VDL_SLPDCEL | BACKTRANS | VDL_VINTEN;
        assert_eq!(
            interpolate_line(&t_clio, ss_v_ctrl, &ss_prev_trans, &mut out_ss),
            Err(Error::UnsupportedDisplay(ss_v_ctrl))
        );
        // FORCETRANS with SlipStream -> UnsupportedDisplay
        let ss_force = DISPCTRL | VDL_SLPDCEL | FORCETRANS;
        assert_eq!(
            interpolate_line(&t_clio, ss_force, &opaque_pixels, &mut out_ss),
            Err(Error::UnsupportedDisplay(ss_force))
        );

        // PAL and S640 refusals
        for unsupported in [DISPCTRL | VDL_PALSEL, DISPCTRL | VDL_S640SEL] {
            assert_eq!(
                interpolate_line(&t_clio, unsupported, &opaque_pixels, &mut out_ss),
                Err(Error::UnsupportedDisplay(unsupported))
            );
        }

        // RANDOMEN refusal only when a sampled pixel activates window
        let rand_ctrl = DISPCTRL | VDL_CLUTBYPASSEN | VDL_RANDOMEN;
        interpolate_line(&t_clio, rand_ctrl, &opaque_pixels, &mut out_ss).unwrap();
        let win_only = [Pixels {
            previous: 0,
            current: 0x8000 | pen_rgb(1, 1, 1),
        }];
        assert_eq!(
            interpolate_line(&t_clio, rand_ctrl, &win_only, &mut out_ss),
            Err(Error::UnsupportedDisplay(rand_ctrl))
        );

        // LengthMismatch
        let mut wrong = [[0; 3]; 2];
        assert_eq!(
            interpolate_line(&t_clio, DISPCTRL, &opaque_pixels, &mut wrong),
            Err(Error::LengthMismatch)
        );
    }

    #[test]
    fn the_per_line_control_decode_answers_exactly_what_the_per_pixel_decode_answers() {
        //! `LineControls` exists only so the control word is decoded once a
        //! line instead of once a pixel. It must not be able to change a
        //! single answer, so both decodes are compared over every control
        //! field this routine reads, both window states, both CLUT banks and
        //! a PEN set that covers bit 15, bit 0, the green LSB and background.
        let mut clio = Clio::new(Revision::Red);
        for i in 0..32_u8 {
            clio.load_clut_word(clut_word(i, [i * 8, i * 4, i * 2]));
        }
        clio.load_clut_word(0xE011_2233);
        clio.finish_clut_line();
        for i in 0..32_u8 {
            clio.load_clut_word(clut_word(i, [i * 8 + 4, i * 4 + 2, i * 2 + 1]));
        }
        clio.load_clut_word(0xE0AA_BBCC);

        let fields = [
            VDL_CLUTBYPASSEN,
            VDL_SLPDCEL,
            VDL_WINSWAPHV,
            VDL_WINVINTEN,
            VDL_WINHINTEN,
            VDL_RANDOMEN,
            VDL_WINREPEN,
            VDL_SWAPHV,
            VDL_VINTEN,
            VDL_HINTEN,
            VDL_ONEVINTDIS,
            FORCETRANS,
            BACKTRANS,
            3 << 19, // WINVSUB
            3 << 17, // WINHSUB
            3 << 15, // WINBLSB
            3 << 8,  // VSUB
            3 << 6,  // HSUB
            3 << 4,  // BLSB
        ];
        let pens = [
            0x0000,
            0x0001,
            0x8000,
            0x8001,
            pen_rgb(2, 3, 4),
            pen_rgb(31, 31, 31),
            0x8000 | pen_rgb(13, 7, 21),
            0x7fff,
        ];

        // Every single field across its whole range, then the two-bit codes
        // in combination, so a mis-shifted code cannot hide behind a zero.
        let mut words: Vec<u32> = Vec::new();
        for field in fields {
            let low = field.trailing_zeros();
            for value in 0..=(field >> low) {
                words.push(DISPCTRL | (value << low));
            }
        }
        for v in 0..4 {
            for h in 0..4 {
                for b in 0..4 {
                    words.push(DISPCTRL | (v << 19) | (h << 17) | (b << 15));
                    words.push(DISPCTRL | (v << 8) | (h << 6) | (b << 4));
                }
            }
        }
        words.push(DISPCTRL | fields.iter().fold(0, |a, f| a | f));

        for word in words {
            let line = LineControls::decode(word);
            let transparency = TransparencyControl::from_display_control(word);
            for pen in pens {
                for window in [false, true] {
                    let reference = pixel_controls(word, pen, window);
                    let fast = line.pixel_controls(pen, window);
                    assert_eq!(
                        (
                            reference.v_en,
                            reference.h_en,
                            reference.v_sub,
                            reference.h_sub
                        ),
                        (fast.v_en, fast.h_en, fast.v_sub, fast.h_sub),
                        "controls disagree at {word:#010x} pen {pen:#06x} window {window}"
                    );
                }
                for bank in [ClutBank::Current, ClutBank::Previous] {
                    let reference = sample_pen(&clio, word, pen, bank, transparency);
                    let fast = line.sample_pen(&clio, pen, bank);
                    match (reference, fast) {
                        (Ok(a), Ok(b)) => assert_eq!(
                            (a.rgb, a.transparent),
                            (b.rgb, b.transparent),
                            "sample disagrees at {word:#010x} pen {pen:#06x}"
                        ),
                        (Err(a), Err(b)) => assert_eq!(
                            a, b,
                            "refusal disagrees at {word:#010x} pen {pen:#06x}"
                        ),
                        (a, b) => panic!(
                            "one refused and one did not at {word:#010x} pen {pen:#06x}: {a:?} vs {b:?}"
                        ),
                    }
                }
            }
        }
    }

    #[test]
    fn the_straight_line_matches_the_general_walker() {
        //! The vertical-only line is written out straight, bypassing the
        //! general walker's per-pixel control decode, scratch arrays and
        //! `Result`s. It must not be able to change a pixel, so for every
        //! control word that selects it, the straight line's output is
        //! compared against the general walker's over a line that covers
        //! both transparency decisions, both subposition bits and the
        //! background PEN.
        let mut clio = Clio::new(Revision::Red);
        for i in 0..32_u8 {
            clio.load_clut_word(clut_word(i, [i * 8, i * 4, i * 2]));
        }
        clio.load_clut_word(0xE011_2233);
        clio.finish_clut_line();
        for i in 0..32_u8 {
            clio.load_clut_word(clut_word(i, [i * 8 + 4, i * 4 + 2, i * 2 + 1]));
        }
        clio.load_clut_word(0xE0AA_BBCC);

        let row: Vec<Pixels> = (0..64u16)
            .map(|i| Pixels {
                previous: (i * 517) & 0x7fff | ((i & 1) << 15),
                current: (i * 1031) & 0x7fff | ((i & 2) << 14),
            })
            .chain([
                Pixels {
                    previous: 0,
                    current: 0,
                },
                Pixels {
                    previous: 1,
                    current: 0x8001,
                },
            ])
            .collect();

        // VINTEN on, HINTEN off, CLUTBYPASSEN off, SLPDCEL off: the straight
        // line. Sweep the subposition code, the H/V swap, ONEVINTDIS (which
        // turns VINTEN back off and so selects the flat fast path instead),
        // the blue LSB, and both transparency controls.
        for v_sub in 0..4u32 {
            for swap in [0, VDL_SWAPHV] {
                for blsb in 0..4u32 {
                    for trans in [0, FORCETRANS, BACKTRANS, FORCETRANS | BACKTRANS] {
                        let word =
                            DISPCTRL | VDL_VINTEN | (v_sub << 8) | swap | (blsb << 4) | trans;
                        let mut straight = vec![[0u8; 3]; row.len()];
                        interpolate_line(&clio, word, &row, &mut straight).unwrap();

                        // The general walker, reached by asking for the same
                        // line with HINTEN set and then undoing the
                        // horizontal step: instead compare against a direct
                        // replay of steps 1 and 2 with h_en false.
                        let line = LineControls::decode(word);
                        let mut walked = vec![[0u8; 3]; row.len()];
                        for (px, out) in row.iter().zip(walked.iter_mut()) {
                            let cur_window = line.bypass_en && (px.current & 0x8000 != 0);
                            let ctrl = pixel_controls(word, px.current, cur_window);
                            let transparency = TransparencyControl::from_display_control(word);
                            let cur = sample_pen(
                                &clio,
                                word,
                                px.current,
                                ClutBank::Current,
                                transparency,
                            )
                            .unwrap();
                            let sample = if ctrl.v_en {
                                let prev = sample_pen(
                                    &clio,
                                    word,
                                    px.previous,
                                    ClutBank::Previous,
                                    transparency,
                                )
                                .unwrap();
                                let (c_rgb, p_rgb) = match (cur.transparent, prev.transparent) {
                                    (true, false) => (prev.rgb, prev.rgb),
                                    (false, true) => (cur.rgb, cur.rgb),
                                    _ => (cur.rgb, prev.rgb),
                                };
                                if ctrl.v_sub {
                                    blend_3_1(p_rgb, c_rgb)
                                } else {
                                    blend_3_1(c_rgb, p_rgb)
                                }
                            } else {
                                cur.rgb
                            };
                            *out = sample;
                        }
                        assert_eq!(straight, walked, "line disagrees at {word:#010x}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_constant_subposition_decode_agrees_with_the_per_pixel_one() {
        //! `decode_subpos_constant` is only allowed to answer for the codes
        //! that do not read the framebuffer bit; where it answers, it must
        //! answer what `decode_subpos` answers for either bit.
        for code in 0..0x100u32 {
            match decode_subpos_constant(code) {
                Some(value) => {
                    for bit in [false, true] {
                        assert_eq!(decode_subpos(code, bit), value, "code {code:#04x}");
                    }
                }
                None => {
                    assert!(decode_subpos(code, true));
                    assert!(!decode_subpos(code, false));
                }
            }
        }
    }

    /// Authority: Opera Hardware Specification (1993-08-18), §3.15.2, p.79
    /// ("The 15 bits of PEN from the frame buffer are split into three 5 bit
    /// values, each of which addresses one of the three CLUTs") and §3.15.1,
    /// p.78 (one of the CLUT address inputs "comes from the double buffer
    /// logic"); §3.15.3, p.79 (the linear bypass "is used for the 'window'
    /// display", enabled and bit 15 = 1).
    ///
    /// A line with no interpolation, no bypass and no overlay must publish
    /// each frame-buffer word through the *current* bank's three tables, in
    /// red/green/blue order, with no neighbour mixed in. This is the property
    /// that lets a capture be read back as frame-buffer pens: it is how
    /// Killing Time's colour noise was shown to be the title's own data
    /// rather than a display fault (docs/investigations.md). Load a different
    /// ramp into each bank so a bank mix-up cannot pass, and a ramp that is
    /// not symmetric in the channels so a channel swap cannot either.
    #[test]
    fn an_uninterpolated_line_publishes_each_pen_through_the_current_bank() {
        let mut clio = Clio::new(Revision::Red);
        // Previous bank: a ramp no assertion below expects to see.
        for pen in 0..32_u8 {
            clio.load_clut_word(clut_word(pen, [255 - pen * 8, 7, pen]));
        }
        clio.finish_clut_line();
        // Current bank: the identity ramp, and a different scale per channel.
        for pen in 0..32_u8 {
            clio.load_clut_word(clut_word(
                pen,
                [((u32::from(pen) * 255) / 31) as u8, pen * 4, 128 + pen * 2],
            ));
        }

        // Neighbouring pens differ in every channel, so a blend with either
        // neighbour would show. BLSB = Blue (10), so blue keeps bit 0.
        let pens = [
            pen_rgb(0, 31, 7),
            pen_rgb(16, 1, 30),
            pen_rgb(31, 12, 0),
            pen_rgb(5, 20, 21),
        ];
        let pixels: Vec<Pixels> = pens
            .iter()
            .map(|&current| Pixels {
                // A previous input that would be visible if it were consulted.
                previous: pen_rgb(3, 3, 3),
                current,
            })
            .collect();
        let mut out = [[0; 3]; 4];
        interpolate_line(&clio, DISPCTRL | (2 << 4), &pixels, &mut out).unwrap();
        for (x, &pen) in pens.iter().enumerate() {
            let (r, g, b) = (
                ((pen >> 10) & 31) as u32,
                ((pen >> 5) & 31) as u32,
                (pen & 31) as u32,
            );
            assert_eq!(
                out[x],
                [((r * 255) / 31) as u8, (g * 4) as u8, (128 + b * 2) as u8,],
                "pen {pen:#06x} at x={x}"
            );
        }
    }
}
