<!-- SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0 -->

# Brief 043 — the player bus transfer into RAM

**Issued:** 2026-11-22 · **Implementer:** a fresh agent, corpus only
**Routine:** `madam.player_bus`

## What this is

The demonstration ROM reads the controller pad. It arms a transfer through
MADAM's control port and waits for the words to arrive in RAM. The machine
refuses the writes, so the ROM stops there.

**`madam.player_bus`** — the control port's registers and the transfer they
arm.

## The gap, as it stands

- `crates/core/src/machine.rs` refuses every MADAM offset it does not
  model, so the ROM's writes to MADAM 0x570, 0x574 and 0x578 stop the
  machine.
- `crates/core/src/pbus.rs` models the *wire*: the player's bit order, the
  stick's nibble, the escape code, the chain. "Logical input stream;
  callers load at the scan-line 8/9 boundary and shift from line 17. Clock
  waveforms, DMA and analog audio are not modelled."
- `crates/core/src/oma.rs` models OMA's channel registers and its bursts.

So the wire exists and the DMA exists; the player bus's own transfer does
not.

## What the corpus settles

**Opera Hardware Addresses** (1993-10-20), section 2.1 "MADAM"
(`corpus/hardware/opera_hardware_addresses_1993-10-20.pdf`):

- printed p.17, the DMA register stack: `x'0570' 0000 0101 0111 xxzz
  Control Port (to RAM, Length, from RAM), (057C = Refresh)` — the `xx`
  bits select which of the three the word is: zero "to RAM", one
  "Length", two "from RAM"; and 0x057C is the Refresh word.
- printed p.37, section 4.0 "Hardware Access via DMA Only": the registers
  that have no CPU address of their own are listed there, and under
  MADAM they are "CCoB Flagword, CCoB Preamblewords (2), CLUT OMA
  controlword, **Player Bus**, CLUT displaycontrolword".

**Opera Hardware Addresses**, section 2.3 (the XBUS window, printed pp.31–32):
the player bus's host-side registers — `x'0540' -> x'057F' POLL R/W`
("RD_POLL or WR_POLL cycle"), `x'0580' -> x'05BF' CMDSTAT R/W` ("RD_STAT or
WR_CMD cycle"), `x'05C0' -> x'05FF' DATA R/W` ("RD_DAT or WR_DAT cycle") —
and `x'040C' XFRCNT R/W` ("Select Transfer Count in bytes for bus ... The
words are arranged in groups of 4").

**WO 94/16382**, *Expansion bus*
(`corpus/patents/wo09416382a1_-_expansion_bus.pdf`): the bus protocol, the
handshake, the device's answer to a poll, and the data phase. The existing
`pbus.rs` cites the related player-bus patent for the wire format; this
brief is about the transfer, not the wire.

## What you must write

`crates/core/src/madam/cel.rs` is the cel engine; the player bus is a
different device and belongs in its own place — a new module
`crates/core/src/madam/player_bus.rs`, or wherever the house style puts
it. Say where you put it and why.

The routine:

1. accepts the control port's words: the address the transfer writes to,
   the length, and the address the words come from;
2. moves that many words from the player bus into RAM when the transfer is
   armed, using the existing wire model to supply the words;
3. reports the completion the way the ROM can see it.

The ROM's own use is the witness: it arms the transfer with a length of
sixty words and reads the answer from RAM afterwards. Say how the words
reach RAM, and which of the corpus's registers decides that.

## The choices the corpus does not settle

- The corpus does not say how the bus's own handshake and the OMA channel
  interleave, nor whether the transfer runs to completion or one word at a
  time. Say what you chose.
- The corpus does not say what a read of the control port's words returns,
  nor what the Refresh word does. Say what you chose.
- The pad's own reports are not settled by the corpus: the repository's
  notes already record that "the patent's eight-input joystick is not a
  specified FZ-1 16-bit pad format" and that no button layout is invented.
  Say how your transfer obtains its words and what that means for what can
  be claimed.

## Constraints

- Implement only what the corpus states. Where it is silent, say so in a
  comment, choose a behaviour deliberately, and record the choice.
- Do not consult any other 3DO emulator's source, in this repository or
  anywhere else, and do not search the internet for an implementation.
- Do not change `crates/core/src/pbus.rs`, `crates/core/src/oma.rs` or the
  ROM. If one of them is wrong, say so in the ledger notes rather than
  changing it.
- Write the unit test named in the ledger row. It asserts what the cited
  passages state, and it must fail if the implementation is wrong.
- Comment each routine with its citation: `//! Authority: <document>, <section>.`

## Deliver

The file, the test, the ledger row, and a section for
`docs/modules/madam.md` (or the module page that covers the device).
