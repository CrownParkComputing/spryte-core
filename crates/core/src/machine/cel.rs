// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0
//! Authority: Opera Hardware Addresses (1993-10-20), §2.1 pp.12–14,17;
//! Opera Hardware Specification (1993-08-18), §§3.5–3.5.3,3.6.4,3.7.10–3.7.11;
//! WO 94/10643, Tables 1.0–1.7, claim 23, printed pp.83–84.
//!
//! Functional machine adapter: CCB fetch → unpack → raster → IPS → PPMP → RAM.
//! Execution is synchronous at SPRSTRT/SPRCNTU; its bus time is charged to
//! the CPU afterwards (ledger `machine.cel_bus_hold`), without arbitration.
//! Host budgets and refusals are not hardware traps. Relative cel pointers and
//! LINEAR8 RGB wiring are decoded; MARIA paints Munkee's one-pixel cases.

use super::{decode, Chips, Madam};
use crate::madam::{
    ccb::{blue_lsb_source, Ccb, Flags, Pointer, Preamble, SizeSlope},
    cel::{self, control_modulo, frame_address, resolve},
    internal::{self, Surface},
    pixel::{self, Color},
    ppmp, raster,
};
use crate::memory;

/// Pixel state shared by the native and enhanced raster passes of one CEL.
struct CelPaint {
    preamble: Preamble,
    position: [i32; 2],
    write_modulo: Result<u32, &'static str>,
    source_only: [bool; 2],
    shades: [Option<(u16, Option<u16>)>; 64],
}

impl Madam {
    pub(super) fn discard_internal(&mut self, error: Option<internal::Error>) {
        //! Authority: Brief 051; CLEAN-ROOM.md §6 (host-only refusal).
        // Only the drawing buffer's surface is invalid; those set aside were
        // complete when parked and are checked against RAM before use.
        self.internal = None;
        self.internal_target = None;
        self.internal_native.clear();
        self.internal_error = error;
    }

    /// Forget every host surface, drawing and parked: nothing enhanced
    /// outlives a change of profile, scale or machine state.
    pub(super) fn discard_all_internal(&mut self, error: Option<internal::Error>) {
        //! Authority: host presentation only (CLEAN-ROOM.md section 6, SCOPE.md
        //! two products); the documented machine is unchanged.
        self.discard_internal(error);
        self.internal_parked.clear();
        self.internal_sport_read = None;
        self.internal_sport_deltas.clear();
    }

    /// The drawing surface first, then the parked ones.
    pub(super) fn internal_views(&self) -> impl Iterator<Item = internal::View<'_>> {
        //! Authority: host presentation only (CLEAN-ROOM.md section 6, SCOPE.md
        //! two products); the documented machine is unchanged.
        let drawing = self
            .internal
            .as_ref()
            .zip(self.internal_target)
            .map(|(surface, target)| internal::View {
                surface,
                target,
                native: &self.internal_native,
            });
        drawing
            .into_iter()
            .chain(self.internal_parked.iter().map(|parked| internal::View {
                surface: &parked.surface,
                target: parked.target,
                native: &parked.native,
            }))
    }

    /// Whether any host surface exists to present from.
    pub(super) fn has_internal(&self) -> bool {
        //! Authority: host presentation only (CLEAN-ROOM.md section 6, SCOPE.md
        //! two products); the documented machine is unchanged.
        self.internal.is_some() || !self.internal_parked.is_empty()
    }

    /// Note a SPORT page transfer: a read names the page about to be copied,
    /// and the write that follows it shows where the copy went.
    pub(super) fn note_sport_page(&mut self, address: u32, write: Option<u32>) {
        //! Authority: host presentation only (CLEAN-ROOM.md section 6, SCOPE.md
        //! two products); the documented machine is unchanged.
        if !self.has_internal() {
            return;
        }
        if write.is_none() {
            self.internal_sport_read = Some(address);
            return;
        }
        let Some(source) = self.internal_sport_read else {
            return;
        };
        let delta = i64::from(address) - i64::from(source);
        // Only copies of a page the cels drew are worth remembering.
        let drawn = self.internal_views().any(|view| {
            let (base, modulo) = view.target;
            let rows = (view.surface.height() / view.surface.scale()).div_ceil(2) as u32;
            (base..base.saturating_add(modulo.saturating_mul(4).saturating_mul(rows)))
                .contains(&source)
        });
        if delta == 0 || !drawn {
            return;
        }
        // Most recent first, a few distinct offsets.
        const DELTA_LIMIT: usize = 6;
        if let Some(at) = self.internal_sport_deltas.iter().position(|&d| d == delta) {
            self.internal_sport_deltas.remove(at);
        }
        self.internal_sport_deltas.insert(0, delta);
        self.internal_sport_deltas.truncate(DELTA_LIMIT);
    }

    /// Every host surface as the framebuffer it was drawn in, then as each
    /// recent SPORT copy of it: a title that draws offscreen and copies the
    /// result to the display scans out the copy.
    pub(super) fn internal_candidates(&self) -> Vec<internal::View<'_>> {
        //! Authority: host presentation only (CLEAN-ROOM.md section 6, SCOPE.md
        //! two products); the documented machine is unchanged.
        let mut all: Vec<_> = self.internal_views().collect();
        let drawn = all.len();
        for index in 0..drawn {
            for &delta in &self.internal_sport_deltas {
                let (base, modulo) = all[index].target;
                let Ok(shifted) = u32::try_from(i64::from(base) + delta) else {
                    continue;
                };
                all.push(internal::View {
                    surface: all[index].surface,
                    target: (shifted, modulo),
                    native: all[index].native,
                });
            }
        }
        all
    }

    /// Make `target` the drawing buffer, setting the previous one aside.
    fn internal_switch_to(&mut self, target: (u32, u32)) {
        //! Authority: host presentation only (CLEAN-ROOM.md section 6, SCOPE.md
        //! two products); the documented machine is unchanged.
        if self.internal_target == Some(target) {
            return;
        }
        // A title flips between a few buffers; more than that means it is
        // not double buffering and the oldest surface is not coming back.
        const PARKED_LIMIT: usize = 3;
        let drawing =
            self.internal
                .take()
                .zip(self.internal_target.take())
                .map(|(surface, target)| internal::Parked {
                    surface,
                    target,
                    native: std::mem::take(&mut self.internal_native),
                });
        self.internal_native.clear();
        if let Some(parked) = drawing {
            self.internal_parked.push(parked);
        }
        while self.internal_parked.len() > PARKED_LIMIT {
            self.internal_parked.remove(0);
        }
        if let Some(at) = self
            .internal_parked
            .iter()
            .position(|parked| parked.target == target)
        {
            let parked = self.internal_parked.remove(at);
            self.internal = Some(parked.surface);
            self.internal_native = parked.native;
        }
    }

    pub(super) fn load_raster(&mut self, offset: u32) {
        //! Authority: Opera Hardware Addresses, §2.1 pp.12–13 (CPU and DMA writes).
        // A CPU write initializes its register group using the other retained
        // latches. Their initial zero is host storage, not a hardware reset value.
        let word = |offset: usize| self.words[offset / 4] as i32;
        match offset {
            0x120 => self.raster.pixel_control = Some(self.words[0x120 / 4]),
            0x140 | 0x144 => self.raster.position = Some([word(0x140), word(0x144)]),
            0x148..=0x154 => {
                self.raster.size = Some(SizeSlope {
                    dx: word(0x150),
                    dy: word(0x154),
                    line_dx: word(0x148),
                    line_dy: word(0x14c),
                });
            }
            0x158 | 0x15c => self.raster.perspective = Some([word(0x158), word(0x15c)]),
            _ => (),
        }
    }

    fn store_raster(&mut self) {
        //! Authority: Opera Hardware Addresses, §2.1 pp.12–13; WO 94/10644, Fig.8.
        if let Some([x, y]) = self.raster.position {
            self.words[0x140 / 4] = x as u32;
            self.words[0x144 / 4] = y as u32;
        }
        if let Some(size) = self.raster.size {
            self.words[0x148 / 4] = size.line_dx as u32;
            self.words[0x14c / 4] = size.line_dy as u32;
            self.words[0x150 / 4] = size.dx as u32;
            self.words[0x154 / 4] = size.dy as u32;
        }
        if let Some([x, y]) = self.raster.perspective {
            self.words[0x158 / 4] = x as u32;
            self.words[0x15c / 4] = y as u32;
        }
        if let Some(control) = self.raster.pixel_control {
            self.words[0x120 / 4] = control;
        }
    }
}

/// The refusal for a cel whose Source B the extra pass cannot supply.
const SOURCE_B_AT_INTERNAL_PITCH: &str = "Source B at internal pitch is unsupported";

/// Host limits on one cel command, so a circular list stops the host
/// instead of hanging it. Not hardware traps.
pub(super) const CEL_PIXEL_BUDGET: usize = 1_048_576;
pub(super) const CEL_LIST_BUDGET: usize = 4096;

