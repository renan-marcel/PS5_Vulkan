#!/usr/bin/env bash
# Copyright (C) 2026 Mihawk-99
# SPDX-License-Identifier: GPL-3.0-or-later
# Check and build the Vulkan layer in Rust. Leaves libps5vk_present_rust.a in OUT.
set -euo pipefail
variant=${1:?host or release}
mkdir -p "${2:?output directory}"
out=$(realpath "$2")
cd "$(dirname "$0")/../rust/vulkan"
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$out/cargo-target}
target=x86_64-unknown-freebsd
title=ps5vk-present-rust
lib=libps5vk_present_rust.a
cargo fetch --locked
case $variant in
    host)
        cargo fmt --all -- --check
        # The title has its own panic handler, so it cannot be a test target.
        cargo clippy --workspace --exclude "$title" --all-targets --locked -- -D warnings
        cargo clippy -p "$title" --locked -- -D warnings
        cargo test --workspace --exclude "$title" --locked
        cargo build --release -p "$title" --locked
        cp "$CARGO_TARGET_DIR/release/$lib" "$out/"
        ;;
    release)
        cargo build --release --target "$target" -p "$title" --locked
        cp "$CARGO_TARGET_DIR/$target/release/$lib" "$out/"
        llvm-readelf -h "$out/$lib" | awk '/OS\/ABI:/{n++; if (!/FreeBSD/) bad++} /Machine:/{if (/X86-64/) m++}
            END{print n, "FreeBSD headers,", m, "x86-64"; exit (!n || bad || n != m)}'
        llvm-nm -g --defined-only "$out/$lib" >"$out/defined.nm"
        for name in ps5vk_rust_app ps5vk_rust_probe ps5vk_rust_callback; do
            grep -xE "[0-9a-f]+ T $name" "$out/defined.nm"
        done
        # Every Vulkan function comes from the lookup, and memory from the title.
        llvm-nm -g --undefined-only "$out/$lib" >"$out/undefined.nm"
        if grep -E ' U (vk[A-Z]|vk_|radv_|ps5vk_|malloc$|pthread_|__libc_)' "$out/undefined.nm"; then
            echo 'Unexpected reference in the Rust library' >&2
            exit 1
        fi
        grep -q ' U posix_memalign$' "$out/undefined.nm"
        ;;
    *) exit 2 ;;
esac
