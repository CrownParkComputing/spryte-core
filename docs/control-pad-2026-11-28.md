<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# November 28 Xbox pad and 3DO controller reports

The later race replay shows the wheel responding to left input. [Need for Speed race evidence](madam-av-2026-11-28.md#madam)

Linux and SDL detect the connected Microsoft Xbox Series S|X controller.
A live SDL probe captured 64 input changes, including real Xbox A presses
and left-stick movement across both full ranges. This confirms the host
device path; it is not a physical 3DO hardware trace.

The GUI already selected the primary Xbox pad for player one. The broken
path was downstream: its reports used the earlier patent's eight-bit
joystick format, conflated C/Play and Stop/shoulders, and were replaced by
Runner::advance before guest execution. The serial input snapshot was also
consumed permanently by a transfer unless the host supplied it again.

Opera Hardware Specification §§3.19.3,3.19.5–3.19.6, printed pp.98–99,
specifies the production sixteen-bit pad:

`1,0,0,Down,Up,Right,Left,A,B,C,S,X,RS,LS,0,0`.

Pressed buttons are one. An all-one byte marks no following device. The
GUI now sends that packet with independent buttons and an end marker.
The earlier patent joystick remains a separate supported report. Each
player-bus transfer samples a fresh copy of the latest host state, retaining
the existing word counts, shifter delay and interrupt behavior. Runner input
loading happens on boot or explicit legacy input updates; advance no longer
replaces the GUI's complete controller chain.

Xbox A/B map to 3DO A/B; Xbox X/Y map to C; Menu/Start maps to Play;
View/Back maps to Stop. LB/RB and the triggers map to the corresponding
3DO shoulder buttons. D-pad and left stick drive direction. Existing SDL
mapping and primary-controller routing tests cover those host policies.

The strengthened GUI/PBUS regression failed before correction: after an
actual runner advance it read an eight-bit report rather than the required
`8900 FF00` for Up+A followed by no device. It now checks that exact word,
multiple sixteen-bit controllers and the terminator. New core tests check
the literal idle ID `8000`, every independent button, and repeated guest
transfers without another host update. Core and frontend suites pass.

Brief 070 and ledger row `pbus.baseline_control_pad` record the derivation.
Only the approved hardware corpus, this project's code and SDL's published
API documentation supplied implementation evidence. No other emulator
implementation was consulted.

The user also confirmed Road Rash FMV playback and audible Killing Time
output. Need for Speed's FMV half-screen fault is reproduced in raw captures:
both 320x240 source framebuffers at 002AD000h and 002D3000h have a blank
lower 120 rows. Its VDL requests 320-wide, 240-mode video with a 239-line wait. Thus
the next investigation is the producer writing the movie buffers. This
checkpoint's half-screen issue is followed up in the
[LRFORM row-count report](nfs-lrform-2026-11-28.md).

Live input data and FMV diagnostics are retained under
`$HOME/cleanroom-fmv-next-results`. Full-game controller behavior still
requires gameplay testing after the rebuilt GUI is restarted.

The full project gate passes 525 tests, zero failures and one pre-existing
ignored probe, including 284 core unit tests, four ROM integration tests
and 161 frontend unit tests. Formatting, warnings-denied clippy, all 115
ledger rows, generated ledger freshness, compatibility claims, ROM and
mdBook checks pass. Existing source and GUI binary are backed up under
`emulator/backups/2026-11-28-control-pad` before installation.


## November 29 desktop recheck

Linux reported A and Menu key-down events and left-stick X values of −16,045
and +28,587 on the USB Xbox Series controller. With the saved player-one
mapping, the GUI input path produced idle `8000`, A `8100`, right `8400`
and diagonal reports including `8A00`. The GUI capture ended before Menu;
its physical press was recorded independently on the controller event device.
