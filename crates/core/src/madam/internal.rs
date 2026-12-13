// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0

//! Authority: WO 94/10644, §3 Eqs.1–4 and Table 1.1; WO 94/10643,
//! Tables 1.1–1.6; CLEAN-ROOM.md §6; SCOPE.md, "Two products from one core".
//!
//! Host policy: rerasterize the engine's unpacked source, at an integer pitch.
//! No texture filtering or invented source samples: each request retains its
//! source PIN, flags and PPMP control. Geometry is scaled before rasterization.
//! Hardware registers and the hardware walk's retained state are never changed.

use super::{ccb::Ccb, raster};
use crate::profile::Profile;

/// Project policy, not a hardware parameter.
pub const DEFAULT_SCALE: usize = 2;
const PIXEL_LIMIT: usize = 16_777_216;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Dimensions,
    Allocation,
    Geometry,
    Raster(raster::Error),
    Source(&'static str),
    Budget,
}

/// A framebuffer's host surface set aside while a title draws into another.
///
/// Authority: host presentation only (CLEAN-ROOM.md section 6, SCOPE.md two
/// products); the documented machine is unchanged.
#[derive(Debug)]
pub struct Parked {
    pub(crate) surface: Surface,
    pub(crate) target: (u32, u32),
    pub(crate) native: Vec<u16>,
}

/// One host surface with the framebuffer it mirrors and that buffer's native
/// words as the cels last left them, for matching a scan against.
///
/// Authority: host presentation only (CLEAN-ROOM.md section 6, SCOPE.md two
/// products); the documented machine is unchanged.
pub(crate) struct View<'a> {
    pub(crate) surface: &'a Surface,
    pub(crate) target: (u32, u32),
    pub(crate) native: &'a [u16],
}

impl View<'_> {
    /// Logical position, within this surface's window, of each of the `len`
    /// pixels that follow a scan pointer; `None` where it is outside the
    /// window, or for the whole line when no row of it reaches the window.
    ///
    /// The window is the cel engine's clip rectangle, which a title may make
    /// smaller than the display and offset within the buffer; a scan line is
    /// then only partly covered, and the rest of it stays native.
    pub(crate) fn spots(&self, pointer: u32, len: usize) -> Option<Vec<Option<(usize, usize)>>> {
        //! Authority: Opera Hardware Specification, §3.15.2 (paired words);
        //! host presentation only (CLEAN-ROOM.md section 6).
        let (base, modulo) = self.target;
        let modulo = i64::from(modulo);
        let scale = self.surface.scale();
        let (width, height) = (
            (self.surface.width() / scale) as i64,
            (self.surface.height() / scale) as i64,
        );
        let words = (i64::from(pointer & !3) - i64::from(base & !3)) / 4;
        let half = i64::from((pointer & 2) >> 1) - i64::from((base & 2) >> 1);
        let (mut x, mut row) = (words.rem_euclid(modulo), words.div_euclid(modulo));
        // Rows only grow along a line, so the first and last bound the rest.
        let last = row + (x + len as i64 - 1) / modulo;
        if last * 2 + half < 0 || row * 2 + half >= height {
            return None;
        }
        let mut spots = Vec::with_capacity(len);
        for _ in 0..len {
            let y = row * 2 + half;
            spots.push(((0..height).contains(&y) && x < width).then_some((x as usize, y as usize)));
            x += 1;
            if x == modulo {
                x = 0;
                row += 1;
            }
        }
        Some(spots)
    }
}

/// Owned row-major hardware shading codes, never mapped into emulated RAM.
#[derive(Debug, PartialEq, Eq)]
pub struct Surface {
    width: usize,
    height: usize,
    scale: usize,
    pixels: Vec<u16>,
}

impl Surface {
    /// Original allocates nothing. Native background words are replicated;
    /// only the extra cel drawing resolves source detail at the internal pitch.
    pub fn new(
        profile: Profile,
        width: usize,
        height: usize,
        scale: usize,
        background: &[u16],
    ) -> Result<Option<Self>, Error> {
        //! Authority: CLEAN-ROOM.md §6; WO 94/10643, Tables 1.4,1.6.
        if profile == Profile::Original {
            return Ok(None);
        }
        Self::seed(None, width, height, scale, background).map(Some)
    }

