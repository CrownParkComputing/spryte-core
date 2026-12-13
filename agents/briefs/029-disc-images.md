# Brief 029 — the disc images, and the playlists

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routines:** `front.image`, `front.playlist`

## What this is

The library on this machine is in three different shapes, and one title
spans two discs. The front end has to open whichever the user picked and
hand the machine something it can read sectors from.

**`front.image`** — the disc image: opened, whatever its shape, and
presented as a source of sectors.

**`front.playlist`** — the playlist: the titles that span two discs, and
the swap between them.

## The shapes, and what each is

| Shape | What it is | How to read it |
|---|---|---|
| `.chd` | MAME's "Compressed Hunks of Data" container: a header, a metadata block and Huffman-compressed sectors | the `chd` crate (0.4.0, BSD-3-Clause) — an independent Rust implementation of the format, not MAME's code |
| `.iso` | a plain ISO 9660 disc image | `opticaldiscs` (MIT) |
| `.bin` + `.cue` | a track image and the cuesheet that says what the tracks are | `opticaldiscs` (MIT) |
| `.m3u` | a playlist: a list of the discs a title spans, one per line, with `#` comments | a plain-text format; cite it by name |

`opticaldiscs` covers ISO and BIN/CUE. It has a `chd` feature, but that
feature pulls in MAME's own CHD core: **do not use it** — the `chd`
crate is an independent implementation, and MAME's code is not needed in
this tree.

These are file formats, not hardware: the drive's behaviour — its
commands, its FIFOs, its burst — is `crates/core/src/drive.rs`'s, written
from Panasonic's guide. The front end only supplies sectors.

## The decision this brief makes

**The image is read into memory, not streamed from the file.** A disc
image is 300-600 MB here, the machine's host has room for it, and a
sector read then costs nothing but a copy. This is a *host* decision: the
drive's timing — its 32 KB buffer, its FIFO, its burst rate — is emulated
either way, so what the program sees is the same. Say so in the ledger
notes, and say what happens when the image is too large to hold (the
project's choice: fall back to reading from the file, and record it).

Where the sectors come from is the front end's business and the drive's
business is unchanged: the drive still answers with its documented
behaviour.

## The playlist

A title that spans two discs — Wing Commander III is the one here —
is listed in an `.m3u`. The playlist names the discs in order. When the
program asks for the next disc, the machine must be given the next one,
which means the machine has to be told the disc changed: the front end
supplies it, and the drive's media-change path — DIPIR, in
`crates/core/src/xbus.rs` — is how the machine learns.

**`front.playlist`** — the playlist: the discs in order, which one is
mounted, and what happens when the next is asked for.

## What you must write

`crates/front/src/` — the image handling and the playlist.

Read `crates/front/src/shell.rs`, `crates/core/src/drive.rs`,
`crates/core/src/disc.rs` and `crates/core/src/xbus.rs` first: they hold
what the machine expects, and this is the house style.

## Constraints

- Implement only what the corpus states, and only what this brief adds.
  Where either is silent, say so in a comment and record the choice.
- **Do not consult any other 3DO emulator's source, in this repository or
  anywhere else, and do not search the internet for an implementation.**
  That includes MAME: its CHD core is not to be used, and the `chd`
  crate's independent implementation is what this project uses.
- Write the unit test named in the ledger row. The test asserts what the
  cited passage states.
- Comment the routine with the citation: `//! Authority: <document>, <section>.`
- New files carry `MIT` — the work is yours.

## Deliver

The code, the tests, the ledger rows, and the section for
`docs/modules/front.md` that says which shapes the front end opens and
what it does with a playlist.
