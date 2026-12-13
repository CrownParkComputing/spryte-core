<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# Harness

## `harness.selftest`

`retro3do_harness::selftest::run(&mut machine, instruction_limit)` installs
`retro3do_core::rom::IMAGE` through `machine.boot`, which resets and starts
the real ARM. The caller supplies board population; `harness.clock` supplies
the video source before boot, replacing the incoming timing configuration.
The harness selects big-endian operation, required by *Opera Hardware
Specification* §2.3.0.0. It clears the diagnostic record after the image's
first instruction, LDR PC: reset retains RAM, and a previous PASS must not
end a new run. No peripheral completion or register readback is synthesized.

The positive instruction limit includes boot's first instruction and any
instruction stopped by unsupported hardware. Poll physical DRAM at `0x1000`
after each instruction: `0x50415353` ends with `RomPass`, `0x4641494c` with
`RomFail`. Unknown words keep running. Publication on the last permitted
instruction succeeds; otherwise report `InstructionLimit`. A core refusal
reports `Stopped(reason)` immediately. The default 16,000,000 instructions
is a host choice allowing startup and ordinary work, not measured hardware
time. The video approximation is documented below; there is no wall-clock
timeout.

Inspection uses fitted RAM directly, without CPU bus cycles, overlay
substitution or clock advancement. The report retains status, probe,
failure/passed bits, revisions, pad, phase, attempted instructions and actual
machine cycles. `Report::passed()` requires PASS, the `ROM!` probe, zero
failure bits, all five passed bits and a complete 320×240 frame. CLIO's passed
bit records the ROM's own readable-register checks: sixteen stopped timer
counts/backups, timer and interrupt set/clear aliases, stable CLIOREV and
SEMAACK's effect in SEMAPHORE. The host does not read write-only registers.

`Report::frame` contains native PEN words and resolved RGB8, both row-major,
top row first and left pixel first. Extraction freezes the actual ROM VDL
and framebuffer at termination and feeds vertical word pairs through CLIO's
functional `scanout::Scanout`. The high half belongs at `(x, even_y)`, the
low half at `(x, even_y+1)` (*Opera Hardware Specification*, p.40 diagram).
The VDL's identity CLUT, blue-LSB selection and black background resolve RGB
through CLIO's colour translation. No pixels come from the source cel.

Capture supports the diagnostic's single self-linked 320×240 VLCB, identity
CLUT and disabled interpolation. Uninitialized/unsupported lists and unmapped
memory yield a frame error separately from execution results; before drawing,
the frame is `NotDrawn`. This is a functional snapshot, including partial or
incorrect drawing, rather than a scheduler-completed frame. It supplies field
1 and visible lines 22–261, compacting woven row metadata to native 320×240
presentation input. Host snapshot timing, field selection and deinterlacing
are corpus-silent choices. No timed two-field recording, 640×480 AMY output,
interpolation or enhanced scaling is claimed. Controller/encoder documents
and synchronized captures would settle those gaps.

Run the executable example to report the result and write P6 PPM if available:

```sh
mkdir -p target/agent-tmp
TMPDIR="$PWD/target/agent-tmp" cargo run --offline -p retro3do-harness --example selftest -- target/selftest.ppm 16000000
```

The example selects an explicit RED board, 2 MiB DRAM/1 MiB VRAM, Original
profile and the video approximation below. It exits successfully only when
`Report::passed()` is true. Library callers can supply either profile; each
run replaces timing with video only. No image is fabricated when capture
is unavailable.
Inspect the PPM for `ROM TEST`, PASS/FAIL and the raw pad line: passing
dimensions do not approve the artwork. No complete-picture golden is specified;
visual requirements or an authoritative capture would settle that oracle.

### Evidence and machine findings

The ledger's standalone test,
`checks_rom_word_readback_register_evidence_and_picture_size`, uses a synthetic
publisher/frame without executing core components. It checks PASS/FAIL, probe
and CLIO-evidence corruption, dimensions, exact publication boundary and
clock-free inspection. Focused tests also cover stale/unknown words, bounds,
stops, and actual scanout against independent VRAM vectors: vertical halfword
order, corners and RGB. The existing independent ROM executor checks the
assembled program's register passages and injected faults. This is `unit`
evidence, not a successful assembled-machine claim.

