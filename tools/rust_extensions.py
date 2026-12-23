# Copyright (C) 2026 Mihawk-99
# SPDX-License-Identifier: GPL-3.0-or-later
"""Compare the two PS5 extension reports and emit advertised spec revisions."""
import argparse
import csv
import re
from pathlib import Path


def parse(path, title):
    lines = path.read_text(encoding="utf-8").splitlines()
    required = {"end Rust Vulkan ABI and query match=1", "end vkCreateInstance result=0",
                "begin reject VK_PS5VK_missing_probe", "reject result=-7",
                "end vkCreateDevice result=0", "end vkGetDeviceQueue valid=1",
                "end vkDestroyDevice", "end vkDestroyInstance"}
    if not required.issubset(lines) or lines[-1] != "result=OK":
        raise ValueError(f"Incomplete or failed probe in {path}")
    builds = [line.split("=")[1] for line in lines if re.fullmatch(title + r" build=[0-9a-f]{40}", line)]
    if len(builds) != 1:
        raise ValueError(f"Expected one {title} build in {path}")
    entries = {}
    for scope in ("instance", "device"):
        rows = [line.split() for line in lines if line.startswith(f"extension {scope} ")]
        if f"count {scope} result=0 n={len(rows)}" not in lines:
            raise ValueError(f"Invalid {scope} count in {path}")
        for _, _, name, version in rows:
            if (scope, name) in entries or not re.fullmatch(r"VK_\w+", name):
                raise ValueError(f"Invalid extension {name} in {path}")
            entries[scope, name] = int(version)
    surface = ("instance", "VK_KHR_surface") in entries
    display = surface and ("instance", "VK_KHR_display") in entries
    swap = surface and ("device", "VK_KHR_swapchain") in entries
    if (f"enable surface={int(surface)} display={int(display)}" not in lines
            or f"enable swapchain={int(swap)}" not in lines):
        raise ValueError(f"Unexpected WSI selection in {path}")
    return builds[0], entries


def main():
    args = argparse.ArgumentParser(description=__doc__)
    for name in ("radv", "ps5vk", "output"):
        args.add_argument(name, type=Path)
    paths = args.parse_args()
    rev, radv = parse(paths.radv, "PPSA99038")
    other, ps5vk = parse(paths.ps5vk, "PPSA99039")
    if rev != other:
        raise ValueError("Probe revisions differ")
    with paths.output.open("w", newline="", encoding="utf-8") as stream:
        writer = csv.writer(stream, lineterminator="\n")
        writer.writerow(["scope", "extension", "radv_debug", "ps5vk"])
        for key in sorted(radv.keys() | ps5vk.keys()):
            writer.writerow([*key, radv.get(key, ""), ps5vk.get(key, "")])


if __name__ == "__main__":
    main()
