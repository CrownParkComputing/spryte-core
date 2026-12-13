# Brief 012 — the two enhancements

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routines:** `enhance.resolution`, `enhance.speed`

## What the hardware does

The corpus fixes what the hardware does and how long it takes, and it
gives the hardware's output resolution explicitly.

The 3DO's output resolution is set by bits in the CLIO's registers and in
the display list's control word:

- *Opera Hardware Addresses*, 1993-10-20, section 2.4 "CLIO": the
  `DISPMOD` bits, "bits 12->10 DISPMOD 0=320, 1=384, 2=512, 3=1024" and
  "bits 6->5 DISPMOD 0=320, 1=384, 2=NU, 3=NU" (`corpus/text/opera_hardware_addresses_1993-10-20.txt`),
  and the resolution statement "240V x 320H".
- the 3DO SDK's `corpus/sdk/hardware.h`: `VDL_DISPMOD_MASK`,
  `VDL_DISPMOD_320`, `VDL_DISPMOD_384`, `VDL_DISPMOD_512`,
  `VDL_DISPMOD_640`, `VDL_DISPMOD_1024`, `VDL_480RES`, `VDL_640SC`.

The SDK's list of modes and the document's list of modes are not the same
list. That is a disagreement in the corpus, and it is worth settling
deliberately: say which one you followed and why, and record it.

**`enhance.resolution`** — the *optimised* profile may present the same
picture at a higher resolution than the hardware's. The hardware's
resolution is fixed by the corpus; the enhancement is the one difference
the project declares as observable.

**`enhance.speed`** — the *optimised* profile may skip work whose result a
program cannot observe, and may run the raster engine ahead of the beam.
It may not skip anything a program can read.

## What you must write

`crates/core/src/enhance.rs`: the mode the hardware runs at, decoded from
the documented bits; the scaled framebuffer the optimised profile may
present instead; and the rule that decides whether a piece of work may be
skipped, with the machinery that enforces it.

`crates/core/src/profile.rs` already holds `Profile`, with
`may_skip_unobservable_work()` and `may_scale_output()`, and
`crates/harness/src/lib.rs` already holds `replay_under_both_profiles`,
which replays a trace under both profiles and reports a `ProfileMismatch`
when they disagree. Read both for the house style, and build on them
rather than beside them.

## The rule these routines live under

The emulated hardware's behaviour is fixed. An enhancement may change *how*
the work is done — and, for the resolution, the size of the picture, which
is observable by definition and therefore declared. It may never change
*what* the hardware does. The invariant that keeps them honest is the
golden trace: a trace captured from the real FZ-1 must replay identically
under both profiles, so an enhancement that changes anything a program can
read is a divergence, not an enhancement.

## Constraints

- Implement only what the corpus states. Where it is silent, say so in a
  comment and record the choice.
- Do not consult any other 3DO emulator's source, in this repository or
  anywhere else, and do not search the internet for an implementation.
- Write the unit test named in the ledger row. The test asserts what the
  cited passage states.
- Comment the routine with the citation: `//! Authority: <document>, <section>.`
- New files carry `MIT` — the work is yours.

## Deliver

The file, the tests, the ledger rows for both routines, and a section for
`docs/modules/enhance.md` that names the difference the resolution
enhancement introduces, where it is declared, and how an optimisation is
proved not to change what the machine does.
