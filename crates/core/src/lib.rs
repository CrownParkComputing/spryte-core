// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0
//
// The 3DO Interactive Multiplayer emulation core.
//
// Written from published specifications only: the 3DO patents, the 3DO SDK,
// ARM's architecture documentation, and measurements from real 3DO hardware.
// The corpus is listed in spec/authorities.md; the provenance of every
// routine is in spec/ledger.toml.
//
// No other 3DO emulator's source code has been consulted for anything in this
// crate. See CLEAN-ROOM.md for the policy that governs that, and
// agents/BRIEF.md for how a routine is handed to an implementer.

//! Authority: spec/authorities.md.
//!
//! The machine composes the chip modules below. The ledger in
//! spec/ledger.toml records each routine's implementation stage and the
//! specification that authorises it.
//!
//! A routine is added here only when its ledger row has an authority, a
//! licence basis and a test. `cargo run -p ledger-gen -- --check` fails the
//! build otherwise.

pub mod arm60;
pub mod audio;
pub mod clio;
pub mod counters;
pub mod disc;
pub mod drive;
#[path = "dsp.rs"]
pub mod dsp;
pub mod enhance;
pub mod launch;
pub mod machine;
pub mod madam;
pub mod memory;
pub mod mmu;
pub mod oma;
pub mod pbus;
pub mod profile;
pub mod rom;
pub mod slowbus;
pub mod sport;
pub mod vdlp;
pub mod xbus;

/// The version of this core, as reported to front ends.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_is_reported() {
        assert!(!VERSION.is_empty());
    }
}
