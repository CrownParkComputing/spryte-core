#!/usr/bin/env bash
# SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0
# //! Authority: Brief 022, rom.build (toolchain and project-owned image).
set -euo pipefail
cd "$(dirname "$0")"
build_dir=$(mktemp -d)
trap 'rm -rf "$build_dir"' EXIT
clang --target=armeb-none-eabi -mcpu=arm7tdmi -mno-thumb -c rom.s -o "$build_dir/rom.o"
# All addresses are assembler-resolved. Never silently discard a relocation.
llvm-readobj --relocations "$build_dir/rom.o" > "$build_dir/relocations"
if grep -q 'R_ARM_' "$build_dir/relocations"; then
    echo 'ROM has unresolved relocations' >&2
    exit 1
fi
llvm-objcopy -O binary "$build_dir/rom.o" "$build_dir/rom.bin"
if [[ ${1:-} == --check ]]; then
    cmp "$build_dir/rom.bin" rom.bin
else
    mv "$build_dir/rom.bin" rom.bin
fi