impl Chips {
    pub(super) fn cel_command(&mut self, offset: u32) -> Result<(), &'static str> {
        //! Authority: Opera Hardware Addresses, §2.1 pp.11–12,17;
        //! Opera Hardware Specification, §3.6.4 (cold start, stop, pause, continue).
        self.madam.counters.commands += 1;
        if !cel::command(
            offset,
            self.madam.cel_dma[1],
            &mut self.madam.cel_next,
            &mut self.madam.words[0x28 / 4],
        )? {
            self.madam.counters.commands_idle += 1;
            return Ok(());
        }
        if offset == 0x100 {
            if let Some(scale) = self.madam.internal_scale {
                self.madam.internal_error = None;
                if let Err(error) = self.cel_seed_internal(scale) {
                    self.madam.discard_internal(Some(error));
                }
            } else {
                self.madam.discard_internal(None);
            }
        }
        if self.cel_timed {
            // The CPU started this: the board runs the list a cel at a
            // time, charging each cel's bus time before the next.
            self.madam.cel_pending = true;
            return Ok(());
        }
        // Table 1.0 permits circular lists. Stop the host rather than hanging;
        // a subsequent CPU command is not modelled while this call is running.
        let mut pixels_left = CEL_PIXEL_BUDGET;
        for _ in 0..CEL_LIST_BUDGET {
            if !self.cel_step(&mut pixels_left)? {
                return Ok(());
            }
        }
        self.cel_over_budget()
    }

    /// Process the next cel of the running list; whether another follows.
    pub(super) fn cel_step(&mut self, pixels_left: &mut usize) -> Result<bool, &'static str> {
        //! Authority: Opera Hardware Specification, §3.6.4 (completion
        //! before the next cel).
        let Some(address) = self.madam.cel_next else {
            self.madam.words[0x28 / 4] &= !0x10;
            return Ok(false);
        };
        self.madam.words[0x28 / 4] &= !0x40;
        if let Err(reason) = self.cel_one(address, pixels_left) {
            if self.madam.internal_scale.is_some() {
                self.madam
                    .discard_internal(Some(internal::Error::Source(reason)));
            }
            return Err(reason);
        }
        Ok(cel::complete(
            &mut self.madam.words[0x28 / 4],
            self.madam.cel_next.is_none(),
        ))
    }

    pub(super) fn cel_over_budget(&mut self) -> Result<(), &'static str> {
        if self.madam.internal_scale.is_some() {
            self.madam.discard_internal(Some(internal::Error::Budget));
        }
        Err("cel list exceeds host budget")
    }

    fn cel_native_words(&mut self, modulo: u32, words: &mut Vec<u16>) -> Result<(), &'static str> {
        //! Authority: WO 94/10643, Table 1.6; madam.cel's paired address helper.
        let [x, y] = cel::clip(self.madam.words[0x134 / 4]);
        let width = usize::from(x) + 1;
        words.clear();
        words
            .try_reserve_exact(width * (usize::from(y) + 1))
            .map_err(|_| "internal background allocation failed")?;
        let base = self.madam.words[0x13c / 4];
        let big_endian = self.big_endian;
        for y in 0..=y {
            let first = frame_address(base, modulo, [0, i32::from(y)])?;
            let last = frame_address(base, modulo, [i32::from(x), i32::from(y)])?;
            // The paired word address advances by four bytes along each row.
            // The selected halfword's byte offset depends on the bus endian.
            let lane = if (first & 2 == 0) == big_endian { 0 } else { 2 };
            let start = first & !3;
            if start < memory::VRAM_ADDR && last >= memory::VRAM_ADDR {
                // A row can cross between separately fitted RAM windows.
                for address in (start..=(last & !3)).step_by(4) {
                    let word = self.cel_word(address)?;
                    words.push((word >> if first & 2 == 0 { 16 } else { 0 }) as u16);
                }
            } else {
                let row = self.cel_ram(start, width * 4)?;
                if big_endian {
                    words.extend(
                        row.chunks_exact(4)
                            .map(|p| u16::from_be_bytes([p[lane], p[lane + 1]])),
                    );
                } else {
                    words.extend(
                        row.chunks_exact(4)
                            .map(|p| u16::from_le_bytes([p[lane], p[lane + 1]])),
                    );
                }
            }
        }
        Ok(())
    }

    fn cel_seed_internal(&mut self, scale: usize) -> Result<(), internal::Error> {
        //! Authority: Brief 051; CLEAN-ROOM.md §6; WO 94/10643, Table 1.6.
        let [x, y] = cel::clip(self.madam.words[0x134 / 4]);
        let modulo =
            control_modulo(self.madam.words[0x130 / 4], true).map_err(internal::Error::Source)?;
        // The clip rectangle is a host surface domain, not an inferred video
        // mode. Overlapping/zero strides have no rectangular host mapping.
        if modulo <= u32::from(x) {
            return Err(internal::Error::Dimensions);
        }
        self.madam
            .internal_switch_to((self.madam.words[0x13c / 4], modulo));
        let mut background = std::mem::take(&mut self.madam.internal_native);
        let fetched = self.cel_native_words(modulo, &mut background);
        self.madam.internal_native = background;
        fetched.map_err(internal::Error::Source)?;
        self.madam.internal = Some(Surface::seed(
            self.madam.internal.take(),
            usize::from(x) + 1,
            usize::from(y) + 1,
            scale,
            &self.madam.internal_native,
        )?);
        self.madam.internal_target = Some((self.madam.words[0x13c / 4], modulo));
        Ok(())
    }

    fn cel_ram(&mut self, address: u32, len: usize) -> Result<&mut [u8], &'static str> {
        //! Authority: Opera Hardware Addresses, §2.0 (fitted RAM windows).
        // DMA bypasses the CPU ROM overlay; no MMIO reads or CPU aborts are
        // manufactured. Refuse unfitted/cross-window transfers before indexing.
        let (bytes, offset) = if address >= memory::VRAM_ADDR {
            (&mut self.vram, (address - memory::VRAM_ADDR) as usize)
        } else {
            (&mut self.dram, address as usize)
        };
        let end = offset.checked_add(len).ok_or("cel address overflow")?;
        bytes
            .get_mut(offset..end)
            .ok_or("cel access outside fitted RAM")
    }

    fn cel_word(&mut self, address: u32) -> Result<u32, &'static str> {
        //! Authority: WO 94/10643, Table 1.4 note 3 (word fetches); Opera
        //! Hardware Specification, section 3.18, p.92: the DMA address
        //! "stack is 22 bits wide. This allows for a 16 Megabyte word
        //! addressable range" - the engine has no low two address bits.
        let address = address & !3;
        let big_endian = self.big_endian;
        Ok(decode(
            self.cel_ram(address, 4)?.try_into().unwrap(),
            big_endian,
        ))
    }

    fn cel_one(&mut self, address: u32, pixels_left: &mut usize) -> Result<(), &'static str> {
        // Host instrumentation only: count the cel, and classify the refusal
        // by the inner path's own accounting (raster variants count
        // themselves; anything else is a host-side cel-pipeline refusal).
        self.madam.counters.cels += 1;
        self.madam.bus_hold_x9 += 44 * 9;
        let before = self.madam.counters.refusals.total();
        let result = self.cel_one_inner(address, pixels_left);
        if result.is_err() && self.madam.counters.refusals.total() == before {
            self.madam.counters.refusals.other += 1;
        }
        result
    }

    fn cel_one_inner(&mut self, address: u32, pixels_left: &mut usize) -> Result<(), &'static str> {
        //! Authority: WO 94/10643, Tables 1.0,1.1,1.4 notes 1,3,1.5–1.7;
        //! WO 94/10644, Fig.8 and Table 1.8 (sequential cel completion).
        let mut words = [0; 13];
        for (i, word) in words[..6].iter_mut().enumerate() {
            *word = self.cel_word(address + i as u32 * 4)?;
        }
        let flags = Flags(words[0]);
        let next = if flags.contains(Flags::LAST) {
            None
        } else {
            Some(resolve(Ccb::decode(&words).next_ptr, address + 4)?)
        };
        if flags.contains(Flags::SKIP) {
            self.madam.cel_next = next;
            return Ok(());
        }
        // Optional groups (LDSIZE=4, LDPRS=2, LDPPMP=1 words) are stored
        // contiguously after the 6 mandatory words; CCBPRE preambles follow
        // immediately after whichever groups are present (Opera Hardware
        // Specification, §3.6.2.1 pp.46–47).
        let mut cursor = address + 24;
        if flags.contains(Flags::LDSIZE) {
            for word in &mut words[6..10] {
                *word = self.cel_word(cursor)?;
                cursor += 4;
            }
        }
        if flags.contains(Flags::LDPRS) {
            for word in &mut words[10..12] {
                *word = self.cel_word(cursor)?;
                cursor += 4;
            }
        }
        if flags.contains(Flags::LDPPMP) {
            words[12] = self.cel_word(cursor)?;
            cursor += 4;
        }
        let ccb = Ccb::decode(&words);
        // SOURCEPTR names the primary source. REGCTL2 is independently used
        // only for selected CFBD/Source B below (WO 94/10644, p.95).
        let source = resolve(ccb.source_ptr, address + 8)?;
        let pre_address = if flags.contains(Flags::CCBPRE) {
            cursor
        } else {
            source
        };
        let pre0 = self.cel_word(pre_address)?;
        let pre1 = if flags.contains(Flags::PACKED) {
            None
        } else {
            Some(self.cel_word(pre_address + 4)?)
        };
        let preamble = Preamble::decode(flags, pre0, pre1).map_err(|_| "invalid cel preamble")?;
        if flags.contains(Flags::LDPIP) {
            let palette = resolve(ccb.palette_ptr, address + 12)?;
            let count = match preamble.bits_per_pixel {
                0..=2 => 4,
                4 => 8,
                _ => 16,
            };
            for i in 0..count {
                let word = self.cel_word(palette + i * 4)?;
                self.madam.write(0x180 + i * 4, word);
            }
        }
        let mut data = if flags.contains(Flags::CCBPRE) {
            source
        } else {
            source + if pre1.is_some() { 8 } else { 4 }
        };
        let mut rows = Vec::new();
        let mut samples_left = 1_048_576usize; // Host allocation budget per cel.
                                               // LRFORM pairs two vertically adjacent display lines in each memory
                                               // word. Decoded height includes both display rows; VCNT counts
                                               // fetched rows (Opera Hardware Specification, §§3.6.3.1,3.7.11).
        let paired = preamble.literal.is_some_and(|layout| layout.left_right);
        let source_rows = if paired {
            preamble.height.div_ceil(2)
        } else {
            preamble.height
        };
        for _ in 0..source_rows {
            let row_words = if let Some(layout) = preamble.literal {
                usize::from(layout.row_words)
            } else {
                let header = self.cel_word(data)?;
                if preamble.bits_per_pixel <= 6 {
                    (header >> 24) as usize + 2
                } else {
                    ((header >> 16) & 0x3ff) as usize + 2
                }
            };
            let needed = preamble.literal.map_or(row_words, |layout| {
                (usize::from(preamble.width)
                    * usize::from(preamble.bits_per_pixel)
                    * if layout.left_right { 2 } else { 1 })
                .div_ceil(32)
                .min(row_words)
            });
            let mut source_words = Vec::with_capacity(needed);
            for i in 0..needed {
                source_words.push(self.cel_word(data + i as u32 * 4)?);
            }
            let mut unpacked = pixel::unpack(
                Preamble {
                    height: if paired { 2 } else { 1 },
                    ..preamble
                },
                &source_words,
                samples_left,
            )
            .map_err(|_| "invalid, truncated or oversized cel source")?;
            for row in unpacked.drain(..) {
                samples_left = samples_left.saturating_sub(row.len());
                rows.push(row);
            }
            data = data
                .checked_add(row_words as u32 * 4)
                .ok_or("cel address overflow")?;
        }
        let inherited = self.madam.raster;
        let mut registers = inherited;
        let position = ccb
            .position
            .or(registers.position)
            .ok_or("uninitialized cel position")?;
        let clip = cel::clip(self.madam.words[0x134 / 4]);
        let mut error = None;
        // Feed one cel to the existing walker; the adapter fetches the real
        // next cel only AFTER writes finish, preserving aliasing and palette state.
        let mut single = ccb;
        single.flags.0 |= Flags::LAST;
        let mut paint = CelPaint {
            preamble,
            position,
            write_modulo: control_modulo(self.madam.words[0x130 / 4], true),
            source_only: ccb.pixel_control.or(inherited.pixel_control).map_or(
                [false; 2],
                |control| {
                    [control as u16, (control >> 16) as u16].map(|word| {
                        let half = ppmp::Half::decode(word);
                        !half.source_b && half.secondary_select != 2
                    })
                },
            ),
            shades: [None; 64],
        };
        // Host collection for the GPU renderer (brief 089). The walk runs at
        // span level either way; its expansion is the pixel walk bit for bit,
        // so software painting is unchanged. Spans are collected per cel with
        // the shading context the walker itself used.
        let tracing = self.madam.cel_trace.is_some();
        if tracing {
            let trace = self.madam.cel_trace.as_mut().expect("checked");
            if trace.cels.is_empty() && trace.spans.is_empty() {
                trace.palette = self.madam.palette;
            }
            trace
                .cels
                .push(crate::madam::trace::CelShading { position, preamble });
        }
        let cel_index = self
            .madam
            .cel_trace
            .as_ref()
            .map_or(0, |trace| trace.cels.len() as u32 - 1);
        let result = raster::walk_spans(
            Pointer::Absolute(address),
            &mut registers,
            clip,
            1,
            |_| {
                Ok(raster::Cel {
                    ccb: single,
                    rows: &rows,
                })
            },
            |request, end| {
                if let Some(trace) = &mut self.madam.cel_trace {
                    trace.spans.push(crate::madam::trace::Span {
                        x0: request.destination[0],
                        x1: end,
                        y: request.destination[1],
                        pin: request.sample.pin,
                        pixel_control: request.pixel_control,
                        flags: request.flags.0,
                        cel: cel_index,
                    });
                }
                if error.is_none() {
                    for x in request.destination[0]..end {
                        let mut at = request;
                        at.destination[0] = x;
                        error = self.cel_paint(at, &mut paint, pixels_left).err();
                        if error.is_some() {
                            break;
                        }
                    }
                }
            },
        );
        self.madam.raster = registers;
        self.madam.store_raster();
        result.map_err(|e| {
            let refusals = &mut self.madam.counters.refusals;
            match e {
                raster::Error::ParallelEngines => {
                    refusals.parallel_engines += 1;
                    "cel raster: dual engines (ACE) unsupported"
                }
                raster::Error::MunkeeOnly => {
                    refusals.munkee_only += 1;
                    "cel raster: MARIA path unsupported"
                }
                raster::Error::InvalidHeight => {
                    refusals.invalid_height += 1;
                    "cel raster: invalid height"
                }
                raster::Error::MissingRegisters => {
                    refusals.missing_registers += 1;
                    "cel raster: missing registers"
                }
                raster::Error::MissingCel => {
                    refusals.missing_cel += 1;
                    "cel raster: missing cel"
                }
                raster::Error::CelLimit => {
                    refusals.cel_limit += 1;
                    "cel raster: cel limit"
                }
                raster::Error::ArithmeticOverflow => {
                    refusals.arithmetic_overflow += 1;
                    "cel raster: arithmetic overflow"
                }
            }
        })?;
        if let Some(error) = error {
            return Err(error);
        }
        if let Some(mut surface) = self.madam.internal.take() {
            let target = control_modulo(self.madam.words[0x130 / 4], true)
                .map(|modulo| (self.madam.words[0x13c / 4], modulo));
            // Authority: host presentation only (CLEAN-ROOM.md section 6,
            // SCOPE.md two products); the documented machine is unchanged.
            // Only a Source B that reads the drawing buffer itself has a host
            // counterpart: another buffer's pixels are not in this surface.
            let reads_target = self.madam.words[0x138 / 4] == self.madam.words[0x13c / 4]
                && control_modulo(self.madam.words[0x130 / 4], false).ok()
                    == target.as_ref().ok().map(|&(_, modulo)| modulo);
            let clip = cel::clip(self.madam.words[0x134 / 4]);
            let rendered = if target.ok() != self.madam.internal_target
                || surface.width() / surface.scale() != usize::from(clip[0]) + 1
                || surface.height() / surface.scale() != usize::from(clip[1]) + 1
            {
                Err(internal::Error::Source(
                    "internal target changed; start a new list",
                ))
            } else {
                surface.render_spans(
                    raster::Cel {
                        ccb: single,
                        rows: &rows,
                    },
                    inherited,
                    |request, pixels| {
                        match self.cel_shade_cached(request, &mut paint, false, None) {
                            Ok(word) => {
                                if let Some(word) = word {
                                    pixels.fill(word);
                                }
                            }
                            // Source B is the buffer being drawn into, so at
                            // internal pitch it is the host surface itself:
                            // each pixel blends with what is there.
                            Err(SOURCE_B_AT_INTERNAL_PITCH) if reads_target => {
                                for (x, pixel) in (request.destination[0]..).zip(pixels.iter_mut())
                                {
                                    let at = raster::Request {
                                        destination: [x, request.destination[1]],
                                        ..request
                                    };
                                    if let Some(word) =
                                        self.cel_shade_cached(at, &mut paint, false, Some(*pixel))?
                                    {
                                        *pixel = word;
                                    }
                                }
                            }
                            Err(reason) => return Err(reason),
                        }
                        Ok(())
                    },
                )
            };
            match rendered {
                Ok(()) => self.madam.internal = Some(surface),
                Err(error) => self.madam.discard_internal(Some(error)),
            }
        }
        self.madam.cel_next = next;
        Ok(())
    }

    fn cel_paint(
        &mut self,
        request: raster::Request,
        paint: &mut CelPaint,
        pixels_left: &mut usize,
    ) -> Result<(), &'static str> {
        self.madam.counters.pixels += 1;
        self.madam.bus_hold_x9 += 25;
        *pixels_left = pixels_left
            .checked_sub(1)
            .ok_or("cel pixel host budget exhausted")?;
        if let Some(word) = self.cel_shade_cached(request, paint, true, None)? {
            self.write_cel_pixel(request.destination, word, paint.write_modulo?)?;
        }
        Ok(())
    }

    fn cel_shade_cached(
        &mut self,
        request: raster::Request,
        paint: &mut CelPaint,
        hardware: bool,
        secondary: Option<u16>,
    ) -> Result<Option<u16>, &'static str> {
        let pin = request.sample.pin;
        let slot = &mut paint.shades[usize::from((pin ^ (pin >> 6)) & 63)];
        Ok(match *slot {
            Some((key, word)) if key == pin => word,
            _ => {
                let pixel = pixel::decode(
                    request.sample,
                    paint.preamble,
                    request.flags,
                    &self.madam.palette,
                    pixel::padding(request.flags, paint.preamble.bits_per_pixel),
                )
                .map_err(|_| "invalid cel pixel")?;
                let source_only = pixel
                    .d
                    .is_some_and(|mode| paint.source_only[usize::from(mode)]);
                let word = self.cel_shade(
                    request,
                    paint.preamble,
                    paint.position,
                    pixel,
                    hardware,
                    secondary,
                )?;
                // CCB controls and palette stay fixed for this CEL. Native
                // feedback reads RAM at each destination. The enhanced shade
                // refuses feedback, or is handed it per pixel, so a result
                // computed with a host Source B is never cached.
                if source_only || (!hardware && secondary.is_none()) {
                    *slot = Some((pin, word));
                }
                word
            }
        })
    }

    fn write_cel_pixel(
        &mut self,
        destination: [i32; 2],
        word: u16,
        modulo: u32,
    ) -> Result<(), &'static str> {
        let address = frame_address(self.madam.words[0x13c / 4], modulo, destination)?;
        let big_endian = self.big_endian;
        let bytes = self.cel_ram(address & !3, 4)?;
        // LRFORM selects the high or low half of the logical word. Map that
        // half to its bytes in fitted RAM and keep the adjoining PEN intact.
        let half = address as usize & 2;
        let (offset, encoded) = if big_endian {
            (half, word.to_be_bytes())
        } else {
            (half ^ 2, word.to_le_bytes())
        };
        bytes[offset..offset + 2].copy_from_slice(&encoded);
        if let Some(surface) = &self.madam.internal {
            let width = surface.width() / surface.scale();
            let [x, y] = destination;
            if x >= 0 && (x as usize) < width && y >= 0 {
                if let Some(saved) = self
                    .madam
                    .internal_native
                    .get_mut(y as usize * width + x as usize)
                {
                    *saved = word;
                }
            }
        }
        Ok(())
    }

    fn cel_shade(
        &mut self,
        request: raster::Request,
        preamble: Preamble,
        position: [i32; 2],
        mut pixel: pixel::Pixel,
        hardware: bool,
        secondary: Option<u16>,
    ) -> Result<Option<u16>, &'static str> {
        //! Authority: WO 94/10643, Tables 1.1–1.4, claim 23;
        //! DMUX/CMUX, printed pp.33–34; Opera Hardware Specification,
        //! §§3.7.8.1,3.7.10,3.15.8 (subpositions).
        if pixel.transparent {
            return Ok(None);
        }
        let control = self.madam.words[0x110 / 4];
        // ASCALL (bit 26) ANDed with CCB.ASC enables super-clipping, which is
        // an early-termination optimization for polygons/lines/cels heading
        // deeper into non-renderable space (Opera Hardware Specification,
        // §3.6.3 pp.65–67; WO 94/10644, pp.52–54, 142). Simple clipping in
        // `raster::polygon` already suppresses every out-of-clip pixel with
        // identical framebuffer output.
        // DMUX overrides D before CMUX selects both the RAM inputs and math.
        let half = ppmp::select_half(&pixel, request.flags.d_mode(), request.pixel_control)
            .map_err(|_| "unsupported PPMP control")?;
        let needs_b = half.source_b || half.secondary_select == 2;
        if needs_b && !hardware && secondary.is_none() {
            // The hardware supplies B at its native pitch. No policy for
            // resampling feedback into the extra drawing is claimed here;
            // the caller supplies B from the host surface when it holds it.
            return Err(SOURCE_B_AT_INTERNAL_PITCH);
        }
        let raw_source = pixel.palette_word.unwrap_or(request.sample.pin);
        let mut subposition = if request.flags.contains(Flags::PIPPOS) {
            raw_source & 0x8001
        } else {
            ((position[1] as u16) & 0x8000) | (((position[0] as u16) >> 15) & 1)
        };
        if control & (1 << 27) != 0 && !preamble.literal.is_some_and(|layout| layout.no_swap) {
            subposition = ((subposition & 1) << 15) | (subposition >> 15);
        }
        if let Color::Rgb555(word) = pixel.color {
            let bit = if let Some(layout) = preamble.literal {
                layout.blue_lsb_bit
            } else {
                blue_lsb_source(control >> 20)
            };
            pixel.color = Color::Rgb555(blue_lsb(word, bit));
        }
        if needs_b {
            let word = match secondary {
                Some(word) => word,
                None => {
                    let address = frame_address(
                        self.madam.words[0x138 / 4],
                        control_modulo(self.madam.words[0x130 / 4], false)?,
                        request.destination,
                    )?;
                    let big_endian = self.big_endian;
                    let word = decode(
                        self.cel_ram(address & !3, 4)?.try_into().unwrap(),
                        big_endian,
                    );
                    (word >> if address & 2 == 0 { 16 } else { 0 }) as u16
                }
            };
            if control & (1 << 24) != 0 {
                subposition = word & 0x8001;
            }
            pixel.secondary = Some(blue_lsb(word, blue_lsb_source(control >> 22)));
        }
        let output = ppmp::process_with_blue_lsb(
            &pixel,
            request.flags,
            request.pixel_control,
            (control >> 28) & 3 == 2,
        )
        .map_err(|_| "unsupported PPMP control")?;
        let ppmp::Value::Rgb555(mut word) = output.value else {
            return Err("LINEAR8 framebuffer mapping is unresolved");
        };
        word |= match control >> 30 {
            0 => 0,
            1 => 0x8000,
            3 => subposition & 0x8000,
            _ => return Err("reserved B15POS selection"),
        };
        word = (word & !1)
            | match (control >> 28) & 3 {
                0 => 0,
                1 => 1,
                2 => word & 1,
                _ => subposition & 1,
            };
        Ok((!output.transparent).then_some(word))
    }
}

