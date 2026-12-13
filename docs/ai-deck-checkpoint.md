<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# AI Deck operator checkpoint — 2026-11-22

Scope: console landing; PPMP wiring; video clock; CEL engine; DSP tick
reset; player-bus DMA; host thread/frame/audio; machine picture; retail
BIOS/title attempt. Operator reviews and merges; quarantined implementers
write routine code. No other emulator implementation may be consulted.

Main began clean at `9ccaf33`. The initial gate completed successfully in
`$HOME/ai-scratch/c3do/check-finish.log`.

Baseline self-test, command `cargo run --offline -p retro3do-harness
--example selftest -- $HOME/ai-scratch/c3do/selftest-baseline.ppm`:

```text
Stopped(UnsupportedAccess { device: Madam, offset: 1444 }): word=00000000, probe=524f4d21, failures=00, passed=00, phase=3, instructions=2248213, cycles=4493942
```

PPM is 320×240, entirely black, one distinct RGB value. This is not a
demonstrated picture or successful self-test.

Console branch `824b919` was reviewed in full, including procedural model,
GLB node/animation metadata, renderer, observations, tests and ledger.
Merge `81e19bf` appeared from another active operator session during this
review. `026bfae` adds the required launcher activity-field initializer.
Merge conflicts preserve both `Host::missing_frame` and `Host::console`;
generated ledger pages were regenerated. Main's gate subsequently ended
with `check: everything passes`, including mdbook, in
`$HOME/ai-scratch/c3do/console-finish.log`. Offline front build succeeded
in `console-build.log`.

**Console remains unfinished:** direct execution of the built
`target/debug/examples/console_preview --smoke` reached the display but
returned exit 1: wgpu surface creation reports that no DisplayHandle was
supplied to InstanceDescriptor. See `console-display-smoke.log`. Earlier
`timeout 60 cargo run ... --smoke` attempts timed out on Cargo locks and
prove nothing about rendering. Send the actual surface error to the
quarantined console implementer; do not claim no display or a successful
GPU preview. No external model tree was changed by this operator.

`791dce3` fixes tools/codex-agent.sh passing an absolute brief path to a
helper that already prefixes the repository; it also sets TMPDIR inside
each clone's ignored target directory. Use actual `.md` brief filenames,
not the duplicated `.md.md` spellings in the task. Operator commands use
TMPDIR=$HOME/ai-scratch/c3do/tmp. Never use /tmp.

Three quarantined jobs were launched with that runner and remain pending
review/merge; logs and final messages use CODEX_LOG_DIR=$HOME/ai-scratch/c3do:

- `agents/madam-ppmp-wire`, `feature/madam-ppmp-wire`, brief 039.
  Runner log `ppmp-runner.log`; implementation includes machine CEL-data
  register routing and raster/PPMP framebuffer integration. Review overlap
  with brief 040 before starting its fresh implementer.
- `agents/harness-clock`, `feature/harness-clock`, brief 041.
  Runner log `clock-runner.log`. Its isolated ROM before/after both stop
  at 1444 with the baseline counts because CEL execution precedes video
  waits. Measure main immediately before and after merging clock, after
  PPMP wiring is present, to establish the required count change.
- `agents/dspp-tick`, `feature/dspp-tick`, brief 042.
  Runner log `dsp-runner.log`. Review patent pp.19–21 and CPU last-written
  reload readback validity at 0x3FBC; brief's reset wording is not the
  authority. Its isolated ROM also stops at the earlier CEL-data access.

No branch from those three jobs has been merged by this operator.
Player-bus, CEL, host-side, machine-picture and retail implementers have
not yet been launched by this operator. Before launching any job, check
current main and any existing clone so another session's work is preserved.
For host-side work, the task's absolute prohibition on other emulator
implementations overrides brief 035's older-front-end adaptation request:
implement original host plumbing from the brief and stdlib, record that
licence basis honestly, and do not read the older emulator tree.

Brief 044 is committed as `1f49b25`. It names reset/startup, memory-map and
drive-command passages and requires honest bounded execution/compatibility
reporting without copying proprietary inputs. Read-only library inputs
exist, including panafz1.bin (1048576 bytes) and Road Rash (USA).chd.
No retail run has yet been made by this operator.

