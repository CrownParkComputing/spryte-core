// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0

//! Functional model of the system DSPP software's sampled-audio services.
//! Authority: Opera Hardware Specification (1993-08-18), sections 2.2,
//! 3.13.1, 3.13.3 and 3.13.4, printed/PDF pp.15-16, 73-75.
//!
//! Section 3.13.3 explicitly permits programs to replace these services.
//! This is not an instruction executor or a fixed-function register bank.
//! Call `clock::Clock::advance`, render once per returned sample boundary,
//! then mix. No DSP restart, CLIO FIFO, MADAM DMA or DAC is driven here.

pub mod clock {
    //! Authority: Opera Hardware Specification (1993-08-18), sections 2.2
    //! and 3.13.1, printed/PDF pp.15-16, 73-74.
    //!
    //! The document's numbers disagree: 568 ticks of 25.000 MHz give
    //! 44,014.0845... Hz and 22.720 us, not 44.100 kHz and 22.675 us.
    //! Choose the explicit divider and section 2.2's current oscillator;
    //! retain the quoted values separately. A revised clock specification
    //! or oscillator/sample-clock capture would settle the discrepancy.
    //! Initial phase is chosen zero; the first event follows 568 ticks.
    //! This models the local M25M option, not AUDLOCK/external clocking or
    //! the programmable down counter whose expiry edge is left as TODO.

    pub const TICK_HZ: u32 = 25_000_000;
    pub const TICK_PERIOD_NS: u64 = 40;
    pub const TICKS_PER_SAMPLE: u64 = 568;
    pub const RATE_HZ: f64 = TICK_HZ as f64 / TICKS_PER_SAMPLE as f64;
    pub const PERIOD_NS: u64 = TICKS_PER_SAMPLE * TICK_PERIOD_NS;
    pub const QUOTED_RATE_HZ: u32 = 44_100;
    pub const QUOTED_PERIOD_US: f64 = 22.675;

    /// FZ-1 Technical Guide §3-1-8: X200 supplies 384 crystal cycles per
    /// nominal stereo frame. This is independent of M25M.
    pub const FZ1_XACLK_HZ: u32 = 16_934_400;
    pub const FZ1_PCM_HZ: u32 = FZ1_XACLK_HZ / 384;

    #[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
    pub struct Clock {
        phase: u64,
    }

    impl Clock {
        /// Count complete sample periods, retaining fractional-period ticks.
        pub fn advance(&mut self, ticks: u64) -> u64 {
            // Split before adding so even u64::MAX ticks cannot overflow.
            let remainder = self.phase + ticks % TICKS_PER_SAMPLE;
            self.phase = remainder % TICKS_PER_SAMPLE;
            ticks / TICKS_PER_SAMPLE + remainder / TICKS_PER_SAMPLE
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn sample_clock_counts_568_system_ticks() {
            assert_eq!(TICK_HZ, 25_000_000);
            assert_eq!(TICK_PERIOD_NS, 40);
            assert_eq!(TICKS_PER_SAMPLE, 568);
            assert_eq!(QUOTED_RATE_HZ, 44_100);
            assert_eq!(QUOTED_PERIOD_US, 22.675);
            assert_eq!(RATE_HZ, 25_000_000.0 / 568.0);
            assert_eq!(PERIOD_NS, 22_720);

            let mut clock = Clock::default();
            assert_eq!(clock.advance(0), 0);
            assert_eq!(clock.advance(567), 0);
            assert_eq!(clock.advance(1), 1);
            assert_eq!(clock.advance(3 * 568 + 17), 3);
            assert_eq!(clock.advance(551), 1);
            let mut clock = Clock::default();
            for _ in 0..5 {
                assert_eq!(clock.advance(567), 0);
                assert_eq!(clock.advance(1), 1);
            }
            let mut clock = Clock::default();
            assert_eq!(clock.advance(u64::MAX), u64::MAX / 568);
            assert_eq!(clock.advance(568 - u64::MAX % 568), 1);
        }
    }
}

pub mod channels {
    //! Authority: Opera Hardware Specification (1993-08-18), section
    //! 3.13.3 "Sample Playback" and section 3.13.4, printed/PDF pp.74-75.
    //!
    //! Each render emits one sample per channel at the clock's fixed rate.
    //! Interpret "order of 40" as at most 40 output intervals per source
    //! interval; interpret "skipping of one sample per 44NTGKHz" as a
    //! source step of at most two. The passage does not define "order"
    //! mathematically: these are deliberate interpretations, not a claim
    //! of a 40-tap filter or a step of 40. Keep the stored-rate floor
    //! independent of pitch. DSPP playback documentation or rate/phase
    //! traces at the limits would settle this interpretation.
    //!
    //! Caller supplies decoded, normalized mono samples in [-1, 1]. Choose
    //! f64 interpolation, initial position zero, empty-source silence and
    //! final-sample hold. Section 3.13.4 specifies last-word FIFO retention,
    //! but does not define decoded clip endings or looping. Decoding,
    //! looping, fixed-point precision and reset/phase rules need the DSPP
    //! system program or traces; none is inferred from FIFO word width.
    //! Stored clips here are host data, not copies of CLIO's data FIFOs;
    //! their DMA addresses belong to MADAM. No FIFO transport is modeled.

