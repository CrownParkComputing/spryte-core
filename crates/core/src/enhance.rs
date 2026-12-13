// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0

//! Authority: Opera Hardware Addresses, 1993-10-20, sections 2.1 and 2.4;
//! 3DO SDK hardware.h, VDL DMA control; WO 94/10643, Tables 1.1 and 1.6-1.7;
//! Briefs 012 and 014; CLEAN-ROOM.md, section 6.
//!
//! Presentation and execution policy, separate from program-readable state.

pub mod resolution {
    //! Authority: Opera Hardware Addresses, 1993-10-20, section 2.1, pp.8-9,13;
    //! 3DO SDK hardware.h, VDL DMA control and VDL_DISPMOD_MASK definitions.
    //!
    //! The brief attributes DISPMOD to CLIO; the PDF puts these fields in
    //! MADAM. Use Opera for MSYSBITS and the SDK for VDL DMA words: BLUE's
    //! encoding 3 means 1024, whereas VDL's encoding 3 means 640.

    use crate::profile::Profile;

    /// Select the documented word layout explicitly; no FZ-1 revision is assumed.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum DisplayControl {
        BrownMsysbits(u32),
        BlueMsysbits(u32),
        VdlDma(u32),
    }

    /// Horizontal pixel count and raw VDL flags, before display interpolation.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct OutputMode {
        pub width: u16,
        pub vdl_480res: bool,
        pub vdl_640sc: bool,
    }

    impl OutputMode {
        /// Decode only the selected field. NU/reserved encodings return None;
        /// the corpus supplies no output for them, so do not invent a fallback.
        pub fn decode(control: DisplayControl) -> Option<Self> {
            let width = match control {
                DisplayControl::BrownMsysbits(word) => match (word >> 5) & 3 {
                    0 => 320,
                    1 => 384,
                    _ => return None,
                },
                DisplayControl::BlueMsysbits(word) => match (word >> 10) & 7 {
                    0 => 320,
                    1 => 384,
                    2 => 512,
                    3 => 1024,
                    _ => return None,
                },
                DisplayControl::VdlDma(word) => match (word & 0x0380_0000) >> 23 {
                    0 => 320,
                    1 => 384,
                    2 => 512,
                    3 => 640,
                    4 => 1024,
                    _ => return None,
                },
            };
            let (vdl_480res, vdl_640sc) = match control {
                DisplayControl::VdlDma(word) => (word & 0x0008_0000 != 0, word & 0x0400_0000 != 0),
                _ => (false, false),
            };
            // The SDK names these flags but does not define their complete
            // scanout semantics. Preserve them; neither overrides DISPMOD here.
            Some(Self {
                width,
                vdl_480res,
                vdl_640sc,
            })
        }
    }

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum FrameError {
        ZeroDimensionOrScale,
        PixelCount,
        TooLarge,
        AllocationFailed,
    }

    /// An owned host image, never mapped into emulated VRAM or registers.
    /// Pixels are opaque host u32 values, not a hardware pixel encoding.
    #[derive(Debug, PartialEq, Eq)]
    pub struct Framebuffer {
        pub width: usize,
        pub height: usize,
        pub pixels: Vec<u32>,
    }

    /// Copy a resolved hardware picture; only Optimised may enlarge it.
    ///
    /// DISPMOD supplies horizontal size, not active height. The caller supplies
    /// active lines; Opera's 240V x 320H is a REGCTL1 clip example, not a reset
    /// mode or a rule for all displays. Native interpolation/field assembly
    /// belongs to the video hardware, before this optional presentation step.
    ///
    /// Integer nearest-neighbour replication is project policy (Brief 012),
    /// not hardware behaviour. A valid scale is ignored by Original. Invalid
    /// dimensions, counts, arithmetic or allocations return errors in both.
    pub fn present(
        profile: Profile,
        width: usize,
        height: usize,
        pixels: &[u32],
        scale: usize,
    ) -> Result<Framebuffer, FrameError> {
        if width == 0 || height == 0 || scale == 0 {
            return Err(FrameError::ZeroDimensionOrScale);
        }
        let count = width.checked_mul(height).ok_or(FrameError::TooLarge)?;
        if pixels.len() != count {
            return Err(FrameError::PixelCount);
        }
        let scale = if profile.may_scale_output() { scale } else { 1 };
        let width_out = width.checked_mul(scale).ok_or(FrameError::TooLarge)?;
        let height_out = height.checked_mul(scale).ok_or(FrameError::TooLarge)?;
        let count_out = width_out
            .checked_mul(height_out)
            .ok_or(FrameError::TooLarge)?;
        let mut output = Vec::new();
        output
            .try_reserve_exact(count_out)
            .map_err(|_| FrameError::AllocationFailed)?;
        for y in 0..height_out {
            for x in 0..width_out {
                output.push(pixels[(y / scale) * width + x / scale]);
            }
        }
        Ok(Framebuffer {
            width: width_out,
            height: height_out,
            pixels: output,
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn documented_dispmode_fields() {
            // Opera section 2.1, pp.8-9: BROWN and BLUE MSYSBITS.
            for (code, expected) in [Some(320), Some(384), None, None].into_iter().enumerate() {
                for other_bits in [0, !0x60] {
                    assert_eq!(
                        OutputMode::decode(DisplayControl::BrownMsysbits(
                            (code as u32) << 5 | other_bits
                        ))
                        .map(|mode| mode.width),
                        expected
                    );
                }
            }
            for (code, expected) in [
                Some(320),
                Some(384),
                Some(512),
                Some(1024),
                None,
                None,
                None,
                None,
            ]
            .into_iter()
            .enumerate()
            {
                for other_bits in [0, !0x1c00] {
                    assert_eq!(
                        OutputMode::decode(DisplayControl::BlueMsysbits(
                            (code as u32) << 10 | other_bits
                        ))
                        .map(|mode| mode.width),
                        expected
                    );
                }
            }
            // SDK hardware.h: VDL_DISPMOD_*, VDL_480RES, VDL_640SC.
            for (code, expected) in [
                Some(320),
                Some(384),
                Some(512),
                Some(640),
                Some(1024),
                None,
                None,
                None,
            ]
            .into_iter()
            .enumerate()
            {
                for flags in [0, 0x0008_0000, 0x0400_0000, 0x0408_0000] {
                    for other_bits in [0, !0x0788_0000] {
                        let mode = OutputMode::decode(DisplayControl::VdlDma(
                            (code as u32) << 23 | flags | other_bits,
                        ));
                        assert_eq!(mode.map(|mode| mode.width), expected);
                        if let Some(mode) = mode {
                            assert_eq!(mode.vdl_480res, flags & 0x0008_0000 != 0);
                            assert_eq!(mode.vdl_640sc, flags & 0x0400_0000 != 0);
                        }
                    }
                }
            }
        }

        #[test]
        fn only_presentation_is_scaled() {
            let mode = OutputMode::decode(DisplayControl::VdlDma(0)).unwrap();
            let mut pixels = vec![0; usize::from(mode.width) * 240];
            pixels[0] = 1;
            pixels[319] = 2;
            pixels[320] = 3;
            pixels[320 * 240 - 1] = 4;
            let before = pixels.clone();
            let native = present(Profile::Original, 320, 240, &pixels, 2).unwrap();
            let scaled = present(Profile::Optimised, 320, 240, &pixels, 2).unwrap();
            assert_eq!((native.width, native.height), (320, 240));
            assert_eq!(native.pixels, before);
            assert_eq!((scaled.width, scaled.height), (640, 480));
            assert_eq!(scaled.pixels.len(), 640 * 480);
            assert_eq!(&scaled.pixels[..4], &[1, 1, 0, 0]);
            assert_eq!(&scaled.pixels[640..644], &[1, 1, 0, 0]);
            assert_eq!(&scaled.pixels[638..642], &[2, 2, 1, 1]);
            assert_eq!(&scaled.pixels[1280..1284], &[3, 3, 0, 0]);
            assert_eq!(&scaled.pixels[640 * 480 - 2..], &[4, 4]);
            assert_eq!(pixels, before);
            // Already-resolved scanout may have different dimensions.
            assert_eq!(
                present(Profile::Optimised, 2, 2, &[1, 2, 3, 4], 2)
                    .unwrap()
                    .pixels,
                [1, 1, 2, 2, 1, 1, 2, 2, 3, 3, 4, 4, 3, 3, 4, 4]
            );
        }

        #[test]
        fn invalid_frames_are_rejected() {
            for profile in [Profile::Original, Profile::Optimised] {
                assert_eq!(
                    present(profile, 0, 1, &[], 1),
                    Err(FrameError::ZeroDimensionOrScale)
                );
                assert_eq!(
                    present(profile, 1, 0, &[], 1),
                    Err(FrameError::ZeroDimensionOrScale)
                );
                assert_eq!(
                    present(profile, 1, 1, &[0], 0),
                    Err(FrameError::ZeroDimensionOrScale)
                );
                assert_eq!(present(profile, 2, 1, &[0], 1), Err(FrameError::PixelCount));
                assert_eq!(
                    present(profile, 1, 1, &[0, 1], 1),
                    Err(FrameError::PixelCount)
                );
                assert_eq!(
                    present(profile, usize::MAX, 2, &[], 1),
                    Err(FrameError::TooLarge)
                );
            }
            assert_eq!(
                present(Profile::Optimised, 2, 1, &[0, 1], usize::MAX),
                Err(FrameError::TooLarge)
            );
            assert_eq!(
                present(Profile::Optimised, 1, 1, &[0], usize::MAX),
                Err(FrameError::TooLarge)
            );
            assert_eq!(
                present(Profile::Optimised, 1, 1, &[0], 1 << (usize::BITS / 2 - 1)),
                Err(FrameError::AllocationFailed)
            );
            assert_eq!(
                present(Profile::Original, 1, 1, &[7], usize::MAX)
                    .unwrap()
                    .pixels,
                [7]
            );
        }
    }
}

pub mod present {
    //! Authority: Opera Hardware Addresses, 1993-10-20, sections 2.1 and 2.4;
    //! 3DO SDK hardware.h, VDL_DISPMOD definitions; WO 94/10643, Tables 1.1
    //! and 1.6-1.7; Brief 014, enhance.present; CLEAN-ROOM.md, section 6.
    //!
    //! Width comes from resolution::OutputMode; cel decoding belongs upstream.
    //! All reconstruction and display correction below is project policy,
    //! not a corpus claim. Positive integer scales apply equally to both axes.
    //! Bilinear weights sum to one, with edge clamping and pixel-centre mapping
    //! (x + 1/2) / scale - 1/2. Exact integer arithmetic and one half-up rounding
    //! preserve flat fields and symmetry without platform-dependent floats.
    //! Interpolation uses supplied RGB code values, not assumed linear light.
    //! Per-channel display LUTs follow reconstruction; identity is the default
    //! because the corpus specifies no source transfer curve or host display.

    use super::resolution::{FrameError, OutputMode};
    use crate::profile::Profile;

    /// Temporary input contract for the future madam/frame.rs producer.
    /// The caller resolves hardware colour decoding, palettes and scanout first,
    /// supplying row-major RGB8 code values at the decoded hardware width.
    /// RGB8 and this adapter are project choices, not hardware storage formats.
    /// Active height is supplied; VDL flags do not invent scanout semantics here.
    #[derive(Debug, Clone, Copy)]
    pub struct Frame<'a> {
        pub mode: OutputMode,
        pub height: usize,
        pub pixels: &'a [[u8; 3]],
    }

    /// Owned host pixels, never written back to the machine.
    #[derive(Debug, PartialEq, Eq)]
    pub struct PresentedFrame {
        pub width: usize,
        pub height: usize,
        pub pixels: Vec<[u8; 3]>,
    }

    /// Frontend-supplied RGB response maps for its chosen display.
    /// Tables map reconstructed source code values to display code values.
    /// Display measurement/profile loading is outside this frame-only routine.
    pub struct DisplayCorrection {
        pub channels: [[u8; 256]; 3],
    }

    impl Default for DisplayCorrection {
        /// Authority: Brief 014; CLEAN-ROOM.md, section 6. No assumed calibration.
        fn default() -> Self {
            Self {
                channels: std::array::from_fn(|_| std::array::from_fn(|value| value as u8)),
            }
        }
    }

    /// Authority: Brief 014, presentation-only rule; CLEAN-ROOM.md, section 6.
    ///
    /// Only Optimised reconstructs and corrects. Original copies native RGB8
    /// exactly, ignoring display tables and any positive scale. Both reject
    /// invalid input, arithmetic overflow and failed output allocation.
    /// No bus, mutable hardware, timing callback or frame producer is accepted.
    pub fn present(
        profile: Profile,
        frame: Frame<'_>,
        scale: usize,
        display: &DisplayCorrection,
    ) -> Result<PresentedFrame, FrameError> {
        let width = usize::from(frame.mode.width);
        if width == 0 || frame.height == 0 || scale == 0 {
            return Err(FrameError::ZeroDimensionOrScale);
        }
        let count = width
            .checked_mul(frame.height)
            .ok_or(FrameError::TooLarge)?;
        if frame.pixels.len() != count {
            return Err(FrameError::PixelCount);
        }
        let enhanced = profile.may_scale_output();
        let scale = if enhanced { scale } else { 1 };
        let width_out = width.checked_mul(scale).ok_or(FrameError::TooLarge)?;
        let height_out = frame
            .height
            .checked_mul(scale)
            .ok_or(FrameError::TooLarge)?;
        let count_out = width_out
            .checked_mul(height_out)
            .ok_or(FrameError::TooLarge)?;
        let mut pixels = Vec::new();
        pixels
            .try_reserve_exact(count_out)
            .map_err(|_| FrameError::AllocationFailed)?;
        if !enhanced {
            pixels.extend_from_slice(frame.pixels);
        } else {
            // count_out bounds scale^2 by usize::MAX. Consequently these
            // weights and their RGB sums fit u128 on 16/32/64-bit hosts.
            let denominator = 2 * scale as u128;
            let total = denominator * denominator;
            // Axis sampling depends on the output index alone, so sample each
            // axis once per frame rather than once per pixel.
            let xs: Vec<(usize, usize, u128, u128)> = (0..width_out)
                .map(|x| {
                    let (left, right, fx) = axis(x, scale, width);
                    (left, right, fx, denominator - fx)
                })
                .collect();
            let ys: Vec<(usize, usize, u128, u128)> = (0..height_out)
                .map(|y| {
                    let (top, bottom, fy) = axis(y, scale, frame.height);
                    (top, bottom, fy, denominator - fy)
                })
                .collect();
            // total is (2*scale)^2: a power of two whenever scale is, so the
            // round-half-up division is an exact shift instead of a divide.
            let shift = if total.is_power_of_two() {
                Some(total.trailing_zeros())
            } else {
                None
            };
            let half = total / 2;
            // 64-bit weights and sums stay exact while the largest sum fits
            // 512*total; the 128-bit path keeps absurd scales exact.
            if total <= (u64::MAX / 512) as u128 {
                let xs: Vec<(usize, usize, u64, u64)> = xs
                    .iter()
                    .map(|(left, right, fx, dx)| (*left, *right, *fx as u64, *dx as u64))
                    .collect();
                let ys: Vec<(usize, usize, u64, u64)> = ys
                    .iter()
                    .map(|(top, bottom, fy, dy)| (*top, *bottom, *fy as u64, *dy as u64))
                    .collect();
                let plan = Plan {
                    xs: &xs,
                    ys: &ys,
                    total: total as u64,
                    half: half as u64,
                    shift,
                    display,
                };
                scale_frame(frame.pixels, width, &plan, &mut pixels);
            } else {
                let plan = Plan {
                    xs: &xs,
                    ys: &ys,
                    total,
                    half,
                    shift,
                    display,
                };
                scale_frame(frame.pixels, width, &plan, &mut pixels);
            }
        }
        Ok(PresentedFrame {
            width: width_out,
            height: height_out,
            pixels,
        })
    }

    /// One frame's sampling plan: axis taps, weights and the response map.
    struct Plan<'a, T> {
        xs: &'a [(usize, usize, T, T)],
        ys: &'a [(usize, usize, T, T)],
        total: T,
        half: T,
        shift: Option<u32>,
        display: &'a DisplayCorrection,
    }

    /// One scaled pass: bilinear weights per axis, one exact round-half-up
    /// to a code value, then the display response map.
    ///
    /// The arithmetic is generic so ordinary host scales run in 64-bit
    /// arithmetic; the caller chooses the width that keeps the sums exact.
    fn scale_frame<T>(source: &[[u8; 3]], width: usize, plan: &Plan<'_, T>, out: &mut Vec<[u8; 3]>)
    where
        T: Copy
            + From<u8>
            + TryInto<usize>
            + std::ops::Mul<Output = T>
            + std::ops::Add<Output = T>
            + std::ops::Shr<u32, Output = T>
            + std::ops::Div<Output = T>,
    {
        for &(top, bottom, fy, dy) in plan.ys.iter() {
            for &(left, right, fx, dx) in plan.xs.iter() {
                let weights = [dx * dy, fx * dy, dx * fy, fx * fy];
                let samples = [
                    source[top * width + left],
                    source[top * width + right],
                    source[bottom * width + left],
                    source[bottom * width + right],
                ];
                out.push(std::array::from_fn(|channel| {
                    let mut sum = T::from(0u8);
                    for (pixel, weight) in samples.iter().zip(weights) {
                        sum = sum + T::from(pixel[channel]) * weight;
                    }
                    let rounded = sum + plan.half;
                    let index: usize = match plan.shift {
                        Some(bits) => (rounded >> bits).try_into().unwrap_or(usize::MAX),
                        None => (rounded / plan.total).try_into().unwrap_or(usize::MAX),
                    };
                    plan.display.channels[channel][index]
                }));
            }
        }
    }

    /// Authority: Brief 014, fixed geometry; CLEAN-ROOM.md, section 6.
    /// Centred rational coordinate, clamped to the first/last source sample.
    fn axis(output: usize, scale: usize, length: usize) -> (usize, usize, u128) {
        let numerator = (2 * output as u128 + 1).saturating_sub(scale as u128);
        let denominator = 2 * scale as u128;
        let low = ((numerator / denominator) as usize).min(length - 1);
        (low, (low + 1).min(length - 1), numerator % denominator)
    }

    #[cfg(test)]
    mod tests {
        //! Authority: Brief 014, reconstruction properties and isolation rule;
        //! CLEAN-ROOM.md, section 6. Synthetic frames, no machine required.

        use super::*;
        use crate::enhance::resolution::DisplayControl;

        #[test]
        fn presentation_is_frame_only_and_profile_gated() {
            let mode = OutputMode::decode(DisplayControl::VdlDma(0)).unwrap();
            let width = usize::from(mode.width);
            let pixels: Vec<_> = (0..width * 2)
                .map(|i| [i as u8, (i / 2) as u8, 255 - i as u8])
                .collect();
            let before = pixels.clone();
            let frame = Frame {
                mode,
                height: 2,
                pixels: &pixels,
            };
            // Deliberately non-identity, channel-distinct response maps.
            let display = DisplayCorrection {
                channels: [
                    std::array::from_fn(|v| 255 - v as u8),
                    std::array::from_fn(|v| (v / 2) as u8),
                    [17; 256],
                ],
            };
            for scale in [1, 2, 3, 4] {
                let original = present(Profile::Original, frame, scale, &display).unwrap();
                assert_eq!((original.width, original.height), (width, 2));
                assert_eq!(original.pixels, before);
                let enhanced = present(Profile::Optimised, frame, scale, &display).unwrap();
                assert_eq!(
                    (enhanced.width, enhanced.height),
                    (width * scale, 2 * scale)
                );
                assert_eq!(enhanced.pixels.len(), enhanced.width * enhanced.height);
                assert_eq!(enhanced.pixels[0], [255, 0, 17]);
                assert_eq!(
                    enhanced,
                    present(Profile::Optimised, frame, scale, &display).unwrap()
                );
                // Apply correction after reconstruction, not to source pixels.
                let reconstructed = present(
                    Profile::Optimised,
                    frame,
                    scale,
                    &DisplayCorrection::default(),
                )
                .unwrap();
                for (actual, source) in enhanced.pixels.iter().zip(reconstructed.pixels) {
                    assert_eq!(*actual, [255 - source[0], source[1] / 2, 17]);
                }
                assert_eq!(pixels, before);
                assert_eq!(frame.mode, mode);
            }
            assert_eq!(
                present(Profile::Original, frame, usize::MAX, &display)
                    .unwrap()
                    .pixels,
                before
            );
        }

        #[test]
        fn flat_fields_keep_their_colour_at_every_scale() {
            let display = DisplayCorrection::default();
            for code in 0..=4 {
                let mode = OutputMode::decode(DisplayControl::VdlDma(code << 23)).unwrap();
                for colour in [[0, 0, 0], [255, 255, 255], [1, 127, 254]] {
                    let pixels = vec![colour; usize::from(mode.width)];
                    let frame = Frame {
                        mode,
                        height: 1,
                        pixels: &pixels,
                    };
                    for scale in [1, 2, 3, 4, 7] {
                        let output = present(Profile::Optimised, frame, scale, &display).unwrap();
                        assert_eq!(output.width, usize::from(mode.width) * scale);
                        assert_eq!(output.height, scale);
                        assert!(output.pixels.iter().all(|pixel| *pixel == colour));
                    }
                }
            }
        }

        #[test]
        fn reconstruction_is_centred_bilinear_with_clamped_edges() {
            let mode = OutputMode::decode(DisplayControl::VdlDma(0)).unwrap();
            let width = usize::from(mode.width);
            let mut pixels = vec![[0; 3]; width * 3];
            for y in 0..3 {
                for x in 0..width {
                    // Independent axes and a centre-symmetric feature.
                    pixels[y * width + x] = [
                        if x >= width / 2 { 240 } else { 0 },
                        (y * 120) as u8,
                        if x == width / 2 - 1 || x == width / 2 {
                            240
                        } else {
                            0
                        },
                    ];
                }
            }
            let frame = Frame {
                mode,
                height: 3,
                pixels: &pixels,
            };
            for scale in [1, 2, 3, 4] {
                let output = present(
                    Profile::Optimised,
                    frame,
                    scale,
                    &DisplayCorrection::default(),
                )
                .unwrap();
                let middle = output.height / 2;
                assert_eq!(output.pixels[0], [0, 0, 0]);
                assert_eq!(*output.pixels.last().unwrap(), [240, 240, 0]);
                for y in 0..output.height {
                    for x in 0..output.width {
                        let here = output.pixels[y * output.width + x];
                        let mirrored = output.pixels[y * output.width + output.width - 1 - x];
                        assert_eq!(u16::from(here[0]) + u16::from(mirrored[0]), 240);
                        assert_eq!(here[2], mirrored[2]);
                        let vertical = output.pixels[(output.height - 1 - y) * output.width + x];
                        assert_eq!(u16::from(here[1]) + u16::from(vertical[1]), 240);
                    }
                }
                // 2x maps these centres to 1/4 and 3/4 across each step.
                if scale == 2 {
                    let centre = middle * output.width + output.width / 2;
                    assert_eq!(
                        &output.pixels[centre - 2..centre + 2],
                        &[
                            [0, 150, 180],
                            [60, 150, 240],
                            [180, 150, 240],
                            [240, 150, 180],
                        ]
                    );
                    // Both axes contribute, rounded only after the four taps.
                    assert_eq!(
                        output.pixels[output.width + output.width / 2 - 1],
                        [60, 30, 240]
                    );
                }
            }
            // A single source sample exercises the product of both weights.
            // Value 2 also distinguishes one rounding from two rounded lerps.
            pixels.fill([0; 3]);
            pixels[width + width / 2] = [2, 255, 129];
            let output = present(
                Profile::Optimised,
                Frame {
                    mode,
                    height: 3,
                    pixels: &pixels,
                },
                2,
                &DisplayCorrection::default(),
            )
            .unwrap();
            assert_eq!(
                output.pixels[output.width + output.width / 2 - 1],
                [0, 16, 8]
            );
            assert_eq!(
                output.pixels[2 * output.width + output.width / 2],
                [1, 143, 73]
            );
        }

        #[test]
        fn invalid_frames_and_unrepresentable_outputs_are_rejected() {
            let mode = OutputMode::decode(DisplayControl::VdlDma(0)).unwrap();
            let display = DisplayCorrection::default();
            let pixels = vec![[0; 3]; usize::from(mode.width)];
            let frame = Frame {
                mode,
                height: 1,
                pixels: &pixels,
            };
            for profile in [Profile::Original, Profile::Optimised] {
                assert_eq!(
                    present(profile, frame, 0, &display),
                    Err(FrameError::ZeroDimensionOrScale)
                );
                assert_eq!(
                    present(profile, Frame { height: 0, ..frame }, 1, &display),
                    Err(FrameError::ZeroDimensionOrScale)
                );
                assert_eq!(
                    present(
                        profile,
                        Frame {
                            mode: OutputMode { width: 0, ..mode },
                            ..frame
                        },
                        1,
                        &display
                    ),
                    Err(FrameError::ZeroDimensionOrScale)
                );
                assert_eq!(
                    present(
                        profile,
                        Frame {
                            pixels: &pixels[..pixels.len() - 1],
                            ..frame
                        },
                        1,
                        &display
                    ),
                    Err(FrameError::PixelCount)
                );
                assert_eq!(
                    present(
                        profile,
                        Frame {
                            height: usize::MAX,
                            ..frame
                        },
                        1,
                        &display
                    ),
                    Err(FrameError::TooLarge)
                );
            }
            for scale in [usize::MAX, 1 << (usize::BITS / 2)] {
                assert_eq!(
                    present(Profile::Optimised, frame, scale, &display),
                    Err(FrameError::TooLarge)
                );
            }
            // Pixel count fits, but its RGB8 allocation exceeds isize::MAX.
            let scale = 1 << (usize::BITS / 2 - 5);
            assert_eq!(
                present(Profile::Optimised, frame, scale, &display),
                Err(FrameError::AllocationFailed)
            );
        }
    }
}

