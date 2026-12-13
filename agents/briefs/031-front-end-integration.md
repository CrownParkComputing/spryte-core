# Brief 031 — the front end's shell, whole

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routines:** `front.shell`, `front.speed`, `front.launch`, `front.image`,
`front.playlist`

## What this is

Three implementers each extended the front end's shell, and the shell is
one file. It has to be one file again, with all three of them in it.

- The **speed** agent wrote `front.speed`: Regular (the machine's own
  pace) and Faster (no host waits), the host's pacing, and F3/F4.
- The **launch** agent wrote `front.launch`: the ROM in the machine's ROM
  window, the disc mounted on the drive, and the hand-over.
- The **images** agent wrote `front.image` and `front.playlist`: opening a
  CHD, a BIN/CUE or an ISO, reading it into memory, and following a
  playlist for a title that spans two discs. It put its work in
  `crates/front/src/image.rs` and `crates/front/src/playlist.rs`, and
  changed the shell's `Disc` type to the playlist's.

Their three versions of `crates/front/src/shell.rs` are in this
repository's history:

```
git show feature/speed-agent:crates/front/src/shell.rs
git show feature/boot-agent:crates/front/src/shell.rs
git show feature/images-agent:crates/front/src/shell.rs
```

Reading this project's own work is not what the quarantine forbids. The
quarantine forbids any other 3DO emulator's source, in this repository or
anywhere else, and the internet.

## What you must write

One `crates/front/src/shell.rs` that has all three:

- the **speed** setting, the host's pacing, and F3/F4;
- the **launch**: the ROM, the disc, the machine's boot, and the hand-over;
- the **image** and **playlist** types, mounted on the drive.

Where two of them disagree about a name or a signature, keep the one that
the module's page and the ledger row already describe, and change the
other. Where the three do not fit together, say so in a comment and record
the choice in the ledger row's notes.

The behaviour of each of the three must survive: the speed must not change
the machine's reported cycles, the launch must not read the BIOS or a disc
image for what it says about the hardware, and the image must be read into
memory rather than streamed.

## The ledger and the module page

The three agents each added rows and each wrote into
`docs/modules/front.md`. One row per routine, and one page with one
section per routine — the gate checks both, and it fails if a row claims a
test that is not in the tree or a page that has not been regenerated.

## Constraints

- Implement only what the corpus states and what the three briefs add.
  Where it is silent, say so in a comment and record the choice.
- **Do not consult any other 3DO emulator's source, in this repository or
  anywhere else, and do not search the internet for an implementation.**
- Write the unit tests named in the ledger rows. They assert what the
  cited passage states.
- Comment each routine with its citation: `//! Authority: <document>, <section>.`
- New files carry `MIT` — the work is yours.

## Deliver

The whole shell, the tests, the ledger rows, and the section for
`docs/modules/front.md`.
