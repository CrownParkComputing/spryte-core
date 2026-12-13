# Brief 016 — the front end

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routine:** `front.shell`

## What this is

The two products need something to look at: a window, a pad, and a disc
picker. That is the front end, and it is **not part of the clean room**,
because it emulates nothing — it shows the machine's picture and passes
the pad's buttons in.

**`front.shell`** — the shell around the core: the window the picture is
presented in, the pad the player holds, and the choice of disc.

## What the corpus settles

Nothing about the front end is settled by the corpus, and that is correct:
nothing in the corpus describes a window. The front end is new work by
this project.

What it must not do is change the machine:

- the picture it shows is the machine's picture — the standard 3DO's, or
  the enhanced 3DO's presentation of it, according to the profile the
  caller chose;
- the buttons it passes in are the pad's buttons, as the player bus
  reports them (`crates/core/src/pbus.rs`);
- it reads the machine's state and writes the machine's registers; it
  never emulates anything itself.

The one thing a front end may change is the profile, and only between the
two the project defines. It may not invent a third.

## What you must write

`crates/front/` — the crate: the window, the input, the disc picker, and
the loop that pumps them.

The project uses SDL3 for this, and SDL3 is what the other ports in this
repository already use. Read `crates/core/src/profile.rs`,
`crates/core/src/enhance.rs` (the presentation), `crates/core/src/pbus.rs`
(the pad) and `crates/core/src/madam/frame.rs` (the picture) before you
start; they say what the front end is allowed to touch.

## Constraints

- Do not consult any other 3DO emulator's source, in this repository or
  anywhere else, and do not search the internet for an implementation.
  This applies to the front end too: another emulator's front end is
  still another emulator's source.
- Write the unit test named in the ledger row. The test asserts what this
  brief states — for instance, that the front end presents the picture it
  is given and does not modify it.
- Comment the routine with the citation: `//! Authority: <document>, <section>.`
  — here, this brief and `CLEAN-ROOM.md` section 6.
- New files carry `MIT` — the work is yours.

## Deliver

The crate, the tests, the ledger row, and a section for
`docs/modules/front.md` that says what the front end may and may not do.
