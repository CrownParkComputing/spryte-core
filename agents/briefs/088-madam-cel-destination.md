<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# MADAM paired-word destination addressing

Opera Hardware Specification §§3.5–3.5.3, printed pp.39–42, describes
vertically adjacent sixteen-bit pixels in a framebuffer word. WO 94/10644
§6.2, printed pp.95–96, describes the destination address translation.
Use the existing cleanroom adapter's byte base, X and modulo interpretation.
The base halfword bit adjusts Y before selecting the paired word.

Compute the word index with a wide multiply and add. Check that it fits
the 30-bit word portion of the 32-bit byte address before appending the
halfword selector. The native writer validates the entire fitted word and
stores the two bytes for the selected half in CPU endian order. The other
half retains its bytes. Existing Source B reads, PPMP calculations and
register sequencing use the same address and ordering.

The address fixture checks the last possible halfword, the following line's
overflow and maximum caller coordinates and modulo. The LRFORM fixture
checks both halves of both destination words in little and big endian
modes in Original and Optimised. Sixteen targeted MADAM tests passed.

A release Original replay against `ebe0ae0` used the same FZ-1 BIOS,
Road Rash disc, NVRAM seed and guest-cycle input. Both runs reached
650,026,218 cycles. The publication records, 1,269,043,200 bytes of native
RGB, 1,269,043,200 bytes of presented RGB and 36,692,672 bytes of stereo
DAC output matched byte for byte. Final PC and guest counters also matched.

Headless timing on CPU 5 covered guest seconds 25–49 of The City and ran
without raw frame dumps. Stock controls took 29.021, 31.397 and 31.136
wall seconds. The intervening candidate runs took 27.382 and 30.365
seconds. Process CPU times were 28.86, 31.09 and 30.90 seconds for the
controls and 27.24 and 30.21 seconds for the candidate. These samples
measure the headless race under varying host load.
