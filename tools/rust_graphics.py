# Copyright (C) 2026 Mihawk-99
# SPDX-License-Identifier: GPL-3.0-or-later
"""Check complete graphics runs and summarize CPU wall times for each workload."""
import argparse
import csv
import hashlib
import json
import re
from pathlib import Path
from statistics import median


# Draw calls, triangles, layers, shader iterations. Independent of the producer.
PROFILES = {
    "base": (1, 2, 1, 0),
    "calls64": (64, 128, 1, 0),
    "calls256": (256, 512, 1, 0),
    "mesh8k": (1, 8192, 1, 0),
    "mesh128k": (1, 131072, 1, 0),
    "mesh512k": (1, 524288, 1, 0),
    "blend4": (4, 8, 4, 0),
    "blend16": (16, 32, 16, 0),
    "blend32": (32, 64, 32, 0),
    "math32": (1, 2, 1, 32),
    "math128": (1, 2, 1, 128),
    "mixed": (128, 65536, 8, 32),
}
PHASES = ("acquire", "record", "submit", "present", "wait", "verify")
ROW = re.compile(r"gfx pass=(\d+) frame=(\d+) profile=(\w+) draws=(\d+) triangles=(\d+) "
                 r"layers=(\d+) loops=(\d+)" + "".join(fr" {key}=(\d+)" for key in PHASES))


def summarize(text):
    banner = re.findall(r"^(PPSA9904[24]) build=([0-9a-f]{40}) frames=600 replace=300 "
                        r"acquire_ms=2000 fence_ms=5000$", text, re.M)
    config = re.findall(r"^graphics passes=(\d+) width=(\d+) height=(\d+) clock=ns$", text, re.M)
    if len(banner) != 1 or len(config) != 1:
        raise ValueError("Missing or duplicate graphics configuration")
    title, revision = banner[0]
    passes, width, height = map(int, config[0])
    if (passes, width, height) not in ((4, 320, 180), (4, 1920, 1080), (4, 3840, 2160)):
        raise ValueError("Unexpected target")
    lines = text.splitlines()
    if f"surface {width}x{height} BGRA8=1 FIFO=1" not in lines or lines[-6:] != [
            "presentation cleanup complete", "begin vkDestroyDevice", "end vkDestroyDevice",
            "begin vkDestroyInstance", "end vkDestroyInstance", "result=OK"]:
        raise ValueError("Surface, execution or cleanup incomplete")
    names = tuple(PROFILES)
    results = []
    groups = {}
    frames = 0
    checked = 0
    replaced = 0
    replacement_ns = 0
    replacements_verified = 0
    durations = []
    for line in lines:
        if line.startswith("gfx-replace "):
            match = re.fullmatch(r"gfx-replace pass=(\d+) ns=(\d+)", line)
            if not match or int(match[1]) != replaced or checked != replaced * 600 + 300:
                raise ValueError("Unexpected swapchain replacement")
            replacement_ns = int(match[2])
            replaced += 1
        elif line.startswith("gfx "):
            match = ROW.fullmatch(line)
            lap, frame = divmod(frames, 600)
            profile = "mixed" if lap == 3 else names[frame // 50]
            if (not match or checked != frames or lap != len(durations)
                    or (int(match[1]), int(match[2]), match[3]) != (lap, frame, profile)
                    or tuple(map(int, match.groups()[3:7])) != PROFILES[profile]):
                raise ValueError(f"Invalid workload at frame {frames}")
            phases = tuple(map(int, match.groups()[7:]))
            if not 0 < sum(phases) <= 120_000_000_000:
                raise ValueError("Invalid clock interval")
            groups.setdefault(profile, []).append(phases)
            frames += 1
        elif line.startswith("frame="):
            if re.fullmatch(r"frame=300 op=7 image=\d+ result=0", line):
                if checked != replacements_verified * 600 + 300 or replaced != replacements_verified + 1:
                    raise ValueError("Unexpected replacement status")
                replacements_verified += 1
                continue
            if checked + 1 != frames or not re.fullmatch(
                    fr"frame={checked % 600} op=6 image=\d+ result=0", line):
                raise ValueError(f"Failed verification at frame {checked}")
            checked += 1
        elif line.startswith("presentation verified="):
            number = len(durations) + 1
            match = re.fullmatch(fr"presentation verified={number * 600} samples={number * 1800} "
                                 fr"replacements={number} elapsed_ms=(\d+) rc=0", line)
            if (not match or frames != checked or checked != number * 600 or replaced != number
                    or replacements_verified != number
                    or not 0 < int(match[1]) <= 120000):
                raise ValueError("Invalid pass totals")
            elapsed = int(match[1])
            durations.append(dict(elapsed_ms=elapsed, fps=round(600000 / elapsed, 3),
                                  replacement_ns=replacement_ns))
            for name, rows in groups.items():
                values = sorted(sum(row) for row in rows)
                n = len(values)
                entry = dict(title=title, width=width, height=height, lap=number - 1,
                             profile=name, frames=n, median_ns=median(values),
                             p95_ns=values[(95*n-1)//100], p99_ns=values[(99*n-1)//100],
                             max_ns=values[-1], over_33ms=sum(v > 33_000_000 for v in values))
                for key, column in zip(PHASES, zip(*rows), strict=True):
                    entry[key + "_median_ns"] = median(column)
                results.append(entry)
            groups.clear()
    if frames != passes * 600 or len(durations) != passes or replaced != passes:
        raise ValueError("Incomplete graphics run")
    return dict(title=title, revision=revision, frames=frames, samples=frames * 3,
                passes=durations, workloads=results)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log", type=Path)
    parser.add_argument("--csv", type=Path)
    args = parser.parse_args()
    raw = args.log.read_bytes()
    result = summarize(raw.decode("utf-8"))
    result["log_sha256"] = hashlib.sha256(raw).hexdigest()
    if args.csv:
        if args.csv.resolve() == args.log.resolve():
            parser.error("CSV must not overwrite the input log")
        with args.csv.open("w", encoding="utf-8", newline="") as stream:
            writer = csv.DictWriter(stream, fieldnames=result["workloads"][0], lineterminator="\n")
            writer.writeheader()
            writer.writerows(result["workloads"])
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