The real run first exposed the ROM's `MSR CPSR_c,#0xd3`. ARM60 §4.5, Figure 15
permits immediate writes only to flags; the CPU's rejection was correct.
The ROM now reads/modifies/writes CPSR through a register, preserving reserved
bits (§4.5.2). Its source, image and independent oracle were updated.

After that correction, the historical Brief 036 run reported:

```text
Stopped(UnsupportedAccess { device: Sport, offset: 24576 })
word=00000000 probe=00000000 phase=0
instructions=2097240 cycles=4194469
frame unavailable: NotDrawn
```

This is the documented CBR refresh/reset write at `0x03206000`
(*Opera Hardware Addresses* §2.3, p.21; startup in *Opera Hardware
Specification* §6.1.2). Subsequent board work routes CBR; intermediate runs
reached later MADAM accesses. The harness preserves explicit
core stops instead of substituting fixture results. Completing unsupported
machine routes remains separate work, governed by the corresponding
controller specifications and synchronized board traces.

Brief 053's current-tree run reaches the ROM's final diagnostic publication:
`RomFail`, word `4641494c`, probe `524f4d21`, failures `08`, passed `17`,
phase 6, 13,968,277 instructions and 22,598,241 cycles; example exit 1.
The 320×240 frame contains 230,400 RGB bytes and three colours. Coverage
measures one `selftest::run` call from the example's `demonstrate` function.
`harness.selftest` stays `unit` under Brief 053: the host runner calls
`Machine::boot`/`Machine::step`, but no machine execution function calls the
runner. That incoming caller and a measured program exercise would settle
the missing condition. The existing host exercise and ROM failure remain
recorded independently. [Exact commands and evidence](../brief-053.md).

Authority: *Opera Hardware Specification* (1993-08-18), §§2.3.0.0, 3.2.4,
3.5, 3.15.5–3.15.6, 6.1.2; *Opera Hardware Addresses* (1993-10-20), §§2.3–2.4,
pp.21–24,27,33; ARM60 Zarlink datasheet §4.5 and Figure 15; SDK
`hardware_addrs.h`, ROM_ADDR; US 5,502,462, Table 1 and col.20; Brief 036.
Hardware and ARM passages were checked directly in the corpus PDFs.

## `harness.clock`

Before boot, the self-test installs `Timing` with video enabled and no timer
source. *Opera Hardware Specification* (1993-08-18) §2.2, p.15 gives AMY's
nominal NTSC V25M as 24.5454 MHz, twice the 12.2727 MHz pixel clock, with
1560 video clocks per horizontal time. Section 2.2.1, p.16 gives the ARM
memory interface as 12.5 MHz: one reported CPU/MCLK cycle is 80 ns, or two
40 ns system ticks. The nominal video period is therefore
`12_500_000 / 24_545_400 ≈ 0.509260391` CPU cycles (40.740831 ns).

The machine advances one H count per positive integer period. Choose the
closest representable period, `ceil(0.509260391) = 1` CPU cycle, rather than
refuse. This produces an 80 ns/12.5 MHz counter clock, approximately 49.1%
slower in frequency than nominal, outside the stated GenLock range. It is
a deliberate functional approximation. The slack-timer integer-relationship
suggestion does not specify CPU/video synchronization. A synchronized capture
of HCNT/VCNT against the CPU clock, or a complete clock-domain specification
including AMY and stretched CPU cycles, would settle the actual relationship
and phase. PAL, GenLock tracking, faster CPU clocks and memory wait-state
corrections are outside this routine.

The brief locates counter limits in §§3.15.5–3.15.6; the PDF actually gives
them in §2.5, p.29. CLIO retains H=0..1800, restart window 1400..1800 and
V=4..2047, restarting itself when sync is absent. No AMY sync is generated,
so the existing model advances V after 1801 H counts; the nominal 1560-vclk
line is not synthesized. The legacy `VideoTiming` hints are 1560 counts per
line and 2048 possible eleven-bit V encodings. The current machine ignores
both; 2048 is not a claimed field length. Section 3.2.1, pp.34–35 leaves
pipeline delays unsettled. Sync phase, field cadence, terminal edges and
interlace require complete clock/encoder specifications or synchronized
counter/sync captures. No core or ROM files change.