fn blue_lsb(word: u16, bit: Option<u8>) -> u16 {
    //! Authority: WO 94/10643, Tables 1.4,1.6 (blue input LSB selectors).
    (word & !1) | bit.map_or(0, |bit| (word >> bit) & 1)
}

#[cfg(test)]
mod tests {
    //! Authority: Opera Hardware Addresses, §2.1 pp.11–14,17;
    //! WO 94/10643, Tables 1.0–1.7, claim 23; Opera Hardware Specification,
    //! §§3.5–3.5.3,3.6.4,3.7.8.1. Synthetic CCBs, independent expected pixels.
    use super::*;
    use crate::{
        clio::Revision,
        enhance::resolution::DisplayControl,
        machine::{Device, Machine},
        madam::frame::{Framebuffer, PixelFormat},
        memory::{Devices, MemoryMap},
        profile::Profile,
    };

    const CCB: u32 = 0x0020_1000;
    const SOURCE: u32 = 0x0020_2000;
    const READ: u32 = 0x0020_3000;
    const FRAME: u32 = 0x0020_4000;

    fn put(machine: &mut Machine, address: u32, word: u32) {
        //! Authority: ARM60 DS3553, §4.7.3; machine Device bus interface.
        machine.write(
            address,
            &crate::machine::encode(word, machine.cpu.configuration.big_endian),
        );
    }

