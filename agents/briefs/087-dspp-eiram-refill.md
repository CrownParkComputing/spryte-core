<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# DSPP input reads return the held EIRAM word

WO 94/16383 pp.23–24 separates the eight-word FIFO from each EIRAM input
location. A consuming DSP read returns the held word and requests a
refill. The patent schedules replacement on the following tick, so two
reads on consecutive ticks can observe the same word. The machine steps
one DSP instruction per two M25 ticks. Within an instruction all reads
of the same channel observe the held word. The instruction boundary
applies pending refills and updates DMA requests for those channels.
Individual operand bus ticks remain outside the instruction model.

The 070h–07Eh peek windows expose the held word without a refill. An empty
refill repeats the held data and sets underflow. The FIFO count and
FIFO-empty interrupt follow queued data according to Opera Hardware
Specification §3.18.3. The final word remains available in EIRAM when
the queue becomes empty. A CPU write supplies the held word. A successful
DMA push ends its priority while the held data remains until the next
refill. FIFOINIT clears the selected queue, held slot and fault under the
existing initialization policy. DSP cyclic restart retains them.

Killing Time’s DSPP program primes inputs 0–3 with discarded reads.
Returning a just-popped DMA word during this priming step dropped the
first compressed word of each plane and shifted the codebook by one
halfword. The disc’s first EZFL payload matched the input DMA buffers.
Each input nibble selects a two-byte residual from the guest’s codebook.
The independent comparison checked all 3,234,816 output words from 117
complete frames against the disc data, starting at the first word of each
plane.
The held-word fix matches the expected output order and restores the
movie’s picture in native captures.

The seeded Original replay with the FZ-10 BIOS ran 18 guest seconds in
13.30 wall seconds headlessly with frame capture on CPU 14. An independent
FZ-1 replay took 15.49 wall seconds on CPU 4 with DMA tracing. The FZ-1
Road Rash and Need for Speed 18-second probes retained all 716 and 715
native picture hashes. After aligning the corrected PCM by two stereo
frames, 791,236 of 793,859 Road Rash frames and 793,782 of 793,859 Need
for Speed frames matched exactly. The remaining differences were at the
start of the active audio, with peaks of 5 and 1 at 16-bit resolution.

`operand_reads_share_the_held_word_until_the_instruction_finishes`
exercises two arithmetic operand reads before a single refill. Channel
and board tests cover peeks, CPU writes, empty and full queues, FIFOINIT,
RAM byte order and FIFO-empty interrupt timing. The ROM-free
`dspp_primes_each_input_before_interleaving_oma_output` test uploads a
program through CLIO, primes two input channels and verifies the full
interleaved OMA output in RAM.
