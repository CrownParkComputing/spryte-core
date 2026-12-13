// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0

//! Authority: Opera Hardware Specification, 1993-08-18, §§3.2–3.2.4,
//! 3.5–3.5.4, 3.15.5–3.15.6, 3.15.9, 3.18.1 and 4.0, pp.34–42,
//! 81–84, 89, 93 and 107–108.
//!
//! Functional NTSC fetch, before CLUT/overlay/interpolation and presentation.
//! AMY supplies H sync and vertical-interval events; no CPU clock divisor or
//! boxed, provisional encoder decode drives the existing CLIO counters here.
//! A successful fetch consumes one H-sync event, including during blanking:
//! enabled video DMA is also required for VIRS, CC and external video.
//!
//! OMA Video/MidLine notifications denote SPORT transfers, not a RAM DMA
//! burst for every pixel. Memory reads below inspect the resulting serial
//! data functionally. Arbitration, half-tick delays and SPORT clocks are not
//! simulated. Palette fetch/linking (ClutControl/ClutVideo/ClutMidLine) remains
//! with the palette owner, which delivers the first three control words here.

use crate::enhance::resolution::{DisplayControl, OutputMode};
use crate::madam::frame::Picture;
use crate::oma::{channels::Requester, request::Memory};

/// Host refusals, not hardware traps. Errors leave state and ports unchanged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    InvalidField,
    InvalidLine,
    InvalidControl,
    UnsupportedDoubleSc,
    UnalignedAddress,
    NoPendingLine,
    OutputWidth,
    AddressOverflow,
    PhysicalBoundary,
}

/// Both source inputs at one horizontal position; every stored bit survives.
/// Normal subposition is V=bit 15, H=bit 0 (§3.5); display control may swap
/// or override them later. Neither bit is alpha or a source-line selector.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Pixels {
    pub previous: u16,
    pub current: u16,
}

/// Functional request to load the serial ports. Addresses are aligned bytes;
/// the selected half of each word is retained separately by the scanout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Transfer {
    pub requester: Requester,
    pub current_address: u32,
    pub previous_address: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Line {
    pub field: u8,
    pub number: u16,
    /// Row in a woven 480-line picture: fields 1/3 above fields 2/0.
    /// None during blanking; source fetches can still occur there.
    pub output_row: Option<u16>,
    pub fetched: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Pointer {
    address: u32,
    right: bool,
}

impl Pointer {
    /// Authority: Opera Hardware Specification, §§3.5, 3.5.3–3.5.4.
    fn next(self, stride: u32, mode480: bool) -> Result<Self, Error> {
        Ok(Self {
            address: if mode480 || self.right {
                self.address
                    .checked_add(stride)
                    .ok_or(Error::AddressOverflow)?
            } else {
                self.address
            },
            right: if mode480 { self.right } else { !self.right },
        })
    }

    /// Authority: Opera Hardware Specification, §3.5, p.40; §4.0.
    fn pixel(self, word: u32) -> u16 {
        (word >> if self.right { 0 } else { 16 }) as u16
    }
}

/// Explicit prior state; no power-on pointers, DMA enable or field is inferred.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scanout {
    field: u8,
    line: u16,
    pending: bool,
    control: u32,
    buffer_mode: OutputMode,
    current: Pointer,
    previous: Pointer,
}

impl Scanout {
    /// Authority: Opera Hardware Specification, §§3.2.3, 3.5.3, 3.15.5.
    /// Initial addresses are explicit prior state, independent of valid bits.
    /// The previous-address bit 1 is unused in this hardware (p.82). Its
    /// replacement selection is not specified: choose the half opposite the
    /// current half on initialization/address load, pending PFL schematics.
    pub fn new(field: u8, control: u32, current: u32, previous: u32) -> Result<Self, Error> {
        if field > 3 {
            return Err(Error::InvalidField);
        }
        let mode = decode_control(control)?;
        if (current | previous) & 1 != 0 {
            return Err(Error::UnalignedAddress);
        }
        let right = current & 2 != 0;
        Ok(Self {
            field,
            line: 4,
            pending: false,
            control,
            buffer_mode: mode,
            current: Pointer {
                address: current & !3,
                right,
            },
            previous: Pointer {
                address: previous & !3,
                right: !right,
            },
        })
    }