pub mod speed {
    //! Authority: Opera Hardware Addresses, 1993-10-20, section 2.4, pp.22-24;
    //! Brief 012, enhance.speed and golden-trace invariant.
    //!
    //! HCNT/VCNT, field state and interrupts are observable. Skipping host work
    //! never authorises skipping their advancement or changing emulated time.

    use crate::profile::Profile;

    /// Classification must cover every future read and indirect effect,
    /// including RAM, registers, DMA, interrupts, input, audio and timing.
    #[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
    pub enum Observability {
        /// No proof is available. Treat conservatively as observable.
        #[default]
        Unknown,
        ProgramVisible,
        /// Proven to have no effect on any program observation, now or later.
        /// Absence of a read so far, or an offscreen pixel, is not such proof.
        Unobservable,
    }

    pub fn may_skip(profile: Profile, work: Observability) -> bool {
        profile.may_skip_unobservable_work() && work == Observability::Unobservable
    }

    /// Enforce the rule at dispatch: hardware advancement always runs, then
    /// the classified work runs unless the profile and proof permit skipping.
    /// The caller must put all required cycle accounting and device effects in
    /// `advance_hardware`; these are never conditional on host work completing.
    /// `None` means no result was computed, not a replacement hardware value.
    ///
    /// The corpus supplies no general observability analysis or safe raster
    /// lookahead distance. Classification is a caller proof obligation, checked
    /// by replay_under_both_profiles before an optimisation can claim traced.
    /// No speculative hardware writes or ahead-of-beam scheduler are invented.
    pub fn execute_work<T>(
        profile: Profile,
        work: Observability,
        advance_hardware: impl FnOnce(),
        execute: impl FnOnce() -> T,
    ) -> Option<T> {
        advance_hardware();
        if may_skip(profile, work) {
            None
        } else {
            Some(execute())
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use std::cell::Cell;

        #[test]
        fn readable_counters_are_never_skipped() {
            // Opera section 2.4 p.23: HCNT bits 10:0, VCNT bits 10:0 and
            // field bit 11 are R/W, hence observable even between frames.
            for profile in [Profile::Original, Profile::Optimised] {
                for (offset, value) in [(0x30, 0x7ff), (0x34, 0x7ff), (0x34, 0x800)] {
                    for proof in [Observability::ProgramVisible, Observability::Unknown] {
                        let register = Cell::new(0);
                        let reads = Cell::new(0);
                        assert!(!may_skip(profile, proof));
                        let result = execute_work(
                            profile,
                            proof,
                            || register.set(value),
                            || {
                                reads.set(reads.get() + 1);
                                (offset, register.get())
                            },
                        );
                        assert_eq!(result, Some((offset, value)));
                        assert_eq!(reads.get(), 1);
                    }
                }
            }
        }

        #[test]
        fn skipping_host_work_preserves_hardware_advancement() {
            assert_eq!(Observability::default(), Observability::Unknown);
            for profile in [Profile::Original, Profile::Optimised] {
                let cycles = Cell::new(0);
                let register = Cell::new(0);
                let host_runs = Cell::new(0);
                let result = execute_work(
                    profile,
                    Observability::Unobservable,
                    || {
                        cycles.set(cycles.get() + 17);
                        register.set(0x800);
                    },
                    || {
                        host_runs.set(host_runs.get() + 1);
                        42
                    },
                );
                assert_eq!((cycles.get(), register.get()), (17, 0x800));
                if profile == Profile::Original {
                    assert_eq!(result, Some(42));
                    assert_eq!(host_runs.get(), 1);
                } else {
                    assert_eq!(result, None);
                    assert_eq!(host_runs.get(), 0);
                }
            }
        }
    }
}
/// Linear blend of two host pixels.
///
/// `numerator`/`denominator` is the weight of `b` in the pair, with
/// `numerator <= denominator` and `denominator > 0`. Integer arithmetic
/// throughout, so the result is the same on every host.
fn blend_pixel(a: [u8; 3], b: [u8; 3], numerator: u128, denominator: u128) -> [u8; 3] {
    std::array::from_fn(|channel| {
        let (va, vb) = (u128::from(a[channel]), u128::from(b[channel]));
        ((va * (denominator - numerator) + vb * numerator) / denominator) as u8
    })
}

/// Linear blend of two host frames of equal length.
fn blend_frames(a: &[[u8; 3]], b: &[[u8; 3]], numerator: u128, denominator: u128) -> Vec<[u8; 3]> {
    a.iter()
        .zip(b)
        .map(|(pa, pb)| blend_pixel(*pa, *pb, numerator, denominator))
        .collect()
}

/// The sample at `position` in a line of `length` samples, mirrored at the
/// edges.
///
/// A position outside the line is reflected back into it without
/// repeating the edge sample, so a window is always a true neighbourhood
/// of the frame and is not biased towards the edge.
fn reflect(position: i64, length: usize) -> usize {
    if length <= 1 {
        return 0;
    }
    let last = length as i64 - 1;
    let mut position = position;
    if position < 0 {
        position = -position;
    }
    if position > last {
        position = 2 * last - position;
    }
    position.clamp(0, last) as usize
}

pub mod dither {
    //! Authority: CLEAN-ROOM.md section 6, "Upgrade the game, not the
    //! output"; SCOPE.md, "Two products from one core";
    //! docs/two-products.md, "Declared upgrades". The hardware's own
    //! ordered-dither pattern is not in the corpus, so the lift below is
    //! new project presentation policy, declared as a lift rather than
    //! claimed as hardware fact.
    //!
    //! Only Optimised averages each pixel of the decoded native frame
    //! with its right and lower neighbours in a mirrored 2x2
    //! neighbourhood, which cancels a one-pixel checkerboard dither
    //! pattern. Original returns the frame unchanged.
    //!
    //! The routine reads an owned copy of the frame: it never touches
    //! VRAM, registers or emulated timing, so the picture the program
    //! drew and the cadence it observes are unchanged.

