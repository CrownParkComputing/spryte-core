// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0

//! Authority: Opera Hardware Addresses, 1993-10-20, §2.1, pp.8–9,13;
//! 3DO SDK hardware.h, VDL DMA control; WO 94/10643, Tables 1.1, 1.6–1.7,
//! description pp.37–42,44–45, Fig.1A.
//!
//! Literal destination pixels, after PPMP processing. `raster::Request` supplies
//! coordinates; `pixel::decode` supplies source inputs, not final output words.
//! The caller resolves PPMP and subposition selection before writing here.

use crate::enhance::resolution::{DisplayControl, OutputMode};

/// Both literal formats occupy sixteen bits; bit 15 is vertical subposition.
/// Selection is explicit: the cited passages do not map DISPMOD to SP mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PixelFormat {
    Rgb555,
    /// Bit 0 is horizontal subposition instead of the fifth blue bit.
    Rgb554,
}

impl PixelFormat {
    /// Authority: WO 94/10643, pp.41–42, Fig.1A data structure 156.
    /// Return native shading codes, without CLUT expansion or colour correction.
    /// RGB554's blue code remains four bits; subposition bits are excluded.
    pub fn channels(self, word: u16) -> [u8; 3] {
        [
            ((word >> 10) & 31) as u8,
            ((word >> 5) & 31) as u8,
            match self {
                Self::Rgb555 => (word & 31) as u8,
                Self::Rgb554 => ((word >> 1) & 15) as u8,
            },
        ]
    }
}

/// Host refusals, not hardware exception conditions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    UnsupportedMode,
    ZeroHeight,
    TooLarge,
    AllocationFailed,
    OutOfBounds,
}

/// An immutable view of the picture as drawn, retaining every stored bit.
/// These are shading/subposition words, not RGB888 or display CLUT results.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Picture<'a> {
    pub mode: OutputMode,
    pub height: usize,
    pub format: PixelFormat,
    pub pixels: &'a [u16],
}

/// A logical rectangular destination, indexed by y * width + x.
/// This host arrangement is not the VRAM bus layout: Table 1.6's LRFORM packs
/// vertically adjacent pixels into one word. Address routing, stride, banking
/// and CPU/VRAM mapping belong to the caller; no physical aliases are inferred.
#[derive(Debug, PartialEq, Eq)]
pub struct Framebuffer {
    mode: OutputMode,
    height: usize,
    format: PixelFormat,
    pixels: Vec<u16>,
}

impl Framebuffer {
    /// Authority: Opera Hardware Addresses, §2.1, pp.8–9,13;
    /// SDK hardware.h, VDL_DISPMOD_*; WO 94/10643, pp.41–42,44–45.
    ///
    /// Reuse the existing mode decoder. The caller supplies active height:
    /// 240V x 320H is a REGCTL1 clip example, not a universal display size.
    /// VDL_480RES/VDL_640SC remain metadata, without inferred resizing.
    /// Initial pixels are explicit because no framebuffer reset fill is given.
    /// Reject invalid sizes/allocation failures as host policy, without wrapping.
    pub fn new(
        control: DisplayControl,
        height: usize,
        format: PixelFormat,
        initial_word: u16,
    ) -> Result<Self, Error> {
        let mode = OutputMode::decode(control).ok_or(Error::UnsupportedMode)?;
        if height == 0 {
            return Err(Error::ZeroHeight);
        }
        let count = usize::from(mode.width)
            .checked_mul(height)
            .ok_or(Error::TooLarge)?;
        let mut pixels = Vec::new();
        pixels
            .try_reserve_exact(count)
            .map_err(|_| Error::AllocationFailed)?;
        pixels.resize(count, initial_word);
        Ok(Self {
            mode,
            height,
            format,
            pixels,
        })
    }