## Update — 13:51

Console merge finished: `026bfae`, `bc1e6bb`, `3acc324`, `f145ddc` fixed the
wgpu DisplayHandle surface error and the operator confirmed display
verification. Console (`front.console`) is landed and done.

Three quarantined jobs reviewed and merged on main in this order, each gate
rerun and passing:

- `dsp.tick_reset`: merge `f2b9fce`, commit `c47469f`. Ledger row honest
  about corpus overriding the brief and the missing DSP tick executor.
- `harness.clock`: merge conflict in `docs/ledger.md` only (stale generated
  count), resolved by rerunning `ledger-gen`; commit `dfc9c73`.
- `madam.ppmp` + cel wiring: clean merge, commit `8b716a3`. This branch's
  diff includes a new `crates/core/src/machine/cel.rs` adapter (CCB fetch →
  unpack → raster → IPS → PPMP → RAM), which covers brief 040's scope.
  **No separate `madam.cel` ledger row exists** — the cel wiring is folded
  into `madam.ppmp`'s row and notes. Do not launch a fresh brief-040
  implementer; it would duplicate this work. If a dedicated `madam.cel` row
  is wanted later, it should document/extend this same code, not replace it.

Self-test on main after all three merges, command `cargo run --offline -p
retro3do-harness --example selftest -- $HOME/ai-scratch/c3do/selftest-after-ppmp.ppm`:

```text
Stopped(UnsupportedAccess { device: Madam, offset: 1412 }): word=00000000, probe=524f4d21, failures=00, passed=00, phase=3, instructions=2248231, cycles=4493974
```

320×240 PPM, **3 distinct RGB values** (up from 1 at baseline): white
`ffffff`, black `000000`, and `003900`. This is still not a passing
self-test and not a demonstrated picture in the sense of art — it is the
cel/PPMP path producing non-black output for the first time, then the
machine stopping at a different (still unsupported) MADAM register access
8 bytes earlier than the original baseline stop. Do not oversell this as
"drawing a picture"; say plainly it is partial.

Remaining work, not yet started: player-bus DMA (043), host thread/frame/
audio (035), machine.picture (037), retail title boot (044, brief already
committed as `1f49b25`). Launch each implementer per the original task
steps, review, merge, verify gate, record routine-specific evidence.

Continue until all requested routines are reviewed and committed on main,
the final gate passes, routine-specific evidence is recorded, and the
retail compatibility row states the actual result. Do not emit
AI_DECK_DONE until that is true.

## Current operator continuation

The earlier remaining-work list is stale: quarantined jobs are already
running in `agents/host-side`, `agents/player-bus` and
`agents/machine-picture`, on their corresponding feature branches.
Runner logs are `host-runner.log`, `player-runner.log` and
`picture-runner.log` under `$HOME/ai-scratch/c3do`. Do not launch
second concurrent processes in those clones. No retail job has started.

PPMP follow-up `f0dbdf6` is included in merge `19a35f7`. Its main gate is
still running in `ppmp-followup-merge-retry.log`; verify the final line.
The first merge attempt only hit another operator's transient Git index
lock; no conflict resolution or test weakening was used. The follow-up
shares control-half selection and preserves mixed pipeline/wiring author
attribution. Decoder already applied DOVER in normal CCB runs; do not call
this a demonstrated ordinary-path bug. The exact cargo console smoke now
exits 0 in `console-cargo-smoke-verified.log`; ledger/docs record that.

The user's explicit brief-040 request still requires a dedicated
`madam.cel` row and independent corpus-based unit evidence. It overrides
the earlier checkpoint advice to skip a fresh implementer. A fresh
`agents/madam-cel` job will complete that gap using the existing adapter,
without duplicating or replacing the engine. Review new helpers/tests and
any extensions against corpus and preserve all existing behavior/tests.

Clock's isolated before/after stops are unchanged because 0x5A4 blocked the
run; integrated main now stops at 0x584 before its video waits. Do not
attribute the extra 18 instructions to clock advancement. After picture
wiring clears that earlier stop, obtain an honest comparison with/without
the clock against otherwise identical core wiring, via a quarantined
follow-up if needed. DSP elapsed tick execution remains absent, as its
ledger explicitly states. Retail compatibility reporting and final gate
are still required before completion.

