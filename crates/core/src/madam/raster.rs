// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0

//! Authority: WO 94/10644, §3 Fig. 3A Eqs.1–4, §5.2 Fig. 5C,
//! §§6.2, 6.4, 6.6.2–6.6.2.1 and Tables 1.0–1.1, 1.4, 1.8.
//!
//! Functional single-corner-engine traversal and destination requests, before
//! PPMP/framebuffer writes. The caller fetches CCBs and unpacks source rows.
//! This is cel-list traversal, not the display controller's per-line VDL walk.

use super::ccb::{Ccb, Flags, Pointer, SizeSlope, Winding};
use super::pixel::Sample;

/// Caller-fetched descriptor and source rows, in source order. A packed row may
/// be empty or longer than ccb::source_width's placeholder decoding span.
pub struct Cel<'a> {
    pub ccb: Ccb,
    pub rows: &'a [Vec<Sample>],
}

/// No inferred reset values. Callers may seed registers from known prior state.
/// None means a group has not been initialized, not that its value is zero.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Registers {
    pub position: Option<[i32; 2]>,
    pub size: Option<SizeSlope>,
    pub perspective: Option<[i32; 2]>,
    pub pixel_control: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Request {
    pub cel: Pointer,
    pub source: [usize; 2],
    pub destination: [i32; 2],
    pub sample: Sample,
    pub flags: Flags,
    pub pixel_control: u32,
}

/// Explicit host refusals, not simulated hardware exception conditions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    MissingCel,
    CelLimit,
    MissingRegisters,
    InvalidHeight,
    ArithmeticOverflow,
    ParallelEngines,
    MunkeeOnly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Continue,
    TerminateCel,
}

impl Registers {
    /// Authority: WO 94/10644, Table 1.4 note 3; §6.4, Fig. 8.
    fn load(&mut self, ccb: Ccb) {
        self.position = ccb.position.or(self.position);
        self.size = ccb.size.or(self.size);
        self.perspective = ccb.perspective.or(self.perspective);
        self.pixel_control = ccb.pixel_control.or(self.pixel_control);
    }
}

/// Authority: WO 94/10644, Tables 1.0–1.1, 1.4, 1.8; §6.4, Fig. 8.
///
/// Complete each cel before fetching NEXTPTR; honor SKIP and LAST independently.
/// Fetch receives the existing decoder's Pointer verbatim. Relative-pointer
/// address units remain the fetcher's responsibility, as recorded by brief 005.
/// `cel_limit` is a host budget: Table 1.0 explicitly permits circular lists.
/// This function emits requests synchronously and returns errors without rolling
/// back earlier requests or register loads; callers requiring atomicity can stage
/// their output. The sink must consume a cel's requests before the next fetch.
pub fn walk<'a>(
    first: Pointer,
    registers: &mut Registers,
    clip: [u16; 2],
    cel_limit: usize,
    mut fetch: impl FnMut(Pointer) -> Result<Cel<'a>, Error>,
    mut emit: impl FnMut(Request),
) -> Result<(), Error> {
    let mut address = first;
    for _ in 0..cel_limit {
        let cel = fetch(address)?;
        if !cel.ccb.flags.contains(Flags::SKIP) {
            render_spans(
                address,
                &cel,
                registers,
                clip,
                1,
                &mut |mut request, end| {
                    for x in request.destination[0]..end {
                        request.destination[0] = x;
                        emit(request);
                    }
                },
            )?;
        }
        // The corpus does not settle optional register loads on skipped cels.
        // Deliberate choice: SKIP bypasses all render/load work; LAST still ends.
        if cel.ccb.flags.contains(Flags::LAST) {
            return Ok(());
        }
        address = cel.ccb.next_ptr;
    }
    Err(Error::CelLimit)
}

