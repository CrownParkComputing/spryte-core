<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# Reuse resolved native scanlines

Video DMA fetches the current and previous PENs. CLIO resolves them against
separate colour tables and backgrounds, using display control to select
translation and interpolation. The horizontal interpolator uses neighbours
within the fetched line. See Opera Hardware Specification §§3.5.3–3.5.4,
3.15.2, 3.15.5 and 3.15.8.

Reuse the RGB stored for a woven row only when both fetched PEN sequences,
all CLUT channels in both banks including both background entries, the
resolved display word and the output mode match the last successful render.
A DMA-disabled fill invalidates that row. Start fresh on picture reset.
Run guest fetch, DMA stack and pointer updates, palette loads, CLUT bank
copies, and clock and field progression on every pass. Publish the native
picture at the existing completed-field boundaries. Changed inputs go
through the full interpolator, which checks unsupported controls before
writing RGB. Internal-surface reconstruction uses the freshly fetched PENs.

The picture regression repeats a woven row across fields, changes only the
previous CLUT bank, fills the row with DMA disabled, re-enables DMA, and
checks refusal of an unsupported display mode. All 19 picture tests and
43 CLIO tests pass.

The stock Road Rash replay used baseline `30b2caf`, Original, the same FZ-1
BIOS and initial NVRAM, and release binaries pinned to CPU 15. Runs in
baseline–candidate–candidate–baseline order covered 50 guest seconds. Whole
process CPU in seconds was 60.17→51.85 and 50.57→48.32. Elapsed time in
seconds was 65.41→53.73 and 51.77→49.22. Over guest seconds 25–49, race CPU
in seconds was 36.07→32.02 and 30.52→29.73. All 2,634 native and presented
frame hashes, 2,205,003 stereo DAC samples, and guest counters matched.
The replay writes per-presentation hashes to `frames.csv` and DAC and guest
counter summaries to `run.log`. The scratch `measurements.txt` records
both pairs and the timing methodology.

Original `av_probe` pairs ran 18 guest seconds with the same BIOS and
NVRAM. The Need for Speed matched 715 native and presented hashes. Process
CPU was 10.76→9.88 seconds and elapsed time was 10.92→10.15 seconds.
Killing Time, run candidate first, matched 795 native and presented hashes.
Process CPU was 14.28→12.84 seconds and elapsed time was 14.64→13.33 seconds.
Each title matched 793,861 stereo PCM samples, guest counters, RAM and
DSPP state. The private replay retains the frame CSVs, WAVs and state dumps.