    use super::reflect;
    use crate::profile::Profile;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum LiftError {
        ZeroDimension,
        PixelCount,
        TooLarge,
    }

    /// Lift the dither pattern out of a decoded native frame.
    ///
    /// The neighbourhood is mirrored at the frame edges, so every pixel
    /// is the mean of a true 2x2 neighbourhood and a flat field is left
    /// exactly as it was. The kernel is a project choice declared in the
    /// ledger row, not a reconstruction of any hardware dither circuit.
    pub fn lift(
        profile: Profile,
        pixels: &[[u8; 3]],
        width: usize,
        height: usize,
    ) -> Result<Vec<[u8; 3]>, LiftError> {
        if width == 0 || height == 0 {
            return Err(LiftError::ZeroDimension);
        }
        let count = width.checked_mul(height).ok_or(LiftError::TooLarge)?;
        if pixels.len() != count {
            return Err(LiftError::PixelCount);
        }
        if !profile.may_lift_compromises() {
            return Ok(pixels.to_vec());
        }
        let mut out = Vec::new();
        out.try_reserve_exact(count)
            .map_err(|_| LiftError::TooLarge)?;
        for y in 0..height {
            for x in 0..width {
                let right = reflect(x as i64 + 1, width);
                let down = reflect(y as i64 + 1, height);
                let taps = [
                    pixels[y * width + x],
                    pixels[y * width + right],
                    pixels[down * width + x],
                    pixels[down * width + right],
                ];
                out.push(std::array::from_fn(|channel| {
                    (taps.iter().map(|p| u32::from(p[channel])).sum::<u32>() / 4) as u8
                }));
            }
        }
        Ok(out)
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::enhance::present;
        use crate::enhance::resolution::OutputMode;

        #[test]
        fn only_optimised_cancels_checkerboard_dither_noise() {
            let width = 4;
            let height = 2;
            // A one-pixel checkerboard: what an ordered 2x2 dither leaves.
            let pixels: Vec<[u8; 3]> = (0..height)
                .flat_map(|y| {
                    (0..width).map(move |x| if (x + y) % 2 == 0 { [0; 3] } else { [255; 3] })
                })
                .collect();
            let original = lift(Profile::Original, &pixels, width, height).unwrap();
            assert_eq!(original, pixels);
            let optimised = lift(Profile::Optimised, &pixels, width, height).unwrap();
            assert_ne!(optimised, pixels);
            // Every 2x2 neighbourhood of a checkerboard holds two of each
            // colour, so the mean is the same everywhere and the pattern
            // is gone rather than merely reduced.
            assert!(optimised.iter().all(|p| p == &optimised[0]));
            assert!(optimised[0].iter().all(|&c| c > 0 && c < 255));
            for y in 0..height {
                for x in 1..width {
                    assert_eq!(optimised[y * width + x], optimised[y * width + x - 1]);
                }
            }
            // A flat field keeps its colour exactly.
            let flat = vec![[64u8; 3]; width * height];
            assert_eq!(
                lift(Profile::Optimised, &flat, width, height).unwrap(),
                flat
            );
            // Invalid input is rejected in both profiles.
            for profile in [Profile::Original, Profile::Optimised] {
                assert_eq!(
                    lift(profile, &pixels, 0, height),
                    Err(LiftError::ZeroDimension)
                );
                assert_eq!(
                    lift(profile, &pixels, width, height + 1),
                    Err(LiftError::PixelCount)
                );
                assert_eq!(
                    lift(profile, &pixels, usize::MAX, 2),
                    Err(LiftError::TooLarge)
                );
            }
        }

        #[test]
        fn the_lift_runs_before_the_presentation_scales_the_frame() {
            let width = 4;
            let height = 2;
            let pixels: Vec<[u8; 3]> = (0..height)
                .flat_map(|y| {
                    (0..width).map(move |x| if (x + y) % 2 == 0 { [0; 3] } else { [255; 3] })
                })
                .collect();
            let mode = OutputMode {
                width: width as u16,
                vdl_480res: false,
                vdl_640sc: false,
            };
            let display = present::DisplayCorrection::default();
            // The declared order: lift the native frame, then scale it.
            // The host image is flat, because the pattern was removed
            // before it was magnified.
            let lifted = lift(Profile::Optimised, &pixels, width, height).unwrap();
            let presented = present::present(
                Profile::Optimised,
                present::Frame {
                    mode,
                    height,
                    pixels: &lifted,
                },
                2,
                &display,
            )
            .unwrap();
            assert!(presented.pixels.iter().all(|p| *p == presented.pixels[0]));
            // The other order leaves the pattern in the host image, so
            // the order is part of the declared difference.
            let scaled = present::present(
                Profile::Optimised,
                present::Frame {
                    mode,
                    height,
                    pixels: &pixels,
                },
                2,
                &display,
            )
            .unwrap();
            let lifted_after = lift(
                Profile::Optimised,
                &scaled.pixels,
                scaled.width,
                scaled.height,
            )
            .unwrap();
            assert!(lifted_after.iter().any(|p| *p != lifted_after[0]));
        }
    }
}

pub mod banding {
    //! Authority: CLEAN-ROOM.md section 6, "Upgrade the game, not the
    //! output"; SCOPE.md, "Two products from one core";
    //! docs/two-products.md, "Declared upgrades". The corpus describes no
    //! colour-reduction circuit, so the lift below is new project
    //! presentation policy, not a claim about hardware pixels.
    //!
    //! Only Optimised smooths the decoded native frame with a mirrored
    //! 5-tap window on each axis, blending a discrete quantised colour
    //! step into a gradient. Original returns the frame unchanged.
    //!
    //! The routine reads an owned copy of the frame: it never touches
    //! VRAM, registers or emulated timing, so the picture the program
    //! drew and the cadence it observes are unchanged.

