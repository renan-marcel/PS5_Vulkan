#!/usr/bin/env bash
# Copyright (C) 2026 Mihawk-99
# SPDX-License-Identifier: GPL-3.0-or-later
# Isolated C++ + Rust startup test with RADV or ps5vk.
set -euo pipefail
cd "$(dirname "$0")/.."
export PS5_PAYLOAD_SDK_FORK=/work/PS5_PayloadSDK PS5_MESA_FORK=/work/PS5_Mesa
export GIT_CONFIG_COUNT=3
for i in 0 1 2; do export "GIT_CONFIG_KEY_$i=safe.directory"; done
export GIT_CONFIG_VALUE_0="$PWD" GIT_CONFIG_VALUE_1="$PS5_PAYLOAD_SDK_FORK" GIT_CONFIG_VALUE_2="$PS5_MESA_FORK"
rev=$(git rev-parse HEAD)
mode=${2:-link}
title_override=${3:-}
backend=radv
candidate=false
graphics=scene
engine=cpp
case "$mode" in
    radv-present-rust | ps5vk-present-rust | radv-stress-rust | ps5vk-stress-rust)
        engine=rust
        mode=${mode%-rust}
        if [[ $mode == ps5vk-present ]]; then mode=ps5vk-present-4k; fi
        ;;
esac
case "$mode" in
    ps5vk-stress) graphics=stress; candidate=true; backend=ps5vk; title=PPSA99044; mode=present ;;
    radv-stress) graphics=stress; candidate=true; title=PPSA99042; mode=present ;;
    ps5vk-present-4k) candidate=true; backend=ps5vk; title=PPSA99044; mode=present ;;
    radv-present) candidate=true; title=PPSA99042; mode=present ;;
    ps5vk-present) candidate=true; backend=ps5vk; title=PPSA99043; mode=present ;;
    radv-reference) candidate=true; title=PPSA99040; mode=batch ;;
    ps5vk-reference) candidate=true; backend=ps5vk; title=PPSA99041; mode=batch ;;
    radv-extensions) title=PPSA99038; mode=query ;;
    ps5vk-extensions) backend=ps5vk; title=PPSA99039; mode=query ;;
    ps5vk-batch256) backend=ps5vk; title=PPSA99037; mode=batch ;;
    ps5vk-fill) backend=ps5vk; title=PPSA99036; mode=fill ;;
    link) title=PPSA99027 ;;
    init) title=PPSA99028 ;;
    query) title=PPSA99029 ;;
    fill) title=PPSA99030 ;;
    compare) title=PPSA99031 ;;
    batch) title=PPSA99032 ;;
    batch256) title=PPSA99033; mode=batch ;;
    present) title=PPSA99034 ;;
    *) echo "Expected radv-present-rust, ps5vk-present-rust, radv-stress-rust, ps5vk-stress-rust, ps5vk-stress, radv-stress, radv-present, ps5vk-present, ps5vk-present-4k, radv-reference, ps5vk-reference, radv-extensions, ps5vk-extensions, ps5vk-batch256, ps5vk-fill, link, init, query, fill, compare, batch, batch256 or present" >&2; exit 2 ;;
esac
if [[ -n $title_override ]]; then
    [[ $title == PPSA99034 && $title_override == PPSA99035 ]] || {
        echo 'A title override is supported only for the isolated PPSA99035 presentation build' >&2
        exit 2
    }
    title=$title_override
