# Brief 034 — the console in the window

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routine:** `front.console`

## What this is

The launcher puts the game's picture in a window. This brief puts it in
the machine's window instead: the FZ-1 itself, with the picture on its
screen.

**`front.console`** — the FZ-1 as the launcher shows it: the model, the
picture on the screen, the tray, the lamps.

## The model

`~/Projects/3do-model` — Crown Park Computing's own FZ-1, MIT, and
procedural: everything in it comes out of `build_fz1.py`, so a correction
is an edit to a number there rather than a nudge in the viewport. Blender
is installed here, so the model can be rebuilt.

Its README is the specification for how a front end uses it, and it says
what a front end gets:

- `fz1.glb` — the console alone, no lights, cameras or backdrop;
  `fz1-open-pose.glb` — the same console with the tray out.
- the node tree a front end sees: `FZ1_Body` (everything that does not
  move, one mesh), `PowerButton` and `OpenCloseButton` (pressable: their
  own nodes, so a front end can work them), `ReadyLamp` (red, emissive —
  power) and `AccessLamp` (green, emissive — CD access), and `TrayRoot`
  (the only animated node) with `FZ1_Tray` and `Disc` under it;
- the `TrayOpen` action: closed on frame 1, fully out on the last frame,
  so the front end plays it forwards to open the drawer and backwards to
  close it;
- the panels are measured off the FZ-1 service manual's own elevations,
  and `ref/` holds the photographs they were checked against.

**The screen is not modelled.** The model has no screen, and the FZ-1's
screen is the surface the picture belongs on. So the first part of this
routine is to add it: an object on the console's top, with its own node —
`FZ1_Screen` — so the front end has a surface to put the picture on, and
with the glass part of the material. Measure it the way the model measures
everything else: from the elevations and the photographs in `ref/`, as
numbers in `build_fz1.py`. Rebuild with Blender and ship the new `.glb`
files.

## What the launcher does with it

- The picture the machine presents — the standard 3DO's picture, or the
  enhanced 3DO's larger reconstruction, according to the profile — is
  drawn on the screen.
- The **READY** lamp is red and means power: it is lit when the machine
  is running.
- The **ACCESS** lamp is green and means CD access: it is lit while the
  drive is reading, and the tray is played open when the disc changes.
- The power and open/close buttons are pressable, so a front end can work
  them.

## The renderer

`wgpu` 30 and `gltf` 1.4 are in the cargo cache, and so are the `egui`
crates; choose what you need and say what you chose. The agent's sandbox
has no network, so **a crate that is not in the cache cannot be added** —
if you need one, say so in the branch's notes rather than reaching for it.

## What this must not do

- Do not change the machine, the drive or the presentation. The picture
  on the screen is the machine's picture, as the profile presents it.
- Do not consult any other 3DO emulator's source, in this repository or
  anywhere else, and do not search the internet for an implementation.

## What you must write

`crates/front/src/console.rs` — the console, the screen, the lamps, the
tray — and the model change in `~/Projects/3do-model`, if you add the
screen.

The model's change is in another project: say what you changed there, and
copy the resulting `.glb` files into this repository's assets so the
launcher has them.

## Constraints

- Write the unit test named in the ledger row. The test asserts what this
  brief states — for instance, that the lamp states follow the machine's
  state and that the tray opens when the disc changes.
- Comment the routine with the citation: `//! Authority: <document>, <section>.`
- New files carry `MIT` — the work is yours.

## Deliver

The code, the model change, the tests, the ledger row, and the section
for `docs/modules/front.md` that says what the console shows.