    use super::reflect;
    use crate::profile::Profile;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum LiftError {
        ZeroDimension,
        PixelCount,
        TooLarge,
    }

    /// Lift colour banding out of a decoded native frame.
    ///
    /// The window is five samples wide on each axis and mirrored at the
    /// frame edges, so every sample is an average of five and a flat
    /// field is left exactly as it was. The window is a project choice
    /// declared in the ledger row, not a reconstruction of any hardware
    /// colour-reduction circuit.
    pub fn lift(
        profile: Profile,
        pixels: &[[u8; 3]],
        width: usize,
        height: usize,
    ) -> Result<Vec<[u8; 3]>, LiftError> {
        if width == 0 || height == 0 {
            return Err(LiftError::ZeroDimension);
        }
        let count = width.checked_mul(height).ok_or(LiftError::TooLarge)?;
        if pixels.len() != count {
            return Err(LiftError::PixelCount);
        }
        if !profile.may_lift_compromises() {
            return Ok(pixels.to_vec());
        }
        // Two separable passes: five taps along a row, then five taps
        // down a column. Both mirror at the frame edges.
        let mut rows: Vec<[u8; 3]> = Vec::new();
        rows.try_reserve_exact(count)
            .map_err(|_| LiftError::TooLarge)?;
        for y in 0..height {
            for x in 0..width {
                let mut sum = [0u32; 3];
                for tap in 0..5usize {
                    let sample = sample_index(x, tap, width);
                    let pixel = pixels[y * width + sample];
                    for channel in 0..3 {
                        sum[channel] += u32::from(pixel[channel]);
                    }
                }
                rows.push(std::array::from_fn(|channel| (sum[channel] / 5) as u8));
            }
        }
        let mut out = Vec::new();
        out.try_reserve_exact(count)
            .map_err(|_| LiftError::TooLarge)?;
        for y in 0..height {
            for x in 0..width {
                let mut sum = [0u32; 3];
                for tap in 0..5usize {
                    let sample = sample_index(y, tap, height);
                    let pixel = rows[sample * width + x];
                    for channel in 0..3 {
                        sum[channel] += u32::from(pixel[channel]);
                    }
                }
                out.push(std::array::from_fn(|channel| (sum[channel] / 5) as u8));
            }
        }
        Ok(out)
    }