    fn get(machine: &mut Machine, address: u32) -> u32 {
        //! Authority: ARM60 DS3553, §4.7.3; machine Device bus interface.
        let bytes = machine.read(address, 4).try_into().unwrap();
        decode(bytes, machine.cpu.configuration.big_endian)
    }

    fn reg(machine: &mut Machine, offset: u32, word: u32) {
        //! Authority: Opera Hardware Addresses, §2.1 (MADAM register aperture).
        put(machine, memory::MADAM_ADDR + offset, word);
    }

    fn fixture(big_endian: bool, profile: Profile) -> Machine {
        //! Authority: WO 94/10643, Tables 1.0–1.2,1.6; Hardware Addresses, §2.1.
        let mut m = Machine::new(profile, Revision::Red, 0x0102_0000, MemoryMap::default());
        m.cpu.configuration.big_endian = big_endian;
        put(&mut m, 0, 0xe1a0_0000); // Remove ROM overlay through a real RAM write.
                                     // One source pixel in each of two rows, identity transform and PPMP.
        let flags = Flags::LAST
            | Flags::NPABS
            | Flags::SPABS
            | Flags::PPABS
            | Flags::LDSIZE
            | Flags::LDPRS
            | Flags::LDPPMP
            | Flags::CCBPRE
            | Flags::YOXY
            | Flags::ACW
            | Flags::ACCW
            | Flags::NOBLK;
        for (i, word) in [
            flags,
            0,
            SOURCE,
            0,
            0,
            0,
            1 << 20,
            0,
            0,
            1 << 16,
            0,
            0,
            0x1f00_1f00,
            0x56,
            0x1000,
        ]
        .into_iter()
        .enumerate()
        {
            put(&mut m, CCB + i as u32 * 4, word);
        }
        put(&mut m, SOURCE, 0x2000_0000); // Red 8.
        put(&mut m, SOURCE + 8, 0x3000_0000); // Red 12.
        reg(&mut m, 0x110, 0x2000_0000); // B0 from PPMP.
        reg(&mut m, 0x130, 0x1414); // Independent read/write modulo 320.
        reg(&mut m, 0x134, 0x00ef_013f);
        reg(&mut m, 0x138, READ);
        reg(&mut m, 0x13c, FRAME);
        reg(&mut m, 0x5a4, CCB);
        m
    }

    #[test]
    fn a_render_keeps_the_cpu_off_the_bus_for_its_documented_time() {
        //! Authority: Opera Hardware Specification, section 3.5 (9 million
        //! rendered pixels per second; the CPU gets no cycles during a
        //! render) and performance notes (44 ticks per CCB).
        use crate::arm60::{self, Bus};
        for profile in [Profile::Original, Profile::Optimised] {
            let mut m = fixture(true, profile);
            reg(&mut m, 0x100, 1);
            // One cel of two pixels: 44 ticks and 2 * 25/9.
            assert_eq!(m.board.chips.madam.bus_hold_x9, 44 * 9 + 2 * 25);
            let before = m.cycles();
            let reply = m.board.access(arm60::Access {
                address: 0x104,
                width: arm60::Width::Word,
                operation: arm60::Operation::Read,
                cycle: arm60::Cycle::Sequential,
                privileged: true,
                locked: false,
                suppress_write: false,
            });
            // 49 whole ticks held after the two-tick read: 24 cycles, one
            // tick and 5/9 carried.
            assert_eq!(reply.wait_cycles, 24);
            assert_eq!(m.cycles(), before + 25);
            assert_eq!(m.board.chips.madam.bus_hold_x9, 5);
        }
    }

    #[test]
    fn an_interrupt_pauses_the_engine_at_the_end_of_a_cel() {
        //! Authority: Opera Hardware Specification, section 3.5 (an
        //! interrupt holds PAUSE set; the engine pauses cleanly at the end
        //! of the current cel; SPRCNTU continues) and section 3.6.4.
        use crate::arm60::{self, Bus};
        const SECOND: u32 = 0x0020_1100;
        const STATUS: usize = 0x28 / 4;
        let write = |offset| arm60::Access {
            address: memory::MADAM_ADDR + offset,
            width: arm60::Width::Word,
            operation: arm60::Operation::Write(1),
            cycle: arm60::Cycle::NonSequential,
            privileged: true,
            locked: false,
            suppress_write: false,
        };
        for interrupt in [false, true] {
            let mut m = fixture(true, Profile::Original);
            // A second copy of the cel, linked after the first.
            for i in 0..15 {
                let word = get(&mut m, CCB + i * 4);
                put(&mut m, SECOND + i * 4, word);
            }
            let first = get(&mut m, CCB) & !Flags::LAST;
            put(&mut m, CCB, first);
            put(&mut m, CCB + 4, SECOND);
            if interrupt {
                m.board.chips.clio.write(0x0340_0048, 1 << 10);
                m.board.chips.clio.raise_interrupt(0, 1 << 10);
                assert!(m.board.chips.clio.interrupt_requested());
            }
            m.board.access(write(0x100));
            let status = m.board.chips.madam.words[STATUS];
            if interrupt {
                // On, paused, with the first cel done and the second waiting.
                assert_eq!(status & 0x70, 0x70);
                assert_eq!(m.board.chips.madam.cel_next, Some(SECOND));
                assert_eq!(m.board.chips.madam.counters.cels, 1);
                // The interrupt serviced, SPRCNTU finishes the list.
                m.board.chips.clio.write(0x0340_0044, 1 << 10);
                assert!(!m.board.chips.clio.interrupt_requested());
                m.board.access(write(0x108));
            }
            let status = m.board.chips.madam.words[STATUS];
            assert_eq!(status & 0x30, 0, "off and not paused");
            assert_eq!(m.board.chips.madam.counters.cels, 2);
            assert_eq!(m.board.chips.madam.cel_next, None);
        }
    }

