<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# Original NTSC video and playback delivery

Opera Hardware Specification §§3.5.2–3.5.4, 3.15.5 and 3.15.9 specify a
320-column normal NTSC fetch and a separate framebuffer modulo. Exercise a
VDL list that changes pitch and reloads both addresses mid-field. Verify the
same 320-column grid on either side of the change and the next address after
a vertically paired row. Keep the double-SC refusal.

Opera §3.6.2 (CCOBCTL0) assigns selector 3 of IPNLSB and CFBDLSB to bit 5.
§3.6.3.1 describes the same four selections for TLLSB. The shipped hardware.h
header corroborates both packed-source and framebuffer encodings. Exercise a
packed source and framebuffer feedback through PPMP and inspect written words.

Use the Original profile, regular pacing and FZ-1 clock values for playback
checks. Measure source PCM separately from the SDL queue. Bound audio catch-up
work on each repaint. Keep text tracing optional so a blocked diagnostic
consumer cannot halt normal guest execution. Record what the retail captures
show, including defects still visible.
