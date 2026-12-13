// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0
//
// The integration harness.
//
// A golden trace captured from real 3DO hardware is replayed against the
// emulation core, and every read must come back with the value the hardware
// gave. This is the oracle that lets a routine claim the `traced` stage in
// spec/ledger.toml.
//
// Authority: docs/hardware/traces.md describes the capture procedure and the
// trace format; crates/trace parses it.

use retro3do_core::profile::Profile;
use retro3do_trace::{Op, Trace};

pub mod selftest;
pub mod title;

// The contract lives with its implementation to avoid a core -> harness ->
// core dependency cycle. Preserve the harness's public trait path.
pub use retro3do_core::machine::Device;

/// Where a replay diverged from the hardware.
#[derive(Debug, PartialEq, Eq)]
pub struct Divergence {
    pub op: usize,
    pub addr: u32,
    pub expected: Vec<u8>,
    pub got: Vec<u8>,
}

/// The two profiles disagreed about a trace.
///
/// This is the failure the project cares about most: an optimisation that
/// changes something a program can read.
#[derive(Debug, PartialEq, Eq)]
pub struct ProfileMismatch {
    /// The profile whose replay differed from the original's.
    pub profile: Profile,
    /// Where that replay diverged.
    pub divergence: Divergence,
}

/// Replay a trace against a device and report the first divergence.
pub fn replay(device: &mut impl Device, trace: &Trace) -> Result<(), Divergence> {
    for (index, op) in trace.ops.iter().enumerate() {
        match op {
            Op::Write { addr, bytes } => device.write(*addr, bytes),
            Op::Read { addr, bytes } => {
                let got = device.read(*addr, bytes.len());
                if got != *bytes {
                    return Err(Divergence {
                        op: index,
                        addr: *addr,
                        expected: bytes.clone(),
                        got,
                    });
                }
            }
            Op::Idle { cycles } => device.idle(*cycles),
        }
    }
    Ok(())
}

