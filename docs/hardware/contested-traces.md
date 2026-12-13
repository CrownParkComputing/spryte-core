<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# Contested-routine capture checklist

Hardware capture is deferred. C6 on this host uses [title boot testing](../compatibility-measurements.md).

There is no FZ-1 attached to this environment and no capture rig: no probe, no
serial device, no frame grabber. The project's own position is that the machine
is too old to read from reliably ([hardware](../hardware.md),
[capturing a trace](capture.md)), so hardware corroborates and the documents
decide. Every ledger row therefore sits at `unit` and `crates/trace/` holds no
trace files. This page records exactly what to capture for the three contested
routines, so that a real capture can be transcribed and replayed without
guessing. It is not evidence.

Nothing below is a trace. The `captured` and `source` lines are provenance
claims; fill them only after reading a value off a real machine, as
[capturing a trace](capture.md) requires. A document-derived or invented value
in a file headed `device Panasonic FZ-1` is a false provenance claim, worse than
no file: it makes the ledger's corroboration claim untrue. Do not write one.

## What a capture can and cannot settle

For the two noise routines a trace can show that successive reads differ, what
a reset leaves, and whether the DSPP's own register and the CLIO window move
together. It **cannot** settle the generator's sequence: a trace shows only
"these values differ from the last ones" ([traces](traces.md),
[policy](../../CLEAN-ROOM.md) §5). The project chooses its own sequence and
declares that choice in each row's `notes`; hardware cannot contradict it.

## How to record a real capture

1. Transcribe the photograph into `crates/trace/<routine-id>.trace` with the
   full header (`device`, `name`, `captured`, `source`) and `op w`/`op r`/`op i`
   lines. Write the address and value twice, from two readings of the photo.
2. Replay it with `retro3do_harness::replay_under_both_profiles`; Original and
   Optimised must agree. A trace that passes in only one profile is a
   divergence, not evidence.
3. Corroboration belongs in the ledger row's `integration` field, e.g.
   `integration = "dsp.noise.trace"`, naming a file under `crates/trace`.
   **`traced` is not a valid `status`:** `tools/ledger-gen/src/main.rs` defines
   `STAGES = [todo, spec, unit, integrated]`, and `ledger-gen --check` rejects
   any other value. A golden trace corroborates a row — it does not advance
   its stage — so do not write `status = "traced"`; set `integration` instead
   and leave `status` at `unit` or `integrated`.

## The three contested routines

Probe plans below are *what to ask the hardware*, not observed values. Every
`<hex from photo>` is a value to be filled from two independent readings.

### `dsp.noise` — DSPP pseudorandom noise

Authority: WO 94/16383 pp.15-17 (`0EAh Pseudorandom noise generator (white
noise)`, aliased at `06Ah`); Opera Hardware Addresses 1993-10-20 p.32
(`x'17F0' ... NOISE R Read the noise value`). The project
deliberately chose its own maximal-length LFSR (feedback `0x8029`, seed `0x6B2D`) rather than imitating a
known generator.

Open questions a capture can settle: does the CLIO window at `x'17F0'` move at
all, does it track the DSPP's own register, what does a reset leave, and what
advances the register (read or DSPP tick)? The sequence itself is out of scope
for a trace.

```text
device Panasonic FZ-1
name dsp.noise
captured <when photographed>
source <cartridge program reading DSPP NOISE and CLIO x'17F0', photographed on FZ-1>
op r 0x034017F0 2 <hex from photo>   # CLIO NOISE window
op r 0x034017F0 2 <hex from photo>   # again: differ => window advances on read
op i 1                               # one DSPP tick; re-read to separate tick vs read
op r 0x034017F0 2 <hex from photo>
# after a documented DSPP reset, read again to establish reset state
```

### `dsp.fifo_cpu_word` — DSP FIFO read

Authority: WO 94/16383 pp.23-24 (EIFIFO: 15 16-bit, 8-word-deep FIFOs at EIRAM
`0F0h`-`0FEh`; a read pops the FIFO into the EIRAM location; the EI FIFO control
unit arbitrates CPU data and FIFO data, holding two CPU halfwords). The earlier
core returned noise here; the corpus does not permit it.

Open questions: does a read consume the CPU's word, and which external address
reaches which channel? The chosen behaviour is that a read never discards the
CPU word and never substitutes noise — the CPU word stays until the CPU writes
another, and the read gives up the FIFO's value.

```text
device Panasonic FZ-1
name dsp.fifo_cpu_word
captured <when photographed>
source <cartridge program writing a channel then reading it twice, photographed on FZ-1>
op w 0x034017F0 2 <word from photo>   # write a known word to the channel
op r 0x034017F0 2 <hex from photo>   # first read
op r 0x034017F0 2 <hex from photo>   # second read: same => CPU word not consumed
# repeat writing each candidate external address to map address -> channel
```

The exact CPU-to-channel window address is not settled by the corpus; the plan
uses the channel's own `0F0h`-`0FEh` address, the only address-to-channel
correspondence the patent gives. The capture must record which address was
actually strobed.

### `clio.noise` — CLIO random source

Authority: Opera Hardware Addresses 1993-10-20 p.23: `x'0038' SEED R/W` (32-bit
random video data seed, `(R)-> no change`) and `x'003C' RAND A` (currently
running random number, `(R)-> no change`). The corpus names the registers but
not the generator, its advance clock, the initial seed, or the seed-load edge.

Open questions the capture settles: what SEED reads back after a write, whether
RAND changes across idle cycles and across reads, and whether a real reset
leaves both unchanged. The generator's exact sequence is a project choice and
is not settleable here.

```text
device Panasonic FZ-1
name clio.noise
captured <when photographed>
source <cartridge program writing SEED then reading SEED/RAND, photographed on FZ-1>
op w 0x03400038 4 <seed from photo>   # SEED
op r 0x03400038 4 <hex from photo>   # SEED reads back
op r 0x0340003C 4 <hex from photo>   # RAND #1
op r 0x0340003C 4 <hex from photo>   # RAND #2 (does a read advance?)
op i 1000                            # idle: does time alone advance RAND?
op r 0x0340003C 4 <hex from photo>
# after a real reset, re-read both to confirm (R)-> no change
```
