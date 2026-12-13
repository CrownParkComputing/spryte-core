<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# The library

The acceptance list: the 3DO's commercial library, and what has been measured
about each title of it.

Authority: SCOPE.md, milestone C7; docs/compatibility.md, "The library" and
"How a cell is filled"; CLEAN-ROOM.md, section 6. The corpus says nothing
about how a host measures a title, so everything below is this project's own
policy, recorded in [`spec/ledger.toml`](../../spec/ledger.toml). None of it
decides what the hardware does. It decides two things: what a claim in the
compatibility table has to be backed by, and how a measured run is turned into
that backing.

The rule the table rests on: a cell is filled from a measurement or it says
that nothing has been measured. A title that has not been run says so, and
says why. No cell is ever an expectation.

## `library.acceptance_list`

`retro3do_library::catalog::Catalog::parse` reads `spec/compatibility.toml`:
one `[[title]]` row per title, with the images this project holds for it, the
BIOS it is run with, and a note. A row with no image says so, and a title
that is not in the list is not in the library.

The catalogue carries 247 rows: the 243 titles the public listing of 3DO
software gives under "Commercially released games", each with its developer,
publisher, regions and first release date, and the four titles this project
listed earlier that the listing does not carry. That listing is a catalogue
of titles; it is used for nothing else, and it decides nothing about the
machine. `tools/library-listing.py` re-derives its rows from the page, so the
vendored list can be checked against the source rather than trusted.

Every image a row names is recorded with the SHA-256 of the file, so an image
is identified by its content and not by its file name. All twelve agree with
the hashes published in [Disc contents](disc.md).

The images and the BIOS are not in this repository. They are inputs the
machine reads, and the BIOS is The 3DO Company's program.

Named test: `crates/library/src/catalog.rs::tests::reads_the_acceptance_list`.

## `library.measurement_record`

`retro3do_library::record::TitleRecord` holds a title's four columns as
`Outcome`s: a verdict (`yes`, `no` or `unmeasured`), a reason, and the
evidence the verdict rests on. A yes carries the evidence, a no carries the
stop, an unmeasured carries the reason nobody has looked. The record also
keeps the run's own numbers: frames, instructions, cycles, bytes read from
the disc, the digest of the picture and where the picture was kept.

The format is TOML, one `[[record]]` row per file under
`assets/compat/records/`, with a `[record.boots]`, `[record.runs]`,
`[record.matches]` and `[record.optimised]` section each carrying a verdict,
a reason and any evidence paths.

The record is the only place a claim about a title lives. The catalogue says
what the project holds; the record says what was measured.

Named test: `crates/library/src/record.rs::tests::a_record_round_trips_through_toml`.

## `library.compatibility_table`

`retro3do_library::table::render` renders the table from the acceptance list
and the measurement records: a column says yes, no or not measured, and never
anything else. The Optimised column says same or differs, because the
question it answers is whether the two profiles agree.

The table is generated. Nothing in it is written by hand, and
[`compat-gen.gate`](compat-gen.md#compat-gen.gate) is what keeps it from
becoming a list of opinions.

Named test: `crates/library/src/table.rs::tests::a_measured_title_shows_its_verdicts`.

## `library.measurement_runner`

`retro3do_library::runner::observe` boots the machine the way the launcher
does — the same board, the same ROM aperture, the same picture delivery — with
the disc mounted when one is given, and runs it under a budget of frames or
instructions. It reports the frames completed, the instructions and cycles
taken, the bytes read from the disc, the last picture drawn and the reason
the run ended.

Two things are deliberately not claimed: a captured frame shows that something
was drawn, not that the title reached its own start screen, and the runner
never decides what the hardware does. The budget is a host choice, not a
hardware timeout.

Named test: `crates/library/src/runner.rs::tests::a_rom_that_never_draws_produces_no_picture`.

## `library.picture_digest` and `library.picture_compare`

`library.picture_digest` computes the SHA-256 of a picture's pixels, so two
captures can be named as the same picture. It says that two pictures are
identical; it does not say that either of them is the right picture.

`library.picture_compare` compares the original profile's picture with the
optimised profile's: identical, the same size with some pixels differing, or
a different size. It reports the difference; it does not decide whether the
difference is allowed. The ledger's declared upgrades answer that question,
and a difference that is not declared is a divergence.

Named tests: `crates/library/src/digest.rs::tests::a_frame_of_pixels_has_a_stable_digest`
and `crates/library/src/compare.rs::tests::a_different_pixel_is_reported_with_its_position`.

## Writing a measurement

A measurement and the table are committed together. `compat-report` writes
the record under `assets/compat/records/`, and `cargo run -p compat-gen`
renders the table from the catalogue and the records; the gate in
[`compat-gen.gate`](compat-gen.md#compat-gen.gate) fails the build if the
two disagree.

## What is not claimed

No title has been measured in both profiles yet, and no Matches claim is
backed by a golden trace. The one title with a record — Road Rash — carries a
measured *no*: the FZ-1 BIOS ran 600 frames without the drive ever being
read. The record is a measurement of this project's machine; where it cites a
golden trace, that trace is the corroboration, and the record is not.