/// Authority: as `walk`. Same traversal, but the sink receives each nonempty
/// span once — `(request, exclusive end X)` — instead of one request per pixel.
/// Host rendering policy consumes spans; hardware behaviour is unchanged.
pub fn walk_spans<'a>(
    first: Pointer,
    registers: &mut Registers,
    clip: [u16; 2],
    cel_limit: usize,
    mut fetch: impl FnMut(Pointer) -> Result<Cel<'a>, Error>,
    mut emit: impl FnMut(Request, i32),
) -> Result<(), Error> {
    let mut address = first;
    for _ in 0..cel_limit {
        let cel = fetch(address)?;
        if !cel.ccb.flags.contains(Flags::SKIP) {
            render_spans(address, &cel, registers, clip, 1, &mut |request, end| {
                emit(request, end);
            })?;
        }
        if cel.ccb.flags.contains(Flags::LAST) {
            return Ok(());
        }
        address = cel.ccb.next_ptr;
    }
    Err(Error::CelLimit)
}

/// Authority: WO 94/10644, §3 Eqs.1–4, §6.4 Fig. 8 and §6.6.2.
/// Each request starts a nonempty horizontal span with an exclusive end X.
///
/// `pitch` is the integer factor by which the caller has scaled every
/// coordinate and increment (1 for the hardware walk). The Munkee rule below
/// is a statement about the console's own pixels, so it is judged on the
/// corners brought back to native pitch; painting still uses the scaled ones.
pub(super) fn render_spans(
    address: Pointer,
    cel: &Cel<'_>,
    registers: &mut Registers,
    clip: [u16; 2],
    pitch: i32,
    emit: &mut impl FnMut(Request, i32),
) -> Result<(), Error> {
    let flags = cel.ccb.flags;
    // ACE selects the dual-engine page scheduler: §6.4 permits independent row
    // engines as a throughput split of the same math, so the single-engine
    // path renders it identically.
    //
    // MARIA "disable[s] regis action. Use Munkee only" (Opera Hardware
    // Specification §3.6.2 p.45). Munkee decides only the projected polygons
    // that paint no pixel or exactly one, and its table was made from Regis's
    // own results (WO 94/10644 §6.6.1 pp.120-122), so where it decides it
    // agrees with the full walk. Reading: with Regis disabled, a polygon that
    // would paint more than one pixel is not painted at all. Table II's
    // "I don't know" answers among the zero and one pixel cases are not
    // modelled; those are painted.
    let munkee_only = flags.contains(Flags::MARIA);
    // A ten-bit fetch counter can supply 1024 paired LRFORM rows, which
    // the unpacker expands into 2048 display rows (Opera §§3.6.3.1,3.7.11).
    if !(1..=2048).contains(&cel.rows.len()) {
        return Err(Error::InvalidHeight);
    }
    // LRFORM needs no engine-side handling here: the unpacker has already
    // split each memory word's vertical pair into two consecutive rows
    // (Opera Hardware Specification, section 3.7.11), and the locked corner
    // engines step those rows with the same math this walker applies.
    registers.load(cel.ccb);
    let mut origin = registers.position.ok_or(Error::MissingRegisters)?;
    let size = registers.size.ok_or(Error::MissingRegisters)?;
    let perspective = registers.perspective.ok_or(Error::MissingRegisters)?;
    let pixel_control = registers.pixel_control.ok_or(Error::MissingRegisters)?;
    let mut step = [size.dx, size.dy];
    for (source_y, row) in cel.rows.iter().enumerate() {
        let next_origin = add(origin, [size.line_dx, size.line_dy])?;
        let next_step = add(step, perspective)?;
        // Fig.8 steps 803/805 return the next row's origin and slope to SRI.
        // Preserve those values if a following CCB does not reload the groups.
        registers.position = Some(next_origin);
        registers.size = Some(SizeSlope {
            dx: next_step[0],
            dy: next_step[1],
            ..size
        });
        let mut top = origin;
        let mut bottom = next_origin;
        for (source_x, &sample) in row.iter().enumerate() {
            // §3 Eq.2 discards four low bits of 12.20 increments at EACH
            // addition into a 16.16 coordinate. Do not accumulate them later.
            let next_top = add(top, [step[0] >> 4, step[1] >> 4])?;
            let next_bottom = add(bottom, [next_step[0] >> 4, next_step[1] >> 4])?;
            if !sample.transparent {
                let corners = [top, next_top, next_bottom, bottom];
                let first = source_x == 0 && source_y == 0;
                if munkee_only {
                    let mut painted = 0;
                    let native = corners.map(|point| point.map(|value| value.div_euclid(pitch)));
                    polygon_spans(native, flags, [u16::MAX; 2], first, |[start, _], end| {
                        painted += end - start;
                    });
                    if painted > 1 {
                        top = next_top;
                        bottom = next_bottom;
                        continue;
                    }
                }
                let result = polygon_spans(corners, flags, clip, first, |destination, end| {
                    emit(
                        Request {
                            cel: address,
                            source: [source_x, source_y],
                            destination,
                            sample,
                            flags,
                            pixel_control,
                        },
                        end,
                    )
                });
                if result == Outcome::TerminateCel {
                    return Ok(());
                }
            }
            // Transparent source positions advance geometry just like PINs.
            top = next_top;
            bottom = next_bottom;
        }
        origin = next_origin;
        step = next_step;
    }
    Ok(())
}

