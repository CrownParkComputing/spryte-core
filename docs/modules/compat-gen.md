<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# The compatibility gate

`compat-gen` writes the compatibility table and checks it.

Authority: SCOPE.md, milestone C7 ("with the Matches column backed by traces
rather than opinion"); docs/compatibility.md, "How a cell is filled";
CLEAN-ROOM.md, section 3 (evidence decides, and a row cannot claim evidence
that is not in the tree). Host policy, not a hardware claim: nothing here
describes what the 3DO does, only what this repository is allowed to assert.

```
compat-gen               render the table section into docs/compatibility.md
compat-gen --check       prove the table's claims against the tree
compat-gen --check --images
                          also hash every image in the library and compare
                          it with the digest the catalogue records
```

The table itself is rendered by `retro3do_library::table::render`, from the
catalogue in `spec/compatibility.toml` and the measurement records under
`assets/compat/records/`. The tool writes that rendering and checks it with
the same renderer, so the writer and the gate cannot drift apart.

## `compat-gen.gate`

The gate fails when:

- the committed table is not what the catalogue and the records render;
- a title of the catalogue has no row in the table;
- a verdict of `yes` carries no evidence, or carries an evidence path that
  does not exist, that is build output under `target/`, or that is not
  committed to this repository;
- a `Matches` verdict of `yes` cites no golden trace under `crates/trace` —
  a match is a trace and not an opinion;
- a `Boots` verdict of `yes` cites no captured frame under `assets` — a boot
  is a picture;
- a verdict of `no` or `unmeasured` carries no reason;
- an image the catalogue names is not in the library, or has no recorded
  SHA-256, or — with `--images` — does not hash to the digest the catalogue
  records;
- an image in the library has no row in the table.

Named test: `tools/compat-gen/src/lib.rs::tests::a_match_without_a_trace_is_refused`.
The other named tests check that a `yes` without evidence is refused, that a
`no` without a reason is refused, that the catalogue's digests are read, and
that the generated section is replaced between its markers.

The gate is part of `./check.sh`, so a table that claims more than the tree
can show fails the build.

## The order of the two commands

A measurement and the table are committed together:

```
cargo run -p retro3do-front --bin compat-report -- ...   # writes a record
cargo run -p compat-gen                                   # renders the table
```

`compat-gen --check` fails if the committed table is not what the records
say, so a record that lands without the table being re-rendered fails the
build with a message that says what to run. That is the point: the writer and
the gate are the same renderer, so a table cannot drift away from what was
measured.

## What is not claimed

The gate does not decide what the FZ-1 does, and it does not fill a cell. It
says that a cell may only say what the tree can show. A title that does not
work is a row with a recorded stop, and that is a result, not a failure of
the gate.