fi
sdk_rev=6283b8bdb73b3c3ba10a923955ea14b83b93235e
mesa_rev=1ba9874f478657ccf6da72ce55f0260164cc0bd0
rust_rev=6283b8bdb73b3c3ba10a923955ea14b83b93235e
git -C "$PS5_MESA_FORK" cat-file -e "$mesa_rev^{commit}"
git -C "$PS5_PAYLOAD_SDK_FORK" cat-file -e "$sdk_rev^{commit}"
test "$(git -C "$PS5_PAYLOAD_SDK_FORK" rev-parse 'v1.7.1^{commit}')" = "$rust_rev"
dir=$(realpath "${1:?pass the RADV artifacts directory}")
if [[ $backend == ps5vk ]]; then
    test "$(cat "$dir/.deps/native/ps5-payload-sdk/.ps5-sdk-revision")" = "$sdk_rev"
    archive="$dir/build/driver/ps5/libps5vk.ps5.a"
    runtime="$dir/.deps/native/vulkan-runtime/lib/libvk_runtime.ps5.a"
    compiler_archive="$dir/build/driver/ps5/libpsbc_driver.ps5.a"
    support="$dir/.deps/native/psbc/lib/libpsbc_support.ps5.a"
    resolver=vkGetInstanceProcAddr
    symbols=(ps5vk_CreateInstance ps5vk_CreateDevice ps5vk_CmdFillBuffer)
    variant=ps5vk/$mode
else
    resolver=vk_icdGetInstanceProcAddr
    symbols=(radv_CreateInstance radv_CreateDevice radv_CmdDraw)
    variant=radv/debug
    archive="$dir/libvulkan_radeon.ps5.a"
    provenance="$dir/PROVENANCE.txt"
    grep -Fx "revision: $mesa_rev" "$provenance"
    grep -Fx "sdk: $sdk_rev" "$provenance"
    grep -Fx "assertions: on" "$provenance"
    grep -Fx "archive sha256: $(sha256sum "$archive" | cut -d' ' -f1)" "$provenance"
fi

out=/output/vulkan-rust/${rev:0:7}/$variant/$(date -u +%Y%m%d-%H%M%S)
echo "$out"
mkdir -p "$(dirname "$out")"
# Parallel backend builds can start within the same UTC second.
if ! mkdir "$out" 2>/dev/null; then
    out=$(mktemp -d "$out.XXXXXX")
fi
mkdir "$out"/{logs,artifacts,reports}
logs=$out/logs
manifest=$out/reports/manifest.txt
if [[ $backend == ps5vk ]]; then
    sha256sum "$archive" "$runtime" "$compiler_archive" "$support" >"$out/reports/driver.sha256"
else
    cp "$provenance" "$out/reports/"
fi
exec > >(tee "$logs/build.log") 2>&1
start=$SECONDS
trap 'echo "exit=$? duration=$((SECONDS-start))s" >>"$manifest"' EXIT
{
    echo "Vulkan=$rev Mesa=$mesa_rev C=$sdk_rev RustSDK=$rust_rev (reference) driver=$variant Rust=release title=$title engine=$engine"
    rustc -Vv; cargo -V; clang --version; llvm-nm --version; meson --version; ninja --version
} >"$manifest"
run() {
    local begin=$EPOCHREALTIME status=0
    printf '%q ' "$@" >>"$manifest"
    "$@" || status=$?
    echo "exit=$status duration=$(awk -v s="$begin" -v e="$EPOCHREALTIME" 'BEGIN{print e-s}')s" >>"$manifest"
    return "$status"
}
git diff --exit-code HEAD -- rust tools/rust-test.sh tools/rust-radv.sh tools/rust-vulkan.sh tools/rust-present.sh
rustc -V | grep -F 'rustc 1.91.1 '
clang --version | grep 'version 19'
llvm-nm --version | grep 'version 19'
run bash tools/rust-test.sh host | tee "$logs/host.log"
host=$(head -1 "$logs/host.log")
run bash tools/rust-test.sh release | tee "$logs/release.log"
release=$(head -1 "$logs/release.log")
(cd "$release" && sha256sum -c SHA256SUMS)
rust_app=
if [[ $engine == rust ]]; then
    run bash tools/rust-vulkan.sh host "$out/vulkan-host" >"$logs/vulkan-host.log" 2>&1
    run bash tools/rust-vulkan.sh release "$out/vulkan-release" >"$logs/vulkan-release.log" 2>&1
    rust_app=$out/vulkan-host/libps5vk_present_rust.a
