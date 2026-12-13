<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# November 28 DSP FIFO and AUDLOCK follow-up

The sample counts below use this checkpoint’s 44,014 Hz output setting. The subsequent board-clock correction and the desktop measurements are recorded in the [FZ-1 playback report](madam-av-2026-11-28.md).

Road Rash and Need for Speed still advance through their intros. Killing
Time still displays corrupted movie frames. The three fixes in this
follow-up correct documented DSP behavior and misleading instrumentation;
they do not resolve Killing Time's video corruption or establish full-game
sound compatibility.

Only this project's source and its approved hardware corpus supplied
implementation evidence. The [3DOdev hardware index](https://3dodev.com/documentation/hardware)
and [DSP patent WO 94/16383](https://3dodev.com/_media/documentation/patents/wo09416383a1_-_digital_signal_processor_architecture.pdf)
were checked. No other emulator source, binary, behavior or implementation
discussion supplied evidence. General SDK audio/DataStreamer documentation
was background reading; it was not added to the project's implementation
corpus. No physical 3DO traces were captured.

An AUDLOCK edge must reload the counter from the current software-selected
period (patent printed p.21, lines 12–22). Previously the board restarted
execution while leaving the counter at its old phase. A new board regression
failed with 432 instead of 1000 after a 568-tick sample interval. The
selected edge now reloads that counter and clears its pending underflow
delay, preserving AUDLOCK and the reload word. Unit coverage includes zero
reload and source selection; board coverage exercises both profiles.
Brief 067 and ledger row `dsp.audlock_counter` record the derivation.

The ETI mirror also applies to FIFO status (patent pp.15–17). Addresses
050h–05Eh and 060h–063h previously returned coefficient RAM instead of
the status at 0D0h–0DEh and 0E0h–0E3h. The new regression failed with zero
instead of one queued sample. Both DSP data ports now use the same
corrected classifier. The separately specified 070h–07Eh peek window
remains non-consuming. Brief 068 and `dsp.fifo_status_mirrors` record this
correction. These three title probes did not change their pictures or audio
because of it; no title-specific claim is inferred from the unit result.

Host counters omitted arithmetic writes to the audio latches and MOVE
reads from the input FIFOs. A mixed-instruction regression reported one
audio write instead of three before correction. Both ports now contribute
to the same counters. Brief 069 and `dsp.diagnostic_counts` describe the
instrumentation contract. This explains the earlier contradictory report
of zero nonzero audio writes alongside a nonzero WAV capture.

The final probes used Original profile, panafz10.bin, the existing NVRAM
seed and exactly the same 375000000-cycle nominal budget as the earlier
report. ROM SHA-256 is
`8d72334395cfc98e44c89804eabf036cf95a23645353e7fe8ab886445a3b6354`;
seed SHA-256 is
`a88df795e326a4723f6879d59337aa7e606195ac3622e180e85fd794070c543b`.
The CHDs were opened directly from the NAS library. Saves and disc images
were not modified.

Each run captured 1320425 stereo frames at the model's rounded 44014 Hz
WAV rate. Corrected program counters report:

| Title | FIFO reads | Audio writes | Nonzero audio writes | Distinct delivered images |
|---|---:|---:|---:|---:|
| Killing Time | 5433661 | 2249336 | 2006517 | 579 |
| Road Rash | 489918 | 2177170 | 1954417 | 673 |
| Need for Speed | 408901 | 2177446 | 1602971 | 528 |

For all three titles, `audio.wav`, `frames.csv` and `dspp-program.bin`
are byte-identical to the existing `*-installed` captures. Thus these
corrections introduced no observed picture/audio change within this budget.
This comparison is against this project's own prior build, not another
emulator. Each run completed without a core stop. Runtime elapsed values
are not performance benchmarks: probes may run concurrently.

PCM analysis finds no samples at either 16-bit full-scale rail. RMS levels
for left/right are approximately 0.144/0.147 for Killing Time, 0.054/0.055
for Road Rash and 0.145/0.155 for Need for Speed. Nonzero PCM stereo-frame
counts are 1004648, 979797 and 803863 respectively; the probe's floating
nonzero counts differ slightly because WAV conversion quantizes tiny
values to zero. These measurements establish active stereo transport,
not correct music, every sound effect, listening quality or synchronization.

Killing Time's old empty-luma diagnosis no longer describes the current
build. The six plane pointers at DRAM 000BD0B8h are 001C2344h, 001BC334h,
001BAB24h, 001B4B14h, 001AEB04h and 001AD2F4h. The first 6000h bytes
at both luma bases contain no zero bytes in this capture, and their raw
byte views are noisy. Output DMA channels 16–18 have advanced into the
second plane set and hold four queued samples each, with no output
overflow flag. This establishes producer activity; it does not establish
valid decoded planes. The next investigation must distinguish DSP decode
data/ordering from the guest's plane reconstruction and synchronization,
using the normal runner servicing regime.

A further 150000000-cycle MMIO probe recorded 7454 selected bus accesses.
The guest wrote DSPPGW twice (stop/start), issued one two-tick DSP reset,
and never read DSPPGW in that window. Thus missing live sleep/reset bits
in DSPPGW are a real emulation gap, but cannot explain this observed
corruption through guest polling of that register. Decoder input and
output OMA channels were reconfigured for successive parcels; the first
movie luma transfer used input channel 2 at 00273118h with length 17FCh
and output channel 18 at 001C2344h with length 5FFCh. That narrows the next
probe to the bytes transformed by the DSP and consumed by the guest,
rather than treating the producer as absent.

`av_probe` now supports `RETRO3DO_AV_STATE=1` to save final DRAM/VRAM and
report OMA channel registers, FIFO status, IRAM and EI coefficients. The
clone used for status inspection leaves the running device untouched.
`RETRO3DO_AV_MMIO=1` records relevant DSP/DMA bus accesses in
`dsp-mmio.csv`, draining the existing trace after each normal advance.
Neither option single-steps the CPU or polls the drive more frequently.

For example, from the repository:

```sh
RETRO3DO_AV_STATE=1 \
RETRO3DO_NVRAM_SEED_FILE=$HOME/cleanroom-av-results/nvram-seed.bin \
CARGO_NET_OFFLINE=true cargo run --offline --release \
  -p retro3do-front --example av_probe -- \
  <library>/bios/panafz10.bin \
  '<library>/games/Killing Time (USA) (RE1).chd' \
  3000 /tmp/killing-time-av
```

Raw captures, logs, the probe binary and PCM metrics are retained at
`$HOME/cleanroom-fmv-next-results`. State dumps contain guest data and
are diagnostic artifacts outside the source repository. The investigation
branch is `investigate-fmv-audio-20261128` under
`$HOME/cleanroom-fmv-next`; the pre-existing uncommitted work was
preserved when copying the NAS tree.

Validation: the full `SDL_AUDIODRIVER=dummy CARGO_NET_OFFLINE=true
CARGO_BUILD_JOBS=2 ./check.sh` gate passed 523 tests, zero failures and one
pre-existing ignored manual probe. This includes 282 core unit tests and
four ROM integration tests. Formatting, clippy with warnings denied, all
114 ledger rows, generated ledger freshness, compatibility claims, the ROM
build and the mdBook build passed. Four new regressions cover the two
hardware corrections and mixed-port diagnostic counting. Legacy retail
tests can return early when their old `~/3do-library` path is absent;
the three direct NAS probes above supply the separate retail observations.

The validated source update is applied to the requested NAS tree with
original changed files backed up under
`<library>/emulator/backups/2026-11-28-dsp-followup`.
`source-changes.patch` and the install manifest in the results directory
describe only this follow-up's changes, excluding the pre-existing edits.