## Verified integrated checkpoint

Main at `4b94701` contains console, DSP reset, video clock and both PPMP
commits; `ppmp-followup-merge-retry.log` ends with `check: everything
passes`, including mdbook. There is no pending merge. Operator main
selftest in `selftest-ppmp-integrated.log` reproduced the exact 0x584 stop:
2248231 instructions, 4493974 cycles, word=0, probe=524f4d21, phase=3,
failures=passed=0. Its PPM is 320x240, 230400 RGB bytes, three RGB values,
20480 non-black pixels (56320 black, 20321 green 0/57/0, 159 white).
The ledger's madam.ppmp notes now record this integrated evidence.

Four jobs are running, each in its own existing clone: host-side,
player-bus, machine-picture, madam-cel. Host focused mailbox/ring/worker
and launcher tests pass; full gate is still being finished. Player-bus
standalone and machine RAM/interrupt tests pass; full gate is building.
Picture has register-derived RGB/completion tests and is extending actual
VDL/channel integration; final review/gate/evidence remain pending. CEL
is completing brief 040 using the existing adapter and independent unit
coverage; its baseline is the same non-black 0x584 stop.

No retail implementer has run yet. After remaining branches are reviewed
and integrated, run brief 044, record Road Rash/panafz1 result honestly,
run the front-end demonstration headless capture, obtain clock comparison
that does not attribute earlier routing progress to the clock, and run
the final gate. Current front Runner boot preserves CPU strapping; check
big-endian board selection from Opera section 2.3.0.0 when reviewing real
BIOS/demonstration front-end runs. Do not fake pictures or title boot.

## Update — operator merge pass, 2026-11-22 (evening)

Merged into `main` from the board's fan-out (`aideck/42427f54/*`, all cut
from `fanout-base` 6cfde97) and from the agent clones, each with the gate
green:

- `cd626cd` the fan-out base itself (the C2 WIP the children were cut from).
- `ee1ff1d` **C6** — reconciled the `traced` stage (corroboration goes in
  `integration`, not a stage) and unblocked the clippy precedence gate that
  had `main` red since the C2 WIP.
- `818be38` **E4** — the blocked-status record.
- `fa16012` **C7** — the Alone in the Dark 2 row and why the compatibility
  columns are blank.
- `31cab2a` **enhance** — the Optimised profile's declared lifts
  (`enhance.dither`, `enhance.banding`, `enhance.framerate`,
  `enhance.videorate`).
- `53d1653` **`madam.cel`** — the corpus cel engine, from the agent clone
  `agents/madam-cel` (commit `cccf0da`, Codex, corpus only). This is the
  dedicated `madam.cel` row the earlier checkpoint asked for, and it
  supersedes the board's cel attempt.
- `0f7db9d` **C4** — mount a `.chd`, resolve `LaunchMe`, execute its first
  instruction (`disc.volume`, `disc.directory`, `launch.boot_launch_me`,
  `xbus.cd_rom`).
- `7013aeb` **C5** — the frames a title's own code draws (`machine.boot_title`,
  `harness.title`). The board's junk build artifacts (`lib*.rmeta`) were
  stripped from this merge.

Rejected, and why:

- **`aideck/42427f54/1`** — carries a second cel implementation whose ledger
  row names *Claude Code* as the implementer of a MADAM routine, breaks two
  existing tests (`machine::cel::tests::skipped_source_pixels_never_reach_the_framebuffer`,
  `madam::pixel::pixel_decode::formats_palettes_and_packed_controls_follow_tables`)
  and claims rows the tree does not satisfy. Its scope is covered by
  `53d1653`; its "integrated" promotions are re-examined by brief 053.
- **`aideck/42427f54/7`** — build artifacts only (a winnow toolchain), no
  source.
- **`aideck/42427f54/10`** — the same one-line clippy fix as `ee1ff1d`.
- **`feature/images-agent`, `feature/reset-agent`, `feature/boot-agent`** —
  their work is already in `main` (rows `front.image`, `front.playlist`,
  `machine.reset`, `machine.boot` all present); only their older row notes
  differ. The `agents/cbr`, `agents/hostside`, `agents/host-side`,
  `agents/machine-picture` and `agents/player-bus` clones are likewise
  already in `main`.

