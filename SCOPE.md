<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# Scope: from 64 unit-tested routines to a library that runs

The dated milestones below preserve the original scope and acceptance criteria.
For the November 28 retail checkpoint, see the [current measurements](docs/state-of-the-machine.md)
and the [development history](docs/journey.md#retail-playback-and-input).

## C0 baseline (2026-11-22)

- `./check.sh`: **green**; format, lint, tests, ledger, generated docs, ROM,
  and book checks pass.
- Ledger rows before boot-path inventory: **64**. Rows added: **0**. Rows
  after inventory: **64**.
- Reset → ROM self-test → display path inventory found ledger rows for reset,
  ROM construction/self-test, ARM60 core/timing, MMU, memory map/bus, CLIO,
  SPORT, MADAM CCB/pixel/raster/frame, OMA, VDLP line ordering, and scanout.
  No boot-path routine without a row was found, so no `todo` rows were needed.
- This checkout is ahead of the measured-state summary below: ARM60, cel, and
  VDLP code and ledger entries are present. The baseline check reports 195
  core tests, 22 frontend tests, 10 harness tests, and 3 trace tests passing.
- C1 evidence (2026-11-22): ARM60 instruction classes now have separate
  ledger rows linked to focused ALU, shifter, PSR, multiply, branch, single
  transfer, block transfer, SWP, and exception tests. `./check.sh` passes at
  73 rows (`target/check-c1.log`). The actual-ROM harness reached report and
  frame publication: `RomFail`, failures `0x08`, passed checks `0x17`, phase 6,
  13,968,277 instructions (`target/c1-rom-selftest.log`). The failure is the
  ROM's later audio/DSP check, not an ARM stop; C1's execution-completion gate
  is met, while an all-pass ROM and board-level audio integration are not
  claimed. The generated frame is `target/c0-rom-selftest.ppm`.
- C1 status: complete. The focused ARM60/MMU/exception rows and tests are
  present, and the ROM harness reaches its completion record and publishes a
  native frame; the audio/DSP failure remains outside C1's execution gate.
- C7 status (2026-11-23): the library is a **checked list**, not a table
  kept by hand. `spec/compatibility.toml` is the catalogue: every title the
  public listing of 3DO software gives under "Commercially released games"
  (243), plus the four titles this project listed earlier that the listing
  does not carry, and the SHA-256 of each of the twelve images this project
  holds, so an image is named by its content. `tools/compat-gen` renders the
  table into `docs/compatibility.md` from that catalogue and the measurement
  records under `assets/compat/records/`, and
  `cargo run -p compat-gen -- --check` — now part of `./check.sh` — fails if
  the committed table is not what they say, or if a cell claims more than
  the tree can show: a `Matches` claim needs a golden trace under
  `crates/trace`, a `Boots` claim needs a captured frame under `assets`, and
  every evidence path has to exist and to be committed.
  The 12 disc attempts produced 12 Boots verdicts of **no**. Ten mounted
  images held the BIOS logo through frame 600 in both profiles with zero
  guest disc reads. Doom and Wing Commander III disc 2 failed at mount.
  The [measurement report](docs/compatibility-measurements.md) links the
  records. C6 boot testing is complete for this batch. C7 remains open
  until the titles reach their own start screens and play. Hardware
  comparison remains unmeasured.

This is the road from where the tree is today to the acceptance standard in
[`docs/compatibility.md`](docs/compatibility.md): the library runs, in both the
**Original** and **Optimised** profiles, with the FZ-1 as the oracle for
"matches".

## State, measured 2026-11-23

- `spec/ledger.toml`: **100 routines: 97 `unit`, 3 `integrated`, 0 `spec`,
  0 `todo`.** `traced` is not an accepted stage. The three promotions are
  `madam.player_bus`, `madam.ppmp` and `sport.cbr`; no other row was audited
  for promotion. Four `integration` fields name the bundled-ROM evidence;
  none claims a hardware trace.
- Brief 053 command: `TMPDIR="$PWD/target/brief-053/tmp" CARGO_TARGET_DIR="$PWD/target" CARGO_NET_OFFLINE=true cargo run --offline -q -p retro3do-harness --example selftest -- target/brief-053/selftest.ppm 16000000`.
  Result: `RomFail`, word `4641494c`, probe `524f4d21`, failures `08`,
  passed checks `17`, phase 6, **13,968,277 instructions, 22,598,241 cycles**,
  exit 1. A separate coverage build reports one player transfer, 40,960
  PPMP calls and two CBR calls. The 320×240 frame contains 230,400 RGB bytes,
  three colours and 20,480 non-black pixels. Logs remain in
  `target/brief-053/`; commands and caller paths are in
  [`docs/brief-053.md`](docs/brief-053.md).
- `harness.selftest` ran once, but stays `unit` under Brief 053's requirement
  for a caller in the machine's execution path: the example invokes the
  host runner, which calls into the machine; the machine never calls it.
- `crates/core`: 42 Rust source files, 26,765 lines.
- Module coverage by ledger rows: `arm60` 11, `clio` 11, `front` 10,
  `madam` 10, `dsp` 9, `enhance` 7, `machine` 5, `sport` 4, `xbus` 4,
  `harness` 3, `mmu` 3, `disc` 2, `drive` 2, `memory` 2, `oma` 2,
  `rom` 2, `launch` 1, `pbus` 1, `slowbus` 1, `vdlp` 1.
- The ROM's audio/DSP failure (`08`) remains. These integration results
  establish software exercise, not an all-pass diagnostic, real controller
  data, hardware agreement or commercial-title compatibility. The existing
  commercial-title verdicts in `docs/compatibility.md` are unchanged.

## Rules that constrain how the work is done

These are not process decoration; they are why the project exists.

- **Corpus only.** `spec/authorities.md` lists what may be read: the SDK
  headers, the patents, the 1993 Opera Hardware Addresses document. The SDK's
  *library source* is not corpus.
- **Quarantine.** A routine's implementer must not have read another
  emulator's implementation of it. The maintainer is **ineligible for the DSP,
  CLIO and MADAM routines** (the maintainer has read earlier
  code for them). Fresh agents, corpus only, do those; the maintainer
  reviews provenance and structure, never writes them.
- **The ledger is the gate.** Every routine gets a row naming authority,
  licence basis, unit test, trace, implementer. `./check.sh` fails if a row
  claims a test or trace that is not in the tree.
- **Stage meanings.** `unit` = tested against the specification.
  `integrated` = wired into the machine and exercised by a title. A golden
  trace captured from the real FZ-1, or a title running, corroborates a row
  via its `integration` field without being a stage of its own.
- **Local until proven.** No remote, no push. `./check.sh` is the gate.

## Milestones

Each ends with its evidence committed. A milestone that cannot show its gate
is not finished, whatever the code looks like.

**C0 — Baseline and gap list.** Run `./check.sh` and record the result. Walk
the boot path (reset → ROM self-test → display) and add a `todo` row to the
ledger for every routine it needs that has no row yet, so the gap is counted
rather than discovered later.
*Gate:* `./check.sh` green; ledger row count before and after recorded here.

**C1 — ARM60 to specification.** The full instruction set, MMU and exception
model, each class with its own unit evidence and ledger row.
*Gate:* the ROM self-test executes to completion under the harness; every new
row has a test that `ledger-gen --check` can see.

**C2 — Machine integration.** Memory map, CLIO timers and interrupts, SPORT
and VRAM, VDLP display list processing — enough that the boot ROM reaches its
own animation.
*Gate:* the 3DO boot animation renders from the real ROM, captured as a frame
in `assets/`; the rows it exercises advance to `integrated`.

- C2 evidence, measured 2026-11-22 on `main` after the operator merge pass.
  The FZ-1 BIOS (`~/3do-library/bios/panafz1.bin`, 1 048 576 bytes) booted
  headless with the Road Rash disc image (`~/3do-library/games/Road Rash
  (USA).chd`, SHA-256 732b88ee6a8b5239702976fa147873f36be4688dc1da9de77a7f2555831ffd17)
  through `tools/c5-title-boot.sh`: 111 frames captured, 320x480, the first
  frame with 1221 distinct colours and every later frame with 1114; the
  picture is the 3DO's own boot animation — the red diamond, the blue cube,
  the gold ellipsoid and the "3DO" wordmark — drawn by the BIOS's own code.
  It is captured as `assets/boot_animation.ppm`.
  Two limits, stated plainly: the picture stops changing after the first
  frame, so the title's own code has not drawn yet; and the ROM self-test
  frame (`assets/rom_selftest_frame.ppm`, three colours) is a different
  thing from the boot animation, not a second picture.
  The rows the boot animation exercises advance only where brief 053 finds
  the evidence; the gate's second half is not yet met.

**C3 — The cel engine.** The missing module, from the patents and SDK headers:
CCB walking, packed and unpacked cels, PPMP blending, the documented corner
cases. Written by an agent that has read no other implementation.
*Gate:* unit tests covering each documented cel form; the boot animation's
cels drawn by this path rather than a stub.

**C4 — Disc and filesystem.** XBUS, the drive, the CD-ROM filesystem: a `.chd`
from `~/3do-library/games` mounts and its `LaunchMe` is found and entered.
*Gate:* a named title's boot code runs its own first instruction, logged.

**C5 — First title boots.** Road Rash or Flashback, from its own disc image,
to its own start screen with no intervention.
*Gate:* the Boots column filled for that title with a captured frame beside it.

C5 status (2026-11-22): the milestone's own harness is in place.
`tools/c5-title-boot.sh` runs the headless launcher over a caller's BIOS and
disc with no intervention, and `crates/harness/examples/c5-title-boot.rs`
reports, from the captured frames alone, whether the machine left the picture
it started with and settled on a new one; the rule and its tests are the
`harness.title` row. The title itself does not boot yet. Brief 054 now wires
CLIO device 0 to the mounted drive's command, data, status and poll interface,
including the existing expansion DMA. Read Data ranges and all unknown reply
values remain host inputs; the corpus supplies no automatic sector-address
or successful-status contract.

Brief 054's required 600-frame Original run from this clone measured
128,122,717 instructions, 252,954,860 cycles, zero mounted-drive reads and
`stop None`. Only frame 1→2 changes; frames 2–600 are byte-identical to
`assets/boot_animation.ppm`. The BIOS does not get beyond its logo, and no
title output is demonstrated. No unsupported operation or offset was reported;
this run does not identify the readiness event or command awaited. Documented
CPU/OSA sequencing, fuller drive protocol and timed FZ-1 traces are the next
routine's evidence needs. See [device-0 wiring and measurement](docs/modules/xbus.md#brief-054-measured-run-2026-11-22)
and the Road Rash row in `docs/compatibility.md`. Ledger status remains `unit`.

Brief 055 then measured the machine's own bus traffic over the same
600-frame run, with the launcher's new `RETRO3DO_BUS_TRACE` observer. The
result is in [`docs/hardware/brief-055-bus.txt`](docs/hardware/brief-055-bus.txt):
**no access to the CLIO expansion control, `SEL`, `POLL`, `CMDSTAT` or
`DATA` window occurs anywhere in the run, aborted accesses included**, and
after frame 3 the only traffic is a write of `2` to `0x03400044`, a `VInt1`
acknowledgement. So the CD path of brief 054 is correct and is not the road
the BIOS drives on; the BIOS reaches the logo and settles into a per-field
loop. The instruction and cycle counts are unchanged
(128,122,717 and 252,954,860), drive reads are still zero, and the picture
is still the BIOS logo. Brief 056 is issued against the corpus's own
release-from-reset list (§6.1.2 of the Opera Hardware Specification) to find
the first documented step the machine does not satisfy, with the RAM
transfers, the NVRAM size the corpus settles three times over, and the
interrupt path as the named questions.


**C6 — Title boot testing.** Attempt every held disc headless in Original and
Optimised with the same BIOS and frame budget. Record the title's start
screen or the last frame reached, disc reads and the reason for the verdict.
If mounting fails before frame 1, record the error and zero frames.
*Gate:* a record per disc in `assets/compat/records/`, committed frame
evidence for each run that drew a picture, and a green `compat-gen --check`.

**C7 — The library.** Work the compatibility table: Boots, Runs, Matches,
Optimised for each title, Optimised indistinguishable from Original except
where `enhance.present` declares the difference.
*Gate:* the table filled for every title in `~/3do-library/games`, with the
Matches column backed by traces rather than opinion.

## Risks

- **C1 is long and unglamorous**, and it is tempting to chase a boot screen by
  stubbing instructions. A stubbed instruction with a ledger row is worse than
  no row: it makes the provenance claim false.
- This host has no FZ-1. Boot captures establish title progress. A hardware
  `Matches` claim still requires a real trace under `crates/trace/`.
- **Quarantine shrinks the pool** of who may write what. Record the implementer
  honestly in every row; a row that cannot name an eligible implementer is not
  done.

## Two products from one core

Every title is held to **both** profiles, and the pair is the deliverable —
not a faithful emulator with a filter bolted on.

**Original.** The 3DO as it shipped: the hardware's own pixels, its own clock,
its own output. This is the reliable one, and it is the reference the
Optimised profile is diffed against. A difference here is a bug.

**Optimised — the 3DO as if it were released today.** Not an upscaled
screenshot of a blocky frame: the machine itself allowed to be better.

- **Render, don't magnify.** The cel engine draws at an internal scale factor,
  so cels, edges and texture are resolved at the higher resolution rather than
  interpolated after the fact. `enhance.present` (scale, centred bilinear,
  clamped edges, display LUTs) stays the final step, but it must not be the
  only source of the improvement — a present-time upscale of a 320×240 frame
  is exactly the blockiness this profile exists to remove.
- **Overclock.** CPU and bus allowed to run faster than the FZ-1, so titles
  that were fighting the hardware stop being frame-starved. Timing-sensitive
  titles are the risk: anything that breaks when the clock moves is gated by a
  trace and pinned back to hardware speed for that title, recorded in the
  compatibility table.
- **Upgrade the game, not the output.** Where the hardware forced a
  compromise — dithering, colour banding, dropped frames, low-rate video — the
  Optimised profile is allowed to lift it, and every lift is declared in the
  ledger as project policy rather than hardware behaviour.

The rule that keeps this honest: **source pixels, program-selected colours,
VRAM, registers and emulated program-visible timing are unchanged.** Optimised
may render more and run faster; it may not tell the game a different story.
Each declared difference gets a ledger row of its own, like `enhance.present`
already has.

## E4 status, measured 2026-11-22

**E4 — every title in the compatibility table verified in both profiles,
Original as the reference diff — remains blocked.** Brief 053 measures the
bundled ROM in Original only; its three integration promotions do not supply
a commercial title's start screen, play session, hardware comparison or
Optimised comparison. Current ledger counts appear in the measured-state
section above. No commercial-title verdict or E4 acceptance claim advances
from this audit.
