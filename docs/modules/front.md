<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# Front end

## front.main

Authority: [Brief 033](../../agents/briefs/033-launcher.md), `front.main`,
“What it does”, “What it must not do” and “The two profiles, and the two
speeds”. Board choices use *Opera Hardware Addresses* (1993-10-20), sections
2.1 and 2.4 (PDF pp.8,22).
Evidence: [front.main ledger row](../ledger/front.md#front.main).

`crates/front/src/main.rs` builds the `retro3do-front` binary. For windowed
execution on a host with SDL3 and a display:

```sh
cargo run -p retro3do-front --bin retro3do-front -- --rom /path/rom.bin --disc /path/title.iso \
  --profile original --speed faster
```

`--rom PATH` and `--disc PATH` are required. Disc formats and M3U support
come from `front.image` and `front.playlist`. ROM loading is bounded and
opaque; no BIOS recognition, patching or interpretation supplies hardware
behaviour. The existing shell mounts the medium and boots the ROM before
entering its loop. Startup reports paths, profile, host speed, output mode
and board choices. `--help` prints usage without initializing SDL or media.
Errors and machine stops print a diagnostic and return a nonzero exit code.

Brief 055 adds opt-in CPU bus observation with `RETRO3DO_BUS_TRACE=PATH`.
The destination must be new. Each register access records its
machine cycle, completed-frame count at the host quantum's start, direction,
CPU address, width, value, decoded device, offset and delivery/abort outcome.
The quantum ends at the next complete frame or cycle budget, including final
whole-instruction overshoot; the cycle is recorded at the access itself.
CLIO control/expansion windows,
SlowBus/NVRAM, Other1/Other2 and UNCLE are included; RAM, ROM and DSP
program/data apertures are excluded. The existing decoder supplies records;
the observer neither interprets input programs nor changes emulated timing.
Records drain after each bounded host quantum, including the quantum that
stops, keeping memory bounded and preserving failed-boot evidence. File
creation/write failures are host errors. This is an emulated-machine
observation, not a physical hardware capture or register-map authority.

`--profile original|optimised` defaults to Original.
`--speed regular|faster` defaults independently to Regular. Optimised keeps
the shell's 2x reconstruction and identity display response; Original keeps
native dimensions. Both modes use the same machine execution. Window input,
profile/speed keys and disc picker retain `front.shell` behaviour.

`--scale COUNT` chooses the presentation scale for the enhanced profile and
defaults to 2. The scale is a host presentation choice, not a machine
register: the enhanced reconstruction resamples the picture smoothly, so a
larger scale is a larger, non-blocky picture rather than a different
hardware mode. Original presents the native picture unchanged and ignores
the scale. The CLI rejects zero, negative and non-numeric scales, and a
repeated `--scale`.

The headless command syntax is:

```sh
cargo run -p retro3do-front --bin retro3do-front -- --rom /path/rom.bin --disc /path/title.iso \
  --profile original --speed faster --headless captures --frames 120
```

In Brief 033 the launcher rejected headless capture because the core had
no completed scanout. The CLI now enables the machine’s VDL picture path
at startup. `Runner::frame()` supplies the completed RGB image to the
window or capture writer. The separate `retro3do-gui` binary provides
the desktop game library. [Retail captures](../state-of-the-machine.md)

The host capture path is available as
`shell::launch_headless(machine, rom, disc, options, output, frames)` for an
adapter that supplies completed RGB8 scanout. It initializes no SDL window,
feeds a neutral pad and shares the shell's presentation and speed loop.
`frames` is an optional positive `NonZeroU64`; the CLI rejects zero,
overflow, repeated flags, unknown options and `--frames` without headless
output. Without a frame limit, execution continues until an adapter stop
or error. Limits count pictures successfully written, never loop iterations
or incomplete quanta. Adapter stops remain errors under the existing
`Machine` contract; pictures already completed remain on disk.

Capture creates the output directory and writes `frame-000001.ppm`,
`frame-000002.ppm`, etc., in presentation order. Each binary P6 file has
`P6\nWIDTH HEIGHT\n255\n` followed by exactly `WIDTH * HEIGHT * 3` RGB bytes.
Dimensions and row/pixel order come from `PresentedFrame`, after the same
profile presentation as the window. Capture never reads framebuffer storage
or applies another transpose, colour conversion or filter. Existing files
are refused; failed writes attempt to remove their partial file. A completed
frame without resolved pixels is an error. Input cleanup is shared with the
window loop, including after output failures. Headless execution still links
the front crate's system SDL3 dependency; it needs no active display server.

The corpus selects no command syntax, capture naming/overwrite policy,
default profile, host board or execution budget. These are explicit host
choices: RED CLIO, RED MADAM (`0x01010000`), the memory map's 2 MiB DRAM /
1 MiB VRAM default, existing CPU defaults and 125000-cycle polling quanta.
The unassigned XBUS notification endpoint uses capacity/chunk 1; this says
nothing about physical drive buffering. No timer/video period, PBUS sampling,
drive-command service or automatic disc-change protocol is added. Product
requirements would settle CLI/default policies; board population evidence,
complete scanout/PBUS/drive wiring and timed captures would settle machine
integration. No corpus disagreement was found.

The named unit test uses opaque synthetic media and a recording machine,
without CPU/device execution. It checks exact boot handoff, neutral input,
two completed captures separated by incomplete quanta, native and 2x sizes,
RGB ordering/reconstruction and identical captures at either speed. Further
checks cover independent defaults, malformed CLI input, stop diagnostics,
existing-file preservation and missing-scanout refusal. `--help` and the
concrete capture-gap diagnostic can be checked without a display.

## front.shell

Authority: [Brief 016](../../agents/briefs/016-front-end.md), `front.shell`,
and [CLEAN-ROOM.md](../../CLEAN-ROOM.md), section 6.
Evidence: [front.shell ledger row](../ledger/front.md#front.shell).

`crates/front` supplies an SDL3 window, keyboard/gamepad input, native disc
picker and event loop. This is original host UI work: the corpus specifies
no window, controls, picker or host scheduling policy. No other emulator's
implementation was consulted.

The caller implements `retro3do_front::shell::Machine` and calls
`shell::run(&mut machine, Options::new(profile))` on SDL's main thread.
The adapter boots selected media through `boot`, applies `Input` through
`set_input`, advances the machine through
`advance`, and lends completed RGB8 scanout through `frame`. The adapter
owns execution, register access and PBUS sampling; `front.speed` owns host
pacing. `set_input` must
not advance machine time; exit/error cleanup uses it to release held buttons.
`advance` reports consumed CPU cycles and whether a frame completed; the
loop presents only on completion. `None` from `frame` keeps the
previous picture visible; it does not synthesize a hardware frame.

The shell may read resolved pictures, supply the existing `pbus::Pad`, offer
a read-only decoded disc playlist, and select `Profile::Original` or
`Profile::Optimised`.
It may not implement CPU/device behaviour, invent another profile, change
program-readable pixels/register semantics/timing, or interpret disc contents.
It never loads or shifts PBUS reports; the caller uses the existing PBUS
implementation at its documented machine boundaries.

`madam::frame::Picture` retains literal shading/subposition words. It is
**not** display RGB. The caller must resolve palettes, hardware colour
processing, native interpolation, field assembly and active dimensions
before returning `enhance::present::Frame`. This shell does not guess any of
those missing connections. `Runner` supplies core boot/execution and drive
ownership; its `frame` remains `None` until resolved scanout is supplied. No commercial boot is claimed.

The shell delegates presentation to `enhance::present::present`. Original
copies native RGB8 unchanged. Optimised uses that routine's integer scaling,
reconstruction and caller-supplied display response tables. Default host
policy requests scale 2 and identity correction; `Options` allows another
positive scale and measured response tables. No calibration is invented.
Brief 034 replaces the flat SDL blit with `front.console`: the already
presented RGB8 is uploaded unchanged into the model’s screen texture.
Scene projection fits it inside the screen with its existing aspect ratio;
nearest sampling adds no reconstruction or display response. The initial
resizable 960×720 host window is independent of hardware dimensions; window
resizing changes scene projection, preserving the uploaded picture. The source frame is borrowed immutably throughout.

Host control choices:

- Arrows / gamepad D-pad: directions. Opposing directions cancel per axis;
  the host never manufactures the PBUS escape code.
- Z / gamepad South: `fire_1`; X / East: `fire_2`.
- A / West: `switch_1`; S / North: `switch_2`.
- F1: Original; F2: Optimised. Caller profile applies before any selection.
- F3: Regular speed; F4: Faster speed. Independent of F1/F2.
- O: one asynchronous native file picker, without a guessed format filter.
  Cancellation keeps the current disc. `Disc::open` parses the selected image
  or M3U; the adapter mounts decoded sectors through `front.playlist`.
- Window close: quit and release input. Focus loss or an open picker supplies
  a neutral pad. Keyboard and the first usable SDL gamepad combine with OR;
  unplugging releases that source, and available gamepads are rediscovered.

Picker, file, SDL, presentation and adapter errors propagate to the caller
after attempting to release input. Invalid frame dimensions/counts, zero
scale, arithmetic overflow and failed allocations are refused by the existing
presentation routine; console textures must also fit the GPU’s 2D limits. The shell does not silently truncate pixels or guess recovery.

Build requires SDL3 development libraries (including the SDL 3.2 native
dialog API) and Rust 1.89 or newer, required by the resolved image
dependencies (`zrip` and `fearless_simd`; SDL bindings alone require 1.85). Dependencies
are linked against system SDL3; no SDL source or network fetch is needed when
Cargo dependencies are cached. The rest of the workspace retains its declared
Rust version.

The named unit test uses synthetic RGB frames and a recording host/machine
adapter to check native presentation, enhanced profile gating, unchanged
source pixels, exact pad forwarding and both profile selections. Additional
tests check opposing inputs, all four buttons, read-only disc handoff and
input release on errors without advancing machine time. No emulated CPU,
device execution, game or hardware trace is needed.

The corpus leaves every host policy above open. A product/UI requirement
would settle alternate controls, multiple players, window sizing, fullscreen,
picker filters and error recovery. Brief 030 supplies host speed semantics.
Complete core scanout and machine integration would settle the adapter; actual display measurements
would settle calibration. Audio output, remapping/settings persistence,
a standalone machine executable and full scanout integration
are outside this routine.

## front.speed

Authority: Brief 030, `front.speed`, “The two speeds” and “The two profiles,
and the two speeds”; [CLEAN-ROOM.md](../../CLEAN-ROOM.md), section 6;
[Opera Hardware Specification](../../corpus/hardware/opera_specification_1993-08-18.pdf),
sections 2.2 and 2.2.1 (printed/PDF pages 15–16).
Evidence: [front.speed ledger row](../ledger/front.md#front.speed).

`shell::Speed::Regular` runs at the machine's reported hardware pace.
`Speed::Faster` runs as fast as the host can execute and present the machine,
with no deliberate host wait. Both present a picture as soon as the adapter
reports it complete. Regular waits before advancing again until the elapsed
machine time has passed. Neither speed changes instructions, bus accesses,
reported cycles, source pixels or program-visible state.

Speed and profile are independent options. Original at Faster reaches the
same state sooner in host time. Optimised at Regular retains the normal
machine pace while allowing the profile's presentation enhancements and
unobservable-work policy. Set `options.speed` before `shell::run`; the default
is Regular for either profile. F3/F4 select Regular/Faster during execution.
Speed is never forwarded in `Input` or passed to machine execution.

The adapter returns `shell::Advance { cycles, frame_complete }` from each
`advance`. It must stop its bounded quantum at the next completed frame,
retaining final whole-instruction overshoot, and report every consumed CPU
cycle unchanged. A core adapter obtains cycles from `machine::Run::cycles`
or the core cycle counter; it must expose resolved RGB8 rather than the
core's literal framebuffer. Frame completion belongs to the machine; the
shell never infers it from host time or redraws an incomplete/stale frame.
`Runner::advance` now stops at the first machine capture or its caller budget,
returning actual cycles including instruction overshoot. Its `frame` remains
`None`; no complete core-to-RGB adapter is added here.

Section 2.2 defines the 25 MHz system tick and separate video/audio clocks;
section 2.2.1 gives the 12.5 MHz ARM interface. Regular maps each reported
CPU cycle to 80 ns, retaining single-cycle precision and whole seconds.
It accumulates deadlines on a monotonic host clock, including event polling,
execution and presentation time in the budget. A late host skips sleeping
while continuing to present every reported frame. Oversleep counts toward
later deadlines; an early wake is rechecked. Changing speed rebases only the
host deadline, so Faster creates no later waiting debt. Selecting the current
speed again leaves the deadline intact. SDL vsync is explicitly disabled so
the host display does not add a refresh-rate cap. Failure to disable it is
reported as an SDL initialization error.

The corpus defines hardware clocks and access times, but no host scheduler,
default speed, speed controls, deadline recovery or sleep precision. Regular
by default, F3/F4, cumulative deadlines, rebasing on changes and sleeping
without spinning are deliberate host choices; a product pacing requirement
would settle alternatives. There is no guessed 50/60 Hz frame duration or
new access-time model. The core currently needs caller-supplied video/capture
timing and does not implement the specification's full wait-state/arbitration
timing. Host pacing preserves that existing report; complete machine timing,
scanout integration and hardware captures are needed to claim full board
timing fidelity. PAL/genlock behavior and clock upgrades are not inferred.

The named unit test drives synthetic cycle/completion reports through a
virtual clock under both speeds and both profiles. It checks identical
reports, inputs and pictures, immediate completed-frame presentation, no
incomplete redraws, cumulative regular deadlines and zero Faster waits.
Additional timing checks cover speed changes, repeated selections, rendering
cost, oversleep, early wakes, single-cycle precision, counts beyond 32 bits
and slow hosts. No CPU/device execution, hardware trace or wall-clock sleep
is required.

## front.launch

Authority: Briefs 028/031, `front.launch`; *Opera Hardware Addresses*,
section 2.0 (PDF p.6); *Opera Hardware Specification*, section 6.1.2
(PDF p.112); Panasonic FZ-1 Technical Guide (US), sections 4-2/4-3
(PDF pp.25–30). Evidence: [front.launch ledger row](../ledger/front.md#front.launch).

Call `shell::launch(&mut runner, rom_path, disc_path, Options::new(profile))`
on SDL's main thread. ROM bytes remain opaque; reading is bounded to the
1 MiB aperture plus one byte to detect oversize files. ROM length 4..=1048576
and positive scale are host validation. The disc path uses `Disc::open`,
accepting an image or M3U. Boot mounts the decoded image before installing,
resetting and executing the selected ROM through `machine.boot`, then enters
the existing input/presentation/pacing loop. Errors propagate without guessed
recovery. No BIOS recognition, patching, fallback ROM or inferred entry point.

Construct `Runner` with a caller-configured core `machine`, nonzero
`cycles_per_advance`, neutral `pad`, caller-configured XBUS `media`, and
`disc: None`. Board population, chip revisions, endian strapping, timing,
capture sources and endpoint assignment remain caller decisions. `Runner`
retains the playlist; the actual drive owns its decoded Image. Input with
`disc: None` retains that medium. F1/F2 change the core profile as well as
presentation; button/profile updates consume no machine time. PBUS sampling
remains unwired, and `frame` returns `None` because literal MADAM words are
not resolved RGB8.

Brief 031 resolves the three shell conflicts: `Disc` is the playlist alias,
`boot(rom, Disc, profile)` remains the launch contract, and `advance` retains
speed's `Result<Advance, String>`. Runner executes one whole instruction at
a time until its budget or first capture, reporting exact accumulated core
cycles and completion with final-instruction overshoot. Speed never enters
execution. The first boot instruction runs before the pacing epoch; its
cycles remain reported by the core, without retroactive host waiting.
A startup-pacing requirement would settle another initial-epoch policy.

`Runner::mount_next()` handles an explicit next-disc request through
`Playlist::mount_next_on_drive`. It stages decoded sectors, transfers them
to `drive.mount`, then commits the playlist index and notifies XBUS. Failed
open/decode or refused drive replacement preserves the current drive,
playlist index and notification state. Exhaustion retains the last disc.
After transfer `Playlist::image()` is `None`; the drive owns the single cache
and stream cursor. Standalone `mount_next`/`image` remain available.

Drive replacement refuses pending commands or unread data/status.
`refill_from_medium(offset, bytes)` supplies explicit host byte ranges during
Read Data, within the existing 32768-byte FIFO budget. Invalid state, range
overflow, missing medium and failed/short reads append nothing; retries seek
absolutely. Completion/status and burst timing retain their existing API.
Reset/boot retain this endpoint's medium and queues as host policy.

The corpus does not settle drive command address/count encoding, automatic
next-disc recognition, refill scheduling, CPU/CLIO/OSA wiring, reset effects
or complete scanout/PBUS integration. Full protocol documents, a program
integration contract and timed board traces would settle them. No game
heuristics or automatic DIPIR execution is added. The project demo ROM cannot
boot commercial discs; a supplied BIOS is only program data. Commercial boot,
audio, settings and a standalone executable are outside this work.

The named independent test records exact ROM, decoded disc, profile and boot
ordering before any loop advance under both profiles and speeds. Composition
regressions check actual ROM execution/cycles, frame-boundary stopping,
memory-backed FIFO data, failed-swap rollback, successful two-disc swaps,
XBUS notifications, exhaustion and CPU-stop propagation with synthetic data.

## front.image

Authority: Brief 029, `front.image`, “The shapes” and “The decision this
brief makes.” Evidence: [front.image ledger row](../ledger/front.md#front.image).
The corpus does not specify host containers. The drive's separate authority
remains Panasonic FZ-1 Technical Guide (US), sections 4-2 and 4-3; PDF p.28
specifies its FIFO, 32K-byte buffer and 4.0 Mbytes/sec burst rate.

`image::Image::open(path)` supplies 2048-byte user-data sectors through
`read_sector(lba, &mut sector)`. It also implements `Read + Seek` for
`retro3do_core::disc::Disc::load`. Sector reads leave the stream cursor alone;
out-of-range LBAs return an error without changing the destination. No
filesystem is parsed merely to open an image.

Supported inputs:

- Plain `.iso`: `opticaldiscs` 0.16.3 supplies cooked sectors. Images must
  contain complete 2048-byte sectors; raw-sector files renamed `.iso` are
  refused.
- `.cue`, or `.bin` with a same-stem `.cue`: `opticaldiscs` parses tracks and
  extracts the first data track. Its recorded offset and length bound reads;
  an otherwise unknown final-track length comes from the BIN's size. Selecting
  a BIN requires that its CUE actually reference it. Audio and Form 2 data are
  not exposed as 2048-byte data sectors.
- `.chd`: independent Rust `chd` 0.4.0 (BSD-3-Clause) reads headers, metadata,
  maps and compressed hunks. `opticaldiscs` is MIT and built with
  `default-features = false`; its MAME-backed CHD feature is never enabled.
  The front end maps CHTR/CHT2 metadata for 2448-byte CD frames, selects the
  first data track, omits four-frame track padding and subcode, and extracts
  MODE1 / MODE2_FORM1 cooked data or MODE1_RAW / MODE2_RAW user bytes. Nonzero
  pregap/postgap metadata, legacy CHCD metadata, other data types, parent
  dependencies and non-CD CHDs are refused rather than guessed. Codec support
  is the independent crate's; no decompressor is reimplemented here.

Extensions are case insensitive; companion CUE lookup uses the literal `.cue`
suffix. LBAs start at zero within the selected data track. These are host
choices, with no claim to raw audio/subcode, later data tracks or the drive's
command address encoding. A container/track mapping requirement and format
fixtures would settle wider coverage, gap/index handling and track selection.

Open decodes the entire selected data track into memory. Subsequent sector
reads copy cached bytes. Default host cache budget is 1 GiB per image;
`with_memory_limit` permits another budget. If decoded data exceeds the
budget or the host address space, or fallible reservation fails, the image
retains its read-only decoder/file and reads sectors on demand. `storage()`
records `Memory` or `File(MemoryLimit | AddressSpace | Allocation)` so the
caller can report the fallback. Corrupt images and I/O failures are errors,
not fallback reasons. File-backed data remains subject to later file changes
and I/O errors. A host memory requirement would settle another default; a
host process killed by the OS for memory pressure cannot recover in-process.

This is host storage policy. It does not change the core drive's commands,
32K buffer, FIFOs, burst scheduling or program-visible timing. The adapter
supplies extracted bytes to the existing drive at its emulated boundaries.
Brief 031 restores the drive medium seam used by launch; caching changes
none of its commands, buffer or timing. Disc filesystem and XBUS code stay
separate.

The named test uses synthetic ISO, a BIN/CUE with surrounding audio tracks,
and real Huffman-compressed CHDs generated through the independent crate's
test-only writer. It checks exact sector bytes, track bounds, raw/cooked
offsets, track padding, cross-sector stream reads, cached copies and a forced
file fallback. Additional checks refuse corrupt/partial containers. No game,
other emulator, CPU or drive execution is needed for this test.

## front.playlist

Authority: Brief 029, `front.playlist`, “The playlist”; the **M3U playlist
format**; WO 94/16382, Detailed Description II.F–G, printed pp.15–16
(PDF pp.17–18). Evidence:
[front.playlist ledger row](../ledger/front.md#front.playlist).

`playlist::Playlist::open(path)` reads M3U disc names in order. A single image
uses the same API as a one-entry playlist. Entries resolve relative to the
playlist directory; absolute paths and duplicate entries retain their order.
The parser chooses UTF-8, accepts a leading BOM and CRLF, trims surrounding
whitespace, skips blank lines and lines beginning with `#`, and preserves
`#` inside filenames. Empty lists, URLs, unsupported extensions and nested
playlists return errors. The corpus does not define these parsing policies;
an explicit M3U compatibility requirement would settle other encodings,
escaping, remote entries or recursion.

No image is mounted at parse time. `shell::Disc` aliases this Playlist. The adapter calls
`playlist.mount_next(&mut xbus_device)` for the initial mount, then again when
the program requests its next disc. `mounted()` reports the zero-based entry,
`discs()` reports the ordered paths, and `image()` lends the current sector
source. `set_memory_limit` applies to future mounts. A swap fully opens the
next image before replacing the current one; errors retain the current image
and index. This can temporarily hold both images in memory. At the end,
`mount_next` returns `Ok(false)`, retains the last disc and does not wrap.

`mount_next_on_drive` instead transfers the Image to the actual drive and
clears the local image slot, retaining order/index. Drive refusal preserves
the current medium and index without notification. See `front.launch`.

Every successful mount calls the existing XBUS `Device::media_available`
through a small `MediaChange` adapter. II.F–G says to set Media Access high
when new media becomes available. This is the existing notification path for
the system's DIPIR/media-change handling; the front end does not execute
DIPIR, reset bus addresses or manufacture a drive command. Failed mounts and
end-of-list calls send no notification. The corpus does not identify a game
request for “next disc.” `Runner::mount_next()` invokes the transactional
drive transfer API; recognising a request remains the caller's job.
A drive command specification or program-level integration contract would
settle that trigger. No game-specific Wing Commander III detection is added.

The named test uses temporary M3U/images and a recording media adapter,
independent of the rest of the core. It checks parsing, initial mount, exact
disc order/content, missing/corrupt next-disc rollback, retry, fallback,
notification count and exhaustion. A separate narrow contract test checks
that the real XBUS adapter sets its existing Media Access bit.

## Console in the window (`front.console`)

`console.rs` draws the procedural FZ-1 GLB using cached `wgpu` 30.0.2 and
`gltf` 1.4.1. SDL3 retains the window, native picker and input. Cached
`ultraviolet` supplies matrices, `bytemuck` GPU buffers, and `pollster` device
initialisation; no egui or uncached crate is required. Vulkan/GLES backends,
an sRGB surface and a depth buffer render a fixed front/top camera. GPU
initialisation, unsupported assets and lost surfaces return host errors.
The renderer supplies SDL's raw display handle through wgpu 30's
`InstanceDescriptor::new_with_display_handle`, so surface creation has a
display and GLES uses the correct Wayland/X11 connection from initialisation.
The private handle snapshot copies opaque values without calling SDL on GPU
threads. The renderer drops GPU resources and its retained instance before
the SDL window and video subsystem that own the native display connection.

`PresentedFrame` is the sole picture input. The shell still calls the existing
profile presentation once: Original uses native output; Optimised uses its
larger reconstruction and display correction. The renderer validates lengths
and GPU dimensions, uploads RGB8 without editing source pixels, and samples
an unlit sRGB texture with nearest filtering. It preserves aspect inside the
4:3 aperture with black bars. Projection changes display size, never machine
pixels or reconstruction. An absent frame retains the previous texture;
initially it is black. Glass cannot tint the picture.

The FZ-1 service manual, section 1-2 (printed p.1-1), specifies red power and
green access indicators. Section 1-3 (printed p.1-2) says READY lights when
power is on and ACCESS when CD is accessed. The technical guide, section
4-3-2 (printed p.4-6, PDF p.28), identifies LED and EJECT connector signals.
`Snapshot` supplies running, reading and a disc revision. READY follows
running; ACCESS follows running AND reading. Successful replacement changes
the revision and plays the exported `TrayOpen` translation samples forward;
OPEN/CLOSE reverses them. Initial observation establishes the mounted-disc
baseline. Failure/exhaustion leaves the revision unchanged. Drawer holds open
until closed; no automatic timing or DIPIR command is invented.

`Runner::activity` wraps the decoded read-only medium with byte-exact `Read`
and `Seek` delegation. A successful nonempty read sets activity for the current
execution quantum; the next quantum clears it. It observes medium refills,
not FIFO drainage or a guessed command interval. Drive exposes no pending-read
accessor, and the corpus supplies no host LED sampling/persistence contract;
a drive observation interface and timed LED captures would settle finer
activity timing. Other machine adapters override `console_snapshot` to supply
actual observations; the compatibility default reports running after a
successful advance, no reads and no disc changes. This brief predates the completed scanout returned by `Runner::frame`.

Click either model button, or use P (POWER) and E (OPEN/CLOSE). Triangle
coverage and depth choose visible keys; a press translates its node 1 mm
inward, and release/focus loss restores it. Opening offers the existing disc
picker. Power suspends/resumes host execution with pacing rebased, without
resetting or altering core state. While suspended both lamps and picture are
off; animation/input continue. These host controls, camera, fixed lighting,
keyboard mappings and 8 ms idle polling are project choices requiring host UX
requirements to settle alternatives. Neither profile nor emulated cycles
change as a consequence of animation. Existing O/F1–F4/pad controls remain.

The elevations and ref photographs show a moulded lid, **no physical screen**.
Accordingly, Brief 034's screen is a virtual host inset, not a claimed hardware
feature. Its procedural 196 × 147 mm aperture is centred inside the existing
240 × 222 mm lid measured against the published 284 × 268 × 88 mm case. A
22 mm side margin clears the lid's 30 mm corner radii. `Screen` is a separate
UV-mapped node, 1 mm above the lid, with `ScreenGlass` material (roughness
0.12, IOR 1.5, transmission 0.15). A physical screen drawing cannot be inferred
from these references; different virtual dimensions need a design requirement.

The external `$HOME/Projects/3do-model` project is read-only in this
sandbox. `assets/console/build_fz1.py` is the complete modified MIT script;
`assets/console/screen.patch` applies the change to the external project.
Blender rebuilt `fz1.glb` and `fz1-open-pose.glb` from that script; both ship in
`assets/console`. The launcher embeds the closed asset and plays its animation.
The operator must apply the source patch in the model project when writable.

`console::tests::lamps_follow_machine_and_disc_changes_open_tray` uses only
synthetic snapshots/medium bytes and the shipped GLB: it checks power/read
states, empty reads, quantum clearing, disc changes, initial-disc baseline,
forward/reverse clip endpoints, button release, lamp colours and screen UVs.
The named test also parses and validates the WGSL shader using cached Naga
30.0.2. Focused geometry and host power tests check picking coverage/depth
and suspended execution without a reset. Visual/GPU check:
`cargo run --offline -p retro3do-front --example console_preview -- --smoke`.
Without `--smoke`, P/E/R/D exercise power, tray, synthetic reads and disc changes.
No hardware trace or commercial title execution is claimed.

With `DISPLAY=:1` and `WAYLAND_DISPLAY=wayland-1` set, the preview still stops
at SDL initialisation here (`No available video device`); forcing the drivers
reports `wayland not available` or `x11 not available`. This precedes renderer
initialisation, so surface creation and visible GPU rendering remain unverified.
Shader parsing and validation run in the unit test. Rerun the smoke command
on a host with display/GPU access and the corresponding SDL video driver.

Operator verification on the display-enabled host (2026-11-22):
`timeout 60 cargo run --offline -p retro3do-front --example console_preview -- --smoke`
exited 0 and reported `console GPU smoke: picture, observations and tray playback rendered`.
This verifies the synthetic preview after the display-handle repair; it is
not evidence of ROM execution or a retail title picture. The offline front
build and merged console gate also passed. The external model tree remains
unchanged under the operator's repository-only write scope; procedural
source, patch and GLBs are all shipped here.

## Machine handover (`host.thread`, `host.frame`, `host.audio`)

Authority: [Brief 035](../../agents/briefs/035-host-side.md), “What this is”
and “The pacing policy”, with the operator clarification requiring original
code and forbidding access to the earlier emulator, including its host files.
The implementation is original MIT host code; nothing was read or adapted
from that earlier crate. Hardware clock authority remains *Opera Hardware
Specification* (1993-08-18), sections 2.2 and 2.2.1, PDF pp.15–16.

`host.rs` owns the handover used by `shell::run`, `shell::launch` and
`shell::launch_headless`. One named scoped worker borrows the `Send` machine.
Boot, media mounting, input/profile changes, execution, activity snapshots and
neutral input cleanup run on that worker. SDL, its console renderer, event
polling, native picker, profile presentation and PPM writing stay on the
calling thread. Read-only media streams now support `Send`; console activity
observations use shared atomics. Neither change alters device behaviour.

Each frontend request advances one bounded quantum, or applies input without
advancing while power is suspended. The worker copies only a machine-reported
complete resolved RGB8 frame into an exclusively owned slot, preserving its
mode, dimensions and pixels. The frontend retains its last displayed lease
while the worker fills another slot. Exactly three slots circulate through a
FIFO mailbox: a slow consumer applies backpressure instead of replacing a
frame. No half-written picture, duplicate or skipped completion is exposed.
Releasing a lease returns its slot and reuses its allocation. Producer closure
or failure drains all ready publications before EOF; reader cancellation wakes
a blocked producer even while a displayed lease remains alive.

The shell consumes every requested completion before requesting more work.
Presentation acknowledgement lets the worker include host presentation time
in its cumulative pacing deadline: Regular budgets 80 ns per reported CPU
cycle; Faster adds no pacing wait. Late hosts retain every frame; early wakes
are rechecked. Speed and power changes rebase deadlines, repeated selections
do not. Speed never reaches machine execution or changes profile permissions,
reported cycles or pictures. Event handling still waits for bounded work and
pacing, as before; no force-cancellation of a hung machine adapter is promised.
The existing suspended-power 8 ms host idle wait remains.

Quit, capture limits and host errors schedule no speculative advance, so no
completed frame is stranded at shutdown. All exits disconnect transport and
join the worker; neutral input cleanup stays on that worker. Returned machine,
media and host errors retain their diagnostics and take precedence over
cleanup failures. Execution panics become host errors; cleanup panic has its
own diagnostic. The final console snapshot has running=false. Headless limits,
missing-scanout errors, profile presentation and console controls remain shared
with the real shell rather than bypassing the worker.

The audio ring has one noncloneable writer and reader. Each operation uses
bounded atomic work, without locks, allocation or waiting. Two AtomicU64 sample
bit patterns are published together using release/acquire cursors; accepted
samples preserve the existing `audio::mix::Stereo` values and order exactly.
Full returns the rejected newest sample; empty returns `None`, never generated
silence or a repeated sample. Capacity is configurable; the worker chooses
4096 stereo samples as host policy. Invalid capacities/allocation failures are
errors, and worker overflow reports the rejected count after handing accepted
samples to the host sink.

`Machine::drain_audio` appends completed stereo samples. `Runner` drains
the emulated DAC queue and exposes the current presentation picture through
`Runner::frame`. The desktop frontends open SDL playback streams for
44,100 Hz stereo PCM. The headless probe can write the same samples to WAV.
Battery RAM persists through the configured saves directory.

In the library GUI, each emulation quantum can feed PCM before a texture
upload. Playback starts with 75 ms queued after power-on or reset. A running
stream keeps playing when it has consumed its submitted input, even when
the repaint scheduler rebases a late deadline. While priming, or when a running
stream falls below 50 ms, the GUI can service one extra quantum per repaint.
A late Regular repaint can continue servicing the machine and audio after
a field completes. When the reserve is low or it is still at least one
field interval behind, catch-up checks a host budget between quanta.
Original uses about 33 ms and Optimised uses about 17 ms. A completed field can yield
earlier when the stream has its 75 ms reserve or the repaint is near its
deadline with enough audio. The runner
services disc requests at instruction boundaries and refills a pending
read when room for a whole sector becomes available. The GUI compares
battery RAM with its saved copy before a periodic NAS write.
Set `RETRO3DO_TRACE_FRAMES=1` when capturing per-frame counters on stderr.
Normal playback keeps the frame counters in memory.
[Original regular-speed measurements](../state-of-the-machine.md#original-profile-at-regular-speed-november-29-2026)

The Playing view reports presented FPS from successful picture uploads
with distinct presentation markers. It divides that count by monotonic
elapsed time, averaging for at least a second. A repaint that catches up
across more than one emulated field contributes one presented picture.
Repeated movie content can appear in more than one upload. The measurement
resets when the Playing view stops measuring and when the machine's
presentation sequence restarts.

During regular-speed desktop play, **Keep pitch during slowdown** stretches
host audio when incoming guest PCM falls behind and the SDL reserve gets
low. Both profiles enable it by default. **Settings → System → Audio** sets
an explicit override or restores the default. The fallback uses aligned
stereo overlap and returns to direct PCM when the incoming rate recovers.
The emulated DSP and DAC run on guest time.
[Road Rash audio measurements](../state-of-the-machine.md#road-rash-desktop-audio-under-load-november-29-2026)

The corpus does not specify host scheduling, channel protocol, buffer capacity,
resource policy, audio backend or cancellation semantics. These choices are
recorded in the three ledger rows, together with the requirements or hardware
evidence needed to settle each gap. Focused synthetic tests exercise frame
sequence and immutability across backpressure/errors/shutdown, stereo ordering
and overflow/underrun, worker ownership, both speeds/profiles, unchanged cycle
reports, panic/error cleanup, and the existing console/headless flows. They
claim no hardware trace or commercial boot.
>>>>>>> feature/host-side-agent
