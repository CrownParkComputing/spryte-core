<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# Brief 052 — C5: what a title's own code draws, with the cel engine in place

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routine:** `harness.title`

## What this is

C5's gate is: a title boots from its own disc image, and the frames its own
code draws are captured. C4 (mounting a `.chd`, resolving `LaunchMe`,
executing its first instruction) and the corpus cel engine (`madam.cel`) are
both in the tree now, so the blocked condition C5 was waiting on is gone.

Your job is to run that path and **record what actually happened**. A title
that boots to a black screen, or that stops at an unsupported operation, is
evidence. It is never permission to substitute a successful result, and the
row must not advance past `unit` unless the title's own code really drew the
frames.

## What the corpus settles

- **Opera Hardware Specification**, 1993-08-18, section 6.1.2 (printed
  p.113): reset executes the installed image's first instruction. Section
  2.3.0.0 (p.19): the board's big-endian operation. Section 3.14 (p.77):
  the drive. These are the passages the launcher rests on.
- **Panasonic FZ-1 Technical Guide (US)**, §4-2 and §4-3-1–4-3-3: the OSA's
  CD bus, the seven-byte command framing, the FIFO lengths.
- The BIOS and the disc are **input programs**. They are not hardware
  specifications and not source material: do not disassemble them, do not
  name their contents, do not copy from them, and do not present anything
  read from them as a hardware claim.

## Inputs (already on this machine)

- BIOS: `<library>/bios/panafz1.bin` (1 048 576 bytes).
- Disc: `<library>/games/Road Rash (USA).chd`
  (SHA-256 732b88ee6a8b5239702976fa147873f36be4688dc1da9de77a7f2555831ffd17).
- The evidence runner already in the tree:
  `tools/c5-title-boot.sh <rom> <disc> <outdir> [frames] [profile] [keep]`.
  The output directory must not exist.

## What you must write

1. Run the runner headless, in the **Original** profile, from your clone,
   with your scratch inside the clone (`TMPDIR=$PWD/target/agent-tmp`).
   Capture the frames it produces.
2. Report, from the machine's own observations only: the number of frames
   the title's code drew, the first instruction count at which the picture
   stopped changing, the last frame, and the first unsupported operation if
   the machine stopped. If the machine stops, name the operation exactly as
   the machine reports it (`UnsupportedAccess { device: …, offset: … }`),
   and say what that offset is in the corpus's address map or that the
   corpus does not settle it.
3. State plainly what the captured frames look like — count the distinct
   colours and the non-black pixels of the last frame, so a reader is not
   asked to take "it drew something" on trust.
4. Update the `harness.title` row's `notes` in `spec/ledger.toml` with that
   measured evidence, and leave `status` at `unit` unless the title's own
   code demonstrably drew the frames — in which case say exactly why it
   qualifies as `integrated`, and name the frame.
5. If the machine stops on an operation the corpus describes, that is the
   next routine's business, not yours: record it as a residual gap with the
   corpus passage that would settle it. Do not implement the missing
   hardware in this brief.
6. Copy the captured frames into `assets/` **only** if they are a title's
   own output and you name the title, the profile and the exact run
   command. Otherwise keep them in `target/` and say where.

## Constraints

- Do not read another emulator, another project tree, an internet
  implementation, or any ROM source.
- Do not read the maintainer's working tree
  `$HOME/projects/cleanroom-3do`; work in your own clone.
- Do not fake a frame, do not synthesise a picture, and do not make the
  runner report success it did not have.
- Do not modify `check.sh`, `tools/ledger-gen`, or the gate's expectations.
- Never write to `/tmp`; keep scratch inside your clone.

## Verify

```
./check.sh
```

must end with `check: everything passes`. Commit your work on your branch.