    /// Authority: WO 94/10643, pp.44–45, destination router 101d.
    /// Borrow one logical destination line for resolved oPEN writes.
    /// The caller skips transparent positions and applies raster clipping.
    pub fn line_mut(&mut self, y: usize) -> Option<&mut [u16]> {
        if y >= self.height {
            return None;
        }
        let width = usize::from(self.mode.width);
        let start = y * width;
        Some(&mut self.pixels[start..start + width])
    }

    /// Authority: WO 94/10643, p.39 (T-bit), pp.44–45 (oPEN destination).
    /// Write a resolved output word at a `raster::Request::destination`.
    /// Transparency leaves the old word intact; opaque zero is still a write.
    /// Out-of-frame coordinates return a host error, even when transparent;
    /// the corpus does not define recovery for an invalid host destination.
    pub fn write(
        &mut self,
        destination: [i32; 2],
        word: u16,
        transparent: bool,
    ) -> Result<(), Error> {
        let x = usize::try_from(destination[0]).map_err(|_| Error::OutOfBounds)?;
        let y = usize::try_from(destination[1]).map_err(|_| Error::OutOfBounds)?;
        let pixel = self
            .line_mut(y)
            .and_then(|line| line.get_mut(x))
            .ok_or(Error::OutOfBounds)?;
        if !transparent {
            *pixel = word;
        }
        Ok(())
    }

    /// Authority: WO 94/10643, pp.14–15,42,44–45, literal frame data.
    /// Borrow the current pixels without scaling, filtering or colour mapping.
    /// This view is before display CLUT/interpolation and field assembly.
    pub fn picture(&self) -> Picture<'_> {
        Picture {
            mode: self.mode,
            height: self.height,
            format: self.format,
            pixels: &self.pixels,
        }
    }
}

#[cfg(test)]
mod tests {
    //! Authority: Opera Hardware Addresses, §2.1, pp.8–9,13;
    //! SDK hardware.h, VDL DMA control; WO 94/10643, pp.39,41–42,44–45.

    use super::*;

    #[test]
    fn documented_modes_and_literal_pixels_are_preserved() {
        // The two MADAM layouts and VDL DMA words have distinct encodings.
        for (control, width) in [
            (DisplayControl::BrownMsysbits(0), 320),
            (DisplayControl::BrownMsysbits(1 << 5), 384),
            (DisplayControl::BlueMsysbits(0), 320),
            (DisplayControl::BlueMsysbits(1 << 10), 384),
            (DisplayControl::BlueMsysbits(2 << 10), 512),
            (DisplayControl::BlueMsysbits(3 << 10), 1024),
            (DisplayControl::VdlDma(0), 320),
            (DisplayControl::VdlDma(0x0080_0000), 384),
            (DisplayControl::VdlDma(0x0100_0000), 512),
            (DisplayControl::VdlDma(0x0180_0000), 640),
            (DisplayControl::VdlDma(0x0200_0000), 1024),
        ] {
            let frame = Framebuffer::new(control, 240, PixelFormat::Rgb555, 0x8123).unwrap();
            let picture = frame.picture();
            assert_eq!(usize::from(picture.mode.width), width);
            assert_eq!(picture.height, 240);
            assert_eq!(picture.format, PixelFormat::Rgb555);
            assert_eq!(picture.pixels, vec![0x8123; width * 240]);
        }

        // p.13's last legal pixel/line example is (319,239), not (320,240).
        let mut frame =
            Framebuffer::new(DisplayControl::VdlDma(0), 240, PixelFormat::Rgb555, 0x8123).unwrap();
        for (destination, word) in [
            ([0, 0], 0x7c00),
            ([319, 0], 0x03e0),
            ([0, 1], 0x001f),
            ([319, 239], 0xffff),
        ] {
            frame.write(destination, word, false).unwrap();
        }
        frame.write([0, 0], 0, true).unwrap(); // p.39: T preserves destination.
        assert_eq!(frame.picture().pixels[0], 0x7c00);
        assert_eq!(&frame.picture().pixels[319..321], &[0x03e0, 0x001f]);
        assert_eq!(frame.picture().pixels[320 * 240 - 1], 0xffff);
        frame.write([0, 0], 0, false).unwrap();
        assert_eq!(frame.picture().pixels[0], 0);

        // pp.41–42: native R/G/B code widths; bit 15 never becomes alpha.
        for (word, rgb555, rgb554) in [
            (0x8000, [0, 0, 0], [0, 0, 0]),
            (0x7c00, [31, 0, 0], [31, 0, 0]),
            (0x03e0, [0, 31, 0], [0, 31, 0]),
            (0x001f, [0, 0, 31], [0, 0, 15]),
            (0x0001, [0, 0, 1], [0, 0, 0]),
            (0xffff, [31, 31, 31], [31, 31, 15]),
        ] {
            assert_eq!(PixelFormat::Rgb555.channels(word), rgb555);
            assert_eq!(PixelFormat::Rgb554.channels(word), rgb554);
        }

        // Preserve all possible sixteen-bit oPEN words in either SP mode.
        for format in [PixelFormat::Rgb555, PixelFormat::Rgb554] {
            let mut frame =
                Framebuffer::new(DisplayControl::VdlDma(0x0200_0000), 64, format, 0).unwrap();
            for y in 0..64 {
                for (x, word) in frame.line_mut(y).unwrap().iter_mut().enumerate() {
                    *word = (y * 1024 + x) as u16;
                }
            }
            let picture = frame.picture();
            assert_eq!((picture.mode.width, picture.height), (1024, 64));
            assert_eq!(picture.format, format);
            assert_eq!(picture.pixels.len(), 65536);
            for (expected, &word) in picture.pixels.iter().enumerate() {
                assert_eq!(usize::from(word), expected);
            }
        }
    }

