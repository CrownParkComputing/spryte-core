<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# DSPP arithmetic with zero shift

WO 94/16383, printed pp. 13–14, shows the 20-bit ALU output feeding
its 20-bit barrel shifter and identifies BSEL `0000` as no shift. Test the
effective BSEL after mask handling and operand loading. When it is zero,
use the ALU's already-masked result directly. The accumulator, ALU flags,
operand latches and writes of ACC(19:4) use the existing result path. Keep
shifts, clipping and rotate/carry handling for other selections.

```rust
let result = if next.shift.select == 0 {
    result
} else {
    next.shift.apply(result, self.status.carry)?
};
```

`zero_shift_preserves_flags_until_the_shift_latch_changes` checks ALU
overflow and sign through a zero shift, a masked shift, and a subsequent
nonzero shift. `short_and_catch_up_batches_publish_the_same_fields_and_pcm`
checks video publication and stereo PCM across uneven host execution batches.

Retail Road Rash Original compared the same BIOS, initial NVRAM and input
against `2458fee`. A 50-guest-second replay matched the native and
presented RGB hashes for all 2,634 field records and the rolling digest of
2,205,003 stereo DAC frames. Guest counters, final PC and NVRAM also
matched. The CPU 14 timing runs covered guest seconds 25–49 and omitted
frame hashing. Reversing run order gave process CPU pairs of
29.96→27.86 and 31.11→29.35 seconds. Elapsed time was 30.44→28.15 and
31.53→29.73 seconds. Both passes retired 0.59% fewer userspace instructions.

The mirrored-IRAM experiment showed a small change in its screening pair.
Packed operand requests reduced retired instructions. Combined with the
zero-shift path, they reduced retired instructions by 1.43% and moved
median race CPU from 28.45 to 28.71 seconds. Keep the zero-shift path alone.
The replay evidence records raw timing and fidelity in `timing.tsv` and
`fidelity.tsv` and identifies runs affected by CPU contention.
