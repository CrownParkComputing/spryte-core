# Brief 021 — the disc

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routines:** `disc.volume`, `disc.directory`

## What this is

The machine reads discs. The corpus does not describe the disc: the Opera
Hardware Specification says, of CD control, "This is now entirely a user
interface concern and not part of the hardware specification". What the
3DO's disc actually is, then, is a published standard plus the 3DO
Company's own extensions to it.

**`disc.volume`** — the disc's volume: the standard's primary volume
descriptor, its blocks, and the logical block size.

**`disc.directory`** — the directory tree the standard describes, and the
3DO's own extensions to it.

## What the corpus settles, and how

**ISO/IEC 9660** is the international standard for optical-disc file
systems, and the 3DO's disc is built on it. The standard is not
redistributable, and it is not vendored, so it is cited the way ARM's
DDI 0100I is: **by name and clause**. The clauses that matter are the
ones that say what a primary volume descriptor holds, how a directory
record is laid out, and how a path is resolved. Work those clauses out
yourself and write down what you used — the reader has to be able to
follow.

**The 3DO's extensions are not documented in anything the project may
read.** They are, however, *observable*: the discs the machine will run
are published images, and their structure is evidence in the same sense
a hardware trace is. So:

- Look at the published disc images — `~/3do-library/games/*.chd` (the
  library) and `~/3do-work/rr3do.iso` (a plain ISO of one title). The
  `.chd` files are compressed and need a converter; the `.iso` is not.
- Record what you observe: the offsets, the field values, the structures.
- Record each observation as an **observation**, with the image's name and
  its SHA-256, and say plainly in the ledger row's notes that the corpus
  does not state them. An observation is evidence; it is not a
  specification, and the row must say which of its claims are one and
  which are the standard's.
- Where the standard and the observation disagree, say so and follow the
  standard, or follow the observation and say why.

**What you must not do:** do not read another 3DO emulator's disc-reading
code, in this repository or anywhere else, and do not search the internet
for an implementation. Do not reverse-engineer the 3DO Company's BIOS to
find out how the drive works; that is the platform's own program, and the
project's rule is that the documentation decides, with observations
recorded as observations.

## The gap this routine does not close

The **drive's register interface** — how the CPU reaches the drive — is
not in the corpus and is not in the disc. The disc is the data; the drive
is the hardware. This routine delivers the disc's contents and says so.

## What you must write

`crates/core/src/disc.rs`: the volume, the directory tree, and the
loader that hands the machine's file system what it finds.

## Constraints

- Implement only what the standard states and what the observations
  support. Where both are silent, say so in a comment and record the
  choice.
- Write the unit test named in the ledger row. The test asserts what the
  cited passage states.
- Comment the routine with the citation: `//! Authority: <document>, <section>.`
- New files carry `MIT` — the work is yours.

## Deliver

The file, the tests, the ledger rows, and a section for
`docs/modules/disc.md` that says which claims are the standard's and
which are observations, with the images they were observed on.
