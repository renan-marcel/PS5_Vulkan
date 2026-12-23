# Copyright (C) 2026 Mihawk-99
# SPDX-License-Identifier: GPL-3.0-or-later
import sys
import unittest
import tempfile
from unittest.mock import Mock, patch
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools"))
from rust_batch import collect_graphics
from rust_graphics import PROFILES, summarize


def fixture(passes=4, spike=0):
    lines = [f"PPSA99044 build={'a'*40} frames=600 replace=300 acquire_ms=2000 fence_ms=5000",
             "surface 3840x2160 BGRA8=1 FIFO=1", f"graphics passes={passes} width=3840 height=2160 clock=ns"]
    for i in range(passes):
        for n in range(600):
            if n == 300:
                lines.extend([f"gfx-replace pass={i} ns=40000", "frame=300 op=7 image=0 result=0"])
            name = "mixed" if i >= 3 else tuple(PROFILES)[n // 50]
            draws, triangles, layers, loops = PROFILES[name]
            if i == 4:
                name = "adaptive"
                loops = 32 if spike else min(1024, 32 << (n // 30))
            submit = spike if i == 4 and n == 0 else 3
            lines.extend([f"gfx pass={i} frame={n} profile={name} draws={draws} triangles={triangles} "
                          f"layers={layers} loops={loops} acquire=1 record=2 submit={submit} present={n+1} wait=4 verify=5",
                          f"frame={n} op=6 image=0 result=0"])
        lines.append(f"presentation verified={(i+1)*600} samples={(i+1)*1800} replacements={i+1} "
                     "elapsed_ms=10000 rc=0")
    lines.extend(["presentation cleanup complete", "begin vkDestroyDevice", "end vkDestroyDevice",
                  "begin vkDestroyInstance", "end vkDestroyInstance", "result=OK"])
    return "\n".join(lines)


class GraphicsTests(unittest.TestCase):
    def test_percentiles_and_endurance(self):
        data = summarize(fixture())
        self.assertEqual(len(data["workloads"]), 37)
        first = data["workloads"][0]
        self.assertEqual((first["median_ns"], first["p95_ns"], first["p99_ns"]), (40.5, 63, 65))
        self.assertEqual(data["workloads"][-1]["frames"], 600)
        self.assertEqual(data["passes"][-1]["fps"], 60)

    def test_ramp_and_spike(self):
        levels = summarize(fixture(5))["workloads"][37:]
        self.assertEqual([level["loops"] for level in levels], [32, 64, 128, 256, 512, 1024])
        self.assertEqual(levels[-1]["frames"], 450)
        stopped = summarize(fixture(5, 80_000_000))["workloads"][37:]
        self.assertEqual(len(stopped), 1)
        self.assertEqual(stopped[0]["loops"], 32)
        with self.assertRaises(ValueError):
            summarize(fixture(5).replace("loops=512", "loops=1024", 1))

    @patch("rust_batch.time.sleep")
    def test_collect(self, sleep):
        remote = Mock(title="PPSA99044")
        remote.transfer.side_effect = [b"in progress", fixture(5).encode(), b"callback\nresult=OK"]
        with tempfile.TemporaryDirectory() as tmp:
            out = Path(tmp)
            collect_graphics(remote, out, "a" * 40, 60)
            sleep.assert_called_once()
            self.assertEqual(len((out / "graphics.csv").read_text().splitlines()), 44)
            remote.transfer.side_effect = [fixture().encode()]
            with self.assertRaises(ValueError):
                collect_graphics(remote, out, "b" * 40, 0)
            remote.transfer.side_effect = [b"in progress"]
            with self.assertRaises(TimeoutError):
                collect_graphics(remote, out, "a" * 40, 0)

    def test_reject_partial_or_corrupt(self):
        text = fixture()
        for old, new in [("frame=0 op=6", "frame=1 op=6"), ("draws=64", "draws=1"),
                         ("loops=128", "loops=0"), ("verify=5", "verify=-1"),
                         ("pass=3 frame=599", "pass=3 frame=598"), ("op=7", "op=6"),
                         ("result=0", "result=-4"), ("elapsed_ms=10000", "elapsed_ms=120001"),
                         ("result=OK", "result=FAIL"), ("samples=7200", "samples=7199")]:
            with self.subTest(old=old), self.assertRaises(ValueError):
                summarize(text.replace(old, new, 1))