    #[test]
    fn explicit_dimensions_flags_and_host_refusals() {
        // Policy checks: flags alone do not establish active height or SP mode.
        for flags in [0, 0x0008_0000, 0x0400_0000, 0x0408_0000] {
            let frame = Framebuffer::new(
                DisplayControl::VdlDma(flags),
                17,
                PixelFormat::Rgb554,
                0xffff,
            )
            .unwrap();
            let picture = frame.picture();
            assert_eq!((picture.mode.width, picture.height), (320, 17));
            assert_eq!(picture.mode.vdl_480res, flags & 0x0008_0000 != 0);
            assert_eq!(picture.mode.vdl_640sc, flags & 0x0400_0000 != 0);
            assert_eq!(picture.pixels.len(), 320 * 17);
        }
        for control in [
            DisplayControl::BrownMsysbits(2 << 5),
            DisplayControl::BlueMsysbits(4 << 10),
            DisplayControl::VdlDma(0x0280_0000),
        ] {
            assert_eq!(
                Framebuffer::new(control, 240, PixelFormat::Rgb555, 0),
                Err(Error::UnsupportedMode)
            );
        }
        for (height, error) in [
            (0, Error::ZeroHeight),
            (usize::MAX, Error::TooLarge),
            (usize::MAX / 320, Error::AllocationFailed),
        ] {
            assert_eq!(
                Framebuffer::new(DisplayControl::VdlDma(0), height, PixelFormat::Rgb555, 0),
                Err(error)
            );
        }
        let mut frame =
            Framebuffer::new(DisplayControl::VdlDma(0), 240, PixelFormat::Rgb555, 0xffff).unwrap();
        for destination in [[-1, 0], [0, -1], [320, 0], [0, 240], [i32::MAX; 2]] {
            for transparent in [false, true] {
                assert_eq!(
                    frame.write(destination, 0, transparent),
                    Err(Error::OutOfBounds)
                );
            }
        }
        assert!(frame.line_mut(240).is_none());
        assert!(frame.line_mut(usize::MAX).is_none());
        assert!(frame.picture().pixels.iter().all(|&word| word == 0xffff));
    }
}
