# Copyright (C) 2026 Mihawk-99
# SPDX-License-Identifier: GPL-3.0-or-later
param([Parameter(Mandatory)][string]$RadvArtifacts, [switch]$InitializeVulkan, [switch]$RustQuery, [switch]$RustFill, [switch]$RustCompare, [switch]$RustBatch, [switch]$RustBatch256, [switch]$RustPresent, [ValidatePattern('^PPSA[0-9]{5}$')][string]$TitleId)

$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$dev = Split-Path $root
$archiveDir = (Resolve-Path -LiteralPath $RadvArtifacts).Path
$channel = Select-String -Path "$root/rust/rust-toolchain.toml" -Pattern '^channel = "(.+)"'
$version = $channel.Matches[0].Groups[1].Value
$image = "ps5vk-rust-radv:$version"
$mounts = @()
foreach ($repo in 'PS5_Vulkan','PS5_PayloadSDK','PS5_Mesa') {
    $mounts += @('-v', "${dev}/${repo}:/work/${repo}:ro")
}
$packages = 'make clang-format-19 clang-tidy-19 lld-19 libclang-rt-19-dev wget unzip pkg-config'
if ($RustBatch -or $RustBatch256 -or $RustPresent) {
    $packages += ' glslang-tools mesa-vulkan-drivers libvulkan1'
    $image = "ps5vk-rust-batch:$version"
}
docker build --build-arg "RUST_VERSION=$version" --build-arg "RADV_PACKAGES=$packages" -t $image "$root/docker/rust-test"
if ($LASTEXITCODE) { throw 'Docker build failed' }
$mode = if ($RustPresent) { 'present' } elseif ($RustBatch256) { 'batch256' } elseif ($RustBatch) { 'batch' } elseif ($RustCompare) { 'compare' } elseif ($RustFill) { 'fill' } elseif ($RustQuery) { 'query' } elseif ($InitializeVulkan) { 'init' } else { 'link' }
docker run --rm @mounts -v "${dev}/output:/output" -v "${archiveDir}:/radv:ro" $image bash tools/rust-radv.sh /radv $mode $TitleId
if ($LASTEXITCODE) { throw 'RADV link test failed' }