Parked for an implementer, not merged:

- **`aideck/42427f54/6`** — the Optimised profile's internal render surface
  (`crates/core/src/madam/internal.rs`, 448 lines). It dispatches the CEL
  command registers in `crates/core/src/machine/cel.rs`, which the merged
  corpus cel engine now also dispatches, so the two conflict in the same
  registers. Brief **051** resolves it with one dispatcher.

Measured on `main` after the merge pass, ROM self-test
(`cargo run --offline -p retro3do-harness --example selftest`):

    RomFail: word=4641494c, probe=524f4d21, failures=08, passed=17,
    phase=6, instructions=13968277, cycles=22598241

The frame is 320x240 with three distinct colours, 20480 non-black pixels
(20116 of 0/57/0 and 364 white). The machine now reaches the ROM's own
completion record and publishes a native frame; the remaining `failures=08`
are the ROM's later audio/DSP checks, not an ARM stop. This is partial
output from the cel/PPMP path — it is not a demonstrated picture, and it is
not a title booting.

Three Codex agents are running against `main` as it stands, each in its own
clone with the network off: brief **051** (internal render surface),
brief **052** (C5 with the cel engine in place — Road Rash and
`panafz1.bin`, headless, and what the title's own code actually draws) and
brief **053** (whether `madam.player_bus`, `madam.ppmp`, `sport.cbr` and
`harness.selftest` may honestly reach `integrated`).

## Update — the three agent branches landed, 2026-11-22 (late evening)

All three Codex agents finished with `check: everything passes` and were
merged into `main` after review:

- `1e0b056` **brief 052** (C5) — the title capture evidence. The agent's
  own conclusion is the honest one: the frames it captured are the BIOS's
  boot animation, not the title's own output, so `harness.title` stays at
  `unit` and nothing was copied into `assets/`.
- `e58896d` **brief 051** (internal render surface) — the Optimised profile
  draws cels at the internal source pitch, with one CEL command dispatcher
  serving both profiles; the agent's tests assert that both profiles leave
  identical RAM, VRAM, raster registers and cycle counts.
- `680a976` **brief 053** (integration stage) — `madam.player_bus`,
  `madam.ppmp` and `sport.cbr` advance to `integrated` with measured
  evidence (one player transfer, 40,960 PPMP calls, two CBR calls);
  `harness.selftest` stays `unit` because the machine never calls it. The
  evidence is in `docs/brief-053.md`. This agent's sandbox could not write
  `.git`, so the operator committed its work in the clone and merged it.

**The machine runs.** The FZ-1 BIOS boots headless with the Road Rash disc
image and draws the 3DO's own boot animation — the red diamond, the blue
cube, the gold ellipsoid and the "3DO" wordmark — 320×480, 1221 colours in
the first frame, 1114 in the rest. The frame is `assets/boot_animation.ppm`
and the evidence is in `SCOPE.md` under C2. The operator's own run of
`tools/c5-title-boot.sh` is in `~/ai-scratch/c3do/c5-main-231950/`.

**The picture then stops.** All 111 frames after the first are byte
identical: the BIOS has drawn its logo and cannot get at the disc, so no
title's code runs yet. The gap is named in the tree itself — the row
`xbus.cd_rom` says its endpoint is "not wired into the CLIO's device-0
endpoint, and therefore not reachable from the CPU". Brief **054** is that
wiring: the internal CD-ROM drive as expansion-bus device 0, reachable from
the CPU, so the BIOS's own command bytes reach the drive and the drive's
status and data bytes come back. Its gate is the measurement: does the BIOS
get past the logo, and does a frame appear that is the title's own output?

**Regression check on the internal-surface merge (operator, 2026-11-22).**
The Original profile's boot frame is byte-identical before and after the
`enhance.internal_surface` merge: `md5 a8b795da92a86447c61bc5bcd2b63e2a` for
`frame-000002.ppm` in both `~/ai-scratch/c3do/c5-main-231950/` (before) and
`~/ai-scratch/c3do/c5-after-233211/` (after). The Optimised profile's extra
rendering changes nothing the Original profile sees.

## Operator pass — 2026-11-23: brief 054 merged, brief 055 issued

**Brief 054 merged.** `cca6363` brings the quarantined implementer's branch
`feature/cd-service` (`feb14c1`, clone `~/projects/agents/cd-service`) into
`main`: the internal CD-ROM as expansion-bus device 0, reachable from the
CPU through the CLIO device window. The gate is green after the merge —
`check: everything passes` in `~/ai-scratch/c3do/check-after-054-merge.log`.
The ledger is **93 routines: 90 `unit`, 3 `integrated`**; the new row is
`drive.cd_read`.

**The operator's own baseline on merged `main`** (`tools/c5-title-boot.sh`,
Original, 600 frames, FZ-1 BIOS and the Road Rash disc):