    /// The five window positions around `index`, mirrored at the frame.
    fn sample_index(index: usize, tap: usize, length: usize) -> usize {
        let offset = tap as i64 - 2;
        reflect(index as i64 + offset, length)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn only_optimised_blends_colour_banding_steps() {
            let width = 6;
            let height = 6;
            // A quantised gradient: two flat bands with a hard step.
            let pixels: Vec<[u8; 3]> = (0..height)
                .flat_map(|y| {
                    let band = if y < height / 2 { [0u8; 3] } else { [200u8; 3] };
                    (0..width).map(move |_| band)
                })
                .collect();
            let original = lift(Profile::Original, &pixels, width, height).unwrap();
            assert_eq!(original, pixels);
            let optimised = lift(Profile::Optimised, &pixels, width, height).unwrap();
            assert_ne!(optimised, pixels);
            // The hard step becomes a transition: the row at the boundary
            // sits strictly between the two band colours.
            let boundary = optimised[(height / 2) * width][0];
            assert!(boundary > 0 && boundary < 200);
            // A band away from the step keeps its colour exactly.
            assert_eq!(optimised[0][0], 0);
            assert_eq!(optimised[(height - 1) * width][0], 200);
            // The step is spread over the window, not collapsed to a
            // single blended pixel.
            let row: Vec<u8> = (0..height).map(|y| optimised[y * width][0]).collect();
            assert_eq!(row, [0, 40, 80, 120, 160, 200]);
            // A flat field keeps its colour exactly.
            let flat = vec![[90u8; 3]; width * height];
            assert_eq!(
                lift(Profile::Optimised, &flat, width, height).unwrap(),
                flat
            );
            // Invalid input is rejected in both profiles.
            for profile in [Profile::Original, Profile::Optimised] {
                assert_eq!(
                    lift(profile, &pixels, width, 0),
                    Err(LiftError::ZeroDimension)
                );
                assert_eq!(
                    lift(profile, &pixels, width + 1, height),
                    Err(LiftError::PixelCount)
                );
                assert_eq!(
                    lift(profile, &pixels, 2, usize::MAX),
                    Err(LiftError::TooLarge)
                );
            }
        }
    }
}

pub mod framerate {
    //! Authority: CLEAN-ROOM.md section 6, "Upgrade the game, not the
    //! output"; SCOPE.md, "Two products from one core";
    //! docs/two-products.md, "Declared upgrades". A low frame rate is a
    //! hardware compromise the corpus never declares as a feature, so
    //! lifting it in host presentation is new project policy.
    //!
    //! Only Optimised inserts `multiplier - 1` linearly-blended frames
    //! between each pair of native, already-presented host frames.
    //! Original, or multiplier one, passes the native sequence through
    //! unchanged. This operates entirely on owned host copies after
    //! presentation; it never reads or writes emulated state, so the
    //! cadence a program can observe is unaffected.

