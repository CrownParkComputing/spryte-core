<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# HANDOVER — cleanroom-3do

> **Repository split.** This document was written when everything was one
> tree. The emulation core, the ledger and the clean-room record are now in
> this repository (spryte-core); the front end, the library, the compatibility
> measurement records and the iOS app are in
> [spryte](https://github.com/CrownParkComputing/spryte). Paths below under
> `crates/front`, `crates/library`, `crates/spryte-ios`, `tools/compat-gen`,
> `assets/` and `ios/` are in that repository. The licence discussion in this
> document is provenance policy, not distribution terms; see
> [LICENSE](LICENSE).

A 3DO Interactive Multiplayer emulator written from published specifications
only, under a clean-room process that is meant to be checkable by a third
party rather than asserted.

This document is the handover: what the project is, what state it is in, the
rule that governs every line of it, the procedure that carries the rule out,
and the specific work that is outstanding. Read §1 before anything else — it
is the standard, and it is not negotiable.

| Item | November 29 check-in |
|---|---|
| NAS source | `<library>/emulator/source/cleanroom-3do`, branch `debug-window` |
| Development clone | `$HOME/cleanroom-fmv-next`, branch `investigate-fmv-audio-20261128` |
| Tested code | Killing Time DSPP input refill and the MADAM CEL destination fast path, following `ebe0ae0` |
| Gate | `./check.sh` passed 556 tests. The manual Need for Speed multi-scale probe was ignored. |
| Provenance | 124 ledger rows. 119 at unit stage, four integrated, one at specification stage. Both repositories have no configured remote. |

For the route from frozen movies to an interactive cockpit, start with the
[development history](docs/journey.md#retail-playback-and-input). The
[current status](docs/state-of-the-machine.md) distinguishes the three
November 28 replays from the older twelve-disc survey. Section 5 below
gives the remaining work and section 10 gives the launch and test commands.

---

The [Killing Time intro checkpoint](docs/state-of-the-machine.md#killing-time-intro-decoding-november-29-2026) traces the DSPP input refill to the movie's luma and chroma words. [Brief 087](agents/briefs/087-dspp-eiram-refill.md)

The [stock-clock release measurements](docs/state-of-the-machine.md#stock-clock-release-performance-november-29-2026) compare the plain and profile-guided builds with exact guest replay parity. The [intermittent blackout investigation](docs/state-of-the-machine.md#road-rash-intermittent-blackout-investigation-november-29-2026) records the separate native and GUI evidence.

The NAS launcher runs `9dc3c37`. The [desktop pacing experiment](docs/state-of-the-machine.md#road-rash-desktop-pacing-experiment-november-29-2026) is checked in on `research/road-rash-field-pacing-20261129` at `2e2ab46`.

The [Road Rash motion and FPS checkpoint](docs/state-of-the-machine.md#road-rash-motion-and-presented-fps-november-29-2026) records the desktop field correction and the 2× CEL race replay.

The [Original Vulkan upload checkpoint](docs/two-products.md#original-vulkan-upload-checkpoint-november-29) records the smaller progressive-field upload, exact offscreen readback and host packing results.

The [Road Rash desktop sound diagnosis](docs/state-of-the-machine.md#road-rash-desktop-audio-under-load-november-29-2026) matches the guest DAC to submitted PCM and compares direct and pitch-preserving playback in both the SDL queue and the PipeWire monitor. [Brief 085](agents/briefs/085-road-rash-desktop-audio.md)

The [DSPP throughput checkpoint](docs/state-of-the-machine.md#road-rash-dspp-throughput-november-29-2026) records the zero-shift fast path and exact picture, PCM and state comparison. [Brief 086](agents/briefs/086-dspp-zero-shift.md)

The [Road Rash desktop audio checkpoint](docs/state-of-the-machine.md#road-rash-desktop-audio-continuity-november-29-2026) records how leaving SDL playback running reduced audible gaps during the Original race.

The [Road Rash race-speed checkpoint](docs/state-of-the-machine.md#road-rash-race-speed-and-sound-november-29-2026) records stock-clock throughput, audio queue drains and a retail replay through The City.

The [Road Rash graphics checkpoint](docs/state-of-the-machine.md#road-rash-city-scenery-and-scrolling-credits-november-29-2026) identifies the shared cause of black city scenery and see-through credits and records the matched captures.

The [Original profile playback checkpoint](docs/state-of-the-machine.md#original-profile-at-regular-speed-november-29-2026) records the NTSC and MADAM corrections, three retail comparisons, and regular-speed Road Rash measurements.

The November 29 desktop rendering update adds live Original/Optimised switching
and display-native 4:3 output in Optimised. The two-profile Road Rash replay
compares native pictures, sound, RAM and cycle counts. The movie-field replay also checks the actual Optimised pictures against the following field. [Settings and reproduction](docs/two-products.md#comparing-the-desktop-profiles)

## 1. The standard: 100% clean-room

This tree is a new implementation, written from the 3DO
Company's own published material, with the provenance of every routine
recorded where a reviewer can check it.

**"100% clean-room" means, precisely, all seven of these. A routine that
breaks any one of them is a defect in this project, and the fix is to rewrite
the routine — not to argue about it.**

### 1.1 The corpus is the only input

An implementation may be written **only** from:

- the documents listed in `spec/authorities.md`, and
- measurements taken from real 3DO hardware, recorded under `crates/trace`.

Everything else is out of bounds. See `spec/authorities.md` for the list and
`corpus/README.md` for what is vendored.

### 1.2 Forbidden, exhaustively

- Source code of any other 3DO emulator, in any language, including this
  organisation's own earlier cores.
- Disassembly or decompilation of any other emulator.
- Binaries or data from another emulator.
- **Measurements of another emulator's behaviour.** These describe an
  implementation, not the hardware.
- Any ROM or binary from a commercial 3DO title, as a source of behaviour.
- An issue thread, forum post or wiki page that quotes another emulator's
  code.

**Discussion is allowed; source is not.** A forum post saying "register
0x17F0 returns a pseudo-random value" is a fact about hardware and may be
used, cited as an observation. A forum post quoting the generator that
produces it is another implementation and may not be used.

The 3DO Company's own **SDK library and OS source is not corpus either.** It
is the Company's implementation, not a description of the hardware; copying it
would raise the same question this project exists to answer. Only the SDK's
*headers* and developer documentation are corpus.

### 1.3 The oracle is the documentation

The patents, the SDK headers, the Opera Hardware Specification and Address
documents, and ARM's architecture documentation say what the machine does.
That is what decides every routine's behaviour, and every routine cites the
passage its behaviour comes from.

Where the corpus is **silent**, the routine does not fill the gap from
memory or from another implementation. It:

1. says so in the ledger row's `notes`,
2. says what would settle it, and
3. chooses a behaviour deliberately, on purpose, and records the choice.

Where the corpus is silent **and** no title exercises the behaviour, the
routine stops at `unit` and says so. An honest gap beats a guess. This is the
only sanctioned way to choose, and the choice must be visibly the project's
own — never a match for a published implementation.

The three sensitive routines — the DSPP noise generator, the DSPP input FIFO
read, and the CLIO random source behind `0x003C`/`0x17F0` — are the
routines most easily derived from another implementation. `dsp.noise`
is the sensitive one: the corpus fixes the register's width and that
successive reads differ, and is silent on the algorithm. This project chose a
16-bit maximal-length Galois LFSR (polynomial x¹⁶+x¹⁵+x¹⁰+x⁵+1, mask
`0x8029`, seed `0x6B2D`) by a rule stated in the row so a reviewer can
reproduce it, and it was not checked against any implementation.

### 1.4 Quarantine: the implementer must not have read the original

> The implementer of a routine must not previously have read an
> implementation of that routine.

This is the part that is easy to get wrong and impossible to prove
afterwards, so it is carried structurally:

- Each routine is assigned to an implementer before work starts.
- The implementer is given a **brief** — `agents/BRIEF.md` and
  `agents/briefs/NNN-*.md` — carrying the specification text and the
  interface requirements, and nothing else.
- Implementers are fresh agents working in **their own clone** on their own
  branch, under a sandbox with the **network turned off** and write access
  limited to their own copy. They cannot see another implementer's branch
  and cannot fetch another emulator's source.
- **The maintainer (Jon) is ineligible** for the DSP, CLIO and MADAM
  routines: the maintainer has read earlier code for them. The maintainer reviews provenance and structure; the maintainer does
  not write those routines. Neither does any agent that has seen that code.

The November 23 roster below covers the first 101 rows. Current attribution and
clone paths are recorded per routine in [the ledger](spec/ledger.toml).

| Implementer | Rows | Standing |
|---|---|---|
| OpenAI Codex (gpt-6.1-sol), corpus only | 76 | eligible for corpus work |
| Claude Code (Anthropic), corpus only | 10 | eligible for corpus work |
| The C7 sessions (Claude Opus 5), project's own documents only | 8 | enhancements; **not** corpus-only — see the ledger |
| Corpus-only session | 2 | eligible |
| Clean-room subagent (corpus-implementer) | 2 | eligible |
| OpenAI Codex (GPT-5), corpus only | 1 | eligible |
| Mixed (Claude Code / Codex), corpus only | 2 | eligible |

**Keep the roster honest.** The ledger records the implementer for every
row; a row that cannot name an eligible implementer is not done.

### 1.5 One row per routine, and the gate enforces it

`spec/ledger.toml` carries one row per routine that implements observable
behaviour. Each row names the authority, the licence and its basis, the unit
test, the corroboration, the implementer, the date, and the gaps.

Stages are exactly four, and they follow the derivation, not the hardware:

| Stage | Means | Evidence required |
|---|---|---|
| `todo` | not started | — |
| `spec` | behaviour identified | a citation to the passage that states it |
| `unit` | implemented from that passage | a unit test that asserts what the passage states |
| `integrated` | used by the rest of the core | another module refers to it |

`traced` is **not** a stage. A golden trace and a title running are both
*corroboration*, recorded in the row's `integration` field; they never
advance a stage.

Licensing: the tree is GPL-3.0-or-later. A file may carry MIT **only** when
the ledger records that it was written from the corpus alone, with no
third-party source consulted. Code derived from a patent or a published
interface description is the author's own work; code that is a *port* of
somebody else's expression is not, whatever the specification says. All 120 rows at this checkpoint read `licence = "MIT"` with an explicit basis.

### 1.6 Two products from one core

The project ships two machines from one codebase, and both are held to the
clean-room rule.

- **The standard 3DO (Original profile).** The machine the 3DO Company
  built, exactly as its own documents describe it. Every instruction, cycle
  count and register access. Slow, and exactly right.
- **The enhanced 3DO (Optimised profile).** The same machine as if built
  today: a higher-resolution internal render surface, reconstruction for the
  display it is on, an overclock where the software cannot observe it, and
  lifting of hardware-forced compromises. Every difference is declared in the
  ledger and the compatibility list.

> The emulated hardware's behaviour is fixed. An optimisation may change how
> the work is done; it may never change what the hardware does.

Source pixels, program-selected colours, VRAM, registers and program-visible
timing are unchanged under Optimised. It may render more and run faster; it
may not tell the game a different story.

**Neither product may look at another emulator.** The enhanced 3DO's
presentation is new work by this project, specified in this repository, and
an implementer of an enhancement is held to the same quarantine as an
implementer of a routine.

---

## 2. Earlier checkpoints, November 23–27

This section preserves the baseline measurements and the corrections made
during those runs. Section 5 and the [November 28 retail results](docs/state-of-the-machine.md)
give the current state of audio, race rendering and desktop playback.

Measured on `main` at `386638f` on 2026-11-23, by running the gate.

**The gate is green.** `./check.sh` ends `check: everything passes`, with
`cargo fmt`, `cargo clippy -D warnings`, 320 passing tests, the ledger check,
the generated-pages check, the compatibility check, the ROM image check, and
`mdbook build`.

| | |
|---|---|
| Ledger routines | **101** — 98 `unit`, 3 `integrated`, 0 `spec`, 0 `todo` |
| Authority kind | 44 `hardware`, 42 `derived`, 15 `patent` |
| Tests | 320 passing across the workspace |
| Core | 43 Rust files, 28,005 lines (workspace: 77 files, 39,967 lines) |
| Briefs written | 58, in `agents/briefs/` |
| Compatibility catalogue | 247 titles in `spec/compatibility.toml`; 12 measurement records in `assets/compat/records/` |
| Golden traces | **none.** `crates/trace` holds the format and the reader only. |
| Branches | 53 `feature/*` branches, 9 `aideck/*` fan-out branches; 13 worktrees, 8 of them under `$HOME/projects/cr-*` |
| Implementer clones | `$HOME/projects/agents/<name>` |
| Implementer logs | `$CODEX_LOG_DIR` (default `$HOME/ai-scratch/codex`) |

### Paths exercised at the baseline

- The ARM60 core, MMU and exception model are implemented and unit-tested
  per instruction class.
- The bundled ROM self-test executes to completion under the harness and
  publishes a native frame: `RomFail`, failures `08`, passed checks `17`,
  phase 6, 13,968,277 instructions, 22,598,241 cycles. The failure is the
  ROM's own later audio/DSP check, not an ARM stop.
- The FZ-1 BIOS boots headless and draws **the 3DO's own boot animation** —
  the red diamond, the blue cube, the gold ellipsoid, the "3DO" wordmark —
  from the BIOS's own code, captured as `assets/boot_animation.ppm`. 111
  frames captured, 320×480, 1221 distinct colours on the first frame.
- CLIO, SPORT, MADAM (CCB, pixel, raster, frame, PPMP, cel, player bus),
  OMA, VDLP, XBUS, the drive, the front end and the compatibility tooling
  are implemented with unit evidence.

### Faults observed in the earlier runs

- **Superseded 2026-11-26: titles do boot now.** The paragraph that stood
  here said no commercial title boots and that the machine never reads the
  disc. That was measured on `main` before the boot-path work on
  `debug-window` landed; re-measuring the same twelve discs on
  `debug-window` contradicts it, so it is replaced rather than kept.

  **Superseded again 2026-11-27: nine of the ten mountable discs now put
  moving pictures on the screen.** Four that were black after the BIOS
  logo — BattleSport, both Alone in the Dark titles and Flashback — and
  Road Rash, which froze on one frame, were all waiting on the DSPP:
  AUDLOCK was unimplemented, the DSPP slept after seven instructions, and
  nothing depending on the audio folio's clock could proceed. The table
  below is the state before that fix; [the book](docs/state-of-the-machine.md)
  carries the current one.

  **What the twelve held discs did, measured 2026-11-26, 900 frames each,
  Original profile, FZ-1 BIOS (`panafz1.bin`):**

  | Disc | Outcome |
  |---|---|
  | Battle Chess | 3DO logo → Interplay logo → **its own title screen** |
  | Killing Time | **title and copyright screen** |
  | PGA Tour 96 | **its own title screen** |
  | Wing Commander III disc 1 | **renders its intro** |
  | Road Rash | 3DO/EA logos → **its intro movie plays**, with the defect below |
  | Need for Speed | stops at **its own red NVRAM warning banner** |
  | Alone in the Dark | black after the BIOS logo |
  | Alone in the Dark 2 | black after the BIOS logo |
  | BattleSport | black after the BIOS logo |
  | Flashback | black after the BIOS logo |
  | Doom | **the file is not a disc image** (see below) |
  | Wing Commander III disc 2 | **the file is truncated** (see below) |

  Five of the ten mountable discs reach their own drawn content. The disc is
  read: Road Rash takes 16.3 MB off the medium over 3,433 reads.

- **Two of the twelve files are damaged, and that is a media problem, not a
  core one.** `Doom (USA).chd` has no `MComprHD` header at all — 102,431,719
  bytes of headerless high-entropy data, so it is not a CHD. `Wing Commander
  III … (Disc 2).chd` has an intact header whose hunk map starts at offset
  545,367,610, in a file of 71,778,047 bytes: it is truncated to about an
  eighth of its size. Both need re-acquiring. `front.image` now says which of
  the two it is instead of reporting `invalid data`.

- **Four titles stall in the same place, and the signature is specific.**
  Alone in the Dark (both), BattleSport, Flashback and Need for Speed settle
  into a poll loop on the CLIO expansion window. Measured over 4,000 quanta:

  | | bus cycles | device selections | cycles per selection |
  |---|---|---|---|
  | Battle Chess (draws) | 104,494 | 11,281 | 9 |
  | Flashback (black) | 756,825 | 24,040 | 31 |
  | Need for Speed (banner) | 937,797 | 5,475 | 171 |

  While it polls: the drive holds no command and both its FIFOs are empty,
  medium reads have stopped, the CEL engine is idle, and only 2 bus cycles in
  the whole run were denied, so this is not device enumeration. The DSP runs
  and `VINT1` keeps firing, so the kernel is alive and idling — it is waiting
  on something the drive path never delivers. `INT0` bit 2 (`EXINT`,
  expansion bus, level sensitive) is **enabled by the title** but never
  asserts, because the endpoint's own per-FIFO interrupt enables (host poll
  D0–D2) are never set by the guest. Whether that is the cause or another
  symptom is not yet established; it is the next thing to settle.
  The counters are in the debug window (F10) as they happen.

- **Road Rash's intro movie plays, then freezes with the rest.** Frames
  700, 760, 820 and 900 are byte-identical, so the picture stops at about
  frame 700 and what looked like smearing is one frozen motion-blurred
  frame. This is the same stall as the four titles above, not a separate
  defect.

  A colour fault was suspected here and is **not established**. That frozen
  frame reads magenta (mean R 125.7, G 54.5, B 143.8), but green carries its
  full 8-bit range across 249 distinct values to 255, so no channel is being
  truncated, and every other title measures balanced or legitimately warm.
  The corpus cannot say what a movie should look like, and §1.2 forbids
  settling it against another emulator, so it stays an open question rather
  than a claim.
- **AUDLOCK was missing, and it is now implemented.** A title that uses
  the audio folio writes AUDLOCK (DSPP address `3EBh`, MSB sets) and zeroes
  its reload register, which disables the down counter: "if the value in
  reload register 336 is zero, cycling is disabled" (WO 94/16383 pp.19-20).
  It is then relying on the other cyclic reset, "an externally supplied
  AUDWS signal... known as audlock", which the Opera Hardware Specification
  §3.13.1 p.73 names as the audio left/right clock edge, selected by
  AUDLOCK. The tree implemented only the down counter, so the DSPP ran its
  program once, slept, and never woke: **7 instructions for a whole run**.
  With the edge wired, Battle Chess runs 19,534,588 DSPP instructions over
  the same 2,500 quanta. Covered by a board-level test that asserts one
  instruction without audlock and a restart every sample with it.

- **Audio before the FIFO fixes.** The silent runs showed different DSP
  activity in each title over 2,500 quanta:

  | | DSPP ins | channel reads | non-zero reads | audio writes | non-zero |
  |---|---|---|---|---|---|
  | Battle Chess | 19.5M | **0** | 0 | 1,441,510 | **0** |
  | Road Rash | 40.5M | **0** | 0 | 1,251,664 | **0** |
  | Killing Time | 69.9M | 2,905,684 | **507,426** | **2,500** | 0 |

  Two different shapes. Battle Chess and Road Rash reach the output latches
  every sample but never read an input FIFO, so there is nothing to mix.
  Killing Time does the opposite: it reads millions of real, non-zero
  sample words — which proves the whole RAM->DMA->FIFO->program path
  works — and then hardly ever writes the output. Both end at
  `EO 0x3FE/0x3FF == 0`. Whether the first pair are running a voiceless
  program or reading their inputs through an address this tree classifies
  elsewhere is the next thing to settle; `examples/dsp_probe` reports all
  of these counts.

  Note for whoever picks this up: the program's moves to EO go through
  `<Dsp as DataMemory>::write`, not the arithmetic `DspDataPort`. Counting
  in the latter reports zero audio writes no matter what the program does.

- **`Matches` is `not measured` for every title**, and must stay there until
  real FZ-1 traces exist. `compat-gen` refuses to make the claim without a
  trace file.
- The original ROM self-test failed check `08`. The November 27 run passed
  all five checks (`RomPass`, `failures=00`, `passed=1f`; handover at
  `bc050ff`).
- **C6 title boot testing is complete for all 12 held discs.** C7 remains
  open. The [compatibility report](docs/compatibility-measurements.md)
  links the per-disc records and distinguishes both mount failures.

---

## 3. The procedure

### 3.1 Write the brief

One routine per brief, in `agents/briefs/NNN-slug.md`, following the template
in `agents/BRIEF.md`. The brief carries the specification text, the citation,
the interface the rest of the core expects, and the constraints. **The brief
is the evidence** — an uncommitted brief is a brief nobody can check.

### 3.2 Run the implementer

```bash
tools/codex-agent.sh feature/<module>-<slug> agents/briefs/NNN-slug.md "extra instruction"
```

The runner clones the tree to `$HOME/projects/agents/<name>`, creates the
branch from `origin/main`, composes the prompt from the brief plus
`agents/PROMPT.md`, and runs Codex under `-s workspace-write` with
`network_access=false` and `approval_policy=never`. The implementer commits
on its own branch and does not merge.

Use `CODEX_PROMPT_ONLY=1` to print the prompt without running it, and
`CODEX_LOG_DIR` to steer logs.

**Never use `/tmp`** — it is a small tmpfs on this box and a full one kills
every tool call. Use `TMPDIR="$PWD/target/..."` inside the repo.

### 3.3 Review, then merge

The operator is a reviewer, not an implementer. Read the diff against the
cited passage, not against your memory of the hardware.

```bash
tools/merge-agent.sh feature/<module>-<slug>          # merges, regenerates, runs the gate
# conflicts: crates/core/src/lib.rs, spec/ledger.toml, docs/ledger/*.md (generated)
tools/merge-agent.sh --finish                          # after resolving by hand
```

The usual conflicts are `crates/core/src/lib.rs` (each implementer adds its
module) and `spec/ledger.toml` (each adds its rows). Resolve by hand, keep
both sides' rows, then regenerate.

### 3.4 The gate

```bash
./check.sh            # format, lint, tests, ledger, generated pages, compat, ROM, book
./check.sh --quick    # skip clippy and mdbook
```

`cargo run -q -p ledger-gen -- --check` is the provenance gate: it fails if a
row claims a test that does not exist in the tree, if a row names a trace
that is in neither `crates/trace` nor the compatibility list, if a row
reaches `integrated` without its module being used by another module, if a
row has no module page, or if the generated pages are stale.

### 3.5 The deliverable from an implementer

1. The implementation, in the files the brief names.
2. The unit test the ledger row names — asserting what the cited passage
   states, failing if the implementation is wrong, depending on nothing else.
3. The ledger row: `status`, `unit_test`, `implementer`, `date`, and `notes`
   recording every gap the corpus does not settle.
4. A module page at `docs/modules/<module>.md`, and an entry in
   `docs/SUMMARY.md` when the module is new.
5. Everything committed on the branch.

**Never weaken a test to make the gate pass.** If the test fails, the
citation was misread or the implementation is wrong — go back to the passage.

---

## 4. What the gate checks, and what it cannot

This matters: the gate is a *structural* check, and the clean-room claim
rests on more than it.

**The gate does check:** that every row names a test function that exists in
the named file; that a claimed trace exists; that `integrated` rows' modules
are used elsewhere; that every module has a documentation page; that the
generated pages match the ledger; that the compatibility table's claims
(`Matches` needs a trace, `Boots` needs a captured frame, every evidence
path must exist and be committed) do not outrun the tree; that the bundled
ROM image matches its source; that the tree formats, lints and tests clean.

**The gate cannot check:**

- that the citation supports the code. A test may exist, be named correctly,
  and assert nothing about the passage. **A reviewer must read the test
  against the passage.** This is the single most important human check in the
  project.
- that the implementer was eligible. `implementer` is a self-declared free
  text field. The evidence is the brief, the clone, and the agent log —
  which is why briefs are committed and clones are per-implementer.
- that the corpus is the only input. This is enforced environmentally
  (own clone, sandbox write scope, network off, prompt), not by the ledger.
- that a `derived` row's chosen behaviour is not coincidentally identical
  to a published implementation. For `dsp.noise` and the other sensitive
  routines, the reviewer must compare deliberately.

---

## 5. Current handover and open work

The November 27 checkpoint reached `RomPass` with all five checks.
The same ROM on the November 28 core fails audio/DSP bit `08`. It enables
the DSP before issuing a reset that clears the enable. A test copy that
issued reset first passed all five checks. [Reproduction and comparison](docs/modules/harness.md#bundled-rom-audio-check-on-november-29)

The November 28 FIFO, input, cel and pacing changes brought Road
Rash’s intro through to desktop stereo output and Need for Speed into a
steerable cockpit. Killing Time produced stereo samples while its movie
remained corrupted. The project’s own captures and regression tests are
indexed in the [development history](docs/journey.md#retail-playback-and-input).

1. **Bundled diagnostic.** Apply and review the reset-before-enable sequence
   demonstrated in the isolated ROM comparison.
2. **Killing Time.** The corrected DSPP FIFO hold restores the sampled
   intro. All 117 complete movie frames in the 18-second replay match
   the independently expanded luma and chroma parcels. A full-film and
   physical FZ-1 comparison remains open.
   [Movie decoding evidence](docs/state-of-the-machine.md#killing-time-intro-decoding-november-29-2026) · [Brief 087](agents/briefs/087-dspp-eiram-refill.md)
3. **Need for Speed.** Correct MADAM PIXC selection clears the road speckles
   at frames 420 and 540 in the seeded Original cockpit replay. The centred
   and left frame-540 pair still provides the steering reference. A moving
   race comparison with a physical FZ-1 remains open.
   [Road rendering evidence](docs/state-of-the-machine.md#need-for-speed-road-rendering-november-29-2026) · [Steering evidence](docs/madam-av-2026-11-28.md#madam)
4. **Road Rash.** Pitch-preserving desktop audio reduced monitor silence to
   0.047% in the sampled city race. Reaching steady stock speed on the
   measured host and longer play sessions remain open.
   [Desktop method and figures](docs/state-of-the-machine.md#road-rash-desktop-audio-under-load-november-29-2026)
5. **Library acceptance.** Refresh the formal per-title records with runs
   in both profiles. Physical FZ-1 comparisons and long-session stability
   remain outstanding. Publication remains deferred. [Acceptance criteria](docs/compatibility.md)

---

## 6. Provenance and remaining evidence

The [approved authorities](spec/authorities.md) list the vendored SDK
headers and ARM60 datasheets. DevDocs and ARM DDI 0100I are outside that
list. The ledger records the implementer, clone, authority and licence
basis per routine. At the November 28 checkpoint the authority counts
were 54 hardware, 45 derived and 21 patent.

The gate distinguishes three forms of corroboration. A `trace:` entry
resolves to a trace file, a `title:` entry identifies a compatibility
entry, and a `bundle:` entry identifies software exercised by the project.
The four accepted implementation stages are `todo`, `spec`, `unit` and
`integrated`. The FZ-1 trace format and replay machinery exist. Physical
comparison remains outstanding for these titles. Enhancement rows use the
project’s design documents as their authority for host presentation choices.
[Ledger checks](tools/ledger-gen/src/main.rs) · [Hardware trace procedure](docs/hardware/traces.md)

---

## 7. Traps

- **Do not use `/tmp`.** Small tmpfs; a full one makes every Bash call die
  with "output lost" and has taken the session down before. Use
  `TMPDIR="$PWD/target/..."`.
- **Do not push.** No remote exists, deliberately. A public repository comes
  later, when the library runs and the provenance is demonstrated.
- **Do not read another emulator's source**, including this organisation's
  earlier cores on this machine. The maintainer is already ineligible for
  DSP, CLIO and MADAM; do not make yourself ineligible for everything else.
- **Do not read `~/projects/cleanroom-3do` from inside an implementer
  clone.** That is the operator's tree and it holds another implementer's
  work; the runner's prompt says so, and it is why the clones exist.
- **Do not let a stub keep a ledger row.** A stubbed instruction with a row
  is worse than no row: it makes the provenance claim false.
- **Do not claim hardware agreement from a title.** A title running proves the
  path the title exercises. It proves nothing about registers it never
  touched.
- **A probe that steps one instruction at a time is not a neutral
  observer.** `guest_probe`'s `watch`, `trap`, `cover` and `swi` poll the
  drive after every instruction; under that regime Killing Time appears to
  stop at instruction 56,406,043, while at the ordinary advance it writes
  VRAM to the last frame. `writes` and `watchadv` keep the ordinary
  advance — use those before calling any stall a machine behaviour.
- **Do not merge your own branch to `main`.** The operator merges.
- **Two sessions can touch `main` at once.** Check `git log --oneline -5` and
  `git worktree list` before starting; another operator session merged a
  branch mid-review once already (see `docs/ai-deck-checkpoint.md`).
- Check the active branch and worktrees before resuming an older brief. The
  repository paths at the top identify the November 29 check-in.

---

## 8. Definition of done

The project is finished when:

1. The library runs — every held title boots in **both**
   profiles, with no intervention.
2. Each title boot verdict has committed evidence. Any positive `Matches`
   claim also has a golden trace from a real FZ-1.
3. `Optimised` is indistinguishable from `Original` except where the ledger
   and the compatibility list declare a difference.
4. Every ledger row cites a passage that a reviewer can
   read, has a test that asserts that passage, and names an eligible
   implementer.
5. Every cited authority is available for review, corroboration identifies its
   source, and every `derived` row records the choice and its basis.
6. `./check.sh` is green, and a third party can follow the derivation from
   the ledger, the briefs and the traces without trusting anybody.

---

## 9. Map of the tree

| Path | What it is |
|---|---|
| `spec/authorities.md` | The corpus: every input this project may read. |
| `spec/ledger.toml` | One row per routine: authority, licence basis, test, implementer, status. |
| `spec/compatibility.toml` | The catalogue of 247 titles and the 12 measurement records' inputs. |
| `corpus/` | The vendored 3DO Company's material: PDFs, text extractions, SDK headers. |
| `crates/core` | The emulation core. |
| `crates/front` | SDL3 window, pad, disc picker, console preview, compatibility tools. |
| `crates/harness` | Integration harness; replays traces and drives titles. |
| `crates/library` | The acceptance list and the measurement runner. |
| `crates/trace` | Golden trace format and reader. **No trace data yet.** |
| `tools/ledger-gen` | Renders the ledger into the book and checks it. **The provenance gate.** |
| `tools/compat-gen` | Renders the compatibility table and checks its claims. |
| `tools/codex-agent.sh` | Runs an implementer in its own clone under a network-off sandbox. |
| `tools/merge-agent.sh` | Merges an implementer's branch and runs the gate. |
| `agents/BRIEF.md` | The brief template an implementer is given. |
| `agents/briefs/` | 80 tracked implementation and investigation briefs. |
| `agents/PROMPT.md` | The standing constraints every implementer gets. |
| `rom/` | The project's own demonstration ROM, in ARM assembly. Not 3DO Company code. |
| `assets/compat/records/` | Per-title measurement records. |
| `docs/` | The mdbook: per-module specification notes, the ledger, the hardware notes. |
| `docs/ai-deck-checkpoint.md` | The operator's running checkpoint — read it before touching `main`. |
| `CLEAN-ROOM.md` | The policy in full. This handover does not replace it. |
| `SCOPE.md` | The road from here to the acceptance standard. |

## 10. Reproduce the checkpoint

Launch the library GUI from the NAS and choose the title by name. The
November 28 desktop Road Rash run used the FZ-1 BIOS (`panafz1.bin`).

```sh
<library>/emulator/run-retro3do.sh
```

To run the gate and capture a 30-second intro from the development clone,
use the archived test NVRAM seed and a fresh output directory. The headless
example below repeats the FZ-10 comparison. The probe writes a frame CSV,
sparse PPMs, a stereo WAV and a DSP program snapshot.

```sh
cd $HOME/cleanroom-fmv-next
SDL_AUDIODRIVER=dummy CARGO_NET_OFFLINE=true ./check.sh
library=<library>
mkdir -p target
capture=$(mktemp -d "$PWD/target/road-rash.XXXXXX")
RETRO3DO_NVRAM_SEED_FILE="$library/emulator/diagnostics/2026-11-28/nvram-seed.bin" \
  cargo run --offline --release -p retro3do-front --example av_probe -- \
  "$library/bios/panafz10.bin" "$library/games/Road Rash (USA).chd" 3000 "$capture"
```

The November 28 diagnostic archive is under `emulator/diagnostics/2026-11-28`
in the library. On the development machine, `$HOME/cleanroom-wheel` holds
the cockpit comparisons, instruction-at-a-time replays and gate log
(`check3.log`). Its `reserve/` directory holds the final desktop queue log,
window capture and PipeWire recording. Release replacements are backed up
under `emulator/backups/2026-11-28-wheel-and-playback`. The retail BIOS,
discs, save seed and game captures are external inputs and evidence.
