# Brief 058 — BIOS power-on ROM test

## Observation

Operator report for the direct core-window run: the BIOS remains in its
power-on ROM test near `0x030001e0`; it does not reach the next boot stage.
The observed 320×480 frame is
`$HOME/ai-scratch/r3do-romtest/latest.ppm`. This is an opaque-program
runtime observation, not a read or disassembly of the BIOS.

The later headless replay did not finish within the 180-second bound and its
`run.log` is empty, so it produced no terminal PC. A separate prior run record
in `$HOME/ai-scratch/r3do-core-window/report.txt` completed 200,001,562
cycles and 100,269,965 instructions at PC `0x030001d8`, with 473 frames.
That run reached a point close to, but not beyond, the operator's reported
`0x030001e0`; it still does not identify the active POST operation. The two
frame dumps differ: SHA-256
`ec80a4e5be01a4fc58490293f5e5ecc09d96bf42eec7e0b120972f7f5cd42aad` for the
earlier run and
`1585e74403e271dba55906ed057f65f61dd8b7c336295c917fb0e42ab08cd7be` for the
later dump. No behavior change is supported by this evidence.

## What the corpus establishes

Opera Hardware Specification (1993-08-18), §6.1.2, pp.112–113, specifies the
reset POST order: a software-timed 100 ms DRAM power-up wait; write zero to
address zero to clear the ROM overlay; 32 reads across four RAM banks, with
the suggested addresses 16 KiB apart; CBR to both VRAM banks; RAM-size
detection and hardware configuration; initial hardware setup; then a RAM test
in the first 64 KiB of DRAM. It says the rest of diagnostics is copied to that
region and run there before Dale and the CD-ROM startup delay.

The specification does not state the 64 KiB diagnostic's read/write pattern,
expected values, comparison order, failure branch, or the precise RAM alias
and read behavior used to detect absent or differently sized banks. The PC
alone does not map `0x030001e0` to one of these steps. The supplied software
must remain opaque under HANDOVER §1; attributing a particular test to this
address would require disassembly and is out of bounds.

## What would settle the failure

Capture a real FZ-1 reset-to-POST bus trace with instruction PCs and RAM
transactions, including addresses, widths, read data, and writes, together
with the same trace from this core. The trace must show the last successful
POST step and the first divergent RAM transaction (or timed-loop progress).
That would distinguish the bank-probe/size-detection path from the first
64 KiB diagnostic without interpreting the BIOS image. Until then, the
failing subtest and the required hardware behavior are undocumented; no fix
is justified by the corpus.

## Evidence and limits

- Prior operator live run: 30 fps, about 246 frames in 8 seconds, reported
  PC `0x030001e0`; source report is in the task/session evidence, not a
  committed hardware trace.
- Earlier core-window run record:
  `$HOME/ai-scratch/r3do-core-window/report.txt` reports 200,001,562
  cycles, 100,269,965 instructions, PC `0x030001d8`, 473 frames, and no stop.
  Its frame is `$HOME/ai-scratch/r3do-core-window/latest.ppm`.
- Direct headless replay command used `core-window`, supplied
  `panafz1.bin` and `Road Rash (USA).chd` as opaque inputs, `--cycles
  200000000`, with a 180-second timeout. It timed out (exit 124), so no
  terminal PC was captured; its `run.log` is empty.
- Frame dump: `$HOME/ai-scratch/r3do-romtest/latest.ppm` (320×480 P6).
  A frame proves scanout only; it does not prove POST progress.
- No source from another emulator, BIOS disassembly, or ROM bytes were
  consulted.
