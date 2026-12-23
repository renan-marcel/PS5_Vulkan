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


def comparison(current, title, manifest):
    """Compare only a matching title, preserving differences in measurement scope."""
    matches = [r for r in manifest["runs"] if r["title"] == title and "metrics" in r]
    if len(matches) != 1:
        raise ValueError("Expected one reference batch for this title")
    run = matches[0]
    before = run["metrics"]
    if before["revision"] != manifest["revision"]:
        raise ValueError("Inconsistent reference revision")
    report = dict(title=title, driver=run["driver"], baseline=before["revision"],
                  revision=current["revision"], bytes_per_transfer=4096,
                  baseline_order=before.get("order", "cpp-first"),
                  order=current.get("order", "cpp-first"),
                  buffer_bytes_per_arm=current["buffer_bytes"],
                  baseline_buffer_bytes_per_arm=before["buffer_bytes"])
    for side in ("cpp", "rust"):
        report[side] = {}
        for key, values in current[side].items():
            row = report[side][key] = {"current": values}
            if key in before[side]:
                old = before[side][key]
                row["baseline"] = old
                row["change_pct"] = {
                    k: round(100 * (values[k] / old[k] - 1), 3) if old[k] else None
                    for k in ("median", "p95")
                }
    return report


def markdown(report):
    lines = [f"# {report['driver']} / {report['title']} / 4096 bytes", "",
             f"Base `{report['baseline']}` ({report['baseline_order']})",
             f"Atual `{report['revision']}` ({report['order']})", "",
             "100 pares após aquecimento. Variação negativa indica menor tempo.",
             "O total inclui a preparação por amostra. A reutilização altera esse custo.",
             "A limpeza preventiva dos buffers e a destruição final ficam fora do intervalo.",
             "Os tempos das fases são distribuições distintas. Não some as medianas.", "",
             "| Caminho | Fase | Mediana (ns) | Δ mediana | p95 (ns) | Δ p95 |",
             "| --- | --- | ---: | ---: | ---: | ---: |"]
    for side in ("cpp", "rust"):
        for key, row in report[side].items():
            def delta(k):
                value = row.get("change_pct", {}).get(k)
                return "—" if value is None else f"{value:+.2f}%"
            data = row["current"]
            lines.append(f"| {side} | {key[:-3]} | {data['median']} | {delta('median')} | "
                         f"{data['p95']} | {delta('p95')} |")
    return "\n".join(lines) + "\n"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("report", type=Path)
    parser.add_argument("--baseline", type=Path, help="Compare against a reference manifest")
    args = parser.parse_args()
    text = args.report.read_text(encoding="utf-8")
    metrics = summarize(text)
    if args.baseline:
        titles = re.findall(r"^(PPSA\d+) build=" + metrics["revision"] + r" jobs=\d+ ", text, re.M)
        if len(titles) != 1:
            parser.error("Expected one matching batch banner")
        print(markdown(comparison(metrics, titles[0], json.loads(args.baseline.read_bytes()))), end="")
    else:
        print(json.dumps(metrics, indent=2))
