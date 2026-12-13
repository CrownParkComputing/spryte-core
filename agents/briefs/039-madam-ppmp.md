<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# Brief 039 — the pixel processor that turns a source pixel into a framebuffer word

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routine:** `madam.ppmp`

## What this is

The cel engine is not written yet. The one thing it must have is a stage
that turns a decoded source pixel into the value that goes into the
framebuffer. That stage is the pixel processor: the PPMP.

The corpus describes it in detail, in a drawing and in the claims. This
brief transcribes the passages; the PDF is the authority and the
transcription is a convenience.

## What the corpus settles

From **WO 94/10643**, *An improved method and apparatus for processing image
data* (`corpus/patents/wo09410643a1_-_improved_method_and_apparatus_for_processing_image_data.pdf`):

**The control word (Table 1.2, printed p.26).** "The PPMP control word has
two 16-bit wide halves. One half is used when the CMUX select control bit=0,
the other half is used when the CMUX select control bit=1. Only the upper
half is described here. The lower half has identical structure."

| Bits | Name | Meaning |
|---|---|---|
| B31 | (first multiplier input) | "0=use IPN (Source A), 1=use cFB data (Source B)" |
| B30:B29 | MS | "Select 2nd multiplier input signal. 0=MxF (source is SCoB), 1=MUL (source is IPS), 2=IPNM (source is IPS), 3=xx (multiply by default value, 1 or 0)" |
| B28:B26 | MxF | "Multiply Factor. 0->7 means multiply by 1->8. (only used if MS=0)" |
| B25:B24 | Dv1 | "First divide-by Scaling-factor. 1=divide by 2, 2=divide by 4, 3=÷8, 0=divide by 16" |
| B23:B22 | S2 | "Selector of secondary input signal. 0='apply 0 value to Adder port B', 1=use AV word (from SCoB), 2=use cFBD (Source B), 3=use IPS output (Source A)" |
| B21:B17 | AV | "Adder Value. 5 bit value to be added if S2=1. This 5-bit signal is also used as a math control word if USEAV=1." |
| B16 | Dv2 | "Post addition, 2nd divider. 0=divide by 1, 1=divide by 2." |

**The AV bit functions (Table 1.3, printed p.27).** "Aside from providing an
'add value', the AV bits serve a secondary function as follows when USEAV=1."
AV0: "Invert the output of the second divider in the PPMP and set the
carry-in of the adder." AV1: "Enable the sign-extend function for the signals
flowing down the second math side of the PPMP (Post possible XOR)." AV2:
"Disable the wrap-limiter function. (Use the 5 LSB's of the 8-bit adder
output and ignore possibility that it wrapped above decimal 31 or below
decimal zero.)" AV3:AV4: "Select second side divider value as: 00=divide
by 1, 01=divide by 2, 10=divide by 4, 11=divide by __ (reserved)."

**The pipeline (Claim 23, printed pp.83–84, and the description at printed
pp.48–51).** Each pixel-component processing unit (there is one per colour
component) has:

- "first input selector means [211] for receiving and selecting one of a
  first set of plural image-defining signals [SRC-A, SRC-B]"
- "second input selector means [212] for receiving and selecting one of a
  second set of plural image-defining signals"
- "multiply-factor selector means [222] for receiving and selecting one of a
  set of plural multiply values [IPNM, MUL, MxF] in accordance with a
  supplied multiplier-select signal [MS]"
- "multiplier means [225] ... for producing a multiplied signal [226]
  representing the product of the value of an image-defining signal selected
  by the first input selector means [211] and a multiply value [MV] selected
  by the multiply-factor selector means [222]"
- "first divider means [231] ... for producing a left-side pre-scaled signal
  [2100] representing the value of the multiplied signal ... divided by the
  value of a supplied first divide factor defining signal [Dv1]"
- "second divider means [233] for producing a right-side pre-scaled signal
  [2200] representing the output of the second selector means [212] divided
  by the value of a second supplied divide factor defining signal [Dv3]"
- "adder means [260] for producing a sum signal representing the sum of the
  values represented by the left and right-side pre-scaled signals"