    /// Authority: Opera Hardware Specification, §3.15.5, p.82.
    /// Deliver the DMA word and the two pointer words after palette/PFL timing
    /// has resolved. Invalid pointer words retain the existing pointers.
    /// Exact PFL latch/delay edges are absent; this functional API applies
    /// delivery immediately. The next-link word belongs to the palette owner.
    pub fn load_control(&mut self, control: u32, current: u32, previous: u32) -> Result<(), Error> {
        let mode = decode_control(control)?;
        if (control & (1 << 16) != 0 && current & 1 != 0)
            || (control & (1 << 15) != 0 && previous & 1 != 0)
        {
            return Err(Error::UnalignedAddress);
        }
        if control & (1 << 16) != 0 {
            self.current = Pointer {
                address: current & !3,
                right: current & 2 != 0,
            };
        }
        if control & (1 << 15) != 0 {
            self.previous.address = previous & !3;
        }
        if control & ((1 << 16) | (1 << 15)) != 0 {
            self.previous.right = !self.current.right;
        }
        self.control = control;
        self.buffer_mode = mode;
        Ok(())
    }

    /// Authority: Opera Hardware Specification, §3.2.4, items 5 and 7.
    /// Call at the START of the vertical interval, not at vertical reload.
    /// The source supplies its phase; no whole-line rounding of half-lines.
    pub fn vertical_interval(&mut self) {
        self.field = (self.field + 1) & 3;
    }

    /// Authority: Opera Hardware Specification, §§3.2.3–3.2.4, item 8.
    /// Caller supplies the line count on the tick starting H sync. Lines 0..3
    /// do not exist. Reject out-of-counter-range values as a host policy.
    pub fn horizontal_sync(&mut self, line: u16) -> Result<(), Error> {
        if !(4..=2047).contains(&line) {
            return Err(Error::InvalidLine);
        }
        self.line = line;
        self.pending = true;
        Ok(())
    }

    /// Authority: Opera Hardware Specification, §3.15.6, p.84.
    /// Raw forced-load line; even fields delay relevant effects by one line.
    /// Return metadata, without guessing where 'near the end' occurs in ticks.
    pub fn forced_clut_line(&self) -> u16 {
        if self.field & 1 != 0 {
            5
        } else {
            4
        }
    }

    /// Normal NTSC fetch is 320 columns. DISPMOD selects row pitch (§§3.5.2, 3.15.9).
    pub fn mode(&self) -> OutputMode {
        OutputMode {
            width: 320,
            ..self.buffer_mode
        }
    }

    /// Authority: Opera Hardware Specification, §§3.5.3–3.5.4.
    /// Read-only host inspection, retaining each selected halfword.
    pub fn source_pointers(&self) -> [u32; 2] {
        [self.previous, self.current].map(|p| p.address | if p.right { 2 } else { 0 })
    }

