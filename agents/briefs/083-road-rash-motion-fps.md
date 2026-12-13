<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# Road Rash motion, throughput and presented FPS

Keep the raw VDL picture available for capture. In both desktop profiles,
track the pen addresses and display controls from each field. When both
parities use the same 240-line layout, allow presentation to reuse a whole
new field across both row parities. Preserve independent interlaced layouts,
480-line bands and the subrows of internally scaled cels. Use Opera Hardware
Specification §§3.5.3–3.5.4 and §3.15.5 to distinguish the scanout layouts.

Reuse the native raster's clipped spans and source-only shades for the
internal CEL pass. Duplicate the decoded background in rows. Check both
CPU byte orders, Source B, native RGB and stereo PCM across a repeatable
Road Rash race. Keep the selected internal resolution and guest clock.

Show presented FPS during desktop play using successful uploads of distinct
field deliveries over monotonic elapsed time. Count a catch-up upload once.

Offer pitch-preserving desktop audio during a sustained shortfall in guest
PCM. Default it on for Optimised and let either profile override it. Keep
the source stereo and guest DAC clock, and clear fallback state on reset.
Compare the same FZ-1 BIOS, initial NVRAM and Road Rash input.