- "third divider means [270] for producing a post-scaled signal [275]
  representing the value of the sum Signal produced by the adder means [260]
  divided by the value represented by a supplied third divide factor
  defining signal [Dv2']"
- "wrap limiter means [280] for producing an optionally-limited signal ...
  optionally limited to predefined minimum and maximum values"

"The basic operation only requires 7 ticks" is the *transfer* timing, not
this stage. **Fig. 2A and Fig. 2B (drawing sheets, PDF pages 93–94)** are the
authority for the widths and the wiring: the R-pipe takes the 5-bit colour
component, the multiplier output is 7 bits wide, the first divider is
labelled "DIVIDE BY 2,4,8,16", the second divider "DIVIDE BY 1,2,4", the
third "DIVIDE BY 1,2", and the wrap limiter works on the adder's 8-bit
output. The text at printed p.50 says the multiplier output "produces a
7-bit wide digital signal representing the 8-bit product of MV and the
output of first selector 211, with the least significant bit always forced
to zero", and at printed p.51 that it "is shifted right by one, two, three
or four bit positions in divider 231", and that "The Dv1 signal is
preferably set to place divider 231 in a divide by 8 mode. (This allows
MxF to select the eight scaling factors: 1/8 through 8/8 without modifying
Dv1.)"

**The DIVIDE BY 1,2,4 factor (Dv3).** Claim 12: "second pre-scale factor
defining means [213] for defining a second prescaling factor [1/Dv3] ...
for scaling the value of an image-defining signal selected by the second
input selector means [212] by the second prescaling factor". Claim 13:
"wherein said second prescaling factor [1/Dv3] is defined a component [D-bit]
of said first set of plural image-defining signals". The register map gives
the two bits: **Opera Hardware Addresses** (1993-10-20), section 2.1
(p.17), `x'0580' CLUT/MID, xx=0->control, 1->video, 2->mid-line, 3->xx`, and
the CEL control registers on p.12: `x'0100' SPRRSTRT`, `x'0104' SPRRSTOP`,
`x'0108' SPRRCONT`, `x'010C' SPRRPAUS`, `x'0110' CCOBCTL0`, `x'0120' PPMP`,
`x'0130'`–`x'013C'` REGCTL0–3.

**The flags that reach this stage** are the CCB flags already decoded in
`crates/core/src/madam/ccb.rs`: `USEAV`, `PXOR` ("XOR the PPMP A/B sources
and disable its adder"), `DOVER` (the D-mode override), `PIPPOS`, `BGND`,
`NOBLK`, `PIPA`, `LDPPMP` (load the control word from the CCB), `LDPLUT`
(load the pen index palette), and `CCBPRE`.

**The inputs** are the ones `crates/core/src/madam/pixel.rs` already
produces: `Pixel { color, d, multipliers, transparent, palette_word,
secondary }`. `color` is the source colour (`Color::Rgb555` or
`Color::Linear8`), `d` is the pixel decoder's D output, `multipliers` are
the encoded alternate multiplier fields ("Encoded alternate multiplier
fields; PPMP interprets these later"), `palette_word` is the palette entry
when the source is palettised, and `secondary` is the LRFORM right halfword
for the B side.

The source of the multiply factor, per Fig. 2A and printed p.51: the
selector 222 chooses between `IPNM` ("the three most-significant ones (3
MSB's) of the five R_I bits"), `MUL` ("the 3-bit wide MUL_R field of the
IPN code signal 155") and `MxF` (the control word's factor), according to
`MS`.

## What you must write

`crates/core/src/madam/ppmp.rs`, a new module.

A routine that takes one decoded source pixel, the CCB flags, the PPMP
control word (both halves), the palette (when the source is palettised) and
the selected half's control signals, and produces the value to write into
the framebuffer for that pixel: the RGB555 word, or the 8-bit value for an
eight-bit framebuffer, plus whether the pixel is transparent and therefore
not written at all.

Keep the pipeline's stages separate in the code, so a reviewer can see the
claim-23 structure in it: primary input, multiply factor, multiply, first
divide, secondary select and second divide, combine (sum, or exclusive OR
when `PXOR`), third divide, wrap limit, and the optional black conversion.

Where the corpus does not settle something, say so in a comment, choose a
behaviour deliberately, and record it in the ledger row's `notes`.

## The two readings the corpus does not settle

The corpus is not self-consistent in one place, and you must not paper over
it:

1. The multiplier output is described as "a 7-bit wide digital signal
   representing the 8-bit product ... with the least significant bit always
   forced to zero", while the same passage says the scaling factors are
   "1/8 through 8/8". A seven-bit signal cannot hold the product of a
   five-bit component and a factor of eight (that product needs eight
   bits), so the two statements cannot both hold. Choose one, say which,
   and record it. The factor set is also stated as "the integer range, one
   to eight", which is not the same as the powers of two.
2. The "xx" multiplier-input selection (MS = 3) is "multiply by default
   value, 1 or 0" — the corpus does not say which. Likewise the third
   divider's reserved AV3:AV4 value, and the meaning of `DV3`'s two bits.

## Constraints

- Implement only what the corpus states. Where it is silent, say so in a
  comment, choose a behaviour deliberately, and record the choice.
- Do not consult any other 3DO emulator's source, in this repository or
  anywhere else, and do not search the internet for an implementation.
- Do not change `madam/ccb.rs`, `madam/pixel.rs`, `madam/raster.rs` or
  `madam/frame.rs`. If one of them is wrong, say so in the ledger notes
  rather than changing it.
- Write the unit test named in the ledger row. The test asserts what the
  cited passages state: the control word's fields, the scaling, the adder's
  two sources, the wrap limiter's limits, and the transparency rule. It must
  fail if the implementation is wrong, and it must not depend on the rest of
  the core.
- Comment each routine with its citation: `//! Authority: <document>, <section>.`
- New files carry `MIT` — the work is yours.

## Deliver

The file, the test, the ledger row, and a section for
`docs/modules/madam.md`.