fi
if $candidate; then
    mkdir "$out/headers"
    run git -C "$PS5_MESA_FORK" archive "$mesa_rev" include/vulkan include/vk_video | tar -xC "$out/headers"
    run bash tools/rust-consumer.sh "$out/consumer" "$out/headers/include"
fi
work=$(mktemp -d)
git archive HEAD | tar -xC "$work"
cd "$work"
# Only the exported Rust title uses the SDK paired with the RADV archive.
# Leave the native checkout and the fork's independent default untouched.
run sed -i "s/^sdk_revision=.*/sdk_revision=$sdk_rev/" tools/setup-native-dependencies.sh
run git apply rust/bridge/title.patch
run git apply rust/bridge/radv-link.patch
if [[ $mode != link ]]; then
    run git -C "$PS5_MESA_FORK" archive "$mesa_rev" include/vulkan include/vk_video | tar -x
    run clang++ -std=c++20 -Wall -Wextra -Werror -fno-exceptions -fno-rtti -Iinclude \
        rust/tests/radv_init.cpp -o host-init
    run ./host-init | tee "$logs/host-init.txt"
    if [[ $mode == query || $mode == fill || $mode == compare || $mode == batch || $mode == present ]]; then
        run clang++ -std=c++20 -O2 -Wall -Wextra -Werror -fno-exceptions -fno-rtti -Iinclude \
            rust/tests/rust_query.cpp "$host/artifacts/libps5vk_probe.a" -o host-query
        run ./host-query | tee "$logs/host-query.txt"
    fi
fi
if [[ $engine == rust ]]; then
    cp "$out/vulkan-release/libps5vk_present_rust.a" rust/libps5vk_probe.a
elif $candidate; then
    cp "$out/consumer/build/ps5/libvkr_reference.a" rust/libps5vk_probe.a
else
    cp "$release/artifacts/libps5vk_probe.a" rust/
fi
export PATH=/usr/lib/llvm-19/bin:/usr/bin:/bin
run make doctor
run make deps
test "$(cat .deps/native/ps5-payload-sdk/.ps5-sdk-revision)" = "$sdk_rev"
run make 'APP_STATIC_ARCHIVES=.deps/native/ps5-payload-sdk/target/lib/libps5platform.a rust/libps5vk_probe.a'

# The ordinary link is a negative control. No Vulkan calls from the application.
llvm-nm --defined-only build/llvm-pie.elf >"$logs/before.nm"
llvm-nm --undefined-only build/obj/src_*.o >"$logs/application.nm"
if grep -E ' (vk[A-Z]|vk_icd|radv_)' "$logs/application.nm" "$logs/before.nm"; then
    echo 'Unexpected Vulkan reference before driver link' >&2
    exit 1
