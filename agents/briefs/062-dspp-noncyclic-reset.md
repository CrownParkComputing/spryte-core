<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# DSPP non-cyclic reset control

Assigned implementer: Codex, 2026-11-28. Hardware corpus only.

WO 94/16383 pp.20–21 states that a non-cyclic reset zeroes DSP registers
and latches other than the counter/reload registers, including the primary
enable bit, so CPU software must restart the DSP. AUDLOCK is the latched
control at 3EBh (pp.16,20). Clear AUDLOCK and pending CPU interrupt on the
CPU-selected one-/two-tick reset, and clear the CLIO primary DSP run enable.
Keep the existing documented counter/reload pulse-duration behavior.

Opera Hardware Specification §3.13.1 p.73 describes the audio serializer's
left/right clock as an external source for DSP restart. It must keep ticking
when AUDOUT is enabled even while DSP instruction execution is disabled.

Test reset followed by explicit restart, cleared AUDLOCK, preserved counter
selection, and DAC samples during DSP suspension. RAM/FIFO and external
semaphore reset interpretation remains the existing project's recorded gap;
do not invent changes to those from the broad register-reset sentence.
