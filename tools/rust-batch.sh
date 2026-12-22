#!/usr/bin/env bash
# Copyright (C) 2026 Mihawk-99
# SPDX-License-Identifier: GPL-3.0-or-later
# Run in the isolated tree after applying the startup and query patches.
set -euo pipefail
out=$1
host=$2
rev=$3
title=$4
dir=$out/reports/host-batch
mkdir "$dir"
glslangValidator --version >"$out/reports/glslang.txt"
for stage in vert frag; do
    src=radv/shaders/smoke.$stage
    glslangValidator -V --target-env vulkan1.0 "$src" -o "$dir/$stage.spv"
    glslangValidator -V --target-env vulkan1.0 --vn "radv_smoke_$stage" "$src" -o "rust/bridge/smoke_$stage.h"
    sha256sum "$src" "$dir/$stage.spv" "rust/bridge/smoke_$stage.h" >>"$out/reports/shaders.sha256"
done
extra=()
if [[ $title == PPSA99033 || $title == PPSA99037 ]]; then
    extra+=(-DBATCH_256)
    for src in rust/shaders/*; do
        file=$(basename "$src")
        name=$(echo "$file" | tr . _)
        glslangValidator -V --target-env vulkan1.0 "$src" -o "$dir/$file.spv"
        spirv-val --target-env vulkan1.0 "$dir/$file.spv"
        glslangValidator -V --target-env vulkan1.0 --vn "$name" "$src" -o "rust/bridge/$name.h"
        sha256sum "$src" "$dir/$file.spv" "rust/bridge/$name.h" >>"$out/reports/shaders.sha256"
    done
    python3 tools/rust_queue.py >"$dir/rust-queue.txt"
else
    cp rust/bridge/queue.txt "$dir/rust-queue.txt"
fi
python3 -B -m unittest discover -s tests -p test_rust_batch.py 2>&1 | tee "$out/logs/collector-tests.log"
cc=(clang++ -std=c++20 -Wall -Wextra -Werror -fno-exceptions -fno-rtti -Iinclude)
"${cc[@]}" rust/tests/batch.cpp "$host/artifacts/libps5vk_probe.a" -o host-batch
./host-batch | tee "$out/logs/host-batch.txt"
"${cc[@]}" "${extra[@]}" -DRUST_BATCH -DCOMPARE_FILL -DHOST_BATCH "-DFILL_REV=\"$rev\"" \
    rust/tests/batch_vulkan.cpp "$host/artifacts/libps5vk_probe.a" -l:libvulkan.so.1 -o "$dir/host-vulkan"
export PYTHONPATH="$PWD/tools"
cd "$dir"
export VK_DRIVER_FILES
VK_DRIVER_FILES=$(find /usr/share/vulkan/icd.d -name 'lvp*.json' -print -quit)
test -f "$VK_DRIVER_FILES"
./host-vulkan | tee "$out/logs/host-vulkan.txt"
if [[ $title == PPSA99033 || $title == PPSA99037 ]]; then grep -Fx "batch pass=256 fail=0 skip=0" "$out/logs/host-vulkan.txt"; fi
for f in *-cpp.*; do cmp "$f" "${f/-cpp./-rust.}"; done
python3 -B - "$title" "$rev" <<'PY' | tee "$out/logs/host-readback.txt"
import sys
from pathlib import Path
from rust_batch import EXTENDED_TITLES, check, expected_data, parse_queue
jobs = parse_queue(Path("rust-queue.txt").read_bytes(), sys.argv[1] in EXTENDED_TITLES)
check(Path("rust-cases.jsonl").read_bytes(), jobs, sys.argv[2])
count = 0
for i, (kind, arg) in enumerate(jobs, 1):
    if kind == "buffer":
        continue
    ext = "words" if kind == "compute" else "rgba"
    reference = expected_data(kind, arg)
    for side in ("cpp", "rust"):
        path = Path(f"case-{i:02}-{side}.{ext}")
        if path.read_bytes() != reference:
            raise SystemExit(f"Unexpected readback {path}")
        count += 1
print(f"{count} readbacks match the Python reference")
PY
sha256sum *-cpp.* *-rust.* *.spv host-vulkan rust-queue.txt rust-cases.jsonl > SHA256SUMS