fi
sdk=$PWD/.deps/native/ps5-payload-sdk
if [[ $mode != link ]]; then
    # Only the isolated main changes after the negative control link.
    run git apply rust/bridge/radv-init.patch
    if [[ $mode == query || $mode == fill || $mode == compare || $mode == batch || $mode == present ]]; then
        run git apply rust/bridge/rust-query.patch
        run clang++ -std=c++20 -Wall -Wextra -Werror -fno-exceptions -fno-rtti -Iinclude \
            rust/tests/radv_init.cpp "$host/artifacts/libps5vk_probe.a" -o host-integrated
        run ./host-integrated | tee "$logs/host-integrated.txt"
    fi
    extra=()
    if [[ $title == PPSA99038 || $title == PPSA99039 ]]; then
        product=PS5VKRUST0000013
        if [[ $backend == ps5vk ]]; then product=PS5VKRUST0000014; fi
        extra+=("-DEXTENSION_REV=\"$rev\"" "-DEXTENSION_TITLE=\"$title\"")
        run sed -i "s/99029/${title#PPSA}/g;s/PS5VKRUST0000004/$product/g;s/Rust Query/Rust $backend Extensions/g" sce_sys/param.json
        run sed -i "s/vk_icdGetInstanceProcAddr/$resolver/g;s/RADV  VULKAN/${backend^^}  VULKAN/" src/main.cpp
    fi
    if [[ $mode == fill || $mode == compare || $mode == batch || $mode == present ]]; then
        run clang++ -std=c++20 -Wall -Wextra -Werror -fno-exceptions -fno-rtti \
            rust/tests/fill.cpp "$host/artifacts/libps5vk_probe.a" -o host-fill
        run ./host-fill | tee "$logs/host-fill.txt"
        run python3 -m unittest discover -s tests -p test_radv_monitor.py 2>&1 | tee "$logs/monitor.txt"
        extra+=("-DFILL_REV=\"$rev\"")
        if [[ $backend == ps5vk && $mode == fill ]]; then
            run sed -i "s/99029/${title#PPSA}/g;s/PS5VKRUST0000004/PS5VKRUST0000011/g;s/Rust Query/Rust ps5vk Fill/g" sce_sys/param.json
            run sed -i "s/vk_icdGetInstanceProcAddr/$resolver/g;s/RADV  VULKAN/PS5VK VULKAN/;s/RUST VULKAN OK/RUST FILL OK/" src/main.cpp
            run sed -i "s/PPSA99030/$title/g" rust/bridge/fill.hpp
        elif [[ $mode == present ]]; then
            extra+=(-DRUST_PRESENT "-DPRESENT_TITLE=\"$title\"")
            if [[ $graphics == stress ]]; then extra+=(-DGRAPHICS_STRESS); fi
            run bash tools/rust-present.sh "$out" "$host" "$rev" "$title" "$graphics" "$rust_app"
            product_code=PS5VKRUST0000009
            if [[ $title == PPSA99035 ]]; then product_code=PS5VKRUST0000010; fi
            label="Rust Present"
            if $candidate; then
                product_code=PS5VKRUST0000017
                if [[ $backend == ps5vk ]]; then product_code=PS5VKRUST0000018; fi
                label="Rust $backend Present"
                if [[ $title == PPSA99044 ]]; then
                    extra+=(-DPS5VK_PRESENT_4K)
                    product_code=PS5VKRUST0000019
                    label="Rust ps5vk Present 4K"
                fi
            fi
            run sed -i "s/99029/${title#PPSA}/g;s/PS5VKRUST0000004/$product_code/g;s/Rust Query/$label/g" sce_sys/param.json
            if [[ $engine == rust ]]; then
                run cp rust/samples/present-rust/main.cpp src/main.cpp
            else
                run cp rust/samples/present/main.cpp src/main.cpp
            fi
            run sed -i "s/vk_icdGetInstanceProcAddr/$resolver/g" src/main.cpp
        elif [[ $mode == batch ]]; then
            extra+=(-DCOMPARE_FILL -DRUST_BATCH)
            if $candidate; then
                extra+=(-DVKR_REFERENCE -I"$out/consumer/source/rust/template")
            fi
            if [[ $backend == ps5vk ]] || $candidate; then
                run sed -i "s/PPSA99033/$title/g" rust/bridge/runner.hpp
            fi
            run bash tools/rust-batch.sh "$out" "$host" "$rev" "$title"
            if [[ $title != PPSA99032 ]]; then
                extra+=(-DBATCH_256)
                product=PS5VKRUST0000008
                label="Rust Runner 256"
                if [[ $backend == ps5vk ]]; then
                    product=PS5VKRUST0000012
                    label="Rust ps5vk Runner"
                fi
                if $candidate; then
                    product=PS5VKRUST0000015
                    if [[ $backend == ps5vk ]]; then product=PS5VKRUST0000016; fi
                    label="Rust $backend Reference"
                fi
                run sed -i "s/99029/${title#PPSA}/g;s/PS5VKRUST0000004/$product/g;s/Rust Query/$label/g" sce_sys/param.json
            else
                run sed -i 's/99029/99032/g;s/PS5VKRUST0000004/PS5VKRUST0000007/g;s/Rust Query/Rust Runner/g' sce_sys/param.json
            fi
            run git apply rust/bridge/batch.patch
            if [[ $backend == ps5vk ]]; then
                run sed -i "s/vk_icdGetInstanceProcAddr/$resolver/g;s/RADV  VULKAN/PS5VK VULKAN/" src/main.cpp
                run awk '$1 == "buffer"' "$out/reports/host-batch/rust-queue.txt" >"$out/reports/buffers.txt"
                test "$(wc -l <"$out/reports/buffers.txt")" -eq 64
            fi
            if [[ $title != PPSA99032 ]]; then
                run sed -i 's/RUST VULKAN RUNNER/RUST VULKAN 256/' src/main.cpp
            fi
        elif [[ $mode == compare ]]; then
            extra+=(-DCOMPARE_FILL)
            run sed -i 's/99029/99031/g;s/PS5VKRUST0000004/PS5VKRUST0000006/g;s/Rust Query/Rust Compare/g' sce_sys/param.json
            run sed -i 's/RUST VULKAN OK/RUST MATCH OK/' src/main.cpp
        else
            run sed -i 's/99029/99030/g;s/PS5VKRUST0000004/PS5VKRUST0000005/g;s/Rust Query/Rust Fill/g' sce_sys/param.json
            run sed -i 's/RUST VULKAN OK/RUST FILL OK/' src/main.cpp
        fi
    fi
    run env PS5_PAYLOAD_SDK="$sdk" sh tooling/prospero-clang18 -std=c++20 -O2 -Wall -Wextra \
        -ffunction-sections -fdata-sections -fno-exceptions -fno-rtti -Iinclude \
        "${extra[@]}" -c src/main.cpp -o build/obj/src_main.cpp.o
    llvm-nm --undefined-only build/obj/src_main.cpp.o >"$logs/init.nm"
    grep " U ${resolver}$" "$logs/init.nm"
    run cp -r dist/PPSA99027 "dist/$title"
    if [[ $mode == batch ]]; then
        queue="$out/reports/host-batch/rust-queue.txt"
        if [[ $title == PPSA99037 ]]; then queue="$out/reports/buffers.txt"; fi
        run cp "$queue" "dist/$title/rust-queue.txt"
    fi
    run cp sce_sys/param.json "dist/$title/sce_sys/"
