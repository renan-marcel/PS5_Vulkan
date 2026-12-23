# Copyright (C) 2026 Mihawk-99
# SPDX-License-Identifier: GPL-3.0-or-later
"""Validate and summarize paired 4 KiB transfer reports in nanoseconds."""
import argparse
import json
import re
from pathlib import Path
from statistics import median


SAMPLE = re.compile(r"sample (\d+) (cpp|rust) rc=0 total=(\d+) submit=(\d+) wait=(\d+) allocated=(\d+)")


PHASE = re.compile(r"phase (\d+) (cpp|rust) setup=(\d+) commands=(\d+) map=(\d+) verify=(\d+) cleanup=(\d+)")
PHASES = ("setup", "commands", "map", "verify", "cleanup", "residual")


def summarize(text):
    lines = text.splitlines()
    builds = [line for line in lines if line.startswith("reference build=")]
    if len(builds) != 1 or not re.fullmatch(r"reference build=[a-f0-9]{40} bytes=4096 pairs=106(?: phases=1(?: order=alternating)?)?", builds[0]):
        raise ValueError("Missing reference build or unexpected workload")
    if lines[-3:] != ["begin vkDestroyInstance", "end vkDestroyInstance", "result=OK"] or "end vkDestroyDevice" not in lines:
        raise ValueError("Missing cleanup")
    alternating = " order=alternating" in builds[0]
    rows = [line for line in lines if line.startswith("sample ")]
    if len(rows) != 212:
        raise ValueError("Expected 106 pairs")
    phases = [line for line in lines if line.startswith("phase ")]
    if len(phases) != (212 if " phases=1" in builds[0] else 0):
        raise ValueError("Invalid phase count")
    groups = {"cpp": [], "rust": []}
    allocated = set()
    for i, line in enumerate(rows):
        match = SAMPLE.fullmatch(line)
        slot = (i % 2) ^ ((i // 2) % 2 if alternating else 0)
        if not match or int(match[1]) != i // 2 or match[2] != ("cpp", "rust")[slot]:
            raise ValueError(f"Unexpected sample {i}: {line}")
        total, submit, wait, size = map(int, match.groups()[2:])
        if total <= 0 or submit + wait > total or size < 8196:
            raise ValueError(f"Invalid measurement {i}")
        allocated.add(size)
        other = total - submit - wait
        values = (total, submit, wait, other)
        if phases:
            phase = PHASE.fullmatch(phases[i])
            if not phase or phase.groups()[:2] != match.groups()[:2]:
                raise ValueError(f"Unexpected phase {i}")
            parts = tuple(map(int, phase.groups()[2:]))
            residual = other - sum(parts)
            if residual < 0:
                raise ValueError(f"Overlapping phases {i}")
            values += parts + (residual,)
        groups[match[2]].append(values)
    if len(allocated) != 1:
        raise ValueError("Allocation sizes differ")
    result = {"revision": builds[0].split()[1].split("=")[1], "buffer_bytes": allocated.pop()}
    if alternating:
        result["order"] = "alternating"
    for name, samples in groups.items():
        result[name] = {}
        keys = ("total", "submit", "wait", "other") + (PHASES if phases else ())
        for key, values in zip(keys, zip(*samples), strict=True):
            warm = sorted(values[6:])
            result[name][key + "_ns"] = dict(first=values[0], median=median(warm), p95=warm[94])
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("report", type=Path)
    args = parser.parse_args()
    print(json.dumps(summarize(args.report.read_text(encoding="utf-8")), indent=2))
