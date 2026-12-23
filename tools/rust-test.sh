#!/usr/bin/env bash
# Copyright (C) 2026 Mihawk-99
# SPDX-License-Identifier: GPL-3.0-or-later

set -euo pipefail
cd "$(dirname "$0")/../rust"
variant=${1:-host}
case $variant in host|release) ;; *) exit 2 ;; esac
target=x86_64-unknown-freebsd
sdk=b83202be73e930050e00de0f1b4d9ec46c0391bf
mesa=1ba9874f478657ccf6da72ce55f0260164cc0bd0
rust_sdk=f101d686e18417554811b959aff7bc8c032ef11f
export GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=safe.directory GIT_CONFIG_VALUE_0=/work/PS5_Vulkan
rev=$(git rev-parse HEAD)
sha=${rev:0:7}
verify() {
    if [[ ${GITHUB_ACTIONS:-} != true ]]; then
        git -C ../../PS5_PayloadSDK -c safe.directory=/work/PS5_PayloadSDK cat-file -e "$sdk^{commit}"
        test "$(git -C ../../PS5_PayloadSDK -c safe.directory=/work/PS5_PayloadSDK rev-parse 'v1.1.0^{commit}')" = "$rust_sdk"
        git -C ../../PS5_Mesa -c safe.directory=/work/PS5_Mesa cat-file -e "$mesa^{commit}"
    fi
}
verify
base=${OUTPUT_ROOT:-/output/vulkan-rust}
out=$base/$sha/native/$variant/$(date -u +%Y%m%d-%H%M%S)
mkdir -p "$(dirname "$out")"
# Parallel backend builds can start within the same UTC second.
if ! mkdir "$out" 2>/dev/null; then
    out=$(mktemp -d "$out.XXXXXX")
fi
mkdir "$out"/{artifacts,logs,reports}
export CARGO_TARGET_DIR=$out/cargo-target
a=$out/artifacts
log=$out/logs
manifest=$out/reports/manifest.txt
echo "$out"
{
    echo "Vulkan=$rev Mesa=$mesa C=$sdk RustSDK=$rust_sdk (reference only) variant=$variant"
    git status --short --untracked-files=normal -- . ../tools/rust-test.sh
    sha256sum Cargo.* rust-toolchain.toml {probe,ps5-vulkan-sys}/{Cargo.toml,src/*.rs} tests/*.{c,cpp} bridge/*.{h,hpp} ../tools/rust-test.sh
    for tool in rustc cargo clang llvm-nm meson ninja; do
        "$tool" --version || echo "$tool unavailable"
    done
    rustc -Vv
} >"$manifest"
start=$SECONDS
finish() {
    rc=$?
    echo "exit=$rc duration=$((SECONDS-start))s stage=$stage" >>"$manifest"
    (cd "$out" && find artifacts -type f -print0 | sort -z | xargs -0 -r sha256sum >SHA256SUMS)
    cat "$out/SHA256SUMS" >>"$manifest"
    if ((rc)); then echo "Falha $stage" >&2; fi
}
stage=setup
trap finish EXIT
run() {
    stage=$1
    shift
    local begin=$EPOCHREALTIME status=0
    printf '%s %s ' "$stage" "$begin" >>"$manifest"
    printf '%q ' "$@" >>"$manifest"
    "$@" >"$log/$stage" 2>&1 || status=$?
    local end=$EPOCHREALTIME
    echo "exit=$status end=$end duration=$(awk -v s="$begin" -v e="$end" 'BEGIN {printf "%.6f",e-s}')s" >>"$manifest"
    if ((status)) && [[ $stage != missing && $stage != WRONG && $stage != DUPLICATE ]]; then tail -20 "$log/$stage" >&2; fi
    return "$status"
}
report() {
    {
        echo "VKR-$1 OK | native/$variant | $2"
        echo "C/input -> expected: $3"
        echo "Observed ($4):"
        tail -12 "$log/$4"
        echo "No resources retained except build outputs. PS5 excluded."
        cat "$manifest"
        (cd "$out" && sha256sum artifacts/*)
    } >"$out/reports/VKR-$1.txt"
}
inspect() {
    llvm-readelf -h "$a/libps5vk_probe.a" >"$log/headers" || return 1
    awk '/OS\/ABI:/{n++; if (!/FreeBSD/) bad++} /Machine:/{if (/X86-64/) m++}
        END{print n,"FreeBSD headers,",m,"x86-64"; exit (!n || bad || n!=m)}' "$log/headers" || return 1
    llvm-nm -g "$a/libps5vk_probe.a" >"$log/symbols" || return 1
    for name in ps5vk_rust_probe ps5vk_rust_callback ps5vk_layout ps5vk_properties ps5vk_families ps5vk_fill ps5vk_compare ps5vk_queue ps5vk_queue256 ps5vk_image ps5vk_present; do
        grep -xE "[0-9a-f]+ T $name" "$log/symbols" || return 1
    done
    ! grep -E ' (main|puts|printf|malloc|free|pthread_.*|__libc_.*|.*GLIBC_.*)$' "$log/symbols"
}
if [[ $variant == release ]]; then
    run target rustup target list --installed
    grep -Fx "$target" "$log/target"
    verify
    run cross cargo build --release --target "$target" -p ps5vk-probe --locked
    cp "$CARGO_TARGET_DIR/$target/release/libps5vk_probe.a" "$a/"
    run inspect inspect
    report 003 target "no C execution -> FreeBSD x86-64, eleven exports, no host imports" inspect
    exit 0
fi
run lock cargo metadata --locked --format-version 1
cp Cargo.lock "$a/"
report 001 host "workspace -> locked resolution" lock
run fmt cargo fmt --all -- --check
run clippy cargo clippy --workspace --locked -- -D warnings
verify
run unit cargo test --workspace --locked
report 002 host "41, UINT32_MAX -> 42, 0" unit
verify
run build cargo build --release --locked
cp "$CARGO_TARGET_DIR/release/libps5vk_probe.a" "$a/"
cc=(clang -std=c11 -Wall -Wextra -Werror tests/host_roundtrip.c)
run link "${cc[@]}" "$a/libps5vk_probe.a" -Wl,-Map="$log/link.map" -o "$a/roundtrip"
run roundtrip "$a/roundtrip"
run cpp-link clang++ -std=c++20 -Wall -Wextra -Werror -fno-exceptions -fno-rtti \
    tests/host_title.cpp "$a/libps5vk_probe.a" -o "$a/host_title"
run cpp-roundtrip "$a/host_title" "$log/rust-probe.txt"
report 004 host "C probe(41), probe(UINT32_MAX) -> 42, 0" roundtrip
report 005 host "C callback(17) -> once, 0xa55a0011" roundtrip
if run missing "${cc[@]}" -DMISSING tests/fault.c -o "$log/missing-bin"; then exit 1; fi
grep -q 'undefined reference.*ps5vk_rust_probe' "$log/missing"
negative() {
    run "link-$1" "${cc[@]}" "-D$1" tests/fault.c -o "$log/$1-bin"
    if run "$1" "$log/$1-bin"; then exit 1; else test "$?" = "$2"; fi
    grep -Fx "$3" "$log/$1"
}
negative WRONG 1 probe-return
negative DUPLICATE 2 callback-count
stage=complete
echo 'Expected failures confirmed: missing/link WRONG/probe-return DUPLICATE/callback-count' >>"$manifest"
