<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# DSPP FIFO DMA correction

Assigned implementer: Codex, 2026-11-28. Inputs: this repository and its
vendored hardware corpus; no other emulator implementation consulted.

Authority: WO 94/16383 printed pp.16–17,22–24: input FIFOs at 0F0h–0FEh,
non-consuming reads at 070h–07Eh, output FIFOs at 3F0h–3F3h, input/output
status at 0D0h–0DEh / 0E0h–0E3h, eight 16-bit words per FIFO, and flush
at 3FDh. Empty input repeats the last sample and sets underflow.

Opera Hardware Specification §§3.13.4,3.18.1–3.18.3, printed pp.75,93–96:
FIFO capacity 16 bytes; output flush drains remaining data; audio DMA burst
three 32-bit words; length is count-minus-one, including the final transfer
at zero; negative length refuses transfers; next address zero terminates,
otherwise reload both current registers. DMA data may represent audio,
video, or code. Do not clock transfers at the DAC sample rate.

Opera Hardware Addresses §2.4, printed pp.24–25,29–30: FIFOINIT empties
selected FIFOs and clears their DMA enables; status count, underflow/
overflow and EOD/flush; mode selects EOL versus consumed-data interrupts.

Correct input queues, preserve both halfwords, wire output queues to their
documented ports, and service requests without overwriting unread data.
Verify order, backpressure, final-word/loop operation, init, flush, both
CPU byte orders and interrupt timing with synthetic hardware-contract tests.
Use retail images only as opaque integration input, never as specification.
Record unresolved arbitration/pipeline timing rather than claiming hardware
trace validation. Run the repository gate and bounded title probes.

FIFOINIT enable clearing is restricted to implemented audio FIFOs
(0–12,16–19); reserved init bits cannot disable expansion DMA at bit 20.
