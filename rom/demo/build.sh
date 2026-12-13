#!/usr/bin/env bash
# SPDX-License-Identifier: LicenseRef-Spryte-Source-Available-1.0
# Build the bundled demonstration ROM from its source.
# Authority: Brief 022, rom.build (toolchain and project-owned image). The
# source is Crown Park Computing's MIT-licensed Retro-3DO demonstration; it
# contains no Portfolio code, no third-party code and no retail material.
# Only the authored bytes are produced and committed: the core zero-fills the
# rest of its ROM aperture.
set -euo pipefail
cd "$(dirname "$0")"
build_dir=$(mktemp -d)
trap 'rm -rf "$build_dir"' EXIT
clang --target=armeb-none-eabi -march=armv4 -marm -c \
    retro3do-demo.s -o "$build_dir/demo.o"
ld.lld -T retro3do-demo.ld "$build_dir/demo.o" -o "$build_dir/demo.elf"
# Every address must be resolved by the link, as in rom/build.sh.
llvm-readobj --relocations "$build_dir/demo.elf" > "$build_dir/relocations"
if grep -q 'R_ARM_' "$build_dir/relocations"; then
    echo 'ROM has unresolved relocations' >&2
    exit 1
fi
llvm-objcopy -O binary "$build_dir/demo.elf" "$build_dir/demo.bin"
if [[ ${1:-} == --check ]]; then
    cmp "$build_dir/demo.bin" retro3do-demo.bin
else
    mv "$build_dir/demo.bin" retro3do-demo.bin
fi
sha256sum retro3do-demo.bin
wc -c retro3do-demo.bin