/// Authority: WO 94/10644, §3 Eqs.1–4 (signed increments).
/// Overflow outcomes are unspecified here; refuse instead of inventing wrapping.
fn add(a: [i32; 2], b: [i32; 2]) -> Result<[i32; 2], Error> {
    Ok([
        a[0].checked_add(b[0]).ok_or(Error::ArithmeticOverflow)?,
        a[1].checked_add(b[1]).ok_or(Error::ArithmeticOverflow)?,
    ])
}

/// Authority: WO 94/10644, §5.2 Fig. 5C, pp.74–77;
/// §6.6.2–6.6.2.1, pp.137–142; simple clipping, pp.51–52.
///
/// Corners a0,a1,a2,a3 are signed 16.16, in source clockwise order. Use the
/// patent's truncated-corners embodiment, not its alternative precise walker.
/// Emit Y ascending, then X ascending, with inclusive clip maxima. This is a
/// deterministic functional order; §6.2 permits hardware page-based reordering.
/// Global ASCALL is disabled here; only simple clipping is performed.
pub fn polygon(
    corners: [[i32; 2]; 4],
    flags: Flags,
    clip: [u16; 2],
    first_pixel: bool,
    mut emit: impl FnMut([i32; 2]),
) -> Outcome {
    polygon_spans(corners, flags, clip, first_pixel, |[start, y], end| {
        for x in start..end {
            emit([x, y]);
        }
    })
}

fn polygon_spans(
    corners: [[i32; 2]; 4],
    flags: Flags,
    clip: [u16; 2],
    first_pixel: bool,
    mut emit: impl FnMut([i32; 2], i32),
) -> Outcome {
    let corners = corners.map(|point| point.map(|value| value >> 16));
    // An upright rectangle fills the same half-open span on each row.
    let [[x, y], [right, top], [end, bottom], [left, stop]] = corners;
    if x < right && y < bottom && top == y && end == right && left == x && stop == bottom {
        if flags.allows_winding(Winding::Clockwise) {
            let start = x.max(0);
            let end = right.min(i32::from(clip[0]) + 1);
            if start < end {
                for y in y.max(0)..bottom.min(i32::from(clip[1]) + 1) {
                    emit([start, y], end);
                }
            }
        } else if first_pixel && flags.contains(Flags::TWD) {
            return Outcome::TerminateCel;
        }
        return Outcome::Continue;
    }
    let top = (0..4).min_by_key(|&i| corners[i][1]).unwrap();
    let bottom_y = corners.iter().map(|p| p[1]).max().unwrap();
    // Each walker follows opposite corner indices, ignoring horizontal edges.
    // §6.6.2 excludes sideways bowties (crossed source top/bottom edges).
    // Fig.2's allowed bowtie instead crosses the source left/right edges.
    // Both chains must also descend; §3 Fig.2 excludes the ox-face embodiment.
    if crosses(corners[0], corners[1], corners[2], corners[3])
        || !descends(&corners, top, 3, bottom_y)
        || !descends(&corners, top, 1, bottom_y)
    {
        return Outcome::Continue;
    }
    for y in corners[top][1]..bottom_y {
        let x1 = edge_x(&corners, top, 3, y);
        let x2 = edge_x(&corners, top, 1, y);
        if x1 == x2 {
            continue; // W1/W2: zero-width span never initiates line fill.
        }
        let winding = if x1 < x2 {
            Winding::Clockwise
        } else {
            Winding::Counterclockwise
        };
        if !flags.allows_winding(winding) {
            if first_pixel && flags.contains(Flags::TWD) {
                return Outcome::TerminateCel;
            }
            continue;
        }
        if (0..=i32::from(clip[1])).contains(&y) {
            let left = x1.min(x2).max(0);
            let right = x1.max(x2).min(i32::from(clip[0]) + 1);
            if left < right {
                emit([left, y], right); // Rightmost and bottommost boundaries excluded.
            }
        }
    }
    Outcome::Continue
}

