#!/usr/bin/env bash
# Copyright (C) 2026 Mihawk-99
# SPDX-License-Identifier: GPL-3.0-or-later
# Run from a clean clone with the pinned sibling repositories mounted.
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
rev=$(git rev-parse HEAD)
out=$(realpath -m "${1:?new output directory}")
mkdir "$out"
export OUTPUT_ROOT="$out/native"
mesa=1ba9874f478657ccf6da72ce55f0260164cc0bd0
work=$(mktemp -d)
git archive HEAD | tar -xC "$work"
git -C ../PS5_Mesa -c safe.directory="$(realpath ../PS5_Mesa)" archive "$mesa" include/vulkan include/vk_video | tar -xC "$work"
cd "$work"
git apply --include=rust/bridge/radv-init.hpp rust/bridge/rust-query.patch
cc=(clang++ -std=c++20 -O2 -Wall -Wextra -Werror -fno-exceptions -fno-rtti -Iinclude)
for i in {1..10}; do
    run="$out/$i"
    mkdir -p "$run"/{reports,logs}
    echo "round=$i build=$rev"
    bash "$root/tools/rust-test.sh" host >"$run/logs/rust.txt"
    host=$(head -1 "$run/logs/rust.txt")
    lib="$host/artifacts/libps5vk_probe.a"
    for src in radv_init rust_query fill; do
        "${cc[@]}" "rust/tests/$src.cpp" "$lib" -o "$run/$src"
        "$run/$src" >"$run/logs/$src.txt"
    done
    python3 -B -m unittest discover -s tests -p 'test_rust*.py' >"$run/logs/python.txt" 2>&1
    python3 -B -m unittest discover -s tests -p test_radv_monitor.py >"$run/logs/monitor.txt" 2>&1
    bash tools/rust-batch.sh "$run" "$host" "$rev" PPSA99040 >"$run/logs/batch.txt"
    bash tools/rust-present.sh "$run" "$host" "$rev" PPSA99035 >"$run/logs/present.txt"
    CARGO_TARGET_DIR="$out/vulkan-target" bash tools/rust-vulkan.sh host "$run/vulkan" >"$run/logs/vulkan.txt" 2>&1
    bash tools/rust-present.sh "$run" "$host" "$rev" PPSA99035 scene "$run/vulkan/libps5vk_present_rust.a" >"$run/logs/present-rust.txt"
    grep -Fx 'batch pass=256 fail=0 skip=0' "$run/logs/host-vulkan.txt"
    grep -Fx '384 readbacks match the Python reference' "$run/logs/host-readback.txt"
    grep -F 'presentation verified=600 samples=1800 replacements=1' "$run/logs/host-present.txt"
    grep -F 'presentation verified=600 samples=1800 replacements=1' "$run/logs/host-present-rust.txt"
    if ((i > 1)); then
        cmp "$out/1/reports/host-batch/rust-cases.jsonl" "$run/reports/host-batch/rust-cases.jsonl"
    fi
done
(cd rust && CARGO_TARGET_DIR="$out/docs" cargo doc --workspace --locked --no-deps)
echo "10 rounds passed"
