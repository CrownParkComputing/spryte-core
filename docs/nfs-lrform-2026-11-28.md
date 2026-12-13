<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# November 28 Need for Speed movie row counts

The later cockpit replay covers geometry and steering. [Need for Speed race evidence](madam-av-2026-11-28.md#madam)

Need for Speed's FMV displayed only its upper half. The complete source
image was in DRAM; the lower 120 rows of both destination framebuffers
were blank. This was a cel source-count error before scanout.

The captured VDL at 002FDCA0h requests 320-wide, 240-mode video from
002D3000h with control word 0021C4EFh. The paired source cel at 000D9FC0h
has PRE0 00001DD6h and PRE1 013E193Fh: 120 fetched rows, 320 words per
row, sixteen-bit literal LRFORM. Its 240-row source at 001155B0h contains
the complete EA Canada image. The renderer had treated 120 fetch rows as
120 display rows, fetched only 60 pairs, and discarded the lower half.
The other framebuffer is at 002AD000h and exhibits the same fault.

Opera Hardware Specification §3.6.3.1, printed pp.48–49, defines VCNT as
the source fetch-row count minus one. LRFORM sends each fetched word's
left half to FIFO A and right half to FIFO B, representing vertically
adjacent pixels with the corner engines locked (§3.7.11, p.64). Decoded
display height is therefore twice VCNT+1. The correction expands height
at preamble decoding and retains the existing source stride and two-row
unpacking. Non-LRFORM counts, guest timing, video dimensions and scanout
are unchanged. Up to 1024 fetch rows can expand to 2048 display rows;
explicit paired preambles require an even expanded height.

The machine regression failed before correction: one LRFORM fetch row
copied 7C000000h instead of the full paired destination word 7C0003E0h.
It now passes for both byte orders and execution profiles. The format
regression checks 120 fetch rows produce 240 display rows and the maximum
counter value; the unpacker checks two fetch rows yield all four display
rows, and rejects an odd explicitly supplied paired height. All 285 core
unit tests and four ROM integration tests pass.

Brief 071 and ledger row `madam.lrform_counter` record the derivation.
The earlier `madam.raster_paired_source` ledger row now points to the
corrected count interpretation. Only the approved hardware corpus and
this project's source supplied implementation evidence. Retail data is
corroboration, not the oracle; no other emulator was consulted and no
physical 3DO golden trace was captured.

After the separate control-pad correction, the user reached Need for
Speed gameplay using the Xbox controller. A screenshot of that checkpoint
shows cockpit and HUD rendering, a large green forward view and incomplete
road detail. This establishes interactive gameplay progress, not correct
race rendering. It needs comparison after the cel correction.

Diagnostic source/destination images, raw captures and logs are retained
under `$HOME/cleanroom-fmv-next-results`; the controller checkpoint
window capture is `$HOME/cleanroom-pad-results/game-window.png`.

The corrected 375000000-cycle Original-profile probe with panafz10.bin
renders complete movie scenes: frame 300's lower-half occupied fraction
rises from about 1.8% to 99.2%, frame 600 from 1.2% to 11.2%, and frame
800 from 1.2% to 36.2%. Visual comparison shows the complete EA Canada
scene and Pioneer Productions logo, including the lower text. Captures
use the same ROM, disc and NVRAM seed as the preceding FMV report.
The image sequence changed, while instruction/cycle/disc-read totals and
the stereo WAV remained identical. No core stop occurred.

The same bounded Road Rash probe keeps `frames.csv`, `audio.wav` and
`dspp-program.bin` byte-identical to its preceding capture and completes
without a core stop. These are this project's own before/after comparisons.
Runs may be concurrent, so elapsed values are not performance benchmarks.

`nfs-lrform-comparison.png` and `nfs-lrform-metrics.json` in the results
directory retain the visual and numerical comparison. A complete FMV
capture still does not establish correct race rendering or all gameplay.

The full project gate passes 526 tests, zero failures and one pre-existing
ignored manual probe. Formatting, warnings-denied clippy, all 116 ledger
rows, generated-page freshness, compatibility claims, ROM and mdBook
checks pass. This includes 285 core unit tests, four ROM integration tests
and 161 frontend unit tests. The existing NAS source and GUI binary are
backed up under `emulator/backups/2026-11-28-lrform-celrows` when the
reviewed update is installed.
