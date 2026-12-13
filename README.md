# spryte-core

The emulation core of a 3DO Interactive Multiplayer emulator, written **from
published specifications only**, together with the clean-room provenance
record that shows it. The front end and the iOS app (Spryte) are in the
sibling repository [spryte](https://github.com/CrownParkComputing/spryte).

> Source available for reading. Building, running, copying, modifying or
> redistributing requires prior written permission from Crown Park Computing
> - see [LICENSE](LICENSE).

This repository is a clean-room implementation. Nothing in it is derived from
another emulator's source code; no other emulator's source was consulted. The
only inputs are the documents listed in [`spec/authorities.md`](spec/authorities.md).
Measurements from real 3DO hardware would count as well; none have been taken.

How closely the core follows the documented machine, and where the
documents run out, is set out in [`docs/timing.md`](docs/timing.md).

Every routine that implements observable behaviour has a row in
[`spec/ledger.toml`](spec/ledger.toml) naming:

- the specification that authorises it,
- the licence it is distributed under and the basis for that licence,
- the unit test that covers it,
- any corroboration from hardware traces, title runs or the bundled ROM,
- and who wrote it, from what, and when.

The ledger is rendered into the book under `docs/` and checked by
`./check.sh`: a routine cannot claim to be covered by a test that does not
exist, and cannot advance past a stage without its evidence.

## Where it stands

Road Rash plays its intro with stereo sound, with occasional uneven fields.
Need for Speed reaches a steerable cockpit, and the MADAM PIXC correction
clears the road speckles in the Original replay. Killing Time's sampled
intro shows the restored movie picture and produces stereo sound.
The bundled ROM also needs its DSP reset and enable writes reordered.
[Need for Speed replay](docs/state-of-the-machine.md#need-for-speed-road-rendering-november-29-2026) · [Killing Time movie](docs/state-of-the-machine.md#killing-time-intro-decoding-november-29-2026) · [Measured results and limits](docs/state-of-the-machine.md)

The project history follows the faults from the sleeping DSP and stalled
movies through paired cel rows, the MADAM matrix unit, steering-wheel
transparency and desktop audio delivery. Each step links to its hardware
basis and the test or capture that distinguished it.
[How we got here](docs/journey.md#retail-playback-and-input) · [Operator handover](HANDOVER.md)

`./check.sh` is the local gate and runs the same commands as CI. It first runs
`corpus/fetch.sh`, which downloads the third-party corpus (not stored here).

## Status

The core is being built module by module. Nothing here is claimed to be
finished. See the ledger for what exists and what is next.

## Licence

Source available for reading. Building, running, copying, modifying or
redistributing requires prior written permission from Crown Park Computing -
see [LICENSE](LICENSE). The per-routine `licence` fields in the ledger record
the licence each routine carries in this repository; the clean-room policy
text in [CLEAN-ROOM.md](CLEAN-ROOM.md) describes the provenance basis on
which the work was done, not the terms it is distributed under.

## Layout

| Path | What it is |
|---|---|
| `spec/authorities.md` | The corpus. Every input this project is allowed to read. |
| `spec/ledger.toml` | One row per routine: authority, licence basis, tests, status. |
| `crates/core` | The emulation core. |
| `crates/trace` | The golden-trace format. No trace from real hardware exists yet. |
| `crates/harness` | Integration harness: replays traces against the core. |
| `tools/ledger-gen` | Renders the ledger into the documentation and checks it. |
| `docs/` | The book: per-module specification notes, the ledger, the trace format. |
| `agents/BRIEF.md` | The brief given to an agent that implements a routine. |
| `docs/video-settings.md` | Overclock, frame generation, fast forward and 3D resolution: what each does and costs. |
| `docs/compatibility.md` | The acceptance list; the table itself is generated in the [spryte](https://github.com/CrownParkComputing/spryte) repository. |
| `corpus/` | The third-party source documents: fetched by `corpus/fetch.sh`, never committed. |
| `check.sh` | The local gate: format, lint, tests, ledger checks, the book. |

## Rules that are not negotiable

1. **Only the corpus.** If a behaviour is not in `spec/authorities.md` and not
   measured on hardware, it is not implemented on the strength of recollection.
2. **The implementer of a routine must not have read another emulator's
   implementation of it.** The author of this repository has read some of the
   older cores; that author therefore does not implement those routines.
   `agents/BRIEF.md` is the mechanism: a fresh agent is given the
   specification text and nothing else.
3. **Every routine is tested against its passage.** Behaviour that hardware
   can show should also be captured into `crates/trace` and replayed as a
   test; no such capture exists yet.
4. **The ledger is checked by CI, not by memory.** See `tools/ledger-gen`.

Related: [CLEAN-ROOM.md](CLEAN-ROOM.md) for the full policy.