Each valid run replaces incoming timing with video only, rephasing the
source and setting `timer_period=None`; the API exposes no timing getter.
The corpus supplies neither a harness timer frequency nor a caller-override
contract. Those choices need a timer-clock specification and an explicit
harness configuration requirement. A zero instruction limit still refuses
before mutation; otherwise timing installation precedes boot validation.

The standalone test
`supplies_corpus_video_period_before_boot_and_advances_rom_counters` uses
the harness's synthetic target and independent counter arithmetic. It
checks period=1, configuration before boot, H movement during boot, V=10
followed by V=11, and exact completion at 4201 attempted instructions and
12607 cycles. ARM, bus, CLIO, DSP and raster execution are not its oracle.
The 1801-edge terminal convention follows the existing CLIO model; its
hardware uncertainty remains recorded under `clio.video_counters`.
Temporary mutations to period 2 and to omit clock installation both fail
the named test; production code was restored before the gate.
A separate direct boot smoke check observes actual HCNT 0→7 and VCNT 4→4
after one instruction/seven cycles, confirming that the installed source
reaches CLIO (`target/harness-clock-evidence/clock-smoke.log`).

Before/after evidence for this branch is in
`target/harness-clock-evidence/{before,after}.{log,ppm}`. Both runs report
exactly:

```text
Stopped(UnsupportedAccess { device: Madam, offset: 1444 })
word=00000000 probe=524f4d21 failures=00 passed=00 phase=3
instructions=2248213 cycles=4493942
frame=320x240 distinct RGB values=1
```

The clock does not resolve that existing unsupported access at
`0x033005a4`. Both commands exit 1; neither publishes PASS/FAIL. The frames
are captured diagnostic RAM, not proof of a completed drawing or successful
ROM run. The unchanged stop prevents this run from demonstrating the later
counter waits; the named independent test covers their clock prerequisite.
Implementing the missing MADAM route is outside this brief.

## `harness.title`

A title that boots shows a picture of its own; a machine that never reaches
the disc keeps the picture it started with. `retro3do_harness::title` turns a
capture into that distinction and nothing more: it compares the frames the
launcher presented, byte for byte, and reports the first run of equal frames
as a settled picture.

Three equal frames settle the picture; two do not, because a single repeated
frame can be the tail of an animation. The analysis reports where the picture
first changed, where it settled, whether the settled picture is one the
machine did not start with, whether it stayed still to the end of the capture
and whether the last frame differs from the first.

The still run that counts is the first one showing a picture the machine did
not start with. The opening picture is itself held still for many frames, so
the first still run is usually the machine's own, not a title's; a sequence
that never changes has no such run at all, which is what a stalled machine
shows. Whether the picture then stays still to the end of the capture is
reported separately, because a title that animates its own screen has still
reached its screen.

The verdict is evidence, not a claim about the picture: a boot animation
changes the picture too, so only the operator, looking at the kept frame and
at the drive reads the launcher reports, can say what the picture shows.

The comparison is exact: no digest, tolerance, scaling or interpolation
stands in for the captured image, and the frames are read in the capture's own
file order. A "latest" copy repeats the last frame, so it is not counted as
a frame the machine presented. The routine reads only captured frames. It
never reads ROM or disc bytes, never names a title and never states what a
picture shows; that claim is the operator's, made from the kept frame.

