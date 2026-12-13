<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# AUDLOCK selects one cyclic reset source

Assigned implementer: Codex, 2026-11-28. Hardware corpus only.

Opera Hardware Specification §3.13.1 p.73 states that AUDLOCK selects
which signal (DSP down-counter or audio left/right edge) actually causes
DSP restart. WO 94/16383 pp.19–21 describes the counter and external
AUDWS reset source. The counter continues decrementing/reloading while
the DSP runs; selecting AUDLOCK must prevent counter underflow from also
resetting execution. The serializer edge remains the selected reset source.

Guard counter-driven execution reset with !AUDLOCK. Keep counter readback,
reload timing, external audio edges and CPU reset behavior unchanged.
Test a sleeping program across multiple counter expiries in AUDLOCK mode,
then clear AUDLOCK and verify the counter wakes/restarts it again. Compare
retail movie captures; no title-specific bypasses or data substitutions.
