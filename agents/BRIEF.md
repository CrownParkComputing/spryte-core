# The brief

This is what an implementing agent is given. It is the mechanism that keeps
the work clean-room: the agent receives the specification text for one
routine and nothing else, so it cannot copy what it has not read.

An agent that has read another emulator's implementation of the routine in
question **must not** be given it. That is the whole rule, and this brief is
how it is carried out.

---

## Template

> **Routine:** `<ledger id>` — `<title>`
>
> **What the hardware does** (from the corpus):
>
> `<the specification text, quoted or transcribed, with its citation>`
>
> **What you must write:**
>
> `<the interface the rest of the core expects: module, type, function
> signature, error behaviour, thread-safety expectations>`
>
> **Constraints:**
>
> - Implement only what the specification above states. Where it is silent,
>   say so in a comment and choose a behaviour, and record the choice.
> - Do not consult any other 3DO emulator's source, in this repository or
>   anywhere else. Do not search the internet for an implementation.
> - Write the unit test named in the ledger row. **The test asserts what
>   the cited passage states** - not what you think the hardware does, and
>   not what another implementation does. It must fail if the
>   implementation is wrong, and must not depend on the rest of the core.
> - Comment the routine with the citation, in the form:
>   `//! Authority: <document>, <section>.`
> - Keep the file's SPDX header as it is. If the file is new, give it
>   `MIT` — the work is yours.
>
> **Deliver:** the file, the test, and a short note of anything the
> specification did not settle.

---

## Why the brief is committed

The brief is the evidence. If a routine's implementer received only the
specification, then the committed brief plus the ledger row is the whole
derivation path, and a reviewer can follow it without trusting anybody.

A brief that is not committed is a brief nobody can check.

---

## Choosing an implementer

- The agent starts with no memory of other emulators' code, and is given
  only this brief and the files it needs to edit.
- Agents that have seen a prohibited source are not eligible for that
  routine. The author of this repository has read parts of an earlier core,
  so the author is not eligible for those routines.
- One routine per brief. A brief covering several routines is acceptable
  only when they are all in the same document section and the implementer
  would naturally read them together.

---

## What the implementer does with a gap

When the documentation does not settle a behaviour, the routine must not
guess silently. The brief asks for a note, and the note goes into the ledger
row's `notes` field.

**The documentation is the oracle.** Nothing decides a routine's behaviour
except the passage it cites - not the machine, not the games, and certainly
not another implementation. Where the documentation is silent, the routine
records the gap, says what would settle it, and stops there rather than
filling it in from memory or from elsewhere.

Where the specification is silent and a choice is required — the exact
sequence of a noise generator, for instance — the choice is made on purpose
and documented, and it is not made to match another implementation.
