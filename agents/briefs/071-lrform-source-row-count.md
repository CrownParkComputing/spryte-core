<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# LRFORM source-row count

Assigned implementer: Codex, 2026-11-28. Approved hardware corpus and this
project only; no other emulator implementation consulted.

Opera Hardware Specification §3.6.3.1, printed pp.48–49, says VCNT counts
source data fetch lines minus one and decrements after each fetched source
line. With LRFORM, a fetched memory word supplies its left pixel to FIFO A
and its right pixel to FIFO B; these pixels are vertically adjacent and
the corner engines are locked. Section 3.7.11, p.64, repeats the paired
source interpretation. Thus one fetched row supplies two display rows.

The current decoded Preamble.height treats VCNT as display rows, then
halves it for LRFORM source fetches. That drops half the source. Decode
LRFORM's display height as twice the source fetch count, retaining the
existing two-row unpacking and word stride. Non-LRFORM counts are unchanged.
Respect the ten-bit source counter: up to 1024 fetch rows, or 2048 expanded
LRFORM display rows. Validate explicitly constructed paired preambles.

Synthetic regressions must check literal packet counts, full paired-row
unpacking, destination halves, both CPU byte orders and both profiles.
Keep the scanout, timing and video dimensions unchanged. Need for Speed's
existing CCB uses VCNT 119 with LRFORM, and its source has all 240 image
rows while its destination has only 120; this is corroboration, not the
behavior oracle. No physical 3DO trace is available.
