#!/usr/bin/env bash
# Copyright (C) 2026 Mihawk-99
# SPDX-License-Identifier: GPL-3.0-or-later
# Export the tracked consumer and build it without access to checkout-relative inputs.
set -euo pipefail
cd "$(dirname "$0")/.."
out=$(realpath -m "${1:?new output directory}")
headers=$(realpath "${2:?Vulkan include directory}")
mkdir -p "$out"
mkdir "$out/source"
git archive HEAD LICENSE NOTICE.md rust/{Cargo.toml,Cargo.lock,probe,ps5-vulkan-sys,template,rust-toolchain.toml} \
    rust/bridge/{fill.h,fill.hpp,control.hpp,radv-init.hpp,rust-query.hpp,rust-query.patch} \
    rust/tests/batch_vulkan.cpp | tar -xC "$out/source"
git rev-parse HEAD >"$out/source/REVISION"
cd "$out/source"
git apply --include=rust/bridge/radv-init.hpp rust/bridge/rust-query.patch
mv rust/tests/batch_vulkan.cpp rust/template/main.cpp
tar --sort=name --mtime=@0 --owner=0 --group=0 --numeric-owner --mode='u=rwX,go=rX' -cf - \
    LICENSE NOTICE.md REVISION rust | gzip -n >"$out/consumer.tar.gz"
export VK_DRIVER_FILES
VK_DRIVER_FILES=$(find /usr/share/vulkan/icd.d -name 'lvp*.json' -print -quit)
test -f "$VK_DRIVER_FILES"
bash rust/template/build.sh "$out/build" "$headers"
