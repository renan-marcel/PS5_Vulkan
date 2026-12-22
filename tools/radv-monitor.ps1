# Copyright (C) 2026 Mihawk-99
# SPDX-License-Identifier: GPL-3.0-or-later

param(
    [string]$ConsoleHost = $env:PS5_HOST,
    [ValidateRange(0,2147483647)][int]$Seconds = 1800
)
$ErrorActionPreference = 'Stop'
$root = Split-Path $PSScriptRoot
$dev = Split-Path $root
$mounts = @()
foreach ($repo in 'PS5_Vulkan','PS5_PayloadSDK','PS5_Mesa') {
    $mounts += @('-v', "${dev}/${repo}:/work/${repo}:ro")
}
$oldHost = $env:PS5_HOST
try {
    if ($ConsoleHost) { $env:PS5_HOST = $ConsoleHost }
    docker run --rm @mounts -v "${dev}/output:/output" -w /work/PS5_Vulkan `
        -e PS5_HOST -e FTP_PORT -e KLOG_PORT -e PS5_FTP_USER -e PS5_FTP_PASSWORD `
        -e GIT_CONFIG_COUNT=1 -e GIT_CONFIG_KEY_0=safe.directory -e GIT_CONFIG_VALUE_0=/work/PS5_Vulkan `
        ps5vk-rust:1.91.1 python3 -B tools/radv_monitor.py --output /output/vulkan-rust --seconds $Seconds
    if ($LASTEXITCODE) { throw 'RADV monitor failed' }
} finally {
    $env:PS5_HOST = $oldHost
}
