# Brief 035 — the host side: a thread, a mailbox, a ring

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routines:** `host.thread`, `host.frame`, `host.audio`

## What this is

The machine runs on its own thread, and the front end takes what it
produces. That is the host side, and it carries no hardware knowledge at
all — which is why it may be adapted from this project's own earlier
front end.

**`host.thread`** — the emulator thread: one machine running, one pacing
policy, and the machine's frame and audio handed over.

**`host.frame`** — the frame handover: a triple-buffered mailbox, so the
machine can draw the next frame while the front end is still showing the
last one, and no frame is ever half-written.

**`host.audio`** — the audio handover: a lock-free ring, so the machine's
samples reach the host without either side waiting for the other.

## Where this comes from

This project's own earlier Rust front end — the crate at
`~/.cache/r3do-lead` — has these three pieces, and they are this
organisation's own work (Crown Park Computing, MIT). They are
**host plumbing**: they decide nothing about what the hardware does.

Take the design and the code from `~/.cache/r3do-lead/src/frame_mailbox.rs`,
`~/.cache/r3do-lead/src/audio_ring.rs` and the thread-and-pacing part of
`~/.cache/r3do-lead/src/emulator.rs`, and re-point them at this project's
core — this project's `crates/core/src/machine.rs`, its profile, its
frame and its audio, which are written from the corpus.

**What must not come across.** That crate is, in its hardware parts, a
rewrite of the earlier C++ core, and this project exists because that
core's hardware knowledge cannot be carried forward. So:

- take the **host side only** — the thread, the pacing, the mailbox, the
  ring;
- take **nothing** that decides what the hardware does. The formatted
  empty NVRAM image that crate carries is a hardware fact, not plumbing:
  leave it out, and say in the ledger notes that the NVRAM's initial
  contents are a gap this project has not closed.

This is the one place where the earlier work is read, and it is read for
its plumbing only. The quarantine — no other 3DO emulator's source, in
this repository or anywhere else, and no searching the internet for an
implementation — still applies to everything else.

## The pacing policy

One policy, and it is the project's: the **regular** speed runs the
machine at the timing the hardware had, and the **faster** speed runs it
as fast as the host can. `crates/core/src/profile.rs` says which work the
machine may skip; `crates/front/src/shell.rs` says what the speeds are.
The thread's pacing is the host's half of that, and the two must agree:
the machine's reported cycles do not change with the speed.

## What you must write

`crates/front/src/host.rs` — the thread, the frame mailbox, the audio
ring — and whatever the front end needs to use them.

## Constraints

- Implement only what the corpus states and what this brief adds. Where
  either is silent, say so in a comment and record the choice.
- Do not consult any other 3DO emulator's source, in this repository or
  anywhere else, and do not search the internet for an implementation.
- Write the unit test named in the ledger row. The test asserts what this
  brief states — for instance, that a frame is never half-written and that
  the machine's reported cycles do not change with the speed.
- Comment the routine with the citation: `//! Authority: <document>, <section>.`
- New files carry `MIT`.

## The licence basis, and where it goes

These files are adapted from this project's own earlier front end, which
is Crown Park Computing's own MIT work. That is **not** "written from the
corpus alone", so the licence basis in the ledger row must say so — the
same basis the earlier crate's own credits give — and the file's SPDX
header must carry it.

## Deliver

The code, the tests, the ledger rows, and the section for
`docs/modules/front.md` that says how the machine and the front end hand
over.