    /// Authority: Opera Hardware Specification, §§3.2.4, 3.5.3–3.5.4,
    /// 3.15.5, 3.15.9 and 3.18.1; §2.3.4 (512-word SPORT pages).
    ///
    /// Fetch left to right, preserving both inputs for downstream CLUTs and
    /// interpolators. Emit Video at line start and MidLine on a SPORT page
    /// crossing. Notification order and current-before-previous reads are a
    /// functional host convention, not measured RAM/SPORT bus sequencing.
    ///
    /// Normal stride is DISPMOD words per *pair* of source lines. In 480 mode
    /// add that stride every fetched line, retaining the selected half. Bit 17
    /// advances previous independently; otherwise previous becomes old current.
    /// Precise PFL recurrence is not supplied: these choices implement the
    /// documented sequential layout and need source-address traces to confirm.
    /// Disabled DMA consumes the event without reads, writes or pointer advance.
    /// Blanking controls visibility, not DMA enable (§3.15.9).
    pub fn fetch_line(
        &mut self,
        memory: &mut impl Memory,
        transfer: &mut impl FnMut(Transfer),
        output: &mut [Pixels],
    ) -> Result<Line, Error> {
        if !self.pending {
            return Err(Error::NoPendingLine);
        }
        if output.len() != usize::from(self.mode().width) {
            return Err(Error::OutputWidth);
        }
        let fetched = self.control & (1 << 21) != 0;
        let line = Line {
            field: self.field,
            number: self.line,
            output_row: (22..=261)
                .contains(&self.line)
                .then(|| 2 * (self.line - 22) + u16::from(self.field & 1 == 0)),
            fetched,
        };
        if fetched {
            let stride = u32::from(self.buffer_mode.width) * 4;
            let fetched_bytes = u32::from(self.mode().width) * 4;
            for pointer in [self.current, self.previous] {
                let last = pointer
                    .address
                    .checked_add(fetched_bytes - 1)
                    .ok_or(Error::AddressOverflow)?;
                if pointer.address >> 20 != last >> 20 {
                    return Err(Error::PhysicalBoundary);
                }
            }
            let mode480 = self.control & (1 << 19) != 0;
            let next_current = self.current.next(stride, mode480)?;
            let next_previous = if self.control & (1 << 17) != 0 {
                self.previous.next(stride, mode480)?
            } else {
                self.current
            };
            for (x, pixels) in output.iter_mut().enumerate() {
                let current_address = self.current.address + x as u32 * 4;
                let previous_address = self.previous.address + x as u32 * 4;
                if x == 0 || current_address & 0x7ff == 0 || previous_address & 0x7ff == 0 {
                    transfer(Transfer {
                        requester: if x == 0 {
                            Requester::Video
                        } else {
                            Requester::MidLine
                        },
                        current_address,
                        previous_address,
                    });
                }
                let current_word = memory.read_word(current_address);
                let previous_word = if previous_address == current_address {
                    current_word
                } else {
                    memory.read_word(previous_address)
                };
                *pixels = Pixels {
                    previous: self.previous.pixel(previous_word),
                    current: self.current.pixel(current_word),
                };
            }
            self.current = next_current;
            self.previous = next_previous;
        }
        self.pending = false;
        Ok(line)
    }
}

/// Authority: Opera Hardware Specification, §3.15.5, p.82.
/// Unsupported double-SC is an explicit scope refusal, not a 320 fallback.
/// Its interactions with non-320 DISPMOD and S640 are not fully defined here.
fn decode_control(word: u32) -> Result<OutputMode, Error> {
    if word & 0xf800_0000 != 0 {
        return Err(Error::InvalidControl);
    }
    if word & (1 << 26) != 0 {
        return Err(Error::UnsupportedDoubleSc);
    }
    OutputMode::decode(DisplayControl::VdlDma(word)).ok_or(Error::InvalidControl)
}

/// Authority: Opera Hardware Specification, §3.2.4, boxed old timing, p.36.
/// Explicitly provisional 1592/1593 alternation; not a production sync source.
/// Initial phase is unspecified, so the caller supplies it. No CPU conversion
/// or half-tick pin delay is inferred. Index counts full lines, not half-lines.
pub fn provisional_line_ticks(index: u64, first_long: bool) -> u16 {
    1592 + u16::from((index & 1 != 0) ^ first_long)
}

/// Authority: Opera Hardware Specification, §3.5, p.40 diagram; §4.0.
/// Bridge MADAM's *logical row-major* Picture to one LRFORM bus word. This is
/// not a physical RAM mapper: word index is relative to the picture, with no
/// aliases, stride padding or address wrapping. Missing members of a line pair
/// return None instead of inventing a black pixel (including odd host heights).
pub fn framebuffer_word(picture: Picture<'_>, word_index: usize) -> Option<u32> {
    let width = usize::from(picture.mode.width);
    if width == 0 {
        return None;
    }
    let y = (word_index / width).checked_mul(2)?;
    if y.checked_add(1)? >= picture.height {
        return None;
    }
    let upper = y.checked_mul(width)?.checked_add(word_index % width)?;
    let lower = upper.checked_add(width)?;
    Some((u32::from(*picture.pixels.get(upper)?) << 16) | u32::from(*picture.pixels.get(lower)?))
}

#[cfg(test)]
mod tests {
    //! Authority: Opera Hardware Specification, §§3.2.3–3.2.4, 3.5–3.5.4,
    //! 3.15.5–3.15.6, 3.15.9, 3.18.1 and 4.0. Synthetic memory, no machine.

    use super::*;
    use crate::madam::frame::{Framebuffer, PixelFormat};

    const VIDEO: u32 = 1 << 21;

    #[derive(Default)]
    struct Ram {
        words: std::collections::BTreeMap<u32, u32>,
        reads: Vec<u32>,
    }

