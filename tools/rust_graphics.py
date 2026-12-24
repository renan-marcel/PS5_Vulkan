# Copyright (C) 2026 Mihawk-99
# SPDX-License-Identifier: GPL-3.0-or-later
"""Check complete graphics runs and summarize CPU and GPU times for each workload."""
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
                 r"layers=(\d+) loops=(\d+)" + "".join(fr" {key}=(\d+)" for key in PHASES)
                 + r"(?: gpu=(\d+))?")


def summarize(text):
    banner = re.findall(r"^(PPSA9904[24]) build=([0-9a-f]{40}) frames=600 replace=300 "
                        r"acquire_ms=2000 fence_ms=5000$", text, re.M)
    config = re.findall(r"^graphics passes=(\d+) width=(\d+) height=(\d+) clock=ns$", text, re.M)
    if len(banner) != 1 or len(config) != 1:
        raise ValueError("Missing or duplicate graphics configuration")
    title, revision = banner[0]
    passes, width, height = map(int, config[0])
    if passes not in (4, 5) or (width, height) not in ((320, 180), (1920, 1080), (3840, 2160)):
        raise ValueError("Unexpected target")
    clock = re.findall(r"^gpu-clock bits=(\d+) period_ns=(\d+\.\d+)$", text, re.M)
    if len(clock) > 1 or any(not 36 <= int(bits) <= 64 or float(period) <= 0 for bits, period in clock):
        raise ValueError("Unexpected GPU clock")
    lines = text.splitlines()
    if f"surface {width}x{height} BGRA8=1 FIFO=1" not in lines or lines[-6:] != [
            "presentation cleanup complete", "begin vkDestroyDevice", "end vkDestroyDevice",
            "begin vkDestroyInstance", "end vkDestroyInstance", "result=OK"]:
        raise ValueError("Surface, execution or cleanup incomplete")
    names = tuple(PROFILES)
    results = []
    groups = {}
    gpu = {}
    frames = 0
    checked = 0
    replaced = 0
    replacement_ns = 0
    replacements_verified = 0
    durations = []
    rates = []
    panels = 0
    loops = 32
    window = []
    hold = False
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
            profile = "adaptive" if lap == 4 else "mixed" if lap == 3 else names[frame // 50]
            work = (128, 65536, 8, loops) if lap == 4 else PROFILES[profile]
            if (not match or checked != frames or lap != len(durations)
                    or (int(match[1]), int(match[2]), match[3]) != (lap, frame, profile)
                    or tuple(map(int, match.groups()[3:7])) != work):
                raise ValueError(f"Invalid workload at frame {frames}")
            phases = tuple(map(int, match.groups()[7:13]))
            if not 0 < sum(phases) <= 120_000_000_000:
                raise ValueError("Invalid clock interval")
            # The render pass runs between the submission and its fence. Allow 1%
            # because the GPU and CPU clocks are independent.
            if bool(clock) != (match[14] is not None) or (
                    clock and not 0 < int(match[14]) <= sum(phases[2:5]) * 1.01):
                raise ValueError(f"Invalid GPU interval at frame {frames}")
            groups.setdefault((profile, work), []).append(phases)
            if clock:
                gpu.setdefault((profile, work), []).append(int(match[14]))
            if lap == 4 and not hold:
                window.append(sum(phases[2:5]))
                if len(window) == 30:
                    hold = loops >= 1024 or sum(window) >= 1_000_000_000 or max(window) >= 80_000_000
                    if not hold:
                        loops *= 2
                    window.clear()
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
        elif line.startswith("fps "):
            match = re.fullmatch(r"fps pass=(\d+) frames=600 average=(\d+\.\d+) worst=(\d+\.\d+)", line)
            if (not match or int(match[1]) != len(rates) or len(rates) != len(durations)
                    or checked != (len(rates) + 1) * 600 or not float(match[3]) > 0):
                raise ValueError("Invalid frame rate")
            rates.append((float(match[2]), float(match[3])))
        elif line.startswith("overlay "):
            match = re.fullmatch(r'overlay pass=(\d+) text="[^"]+" pixels=([1-9]\d*) match=1', line)
            if not match or int(match[1]) != panels or panels + 1 != len(durations):
                raise ValueError("Invalid counter panel")
            panels += 1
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
            if rates:
                # The 599 intervals between presents fit inside the round.
                if len(rates) != number or rates[-1][0] < 599000 / (elapsed + 1) - 0.001:
                    raise ValueError("Frame rate and duration disagree")
                durations[-1].update(fps_average=rates[-1][0], fps_worst=rates[-1][1])
            for (name, work), rows in groups.items():
                values = sorted(sum(row) for row in rows)
                n = len(values)
                entry = dict(title=title, width=width, height=height, lap=number - 1,
                             profile=name, draws=work[0], triangles=work[1], layers=work[2], loops=work[3],
                             frames=n, median_ns=median(values),
                             p95_ns=values[(95*n-1)//100], p99_ns=values[(99*n-1)//100],
                             max_ns=values[-1], over_33ms=sum(v > 33_000_000 for v in values))
                active = sorted(sum(row[2:5]) for row in rows)
                entry["submit_to_wait_median_ns"] = median(active)
                entry["submit_to_wait_p95_ns"] = active[(95*n-1)//100]
                for key, column in zip(PHASES, zip(*rows), strict=True):
                    entry[key + "_median_ns"] = median(column)
                if clock:
                    times = sorted(gpu[name, work])
                    entry.update(gpu_median_ns=median(times), gpu_p95_ns=times[(95*n-1)//100],
                                 gpu_max_ns=times[-1])
                results.append(entry)
            groups.clear()
            gpu.clear()
    if frames != passes * 600 or len(durations) != passes or replaced != passes:
        raise ValueError("Incomplete graphics run")
    if len(rates) not in (0, passes) or panels != len(rates):
        raise ValueError("Incomplete frame rate report")
    result = dict(title=title, revision=revision, frames=frames, samples=frames * 3,
                  passes=durations, workloads=results)
    if clock:
        result["gpu_clock"] = dict(bits=int(clock[0][0]), period_ns=float(clock[0][1]))
    return result


def write_csv(path, result):
    with path.open("w", encoding="utf-8", newline="") as stream:
        writer = csv.DictWriter(stream, fieldnames=result["workloads"][0], lineterminator="\n")
        writer.writeheader()
        writer.writerows(result["workloads"])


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
        write_csv(args.csv, result)
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
