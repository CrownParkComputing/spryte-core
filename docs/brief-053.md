<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# Brief 053: measured integration, 2026-11-22

`madam.player_bus`, `madam.ppmp` and `sport.cbr` advance to `integrated`.
`harness.selftest` stays `unit`: its host execution is measured, but it has
no caller from the machine's execution path. No routine, ROM, test, gate or
ledger-generator implementation changed.

## Commands and result

Run from the repository root. All scratch, profiles, images and logs stay
under `target/brief-053/`; `TMPDIR` also keeps compiler scratch there.

```sh
mkdir -p target/brief-053/tmp
TMPDIR="$PWD/target/brief-053/tmp" CARGO_TARGET_DIR="$PWD/target" CARGO_NET_OFFLINE=true cargo run --offline -q -p retro3do-harness --example selftest -- target/brief-053/selftest.ppm 16000000 > target/brief-053/selftest.log 2>&1
```

Observed exit code **1**, with this report:

```text
RomFail: word=4641494c, probe=524f4d21, failures=08, passed=17, phase=6, instructions=13968277, cycles=22598241
frame=320x240: target/brief-053/selftest.ppm
```

This is completion of the ROM's diagnostic publication, with its audio/DSP
failure bit still set. It is not PASS. No early unsupported-access stop
occurs. The example selects Original, RED revision `01010000`, 2 MiB DRAM,
1 MiB VRAM, big-endian operation and the existing harness video approximation.

Compiler coverage measures actual calls without changing routine source:

```sh
mkdir -p target/brief-053/coverage
TMPDIR="$PWD/target/brief-053/tmp" CARGO_TARGET_DIR="$PWD/target/brief-053/coverage" CARGO_NET_OFFLINE=true RUSTFLAGS='-C instrument-coverage' LLVM_PROFILE_FILE="$PWD/target/brief-053/selftest.profraw" cargo run --offline -q -p retro3do-harness --example selftest -- target/brief-053/selftest-coverage.ppm 16000000 > target/brief-053/coverage-run.log 2>&1
llvm-profdata merge -sparse target/brief-053/selftest.profraw -o target/brief-053/selftest.profdata
llvm-profdata show --all-functions --counts target/brief-053/selftest.profdata > target/brief-053/function-counts.log
llvm-cov export target/brief-053/coverage/debug/examples/selftest -instr-profile=target/brief-053/selftest.profdata > target/brief-053/coverage.json
```

The coverage run also exits **1**, with exactly the same report, instruction
count, cycle count and image bytes. Tools: rustc 1.99.1 / LLVM 23.1.1;
llvm-profdata and llvm-cov 23.1.5. Function counts, excluding closures:

| Function | Calls |
|---|---:|
| `Board::service_player_bus` | 18 |
| `PlayerBus::transfer< machine::PlayerRam >` | 1 |
| `Chips::cel_command` | 2 |
| `Chips::cel_paint_pixel` | 40,960 |
| `ppmp::process_with_blue_lsb` | 40,960 |
| `sport::cbr` | 2 |
| `selftest::run` | 1 |

An additional host observer uses the existing `Machine::set_access_trace`
and `Machine::access_trace` APIs, then reads the public player-bus latches
and pending interrupt without CPU bus accesses. Its source and binary are
retained at `target/brief-053/audit.rs` and `target/brief-053/audit`.
Exact build/run commands used:

```sh
TMPDIR="$PWD/target/brief-053/tmp" rustc --edition=2021 target/brief-053/audit.rs -L dependency=target/debug/deps --extern retro3do_core=target/debug/deps/libretro3do_core-2cbc5f9ed9d2b2e6.rlib --extern retro3do_harness=target/debug/deps/libretro3do_harness-11d909b03b77f1d2.rlib -o target/brief-053/audit
TMPDIR="$PWD/target/brief-053/tmp" target/brief-053/audit > target/brief-053/audit.log 2>&1
```

