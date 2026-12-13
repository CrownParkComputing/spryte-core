<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# Brief 058 — the DSPP's Quick-Out latch, and the demo ROM's audio check

**Issued:** 2026-11-23 · **Implementer:** a fresh agent, corpus only
**Routine:** `dsp.quick_out` (new row) — the latches the DSPP publishes to the
ARM, and the demo ROM's audio check that reads them

## What this is

The demonstration ROM's own self-test reports one failing check. The
harness says:

```text
RomFail, failures=08, passed=17, phase 6
```

`failures` is the ROM's failure mask; bit 3 is set. The ROM's source is in
this tree — `rom/rom.s` — so the failing check is not a mystery:

```text
.Laudio:                                   @ rom/rom.s
    ...
    ldr r0, =ROM_ADDR + (.Ldsp - _start)
    add r1, r8, #0x1800
    mov r2, #6
    call .Lcopy                            @ copy six words of DSP program
    mov r0, #0
    add r2, r8, #0x3000
    str r0, [r2]                           @ define the sample
    mov r0, #1
    str r0, [r5]                           @ DSPPGW: run the DSPP
    str r0, [r5, #-20]                     @ DSPPRST1: the 568-tick reset
    ...
.Lecho:
    add r2, r8, #0x3800
.Lecho_wait:
    ldr r0, [r2]                           @ read the DSPP's Quick-Out word
    mov r0, r0, lsr #16
    cmp r0, r7                            @ r7 = 0
    moveq r0, #1
    moveq pc, lr
    subs r1, r1, #1
    bne .Lecho_wait
    mov r0, #0
```

and the DSP program the ROM uploads is:

```text
.Ldsp:
    .short 0x9900, 0x8000       @ IRAM100 = EI0, latch one coherent stereo sample.
    .short 0x9beb, 0xf000       @ AUDLOCK = 0x8000
    .short 0x9bfe, 0x8100       @ Left = latched sample.
    .short 0x9bff, 0x8100       @ Right = latched sample.
    .short 0x9b00, 0x8100       @ Quick-Out0 = latched sample, execution witness.
    .short 0x840a, 0x840a       @ Idle until audio-synchronised reset.
```

So the requirement the ROM states is exact: the DSPP must execute that
program and publish `0x8100` in its **Quick-Out0** latch, and the ARM must
read it at CLIO `0x3800` with `0x8100` in the upper half. Today the read
comes back with a zero upper half, the ROM's echo never times out the way
it expects, and the check fails.

**This is the project's own program, so reading it is not a clean-room
problem.** The clean-room rule is about other emulators' implementations;
the corpus is what decides the machine's behaviour.

## What the corpus settles

- **Opera Hardware Addresses**, 1993-10-20, §2.4 (printed pp.32–34), the
  DSPP's window through the CLIO: `x'1800'→x'1FFF'` the DSPP N stack
  (32-bit writes, "only 1800-1BFF have mem"), `x'2000'→x'2FFF'` the DSPP N
  stack (16-bit writes), `x'3000'→x'31FF'` the DSPP El stack (32-bit
  writes), `x'3400'→x'37FF'` the DSPP El stack (16-bit writes), and
  **`x'3800'→x'39FF'` the DSPP EO stack, 32-bit reads, "3800-381F are quick
  out latches (DSPP info->ARM)" and "39DC is DSPP int wd AND DSPP Clock
  Reload (int is high bytes)"**; `x'3C00'→x'3FFF'` the DSPP EO stack (16-bit
  reads), "3C00-3C3F are Quick-Out latches", "3FBC is DSPP Clock Reloadval".
  The same section gives the DSPP's own registers: `DSPPRST0` at `x'17E4'`,
  `DSPPRST1` at `x'17E8'` (the 568-tick reset), `NOISE` at `x'17F0'`,
  `DSPPPC` at `x'17F4'`, `DSPPNR` at `x'17F8'`, `DSPPGW` at `x'17FC'` — "Bit
  0 - R/W DSPPGW: when set DSPP will run forever", "Bit 1 - R/W DSPPGW-step:
  when set DSPP will run until PC changes".
