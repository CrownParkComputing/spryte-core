<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# Brief 051 — the Optimised profile's internal render surface

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routine:** `enhance.internal_surface`

## What this is

The **Optimised** profile draws each cel a second time at an internal scale
factor, sampling the source texture at its own pitch, so source detail the
hardware's frame dropped is kept. That second drawing is this routine. It is
a host-side re-render, not an emulation change: the machine's own frame is
still produced exactly as the hardware produced it, VRAM and registers and
program-visible timing are untouched, and the program sees the same RAM in
both profiles.

The corpus-backed cel engine now in the tree (`crates/core/src/madam/cel.rs`,
routine `madam.cel`) is the thing that draws the hardware frame. Your work
sits beside it: the Optimised profile asks the engine for its source pixels
at the internal pitch, keeps the result in an owned host surface, and presents
that instead of the magnified hardware frame.

**A parked attempt exists** on the branch `aideck/42427f54/6` in the
maintainer's repository (a first implementation of this routine, with
`crates/core/src/madam/internal.rs`). It was written before the corpus cel
engine landed and it now conflicts with it in `crates/core/src/machine/cel.rs`
— the same CEL command registers are dispatched in two places. You may read
that branch: it is this project's own work, not another emulator's. You may
not read any other emulator, any other project tree, any internet
implementation, or any ROM source.

## What the corpus settles

- **WO 94/10644**, §3, equations 1–4 and Table 1.1 (the cel's source-to-
  destination mapping); **WO 94/10643**, Tables 1.1–1.6 (source pixels,
  preambles and PPMP inputs). These fix what a cel's source is and where it
  lands. The *scale factor* the Optimised profile draws at is not in the
  corpus: it is project policy, declared in `CLEAN-ROOM.md` section 6 and
  `SCOPE.md`, "Two products from one core".
- The cel engine's own rows in `spec/ledger.toml` (`madam.cel`,
  `madam.ppmp`) carry the corpus authority for the hardware frame. You do
  not restate it; you consume it.

## Constraints

- The hardware frame is unchanged. The internal surface is an extra
  rendering, never a replacement for the machine's own frame.
- The internal surface is an owned host image of hardware shading codes. It
  is never mapped into emulated VRAM or registers.
- Original profile: no internal surface at all. The engine's own frame is
  what is presented, unchanged.
- Do not weaken, skip or "optimise away" any hardware behaviour to make the
  surface work. If the engine cannot supply a source pixel, that is an
  honest limit and the surface says so.
- Do not read another emulator. Do not read the maintainer's working tree
  `$HOME/projects/cleanroom-3do`; work in your own clone.
- Do not modify `check.sh`, `tools/ledger-gen`, or the gate's expectations.

## What you must write

1. The internal surface: an owned buffer, the internal scale factor, and the
   source-pixel sampling that resolves a cel's source at the internal pitch.
2. The wiring in `crates/core/src/machine/cel.rs` so that the **one** CEL
   command dispatch serves both profiles: the hardware frame as the engine
   draws it, and the internal surface as the Optimised profile's extra
   rendering. There must be exactly one dispatcher.
3. Unit tests: that Original produces no internal surface and its frame is
   byte-identical to the hardware frame; that Optimised produces a surface
   whose dimensions are the scaled ones; that a flat field stays flat at the
   internal pitch; that the surface never appears in Original; that a source
   the engine cannot supply is refused rather than invented.
4. A ledger row `enhance.internal_surface` in `spec/ledger.toml`, with the
   authority quoted above, `authority_kind = "derived"`, `licence = "MIT"`,
   `status = "unit"`, a `unit_test` path that exists in the tree, and honest
   `notes` naming what is not claimed (no FZ-1 trace, no title run, no
   integration).
5. The module page under `docs/modules/enhance.md` and any generated ledger
   page (`cargo run -p ledger-gen`).

## Verify

```
./check.sh
```

must end with `check: everything passes`. Commit your work on your branch.
