# Brief 030 — regular speed, and faster

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routine:** `front.speed`

## What this is

The machine has a speed the hardware had. The user may also want it
faster. That is the front end's business, and it is the one place where
"faster" means something different from the project's word for it.

**`front.speed`** — the speed setting: the machine run at the hardware's
own pace, and the machine run as fast as the host allows.

## The two speeds, and what each means

**Regular.** The machine runs at the timing the hardware had — the
documented clock, the documented cycles per access, the documented frame
time. `crates/core/src/machine.rs` reports the cycles the machine
consumes, and the front end's loop advances the machine by them. The
picture is presented when the machine says the frame is finished, and the
next frame is not started before the hardware would have started it.

**Faster.** The machine is run as fast as the host can run it: the loop
does not wait for the frame time, and the picture is presented as soon as
it is drawn. The machine's *internal* timing is unchanged — the cycles it
reports, the accesses it makes and the state it reaches are the same; only
the host's pacing changes.

**That is the line.** The hardware's behaviour is fixed (CLEAN-ROOM.md
section 6): the *program* sees the same machine either way. What changes
is how long the host takes to get there, and that is exactly what a user
asking for "faster" means.

## The two profiles, and the two speeds

They are not the same axis, and the difference is worth keeping straight:

- the **profile** decides what the *machine* may skip and how the picture
  is presented — `crates/core/src/profile.rs`;
- the **speed** decides how fast the *host* runs the machine.

The regular profile at the faster speed is a faithful 3DO that reaches the
same frame sooner. The optimised profile at regular speed is the same
machine presented larger. Both are legitimate, and they are independent.

## What you must write

`crates/front/src/shell.rs` (or beside it): the speed setting, and the
loop's pacing.

Read `crates/core/src/machine.rs` and `crates/core/src/profile.rs`
first: they say what the machine reports and what the profile permits.
Where the corpus settles the timing, cite it; where it does not — the
host's pacing is not the hardware's business — say so and record the
choice.

## Constraints

- Implement only what the corpus states, and only what this brief adds.
  Where either is silent, say so in a comment and record the choice.
- **Do not consult any other 3DO emulator's source, in this repository or
  anywhere else, and do not search the internet for an implementation.**
- Write the unit test named in the ledger row. The test asserts what this
  brief states — for instance, that the machine's reported cycles do not
  change with the speed setting.
- Comment the routine with the citation: `//! Authority: <document>, <section>.`
- New files carry `MIT` — the work is yours.

## Deliver

The code, the tests, the ledger row, and the section for
`docs/modules/front.md` that says what each speed means.
