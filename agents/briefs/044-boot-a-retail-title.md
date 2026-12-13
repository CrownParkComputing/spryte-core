<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# Brief 044 — boot a retail title from the FZ-1 BIOS

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routine:** `machine.boot_title`

## What this is

Run one locally held commercial disc with the FZ-1 BIOS through this
project's machine. Record the first unsupported operation or the title's
observable progress. A failed boot is evidence to record, never permission
to substitute a successful result. The BIOS and discs are input programs,
not hardware specifications and not source material to copy into this tree.

## What the corpus settles

- **Opera Hardware Specification**, 1993-08-18, section 2.3.0.0, printed
  p.19: the board's big-endian operation; section 2.3.1, pp.20–21:
  ROM overlay and memory selection. Section 6.0–6.1, pp.110–112:
  reset causes and status. Section 6.1.2, pp.112–113: reset overlays ROM
  at zero, ARM fetches its first instruction there, and production ROM
  software jumps to the real ROM window, clears reset status, initializes
  memory, performs VRAM CBR reset and initializes the remaining hardware.
  The startup sequence requires 200 ms before CD-ROM startup. Sections
  6.1.3–6.2, pp.114–115, describe post-reset software and hardware
  initialization, including video-counter sequencing. These are software
  responsibilities: let the unmodified BIOS perform them.
- **SDK `corpus/sdk/hardware_addrs.h`**: DRAM at 0x00000000, VRAM at
  0x00200000, ROM at 0x03000000, SLOWBUS at 0x03100000, NVRAM at
  0x03140000, SPORT at 0x03200000, MADAM at 0x03300000 and CLIO at
  0x03400000. Register decoding must also cite the matching passage in
  **Opera Hardware Addresses**, 1993-10-20, sections 2.0–2.4.
- **Panasonic FZ-1 Technical Guide (US)**, section 3-1-3, printed p.3-4:
  ROM startup overlay; sections 4-2 and 4-3-1 through 4-3-3, printed
  pp.4-3–4-8 (PDF pp.25–30): OSA interface, drive FIFOs, connectors and
  command summary. Section 4-3-3, p.4-8, specifies seven command bytes
  except Abort, operation code in byte zero, Read Data = 0x10, and the
  command/data/status FIFO lengths. Status is last; command tag is first
  except Read Sub Q and Reset; Reset returns no status.

PDFs under `corpus/hardware/` are authoritative; text extractions are aids.
Existing corpus-derived modules retain their own citations. The drive
summary gives operation codes and lengths, not complete command-parameter,
status-bit, sector-address or mechanical timing specifications. Never infer
those from another emulator or patch the BIOS around their absence.

## The gap, as it stands

The demonstration ROM reaches an unsupported MADAM CEL-data access at
0x5A4 on the initial baseline (2,248,213 instructions, 4,493,942 cycles).
PPMP wiring, CEL execution, board video timing, DSP reset, player-bus DMA,
machine-derived scanout and host handover have separate briefs 035 and
037–043. Check the current tree and report which are present when this
routine starts; this baseline is not a claim about their eventual result.

`crates/front/src/image.rs` already reads CHD containers into host disc
sources. `front.shell` mounts a source on the drive and invokes machine
boot. The initial launcher refuses headless capture without resolved
scanout. No retail BIOS/title boot has yet been demonstrated by this brief.

## What you must write

Implement the smallest corpus-supported composition or missing wiring
needed to attempt a real BIOS/title run. Prefer existing reset, CPU,
memory, drive, scanout and host interfaces. Add bounded, honest diagnostic
reporting if the existing front end cannot report the stop and counts.
Do not turn the bounded diagnostic into a claim that a title boots.

Run `<library>/bios/panafz1.bin` with
`<library>/games/Road Rash (USA).chd`, or record the exact
alternative if either filename is absent. Report BIOS execution, actual
drive reads separately from host CHD decoding, frame publication, first
stop, attempted instructions and cycles. Count distinct RGB pixel values
in each captured PPM and state its dimensions and whether it is black.
Never synthesize a screenshot when no resolved frame exists.

Update `docs/compatibility.md` with title, dump, BIOS, honest Boots/Runs/
Matches columns, command, stop and missing capability. A title that does
not boot is an acceptable recorded result for this brief. Keep captures
and logs outside tracked source; keep all temporary/build files under
this clone's `target/`, never `/tmp`.

## What this must not do

- Never consult any other emulator implementation, locally or online.
- Never copy BIOS/disc bytes, fragments, derived dumps or disassembly into
  the repository, tests, commits, documentation or captured log excerpts.
- Never add BIOS/title-specific patches, register return values, fake
  completions, fabricated NVRAM contents, or host framebuffer addresses.
- Never weaken tests, replace corpus-defined behavior with observed BIOS
  expectations, modify the demonstration ROM to hide a failure, add a
  remote, push, install a display or download dependencies.

## Choices the corpus leaves open

Name any unresolved drive parameter/status encoding, board revision/strap,
NVRAM initialization, clock-domain ratio, scanout interpolation or timing
that the attempt encounters. Separate explicit corpus statements from
deliberate model policies and refusals. State which missing specification
or synchronized hardware capture would settle each gap. Program execution
shows which path was exercised; it does not establish hardware correctness.

## Constraints and deliverables

Work only in the assigned clone. External BIOS/discs are read-only inputs.
Read existing project interfaces only for integration. Preserve SPDX
headers; new work is MIT. Cite each hardware change at its routine. Add
focused tests for any new observable mechanics using synthetic inputs,
with an independent oracle from the cited passage and no proprietary data.

Deliver committed code, focused tests, a `machine.boot_title` ledger row
with honest authority/licence/implementer/status/evidence and notes, a
module-documentation section, the compatibility result and regenerated
ledger pages. Use `status = "unit"` only for actual test coverage; never
claim a hardware trace. Run `./check.sh` with scratch outside `/tmp` and
report its exact final line. End with what ran and what remains unsettled.