    #[test]
    fn repeated_pins_preserve_each_feedback_destination() {
        let mut m = fixture(true, Profile::Original);
        put(&mut m, CCB + 48, 0x9f00_1f00); // D=0 copies, D=1 reads CFBD.
        put(&mut m, CCB + 52, 0x16); // One literal 16-bit row.
        put(&mut m, CCB + 56, 0x1003);
        put(&mut m, SOURCE, 0x2000_2000);
        put(&mut m, SOURCE + 4, 0xa000_a000);
        put(&mut m, READ + 8, 0x3000_0000);
        put(&mut m, READ + 12, 0x5000_0000);
        reg(&mut m, 0x100, 1);
        assert_eq!(
            [0, 4, 8, 12].map(|x| get(&mut m, FRAME + x) >> 16),
            [0x2000, 0x2000, 0x3000, 0x5000]
        );
    }

    #[test]
    fn bit_five_supplies_blue_lsb_from_the_selected_cel_or_framebuffer() {
        for (from_frame, expected) in [(false, 0x1021), (true, 0x2040)] {
            let mut m = fixture(true, Profile::Original);
            let flags = get(&mut m, CCB) | Flags::PACKED;
            put(&mut m, CCB, flags);
            put(&mut m, CCB + 52, 0x16); // One linear 16-bit row.
            put(&mut m, SOURCE, 0x0000_4010); // One literal 0x1020, then EOL.
            put(&mut m, SOURCE + 4, 0x2000_0000);
            put(&mut m, READ, 0x2041_0000);
            if from_frame {
                put(&mut m, CCB + 48, 0x9f00_9f00);
            }
            reg(&mut m, 0x110, 0x20f0_0000); // Both selectors 3, B0 from PPMP.
            reg(&mut m, 0x100, 1);
            assert_eq!(get(&mut m, FRAME) >> 16, expected);
        }
    }

    #[test]
    fn zero_palette_colour_preserves_the_underlying_framebuffer() {
        for profile in [Profile::Original, Profile::Optimised] {
            let mut m = fixture(true, profile);
            let flags = get(&mut m, CCB) | Flags::LDPIP;
            put(&mut m, CCB, flags);
            put(&mut m, CCB + 12, SOURCE + 0x100);
            put(&mut m, CCB + 52, 4); // One row of coded six-bit PINs.
            put(&mut m, CCB + 56, 0x1001); // Two columns.
            put(&mut m, SOURCE, 31 << 26); // PIN 31 then PIN 0.
            put(&mut m, SOURCE + 0x100, 0x7c00_0000); // Index 0 = red.
            put(&mut m, SOURCE + 0x100 + 60, 0x0000_8000); // 31 = black with bit 15 set.
            put(&mut m, FRAME, 0x03e0_abcd);
            reg(&mut m, 0x100, 0);
            assert_eq!(get(&mut m, FRAME), 0x03e0_abcd);
            assert_eq!(get(&mut m, FRAME + 4), 0x7c00_0000);
            put(&mut m, CCB, flags | Flags::BGND);
            reg(&mut m, 0x100, 0);
            assert_eq!(get(&mut m, FRAME), 0x0000_abcd);
        }
    }

    #[test]
    fn internal_pitch_preserves_hardware_and_profile_switching() {
        //! Authority: Brief 051; WO 94/10644, §3 Eq.2;
        //! WO 94/10643, Tables 1.2,1.6; CLEAN-ROOM.md §6.
        for big_endian in [false, true] {
            let mut machines = [
                fixture(big_endian, Profile::Original),
                fixture(big_endian, Profile::Optimised),
            ];
            for m in &mut machines {
                put(m, CCB + 24, 1 << 19); // Four half-width texels.
                put(m, CCB + 52, 0x16); // One literal RGB555 row.
                put(m, CCB + 56, 0x1003);
                put(m, SOURCE, 0x7c00_03e0);
                put(m, SOURCE + 4, 0x001f_4210);
                reg(m, 0x134, 1); // Two logical columns by one row.
                reg(m, 0x100, 0);
                assert_eq!(m.stopped(), None);
            }
            let [original, optimised] = &mut machines;
            assert!(original.internal_cel_frame().unwrap().is_none());
            let surface = optimised.internal_cel_frame().unwrap().unwrap();
            assert_eq!((surface.width(), surface.height()), (4, 2));
            assert_eq!(
                surface.pixels(),
                &[0x7c00, 0x03e0, 0x001f, 0x4210, 0x7c00, 0x03e0, 0x001f, 0x4210]
            );
            assert_eq!(get(original, FRAME), 0x03e0_0000);
            assert_eq!(get(original, FRAME + 4), 0x4210_0000);
            assert_eq!(get(optimised, FRAME), 0x03e0_0000);
            assert_eq!(get(optimised, FRAME + 4), 0x4210_0000);
            assert_eq!(original.board.chips.dram, optimised.board.chips.dram);
            assert_eq!(original.board.chips.vram, optimised.board.chips.vram);
            assert_eq!(
                original.board.chips.madam.words,
                optimised.board.chips.madam.words
            );
            assert_eq!(
                original.board.chips.madam.raster,
                optimised.board.chips.madam.raster
            );
            assert_eq!(original.board.cycles, optimised.board.cycles);
            // Repeated selection is common in the host loop; keep its surface.
            optimised.set_profile(Profile::Optimised);
            assert!(optimised.internal_cel_frame().unwrap().is_some());
            optimised.set_profile(Profile::Original);
            assert!(optimised.internal_cel_frame().unwrap().is_none());
            optimised.set_internal_scale(3).unwrap();
            reg(optimised, 0x100, 0);
            assert!(optimised.internal_cel_frame().unwrap().is_none());
            optimised.set_profile(Profile::Optimised);
            optimised.set_internal_scale(3).unwrap();
            reg(optimised, 0x100, 0);
            assert_eq!(optimised.internal_cel_frame().unwrap().unwrap().width(), 6);
            optimised.set_internal_scale(1).unwrap();
            reg(optimised, 0x100, 0);
            assert!(optimised.internal_cel_frame().unwrap().is_none());
            assert_eq!(get(optimised, FRAME), get(original, FRAME));
            assert_eq!(get(optimised, FRAME + 4), get(original, FRAME + 4));
            optimised.reset();
            assert!(optimised.internal_cel_frame().unwrap().is_none());
        }
    }

    #[test]
    fn internal_background_reseeds_both_pixel_lanes() {
        for big_endian in [false, true] {
            let mut m = fixture(big_endian, Profile::Optimised);
            put(&mut m, CCB, Flags::LAST | Flags::SKIP);
            reg(&mut m, 0x134, 0x0001_0001);
            reg(&mut m, 0x13c, FRAME + 2);
            for seed in [1u16, 9] {
                put(&mut m, FRAME, u32::from(seed));
                put(&mut m, FRAME + 4, u32::from(seed + 1));
                put(&mut m, FRAME + 320 * 4, u32::from(seed + 2) << 16);
                put(&mut m, FRAME + 320 * 4 + 4, u32::from(seed + 3) << 16);
                reg(&mut m, 0x100, 0);
                let surface = m.internal_cel_frame().unwrap().unwrap();
                let top = [seed, seed, seed + 1, seed + 1];
                let bottom = [seed + 2, seed + 2, seed + 3, seed + 3];
                assert_eq!(surface.pixels(), [top, top, bottom, bottom].concat());
            }
        }
    }

    #[test]
    fn maria_cel_is_painted_at_internal_pitch() {
        //! Authority: Opera Hardware Specification §3.6.2 p.45 (MARIA: only
        //! Munkee's zero- and one-pixel cases paint); Brief 051; CLEAN-ROOM.md §6.
        //! Authority: host presentation only (CLEAN-ROOM.md section 6, SCOPE.md
        //! two products); the documented machine is unchanged.
        // A one-pixel texel is a Munkee one-pixel case at native pitch. At 2x
        // it covers four host pixels, which must not make the extra pass
        // drop it: the host image would then lack everything MARIA draws.
        for scale in [2, 3, 4] {
            let mut m = fixture(true, Profile::Optimised);
            m.set_internal_scale(scale).unwrap();
            let flags = get(&mut m, CCB) | Flags::MARIA;
            put(&mut m, CCB, flags);
            reg(&mut m, 0x134, 0x0001_0001);
            reg(&mut m, 0x100, 0);
            assert_eq!(m.stopped(), None);
            let native = (get(&mut m, FRAME) >> 16) as u16;
            assert_ne!(native, 0, "the hardware pass paints the texel");
            let surface = m.internal_cel_frame().unwrap().unwrap();
            for dy in 0..scale {
                for dx in 0..scale {
                    assert_eq!(
                        surface.pixels()[dy * surface.width() + dx],
                        native,
                        "scale {scale} at ({dx}, {dy})"
                    );
                }
            }
        }
    }

