#!/usr/bin/env bash
# Copyright (C) 2026 Mihawk-99
# SPDX-License-Identifier: GPL-3.0-or-later
# Native CI has no sibling SDK checkout or previously installed PSBC headers.
set -euo pipefail
sdk=$(sed -n 's/^sdk_revision=//p' tools/setup-native-dependencies.sh)
[[ $sdk =~ ^[0-9a-f]{40}$ ]]
fork="$RUNNER_TEMP/PS5_PayloadSDK"
git init -q "$fork"
git -C "$fork" fetch --depth=1 https://github.com/renan-marcel/PS5_PayloadSDK.git "$sdk"
echo "PS5_PAYLOAD_SDK_FORK=$fork" >>"$GITHUB_ENV"

# The format audit reads only the compiler interface. Reconstruct that file
# from the upstream revision and SDK patch pinned by ps5-opengl.
include=$PWD/.deps/native/psbc/include
mkdir -p "$include"
cd "$(mktemp -d)"
mkdir -p libpsbc
wget -q https://raw.githubusercontent.com/PS4-OpenGNM/opengnm-psbc/a92a1228ea3a64e4be9f0e61c2a65a5aa7ffed92/libpsbc/psbc_compile.h -O libpsbc/psbc_compile.h
wget -q https://raw.githubusercontent.com/BlackBearRevived/ps5-opengl/490f369db7e04528eb41c4b4dc0ff0ab523cc3d4/toolchain/opengnm-psbc-ps5.patch -O sdk.patch
sha256sum -c <<'SUMS'
85b5b2cf3367318539e09f85ff0c64141b66642dfcf3d74be9f36a528bd16565  libpsbc/psbc_compile.h
790d9e2e3e1dc36cc15177c2ad0de38f080f2e6dab32a78844b6d679ea583aa2  sdk.patch
SUMS
git apply --include=libpsbc/psbc_compile.h sdk.patch
echo 'b1194d8fb20fd103fefc57ada6c69990676b949fecbab34742d87c60716e4644  libpsbc/psbc_compile.h' | sha256sum -c
cp libpsbc/psbc_compile.h "$include/"
