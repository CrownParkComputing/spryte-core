<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# Present completed fields

Assigned implementer: Codex, 2026-11-28. No other emulator source consulted.

Authority: Opera Hardware Specification §§3.2.3–3.2.4 (NTSC fields and
interlace), CLEAN-ROOM.md §6 (host presentation may change without changing
guest timing), and the requested 60 Hz output.

Keep the existing complete-frame counter and every emulated clock unchanged.
After acquiring both parities, publish the most recent two fields on each
field completion, rather than waiting exclusively for the lower field.
The first partial picture must remain unavailable. Expose a separate host
presentation counter; frontend scheduling and upload deduplication use it.
Apply the same completion boundary to the optional higher-resolution host
surface. Do not invent intermediate game states or double the CPU clock.

Verify upper-field updates change presentation without advancing the complete
frame counter, and retain the existing original/optimised observations.
