<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# AUDLOCK edge reloads the DSP counter

Assigned implementer: Codex, 2026-11-28. Inputs: this repository and its
approved hardware corpus. No other emulator implementation consulted.

WO 94/16383, printed p.21, lines 12–22, says the externally supplied
AUDWS falling edge resets the DSP when AUDLOCK is enabled and reloads
the counter with the current reload value. Counter underflows then do
not reset execution. A reload longer than an audio cycle lets software
measure time remaining without an intermediate counter wrap.

Opera Hardware Specification §3.13.1, printed pp.73–74, assigns reset-source
selection to AUDLOCK. Retain the existing serializer clock/divider model.

Add the missing counter reload to the selected audio-edge reset. Discard
the old underflow delay, preserve the software-selected reload and AUDLOCK,
and leave an unselected edge inert. Do not use non-cyclic tick_reset:
that sets reload to 565 and clears run enable/AUDLOCK.

Test pending underflow delay, zero reload, sleep restart and source
selection directly. Verify the board applies the operation at its existing
audio edge in both execution profiles. Record retail probes as observations,
not hardware authority. No physical timing trace is available.