/// Authority: WO 94/10644, §3 Fig.2 and §6.6.2 assumptions.
/// A strict intersection of source top/bottom edges is the sideways bowtie;
/// coincident endpoints are permitted by the collapsed-polygon example, p.77.
fn crosses(a: [i32; 2], b: [i32; 2], c: [i32; 2], d: [i32; 2]) -> bool {
    let side = |p: [i32; 2], q: [i32; 2], r: [i32; 2]| {
        (i64::from(q[0] - p[0]) * i64::from(r[1] - p[1])
            - i64::from(q[1] - p[1]) * i64::from(r[0] - p[0]))
        .signum()
    };
    side(a, b, c) * side(a, b, d) < 0 && side(c, d, a) * side(c, d, b) < 0
}

/// Authority: WO 94/10644, §6.6.2, opposed corner walks and excluded bowties.
fn descends(corners: &[[i32; 2]; 4], mut from: usize, direction: usize, bottom: i32) -> bool {
    for _ in 0..4 {
        if corners[from][1] == bottom {
            return true;
        }
        let to = (from + direction) % 4;
        if corners[to][1] < corners[from][1] {
            return false;
        }
        from = to;
    }
    false
}

/// Authority: WO 94/10644, §6.6.2.1, S1/S2, R1/R2 and E1/E2.
/// S initializes FRAC=-DY; R adds |DX| per Y step; E subtracts DY until
/// FRAC<0. Thus X=FROM.X + sign(DX)*floor((Y-FROM.Y)*|DX|/DY).
fn edge_x(corners: &[[i32; 2]; 4], mut from: usize, direction: usize, y: i32) -> i32 {
    for _ in 0..4 {
        let to = (from + direction) % 4;
        let a = corners[from];
        let b = corners[to];
        if a[1] <= y && y < b[1] {
            return a[0]
                + (i64::from(y - a[1]) * i64::from(b[0] - a[0]) / i64::from(b[1] - a[1])) as i32;
        }
        from = to;
    }
    unreachable!("validated descending chain contains every non-bottom scanline")
}

#[cfg(test)]
mod raster_order {
    //! Authority: WO 94/10644, §3 Eqs.1–4, §5.2 Fig.5C, §6.6.2.1,
    //! Tables 1.0–1.1, 1.4, 1.8; WO 94/10643, Table 1.7 (transparent runs).

    use super::*;
    use std::cell::RefCell;

    /// Authority: WO 94/10643, Table 1.7 (literal PIN versus transparency).
    fn sample(pin: u16) -> Sample {
        Sample {
            pin,
            transparent: false,
        }
    }

    /// Authority: WO 94/10644, Table 1.0 (descriptor order and fixed point).
    fn descriptor() -> Ccb {
        Ccb::decode(&[
            0x2724_0000,
            2,
            0,
            0,
            0,
            0,
            0x0010_0000,
            0,
            0,
            0x0001_0000,
            0,
            0,
            0x1234_5678,
        ])
    }