    #[test]
    fn a_title_flipping_buffers_keeps_each_buffers_host_surface() {
        //! Authority: host presentation only (CLEAN-ROOM.md section 6, SCOPE.md
        //! two products); the documented machine is unchanged.
        // The drawing buffer's surface is replaced at each list; the buffer on
        // display keeps its own until the title draws into it again.
        const OTHER: u32 = FRAME + 0x2_0000;
        let mut m = fixture(true, Profile::Optimised);
        reg(&mut m, 0x134, 0x0001_0001);
        reg(&mut m, 0x100, 0);
        assert_eq!(m.board.chips.madam.internal_views().count(), 1);
        reg(&mut m, 0x13c, OTHER);
        reg(&mut m, 0x100, 0);
        let madam = &m.board.chips.madam;
        assert_eq!(madam.internal_views().count(), 2);
        let targets: Vec<_> = madam.internal_views().map(|view| view.target).collect();
        assert_eq!(targets, [(OTHER, 320), (FRAME, 320)]);
        // Back to the first buffer: its surface returns, none is added.
        reg(&mut m, 0x13c, FRAME);
        reg(&mut m, 0x100, 0);
        let madam = &m.board.chips.madam;
        let targets: Vec<_> = madam.internal_views().map(|view| view.target).collect();
        assert_eq!(targets, [(FRAME, 320), (OTHER, 320)]);
        // Neither survives a change of profile.
        m.set_profile(Profile::Original);
        assert!(!m.board.chips.madam.has_internal());
        assert_eq!(m.board.chips.madam.internal_views().count(), 0);
    }

    #[test]
    fn switching_profile_or_scale_leaves_no_host_state_behind() {
        //! Authority: host presentation only (CLEAN-ROOM.md section 6, SCOPE.md
        //! two products); the documented machine is unchanged.
        // The exact path after any switch must be the exact path of a machine
        // that was never enhanced: same RAM, same registers, same cycles.
        const OTHER: u32 = FRAME + 0x2_0000;
        let draw = |m: &mut Machine| {
            reg(m, 0x134, 0x0001_0001);
            reg(m, 0x13c, FRAME);
            reg(m, 0x100, 0);
            reg(m, 0x13c, OTHER);
            reg(m, 0x100, 0);
        };
        for scale in [2, 4] {
            // Original to Optimised and back.
            let mut m = fixture(true, Profile::Original);
            m.set_profile(Profile::Optimised);
            m.set_internal_scale(scale).unwrap();
            draw(&mut m);
            assert!(m.board.chips.madam.has_internal());
            assert_eq!(m.internal_cel_frame().unwrap().unwrap().scale(), scale);
            m.set_profile(Profile::Original);
            m.set_internal_scale(1).unwrap();
            assert!(!m.board.chips.madam.has_internal());
            assert!(m.internal_cel_frame().unwrap().is_none());
            assert_eq!(m.board.chips.madam.internal_scale, None);
            // The next lists are the exact path's.
            let mut witness = fixture(true, Profile::Original);
            draw(&mut witness);
            draw(&mut m);
            draw(&mut witness);
            assert!(!m.board.chips.madam.has_internal());
            assert_eq!(m.board.chips.vram, witness.board.chips.vram);
            assert_eq!(m.board.chips.dram, witness.board.chips.dram);
            assert_eq!(m.board.chips.madam.words, witness.board.chips.madam.words);
            // Optimised at one scale to Optimised at another to Native.
            let mut m = fixture(true, Profile::Optimised);
            m.set_internal_scale(scale).unwrap();
            draw(&mut m);
            m.set_internal_scale(scale + 1).unwrap();
            assert!(!m.board.chips.madam.has_internal());
            draw(&mut m);
            assert_eq!(m.internal_cel_frame().unwrap().unwrap().scale(), scale + 1);
            m.set_internal_scale(1).unwrap();
            assert!(!m.board.chips.madam.has_internal());
            draw(&mut m);
            assert!(!m.board.chips.madam.has_internal());
            assert!(m.internal_cel_frame().unwrap().is_none());
        }
    }

    #[test]
    fn source_b_from_the_drawing_buffer_is_the_host_surface() {
        //! Authority: WO 94/10643, Table 1.2 (native Source B); Brief 051.
        //! Authority: host presentation only (CLEAN-ROOM.md section 6, SCOPE.md
        //! two products); the documented machine is unchanged.
        // The cel copies Source B. Reading and writing the same buffer, B at
        // internal pitch is what the host surface already holds there, so the
        // extra pass is not refused and leaves that detail in place.
        let mut m = fixture(false, Profile::Optimised);
        put(&mut m, READ, 0x7c00_03e0);
        put(&mut m, CCB + 48, 0x9f00_9f00);
        reg(&mut m, 0x138, FRAME);
        reg(&mut m, 0x134, 0x0001_0001);
        put(&mut m, FRAME, 0x1234_5678);
        reg(&mut m, 0x100, 0);
        assert_eq!(m.stopped(), None);
        assert_eq!(get(&mut m, FRAME), 0x1234_5678);
        let surface = m.internal_cel_frame().unwrap().unwrap();
        // Each native pixel is four host pixels, all the copied word.
        let width = surface.width();
        let block = [0, 1, width, width + 1].map(|at| surface.pixels()[at]);
        assert_eq!(block, [block[0]; 4]);
        assert_ne!(block[0], 0);
    }

    #[test]
    fn lrform_pairs_split_into_vertical_frame_words() {
        //! Authority: Opera Hardware Specification, §3.7.11 (LRFORM splits
        //! each memory word's vertically adjacent pair into both FIFOs, the
        //! corner engines horizontally locked) and §3.9 (two corner engines,
        //! two consecutive scan lines, left/right VRAM halves); WO 94/10643,
        //! Table 1.6. A straight copy of frame-buffer-format source data
        //! reproduces it verbatim in the destination's paired words.
        for (big_endian, profile) in [
            (false, Profile::Original),
            (true, Profile::Original),
            (false, Profile::Optimised),
            (true, Profile::Optimised),
        ] {
            let mut m = fixture(big_endian, profile);
            // Two pixels wide, two display lines high, LRFORM set: one source
            // row of two words carries both lines. PRE0 VCNT is zero (one
            // fetch row); PRE1 WOFFSET zero strides two words, TLLSB takes IPN[0]
            // so the literal blue LSB survives, and TLHPCNT one.
            put(&mut m, CCB + 52, 0x16);
            put(&mut m, CCB + 56, 0x1801);
            put(&mut m, SOURCE, 0x7c00_03e0);
            put(&mut m, SOURCE + 4, 0x001f_4210);
            reg(&mut m, 0x100, 0);
            assert_eq!(m.stopped(), None);
            // Line zero's pixels land in the left halves and line one's in
            // the right halves of the same paired memory words.
            assert_eq!(get(&mut m, FRAME), 0x7c00_03e0);
            assert_eq!(get(&mut m, FRAME + 4), 0x001f_4210);
        }
    }

    #[test]
    fn internal_refusals_leave_hardware_source_b_unchanged() {
        //! Authority: WO 94/10643, Table 1.2 (native Source B); Brief 051.
        let mut machines = [
            fixture(false, Profile::Original),
            fixture(false, Profile::Optimised),
        ];
        for m in &mut machines {
            put(m, READ, 0x7c00_03e0);
            put(m, CCB + 48, 0x9f00_9f00); // Select native CFBD as primary.
            reg(m, 0x100, 0);
            assert_eq!(m.stopped(), None);
        }
        let [original, optimised] = &mut machines;
        assert_eq!(get(original, FRAME), 0x7c00_03e0);
        assert_eq!(
            optimised.internal_cel_frame(),
            Err(internal::Error::Source(
                "Source B at internal pitch is unsupported"
            ))
        );
        assert_eq!(original.board.chips.vram, optimised.board.chips.vram);
        assert_eq!(
            original.board.chips.madam.words,
            optimised.board.chips.madam.words
        );
        // Engine-level unsupported input invalidates any old host image too.
        put(optimised, CCB + 52, 0x10); // Reserved BPP code zero.
        optimised
            .board
            .chips
            .write(memory::Device::Madam, 0x100, memory::Width::Word, 0);
        assert_eq!(
            optimised.internal_cel_frame(),
            Err(internal::Error::Source("invalid cel preamble"))
        );
    }

    #[test]
    fn cpu_registers_reach_ppmp_and_paired_framebuffer() {
        //! Authority: Hardware Addresses, §2.1 pp.11–14,17; WO 94/10643,
        //! Tables 1.2,1.6; ARM60 DS3553, §4.7 (STR/LDR).
        for profile in [Profile::Original, Profile::Optimised] {
            for big_endian in [false, true] {
                let mut m = fixture(big_endian, profile);
                put(&mut m, CCB + 56, 0x1001); // Two columns, two rows.
                put(&mut m, SOURCE, 0x7c00_83e0); // Second pixel D=1.
                put(&mut m, SOURCE + 8, 0x001f_4210);
                put(&mut m, CCB + 48, 0x0f00_1f00); // D=0 identity; D=1 half scale.
                put(&mut m, FRAME, 0xaaaa_bbbb);
                put(&mut m, FRAME + 4, 0xcccc_dddd);
                put(&mut m, FRAME + 8, 0x5555_6666); // Outside the source extent.
                                                     // STR first CCB; STR start (word is ignored); LDR status.
                for (i, instruction) in [0xe581_05a4, 0xe581_2100, 0xe591_3028]
                    .into_iter()
                    .enumerate()
                {
                    put(&mut m, i as u32 * 4, instruction);
                }
                m.cpu.set_register(0, CCB);
                m.cpu.set_register(1, memory::MADAM_ADDR);
                m.cpu.set_register(2, u32::MAX);
                let frame =
                    Framebuffer::new(DisplayControl::VdlDma(0), 2, PixelFormat::Rgb555, 0).unwrap();
                let addresses = (0..2)
                    .flat_map(|y| {
                        (0..320).map(move |x| {
                            FRAME + x * 4 + if big_endian { y * 2 } else { (1 - y) * 2 }
                        })
                    })
                    .collect();
                m.attach_scanout(frame, addresses, std::num::NonZeroU32::new(1).unwrap())
                    .unwrap();
                for _ in 0..3 {
                    assert!(m.step().unwrap().stopped.is_none());
                }
                assert_eq!(m.stopped(), None);
                assert_eq!(m.cpu.register(3) & 0xf0, 0x40);
                assert_eq!(get(&mut m, memory::MADAM_ADDR + 0x5a4), CCB);
                assert_eq!(get(&mut m, memory::MADAM_ADDR + 0x120), 0x0f00_1f00);
                assert_eq!(get(&mut m, memory::MADAM_ADDR + 0x28) & 0xf0, 0x40);
                // First/even row occupies bits 31:16; next/odd row bits 15:0.
                assert_eq!(get(&mut m, FRAME), 0x7c00_001f);
                assert_eq!(get(&mut m, FRAME + 4), 0x01e0_4210);
                assert_eq!(get(&mut m, FRAME + 8), 0x5555_6666);
                let picture = m.scanout().unwrap().frame().picture();
                assert_eq!(&picture.pixels[..2], &[0x7c00, 0x01e0]);
                assert_eq!(&picture.pixels[320..322], &[0x001f, 0x4210]);
                assert_eq!(get(&mut m, memory::MADAM_ADDR + 0x144), 2 << 16);
                // All eight CEL Control/Data latches retain only bus bits 23:2.
                for offset in (0x5a0..=0x5bc).step_by(4) {
                    reg(&mut m, offset, 0xab12_3457);
                    assert_eq!(get(&mut m, memory::MADAM_ADDR + offset), 0x0012_3454);
                }
                reg(&mut m, 0x180, 0x8123_4567);
                reg(&mut m, 0x1bc, 0xcdef_7654);
                for (offset, value) in [
                    (0x180, 0x8123),
                    (0x184, 0x4567),
                    (0x1f8, 0xcdef),
                    (0x1fc, 0x7654),
                ] {
                    assert_eq!(get(&mut m, memory::MADAM_ADDR + offset), value);
                }
            }
        }
    }

