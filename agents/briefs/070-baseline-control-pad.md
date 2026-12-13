<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# Opera baseline control pad and persistent GUI input

Assigned implementer: Codex, 2026-11-28. Inputs: this project, its approved
Opera hardware specification and published SDL3 API documentation. No other
emulator implementation consulted.

Opera Hardware Specification (1993-08-18), §§3.19.3,3.19.5–3.19.6, printed
pp.98–99, supersedes the earlier patent's eight-bit joystick description
for production baseline pads. Pressed switches appear as one. The baseline
pad's stream order is:

`1,0,0,Down,Up,Right,Left,A,B,C,S,X,RS,LS,0,0`.

An all-one byte means no device on the line (§3.19.5). Keep the earlier
patent joystick implementation as a separate supported report. Add the
documented baseline report and end marker; do not conflate C with Play or
Stop with either shoulder.

The GUI's selected Xbox controller already shares player one with keyboard.
SDL receives live Xbox A and left-stick events on this host. The GUI raw
reports are overwritten by Runner::advance, and the current wire stream is
consumed permanently after one transfer. Preserve GUI reports through an
advance and snapshot the latest device states afresh for each control-port
transfer, following the load/shift protocol in §§3.19–3.19.3, pp.96–98.
Do not alter guest clocks, transfer length, shifter delay or interrupt order.

Test the exact sixteen-bit packet and distinct buttons, successive DMA
transfers and GUI report survival across an actual runner advance. Existing
SDL mapping tests cover host buttons/axes. Record hardware limitations;
there is no physical 3DO trace available.