```text
title diagnostic: instructions 128122717; cycles 252954860; complete frames 600;
drive medium reads: 0 calls, 0 bytes; mounted disc Some(0); stop None
settled frame: Some(1); settled picture differs from the first: true; steady to the end
evidence frame: 320x480, 1114 distinct colours
```

Those instruction and cycle counts are **identical** to the counts brief 054
measured on its own branch. The wiring changed nothing the BIOS does,
because the BIOS does not touch it. The boot frame is byte-identical across
three independent runs and matches the committed asset: `md5
a8b795da92a86447c61bc5bcd2b63e2a` for `frame-000002.ppm` in
`~/ai-scratch/c3do/c5-main-231950/` (before the internal-surface merge),
`~/ai-scratch/c3do/c5-after-233211/` (after it) and
`~/ai-scratch/c3do/c5-main-055-011212/` (after the 054 merge).

**Brief 055 issued** (`cfd8bbf`) to a fresh quarantined implementer:
branch `feature/cd-path`, clone `~/projects/agents/cd-path`, run by
`tools/codex-agent.sh` with the network disabled inside the sandbox. Its
method is the one the brief names — the machine observing its own bus
traffic, the corpus deciding what the registers mean. It must not read the
BIOS, disassemble it, or copy a byte of it into the tree.

