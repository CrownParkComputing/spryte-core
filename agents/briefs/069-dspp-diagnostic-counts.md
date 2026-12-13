<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# Count both DSP execution data ports

Assigned implementer: Codex, 2026-11-28. No other emulator implementation
consulted. This changes host instrumentation, not emulated hardware.

`crates/core/src/counters.rs::Dsp` promises counts of program FIFO reads
and program audio-output writes. MOVE and arithmetic instructions have
different data-memory adapters. The arithmetic adapter omits audio writes;
the MOVE adapter omits FIFO and ETI reads. Consequently the report can
claim no nonzero writes while the same run captures nonzero audio.

Count both adapters without changing data, flags, branching, timing or
FIFO consumption. A small mixed MOVE/arithmetic program must check
exact totals, zero and nonzero writes, stereo output and input reads.
Do not count a non-audio EO write as an audio sample.
