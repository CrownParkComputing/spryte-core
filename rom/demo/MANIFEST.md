# Bundled demonstration ROM

Crown Park Computing's original Retro-3DO bare-metal demonstration, MIT
licensed, bundled with spryte-core as the built-in demo a reviewer can run with
no commercial BIOS and no disc. It is the project's own code: no Portfolio code
or libraries, no third-party material and no retail content.

## Contents

| File | What it is |
| --- | --- |
| `retro3do-demo.s` | The ROM source. Copyright (c) 2026 Crown Park Computing, MIT. |
| `retro3do-demo.ld` | Linker script placing the image at the ROM aperture. |
| `retro3do-demo.bin` | The authored bytes, committed. |
| `build.sh` | Builds the image and checks that it matches the committed one. |

## Hashes

Ethos as in the Retro-3DO repository: the authored image is hashed, not a
padded loader image. The core zero-fills the rest of its ROM aperture, so only
the authored bytes are committed and loaded.

```
6858d20be8b820967f02b1db667aa4bc05069b9cd28cdba1460111795e480996  retro3do-demo.s
7b4b29392aea3596023fdb3430d9418649d258ce88fd6e5db5ad77f61fb99217  retro3do-demo.ld
60da23bdc9a8f13ad21a3a133fb939c9ac2f9e6e30be994eada4e3fd9c6e86df  build.sh
6bef89eecd59b9b4247234690983bc26e94da888f31148bdea44b7a1cb9b21c9  retro3do-demo.bin
1958 retro3do-demo.bin
```

## Reproducing

```sh
rom/demo/build.sh            # rebuild, report the hash, replace the image
rom/demo/build.sh --check    # rebuild and compare with the committed image
```

The build uses the same toolchain as `rom/build.sh`: `clang` for
`armeb-none-eabi` ARMv4, then `ld.lld` and `llvm-objcopy`. Every address is
resolved by the link; the script fails if any relocation survives.

## What was changed from the Retro-3DO original

Only the clean-room core's boot and display conventions, not what the demo
shows:

- **Absolute exception vectors.** The original used `b reset`, which only works
  while reset itself starts at the ROM's high mapping. This core resets at PC 0
  with the ROM overlay on and lifts the overlay at the first DRAM write, so the
  vectors now load absolute destinations.
- **MADAM RAM-set configuration.** The demo now writes the same 2 x 1 MiB DRAM /
  1 MiB VRAM configuration the console's own boot sequence writes, before VRAM
  decodes.
- **Display list.** The VDL lives in VRAM (its fetches are VRAM reads), carries
  a palette length and a CLUT-bypass display-control word, and is a two-entry
  chain so the visible field starts at the top of the framebuffer. A single
  entry advanced its source pointer through the sixteen blanking lines.
- **PEN window bit.** Framebuffer words carry bit 15, which selects RGB555
  bypass for that pixel. It is not part of the colour.
- **Pad read.** `read_pad` now read-modify-writes MCTL; a plain store also
  cleared the palette and video enables the display list needs.

The static screen, the white marker, the D-pad movement and the A/B/C colour
changes are unchanged.
