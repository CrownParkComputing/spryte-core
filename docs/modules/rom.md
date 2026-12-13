<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# Demonstration ROM

## `rom.build`

Run `bash rom/build.sh` from the repository root. It assembles `rom/rom.s`
with the installed toolchain:

```sh
clang --target=armeb-none-eabi -mcpu=arm7tdmi -mno-thumb -c rom.s -o rom.o
llvm-objcopy -O binary rom.o rom.bin
```

The script also checks relocations with the installed `llvm-readobj`. Every
address and branch is resolved by the assembler; no linker, downloaded SDK,
commercial BIOS, disc, or new package is required. The temporary object is
removed. `bash rom/build.sh --check` rebuilds and compares the checked-in image.
`rom/font.inc` contains original glyphs. All new source files are MIT licensed;
`rom/rom.bin` is the MIT-licensed output of those sources.

Load the raw 65,536-byte `rom/rom.bin` at **`0x03000000`**, `ROM_ADDR` in
`corpus/sdk/hardware_addrs.h`. There is no ELF or disc header. Reset starts
in ARM state through the hardware's ROM overlay at zero; the first instruction
loads an absolute ROM entry address. Starting at `ROM_ADDR` works too, with
the same reset-state assumptions. The ROM disables IRQ/FIQ, drops the overlay,
and installs exception vectors in DRAM. Instructions use ARMv3 operations:
the assembler's ARM7TDMI target does not authorize Thumb, BX, or ARMv4 halfword
instructions. Data words and packed DSP instruction pairs are big-endian.

The image has a project-defined descriptor at offset `0x40`: `ROM1`, ROM base,
result address, probe magic, VDL, CCB, cel source, framebuffer, DSP code address,
DSP byte length, glyph address, and halt address, each a big-endian word.
The image capacity and descriptor are project choices, not hardware formats.
`crates/core/src/rom.rs` exposes the image bytes, address and diagnostic constants
through `retro3do_core::rom`; its standalone tests are also compiled by
`crates/core/tests/rom.rs`. The [self-test harness](harness.md) installs the image
with `machine.boot`.

## `rom.self_test`