    impl Memory for Ram {
        /// Authority: Opera Hardware Specification, §3.5; synthetic test port.
        fn read_word(&mut self, address: u32) -> u32 {
            assert_eq!(address & 3, 0);
            self.reads.push(address);
            self.words.get(&address).copied().unwrap_or(0)
        }

        /// Authority: Opera Hardware Specification, §3.5.3 (fetch only).
        fn write_word(&mut self, _: u32, _: u32) {
            panic!("scanout must not write RAM");
        }
    }

    /// Authority: Opera Hardware Specification, §§3.2.3–3.2.4, 3.5, 4.0.
    #[test]
    fn documented_fields_lines_and_vertical_word_layout() {
        let mut memory = Ram::default();
        let mut output = vec![Pixels::default(); 320];
        let mut requests = Vec::new();
        let mut scan = Scanout::new(1, 0, 0, 0).unwrap();
        // Field number changes at the vertical interval; H sync supplies line.
        for field in [1, 2, 3, 0, 1] {
            assert_eq!(scan.forced_clut_line(), if field & 1 != 0 { 5 } else { 4 });
            for number in [4, 19, 21, 22, 23, 260, 261, 262, 263] {
                scan.horizontal_sync(number).unwrap();
                let line = scan
                    .fetch_line(&mut memory, &mut |r| requests.push(r), &mut output)
                    .unwrap();
                assert_eq!(
                    (line.field, line.number, line.fetched),
                    (field, number, false)
                );
                let expected = match number {
                    22 => Some(if field & 1 != 0 { 0 } else { 1 }),
                    23 => Some(if field & 1 != 0 { 2 } else { 3 }),
                    260 => Some(if field & 1 != 0 { 476 } else { 477 }),
                    261 => Some(if field & 1 != 0 { 478 } else { 479 }),
                    _ => None,
                };
                assert_eq!(line.output_row, expected);
            }
            let old_line = scan.line;
            scan.vertical_interval();
            assert_eq!(scan.field, (field + 1) & 3);
            assert_eq!(scan.line, old_line); // field edge is not vertical reload
        }
        for number in 0..4 {
            assert_eq!(scan.horizontal_sync(number), Err(Error::InvalidLine));
        }
        assert!(memory.reads.is_empty());
        assert!(requests.is_empty());
        assert_eq!(
            (0..4)
                .map(|i| provisional_line_ticks(i, false))
                .collect::<Vec<_>>(),
            [1592, 1593, 1592, 1593]
        );
        assert_eq!(
            (0..4)
                .map(|i| provisional_line_ticks(i, true))
                .collect::<Vec<_>>(),
            [1593, 1592, 1593, 1592]
        );

        // p.40: each word's halves belong at the SAME x on successive lines.
        // Nonzero positional bits must survive; neither is alpha or padding.
        memory.words.extend([
            (0, 0x8123_0456),
            (4, 0x8abc_6def),
            (1276, 0xffff_8001),
            (1280, 0x0123_8456),
            (1284, 0x1357_9bdf),
        ]);
        for field in [1, 2, 3, 0] {
            let mut scan = Scanout::new(field, VIDEO, 0, 2).unwrap();
            for (number, expected) in [
                (22, [[0x0456, 0x8123], [0x6def, 0x8abc], [0x8001, 0xffff]]),
                (23, [[0x8123, 0x0456], [0x8abc, 0x6def], [0xffff, 0x8001]]),
                (24, [[0x0456, 0x0123], [0x6def, 0x1357], [0x8001, 0]]),
            ] {
                scan.horizontal_sync(number).unwrap();
                scan.fetch_line(&mut memory, &mut |_| {}, &mut output)
                    .unwrap();
                for (x, pair) in [0, 1, 319].into_iter().zip(expected) {
                    assert_eq!(output[x].current, pair[1]);
                    if number != 22 {
                        // Bit 17 clear: previous uses the last current pointer.
                        assert_eq!(output[x].previous, pair[0]);
                    }
                }
            }
            // Source parity is selected by the pointer, independently of field.
            let mut odd = Scanout::new(field, VIDEO, 2, 0).unwrap();
            odd.horizontal_sync(22).unwrap();
            odd.fetch_line(&mut memory, &mut |_| {}, &mut output)
                .unwrap();
            assert_eq!(output[0].current, 0x0456);
        }

        // Bridge the real producer's logical rows; never reinterpret that
        // host slice as physical words or pair horizontally adjacent entries.
        let mut frame =
            Framebuffer::new(DisplayControl::VdlDma(0), 4, PixelFormat::Rgb554, 0).unwrap();
        for (xy, pixel) in [
            ([0, 0], 0x8123),
            ([0, 1], 0x0456),
            ([1, 0], 0x8abc),
            ([1, 1], 0x6def),
            ([319, 0], 0xffff),
            ([319, 1], 0x8001),
            ([0, 2], 0x0123),
            ([0, 3], 0x8456),
        ] {
            frame.write(xy, pixel, false).unwrap();
        }
        for (index, expected) in [
            (0, 0x8123_0456),
            (1, 0x8abc_6def),
            (319, 0xffff_8001),
            (320, 0x0123_8456),
        ] {
            assert_eq!(framebuffer_word(frame.picture(), index), Some(expected));
        }
        assert_eq!(framebuffer_word(frame.picture(), 640), None);
        assert_eq!(framebuffer_word(frame.picture(), usize::MAX), None);
    }

