# Brief 046 — `clio.interpolator`: positional colour interpolation, CLUT bypass and CVBS transparency

> **Routine:** `clio.interpolator` — `CLIO positional colour interpolation, CLUT bypass and CVBS transparency`
>
> **What the hardware does** (from the corpus):
>
> 1. *Opera Hardware Specification* (1993-08-18), §3.2.9 "Overlay Window" (p.38), §3.5.3–3.5.4 (pp.41–42), §3.15.2–3.15.5 (pp.79–83), §3.15.8 "Positional Interpolation Mechanism" (pp.85–86); *US 5,502,462*, cols. 11–16 & Table 6; *SDK* `corpus/sdk/hardware.h`, `VDL_DISPCTRL` field masks:
>    - A VDL display-control word (`bits 31..29 = 110`, i.e. not background `bit 29 = 1` and not AMY control `bits 31..30 = 10`) selects normal vs window behaviour per pixel. Window mode activates when bit 25 (`CLUTBYPASSEN`) is 1 AND input PEN bit 15 is 1.
>    - Bit 27 (`VDL_PALSEL`) selects PAL; bit 26 (`VDL_S640SEL`) selects surprise-640; bit 24 (`VDL_SLPDCEL` / `SrcSel`) selects SlipStream (`1`) vs CVBS (`0`) overlay; bits 23 (`FORCETRANS`) and 22 (`BACKTRANS`) drive `TransparencyControl`.
>    - Normal pixel control fields (when `!window`):
>      - Bit 10 (`VDL_SWAPHV`): swaps PEN bit 15 / bit 0 into vertical / horizontal subposition inputs (`0`: V=bit 15, H=bit 0; `1`: V=bit 0, H=bit 15).
>      - Bits 9..8 (`VDL_VSUB_MASK`): `00` = force 0, `01` = force 1, `10` = use framebuffer subposition bit (`11` = retain prior setting, resolved by caller or treated as 0 if never set).
>      - Bits 7..6 (`VDL_HSUB_MASK`): `00` = force 0, `01` = force 1, `10` = use framebuffer subposition bit (`11` = retain prior setting).
>      - Bits 5..4 (`VDL_BLSB_MASK`): `00` = `BlueLsb::Zero`, `01` = `BlueLsb::Green` (bit 5), `10` = `BlueLsb::Blue` (bit 0) (`11` = retain prior setting).
>      - Bit 3 (`VDL_VINTEN`): enables vertical interpolation (unless overridden by bit 0 `VDL_ONEVINTDIS`, which disables vertical interpolation for the current line only).
>      - Bit 2 (`VDL_HINTEN`): enables horizontal interpolation.
>    - Window pixel control fields (when `window`, using separate bits because PEN bit 15 is consumed as the window-enable bit):
>      - Bit 21 (`VDL_WINSWAPHV`): swaps window subposition bit selection identically to bit 10.
>      - Bits 20..19 (`VDL_WINVSUB_MASK`), Bits 18..17 (`VDL_WINHSUB_MASK`), Bits 16..15 (`VDL_WINBLSB_MASK`): same 2-bit encodings as normal fields.
>      - Bit 14 (`VDL_WINVINTEN`), Bit 13 (`VDL_WINHINTEN`): vertical and horizontal interpolation enables for window pixels.
>      - Bit 12 (`VDL_RANDOMEN`): enables the 3-bit PRNG for the 3 LSBs of CLUT bypass (unsupported if active until PRNG hardware details exist).
>      - Bit 11 (`VDL_WINREPEN`): enables MSB-to-3-LSB replication (`(val << 3) | (val >> 2)`) for linear RGB555 CLUT bypass (`0` leaves lower 3 bits zero).
>    - In CLUT bypass (`window == true`), the 5-bit Red (`bits 14..10`), 5-bit Green (`bits 9..5`), and 5-bit Blue (`(pen & 0x1E) | blue_lsb_bit`) feed the bypass RGB expansion directly instead of the RAM CLUT lookup, while `clio.translate_pen(...)` still supplies the background/transparency detection result.
>    - Edge rule (§3.15.8): **"The horizontal color interpolators are turned off for the first and last pixel of each scan line."**
>    - Transparency rule (§3.15.4): When `SrcSel == 0` (CVBS) and one sample in an interpolation pair is transparent while the other is non-transparent, the non-transparent sample's RGB colour is copied toward the transparent pixel; when CVBS data is intended without a non-transparent neighbour, the CLUT/bypass colour value itself is output. When `SrcSel == 1` (SlipStream) and any pixel triggers `transparent`, no external SlipStream stream is supplied so return `UnsupportedDisplay`.
>    - Corpus gap on exact distance-weighted formula (§3.15.8 & *WO 94/10643* pp.16–18): Section 3.15.8 states *"The interpolation algorithm is the distance weighted method (also known as the vector method). The specific formula is listed in the silicon descriptions"* (referring to co-pending `PCT/US92/09342`, which is not in `corpus/`). Meanwhile, `WO 94/10641` (pp.18–19) and `WO 94/10643` (pp.16–18) document that `'00'` through `'11'` name the four `(V, H)` quadrants (`00`=upper-left) inside a low-resolution sample, interpolating between `current`/`previous` lines and adjacent horizontal pixels. Because `PCT/US92/09342` is absent, implement an explicit, documented, deterministic `(3, 1)` integer distance-weighted blend (`(3 * primary + neighbour + 2) / 4`):
>      1. Vertical step at column `x`: if `v_en`, resolve CVBS transparency between `current[x]` and `previous[x]`, then blend with `(3 * cur + prev + 2) / 4` when `!v_sub` or `(cur + 3 * prev + 2) / 4` when `v_sub` (preserving flat colours exactly). If `!v_en`, use `current[x]` directly.
>      2. Horizontal step at column `x`: if `h_en` (and `0 < x < pixels.len() - 1`), pair the vertical result at `x` with `x - 1` when `!h_sub` or `x + 1` when `h_sub`, resolving CVBS transparency across the pair, and blend `(3 * center + neighbour + 2) / 4`.
>
> **What you must write:**
>
> - New module `crates/core/src/clio/interpolator.rs`, re-exported as `pub mod interpolator;` in `crates/core/src/clio.rs`.
> - Types and functions:
>   ```rust
>   #[derive(Debug, Clone, Copy, PartialEq, Eq)]
>   pub enum Error {
>       UnsupportedDisplay(u32),
>       LengthMismatch,
>   }
>
>   pub fn interpolate_line(
>       clio: &Clio,
>       display_control: u32,
>       pixels: &[Pixels],
>       output: &mut [[u8; 3]],
>   ) -> Result<(), Error>
>   ```
>   - Return `Err(Error::LengthMismatch)` if `pixels.len() != output.len()`.
>   - Return `Err(Error::UnsupportedDisplay(display_control))` if:
>     - `display_control & ((1 << 27) | (1 << 26)) != 0` (`PAL` or `S640` requested),
>     - any pixel activates `window` while `display_control & (1 << 12) != 0` (`RANDOMEN` requested), or
>     - `display_control & (1 << 24) != 0` (`SlipStream` overlay) and any sampled pixel is `transparent`.
>   - Use `clio.translate_pen(...)` for CLUT colour and transparency resolution (with `ClutBank::Current` for `pixels[x].current` and `ClutBank::Previous` for `pixels[x].previous`). When `!v_en && !h_en`, the output must match raw `translate_pen` / RGB555 bypass exactly.
> - Update `spec/ledger.toml`, `docs/modules/clio.md`, and run `cargo run -q -p ledger-gen` to regenerate `docs/ledger/clio.md` and `docs/ledger.md`.
>
> **Constraints:**
>
> - Read ONLY `corpus/` documents cited above plus `crates/core/src/clio.rs` (`mod clut`, `mod transparency`), `crates/core/src/clio/scanout.rs` (`Pixels`), `spec/ledger.toml`, and `docs/modules/clio.md`. Do NOT read `crates/core/src/machine.rs` or any other emulator's implementation.
> - Write the standalone unit test named `crates/core/src/clio/interpolator.rs::tests::interpolates_lines_respecting_subposition_edges_window_and_transparency` that tests:
>   1. Pass-through equivalence when interpolation is disabled (`HINTEN=0`, `VINTEN=0`) for normal CLUT and linear RGB555 window bypass (with/without `WINREPEN`), plus Blue LSB modes (`Zero`, `Green`, `Blue`).
>   2. Vertical interpolation (`VINTEN=1`, `ONEVINTDIS=0` vs `ONEVINTDIS=1`), including `(V=0)` vs `(V=1)` directional weighting and flat-colour preservation.
>   3. Horizontal interpolation (`HINTEN=1`): disabled on first (`x == 0`) and last (`x == len - 1`) pixels, active on interior pixels with `(H=0)` vs `(H=1)` and `SWAPHV` swapping bit 15 / bit 0.
>   4. Per-pixel window override (`CLUTBYPASSEN=1`, `WINVINTEN`/`WINHINTEN` vs `VINTEN`/`HINTEN`, `WINSWAPHV`).
>   5. CVBS (`SrcSel=0`) transparency copying the non-transparent neighbour colour, vs SlipStream (`SrcSel=1`) transparent error, and PAL/S640/RANDOMEN `UnsupportedDisplay` refusals.
> - Comment with `//! Authority: ...`. SPDX header: `// SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0`.
> - Record the corpus gaps honestly in `spec/ledger.toml` `notes` (missing `PCT/US92/09342` silicon distance-weighted formula, 320 vs 640 pixette output resolution choice, 3-bit PRNG polynomial omission, and `11` prior-setting fallback).
> - Run `./check.sh --quick` (from the workspace root) and ensure it passes before reporting back.