At the November 29 check-in the assembled ROM reached its final display
with failure bit `08` (audio/DSP). Its audio routine enabled the DSP and
then reset it, clearing the enable before the echo check. Reversing the
two stores in a test ROM restored PASS on the same core.
[Three-run comparison](harness.md#bundled-rom-audio-check-on-november-29)

The program runs these checks in order:

1. Write/read `ROM!` at DRAM `0x1004`, then check its first and last byte lanes.
2. Read CLIO's documented revision, confirm stable read-only identification,
   stop all sixteen timers, check every count and backup, exercise timer and
   interrupt enable set/clear aliases, and check semaphore data and the effect
   of write-only SEMAACK. Timer writes keep their required upper half zero.
   It does not assume a value for reads of write-only registers or invent an
   effect for writes to read-only registers.
3. Build a 320×240 display list and a separate 320×64 literal, linear, 16-bit
   cel containing the original green demonstration panel and `ROM TEST`.
   Start MADAM's cel engine, poll completion, and check paired framebuffer
   pixels. The VDL points at that framebuffer, includes a linear CLUT, and
   disables interpolation. CLUT and video transfers are enabled at successive
   VCNT=10 opportunities. The standard profile displays the native picture;
   enhanced presentation remains the host's responsibility.
4. Upload a twelve-word DSPP program using documented direct MOVE, immediate and
   JUMP formats. Feed a short square-wave sample sequence through EI0, latch it
   in internal RAM for coherent stereo output, move it
   to both audio outputs, and check its Quick-Out execution witness. Finish
   with zero and disable audio output. Samples advance on observed video-line
   changes; neither frequency nor duration is claimed calibrated. Echo proves
   DSP execution, not physical speaker output or FIFO consumption.
5. Arm one 60-word player-bus DMA exchange with zero outgoing commands. Ignore
   the first garbage input word, retain the next raw word, and display it as
   `PAD 12345678`-style hexadecimal. Completion does not assert a pad is present
   or interpret undocumented FZ-1 button fields. Never rearm while the final
   outgoing word is still shifting.
6. Render `PASS` or `FAIL` and the raw pad word through the cel engine. Verify a
   pair of final-text pixels, retry FAIL once if needed, write the diagnostic
   summary, and publish the status word last. Halt services the watchdog.

### Reading the result

All addresses below contain big-endian words. Poll `0x1000`: zero means running,
`0x50415353` means `PASS`, and `0x4641494c` means `FAIL`. Read the remaining
record after publication. A harness must impose its own instruction/time limit.

| Address | Meaning |
| --- | --- |
| `0x1004` | DRAM probe, `0x524f4d21` (`ROM!`) |
| `0x1008` | Failure bits: memory `1`, CLIO `2`, video `4`, DSP/audio `8`, pad DMA `16` |
| `0x100c` | Passed-check bits using the same assignments; success is `0x1f` |
| `0x1010` | Observed CLIO revision |
| `0x1014` | Observed MADAM revision |
| `0x1018` | Raw player-bus word, after the first garbage word |
| `0x101c` | Current/last phase, `1` through `6` |
| `0x1040` | NUL-terminated ASCII pad line |

The program also writes PASS/FAIL to MADAM's documented safe diagnostic address,
`0x03300000`. DRAM failure repeatedly writes `0xbad00001` there; unsupported
MADAM writes `0xbad00020`; exception vectors write `0xbad0e000`. The latter two
paths cannot promise a DRAM result. A broken raster cannot promise visible text.
The normal framebuffer begins at `0x00210000`, VDL at `0x00200800`, CCB at
`0x00200a00`, source at `0x00201000`; stack top is `0x10000`. These regions and
the result ABI are deliberate choices, reserved for this diagnostic.

### Authority and limits

Authority: *Opera Hardware Specification*, 1.1, 2.3.0.0, 3.13, 3.18–3.19,
6.1.2; *Opera Hardware Addresses*, 1.0, 2.1, 2.3–2.4; ARM60 Zarlink datasheet,
3.4, 4.2–4.8; WO 94/10644, §7 Tables 1.0–1.6; WO 94/10643, PPMP Basic Mode;
US 5,502,462, Tables 1–6 and columns 18–20; WO 94/16383, Fig.7, pp.16–17,
22,29,34,41 and Appendix I; WO 94/10636, pp.18,22–24; FZ-1 service supplement,
replacement part X200 (16.9344 MHz). PDF pages and the DSP format drawing were
checked directly. No emulator implementation was consulted.

The assumed FZ-1 configuration has discrete MADAM/CLIO, 2 MiB DRAM and 1 MiB
VRAM. The ROM recognizes MADAM RED, RED Wirewrap, GREEN, GREEN+, PREEN, and
CLIO RED, RED Wirewrap, GREEN, PREEN. It selects the documented RED versus
GREEN memory-control layouts; unsupported MADAM stops before touching RAM.
Service part numbers do not establish the colour IDs of every FZ-1 board.
Revision-specific chip identification would settle that mapping. These are
explicit supported layouts, not a claim that every listed revision shipped.

The corpus does not supply a complete calibrated physical cold-start procedure:
memory-controller/refresh initialization and AMY encoder setup contain gaps.
The diagnostic assumes reset-released hardware supplies memory timing and video
sync; it performs the documented overlay, priming and CBR steps, chooses a
`2^20`-iteration settling delay and bounded `2^20`-poll waits. It does not claim
a physical FZ-1 boot measurement. Board startup documentation and reset traces
would settle these choices. Audio uses the listed 16.9344 MHz crystal with
dividers `/6` and `/64`, start=1, rising edge and WS=0 left; serializer/DAC phase
and the historical audio-enable pad need board traces.

The patent reserves PRE0 bit31 where the SDK calls it `PRE0_LITERAL`; the ROM
leaves it zero and selects literal data with CCB PACKED=0, following the patent.
The VDL uses 239 additional lines for 240 total, following Table 1 and column 20;
counter wording elsewhere is less precise. The player-bus patent's eight-bit,
inverted, LSB-first joystick description and the hardware specification's
MSB-first host capture do not settle the production 16-bit pad report. Raw
capture preserves evidence without inventing that mapping. Chip programming
specifications and captures would settle these differences.

Tests execute the actual assembled image with a small independent ARMv3 subset
executor and passage-based register/list fixtures, including injected failures.
Fixture raster completion, video-counter progression and DSP sample scheduling
are explicit test seams. They establish `unit` evidence, not core integration,
measured bus timing, full ARM60 instruction coverage, analog output, enhanced
profile presentation, or commercial-title compatibility.

The assembled-machine run for Brief 036 found an invalid startup instruction:
`MSR CPSR_c,#0xd3`. ARM60 datasheet §4.5, Figure 15 (printed pp.30–32,
PDF pp.34–36) permits immediate PSR writes only to flags. Startup now uses
MRS/BIC/ORR and the full-register MSR form, preserving reserved bits as §4.5.2
requires. The independent executor and artifact checks recognize that form;
the CPU's rejection of the original instruction was correct. The rebuilt ROM
then reaches the machine's unsupported CBR write; see the harness findings.
