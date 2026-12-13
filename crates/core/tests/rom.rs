// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0
// Compile the ROM checks independently of the core's device implementations.
// The module is shared with the library, so a constant this binary does not
// reach (the bundled demonstration image) is not dead code in the crate.
#[allow(dead_code)]
#[path = "../src/rom.rs"]
mod rom;
