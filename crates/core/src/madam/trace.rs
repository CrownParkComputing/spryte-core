// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0

//! Authority: CLEAN-ROOM.md §6 — host-only rendering policy. Nothing here is
//! hardware state, affects execution, or is readable by the guest.
//!
//! A per-cel-pass record of what the cel engine drew, at span granularity, for
//! a host GPU renderer (brief 089). The records are derived from the same
//! `raster::walk_spans` traversal the software path consumes; the validation
//! test in `raster.rs` proves the expansion is the pixel walk bit for bit.

use super::ccb::Preamble;

/// One rasterized span: a flat run of pixels carrying one source sample.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span {
    /// Inclusive start X, exclusive end X and the row, in destination pixels
    /// (native pitch; scaling policy is the consumer's).
    pub x0: i32,
    pub x1: i32,
    pub y: i32,
    /// The source PIN, verbatim.
    pub pin: u16,
    /// The effective PPMP control register for this span's cel.
    pub pixel_control: u32,
    /// Raw CCB flags word (winding, PIXPOS and friends feed shading).
    pub flags: u32,
    /// Index of the owning cel in `Trace::cels`.
    pub cel: u32,
}

/// Per-cel shading context, constant across all of one cel's spans.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CelShading {
    /// The cel position used for subposition parity in shading.
    pub position: [i32; 2],
    /// Source layout: literal RGB/packed/palette, row form, blue wiring.
    pub preamble: Preamble,
}

/// One cel pass: every span since the pass started, with the palette contents
/// at first use. Hardware palettes may change mid-frame; the consumer must
/// treat this as a snapshot taken when the pass's first cel is collected.
#[derive(Clone, Debug, Default)]
pub struct Trace {
    pub cels: Vec<CelShading>,
    pub spans: Vec<Span>,
    pub palette: [u16; 32],
}

impl Trace {
    pub fn clear(&mut self) {
        self.cels.clear();
        self.spans.clear();
    }
}