fi
stub() {
    PS5_PAYLOAD_SDK="$sdk" sh tooling/prospero-clang18 -std=c11 -O2 -fPIC \
        -c "vendor/ps5/sdk/stubs/${2}_canary_link_stub.c" -o "build/$1.o"
    "$sdk/bin/prospero-lld" --shared -soname "$1.prx" -o "build/$1.so" "build/$1.o"
}
stub libSceAgc agc
stub libSceAgcDriver agc_driver
if [[ $backend == ps5vk ]]; then
    source tools/psbc-link.sh
    psbc_link_recipe "$dir" "$sdk"
    radv_linker_script=("${psbc_linker_script[@]}")
    radv_link_flags=(--no-dynamic-linker -z nodynamic-undefined-weak)
    radv_link_inputs=(--whole-archive "$archive" "$runtime" --no-whole-archive
        -L "$sdk/target/lib" --start-group "$compiler_archive" "$support"
        "$sdk/target/lib/libps5platform.a" "${psbc_runtime_archives[@]}" --end-group)
else
    source tools/radv-link.sh
    radv_link_recipe "$PWD" "$sdk" "$archive"
fi
run "$sdk/bin/prospero-lld" "${radv_linker_script[@]}" --eh-frame-hdr "${radv_link_flags[@]}" \
    --version-script tooling/native/app-symbols.map --exclude-libs=ALL -L build/obj \
    -Map="$logs/link.map" -e _start -o build/rust-radv.elf \
    build/obj/app_crt.o build/obj/app_cpp_runtime.o build/obj/src_*.o \
    build/libSceAgc.so build/libSceAgcDriver.so rust/libps5vk_probe.a \
    "${radv_link_inputs[@]}" --as-needed "$sdk"/target/lib/*.so
llvm-nm --defined-only build/rust-radv.elf >"$logs/after.nm"
if [[ $engine == rust ]]; then
    # The C++ side only hands over the entry point.
    grep ' U ps5vk_rust_app$' "$logs/init.nm"
    grep -E ' [tT] ps5vk_rust_app$' "$logs/after.nm" | tee -a "$out/reports/exports.txt"
    if grep -E ' (vk[A-Z]|vk_)' "$logs/init.nm" | grep -v " U ${resolver}$"; then
        echo 'Unexpected Vulkan reference in the C++ title' >&2
        exit 1
    fi
elif [[ $mode == query || $mode == fill || $mode == compare || $mode == batch || $mode == present ]]; then
    for symbol in ps5vk_layout ps5vk_properties ps5vk_families; do
        grep " U $symbol$" "$logs/init.nm"
        grep -E " [tT] $symbol$" "$logs/after.nm" | tee -a "$out/reports/exports.txt"
    done
fi
if [[ $engine == cpp ]] && [[ $mode == fill || $mode == compare || $mode == batch || $mode == present ]]; then
    if [[ $mode == batch ]]; then
        queue_symbol=ps5vk_queue
        if [[ $title != PPSA99032 ]]; then queue_symbol=ps5vk_queue256; fi
        for symbol in "$queue_symbol" ps5vk_image; do
            grep " U $symbol$" "$logs/init.nm"
            grep -E " [tT] $symbol$" "$logs/after.nm" | tee -a "$out/reports/exports.txt"
        done
    fi
    if [[ $mode == present ]]; then
        symbol=ps5vk_present
    elif [[ $mode == compare || $mode == batch ]]; then
        symbol=ps5vk_compare
    else
        symbol=ps5vk_fill
    fi
    grep " U $symbol$" "$logs/init.nm"
    grep -E " [tT] $symbol$" "$logs/after.nm" | tee -a "$out/reports/exports.txt"
fi
if $candidate && [[ $mode == batch ]]; then
    grep ' U vkr_reference$' "$logs/init.nm"
    grep -E " [tT] vkr_reference$" "$logs/after.nm" | tee -a "$out/reports/exports.txt"
fi
for symbol in ps5vk_rust_probe ps5vk_rust_callback probe_increment "$resolver" "${symbols[@]}"; do
    grep -E " [tT] $symbol$" "$logs/after.nm" | tee -a "$out/reports/exports.txt"
done
tool=build/host/ps5-native-tool
run "$tool" link --in build/rust-radv.elf --out build/rust-radv-eboot.elf \
    --stub-dir "$sdk/target/lib" --stub build/libSceAgc.so --stub build/libSceAgcDriver.so \
    --module-sdk 0x02000009 --companion-sdk 0x08050001 --file-name eboot.elf
run "$tool" self --sign --in build/rust-radv-eboot.elf --out build/rust-radv.bin --magic 0x1D3D154F
cp build/rust-radv.bin "dist/$title/eboot.bin"
run make inspect INSPECT_FILE="dist/$title/eboot.bin"
cp -r "dist/$title" build/rust-radv.elf rust/libps5vk_probe.a "$out/artifacts/"
cd "$out"
find artifacts -type f -print0 | sort -z | xargs -0 sha256sum > SHA256SUMS
sha256sum -c --quiet SHA256SUMS
cat SHA256SUMS >>"$manifest"
sha256sum "artifacts/$title/eboot.bin"