    /// Authority: Opera Hardware Specification, §§3.5.4, 3.15.5, 3.15.9.
    #[test]
    fn controls_480_stride_and_disabled_dma() {
        let mut memory = Ram::default();
        let mut output = vec![Pixels::default(); 320];
        memory
            .words
            .extend([(0, 0x1111_2222), (1280, 0x3333_4444), (2560, 0x5555_6666)]);
        for start in [0, 2] {
            let mut scan = Scanout::new(1, VIDEO | (1 << 19), start, 0).unwrap();
            for (number, current) in [
                (22, [0x1111, 0x2222]),
                (23, [0x3333, 0x4444]),
                (24, [0x5555, 0x6666]),
            ] {
                scan.horizontal_sync(number).unwrap();
                scan.fetch_line(&mut memory, &mut |_| {}, &mut output)
                    .unwrap();
                assert_eq!(output[0].current, current[usize::from(start == 2)]);
            }
        }
        let mut scan = Scanout::new(1, VIDEO, 0, 0).unwrap();
        // A delivered header cannot replace pointers whose valid bits are 0.
        scan.load_control(VIDEO, u32::MAX, u32::MAX).unwrap();
        scan.horizontal_sync(19).unwrap(); // VIRS is fetched despite blanking
        assert_eq!(
            scan.fetch_line(&mut memory, &mut |_| {}, &mut output)
                .unwrap()
                .output_row,
            None
        );
        assert_eq!(output[0].current, 0x1111);
        scan.load_control(0, 0, 0).unwrap();
        let before = (
            scan.current,
            scan.previous,
            memory.reads.len(),
            output.clone(),
        );
        scan.horizontal_sync(22).unwrap();
        let line = scan
            .fetch_line(
                &mut memory,
                &mut |_| panic!("disabled transfer"),
                &mut output,
            )
            .unwrap();
        assert_eq!((line.fetched, line.output_row), (false, Some(0)));
        assert_eq!(
            (
                scan.current,
                scan.previous,
                memory.reads.len(),
                output.clone()
            ),
            before
        );
        scan.load_control(VIDEO, 0, 0).unwrap();
        scan.horizontal_sync(23).unwrap();
        scan.fetch_line(&mut memory, &mut |_| {}, &mut output)
            .unwrap();
        assert_eq!(
            output[0],
            Pixels {
                previous: 0x1111,
                current: 0x2222
            }
        );

        // Validity bits are independent; supplied previous bit 1 is unused.
        scan.load_control(VIDEO | (1 << 16), 1282, 1).unwrap();
        assert_eq!(
            scan.current,
            Pointer {
                address: 1280,
                right: true
            }
        );
        assert_eq!(scan.previous.address, 0);
        scan.load_control(VIDEO | (1 << 15) | (1 << 17), 1, 2562)
            .unwrap();
        scan.horizontal_sync(24).unwrap();
        scan.fetch_line(&mut memory, &mut |_| {}, &mut output)
            .unwrap();
        assert_eq!(
            output[0],
            Pixels {
                previous: 0x5555,
                current: 0x4444
            }
        );
        assert_eq!(
            scan.previous,
            Pointer {
                address: 2560,
                right: true
            }
        );
        assert_eq!(
            scan.current,
            Pointer {
                address: 2560,
                right: false
            }
        );
    }

