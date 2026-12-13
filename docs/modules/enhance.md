# Enhancements

These are not hardware behaviours. They are things this project adds on top
of the emulated machine, and they are new work — which is why they are MIT on
that basis rather than as a licence question about someone else's code.

- **Modern presentation.** The completed frame is presented larger, reconstructed
  and corrected for the display, without changing the hardware picture.
- **Faster execution.** The emulated hardware runs faster than real time,
  without changing observable behaviour.

Anything in this module must leave the emulated hardware's behaviour
untouched, and must be switchable off so that a trace captured from hardware
still matches.

**The invariant:** a golden trace captured from the FZ-1 must replay
identically under the original profile and under the optimised one. The
optimisation changes the timing; the trace must not notice. An optimisation
that arrives without a trace passing in both modes is not an optimisation,
it is a divergence.

This module is why the core has a profile switch at all: the original
profile is the reference, the optimised profile is a set of declared
departures from it, and the traces are what hold the two together.

## Where the declared upgrades sit in the pipeline

The two picture lifts — `enhance.dither` and `enhance.banding` — act on the
decoded native frame, *before* `enhance.present` scales it: the artefact is
removed at the resolution the hardware drew it, and the presentation then
reconstructs a clean image rather than magnifying a noisy one.

The two rate lifts — `enhance.framerate` and `enhance.videorate` — act on
presented frames, because they change how often a frame is shown, not what is
in it.

None of them is wired to a frame producer yet: the producer is separate,
unwritten work. Each is a declared difference with unit evidence, and each
has its own row in the ledger.