**What the corpus settles, for the reviewer's benefit.** `Opera Hardware
Addresses` (1993-10-20) §2.4 gives the CPU's expansion-bus device window:
`x'0500'→x'053F'` SEL (write device # register, start a WRSEL cycle),
`x'0540'→x'057F'` POLL, `x'0580'→x'05BF'` CMDSTAT, `x'05C0'→x'05FF'` DATA,
with `x'0400'`/`x'0404'` SetExpCtl/ClrExpCtl, `x'0408'` TYPE0–4 (TYPE1/TYPE2
are the *internal* devices, TYPE3/TYPE4 the external ones), `x'040C'`
XFRCNT and `x'0410'`/`x'0414'` DIPIR1/DIPIR2. The FZ-1 guide §4-3 gives the
drive's command framing (seven bytes, operation code first, Read Data
`0x10`, Command Tag first and Status Byte last in the status FIFO) and the
connector signals. It does **not** give the Read Data parameter layout: no
LBA, logical block or MSF term appears anywhere in the guide's CD section,
and `Opera Hardware Specification` §3.14 says the CD control interface "is
now entirely a user interface concern and not part of the hardware
specification". So the corpus fixes the *framing* and the *register window*
and is silent on *which sector a read selects*. The brief asks the
implementer to say so plainly if that is the end of the road.

**Brief 055 merged.** `8107431` brings the implementer's branch
`feature/cd-path` (`a49955d`, clone `~/projects/agents/cd-path`) into
`main`. The gate is green after the merge — `check: everything passes` in
`~/ai-scratch/c3do/check-after-055-merge.log`. The agent's sandbox could
not write `.git`, as brief 053's could not, so the operator committed its
staged work in the clone and merged it.

**What brief 055 found.** The launcher grows an opt-in bus observer:
`RETRO3DO_BUS_TRACE=PATH` writes every CPU register access — cycle,
direction, address, width, value, device, offset and the delivery or abort
outcome — to a file, with the machine's own decode as the authority and no
input program inspected. The 600-frame FZ-1 run's evidence is
`docs/hardware/brief-055-bus.txt`:

- **No access to the CLIO expansion control (`0x03400400`), `SEL`
  (`0x03400500`), `POLL` (`0x03400540`), `CMDSTAT` (`0x03400580`) or `DATA`
  (`0x034005c0`) anywhere in the run**, aborted accesses included. The
  expansion bus is untouched: the BIOS does not go near the CD.
- After frame 3 the only traffic is `W 0x03400044 ← 2` — a `VInt1`
  acknowledgement, once per field.
- Before that: the BIOS's poll of `VCNT` walks the counter up to `0x80a`
  (the `F0` field set, line 10), so the corpus's "wait for `VCOUNT=10` in
  the next field" is satisfiable by the machine as it stands; `MCTL` is
  written with `CLUTXEN` and `VSCTXEN` set; `ADBIO`, `HDELAY ← 0xc6` and one
  `SET_INT0_ENABLE`; and the whole NVRAM aperture is written and read back,
  about 33,761 word accesses each way, ending at `0x0315fffc`.
- The measurement is unchanged: 128,122,717 instructions, 252,954,860
  cycles, 600 frames, zero drive reads, `stop None`, and the picture is
  still the BIOS logo.

**Brief 056 issued** (`861bc4c`) to a fresh quarantined implementer on
branch `feature/boot-sequence`: the corpus's own release-from-reset list
(Opera Hardware Specification §6.1.2) walked step by step, with the RAM
transfers to `0x10000`/`0x20000`/`0x200`/`0x28000`, the NVRAM size the
corpus settles three times over (32Kbytes, in the FZ-1 guide and §2.8.2)
against the machine's larger window and the BIOS's 128Kbyte sweep, and the
interrupt path, as the named questions. The gate is the first documented
step the machine does not satisfy.

**One discrepancy worth the next implementer's attention.** The corpus says
NVRAM is 32Kbytes; the machine maps the NVRAM window with the whole 256Kbyte
SlowBus range, and the BIOS touches about 128Kbytes of it, ending at
`0x0315fffc` — three different sizes. The FZ-1 guide also says only the
lower byte of the 32-bit word is meaningful, that writes to the upper 24
bits have no effect, and that reads of the upper 24 bits return zero.

**The deck's C7 lane landed (2026-11-23).** Commits `93c8a72`, `198b31b`,
`2ceeff8`, `8feb4c6`, `e135e75`, `3b79f12`, `a300363`: the library is now a
**checked list**, not a hand-kept table. `spec/compatibility.toml` holds the
catalogue — every title the public listing of 3DO software gives under
"Commercially released games", plus the four this project listed earlier,
and the SHA-256 of each of the twelve images it holds — `tools/compat-gen`
renders `docs/compatibility.md` from that catalogue and the measurement
records under `assets/compat/records/`, and `cargo run -p compat-gen --
--check`, now part of `./check.sh`, fails if the committed table is not what
the records say, or if a cell claims more than the tree can show: a
`Matches` claim needs a golden trace under `crates/trace`, a `Boots` claim
needs a captured frame under `assets`, and every evidence path has to exist
and be committed. Ten of the twelve held titles are measured, each in both
profiles: 600 frames, 128,146,784 instructions, **zero disc bytes read and
zero expansion-bus accesses** (select 0, poll 0, command 0, data 0, control
0), the same picture in both profiles, and the Optimised presentation the
declared transform of the Original. The table says `no` for Boots and Runs,
`not measured` for Matches, and says why. The ledger is **101 routines: 98
`unit`, 3 `integrated`**.

**A wrong claim of mine, corrected by the implementer.** I read the value
`2` written to `x'0048'` (`SetInt0EnBits`) as bit 2 and said the BIOS
"enables the expansion-bus interrupt and waits for it". The corpus's
tables say otherwise, and the brief 057 implementer found it in the PDF:
**bit 1** of interrupt word 0 is `VINT1` (bit 2 is `EXINT`), and the
disk-inserted report is interrupt **word 1, bit 1**, `DIPIR`. The BIOS
enables `VINT1` and acknowledges it once per field; it never enables the
expansion bus. The correction is recorded in brief 057, in
`docs/compatibility-measurements.md` (which had inherited my sentence) and
in the implementer's ledger notes. The corpus decides; the operator's
reading does not.