    use crate::enhance::blend_frames;
    use crate::profile::Profile;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum LiftError {
        ZeroMultiplier,
        PixelCountMismatch,
        TooLarge,
    }

    /// Raise the presentation cadence of a sequence of host frames.
    ///
    /// Each native frame is kept and `multiplier - 1` blended frames are
    /// placed between it and the next one, each a linear interpolation
    /// towards that next frame. The blend is the project's own choice,
    /// declared in the ledger row.
    pub fn lift(
        profile: Profile,
        frames: &[Vec<[u8; 3]>],
        multiplier: usize,
    ) -> Result<Vec<Vec<[u8; 3]>>, LiftError> {
        if multiplier == 0 {
            return Err(LiftError::ZeroMultiplier);
        }
        let count = frames.first().map_or(0, Vec::len);
        if frames.iter().any(|frame| frame.len() != count) {
            return Err(LiftError::PixelCountMismatch);
        }
        if !profile.may_lift_compromises() || multiplier == 1 || frames.len() < 2 {
            return Ok(frames.to_vec());
        }
        let total = (frames.len() - 1)
            .checked_mul(multiplier)
            .and_then(|frames| frames.checked_add(1))
            .ok_or(LiftError::TooLarge)?;
        let mut out = Vec::new();
        out.try_reserve_exact(total)
            .map_err(|_| LiftError::TooLarge)?;
        for pair in frames.windows(2) {
            for step in 0..multiplier {
                out.push(blend_frames(
                    &pair[0],
                    &pair[1],
                    step as u128,
                    multiplier as u128,
                ));
            }
        }
        out.push(frames[frames.len() - 1].clone());
        Ok(out)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn only_optimised_inserts_blended_frames_between_native_ones() {
            let frames = vec![vec![[0u8, 0, 0]; 2], vec![[200u8, 100, 50]; 2]];
            let original = lift(Profile::Original, &frames, 4).unwrap();
            assert_eq!(original, frames);
            let optimised = lift(Profile::Optimised, &frames, 4).unwrap();
            // Four slots per native pair, plus the final native frame.
            assert_eq!(optimised.len(), 4 + 1);
            // The native frames are kept; the rest are blends towards the
            // next native frame.
            assert_eq!(optimised[0], frames[0]);
            assert_eq!(optimised[4], frames[1]);
            assert_eq!(optimised[1][0][0], 50);
            assert_eq!(optimised[2][0][0], 100);
            assert_eq!(optimised[3][0][0], 150);
            // Every channel blends the same way.
            assert_eq!(optimised[3][0][1], 75);
            assert_eq!(optimised[3][0][2], 37);
            // A multiplier of one is the native sequence.
            assert_eq!(lift(Profile::Optimised, &frames, 1).unwrap(), frames);
            // Invalid input is rejected in both profiles.
            for profile in [Profile::Original, Profile::Optimised] {
                assert_eq!(lift(profile, &frames, 0), Err(LiftError::ZeroMultiplier));
            }
            let mismatched = vec![vec![[0u8, 0, 0]; 2], vec![[1u8, 1, 1]; 3]];
            for profile in [Profile::Original, Profile::Optimised] {
                assert_eq!(
                    lift(profile, &mismatched, 2),
                    Err(LiftError::PixelCountMismatch)
                );
            }
        }
    }
}

pub mod videorate {
    //! Authority: CLEAN-ROOM.md section 6, "Upgrade the game, not the
    //! output"; SCOPE.md, "Two products from one core";
    //! docs/two-products.md, "Declared upgrades". Streamed CD/FMV video
    //! decoded at a low field rate is the same kind of hardware
    //! compromise as a low frame rate, so the lift is the same kind of
    //! host-side interpolation, declared here under its own routine
    //! because it sits on the separate video/XBUS decode path rather
    //! than the main display.
    //!
    //! Only Optimised shows the decoded frames at a raised rate.
    //! Original passes the decoded sequence through unchanged.
    //!
    //! The routine owns its host copies: it never reads or writes
    //! emulated state, so the cadence a program can observe is
    //! unaffected. There is no decode pipeline to attach to yet -- the
    //! disc/filesystem and video decode routines (C4) are separate,
    //! unwritten work -- so this declares the host-only lift in
    //! isolation, the same way enhance.speed declares its dispatcher
    //! ahead of any device being rewired to use it.