    #[test]
    fn framebuffer_blending_uses_read_base_modulo_and_post_divide() {
        //! Authority: WO 94/10643, Table 1.2, claim 23; Hardware Addresses,
        //! §2.1 pp.12–13 (independent bases/modulos); vertical pairing, Table 1.6.
        let mut m = fixture(false, Profile::Original);
        put(&mut m, CCB + 52, 0x96); // Three rows.
        put(&mut m, SOURCE + 16, 0x4000_0000); // Red 16.
                                               // Read modulo 64, write modulo 320: third row exercises both strides.
        reg(&mut m, 0x130, 0x1410);
        put(&mut m, READ, 0x3000_2000); // Red 12,8.
        put(&mut m, READ + 64 * 4, 0x6000_0000); // Red 24 at row 2.
        put(&mut m, FRAME + 320 * 4, 0xaaaa_5555);
        put(&mut m, CCB + 48, 0x1f81_1f81); // (Source + cFB) / 2.
        reg(&mut m, 0x100, 0);
        assert_eq!(get(&mut m, FRAME), 0x2800_2800); // Red 10,10.
        assert_eq!(get(&mut m, FRAME + 320 * 4), 0x5000_5555); // Red 20; preserve other half.
        put(&mut m, CCB + 48, 0x9f00_9f00); // Primary source B, identity.
        reg(&mut m, 0x100, 0);
        assert_eq!(get(&mut m, FRAME), 0x3000_2000);
        assert_eq!(get(&mut m, FRAME + 320 * 4), 0x6000_5555);
        // A base pointing to the odd line starts in the lower word half.
        reg(&mut m, 0x13c, FRAME + 2);
        put(&mut m, CCB + 48, 0x1f00_1f00);
        reg(&mut m, 0x100, 0);
        assert_eq!(get(&mut m, FRAME), 0x3000_2000);
        assert_eq!(get(&mut m, FRAME + 320 * 4), 0x3000_4000);
        assert_eq!(m.stopped(), None);
    }

