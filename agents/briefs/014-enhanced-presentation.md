# Brief 014 — the enhanced 3DO's presentation

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routine:** `enhance.present`

## What this is

The project ships two machines from one codebase: the **standard 3DO**, the
machine the 3DO Company built, and the **enhanced 3DO**, the same machine
as if it had been built today — it runs the original games and presents
them as a modern display would.

This routine is the enhanced 3DO's picture.

**`enhance.present`** — the presentation layer: the frame the raster
engine drew is presented larger, reconstructed with a filter, and with its
colours corrected for the display it is presented on.

## The rule this routine lives under

> The emulated hardware's behaviour is fixed. An optimisation may change how
> the work is done; it may never change what the hardware does.

So the presentation is a **presentation-only** transformation. It runs after
the frame has been drawn, it reads only the frame, and it changes nothing
the program can read: the picture the program drew, the colours it chose,
the timing it sees. The standard 3DO's picture is untouched by it, and the
enhanced 3DO presents the same picture.

The difference is observable by definition — a bigger picture is a bigger
picture — so it is declared: in the ledger row, and in
`docs/compatibility.md`.

## What the corpus settles, and what it does not

The corpus settles the hardware's picture: its width comes from the
documented `DISPMOD` fields (*Opera Hardware Addresses*, 1993-10-20,
sections 2.1 and 2.4), and its colours from the cel formats (WO 94/10643,
Tables 1.1 and 1.6-1.7). `crates/core/src/enhance.rs` already decodes the
modes; read it.

Everything else here — the scale factors, the filter, the colour
correction — is **new work by this project**, not hardware behaviour. It is
specified in this repository: in `CLEAN-ROOM.md` section 6, in the
[the two machines](../docs/two-products.md) page, and in this brief. Choose
it deliberately, say what you chose and why in the module's documentation,
and record in the ledger row's notes that it is project policy rather than
a passage the corpus states.

**Do not consult any other 3DO emulator's source**, in this repository or
anywhere else, and do not search the internet for an implementation —
not even for how an emulator presents a picture. The presentation is ours,
derived from the rules above. An implementer of an enhancement is held to
the same quarantine as an implementer of a routine.

## What you must write

`crates/core/src/enhance.rs`: the presentation. The scale factors, the
reconstruction, the colour correction, and the rule that they apply only
to the frame and only in the optimised profile.

The properties the reconstruction must have, so that a reviewer can check
it without trusting anybody:

- a flat field stays flat: a region of one colour presented at any scale
  comes out that colour;
- the picture's geometry does not move: the centre of the picture stays at
  the centre of the presented picture, and the presented picture's width
  is exactly the scale times the hardware's width;
- it is deterministic: the same frame at the same scale always gives the
  same pixels.

## Constraints

- Implement only what the corpus states, and only what this brief adds.
  Where either is silent, say so in a comment and record the choice.
- Write the unit test named in the ledger row. The test asserts what the
  rule above states.
- Comment the routine with the citation: `//! Authority: <document>, <section>.`
  — for the hardware facts, the corpus; for the policy, this brief and
  `CLEAN-ROOM.md` section 6.
- New files carry `MIT` — the work is yours.

## Deliver

The file, the tests, the ledger row, and a section for
`docs/modules/enhance.md` that says exactly what the enhanced 3DO's
picture is, and that the difference is declared.