    use super::clock;

    pub const CHANNEL_COUNT: usize = 12;
    pub const MAX_INTERPOLATION_ORDER: u32 = 40;
    pub const MIN_STORED_RATE_HZ: f64 = clock::RATE_HZ / 10.0;
    pub const MIN_SOURCE_STEP: f64 = 1.0 / MAX_INTERPOLATION_ORDER as f64;
    pub const MAX_SOURCE_STEP: f64 = 2.0;

    pub type Channels = [Channel; CHANNEL_COUNT];

    #[derive(Debug, Clone, PartialEq)]
    pub struct Channel {
        samples: Vec<f64>,
        position: f64,
        source_step: f64,
    }

    impl Channel {
        /// `pitch` multiplies stored playback speed; 1 preserves its rate.
        /// Invalid host inputs are rejected, without inventing hardware faults.
        pub fn new(
            samples: Vec<f64>,
            stored_rate_hz: f64,
            pitch: f64,
        ) -> Result<Self, &'static str> {
            if !stored_rate_hz.is_finite() || stored_rate_hz < MIN_STORED_RATE_HZ {
                return Err("stored sample rate must be at least 44NTGKHz / 10");
            }
            let source_step = stored_rate_hz / clock::RATE_HZ * pitch;
            if !source_step.is_finite()
                || !(MIN_SOURCE_STEP..=MAX_SOURCE_STEP).contains(&source_step)
            {
                return Err("playback exceeds the interpreted interpolation limits");
            }
            if samples.iter().any(|sample| !(-1.0..=1.0).contains(sample)) {
                return Err("samples must be finite normalized mono values");
            }
            Ok(Self {
                samples,
                position: 0.0,
                source_step,
            })
        }

        /// Linear interpolation of adjacent stored samples, then advance.
        pub fn next_sample(&mut self) -> f64 {
            if self.samples.is_empty() {
                return 0.0;
            }
            let last = self.samples.len() - 1;
            let index = self.position as usize;
            let fraction = self.position - index as f64;
            let a = self.samples[index];
            let b = self.samples[(index + 1).min(last)];
            let sample = a + (b - a) * fraction;
            self.position = (self.position + self.source_step).min(last as f64);
            sample
        }
    }

    /// One output boundary for all twelve channels, independent of source rates.
    pub fn render(channels: &mut Channels) -> [f64; CHANNEL_COUNT] {
        std::array::from_fn(|index| channels[index].next_sample())
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn twelve_channels_interpolate_in_both_directions_with_limits() {
            assert_eq!(CHANNEL_COUNT, 12);
            assert_eq!(MAX_INTERPOLATION_ORDER, 40);
            assert_eq!(MIN_STORED_RATE_HZ, clock::RATE_HZ / 10.0);

            // Half-rate playback inserts the midpoint, including signed slopes.
            let mut channels: Channels = std::array::from_fn(|_| {
                Channel::new(vec![0.0, 1.0, -1.0], clock::RATE_HZ / 2.0, 1.0).unwrap()
            });
            for sample in [0.0, 0.5, 1.0, 0.0, -1.0] {
                assert_eq!(render(&mut channels), [sample; 12]);
            }
            // Distinct sources and rates must retain independent positions.
            let mut independent: Channels = std::array::from_fn(|index| {
                let amplitude = (index + 1) as f64 / 16.0;
                Channel::new(
                    vec![0.0, amplitude, 0.0, -amplitude],
                    clock::RATE_HZ,
                    (index % 4 + 1) as f64 / 2.0,
                )
                .unwrap()
            });
            assert_eq!(render(&mut independent), [0.0; 12]);
            assert_eq!(
                render(&mut independent),
                std::array::from_fn(|index| {
                    (index + 1) as f64 / 16.0 * [0.5, 1.0, 0.5, 0.0][index % 4]
                })
            );

            // Faster playback skips source samples while still emitting once.
            let mut faster =
                Channel::new(vec![0.0, -1.0, 0.5, -1.0, 1.0], clock::RATE_HZ, 2.0).unwrap();
            assert_eq!(faster.next_sample(), 0.0);
            assert_eq!(faster.next_sample(), 0.5);
            assert_eq!(faster.next_sample(), 1.0);
            let mut fractional = Channel::new(vec![0.0, -1.0, 0.5], clock::RATE_HZ, 1.5).unwrap();
            assert_eq!(fractional.next_sample(), 0.0);
            assert_eq!(fractional.next_sample(), -0.25);

            let mut unity = Channel::new(vec![-1.0, 0.5, 0.0], clock::RATE_HZ, 1.0).unwrap();
            for sample in [-1.0, 0.5, 0.0] {
                assert_eq!(unity.next_sample(), sample);
            }
            let mut floor = Channel::new(vec![0.0, 1.0], MIN_STORED_RATE_HZ, 1.0).unwrap();
            for index in 0..=10 {
                assert!((floor.next_sample() - f64::from(index) / 10.0).abs() < 1e-12);
            }

            // Stored-rate floor and interpolation order are separate limits.
            let mut slow = Channel::new(vec![0.0, 1.0], MIN_STORED_RATE_HZ, 0.25).unwrap();
            assert_eq!(slow.next_sample(), 0.0);
            assert!((slow.next_sample() - 1.0 / 40.0).abs() < 1e-12);
            assert!(Channel::new(vec![], MIN_STORED_RATE_HZ * 0.99, 1.0).is_err());
            for pitch in [0.0, -1.0, 1.0 / 41.0, 2.01, f64::NAN, f64::INFINITY] {
                assert!(Channel::new(vec![], clock::RATE_HZ, pitch).is_err());
            }
            for rate in [0.0, f64::NAN, f64::INFINITY] {
                assert!(Channel::new(vec![], rate, 1.0).is_err());
            }
            for sample in [1.01, -1.01, f64::NAN, f64::INFINITY] {
                assert!(Channel::new(vec![sample], clock::RATE_HZ, 1.0).is_err());
            }
            let mut empty = Channel::new(vec![], clock::RATE_HZ, 1.0).unwrap();
            assert_eq!(empty.next_sample(), 0.0);
            assert_eq!(faster.next_sample(), 1.0);
        }
    }
}

