# Copyright (C) 2026 Mihawk-99
# SPDX-License-Identifier: GPL-3.0-or-later

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$dev = Split-Path $root
$channel = Select-String -Path "$root/rust/rust-toolchain.toml" -Pattern '^channel = "(.+)"'
$version = $channel.Matches[0].Groups[1].Value
$image = "ps5vk-rust:$version"
$mounts = @()
foreach ($repo in 'PS5_Vulkan','PS5_PayloadSDK','PS5_Mesa') {
    $mounts += @('-v', "${dev}/${repo}:/work/${repo}:ro")
}
git -C $root status -sb
git -C $root remote -v
git -C $root rev-parse HEAD
if ($LASTEXITCODE) { throw 'Missing Vulkan revision' }
git -C "$dev/PS5_Mesa" cat-file -e '1ba9874f478657ccf6da72ce55f0260164cc0bd0^{commit}'
if ($LASTEXITCODE) { throw 'Missing Mesa revision' }
git -C "$dev/PS5_PayloadSDK" cat-file -e 'b83202be73e930050e00de0f1b4d9ec46c0391bf^{commit}'
if ($LASTEXITCODE) { throw 'Missing C SDK revision' }
$tag = git -C "$dev/PS5_PayloadSDK" rev-parse 'v1.1.0^{commit}'
if ($tag -ne 'f101d686e18417554811b959aff7bc8c032ef11f') { throw 'Unexpected Rust SDK revision' }
docker build --build-arg "RUST_VERSION=$version" -t $image "$root/docker/rust-test"
if ($LASTEXITCODE) { throw 'Docker build failed' }
docker run --rm @mounts -v "${dev}/output:/output" $image bash -ec 'bash tools/rust-test.sh host && bash tools/rust-test.sh release'
if ($LASTEXITCODE) { throw 'Rust tests failed' }