    pub(crate) fn seed(
        previous: Option<Self>,
        width: usize,
        height: usize,
        scale: usize,
        background: &[u16],
    ) -> Result<Self, Error> {
        let dimensions = || {
            if width == 0 || height == 0 || scale == 0 {
                return None;
            }
            if width.checked_mul(height)? != background.len() {
                return None;
            }
            let w = width.checked_mul(scale)?;
            let h = height.checked_mul(scale)?;
            let count = w.checked_mul(h)?;
            (w <= i16::MAX as usize && h <= i16::MAX as usize && count <= PIXEL_LIMIT)
                .then_some((w, h, count))
        };
        let (w, h, count) = dimensions().ok_or(Error::Dimensions)?;
        let mut pixels = previous.map_or_else(Vec::new, |surface| surface.pixels);
        pixels
            .try_reserve_exact(count.saturating_sub(pixels.len()))
            .map_err(|_| Error::Allocation)?;
        pixels.resize(count, 0);
        for (rows, source) in pixels
            .chunks_exact_mut(w * scale)
            .zip(background.chunks_exact(width))
        {
            let (top, rest) = rows.split_at_mut(w);
            if scale == 2 {
                for (pair, &word) in top.chunks_exact_mut(2).zip(source) {
                    pair.copy_from_slice(&[word; 2]);
                }
            } else {
                for (copies, &word) in top.chunks_exact_mut(scale).zip(source) {
                    copies.fill(word);
                }
            }
            for row in rest.chunks_exact_mut(w) {
                row.copy_from_slice(top);
            }
        }
        Ok(Self {
            width: w,
            height: h,
            scale,
            pixels,
        })
    }

    pub fn width(&self) -> usize {
        //! Authority: CLEAN-ROOM.md §6 (host image inspection).
        self.width
    }

    pub fn height(&self) -> usize {
        //! Authority: CLEAN-ROOM.md §6 (host image inspection).
        self.height
    }

    pub fn scale(&self) -> usize {
        //! Authority: CLEAN-ROOM.md §6 (integer internal scale policy).
        self.scale
    }

    pub fn pixels(&self) -> &[u16] {
        //! Authority: WO 94/10643, Table 1.6; CLEAN-ROOM.md §6.
        &self.pixels
    }

    /// One extra rendering of one already-fetched cel. The existing walker
    /// supplies source samples even for texels that collapsed at native pitch.
    /// A private register copy absorbs scaled loads and final row advances.
    /// Caller must discard the surface on any error; partial output is invalid.
    pub fn render(
        &mut self,
        cel: raster::Cel<'_>,
        inherited: raster::Registers,
        mut shade: impl FnMut(raster::Request) -> Result<Option<u16>, &'static str>,
    ) -> Result<(), Error> {
        self.render_spans(cel, inherited, |mut request, pixels| {
            for pixel in pixels {
                if let Some(word) = shade(request)? {
                    *pixel = word;
                }
                request.destination[0] += 1;
            }
            Ok(())
        })
    }

    pub(crate) fn render_spans(
        &mut self,
        cel: raster::Cel<'_>,
        inherited: raster::Registers,
        mut paint: impl FnMut(raster::Request, &mut [u16]) -> Result<(), &'static str>,
    ) -> Result<(), Error> {
        //! Authority: WO 94/10644, §3 Eqs.1–4 and Table 1.1.
        let factor = i32::try_from(self.scale).map_err(|_| Error::Geometry)?;
        let scaled = |v: i32| v.checked_mul(factor).ok_or(Error::Geometry);
        let pair = |v: [i32; 2]| Ok([scaled(v[0])?, scaled(v[1])?]);
        let size = |v: super::ccb::SizeSlope| {
            Ok(super::ccb::SizeSlope {
                dx: scaled(v.dx)?,
                dy: scaled(v.dy)?,
                line_dx: scaled(v.line_dx)?,
                line_dy: scaled(v.line_dy)?,
            })
        };
        let mut ccb: Ccb = cel.ccb;
        ccb.flags.0 |= super::ccb::Flags::LAST;
        ccb.position = ccb.position.map(pair).transpose()?;
        ccb.size = ccb.size.map(size).transpose()?;
        ccb.perspective = ccb.perspective.map(pair).transpose()?;
        let mut registers = raster::Registers {
            position: inherited.position.map(pair).transpose()?,
            size: inherited.size.map(size).transpose()?,
            perspective: inherited.perspective.map(pair).transpose()?,
            pixel_control: inherited.pixel_control,
        };
        let mut error = None;
        let mut budget = PIXEL_LIMIT;
        if ccb.flags.contains(super::ccb::Flags::SKIP) {
            return Ok(());
        }
        raster::render_spans(
            super::ccb::Pointer::Absolute(0),
            &raster::Cel {
                ccb,
                rows: cel.rows,
            },
            &mut registers,
            [(self.width - 1) as u16, (self.height - 1) as u16],
            factor,
            &mut |request, end| {
                if error.is_some() {
                    return;
                }
                let [x, y] = request.destination;
                let start = y as usize * self.width + x as usize;
                let span = (end - x) as usize;
                let count = span.min(budget);
                if count != 0 {
                    if let Err(reason) = paint(request, &mut self.pixels[start..start + count]) {
                        error = Some(Error::Source(reason));
                        return;
                    }
                    budget -= count;
                }
                if count < span {
                    error = Some(Error::Budget);
                }
            },
        )
        .map_err(Error::Raster)?;
        error.map_or(Ok(()), Err)
    }
}

