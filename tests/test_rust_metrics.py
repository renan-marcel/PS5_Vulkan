# Copyright (C) 2026 Mihawk-99
# SPDX-License-Identifier: GPL-3.0-or-later
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools"))
from rust_metrics import summarize


class MetricTests(unittest.TestCase):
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
        for old, new in (("rc=0", "rc=2"), ("sample 1 rust", "sample 2 rust"),
                         ("wait=20", "wait=110"), ("8448", "8449"),
                         ("end vkDestroyDevice", ""), ("result=OK", "result=FAIL")):
            with self.subTest(old=old), self.assertRaises(ValueError):
                summarize(report.replace(old, new, 1))
