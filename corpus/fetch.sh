#!/usr/bin/env bash
# Fetch the corpus.
#
# The corpus is third-party material (The 3DO Company's SDK headers, Panasonic
# service documents, ARM data sheets, patents). It is not stored in this
# repository. Every file is downloaded from the community archive that
# redistributes it, at a pinned commit, and checked against corpus/SHA256SUMS.
# Files already present with the right hash are left alone.
#
#   corpus/fetch.sh
#
# Needs curl and sha256sum (or shasum). pdftotext (poppler) is optional: with
# it, corpus/text/ is regenerated from the PDFs.
set -euo pipefail

cd "$(dirname "$0")"

DOCS=trapexit/3do-docs
DOCS_SHA=76c59a4632d8ed314aa8cf244ffb499e533e280b
KIT=trapexit/3do-devkit
KIT_SHA=e997dc336ec7173126203c7107af02ed0577cc4f

# local path | repository | upstream path
MANIFEST=(
  "hardware/arm60_datasheet_-_gec_plessey_semiconductors.pdf|$DOCS|hardware/arm/arm60_datasheet_-_gec_plessey_semiconductors.pdf"
  "hardware/arm60_datasheet_-_vlsi_technology.pdf|$DOCS|hardware/arm/arm60_datasheet_-_vlsi_technology.pdf"
  "hardware/arm60_datasheet_-_zarlink_semiconductor.pdf|$DOCS|hardware/arm/arm60_datasheet_-_zarlink_semiconductor.pdf"
  "hardware/arm_opcode_reference.pdf|$DOCS|hardware/arm/arm_opcode_reference.pdf"
  "hardware/opera_hardware_addresses_1993-10-20.pdf|$DOCS|hardware/general/opera_-_hardware_addresses_1993-10-20_.pdf"
  "hardware/opera_specification_1993-08-18.pdf|$DOCS|hardware/general/opera_-_specification_1993-08-18_.pdf"
  "hardware/panasonic_fz-1_service_manual_supplement_-_cd-rom_drive_break_down.pdf|$DOCS|hardware/manuals/panasonic_fz-1_-_service_manual_supplement_-_cd-rom_drive_break_down.pdf"
  "hardware/panasonic_fz-1_service_manual_supplement_-_main_logic_board.pdf|$DOCS|hardware/manuals/panasonic_fz-1_-_service_manual_supplement_-_main_logic_board.pdf"
  "hardware/panasonic_fz-1_service_manual_supplement_-_main_logic_board_and_cd-rom_drive.pdf|$DOCS|hardware/manuals/panasonic_fz-1_-_service_manual_supplement_-_main_logic_board_and_cd-rom_drive.pdf"
  "hardware/panasonic_fz-1_technical_guide_us.pdf|$DOCS|hardware/manuals/panasonic_fz-1_-_technical_guide_us.pdf"
  "patents/pat5502462_-_display_list_management_mechanism_for_real-time_control_of_by-the-line_modifiable_video_display_system.pdf|$DOCS|patents/pat5502462_-_display_list_management_mechanism_for_real-time_control_of_by-the-line_modifiable_video_display_system.pdf"
  "patents/wo09410636a1_-_player_bus_apparatus_and_method.pdf|$DOCS|patents/wo09410636a1_-_player_bus_apparatus_and_method.pdf"
  "patents/wo09410641a1_-_audio_-_video_computer_architecture.pdf|$DOCS|patents/wo09410641a1_-_audio_-_video_computer_architecture.pdf"
  "patents/wo09410643a1_-_improved_method_and_apparatus_for_processing_image_data.pdf|$DOCS|patents/wo09410643a1_-_improved_method_and_apparatus_for_processing_image_data.pdf"
  "patents/wo09410644a1_-_spryte_rendering_system_with_improved_corner_calculating_engine_and_improved_polygon-paint_engine.pdf|$DOCS|patents/wo09410644a1_-_spryte_rendering_system_with_improved_corner_calculating_engine_and_improved_polygon-paint_engine.pdf"
  "patents/wo09416382a1_-_expansion_bus.pdf|$DOCS|patents/wo09416382a1_-_expansion_bus.pdf"
  "patents/wo09416383a1_-_digital_signal_processor_architecture.pdf|$DOCS|patents/wo09416383a1_-_digital_signal_processor_architecture.pdf"
  "sdk/hardware.h|$KIT|include/3do/hardware.h"
  "sdk/hardware_addrs.h|$KIT|include/3do/hardware_addrs.h"
  "sdk/operamath.h|$KIT|include/3do/operamath.h"
)

if command -v sha256sum >/dev/null; then
  sha() { sha256sum "$1" | cut -d' ' -f1; }
else
  sha() { shasum -a 256 "$1" | cut -d' ' -f1; }
fi

want() { awk -v f="$1" '$2 == f { print $1 }' SHA256SUMS; }

fail=0
for entry in "${MANIFEST[@]}"; do
  IFS='|' read -r path repo upstream <<<"$entry"
  case "$repo" in "$DOCS") rev=$DOCS_SHA ;; *) rev=$KIT_SHA ;; esac
  expect=$(want "$path")
  if [ -f "$path" ] && [ "$(sha "$path")" = "$expect" ]; then
    continue
  fi
  mkdir -p "$(dirname "$path")"
  url="https://raw.githubusercontent.com/$repo/$rev/${upstream// /%20}"
  echo "fetch: $path"
  tmp="$path.part"
  if ! curl -fsSL --retry 3 -o "$tmp" "$url"; then
    echo "FAILED to download $url" >&2
    rm -f "$tmp"; fail=1; continue
  fi
  if [ "$(sha "$tmp")" != "$expect" ]; then
    echo "FAILED: $path does not match SHA256SUMS" >&2
    rm -f "$tmp"; fail=1; continue
  fi
  mv "$tmp" "$path"
done

# corpus/text/ is derived from the PDFs: `pdftotext -layout`. The extraction
# is a convenience and differs between poppler versions, so it is not hashed.
if command -v pdftotext >/dev/null; then
  mkdir -p text
  for pdf in hardware/*.pdf patents/*.pdf; do
    [ -f "$pdf" ] || continue
    txt="text/$(basename "${pdf%.pdf}").txt"
    [ -f "$txt" ] || pdftotext -layout "$pdf" "$txt"
  done
else
  echo "(pdftotext not installed: corpus/text/ not generated; the PDFs are the authority)"
fi

if [ "$fail" -ne 0 ]; then
  echo "corpus/fetch.sh: some files could not be fetched" >&2
  exit 1
fi
echo "corpus: all $(wc -l < SHA256SUMS | tr -d ' ') files present and verified"