    /// Authority: Opera Hardware Specification, §§2.3.4, 3.2, 3.18.1;
    /// host refusal and scheduling choices are separate from hardware claims.
    #[test]
    fn transfers_widths_and_host_refusals() {
        let mut memory = Ram::default();
        for (code, pitch) in [(0, 320), (1, 384), (2, 512), (3, 640), (4, 1024)] {
            let mut output = vec![Pixels::default(); 320];
            let mut scan = Scanout::new(1, VIDEO | (code << 23), 2044, 2040).unwrap();
            scan.horizontal_sync(22).unwrap();
            let mut requests = Vec::new();
            scan.fetch_line(&mut memory, &mut |r| requests.push(r), &mut output)
                .unwrap();
            assert_eq!(scan.mode().width, 320);
            assert_eq!(
                requests[0],
                Transfer {
                    requester: Requester::Video,
                    current_address: 2044,
                    previous_address: 2040
                }
            );
            // Independently crossing the current/previous 512-word pages.
            assert_eq!(
                requests[1],
                Transfer {
                    requester: Requester::MidLine,
                    current_address: 2048,
                    previous_address: 2044
                }
            );
            assert_eq!(
                requests[2],
                Transfer {
                    requester: Requester::MidLine,
                    current_address: 2052,
                    previous_address: 2048
                }
            );
            assert!(requests[1..]
                .iter()
                .all(|r| r.requester == Requester::MidLine));
            assert_eq!(requests.len(), 3);
            assert_eq!(memory.reads.last(), Some(&(2040 + 319 * 4)));
            scan.horizontal_sync(23).unwrap();
            scan.fetch_line(&mut memory, &mut |_| {}, &mut output)
                .unwrap();
            assert_eq!(scan.source_pointers()[1], 2044 + pitch * 4);
            assert_eq!(
                scan.fetch_line(&mut memory, &mut |_| {}, &mut output),
                Err(Error::NoPendingLine)
            );
        }
        assert_eq!(Scanout::new(4, 0, 0, 0), Err(Error::InvalidField));
        for code in 5..=7 {
            assert_eq!(
                Scanout::new(1, code << 23, 0, 0),
                Err(Error::InvalidControl)
            );
        }
        assert_eq!(Scanout::new(1, 1 << 31, 0, 0), Err(Error::InvalidControl));
        assert_eq!(
            Scanout::new(1, 1 << 26, 0, 0),
            Err(Error::UnsupportedDoubleSc)
        );
        assert_eq!(Scanout::new(1, 0, 1, 0), Err(Error::UnalignedAddress));
        let mut output = vec![
            Pixels {
                previous: 0xffff,
                current: 0x8001
            };
            320
        ];
        for (current, previous, error) in [
            (0x000f_fffc, 0, Error::PhysicalBoundary),
            (0, 0x000f_fffc, Error::PhysicalBoundary),
            (0xffff_fffc, 0, Error::AddressOverflow),
        ] {
            let mut scan = Scanout::new(1, VIDEO, current, previous).unwrap();
            scan.horizontal_sync(22).unwrap();
            let before = (scan.clone(), memory.reads.len(), output.clone());
            assert_eq!(
                scan.fetch_line(
                    &mut memory,
                    &mut |_| panic!("refused transfer"),
                    &mut output
                ),
                Err(error)
            );
            assert_eq!((scan, memory.reads.len(), output.clone()), before);
        }
        let mut scan = Scanout::new(1, VIDEO, 0, 0).unwrap();
        scan.horizontal_sync(22).unwrap();
        let before = scan.clone();
        assert_eq!(
            scan.fetch_line(&mut memory, &mut |_| panic!("bad width"), &mut []),
            Err(Error::OutputWidth)
        );
        assert_eq!(
            scan.load_control(VIDEO | (1 << 16), 1, 0),
            Err(Error::UnalignedAddress)
        );
        assert_eq!(scan.horizontal_sync(2048), Err(Error::InvalidLine));
        assert_eq!(scan, before);
        let frame = Framebuffer::new(DisplayControl::VdlDma(0), 3, PixelFormat::Rgb555, 0).unwrap();
        assert_eq!(framebuffer_word(frame.picture(), 320), None);
    }
}
