# Copyright (C) 2026 Mihawk-99
# SPDX-License-Identifier: GPL-3.0-or-later
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools"))
from rust_metrics import comparison, markdown, summarize


class MetricTests(unittest.TestCase):
    def test_comparison(self):
        times = {"median": 200, "p95": 0}
        base = dict(revision="a", buffer_bytes=8448, cpp={"total_ns": times}, rust={"total_ns": times})
        manifest = dict(revision="a", runs=[dict(title="A", driver="test", metrics=base)])
        current = dict(base, revision="b", order="alternating", rust={"total_ns": dict(median=100, p95=120)})
        report = comparison(current, "A", manifest)
        self.assertEqual(report["rust"]["total_ns"]["change_pct"], {"median": -50.0, "p95": None})
        self.assertIn("-50.00%", markdown(report))
        with self.assertRaises(ValueError):
            comparison(current, "B", manifest)
        manifest["revision"] = "bad"
        with self.assertRaises(ValueError):
            comparison(current, "A", manifest)

    def test_pairs(self):
        lines = [f"reference build={'a'*40} bytes=4096 pairs=106"]
        for i in range(106):
            for side in ("cpp", "rust"):
                lines.append(f"sample {i} {side} rc=0 total={100+i} submit=10 wait=20 allocated=8448")
        lines.extend(["end vkDestroyDevice", "begin vkDestroyInstance", "end vkDestroyInstance", "result=OK"])
        report = "\n".join(lines)
        data = summarize(report)
        self.assertEqual(data["cpp"]["total_ns"], {"first": 100, "median": 155.5, "p95": 200})
        self.assertEqual(data["rust"]["other_ns"]["p95"], 170)
        detail = report.replace("pairs=106", "pairs=106 phases=1") + "\n"
        phases = [f"phase {i} {side} setup=1 commands=2 map=3 verify=4 cleanup=5"
                  for i in range(106) for side in ("cpp", "rust")]
        full = detail.replace("end vkDestroyDevice", "\n".join(phases) + "\nend vkDestroyDevice")
        self.assertEqual(summarize(full)["rust"]["residual_ns"]["first"], 55)
        alternating = full.replace("phases=1", "phases=1 order=alternating")
        with self.assertRaises(ValueError):
            summarize(alternating)
        ordered = []
        for line in alternating.splitlines():
            if line.startswith(("sample ", "phase ")) and int(line.split()[1]) % 2:
                line = line.replace("cpp", "tmp").replace("rust", "cpp").replace("tmp", "rust")
            ordered.append(line)
        self.assertEqual(summarize("\n".join(ordered))["order"], "alternating")
        for invalid in (detail, full.replace("setup=1", "setup=1000", 1),
                        full.replace("phase 0 cpp", "phase 0 rust", 1)):
            with self.assertRaises(ValueError):
                summarize(invalid)
        for old, new in (("rc=0", "rc=2"), ("sample 1 rust", "sample 2 rust"),
                         ("wait=20", "wait=110"), ("8448", "8449"),
                         ("end vkDestroyDevice", ""), ("result=OK", "result=FAIL")):
            with self.subTest(old=old), self.assertRaises(ValueError):
                summarize(report.replace(old, new, 1))