Authority: [SCOPE.md](../../SCOPE.md), milestone C5 (First title boots) and
its gate - the Boots column filled for a title with a captured frame beside
it; Brief 044, machine.boot_title, Constraints and deliverables; Brief 033,
front.main, What it does (headless capture).
Evidence: [harness.title ledger row](../ledger/harness.md#harness.title).

The milestone runs end to end through `tools/c5-title-boot.sh`, which runs the
existing headless launcher with the caller's BIOS and disc and no
intervention, then `crates/harness/examples/c5-title-boot.rs` over the
captured frames:

```sh
tools/c5-title-boot.sh ~/3do-library/bios/panafz1.bin \
  "$HOME/3do-library/games/Road Rash (USA).chd" target/c5-title-boot 600
```

The launcher prints the machine's own observations - executed instructions,
core cycles, complete frames, mounted-drive medium reads and the terminal
stop - and the analysis prints the settled picture. The named test proves the
rule on synthetic frames: an animating sequence has no settled run, a still
picture after the animation is found at its first frame and differs from the
first, a picture that never changes is not a new screen, two equal frames
are not settled, a picture that changes again is not steady to the end, an
empty capture reports nothing, a capture directory is read in capture order
and a "latest" copy is not counted as a frame the machine presented. A
capture that holds its opening picture still and then draws a different
picture reports the later picture as the settled one, which the earlier rule
mistook for the machine's own.

Brief 052 was run on 2026-11-22 in this clone. The cel engine and C4 launch
seam are present. Road Rash (USA)'s supplied CHD matched SHA-256
`732b88ee6a8b5239702976fa147873f36be4688dc1da9de77a7f2555831ffd17`;
the supplied BIOS was 1,048,576 bytes. Both were opaque input programs.
Exact headless Original run command, with a previously absent output directory:

```sh
TMPDIR="$PWD/target/agent-tmp" bash -o pipefail -c 'tools/c5-title-boot.sh <library>/bios/panafz1.bin "<library>/games/Road Rash (USA).chd" target/c5-road-rash-original-20261122 600 original 2>&1 | tee target/c5-road-rash-original-20261122.log'
```

The BIOS launcher reported 128,122,717 instructions, 252,954,860 cycles,
600 complete frames and 600 captures, mounted disc `Some(0)`, zero
mounted-drive read calls/bytes and `stop None`. The host frame limit ended
the run. Launcher exit 0 says the bounded capture completed; it does not
establish a title boot. Demonstrated title-drawn frames: **zero**.

The only picture change was at frame 2. Frames 2–600 are byte-identical;
the analyser's `settled frame: Some(1)` is zero-based. Its
`settled on a new picture: true` describes pixels, not their attribution.
After adding cumulative instruction/cycle diagnostics for each completed
frame, a short replay timestamped that change:

```sh
TMPDIR="$PWD/target/agent-tmp" bash -o pipefail -c 'tools/c5-title-boot.sh <library>/bios/panafz1.bin "<library>/games/Road Rash (USA).chd" target/c5-road-rash-original-20261122-timestamps 3 original 2>&1 | tee target/c5-road-rash-original-20261122-timestamps.log'
```

All three replay frames match the corresponding long-run frames byte for
byte. Frame 1 completed at 3,029,702 instructions / 5,976,619 cycles;
frame 2 at **3,266,865 instructions / 6,388,938 cycles**; frame 3 at
3,476,043 instructions / 6,801,255 cycles. Thus frame 2 is the first
observed final picture, unchanged through frame 600. This is the count at
completed scanout, not the instruction of an unobserved framebuffer write.
The three-frame replay alone lacks three equal new frames; the long run
supplies the settled-picture evidence.

The last frame, `target/c5-road-rash-original-20261122/frame-000600.ppm`,
shows the vertical 3DO startup logo on a near-black background, not a Road
Rash screen. It is 320×480 RGB8 with **1,114 distinct colours, zero exact
black pixels and 153,600 non-black pixels**. Here black means RGB(0,0,0):
132,928 pixels are the near-black background RGB(1,1,1), leaving 20,672
other pixels. These counts come directly from the P6 RGB triples, with a
lossless PNG used for visual inspection. The last frame and settled
`frame-000002.ppm` both have SHA-256
`1585e74403e271dba55906ed057f65f61dd8b7c336295c917fb0e42ab08cd7be`.
The facts are retained in `target/c5-road-rash-original-20261122-facts.txt`.

The existing direct C4 capture example was also run, separately from the
RED-board BIOS launcher. It selects Original, GREEN MADAM/CLIO,
big-endian, and its existing nominal timer/video clocks:

```sh
TMPDIR="$PWD/target/agent-tmp" bash -o pipefail -c 'cargo run --offline -q -p retro3do-front --example c5-title-capture -- --disc "<library>/games/Road Rash (USA).chd" --out target/c5-road-rash-title-original-20261122-exact --frames 600 --cycles 200000000 2>&1 | tee target/c5-road-rash-title-original-20261122-exact.log'
```

That run reported boot instructions=1, cycles=3, then **199,999,871 total
instructions, 200,000,000 total cycles, zero published frames, zero captured
frames and stopped=None**. Totals include boot. The host cycle bound ended
the run. No title picture was published: last frame, settling instruction
count, colours and non-black pixel count are absent. No all-black frame is
inferred or manufactured. An earlier uninstrumented run in
`target/c5-road-rash-title-original-20261122` also published/captured zero
frames; its cycle count excluded boot and is not used for these totals.
The example now observes one instruction at a time to retain intermediate
published frames and their cumulative counts, and uses the existing
file-backed decoder to avoid eagerly decoding the entire disc. These are
host observation choices; they do not change hardware behavior.

Neither run reported an unsupported operation, so there is no
`UnsupportedAccess` device/offset to map and no stopping operation to
implement in a subsequent routine. The direct C4 seam supplies the resolved
entry through the ROM-aperture boot path, without real title RAM placement
or a BIOS/kernel/DIPIR launch environment. A corpus loader contract would
settle those omissions; the observations do not establish why the title
path produced no picture. Panasonic FZ-1 Technical Guide (US), §4-2 and
§4-3-1–4-3-3, printed pp.4-3–4-8 / PDF pp.25–30, supplies OSA/CD bus roles,
seven-byte command framing except Abort, opcodes and FIFO response lengths.
It does not supply complete Read Data parameter/status semantics or a title
launch contract. No missing hardware was implemented; board traces remain
necessary to settle timing fidelity.

The source PDFs also correct two brief references: Opera Hardware
Specification §6.1.2's reset-fetch statement is on printed/PDF p.112,
not p.113, and §3.14 on p.77 explicitly leaves CD control outside that
hardware specification. Big-endian operation is specified by §2.3.0.0,
p.19. Input programs provide observations, never hardware authority.

`harness.title` remains **unit** because neither path captured a title's own
output. All captures, logs and the PNG preview remain under `target/`;
nothing was copied into `assets/`. The existing named synthetic test
continues to check the comparison rule; it does not substitute for C5
integration evidence.

## Bundled ROM audio check on November 29

The same 16-million-instruction budget and Original-profile harness gave
the following results. Each run reached phase 6 and produced a 320×240
frame. Both Git revisions contain identical ROM bytes.

| Source and ROM | Result | Fail / pass masks (hex) | Instructions | CPU cycles |
|---|---|---|---:|---:|
| `bc050ff`, checked-in ROM | PASS | 00 / 1f | 8,977,921 | 14,752,449 |
| `978879d60a33`, same ROM | FAIL | 08 / 17 | 13,968,270 | 22,598,231 |
| `978879d60a33`, test copy with two stores exchanged | PASS | 00 / 1f | 8,977,865 | 14,752,361 |

In `rom/rom.s`, the audio routine writes 1 to the primary DSP run enable
and then pulses DSPPRST1. The non-cyclic reset now clears that enable,
as specified in WO 94/16383 pp.20–21. The ROM subsequently waits for a
DSP echo. In an isolated copy, placing the reset store before the enable
store and rebuilding with `./rom/build.sh` restored all five check bits.
The checked-in retail checkpoint retains the original diagnostic.
[Reset derivation and regression test](../ledger/dsp.md#dsp.noncyclic_control)

Reproduce the checked-in result from the repository root. The example
returns exit code 1 when the ROM reports FAIL. The project gate checks
that the assembled image matches its source and runs the harness tests.
This command additionally executes the whole ROM.

```sh
mkdir -p target
out=$(mktemp -d "$PWD/target/selftest.XXXXXX")
cargo run --offline --locked -q -p retro3do-harness --example selftest -- "$out/selftest.ppm" 16000000
```
