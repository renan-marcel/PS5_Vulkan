#!/usr/bin/env bash
# Copyright (C) 2026 Mihawk-99
# SPDX-License-Identifier: GPL-3.0-or-later
set -euo pipefail
tools=$(cd "$(dirname "$0")" && pwd)
out=$1
host=$2
rev=$3
title=$4
scene=${5:-scene}
flags=()
limit=45
case "$scene" in
    scene) ;;
    stress) flags+=(-DGRAPHICS_STRESS); limit=495 ;;
    *) exit 2 ;;
esac
dir=$out/reports/host-present
mkdir "$dir"
glslangValidator --version >"$out/reports/glslang.txt"
for stage in vert frag; do
    src=rust/samples/present/$scene.$stage
    glslangValidator -V --target-env vulkan1.0 "$src" -o "$dir/$stage.spv"
    spirv-val --target-env vulkan1.0 "$dir/$stage.spv"
    glslangValidator -V --target-env vulkan1.0 --vn "scene_$stage" "$src" -o "rust/bridge/scene_$stage.h"
    sha256sum "$src" "$dir/$stage.spv" "rust/bridge/scene_$stage.h" >>"$out/reports/shaders.sha256"
done
cc=(clang++ -std=c++20 -O2 -Wall -Wextra -Werror -fno-exceptions -fno-rtti -Iinclude)
"${cc[@]}" rust/tests/present.cpp "$host/artifacts/libps5vk_probe.a" -o "$dir/mock"
"$dir/mock" | tee "$out/logs/host-present-mock.txt"
"${cc[@]}" -DRUST_PRESENT -DHOST_PRESENT "${flags[@]}" "-DPRESENT_TITLE=\"$title\"" "-DFILL_REV=\"$rev\"" \
    rust/tests/batch_vulkan.cpp "$host/artifacts/libps5vk_probe.a" -l:libvulkan.so.1 -o "$dir/host-vulkan"
export VK_DRIVER_FILES
VK_DRIVER_FILES=$(find /usr/share/vulkan/icd.d -name 'lvp*.json' -print -quit)
test -f "$VK_DRIVER_FILES"
cd "$dir"
timeout "$limit" ./host-vulkan | tee "$out/logs/host-present.txt"
grep -F 'presentation verified=600 samples=1800 replacements=1' "$out/logs/host-present.txt"
if [[ $scene == stress ]]; then
    grep -F 'presentation verified=2400 samples=7200 replacements=4' "$out/logs/host-present.txt"
    python3 "$tools/rust_graphics.py" "$out/logs/host-present.txt" --csv graphics.csv >graphics.json
fi
sha256sum *.spv mock host-vulkan > SHA256SUMS