#[cfg(test)]
mod tests {
    //! Authority: WO 94/10644, §3 Eqs.1–4 and Table 1.1;
    //! WO 94/10643, Tables 1.1,1.6; CLEAN-ROOM.md §6; SCOPE.md.
    use super::super::{
        ccb::{Flags, SizeSlope},
        pixel::Sample,
    };
    use super::*;

    fn descriptor() -> Ccb {
        //! Authority: WO 94/10644, Table 1.1 and §3 Eq.2 (half-width texels).
        let mut ccb = Ccb::decode(&[0; 13]);
        ccb.flags = Flags(Flags::LAST | Flags::ACW | Flags::ACCW);
        ccb.position = Some([0, 0]);
        ccb.size = Some(SizeSlope {
            dx: 1 << 19,
            dy: 0,
            line_dx: 0,
            line_dy: 1 << 16,
        });
        ccb.perspective = Some([0, 0]);
        ccb.pixel_control = Some(0x1f00_1f00);
        ccb
    }

    #[test]
    fn profiles_and_source_pitch_follow_mapping() {
        //! Authority: WO 94/10644, §3 Eqs.1–4; CLEAN-ROOM.md §6.
        let hardware = [0x1234, 0x5678];
        let original = Surface::new(Profile::Original, 2, 1, 2, &hardware).unwrap();
        assert!(original.is_none());
        assert_eq!(
            original.as_ref().map_or(&hardware[..], Surface::pixels),
            &hardware
        );
        let mut surface = Surface::new(Profile::Optimised, 2, 1, 2, &hardware)
            .unwrap()
            .unwrap();
        assert_eq!(
            (surface.width(), surface.height(), surface.scale()),
            (4, 2, 2)
        );
        let rows = vec![vec![0x7c00, 0x03e0, 0x001f, 0x4210]
            .into_iter()
            .map(|pin| Sample {
                pin,
                transparent: false,
            })
            .collect()];
        let ccb = descriptor();
        surface
            .render(
                raster::Cel { ccb, rows: &rows },
                raster::Registers::default(),
                |r| Ok(Some(r.sample.pin)),
            )
            .unwrap();
        // Half-width texels collapse in the native walk; all four survive at 2x.
        assert_eq!(
            surface.pixels(),
            &[0x7c00, 0x03e0, 0x001f, 0x4210, 0x7c00, 0x03e0, 0x001f, 0x4210]
        );
        assert_eq!(hardware, [0x1234, 0x5678]);
        let mut native = Vec::new();
        raster::walk(
            super::super::ccb::Pointer::Absolute(0),
            &mut raster::Registers::default(),
            [1, 0],
            1,
            |_| Ok(raster::Cel { ccb, rows: &rows }),
            |r| native.push(r.sample.pin),
        )
        .unwrap();
        assert_eq!(native, [0x03e0, 0x4210]);
        let flat = vec![vec![
            Sample {
                pin: 0x4210,
                transparent: false
            };
            4
        ]];
        surface
            .render(
                raster::Cel { ccb, rows: &flat },
                raster::Registers::default(),
                |r| Ok(Some(r.sample.pin)),
            )
            .unwrap();
        assert!(surface.pixels().iter().all(|&p| p == 0x4210));
        for scale in [0, 1, 2, usize::MAX] {
            assert!(Surface::new(Profile::Original, 2, 1, scale, &hardware)
                .unwrap()
                .is_none());
        }
    }

    #[test]
    fn unavailable_source_is_refused() {
        //! Authority: WO 94/10644, §3; internal surface has no source-B RAM.
        let mut surface = Surface::new(Profile::Optimised, 2, 1, 2, &[0; 2])
            .unwrap()
            .unwrap();
        let rows = vec![vec![
            Sample {
                pin: 1,
                transparent: false
            };
            4
        ]];
        assert_eq!(
            surface.render(
                raster::Cel {
                    ccb: descriptor(),
                    rows: &rows
                },
                raster::Registers::default(),
                |_| Err("source B has no internal mapping")
            ),
            Err(Error::Source("source B has no internal mapping"))
        );
        for (w, h, s, bg) in [
            (0, 1, 2, &[][..]),
            (2, 1, 0, &[0; 2][..]),
            (2, 1, 2, &[0][..]),
            (usize::MAX, 2, 2, &[][..]),
        ] {
            assert_eq!(
                Surface::new(Profile::Optimised, w, h, s, bg),
                Err(Error::Dimensions)
            );
        }
    }
}