    fn paint_with_source_d(
        machine: &mut Machine,
        source_d: bool,
        dover: u32,
        pixel_control: u32,
    ) -> Result<(), &'static str> {
        //! Authority: WO 94/10643, Table 1.1 DOVER, Table 1.6 LINEAR16;
        //! DMUX/CMUX, printed pp.33–34. Feed IPS D independently of DMUX.
        let flags = Flags(Flags::NOBLK | dover);
        let preamble = Preamble::decode(flags, 0x16, Some(0x1000)).unwrap();
        let request = raster::Request {
            cel: Pointer::Absolute(CCB),
            source: [0, 0],
            destination: [0, 0],
            sample: pixel::Sample {
                pin: 0x2000 | if source_d { 0x8000 } else { 0 },
                transparent: false,
            },
            flags,
            pixel_control,
        };
        // Decode without DOVER so the adapter must apply the forced CMUX
        // selection itself, independently of the decoder's early override.
        let pixel =
            pixel::decode(request.sample, preamble, Flags(Flags::NOBLK), &[0; 32], 0).unwrap();
        assert_eq!(pixel.d, Some(source_d));
        let chips = &mut machine.board.chips;
        if let Some(word) = chips.cel_shade(request, preamble, [0, 0], pixel, true, None)? {
            chips.write_cel_pixel(
                request.destination,
                word,
                control_modulo(chips.madam.words[0x130 / 4], true)?,
            )?;
        }
        Ok(())
    }

    #[test]
    fn forced_halves_fetch_selected_source_b() {
        //! Authority: WO 94/10643, Tables 1.1–1.2; DMUX/CMUX, printed
        //! pp.33–34: Opera §3.6.2 maps DOVER 10 to low, 11 to high, regardless of source D.
        for (dover, source_d, control, expected) in [
            (0x100, true, 0x1f00_9f00, 0x3000_5555),  // Primary B, lower.
            (0x180, false, 0x9f00_1f00, 0x3000_5555), // Primary B, upper.
            (0x100, true, 0x1f00_1f80, 0x5000_5555),  // A+B, lower.
            (0x180, false, 0x1f80_1f00, 0x5000_5555), // A+B, upper.
        ] {
            let mut m = fixture(false, Profile::Original);
            put(&mut m, READ, 0x3000_7777); // Red 12, source A is red 8.
            put(&mut m, FRAME, 0xaaaa_5555);
            assert_eq!(
                paint_with_source_d(&mut m, source_d, dover, control),
                Ok(())
            );
            assert_eq!(get(&mut m, FRAME), expected);
            assert_eq!(get(&mut m, READ), 0x3000_7777);
        }
    }

    #[test]
    fn forced_halves_skip_unused_source_b_with_invalid_read_base() {
        //! Authority: WO 94/10643, Tables 1.1–1.2; DMUX/CMUX, printed
        //! pp.33–34. Only the selected control half can require cFB data.
        for (dover, source_d, control) in [
            (0x100, true, 0x9f00_1f00),  // Ignore upper primary B.
            (0x180, false, 0x1f00_9f00), // Ignore lower primary B.
            (0x100, true, 0x1f80_1f00),  // Ignore upper secondary B.
            (0x180, false, 0x1f00_1f80), // Ignore lower secondary B.
        ] {
            let mut m = fixture(false, Profile::Original);
            reg(&mut m, 0x138, 0x00ff_fffc); // Outside fitted framebuffer RAM.
            put(&mut m, FRAME, 0xaaaa_5555);
            assert_eq!(
                paint_with_source_d(&mut m, source_d, dover, control),
                Ok(())
            );
            assert_eq!(get(&mut m, FRAME), 0x2000_5555);
        }
    }

    #[test]
    fn packed_palette_transparency_and_clipping_preserve_ram() {
        //! Authority: WO 94/10643, Tables 1.4 note 3,1.6–1.7; claim 23;
        //! Hardware Addresses, §2.1 p.13 (inclusive clip maximum).
        let mut m = fixture(false, Profile::Original);
        let flags = get(&mut m, CCB) | Flags::PACKED | Flags::LDPIP;
        put(&mut m, CCB, flags);
        put(&mut m, CCB + 12, SOURCE + 0x100);
        put(&mut m, CCB + 52, 5); // One row, coded 8 BPP.
        for i in 0..16 {
            put(&mut m, SOURCE + 0x100 + i * 4, 0);
        }
        put(&mut m, SOURCE + 0x100, 0x7c00_03e0); // Palette entries 0/1.
                                                  // Sixteen-bit header, one transparent pixel, two literal indices, EOL.
        put(&mut m, SOURCE, 0x0000_8041);
        put(&mut m, SOURCE + 4, 0x0100_0000); // Index 1 then index 0.
        put(&mut m, FRAME, 0x1234_5678);
        put(&mut m, FRAME + 4, 0xaaaa_bbbb);
        put(&mut m, FRAME + 8, 0xcccc_dddd);
        reg(&mut m, 0x134, 1); // Last legal X=1,Y=0: third pixel clipped.
        reg(&mut m, 0x100, 0);
        assert_eq!(get(&mut m, FRAME), 0x1234_5678);
        assert_eq!(get(&mut m, FRAME + 4), 0x03e0_bbbb);
        assert_eq!(get(&mut m, FRAME + 8), 0xcccc_dddd);
        assert_eq!(get(&mut m, memory::MADAM_ADDR + 0x180), 0x7c00);
        assert_eq!(get(&mut m, memory::MADAM_ADDR + 0x184), 0x03e0);
        // Coded index zero remains an opaque colour; no invented zero-PIN T rule.
        reg(&mut m, 0x134, 2);
        put(&mut m, CCB, flags & !Flags::LDPIP);
        reg(&mut m, 0x100, 0);
        assert_eq!(get(&mut m, FRAME + 8), 0x7c00_dddd);
        assert_eq!(m.stopped(), None);
    }

    #[test]
    fn cpu_seeded_registers_pause_continue_and_skip_retain_state() {
        //! Authority: Hardware Addresses, §2.1 pp.11–13; Opera Hardware
        //! Specification, §3.6.4; WO 94/10643, Table 1.4 note 3.
        let mut m = fixture(false, Profile::Original);
        // First CCB loads registers; second has only six mandatory words and
        // source preambles. Its absent loads inherit the actual hardware latches.
        let flags = get(&mut m, CCB);
        put(&mut m, CCB, flags & !Flags::LAST);
        put(&mut m, CCB + 4, CCB + 0x100);
        for (i, word) in [
            (flags | Flags::LAST)
                & !(Flags::LDSIZE | Flags::LDPRS | Flags::LDPPMP | Flags::CCBPRE | Flags::YOXY),
            0,
            SOURCE + 0x80,
            0,
            0,
            0,
        ]
        .into_iter()
        .enumerate()
        {
            put(&mut m, CCB + 0x100 + i as u32 * 4, word);
        }
        put(&mut m, SOURCE + 0x80, 0x16);
        put(&mut m, SOURCE + 0x84, 0x1000);
        put(&mut m, SOURCE + 0x88, 0x5000_0000);
        put(&mut m, FRAME + 320 * 4, 0xaaaa_bbbb);
        reg(&mut m, 0x10c, 0); // Request may be set while engine is off.
        reg(&mut m, 0x100, 0);
        assert_eq!(get(&mut m, FRAME), 0x2000_3000);
        assert_eq!(get(&mut m, FRAME + 320 * 4), 0xaaaa_bbbb);
        assert_eq!(get(&mut m, memory::MADAM_ADDR + 0x28) & 0xf0, 0x70);
        reg(&mut m, 0x108, u32::MAX);
        assert_eq!(get(&mut m, FRAME + 320 * 4), 0x5000_bbbb);
        assert_eq!(get(&mut m, memory::MADAM_ADDR + 0x28) & 0xf0, 0x40);
        reg(&mut m, 0x108, 0); // Continue when off does nothing.
        reg(&mut m, 0x10c, 0);
        reg(&mut m, 0x104, 0); // Stop preserves only the pause request.
        assert_eq!(get(&mut m, memory::MADAM_ADDR + 0x28) & 0xf0, 0x80);
        put(&mut m, CCB, flags | Flags::SKIP);
        put(&mut m, CCB + 8, 0x00ff_fffc); // SKIP must not fetch a bad source.
        reg(&mut m, 0x120, 0x0f00_0f00);
        let saved = m.board.chips.madam.raster;
        reg(&mut m, 0x100, 0);
        assert_eq!(m.board.chips.madam.raster, saved);
        assert_eq!(m.stopped(), None);
        // CPU shape writes, rather than CCB optional groups, can seed all inputs.
        put(
            &mut m,
            CCB,
            (flags | Flags::CCBPRE) & !(Flags::LDSIZE | Flags::LDPRS | Flags::LDPPMP),
        );
        put(&mut m, CCB + 8, SOURCE);
        put(&mut m, CCB + 24, 0x16); // Preamble follows six words when no burst.
        put(&mut m, CCB + 28, 0x1000);
        for (offset, word) in [
            (0x140, 0),
            (0x144, 0),
            (0x148, 0),
            (0x14c, 1 << 16),
            (0x150, 1 << 20),
            (0x154, 0),
            (0x158, 0),
            (0x15c, 0),
        ] {
            reg(&mut m, offset, word);
        }
        reg(&mut m, 0x100, 0);
        assert_eq!(get(&mut m, FRAME), 0x1000_3000); // CPU PPMPC half scale, odd half untouched.
    }

    #[test]
    fn bad_inputs_stop_without_writing_a_fabricated_pixel() {
        //! Authority: WO 94/10643, Tables 1.2,1.4,1.6; Hardware Addresses, §2.0.
        for (address, value) in [
            (CCB + 8, 0x00ff_fffc),
            (memory::MADAM_ADDR + 0x130, 0x4000),
            (CCB + 48, 0x1fb0_1fb0),
            (memory::MADAM_ADDR + 0x13c, 0x0040_0000),
            (memory::MADAM_ADDR + 0x110, 0x8000_0000),
        ] {
            let mut m = fixture(false, Profile::Original);
            put(&mut m, FRAME, 0x1234_5678);
            put(&mut m, address, value);
            // USEAV makes AV3:AV4=11 a reserved right divider in the last case.
            if address == CCB + 48 {
                let flags = get(&mut m, CCB);
                put(&mut m, CCB, flags | Flags::USEAV);
            }
            m.board
                .chips
                .write(memory::Device::Madam, 0x100, memory::Width::Word, 0);
            assert!(matches!(m.stopped(), Some(crate::machine::Stop::Cel(_))));
            assert_eq!(
                m.board.chips.read(
                    memory::Device::Vram,
                    FRAME - memory::VRAM_ADDR,
                    memory::Width::Word
                ),
                0x1234_5678
            );
        }
    }

    #[test]
    fn blue_lsb_and_output_subpositions_follow_selected_sources() {
        //! Authority: WO 94/10643, Tables 1.4,1.6;
        //! Opera Hardware Specification, §§3.7.8.1,3.15.8 (NOSWAP, PIPPOS, CFBDSUB).
        let mut m = fixture(false, Profile::Original);
        put(&mut m, CCB + 52, 0x16); // One row.
        put(&mut m, CCB + 16, 0x8000); // Horizontal fraction MSB set.
        put(&mut m, SOURCE, 0x8001_0000);
        reg(&mut m, 0x110, 0xf000_0000); // Both outputs from source subposition.
        reg(&mut m, 0x100, 0);
        assert_eq!(get(&mut m, FRAME), 0x0001_0000);
        reg(&mut m, 0x110, 0xf800_0000); // Swap H and V.
        reg(&mut m, 0x100, 0);
        assert_eq!(get(&mut m, FRAME), 0x8000_0000);
        put(&mut m, CCB + 56, 0x5000); // TLLSB=bit0, NOSWAP=1.
        reg(&mut m, 0x100, 0);
        assert_eq!(get(&mut m, FRAME), 0x0001_0000);
        let flags = get(&mut m, CCB);
        put(&mut m, CCB, flags | Flags::PIPPOS);
        reg(&mut m, 0x100, 0);
        assert_eq!(get(&mut m, FRAME), 0x8001_0000);
        // CFBD subpositions override the cel's bits only when B is selected.
        put(&mut m, READ, 0x8001_0000);
        put(&mut m, CCB, flags);
        put(&mut m, CCB + 48, 0x9f00_9f00);
        reg(&mut m, 0x110, 0xf900_0000);
        reg(&mut m, 0x100, 0);
        assert_eq!(get(&mut m, FRAME), 0x8001_0000);
        // CFBD blue MSB can supply its arithmetic LSB.
        put(&mut m, READ, 0x0010_0000);
        reg(&mut m, 0x110, 0x2080_0000);
        reg(&mut m, 0x100, 0);
        assert_eq!(get(&mut m, FRAME), 0x0011_0000);
        // TLLSB=3 is documented as bit5 and overrides the engine IPNLSB field.
        put(&mut m, CCB + 48, 0x1f00_1f00);
        put(&mut m, CCB + 56, 0x3000);
        put(&mut m, SOURCE, 0x0020_0000);
        reg(&mut m, 0x110, 0x2030_0000);
        reg(&mut m, 0x100, 0);
        assert_eq!(get(&mut m, FRAME), 0x0021_0000);
        // B0POS=0 excludes blue bit zero from the enabled black detector.
        put(&mut m, CCB, (flags | Flags::BGND) & !Flags::NOBLK);
        put(&mut m, CCB + 56, 0x1000);
        put(&mut m, SOURCE, 0x0001_0000);
        reg(&mut m, 0x110, 0);
        reg(&mut m, 0x100, 0);
        assert_eq!(get(&mut m, FRAME), 0x0400_0000);
        assert_eq!(m.stopped(), None);
        // ASCALL (bit 26) enables super-clipping; simple clipping still
        // suppresses out-of-clip pixels and renders in-clip pixels cleanly.
        put(&mut m, FRAME, 0);
        put(&mut m, CCB, flags);
        put(&mut m, SOURCE, 0x2000_0000);
        reg(&mut m, 0x110, 0x2400_0000); // B0 from PPMP + ASCALL.
        reg(&mut m, 0x100, 0);
        assert_eq!(m.stopped(), None);
        assert_eq!(get(&mut m, FRAME), 0x2000_0000);

        // Compact CCB with only LDPPMP (no LDSIZE/LDPRS) + CCBPRE: PPMPC sits
        // at +24 and PRE0/PRE1 immediately follow at +28/+32, inheriting size
        // and perspective from the previous cel.
        let compact_flags =
            (flags & !(Flags::LDSIZE | Flags::LDPRS)) | Flags::LDPPMP | Flags::CCBPRE;
        put(&mut m, FRAME, 0);
        put(&mut m, CCB, compact_flags);
        put(&mut m, CCB + 24, 0x1f00_1f00); // PPMPC at +24
        put(&mut m, CCB + 28, 0x16); // PRE0: 1 row, linear 16bpp at +28
        put(&mut m, CCB + 32, 0x1000); // PRE1: 1 pixel at +32
        put(&mut m, CCB + 52, 0); // Ensure +52 is zero (would fail if mis-indexed)
        put(&mut m, CCB + 56, 0);
        put(&mut m, SOURCE, 0x7c00_0000);
        reg(&mut m, 0x100, 0);
        assert_eq!(m.stopped(), None);
        assert_eq!(get(&mut m, FRAME), 0x7c00_0000);

        // Relative SOURCEPTR (SPABS clear) + LINEAR8 with REP8: 0xe3 expands
        // 3/3/2 (R=7, G=0, B=3) to RGB555 (31<<10 | 31 = 0x7c1f).
        let rel_source = (SOURCE as i32 - (CCB + 8) as i32 - 4) as u32 & 0x00ff_ffff;
        put(&mut m, FRAME, 0);
        put(&mut m, CCB, (flags & !Flags::SPABS) | Flags::DOVER);
        put(&mut m, CCB + 8, rel_source);
        put(&mut m, CCB + 48, 0x1f00_1f00);
        put(&mut m, CCB + 52, 0x1d); // PRE0: 1 row, LINEAR8 + REP8
        put(&mut m, CCB + 56, 0x1000); // PRE1: 1 pixel, TLLSB=IPN[0]
        put(&mut m, SOURCE, 0xe300_0000);
        reg(&mut m, 0x110, 0x2000_0000); // B0 from PPMP
        reg(&mut m, 0x100, 0);
        assert_eq!(m.stopped(), None);
        assert_eq!(get(&mut m, FRAME), 0x7c1f_0000);
    }
}