Routines: [enhance.resolution](../ledger/enhance.md), [enhance.present](../ledger/enhance.md#enhance.present), [enhance.speed](../ledger/enhance.md), [enhance.dither](../ledger/enhance.md#enhance.dither), [enhance.banding](../ledger/enhance.md#enhance.banding), [enhance.framerate](../ledger/enhance.md#enhance.framerate), [enhance.videorate](../ledger/enhance.md#enhance.videorate).

## enhance.internal_surface

Authority: WO 94/10644, §3, equations 1–4 and Table 1.1; WO 94/10643,
Tables 1.1–1.6. Scale and sampling policy: Brief 051, CLEAN-ROOM.md §6
and SCOPE.md, “Two products from one core”. Hardware authority remains in
`madam.cel`, `madam.pixel`, `madam.raster` and `madam.ppmp`.

`madam::internal::Surface` owns row-major sixteen-bit shading codes.
Optimised defaults to scale 2; `Machine::set_internal_scale` accepts 1–16
as host policy. Original allocates no internal surface at any scale.
The single CEL command dispatcher always
executes the hardware path. Afterwards, each fetched cel's unpacked rows
and inherited register snapshot feed the same raster walker a second
time, with private geometry scaled before fixed-point truncation. The
same source decode and PPMP shader resolve each emitted source sample.
The internal pass reuses source-only shades from the native pass and fills
the same clipped horizontal spans at its own pitch.
This is source-texel sampling with no additional texture filter: texels
that collapse at native pitch can survive at the internal pitch. It is
not interpolation of the completed hardware frame.

A successful start seeds the clip rectangle from the actual destination
RAM, decoding one paired-word row at a time. It replicates each background
word into a scale-by-scale block and reuses the allocation where possible. A new
start deliberately discards earlier host detail; continue retains it.
Surface dimensions are `(clip_x + 1) * scale` by `(clip_y + 1) * scale`;
the clip rectangle is not claimed to be a video mode. The surface is
never mapped into RAM or registers. Hardware writes, retained register
loads, command/status handling and program-visible cycles remain on
their existing path in both profiles.

`Machine::internal_cel_frame` returns the shading-code surface or an
explicit host error. During scanout, matching current and previous RAM
addresses select its rows. The existing per-line CLUT/bypass/interpolator
resolves those codes into a separate woven RGB image, before the line's
palette state advances. Each native output row gets `scale` rows at
internal pitch. Hardware RGB remains available through `Machine::picture`.
`Machine::presentation_picture`, consumed by the frontend, selects the
completed internal image in Optimised when available, using native-resolution
scanout whenever no complete internal weave is published;
`enhance.present` then applies the final host scale and display correction. No
partially acquired weave is presented. A refused surface is reported and falls
back to native-resolution scanout. Both profiles apply field reconstruction
at the host presentation boundary for recognised shared 240-line layouts.

Limits are explicit: Source-B PPMP feedback has no internal-pitch policy
and is refused only for the extra pass. Every existing engine refusal
also invalidates the surface. Nonrectangular destination strides,
changed targets during continue, scanout outside the target, arithmetic
overflow, allocations and host budgets can refuse host rendering without
changing hardware execution. Native reference words track CEL writes;
later CPU/SPORT writes detected during scanout invalidate stale host
detail. Reset, scale changes and profile changes discard host images;
selecting the same profile preserves them. Internal allocations and each
cel's emitted destinations are capped at 16,777,216 pixels.

The corpus specifies neither this host scale nor its lifecycle, background
replication, sampling filter, high-resolution feedback or correspondence
to variable-width/partial display bands. These are declared policy and
limits, not hardware assertions. Further project policy and synthetic
address/feedback vectors would settle host extensions; revision-specific
hardware documentation or captures would settle the engine's existing
format, scheduling and interpolation gaps. Tests cover source detail,
flat fields, profile isolation, refusals, unchanged hardware state and
CLUT presentation. The ledger-named test needs only this module, profile,
CCB, source samples and raster mechanics; it needs no machine instance.
Status remains `unit`. The Road Rash replay matched native and Optimised
presentation hashes through the race. Physical FZ-1 comparison remains open.
[Replay results](../state-of-the-machine.md#road-rash-motion-and-presented-fps-november-29-2026)

## enhance.resolution

`enhance::resolution::OutputMode::decode` decodes a caller-selected control
word. The authoritative Opera PDF places the two DISPMOD register fields
in **MADAM section 2.1**, not CLIO section 2.4 as the brief says. BROWN
MSYSBITS bits 6:5 select 320 or 384; BLUE bits 12:10 select 320, 384, 512 or
1024. The SDK's VDL DMA bits 25:23 instead select 320, 384, 512, 640 or
1024. We follow Opera for MSYSBITS and the SDK for VDL, because each
explicitly specifies its own word layout. In particular, encoding 3 means
1024 in BLUE MSYSBITS and 640 in VDL. Unused/reserved encodings return
`None`; no hardware output is invented for them.

`VDL_480RES` and `VDL_640SC` are preserved independently. Their SDK names
do not establish complete scanout semantics or interactions. The decoder
reports nominal horizontal size, before native display interpolation.
Opera's “240V x 320H” is the `REGCTL1` clip example on p.13, not a fixed
height or reset mode. Callers resolve the hardware picture's actual
dimensions and native video processing before calling `present`.

The declared observable difference is **the dimensions of the host image**:
`present(Profile::Optimised, width, height, pixels, scale)` may produce an
image `width * scale` by `height * scale`, with each original pixel copied
into a square block. `Original` presents the native dimensions. Scale must
be a positive integer; scale 1 produces the same picture in both profiles.
Nearest-neighbour copying is a deliberate project policy, not a claim
about the hardware's interpolation. Zero dimensions/scale, mismatched
pixel counts, overflow and allocation failure return errors.

The source image is borrowed immutably; output owns a separate buffer of
opaque host pixels. That buffer is never mapped into emulated memory.
VRAM, registers, hardware modes and emulated timing retain their hardware
behaviour. The difference is declared here, in
[`enhance.resolution`](../ledger/enhance.md#enhance.resolution), and by
`Profile::may_scale_output()` in `crates/core/src/profile.rs`.

## enhance.present

`enhance::present::present` is the enhanced 3DO's presentation entry point.
It reads a completed frame, reconstructs it at a caller-selected positive
integer scale, then applies the display's colour correction. `Original`
copies the native frame exactly, ignoring any positive requested scale and
all correction tables. Only `Optimised` applies either transformation,
including colour correction at scale 1.

The hardware facts remain upstream: `resolution::OutputMode` supplies the
width from Opera Hardware Addresses, sections 2.1 and 2.4, and the SDK's
VDL definitions; cel formats come from WO 94/10643, Tables 1.1 and 1.6–1.7.
The PDF places MADAM's DISPMOD fields in section 2.1; section 2.4 documents
readable beam counters, not another width table. This routine does not
decode cel data or reinterpret hardware colours or video flags.

The future `crates/core/src/madam/frame.rs` producer does not exist here.
The temporary `Frame` input models the required boundary: decoded
`OutputMode`, active height, and an immutable row-major slice of RGB8
triples. RGB8 is a host interchange choice, not a claim that hardware
pixels use that encoding. The producer must resolve palettes, hardware
colour processing and scanout before adapting its frame to this view.
`PresentedFrame` owns separate RGB8 storage. The API has no machine,
mutable source, bus, callback or clock, and never writes output into VRAM.

Scale factors are 1, 2, 3, and every other positive integer that fits the
checked dimensions and allocation. Both axes use the same factor to avoid
stretching the sampled geometry; no preferred display size is invented.
Output dimensions are exactly `width * scale` by `height * scale`.

Reconstruction is bilinear, chosen for its small, nonnegative support:
it smooths enlarged pixel transitions without ringing or overshoot. Output
pixel centre `x` samples source coordinate `(x + 0.5) / scale - 0.5`, and
likewise for `y`. Outside samples clamp to the closest edge. The four
rational weights sum exactly to one; their integer RGB sum is rounded
once, to nearest with ties upward. This keeps flat fields unchanged,
keeps the picture's centre fixed, and yields identical pixels on repeated
calls without floating-point variation. At scale 1, reconstruction itself
is identity. Interpolation is in the supplied RGB code values; the corpus
does not establish a transfer curve authorising linear-light conversion.

`DisplayCorrection` contains three 256-entry RGB lookup tables, supplied
by the frontend for its display. Lookup follows reconstruction, mapping
each reconstructed channel value to its display code. Thus a flat field
stays flat, with the chosen display correction applied uniformly. Default
tables are identity: the corpus gives no host display calibration, so no
gamma is guessed. Tests use nonidentity tables to verify correction and
its order. Display measurement, profile loading, cross-channel gamut
transforms and frontend wiring are left out; an actual display response
and a source colour specification would guide those additions.

These choices are **project policy under Brief 014 and CLEAN-ROOM.md
section 6**, not passages describing 3DO hardware. The observable change
is declared in [`enhance.present`](../ledger/enhance.md#enhance.present)
and [Compatibility](../compatibility.md#declared-enhanced-presentation).
Dimensions and host pixels may differ; the program's frame, chosen
colours and timing do not. Zero dimensions/scale, mismatched pixel counts,
overflow and allocation failure return errors in both profiles. The
standalone tests cover isolation, profile gating, flat fields, centred
geometry, exact filter samples, determinism and validation. Status is
`unit`; no integrated frame producer or FZ-1 trace is claimed.

## enhance.speed

`enhance::speed::may_skip` permits skipping only when the profile permits
it **and** work is proven unobservable. `Observability::Unknown` is the
default and executes in both profiles, as does `ProgramVisible` work.
Unobservability must include every future read and indirect dependency:
an offscreen write, an intermediate result, or a register nobody has read
yet may still affect a later program observation.

`execute_work` enforces the decision at dispatch. Its mandatory
`advance_hardware` callback runs once in both profiles, preserving required
cycle accounting and device effects; then the classified callback runs
unless skipping is allowed. A skipped callback returns `None`, never a
replacement hardware value. The callback boundary and order are host API
policy. Callers must preserve the device's original event ordering inside
the mandatory step; this API does not invent hardware timing. CLIO's
readable HCNT, VCNT, field bit and interrupt state remain observable even
when no image is presented (Opera section 2.4, pp.22-24).

An optimisation's caller must establish its effect/dependency proof, then
replay the same **real FZ-1 golden trace** with fresh devices under both
profiles using `crates/harness/src/lib.rs::replay_under_both_profiles`.
Every read must match the capture at its recorded point, including after
idle intervals. `ProfileMismatch` reports a divergence. Only host image
dimensions are exempt; memory reads of the hardware framebuffer are not.
Passing finite traces is regression evidence, not a general proof that a
piece of work can never be observed.

The corpus does not supply automatic observability analysis, a safe raster
lookahead bound, or a complete event scheduler. This module supplies the
guarded dispatcher; existing device engines are not rewired. Ahead-of-beam
execution, speculative writes and cycle retiming are left out until their
dependencies and original visibility times can be established. Revision
specific video/timing documentation and timed hardware captures would
settle those gaps. Both ledger rows remain `unit`: tests cover decoding,
presentation isolation, dispatch and a synthetic dual-profile replay that
catches a false unobservability claim. No real enhancement capture is
claimed, and `docs/SUMMARY.md` already lists this module.

## enhance.dither

`enhance::dither::lift` removes a one-pixel dither pattern from the decoded
native frame. `Original` returns the frame unchanged. Under `Optimised` each
pixel is averaged with its right and lower neighbours in a mirrored 2x2
neighbourhood — the edge sample comes from the other side of the edge, so
every pixel is the mean of a true neighbourhood, a flat field is left
exactly as it was and nothing is biased towards the edge.

The corpus says nothing about a dither generator, a dither matrix or a
colour-reduction circuit for the 3DO, so the kernel is this project's own
choice, declared in the ledger row rather than claimed as hardware
behaviour. It is applied to the decoded native frame, before any host
scaling, so that the artefact is removed at the resolution the hardware drew
it and a later scale reconstructs a clean image rather than magnifying a
noisy one.

Every 2x2 neighbourhood of a one-pixel checkerboard holds two of each colour,
so the mean is uniform across the frame: the pattern disappears rather than
merely shrinking. The order matters, and a test fixes it — lifting the
native frame before `enhance.present` scales it leaves a flat host image,
while scaling first and lifting afterwards leaves the pattern in the host
image. The routine owns its copy of the frame; it never reads or
writes emulated memory, VRAM or registers, and no emulated timing is
affected. Zero dimensions, a wrong pixel count and an overflowing dimension
are rejected in both profiles. Status is `unit`; no FZ-1 trace or title run
is claimed.

## enhance.banding

`enhance::banding::lift` blends discrete quantised colour steps into a
gradient. `Original` returns the frame unchanged. Under `Optimised` the
frame is smoothed with a mirrored five-sample window on each axis — five
along a row, then five down a column — so every sample is an average of
exactly five and a flat field keeps its exact colour.

The corpus states no colour depth and no banding filter, so the window is
project policy declared in the ledger row. A hard step between two bands is
spread over three rows or columns instead of standing as one sharp edge.
Like the dither lift, it is applied to the decoded native frame before host
scaling, and it never touches emulated memory, VRAM, registers or timing.
Status is `unit`.

## enhance.framerate

`enhance::framerate::lift` raises the presentation cadence of a sequence of
presented host frames. `Original`, or a multiplier of one, passes the native
sequence through unchanged. Under `Optimised` each native frame is kept and
`multiplier - 1` blended frames are placed between it and the next, each a
linear interpolation with integer weights.

The lift is host-side: it interpolates between frames the machine has already
produced. It does not make the machine produce frames, so the emulated
cadence is untouched and CLIO's readable HCNT, VCNT and interrupt targets
read the same in both profiles. It runs after `enhance.present`, on the
presented frames. Status is `unit`.

## enhance.videorate

`enhance::videorate::lift` raises the rate at which a decoded video sequence
is shown. `Original` passes the decoded sequence through unchanged.

It is a separate routine from `enhance.framerate` because the compromise is
different: the low field rate at which streamed video is decoded, not the
display cadence of the machine's own frames. The rates are given in hertz
rather than as a multiplier, because a video rate is not necessarily a whole
multiple of the display rate — 24 Hz shown at 60 Hz is a lift of two and a
half. The target must be at least the native rate; a lower target is
rejected rather than quietly slowing the stream.

Frames are sampled uniformly at the target rate and interpolated between the
two decoded frames bracketing each sample; a sample landing exactly on a
decoded frame shows it unmodified, and the last decoded frame is always
shown, so no decoded frame is dropped. The interpolation is the same linear
blend `enhance.framerate` uses, shared through one helper.

There is no decode pipeline to attach to yet — the disc, filesystem and video
decode routines are separate, unwritten work — so this declares the host-only
lift in isolation, the same way `enhance.speed` declares its dispatcher
ahead of any device being rewired to use it. Status is `unit`.