/// Replay a trace under both profiles, and require that they agree.
///
/// The invariant the project holds itself to: an optimisation may change the
/// timing, never what a program can read. So the same golden trace has to
/// replay identically under the original profile and under the optimised
/// one. A trace that only passes in one of them is a divergence, and this is
/// where that gets caught.
pub fn replay_under_both_profiles<D, F>(factory: F, trace: &Trace) -> Result<(), ProfileMismatch>
where
    D: Device,
    F: Fn(Profile) -> D,
{
    let mut original = factory(Profile::Original);
    replay(&mut original, trace).map_err(|divergence| ProfileMismatch {
        profile: Profile::Original,
        divergence,
    })?;

    let mut optimised = factory(Profile::Optimised);
    replay(&mut optimised, trace).map_err(|divergence| ProfileMismatch {
        profile: Profile::Optimised,
        divergence,
    })?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A device that answers every read with zero.
    struct Zeros;
    impl Device for Zeros {
        fn read(&mut self, _addr: u32, len: usize) -> Vec<u8> {
            vec![0; len]
        }
        fn write(&mut self, _addr: u32, _bytes: &[u8]) {}
        fn idle(&mut self, _cycles: u64) {}
    }

    const TRACE: &str = "\
name sample
device Panasonic FZ-1
op r 0x00c00000 4 00000000
op i 8
";

    #[test]
    fn a_matching_trace_replays_clean() {
        let trace = Trace::parse(TRACE).expect("parses");
        assert!(replay(&mut Zeros, &trace).is_ok());
    }

    #[test]
    fn a_wrong_value_is_reported() {
        let trace = Trace::parse("name sample\nop r 0x00c00000 4 deadbeef\n").expect("parses");
        let divergence = replay(&mut Zeros, &trace).expect_err("diverges");
        assert_eq!(divergence.addr, 0x00c0_0000);
        assert_eq!(divergence.expected, vec![0xde, 0xad, 0xbe, 0xef]);
    }

    /// The same device, but the optimised profile answers wrongly.
    struct DriftsOnlyWhenOptimised {
        optimised: bool,
    }
    impl Device for DriftsOnlyWhenOptimised {
        fn read(&mut self, _addr: u32, len: usize) -> Vec<u8> {
            if self.optimised {
                vec![0xff; len]
            } else {
                vec![0; len]
            }
        }
        fn write(&mut self, _addr: u32, _bytes: &[u8]) {}
        fn idle(&mut self, _cycles: u64) {}
    }

    #[test]
    fn both_profiles_agree_on_a_trace() {
        let trace = Trace::parse(TRACE).expect("parses");
        let result = replay_under_both_profiles(
            |_profile| DriftsOnlyWhenOptimised { optimised: false },
            &trace,
        );
        assert!(result.is_ok());
    }

    #[test]
    fn a_profile_that_drifts_is_caught() {
        let trace = Trace::parse(TRACE).expect("parses");
        let mismatch = replay_under_both_profiles(
            |profile| DriftsOnlyWhenOptimised {
                optimised: profile == Profile::Optimised,
            },
            &trace,
        )
        .expect_err("the optimised profile drifted");
        assert_eq!(mismatch.profile, Profile::Optimised);
    }

    #[test]
    fn machine_replays_bus_and_idle_operations_under_both_profiles() {
        //! Authority: Opera Hardware Specification (1993-08-18), section 2.5,
        //! p.29; Brief 015, synthetic machine wiring.
        use retro3do_core::clio::Revision;
        use retro3do_core::machine::{Machine, Timing, VideoTiming};
        use retro3do_core::memory::MemoryMap;
        use std::num::NonZeroU32;

        // Synthetic scheduling fixture, not an FZ-1 capture. Each aligned
        // trace access consumes one cycle; HCNT is sampled before that cycle.
        // Three access clocks plus 1798 idle clocks complete H=0..1800;
        // V advances from 4 to 5, using CLIO's documented counter limits.
        // The timer at 0108h is loaded with 3 and has no reload: after it
        // underflows it rests at -1 (Opera Hardware Specification §3.12), so
        // its count reads back FFFFh.
        let trace = Trace::parse(
            "name synthetic machine wiring
op w 0x100 4 78563412
op r 0x100 4 78563412
op r 0x03400030 4 02000000
op i 1798
op r 0x03400034 4 05000000
op r 0x03400108 4 ffff0000
op r 0x03400040 4 00040080
op w 0x03400044 4 00040000
op r 0x03400040 4 00000080
",
        )
        .unwrap();
        let result = replay_under_both_profiles(
            |profile| {
                let mut machine =
                    Machine::new(profile, Revision::Red, 0x0102_0000, MemoryMap::default());
                machine.board.chips.clio.write(0x0340_0108, 3);
                machine.board.chips.clio.write(0x0340_0200, 0x10);
                // RED's primary bit 31 is a summary of *enabled* secondary
                // sources (Opera Hardware Specification §3.11.1). Supply an
                // explicit pending+unmasked secondary edge so the read-back
                // includes the cascade this fixture expects.
                machine.board.chips.clio.write(0x0340_0060, 1 << 2);
                machine.board.chips.clio.write(0x0340_0068, 1 << 2);
                machine.set_timing(Timing {
                    timer_period: NonZeroU32::new(1),
                    video: Some(VideoTiming {
                        period: NonZeroU32::new(1).unwrap(),
                        counts_per_line: 8,
                        lines_per_field: 4,
                    }),
                });
                machine
            },
            &trace,
        );
        assert_eq!(result, Ok(()));
    }

    #[test]
    fn enhancement_dispatch_preserves_reads_and_bad_proofs_diverge() {
        use retro3do_core::enhance::speed::{execute_work, Observability};
        use std::cell::Cell;

        // A synthetic dispatcher fixture, not a capture or a model of any
        // hardware register. Only an FZ-1 capture can establish traced status.
        struct WorkDevice<'a> {
            profile: Profile,
            value: u8,
            bad_proof: bool,
            host_runs: &'a Cell<usize>,
        }
        impl Device for WorkDevice<'_> {
            fn read(&mut self, _addr: u32, len: usize) -> Vec<u8> {
                vec![self.value; len]
            }
            fn write(&mut self, _addr: u32, bytes: &[u8]) {
                self.value = bytes[0];
            }
            fn idle(&mut self, cycles: u64) {
                let delta = u8::try_from(cycles).unwrap();
                if self.bad_proof {
                    // Deliberately false proof: this result is read later.
                    execute_work(
                        self.profile,
                        Observability::Unobservable,
                        || {},
                        || self.value = self.value.wrapping_add(delta),
                    );
                } else {
                    execute_work(
                        self.profile,
                        Observability::Unobservable,
                        || self.value = self.value.wrapping_add(delta),
                        || self.host_runs.set(self.host_runs.get() + 1),
                    );
                }
            }
        }

        let trace = Trace::parse(
            "name synthetic enhancement dispatch\nop w 0x0 1 03\nop r 0x0 1 03\nop i 5\nop r 0x0 1 08\nop i 1\nop r 0x0 1 09\n",
        )
        .unwrap();
        let host_runs = Cell::new(0);
        let factory = |profile, bad_proof| WorkDevice {
            profile,
            value: 0,
            bad_proof,
            host_runs: &host_runs,
        };
        assert!(replay_under_both_profiles(|profile| factory(profile, false), &trace).is_ok());
        assert_eq!(host_runs.get(), 2); // Only Original executes the host work.
        let mismatch = replay_under_both_profiles(|profile| factory(profile, true), &trace)
            .expect_err("a future read invalidates the claimed proof");
        assert_eq!(mismatch.profile, Profile::Optimised);
        assert_eq!(mismatch.divergence.op, 3);
        assert_eq!(mismatch.divergence.expected, [8]);
        assert_eq!(mismatch.divergence.got, [3]);
    }
}
