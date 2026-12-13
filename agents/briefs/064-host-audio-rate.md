<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# Match host playback to the emulated sample clock

Assigned implementer: Codex, 2026-11-28.

The existing audio::clock model selects the explicit divider in Opera
Hardware Specification §3.13.1: 568 ticks at 25 MHz, approximately 44014.08
samples/s, and records the disagreement with the document's quoted 44100.
Configure SDL's input stream using the selected model rate rounded to its
required integer frequency; SDL can convert to the actual output-device
rate. Do not relabel 44014 samples as 44100 samples or alter guest clocks.
The existing dummy-audio stream test covers host format/queue operation;
the core sample-clock tests cover the divider.
