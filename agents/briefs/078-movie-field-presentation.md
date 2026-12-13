<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# Movie fields on a progressive display

Opera Specification §§3.5.3–3.5.4 and §3.15.5 describe two 240-line
buffers alternating at field rate, the 480-line addressing bit, and display
list changes within a screen. Panasonic's FZ-1 Service Manual §§1–2
gives NTSC internal and output resolutions and the 44.1 kHz stereo rate.

For Optimised presentation, identify a completed pair with identical rows.
If the next field has the same geometry and uses the same surface, repeat
its newly scanned rows on a single transition. Exclude fields with any
480-line band and 640-subposition output. Retain successive independent
fields. Reset history across profile or field discontinuities. Compare
native scanout, PCM and memory against the earlier release. Retail captures
exercise this project's presentation policy and do not define chip behaviour.

For desktop audio, drain a live SDL stream between two PCM submissions
and measure the next deliveries. Reuse the known startup reserve after
underflow. Verify the paused device retains a short block until there are
75 ms of real samples. Apply the policy to both rendering profiles.