    #[test]
    fn walk_spans_expand_to_walk_pixels_exactly() {
        // The span-level walker must yield, after re-expansion, the same
        // pixel stream as `walk` in the same order: same positions, sources,
        // samples and controls. This is the contract the GPU renderer relies on.
        let rows: Vec<Vec<Sample>> = (0..4)
            .map(|y| (0..6).map(|x| sample((y * 6 + x + 1) as u16)).collect())
            .collect();
        let make_cel = |rows: &'static Vec<Vec<Sample>>| Cel {
            ccb: {
                let mut ccb = descriptor();
                ccb.flags.0 |= Flags::LAST;
                ccb
            },
            rows,
        };
        // Leak the rows for the 'a lifetime of the fetch closure in this test.
        let rows: &'static Vec<Vec<Sample>> = Box::leak(Box::new(rows));
        let mut registers_pix = Registers::default();
        let mut registers_span = Registers::default();
        let mut pixels = Vec::new();
        let mut spans = Vec::new();
        walk(
            Pointer::Absolute(0x1000),
            &mut registers_pix,
            [64, 64],
            4,
            |_| Ok(make_cel(rows)),
            |request| pixels.push((request.destination, request.source, request.sample.pin)),
        )
        .expect("walk");
        walk_spans(
            Pointer::Absolute(0x1000),
            &mut registers_span,
            [64, 64],
            4,
            |_| Ok(make_cel(rows)),
            |request, end| spans.push((request, end)),
        )
        .expect("walk_spans");
        let mut expanded = Vec::new();
        for (request, end) in spans {
            assert!(end > request.destination[0], "spans are nonempty");
            for x in request.destination[0]..end {
                expanded.push((
                    [x, request.destination[1]],
                    request.source,
                    request.sample.pin,
                ));
            }
        }
        assert_eq!(pixels, expanded);
        assert!(!pixels.is_empty());
    }

    #[test]
    fn truncated_edges_and_cel_sequence_follow_patent() {
        // Fig.5C with m=n=4: Ta0=(4,3), Ta1=(4,4), Ta2=(4,5),
        // Ta3=(3,4). P1, P3 and P5 are excluded; ONLY P2=(3,4) is painted.
        let corners = [
            [0x0004_4000, 0x0003_8000],
            [0x0004_c000, 0x0004_4000],
            [0x0004_2000, 0x0005_2000],
            [0x0003_4000, 0x0004_c000],
        ];
        let mut pixels = Vec::new();
        assert_eq!(
            polygon(corners, Flags(0x40000), [20, 20], true, |p| pixels.push(p)),
            Outcome::Continue
        );
        assert_eq!(pixels, [[3, 4]]);
        // p.77: collapse a2 onto the same truncated point as a1 (Fig.1B);
        // all bottom points are withheld and the top span has zero width.
        let mut collapsed = corners;
        collapsed[2] = [0x0004_8000, 0x0004_8000];
        pixels.clear();
        polygon(collapsed, Flags(0x60000), [20, 20], true, |p| {
            pixels.push(p)
        });
        assert!(pixels.is_empty());

        // S/R/E edge states: FRAC=-3, DX=-2/+2. At Y=0,1,2,
        // X1=2,2,1 and X2=4,4,5. No request at bottom Y=3.
        let trapezoid = [[2, 0], [4, 0], [6, 3], [0, 3]].map(|p| p.map(|n| n << 16));
        polygon(trapezoid, Flags(0x40000), [20, 20], true, |p| {
            pixels.push(p)
        });
        assert_eq!(
            pixels,
            [
                [2, 0],
                [3, 0],
                [2, 1],
                [3, 1],
                [1, 2],
                [2, 2],
                [3, 2],
                [4, 2]
            ]
        );
        pixels.clear();
        polygon(trapezoid, Flags(0x40000), [2, 1], true, |p| pixels.push(p));
        assert_eq!(pixels, [[2, 0], [2, 1]]); // CLIP maxima included.

        // Mirroring changes the allowed winding; TWD ends the cel only
        // when the FIRST source pixel encounters a disallowed direction.
        let mirrored = [trapezoid[1], trapezoid[0], trapezoid[3], trapezoid[2]];
        pixels.clear();
        assert_eq!(
            polygon(mirrored, Flags(0x50000), [20, 20], true, |p| pixels.push(p)),
            Outcome::TerminateCel
        );
        assert!(pixels.is_empty());
        assert_eq!(
            polygon(mirrored, Flags(0x50000), [20, 20], false, |p| pixels
                .push(p)),
            Outcome::Continue
        );
        assert!(pixels.is_empty());
        polygon(mirrored, Flags(0x20000), [20, 20], true, |p| pixels.push(p));
        assert_eq!(pixels.len(), 8);

        // Horizontally crossed bowtie: winding changes at the empty middle
        // row. It is distinct from the explicitly excluded sideways bowtie.
        let bowtie = [[0, 0], [4, 0], [0, 4], [4, 4]].map(|p| p.map(|n| n << 16));
        pixels.clear();
        polygon(bowtie, Flags(0x60000), [20, 20], true, |p| pixels.push(p));
        assert_eq!(
            pixels,
            [
                [0, 0],
                [1, 0],
                [2, 0],
                [3, 0],
                [1, 1],
                [2, 1],
                [1, 3],
                [2, 3]
            ]
        );
        pixels.clear();
        let sideways = [[0, 0], [4, 4], [0, 4], [4, 0]].map(|p| p.map(|n| n << 16));
        polygon(sideways, Flags(0x60000), [20, 20], true, |p| pixels.push(p));
        assert!(pixels.is_empty());

        // Down to the next lowest integer (§5.2) also applies below zero;
        // simple clipping removes negatives, not the valid X=0 column.
        polygon(
            [
                [-0x4000, 0],
                [0x14000, 0],
                [0x14000, 0x10000],
                [-0x4000, 0x10000],
            ],
            Flags(0x40000),
            [20, 20],
            true,
            |p| pixels.push(p),
        );
        assert_eq!(pixels, [[0, 0]]);

        // Linked-list order: first cel fully completes, including transparent
        // geometry steps, then SKIP, then LAST. Optional loads are inherited.
        let rows = [
            vec![
                sample(1),
                Sample {
                    transparent: true,
                    ..sample(0)
                },
                sample(3),
            ],
            vec![sample(4)],
        ];
        let last_rows = [vec![sample(9)]];
        let first = descriptor();
        let skipped = Ccb::decode(&[0xa400_0000, 3, 0, 0, 0, 0, u32::MAX, 0, 0, 0, 0, 0, 0]);
        let last = Ccb::decode(&[0x4004_0000, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        let events = RefCell::new(Vec::new());
        let requests = RefCell::new(Vec::new());
        let mut registers = Registers::default();
        walk(
            Pointer::Absolute(1),
            &mut registers,
            [20, 20],
            3,
            |pointer| {
                events.borrow_mut().push((pointer, false));
                let (ccb, source) = match pointer {
                    Pointer::Absolute(1) => (first, rows.as_slice()),
                    Pointer::Absolute(2) => (skipped, [].as_slice()),
                    Pointer::Absolute(3) => (last, last_rows.as_slice()),
                    _ => panic!("LAST must prevent the next fetch"),
                };
                Ok(Cel { ccb, rows: source })
            },
            |request| {
                events.borrow_mut().push((request.cel, true));
                requests.borrow_mut().push(request);
            },
        )
        .unwrap();
        assert_eq!(
            *events.borrow(),
            [
                (Pointer::Absolute(1), false),
                (Pointer::Absolute(1), true),
                (Pointer::Absolute(1), true),
                (Pointer::Absolute(1), true),
                (Pointer::Absolute(2), false),
                (Pointer::Absolute(3), false),
                (Pointer::Absolute(3), true)
            ]
        );
        let requests = requests.into_inner();
        assert_eq!(
            requests
                .iter()
                .map(|p| (p.destination, p.sample.pin))
                .collect::<Vec<_>>(),
            [([0, 0], 1), ([2, 0], 3), ([0, 1], 4), ([0, 2], 9)]
        );
        assert_eq!(
            requests.iter().map(|p| p.source).collect::<Vec<_>>(),
            [[0, 0], [2, 0], [0, 1], [0, 0]]
        );
        assert!(requests.iter().all(|p| p.pixel_control == 0x1234_5678));
        assert_eq!(registers.position, Some([0, 0x30000]));

        // Double deltas increase the next row's pixel step by 0.5.
        let mut perspective = descriptor();
        perspective.perspective = Some([0x80000, 0]);
        perspective.flags.0 |= 0x4000_0000;
        let rows = [vec![sample(1), sample(2)], vec![sample(3), sample(4)]];
        let mut requests = Vec::new();
        walk(
            Pointer::Absolute(1),
            &mut Registers::default(),
            [20, 20],
            1,
            |_| {
                Ok(Cel {
                    ccb: perspective,
                    rows: &rows,
                })
            },
            |p| requests.push((p.destination, p.sample.pin)),
        )
        .unwrap();
        assert_eq!(
            requests,
            [
                ([0, 0], 1),
                ([1, 0], 2),
                ([0, 1], 3),
                ([1, 1], 4),
                ([2, 1], 4)
            ]
        );

        // Eq.2's four discarded bits must not accumulate across pixels.
        let mut tiny = descriptor();
        tiny.flags.0 |= 0x4000_0000;
        tiny.position = Some([0xffff, 0]);
        tiny.size.as_mut().unwrap().dx = 15;
        let rows = [vec![sample(1), sample(2)]];
        let mut requests = Vec::new();
        walk(
            Pointer::Absolute(1),
            &mut Registers::default(),
            [20, 20],
            1,
            |_| {
                Ok(Cel {
                    ccb: tiny,
                    rows: &rows,
                })
            },
            |p| requests.push(p),
        )
        .unwrap();
        assert!(requests.is_empty());
    }

    #[test]
    fn circular_lists_and_unimplemented_paths_are_explicit() {
        let rows = [vec![sample(0)]];
        assert_eq!(
            walk(
                Pointer::Absolute(1),
                &mut Registers::default(),
                [2, 2],
                1,
                |_| Err(Error::MissingCel),
                |_| panic!("failed fetch emitted a pixel"),
            ),
            Err(Error::MissingCel)
        );
        let mut ccb = descriptor();
        ccb.next_ptr = Pointer::Relative(0x123456);
        let mut pointers = Vec::new();
        let result = walk(
            Pointer::Absolute(1),
            &mut Registers::default(),
            [2, 2],
            2,
            |pointer| {
                pointers.push(pointer);
                Ok(Cel { ccb, rows: &rows })
            },
            |_| {},
        );
        assert_eq!(result, Err(Error::CelLimit));
        assert_eq!(
            pointers,
            [Pointer::Absolute(1), Pointer::Relative(0x123456)]
        );

        // MARIA: a one-to-one cel paints its single pixels; a magnified one,
        // whose polygons each cover two pixels, paints nothing.
        for (hdx, expected) in [(0x0010_0000u32, 1), (0x0020_0000, 0)] {
            let mut words = [
                0x6724_1000,
                2,
                0,
                0,
                0,
                0,
                hdx,
                0,
                0,
                0x0001_0000,
                0,
                0,
                0x1234_5678,
            ];
            words[0] |= 0x1000;
            let ccb = Ccb::decode(&words);
            let mut count = 0;
            walk(
                Pointer::Absolute(1),
                &mut Registers::default(),
                [8, 8],
                1,
                |_| Ok(Cel { ccb, rows: &rows }),
                |_| count += 1,
            )
            .unwrap();
            assert_eq!(count, expected);
        }
        let mut ccb = descriptor();
        ccb.position = None;
        assert_eq!(
            walk(
                Pointer::Absolute(1),
                &mut Registers::default(),
                [2, 2],
                1,
                |_| Ok(Cel { ccb, rows: &rows }),
                |_| {}
            ),
            Err(Error::MissingRegisters)
        );
        ccb.position = Some([i32::MAX, i32::MAX]);
        assert_eq!(
            walk(
                Pointer::Absolute(1),
                &mut Registers::default(),
                [2, 2],
                1,
                |_| Ok(Cel { ccb, rows: &rows }),
                |_| {}
            ),
            Err(Error::ArithmeticOverflow)
        );
    }
}
