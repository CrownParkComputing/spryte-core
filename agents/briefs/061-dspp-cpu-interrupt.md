<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# DSPP CPU interrupt word

Assigned implementer: Codex, 2026-11-28. Hardware corpus only.

WO 94/16383 printed p.16 defines 3EEh as the CPU interrupt register:
any write sends an interrupt to the external CPU and supplies the written
data as the interrupt word. Opera Hardware Addresses pp.24–25 assigns
DSPPINT to interrupt word 0 bit 11; pp.33–34 maps the packed CPU read at
CLIO+39DCh and the halfword read at CLIO+3FB8h to this EO word.

Latch writes from MOVE and arithmetic paths, raise DSPPINT, and let both
CPU apertures read the same written word. Remove the unrelated synthetic
240 Hz timer and its substituted readback. Audio tick rate is software's
choice, implemented by its DSP program, not an independently specified
hardware clock. Test arbitrary interrupt words, both write paths, repeated
writes after acknowledgement, packed and unpacked reads, and no interrupt
merely because time elapsed while DSP code was asleep.
