<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# GPU cel renderer ("recomp" display mode)

Host rendering policy, not hardware behaviour. CLEAN-ROOM.md §6 applies:
no hardware register, timing or guest-visible state changes. Everything below
is derived from the project's own raster walker and the cited corpus documents.

## Goal

A switchable presentation mode in which cel pixels are produced by the host
GPU (wgpu, Vulkan/GLES) instead of the software PPMP/RAM path, at 1x for speed
and at integer scale for the high-resolution product. The software path stays
as the correctness reference and as the fallback for spans the GPU path does
not claim.

## Key structural facts (from the existing walker, verified in-tree)

1. `machine/cel.rs` drives one CEL at a time through `raster::walk` and shades
   per pixel in `cel_paint`/`cel_shade`. The walker emits `(Request, endX)`
   spans internally in `render_spans` and explodes them per pixel in `walk`.
   `raster::walk_spans` (added with this brief) exposes the span granularity
   directly: same traversal, span-level sink. **Output bits are identical by
   construction** — validation: run both walkers over the same list and diff
   the expanded spans.
2. A span is a flat run: every pixel of one span carries the *same* `Sample`
   (same source PIN). Per-span inputs to shading are therefore constant
   except for position-dependent terms: the subposition parity bits (x/y
   LSBs at the destination), and PPMP feedback reads of the framebuffer.
   Position parity is recomputable in-shader from the fragment coordinate.
3. The quad structure one level up (`render_spans` per source texel:
   `[top, next_top, next_bottom, bottom]`) is the high-res primitive. For
   integer-scale output, scale the fixed-point origin/slope/perspective by
   the factor *before* walking — this is what `madam/internal.rs` already
   does for the CPU re-rasterizer; the same geometry trick applies to
   span extraction, so 2x/3x spans fall out of the same walker with no new
   math. `internal.rs` is the authority example; geometry scaling must not
   alter hardware registers (it doesn't — it scales a copy).
4. Cel engine execution is synchronous at SPRSTRT/SPRCNTU inside the machine
   adapter. A frame's spans can therefore be collected host-side into a
   per-frame batch and handed to the front at present time with no change to
   when anything executes.

## What to collect per span (host-only batch, in core)

- destination `x0, x1(exclusive), y` (native or scaled space)
- `sample.pin`, `flags` (raw CCB flags word), `pixel_control` (the effective
  register value after inheritance)
- the cel's position parity inputs (`position` as used in `cel_shade`) and
  enough preamble identity to reproduce `pixel::decode` host-side, plus the
  palette snapshot index or palette contents when LINEAR/palette modes are in
  play. Palette + preamble are constant per cel — store per-cel once and
  reference by index.

`pixel::decode` itself is pure and already cached per pin (`cel_shade_cached`
uses a 64-slot pin cache) — run it on the host when building the batch, store
the decoded `Pixel` per distinct pin per cel. Batch size for a racing game
frame is small: thousands of spans, tens of cels.

## Shading on GPU

Reimplement the PPMP arithmetic of `madam/ppmp.rs` in WGSL per fragment,
driven by per-span uniforms. Read `ppmp.rs` first; it is the in-tree authority
with patent citations (WO 94/10643 Tables 1.1–1.7). Notes:

- Spans are flat → one draw per span (thin quad) or pack spans of one cel
  into instanced draws. No texture lookup is needed for colour-keyed/palette
  modes once `pixel::decode` output is baked per pin; literal RGB modes are
  likewise flat. Subposition-dependent dither/swap uses fragment coords.
- **Feedback (source B = framebuffer) is the hard part.** `cel_shade` reads
  RAM at the destination when `needs_b`. The corpus does not require any
  ordering weaker than sequential spans, so exact GPU feedback needs either
  span-ordered draws with framebuffer-copy barriers (slow), or
  rasterizer-order semantics. Shipping compromise, in order:
  1. spans whose PPMP never reads B (detect per-span via `ppmp::Half::decode`
     exactly as `CelPaint::source_only` already does) render on GPU;
  2. spans that do read B fall back to the existing software path into the
     same surface, composited in order. Measure how often (b) happens per
     game before designing anything fancier — road/racing games are expected
     to be almost entirely (a).
- The u16 "hardware shading codes" the pipeline carries are the LRFORM
  16-bit pixel encoding; conversion to RGB for presentation already exists
  in the video/scanout path — reuse it, do not invent a second one.

## Validation (project-standard)

1. `walk_spans` expansion diff test: collect spans, re-expand per pixel on
   host, compare against `walk` output over a captured CCB list — must be
   identical bit for bit including order.
2. Headless replay fidelity: the project's existing method — deterministic
   BIOS+CHD+NVRAM-seed replay of Road Rash / Killing Time intros; RGB hashes
   of presented frames in GPU mode vs software mode must match at 1x for
   feedback-free spans. PCM/fm hashes must be unchanged (mode is
   presentation-only).
3. Perf: `probe`-style headless timing; record ms/field before/after in the
   city race segment used by briefs 085/086 so numbers compare.
4. Only after 1x parity: integer scale 2x/3x, compared by downsampled
   reference or by the `internal.rs` CPU re-rasterizer's existing output.

## Explicit non-goals for the first landing

- No MARIA (already refused in software), no claim of exact feedback
  compositing order, no scanline VDL interaction changes, no ARM timing
  changes. Presentation-only, switchable, default stays software.
