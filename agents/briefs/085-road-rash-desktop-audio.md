<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# Road Rash desktop audio and field delivery

Replay the same Original city race at the stock guest clock, with the
same FZ-1 BIOS, CHD, initial NVRAM and guest-time pad script. Use a fixed
960 × 720 desktop window and sample guest seconds 25–49. Compare the guest
DAC, accepted SDL float32 stereo input, and the app's PipeWire stream
monitor. Match active waveform segments across the taps to measure
channel order and field-to-audio alignment. Keep licensed inputs and audio
captures in private diagnostics.

Count per-submit SDL queue depletion separately from the repaint census,
which samples the queue at the end of the callback. Record guest fields
completed, new pictures drawn, coalesced fields and catch-up exit reasons.
The census observes the existing playback path. See the desktop pacing
policy in Briefs 077, 079 and 083, and FZ-1 Technical Guide §3-1-8 for the
source sample clock.

Direct playback matched the guest DAC across the common 2,455,888-frame
capture prefix, while the monitor had 17.29% digital silence in the race.
The matched adaptive replay had no measured monitor gaps. On the common
guest DAC clock, exact grain matches estimate a median field-to-audio lead
of 16 guest ms in direct mode and 62 ms in adaptive mode. The estimate uses
the recorder launch time. A heavily loaded
adaptive replay still had gaps. Enable the existing pitch-preserving
fallback by default in both Regular desktop profiles and keep explicit
direct playback available. Guest clocks and DAC samples remain independent
of that setting.

With the final same executable in direct and default modes, the 24-second
guest interval took 33.70 and 33.79 wall seconds respectively. PipeWire
monitor silence fell from 19.62% to 0.047%, and jumps above 0.5 full scale
fell from 34 to zero. The default run used a configuration with the pitch
setting absent. These final runs used only the external SDL and stream
monitor taps.

Verify configuration loading and saving with missing or explicit choices,
and audio reset on profile and speed changes. The synthetic Runner test
uploads DSPP code through CLIO and renders a hardware VDL. Short quanta
with frequent drains and larger catch-up batches with field drains must
match field timing, native and presented RGB and active stereo samples.
Dropping one stereo pair per drain in scratch makes the test fail while
its video observations still match.

[Playback measurements](../../docs/state-of-the-machine.md#road-rash-desktop-audio-under-load-november-29-2026)