pub mod mix {
    //! Authority: Opera Hardware Specification (1993-08-18), section
    //! 3.13.3 "Master Volume Control" and "Per Channel Individual Left
    //! and Right Volume Control", printed/PDF p.74.
    //!
    //! CPU software has already converted pan to independent gains: there
    //! is no pan law here. Choose finite f64 gains in [0, 1], 0 mute and
    //! 1 unity, with no implicit defaults, rounding, saturation or clipping.
    //! Sum in channel order, run caller-provided remaining manipulations,
    //! then multiply by the master gains. Wide output may exceed [-1, 1].
    //! The document does not specify gain encoding, precision, defaults,
    //! accumulation overflow or conversion to DAC words. DSPP system code
    //! and arithmetic/output traces would settle those details. The callback
    //! is an integration seam, not an implementation of reverb or 3D audio.

    use super::channels::CHANNEL_COUNT;

    pub type Stereo = [f64; 2];

    #[derive(Debug, Clone, Copy, PartialEq)]
    pub struct Volume {
        gains: Stereo,
    }

    impl Volume {
        pub fn new(left: f64, right: f64) -> Result<Self, &'static str> {
            if [left, right].iter().any(|gain| !(0.0..=1.0).contains(gain)) {
                return Err("volume gains must be finite values in [0, 1]");
            }
            Ok(Self {
                gains: [left, right],
            })
        }
    }

    /// Manipulations receive the channel sum; master gain is always last.
    pub fn mix(
        samples: &[f64; CHANNEL_COUNT],
        volumes: &[Volume; CHANNEL_COUNT],
        master: Volume,
        manipulate: impl FnOnce(Stereo) -> Stereo,
    ) -> Stereo {
        let mut sum = [0.0; 2];
        for (sample, volume) in samples.iter().zip(volumes) {
            sum[0] += sample * volume.gains[0];
            sum[1] += sample * volume.gains[1];
        }
        let processed = manipulate(sum);
        [
            processed[0] * master.gains[0],
            processed[1] * master.gains[1],
        ]
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn channel_left_right_gains_precede_final_master_volume() {
            let mut samples = [0.0; 12];
            let mut volumes = [Volume::new(0.0, 0.0).unwrap(); 12];
            samples[0] = 1.0;
            volumes[0] = Volume::new(0.5, 0.25).unwrap();
            samples[11] = -0.5;
            volumes[11] = Volume::new(0.25, 1.0).unwrap();
            let master = Volume::new(0.5, 0.25).unwrap();
            assert_eq!(mix(&samples, &volumes, master, |s| s), [0.1875, -0.0625]);

            // Added effect distinguishes master-after-processing from master
            // distributed into the channel gains (which is otherwise linear).
            assert_eq!(
                mix(&samples, &volumes, master, |sum| {
                    assert_eq!(sum, [0.375, -0.25]);
                    [sum[0] + 1.0, sum[1] - 1.0]
                }),
                [0.6875, -0.3125]
            );
            let unity = Volume::new(1.0, 1.0).unwrap();
            assert_eq!(mix(&[1.0; 12], &[unity; 12], unity, |s| s), [12.0; 2]);
            for index in 0..12 {
                let mut single = [0.0; 12];
                single[index] = 1.0;
                assert_eq!(
                    mix(
                        &single,
                        &[Volume::new(0.25, 0.5).unwrap(); 12],
                        unity,
                        |s| s
                    ),
                    [0.25, 0.5]
                );
            }
            assert_eq!(
                mix(
                    &samples,
                    &volumes,
                    Volume::new(0.0, 0.0).unwrap(),
                    |_| [1.0; 2]
                ),
                [0.0; 2]
            );
            for gain in [-0.01, 1.01, f64::NAN, f64::INFINITY] {
                assert!(Volume::new(gain, 1.0).is_err());
                assert!(Volume::new(1.0, gain).is_err());
            }
        }
    }
}