The observer exits **0**, reporting `success=false` for the ROM and the same
13,968,277 instructions / 22,598,241 cycles. Its exit means observation
completed, not that the ROM passed. It records **1,595,431 device accesses**;
RAM and ROM accesses are excluded by the recorder. A debugger attempt was
refused by the environment (`ptrace: Operation not permitted`), retained in
`target/brief-053/call-counts.log`; no counts are taken from that attempt.

## Decisions and execution callers

For the three hardware routines, the common incoming execution path is
`Machine::step` → `Arm60::step` → `Board::access` (the ARM bus implementation)
→ `Board::transfer` → the memory bus → `Chips::write`. These are production
paths; neither the example nor the observer calls the hardware routines
directly.

| Row | Execution caller and exercise | Decision |
|---|---|---|
| `madam.player_bus` | After a delivered MADAM write, `Board::transfer` calls `Board::service_player_bus`, which calls `PlayerBus::transfer`. ROM execution invokes the service 18 times and the actual transfer once. | `integrated` |
| `madam.ppmp` | `Chips::write` dispatches cel commands to `Chips::cel_command` → `cel_one` → `raster::walk` paint callback → `cel_paint` → `cel_paint_pixel`, which calls `ppmp::process_with_blue_lsb`. The ROM starts two cel commands and invokes PPMP 40,960 times. | `integrated` |
| `sport.cbr` | `Chips::write` calls `Chips::sport_access`, which calls `sport::cbr` for a decoded CBR selection. The ROM writes zero to `03206000` and `03206800`: two calls, sets 0 and 1. The read path through `Chips::read` also reaches `sport_access`, but this run measures writes. | `integrated` |
| `harness.selftest` | `examples/selftest.rs::main` → `demonstrate` → `selftest::run` → `execute` → the `Target for Machine` boot/step adapter → `Machine::boot` / `Machine::step`. The host calls `run` once; no machine execution function calls it. | `unit` |

Player-bus evidence in `audit.log`: the ROM writes destination `00002000`,
source `00002100`, enables PLAYXEN through MCTL `0000e029`, and writes length
`000000ec` (60 pairs). It reads completion length `00fffffc`. Final direct
latch inspection reports destination **`000020f0`**, source **`000021f0`**,
length **`00fffffc`** and **PLYINT pending = 1**: both pointers advance
**240 bytes**. The default empty input chain remains in use; pad report
`00000000` does not establish a production controller protocol or real input.

PPMP output in `frame.log` and `audit.log`: **320×240**, **76,800 PEN words**,
**76,800 RGB pixels**, **230,400 RGB bytes**, maxval **255**, **3 distinct
colours**, **20,480 non-black pixels**. Histogram: black `(0,0,0)` **56,320**;
green `(0,57,0)` **20,116**; white `(255,255,255)` **364**.
P6 image SHA-256:
`a6764b82185806d3a4902ed360a7dde3eaeb2710b0c78624be95ab9ce155e0d4`.
This is a functional frozen framebuffer capture, not a hardware picture
oracle or proof of timed video output.

The CBR writes agree with *Opera Hardware Specification* (1993-08-18),
§6.1.2 step 7, printed p.113: reset initialization issues CBR to both VRAM
banks. This passage was read from
`corpus/hardware/opera_specification_1993-08-18.pdf` using
`pdftotext -f 113 -l 113 -layout`; extraction remains in
`target/brief-053/opera-p113.txt`. These are SVF accesses, not CD-ROM drive
commands. Existing row authorities and independent unit tests remain intact.
No hardware latch readback, refresh timing or physical VRAM result is claimed.

The host exercise requirement for `harness.selftest` is satisfied. What is
missing under Brief 053's first condition is an incoming machine execution
caller. A non-test caller from that path, exercised by a running program
with a recorded command and invocation/result measurement, would settle it.
A passing ROM alone would not supply that missing caller. The separate
audio/DSP failure is not used to deny integration to exercised routines.

All four `integration` fields name the compatibility entry
**Brief 053 bundled ROM self-test**. It is software-run evidence; no real
FZ-1 trace, commercial title start screen, play session or Optimised run is
claimed. Earlier ledger/module stop reports describe earlier trees and are
superseded for current integration decisions by these measurements.
