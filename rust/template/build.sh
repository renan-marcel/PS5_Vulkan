#!/usr/bin/env bash
# Copyright (C) 2026 Mihawk-99
# SPDX-License-Identifier: GPL-3.0-or-later
set -euo pipefail
cd "$(dirname "$0")"
out=$(realpath -m "${1:?output directory}")
headers=$(realpath "${2:?Vulkan include directory}")
test -f "$headers/vulkan/vulkan_core.h" || { echo "Missing vulkan_core.h in $headers" >&2; exit 2; }
export CARGO_TARGET_DIR=$out/target
export RUSTFLAGS="${RUSTFLAGS:-} --remap-path-prefix=$(cd .. && pwd)=/vkr/rust"
mkdir -p "$out"/{host,ps5}
cargo fmt --all -- --check
cargo clippy --release --locked --offline -- -D warnings
cargo build --release --locked --offline
cargo build --release --locked --offline --target x86_64-unknown-freebsd
cp "$CARGO_TARGET_DIR/release/libvkr_reference.a" "$out/host/"
cp "$CARGO_TARGET_DIR/x86_64-unknown-freebsd/release/libvkr_reference.a" "$out/ps5/"
llvm-nm --defined-only "$out/ps5/libvkr_reference.a" >"$out/symbols.txt"
for symbol in vkr_reference ps5vk_compare ps5vk_properties ps5vk_queue256; do
    grep -E " T $symbol$" "$out/symbols.txt"
done
flags=(-std=c++20 -O2 -Wall -Wextra -Werror -fno-exceptions -fno-rtti -I. -I"$headers")
for example in query transfer; do
    extra=()
    if [[ $example == transfer ]]; then
        extra=(-DVKR_REFERENCE -DCOMPARE_FILL "-DFILL_REV=\"$(cat ../../REVISION)\"")
    fi
    clang++ "${flags[@]}" "${extra[@]}" main.cpp "$out/host/libvkr_reference.a" \
        -l:libvulkan.so.1 -o "$out/host/$example"
    "$out/host/$example" >"$out/$example.log"
    grep -Fx 'result=OK' "$out/$example.log"
done
(cd "$out" && sha256sum host/* ps5/* >SHA256SUMS && sha256sum -c SHA256SUMS)
