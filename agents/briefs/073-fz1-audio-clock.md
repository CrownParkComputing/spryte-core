<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# FZ-1 serial audio clock

Assigned to Codex. Panasonic FZ-1 Technical Guide §§1-1 and 3-1-8 specify a
12.5 MHz CPU and a separate 16.9344 MHz XACLK crystal. Opera Hardware
Addresses p.22 defines cascaded BITCLKR and WRDREL dividers, each twice the
programmed value plus two. Opera Specification §3.13.1 distinguishes the
external word-select edge from the DSP's local reload timer. Tick the DAC
and AUDLOCK on the programmed edge. For host playback sample the held DAC
output at the FZ-1's nominal 44,100 stereo frames/s. Cover two divider
settings, disabling and restarting the serializer, drift and both profiles.
