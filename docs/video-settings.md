<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# Speed and picture settings

Settings → Video controls **3D resolution**. Settings → System has
**Overdrive**, **Manual CPU boost**, **Frame generation** and **Fast forward**.
These settings are off by default, are saved in `launcher.conf`, and take
effect without a restart.

None of them is the documented machine. 3D resolution and frame generation
change only the picture the host shows. Overclock changes how much work the
emulated CPU does in a field, which a program can notice; no document
describes a faster 3DO, so it is a host choice outside both products'
rule (see [The two machines](two-products.md)). With every setting at its
default the core runs the exact path.

## 3D resolution

Native, 2x, 3x or 4x; the default is Native, saved as `resolution_3d`.

Native is the exact picture: the original profile at scale 1. Choosing 2x,
3x or 4x switches the machine to the optimised profile and re-rasterises
the game's cels on the host at that multiple of the native pitch. What the
machine holds — VRAM, registers, timing — is unchanged; the larger picture
is drawn alongside it and shown in its place.

The higher picture covers only what the cel engine drew. Where a part of
the scanned buffer was not drawn by cels into a host surface the core can
match, or was overwritten afterwards by the CPU, that part is shown at
native resolution instead, pixel by pixel. Display buffers that a game
fills by SPORT copy from the buffer its cels were drawn into are matched to
the copied host surface. Switching back to Native discards every host
surface, so nothing from the higher resolution survives the switch.

Cost: host speed, rising with the multiple. No timings for it are
recorded.

## Overdrive

Settings → System → Overdrive offers **30 fps** and **60 fps** presets.
Both select the existing Full CPU overclock and keep the video and audio
clocks at real time. The bolt in the Playing view cycles through Off,
30 fps and 60 fps. With Overdrive off, the manual CPU settings apply.

30 fps presents every other field, targeting 29.97 pictures a second on
NTSC. 60 fps presents every field at 59.94 and interpolates when a game
holds a picture for two to six fields. That preset uses five fields of
look-ahead, about 83 ms, to fill the longer holds.

The 60 fps readout counts changing output pictures separately from output
fields and new game pictures. Static scenes and holds longer than six
fields can still show repeats.
Both presets need the host to keep up with the Full CPU overclock.

## Manual CPU boost

Settings → System → Manual CPU boost has three levels, saved as `overclock`
(0, 1 or 2):

| Level | In the app | What changes |
|---|---|---|
| Off | "The documented machine. Games draw as slowly as a real 3DO." | Nothing. The exact per-cycle path. |
| Free bus | "The cel engine and video no longer hold the CPU up. Costs the host little." | The time the cel engine, refresh, video and DMA hold the bus is not charged to the CPU. The CPU's own bus cycles keep their documented lengths. |
| Full | "The CPU never waits at all. Needs a fast host, or the game judders." | As Free bus, and the CPU's own bus waits are dropped as well. |

Fields, timers, the DSP and sound keep their documented rates. Only how
much work the CPU gets through in a field changes, so a game draws new
pictures more often and plays at the same speed. A game that limits its
own drawing keeps its limit: one that draws at most 30 pictures a second
stays at 30.

Both overclock levels also run the emulator differently, to buy back host
time:

- the board catches up with the CPU in blocks of up to 64 cycles, or
  sooner at any device access and at the end of a run, instead of once per
  CPU cycle; timers, video, the DSP, serializer edges, DMA bursts and
  scan-out are all still delivered;
- the CPU's reads and writes of fitted DRAM, VRAM and ROM skip the general
  address decode, while devices, faults, overlays, resets and pending cel
  work still take the full bus;
- the CPU runs batches of cached, pre-decoded instructions, falling back
  to the full interpreter for exceptions, interrupt entry, device accesses
  and mode changes. A cached decode is checked against the fetched word
  each time, so code rewritten by the CPU, by DMA or by an overlay change
  is seen.

Off keeps the exact path for all three. The project's five oracle
fingerprints, the overclock ones included, are unchanged by these three
changes.

### Measured

All on a Road Rash race on the development machine; no other title has
been measured.

New pictures per emulated second in guest seconds 44–53 of the Road Rash
USA race replay, counted after deinterlacing:

| Level | New pictures per emulated second |
|---|---|
| Off | 18.1 |
| Free bus | 27.4 |
| Full | 42.8 |

In the same headless capture, selecting every other Full field gave 29.97
distinct pictures a second. Generating eligible repeats gave 59.94. Host
display delivery is measured separately. The earlier host optimisations
were measured by instructions executed in the same race:

| Change | Free bus | Full | Off |
|---|---|---|---|
| Plain memory served directly | −3.1% | −5.1% | — |
| Decoded-instruction cache (after startup) | −21.0% | −26.9% | +0.2% |

With these changes, library sweeps at both overclock levels pass 32 of 33
images; the one failure, Wing Commander III disc 2, is a known damaged
image.

## Frame generation

A checkbox under Overclock, saved as `frame_generation`. It is off by
default and can be ticked only while Overclock is Free bus or Full.

Many games draw at most 30 pictures a second, so the video output shows
each picture for two fields. With frame generation on, the app holds each
field back until the next one has arrived. When a picture was shown for
exactly two fields and the following field brings a new picture, the
second showing is replaced by a picture made between the two: motion is
estimated by matching 8×8 blocks, first at half resolution and then
refined at full resolution, and each block is drawn halfway along its
motion. Where a block's match is poor, or no better than standing still,
that block is a plain 50/50 blend of the two pictures instead. Any other
cadence — a picture held for three fields, or a new picture every field —
is shown unchanged.

What to expect:

- **Latency.** Holding a field back delays everything shown by one field,
  about 17 ms, whether or not a picture is generated.
- **Artefacts.** The in-between picture is a guess. Blocks are 8 pixels
  square with whole-pixel motion, so edges of moving objects, things
  passing in front of each other, and text or HUD elements over moving
  backgrounds can show blocky errors or a doubled, ghosted image where
  the blend takes over. Large or fast motion beyond the search range falls
  back to the blend.
- **Scene cuts.** A hard cut inside a pair is not interpolated at all:
  when the mean difference between the two pictures passes a threshold
  there is no motion to follow and the in-between would be a double
  exposure of two scenes, so the repeated field is shown unchanged. The
  first motion after a cut is interpolated again as usual.
- **Scope.** Pictures larger than 512×480 pixels pass through untouched,
  so at 3D resolution 2x and above, frame generation does nothing for a
  320-wide picture.
- **Presentation only.** The generated picture is never seen by the
  emulated machine; all five oracle fingerprints are unchanged with it.

It needs overclock because the 30-a-second pattern it looks for is what a
game reaches when the CPU is not held up. At the stock clock the Road Rash
race above draws 16 to 19 new pictures a second, so most pictures are
shown for three or more fields and there is no regular pair to fill.

Measured with the `framegen_check` tool on captured fields, dropping every
other field and regenerating it, as PSNR against the field that was
dropped (higher is closer):

| Capture | Generated | Repeat the previous field | 50/50 blend |
|---|---|---|---|
| Super Street Fighter II Turbo | 30.1 dB | 25.1 dB | 27.2 dB |
| Road Rash race | 26.0 dB | 21.7 dB | 23.8 dB |

Generating a field took about 1.2 ms on the development machine.

One caveat on the method: the tool scores only triples where all three
pictures differ, which is full-rate content — the doubled pairs the
runtime actually interpolates are excluded by that filter, since their
first two pictures are equal. The numbers therefore measure how close
motion interpolation comes to real full-rate motion, not the artifact
rate in the doubled-pair slots it fills in play.

## Fast forward

Settings → System → Fast forward is a slider from 100% to 150%, saved as
`cpu_scale`. At 100% the machine runs to wall-clock time. At any value
above 100% the host runs the core as fast as it can instead of waiting for
real time; the slider's value above 100 does not set a particular speed.
The emulated machine is unchanged — it simply runs ahead of the clock —
so game speed, music and sound all run fast.

Fast forward is separate from Overclock: Overclock gives the CPU more work
per field at the normal speed; Fast forward runs more fields per second of
wall time.

## Reading the FPS readout

The FPS button toggles the readout in the top-left corner of the Playing
view. It shows all three rates together:

```
30 game fps · 60 output fps · 60 fields/s · OVERDRIVE 60
```

- **fields/s** — distinct fields the host put on the screen per second of
  wall time. At regular speed this should be close to 30 in Overdrive 30,
  and 60 in Overdrive 60 or stock mode.
- **output fps** — pictures that changed in the host output, including
  any pictures made by frame generation. Repeated fields count only
  toward fields/s.
- **game N fps** — fields whose picture differs from the one before, per
  second: how often the game itself drew something new. It is counted
  from the emulated machine's output before frame generation, so frame
  generation does not raise it; a 30 fps game with frame generation on
  still reads `game 30 fps` while showing 60 different pictures.
- **the mode** — `OVERDRIVE 30` or `OVERDRIVE 60` for the presets,
  `stock clock` or `OVERCLOCK` for manual settings, and `UNTHROTTLED`
  when Fast forward is above 100%.

3D resolution does not appear in the readout.