- **WO 94/16383** (Digital Signal Processor Architecture), the DSP's own
  address map and the Quick-Out mechanism: "300h - 30Fh  'Quick-Out'
  latches, readable by external CPU"; "3EBh Write AUDLOCK"; "3ECh Semaphore
  ACK"; "3EDh Semaphore Write"; "3EEh CPU interrupt register — any write to
  this address sends an interrupt to an external CPU; the data written to
  this address is sent as the interrupt word"; "3EFh DSP clock counter reload
  value"; "3F0h - 3F3h Output FIFOs". And the mechanism: "The EOFIFO array
  316 contains four 16-bit wide, 8-word deep FIFOs corresponding to DSP
  address locations 3F0h - 3F3h, **sixteen 16-bit words (the 'Quick-out'
  latches), readable by an external CPU, a word for CPU interrupt data, and a
  word for the clock reload value** to be read by an external CPU."
- **Opera Hardware Specification**, 1993-08-18, §3.13 (Audio System) and
  §3.13.4 (Audio DSPP FIFOs), printed pp.73–76.
- The existing rows `dsp.fetch`, `dsp.alu`, `dsp.step`, `dsp.semaphores`,
  `dsp.tick_reset`, `clio.register_map` and `rom.self_test` carry the corpus
  authority for the parts they own. Read them; do not restate them.

## What the tree does today, so you need not rediscover it

- `crates/core/src/dsp.rs` implements the EO stack: writes to DSP
  `0x300`–`0x3ff` land in `eo[]`, and `read_eo` reads them back. The
  DSPP's `MOVE direct` to `0x300` works in the unit tests.
- `crates/core/src/machine.rs` maps the CLIO's `0x3800`–`0x39fc` to that EO
  stack, composing two 16-bit words into the 32-bit CPU read with the
  board's byte order; `0x3c00`–`0x3ffc` are the 16-bit reads.
- The machine steps the DSPP whenever `DSPPGW` bit 0 is set.
- `rom/rom.s` and `rom/build.sh` build the demonstration ROM; the ROM's
  source is the statement of what the machine must do.

## What you must write

1. **The finding.** Why does the ARM not read `0x8100` in the upper half of
   CLIO `0x3800` after the ROM has uploaded the program, set `DSPPGW` and
   done the 568-tick reset? Follow the machine: does the DSPP execute the
   uploaded program at all, does the `MOVE direct` to `0x300` land, is the
   byte order of the 32-bit EO read the one the CPU's endianness implies,
   and does the reset or the run mode behave as the corpus describes?
2. **The fix**, if the corpus settles it: implement what is missing, with
   the unit test named in the ledger row.
3. If the corpus does **not** settle it, say so plainly: record what the
   machine does, name the passage that would settle it, and do not invent
   the behaviour. A refusal that names the gap is a deliverable.
4. Ledger rows updated honestly, including the new `dsp.quick_out` row and
   any row whose status or notes change.

## The measurement that decides this brief

```sh
mkdir -p target/brief-058/tmp
TMPDIR="$PWD/target/brief-058/tmp" CARGO_NET_OFFLINE=true \
  cargo run --offline -q -p retro3do-harness --example selftest -- \
  target/brief-058/selftest.ppm 16000000
```

Report the whole line: the completion, the failure mask, the passed mask,
the phase, the instruction and cycle counts, and the exit status. The gate
is that **the audio check passes** — bit 3 clear in the failure mask and
set in the passed mask — or that the ROM's own requirement is shown to be
unsatisfiable as written, with the corpus saying why.

Do not weaken the ROM's check to make it pass. If the ROM's expectation is
wrong, say so, with the corpus passage, and fix the ROM — it is this
project's code, and it must say what the corpus requires.

## Constraints

- Do not read another emulator, another project tree, or an internet
  implementation. The corpus is the only material that says what the
  hardware does.
- Do not read the maintainer's working tree
  `$HOME/projects/cleanroom-3do`; work in your own clone.
- Do not weaken, stub or skip a hardware behaviour to make the check pass.
- Do not modify `check.sh`, `tools/ledger-gen`, or the gate's expectations.
- Never write to `/tmp`; keep scratch inside your clone.

## Verify

```
./check.sh
```

must end with `check: everything passes`. Commit your work on your branch.
