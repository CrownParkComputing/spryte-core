<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# Playback delivery between host repaints

Assigned to Codex. Execute the same complete ARM instructions and device
work as the regular Runner. Return to the launcher at the instruction
that submits a drive request, frees a whole sector for a pending refill,
or completes a field, and at the existing cycle budget or machine stop.
Verify retail frame and audio output against the instruction-at-a-time
loop. Smooth host audio delivery by initially buffering real PCM before
resuming its SDL stream. Observe repaint and queue cadence under load.
When a second complete field is overdue, continue feeding audio before
the next upload. Avoid writing an identical battery image during playback.
Keep DSP instruction decoding off its sleep path while advancing all clocks.
Start with 75 ms of PCM. When less than 25 ms remains, allow one extra
quantum per repaint to refill the active stream.
