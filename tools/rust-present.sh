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
# With the library from rust-vulkan.sh, the title makes every Vulkan call in Rust.
engine=${6:-}
name=host-present${engine:+-rust}
flags=()
limit=45
case "$scene" in
    scene) ;;
    stress) flags+=(-DGRAPHICS_STRESS); limit=615 ;;
    *) exit 2 ;;
esac
dir=$out/reports/$name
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
flags+=(-DHOST_PRESENT "-DPRESENT_TITLE=\"$title\"" "-DFILL_REV=\"$rev\"")
if [[ -n $engine ]]; then
    "${cc[@]}" "${flags[@]}" -Isrc -Dvk_icdGetInstanceProcAddr=vkGetInstanceProcAddr \
        rust/samples/present-rust/main.cpp "$engine" -l:libvulkan.so.1 -o "$dir/host-vulkan"
else
    "${cc[@]}" rust/tests/present.cpp "$host/artifacts/libps5vk_probe.a" -o "$dir/mock"
    "${cc[@]}" rust/tests/fps.cpp -o "$dir/fps"
    "$dir/fps" | tee "$out/logs/host-fps.txt"
    "$dir/mock" | tee "$out/logs/host-present-mock.txt"
    "${cc[@]}" -DRUST_PRESENT "${flags[@]}" \
        rust/tests/batch_vulkan.cpp "$host/artifacts/libps5vk_probe.a" -l:libvulkan.so.1 -o "$dir/host-vulkan"
fi
export VK_DRIVER_FILES
VK_DRIVER_FILES=$(find /usr/share/vulkan/icd.d -name 'lvp*.json' -print -quit)
test -f "$VK_DRIVER_FILES"
cd "$dir"
log=$out/logs/$name.txt
timeout "$limit" ./host-vulkan | tee "$log"
grep -F 'presentation verified=600 samples=1800 replacements=1' "$log"
grep -E '^fps pass=0 frames=600 average=[0-9.]+ worst=[0-9.]+$' "$log"
grep -E '^overlay pass=0 .* match=1$' "$log"
if [[ -n $engine ]]; then grep -Fx 'engine=rust' "$log"; fi
if [[ $scene == stress ]]; then
    test "$(grep -c '^overlay pass=[0-4] .* match=1$' "$log")" -eq 5
    grep -F 'presentation verified=3000 samples=9000 replacements=5' "$log"
    python3 "$tools/rust_graphics.py" "$log" --csv graphics.csv >graphics.json
fi
sha256sum *.spv host-vulkan > SHA256SUMS
if [[ -z $engine ]]; then sha256sum mock fps >> SHA256SUMS; fi