    use crate::enhance::blend_frames;
    use crate::profile::Profile;

    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum LiftError {
        ZeroRate,
        RateNotALift,
        PixelCountMismatch,
        TooLarge,
    }

    /// Show a decoded video sequence at a raised rate.
    ///
    /// `native_hz` is the rate the frames were decoded at and
    /// `target_hz` the rate they are to be shown at. The target must be
    /// at least the native rate: this lift raises a rate, it does not
    /// lower one. Frames are sampled uniformly at the target rate and
    /// interpolated between the two decoded frames that bracket each
    /// sample; a sample that falls exactly on a decoded frame shows it
    /// unmodified, and the last decoded frame is always shown.
    pub fn lift(
        profile: Profile,
        frames: &[Vec<[u8; 3]>],
        native_hz: u32,
        target_hz: u32,
    ) -> Result<Vec<Vec<[u8; 3]>>, LiftError> {
        if native_hz == 0 || target_hz == 0 {
            return Err(LiftError::ZeroRate);
        }
        if target_hz < native_hz {
            return Err(LiftError::RateNotALift);
        }
        let count = frames.first().map_or(0, Vec::len);
        if frames.iter().any(|frame| frame.len() != count) {
            return Err(LiftError::PixelCountMismatch);
        }
        if !profile.may_lift_compromises() || frames.len() < 2 || target_hz == native_hz {
            return Ok(frames.to_vec());
        }
        let intervals = frames.len() - 1;
        let native = u128::from(native_hz);
        let target = u128::from(target_hz);
        // One output slot every native/target of a native interval.
        let slots = u128::try_from(intervals)
            .ok()
            .and_then(|intervals| intervals.checked_mul(target))
            .map(|total| total / native)
            .and_then(|slots| usize::try_from(slots).ok())
            .and_then(|slots| slots.checked_add(1))
            .ok_or(LiftError::TooLarge)?;
        let mut out = Vec::new();
        out.try_reserve_exact(slots.checked_add(1).ok_or(LiftError::TooLarge)?)
            .map_err(|_| LiftError::TooLarge)?;
        for slot in 0..slots {
            let elapsed = u128::try_from(slot).unwrap_or(0) * native;
            let index = usize::try_from(elapsed / target).unwrap_or(intervals);
            let remainder = elapsed % target;
            if remainder == 0 {
                out.push(frames[index].clone());
            } else {
                // The sample falls strictly between two decoded frames.
                out.push(blend_frames(
                    &frames[index],
                    &frames[index + 1],
                    remainder,
                    target,
                ));
            }
        }
        // The last decoded frame is always shown, even when the output
        // slots stop short of it.
        if u128::try_from(slots - 1).unwrap_or(0) * native
            < u128::try_from(intervals).unwrap_or(0) * target
        {
            out.push(frames[frames.len() - 1].clone());
        }
        Ok(out)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn only_optimised_lifts_the_decoded_video_rate() {
            let frames = vec![vec![[0u8, 0, 0]], vec![[100u8, 0, 0]]];
            let original = lift(Profile::Original, &frames, 15, 30).unwrap();
            assert_eq!(original, frames);
            let optimised = lift(Profile::Optimised, &frames, 15, 30).unwrap();
            // 15 Hz decoded, shown at 30 Hz: one blended frame between.
            assert_eq!(optimised.len(), 3);
            assert_eq!(optimised[0], frames[0]);
            assert_eq!(optimised[1][0][0], 50);
            assert_eq!(optimised[2], frames[1]);
            // A rate that is not a multiple is sampled at the target rate
            // and the last decoded frame is still shown.
            let lifted = lift(Profile::Optimised, &frames, 24, 60).unwrap();
            assert_eq!(lifted.len(), 4);
            assert_eq!(lifted[0], frames[0]);
            assert_eq!(lifted[1][0][0], 40);
            assert_eq!(lifted[2][0][0], 80);
            assert_eq!(lifted[3], frames[1]);
            // The same rate in both profiles is the native sequence.
            assert_eq!(lift(Profile::Optimised, &frames, 30, 30).unwrap(), frames);
            // Invalid input is rejected in both profiles.
            for profile in [Profile::Original, Profile::Optimised] {
                assert_eq!(lift(profile, &frames, 0, 30), Err(LiftError::ZeroRate));
                assert_eq!(lift(profile, &frames, 30, 0), Err(LiftError::ZeroRate));
                assert_eq!(lift(profile, &frames, 30, 15), Err(LiftError::RateNotALift));
            }
            let mismatched = vec![vec![[0u8, 0, 0]], vec![[1u8, 1, 1]; 2]];
            for profile in [Profile::Original, Profile::Optimised] {
                assert_eq!(
                    lift(profile, &mismatched, 15, 30),
                    Err(LiftError::PixelCountMismatch)
                );
            }
        }
    }
}
