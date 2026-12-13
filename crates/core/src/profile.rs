// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0
//
// Which of the two machines this core is presenting.
//
// The emulated hardware's behaviour is fixed. An optimisation may change how
// the work is done; it may never change what the hardware does. So the core
// has one implementation of the machine and two ways of running it, and the
// profile says which work may be skipped.
//
// The thing that keeps the two honest is the trace: a golden trace captured
// from real hardware must replay identically under both profiles. The
// optimisation changes the timing; the trace must not notice.
//
// Authority: CLEAN-ROOM.md, section 6, "Two profiles, one codebase".

use std::fmt;

/// The mode the core is running in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Profile {
    /// Every instruction, every cycle count, every register access, exactly
    /// as the hardware performs it. Slow, and right.
    Original,
    /// Work whose result a program cannot observe may be skipped, and the
    /// output may be rendered larger. Nothing a program can read may differ
    /// from the original profile.
    Optimised,
}

impl Profile {
    /// Whether work whose result is not observable may be skipped.
    ///
    /// The examples the project has in mind: recomputing a value that was
    /// already written, skipping a cycle the software cannot see, running
    /// the raster engine ahead of the beam.
    pub fn may_skip_unobservable_work(self) -> bool {
        matches!(self, Profile::Optimised)
    }

    /// Whether the framebuffer may be produced at a higher resolution than
    /// the hardware's.
    ///
    /// This is the one difference that is deliberately observable, so it is
    /// the one that gets declared in the ledger and the compatibility list.
    pub fn may_scale_output(self) -> bool {
        matches!(self, Profile::Optimised)
    }

    /// Both profiles replay every golden trace. That is the invariant, and
    /// it is why this is not a choice a caller makes.
    pub fn replays_traces(self) -> bool {
        true
    }

    /// Whether a hardware compromise -- dithering, colour banding, dropped
    /// frames, a low decode rate -- may be lifted in host presentation.
    ///
    /// "Upgrade the game, not the output" (docs/two-products.md): the lift
    /// is new project policy, declared routine by routine in the ledger.
    /// What the machine holds and what a program can read -- VRAM,
    /// registers, emulated program-visible timing -- is unchanged; only
    /// the host presentation differs, and that difference is declared.
    pub fn may_lift_compromises(self) -> bool {
        matches!(self, Profile::Optimised)
    }
}

impl fmt::Display for Profile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Profile::Original => f.write_str("original"),
            Profile::Optimised => f.write_str("optimised"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_optimised_profile_may_skip_work() {
        assert!(!Profile::Original.may_skip_unobservable_work());
        assert!(Profile::Optimised.may_skip_unobservable_work());
    }

    #[test]
    fn only_the_optimised_profile_may_scale_output() {
        assert!(!Profile::Original.may_scale_output());
        assert!(Profile::Optimised.may_scale_output());
    }

    #[test]
    fn both_profiles_replay_traces() {
        assert!(Profile::Original.replays_traces());
        assert!(Profile::Optimised.replays_traces());
    }

    #[test]
    fn only_the_optimised_profile_may_lift_compromises() {
        assert!(!Profile::Original.may_lift_compromises());
        assert!(Profile::Optimised.may_lift_compromises());
    }
}
