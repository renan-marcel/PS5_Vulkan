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


def fixture(passes=4, spike=0, gpu=None):
    lines = [f"PPSA99044 build={'a'*40} frames=600 replace=300 acquire_ms=2000 fence_ms=5000",
             "surface 3840x2160 BGRA8=1 FIFO=1", f"graphics passes={passes} width=3840 height=2160 clock=ns"]
    if gpu:
        lines.insert(2, "gpu-clock bits=64 period_ns=10.000")
    suffix = f" gpu={gpu}" if gpu else ""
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
                          f"layers={layers} loops={loops} acquire=1 record=2 submit={submit} present={n+1} wait=4 verify=5{suffix}",
                          f"frame={n} op=6 image=0 result=0"])
        lines.append(f"presentation verified={(i+1)*600} samples={(i+1)*1800} replacements={i+1} "
                     "elapsed_ms=10000 rc=0")
    lines.extend(["presentation cleanup complete", "begin vkDestroyDevice", "end vkDestroyDevice",
                  "begin vkDestroyInstance", "end vkDestroyInstance", "result=OK"])
    return "\n".join(lines)


def with_fps(text):
    """Add the counter report of each pass, as the title writes it."""
    lines = []
    lap = 0
    for line in text.splitlines():
        if line.startswith("presentation verified="):
            lines.append(f"fps pass={lap} frames=600 average=59.950 worst=58.500")
        lines.append(line)
        if line.startswith("presentation verified="):
            lines.append(f'overlay pass={lap} text="60 FPS|GPU 0.3 MS" pixels=43092 match=1')
            lap += 1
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

    def test_gpu_clock(self):
        text = fixture(5, gpu=5)
        result = summarize(text)
        self.assertEqual(result["gpu_clock"], {"bits": 64, "period_ns": 10.0})
        row = result["workloads"][0]
        self.assertEqual((row["gpu_median_ns"], row["gpu_p95_ns"], row["gpu_max_ns"]), (5, 5, 5))
        # Frame 0 spends 3 + 1 + 4 ns between submission and the fence.
        for old, new in [(" gpu=5", ""), (" gpu=5", " gpu=0"), (" gpu=5", " gpu=9"),
                         ("gpu-clock bits=64 period_ns=10.000\n", ""),
                         ("bits=64", "bits=0"), ("period_ns=10.000", "period_ns=0.000")]:
            with self.subTest(old=old, new=new), self.assertRaises(ValueError):
                summarize(text.replace(old, new, 1))

    def test_logs_without_gpu_clock_keep_their_columns(self):
        result = summarize(fixture())
        self.assertNotIn("gpu_clock", result)
        self.assertFalse([key for key in result["workloads"][0] if key.startswith("gpu")])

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

    def test_fps_counter(self):
        text = with_fps(fixture(5, gpu=5))
        result = summarize(text)
        self.assertEqual([(p["fps_average"], p["fps_worst"]) for p in result["passes"]],
                         [(59.95, 58.5)] * 5)
        self.assertNotIn("fps_average", summarize(fixture())["passes"][0])
        line = "fps pass=1 frames=600 average=59.950 worst=58.500\n"
        panel = 'overlay pass=1 text="60 FPS|GPU 0.3 MS" pixels=43092 match=1\n'
        for old, new in [(line, ""), (panel, ""), (line, line * 2), ("pass=1 frames=600", "pass=2 frames=600"),
                         ("frames=600 average", "frames=599 average"), ("worst=58.500", "worst=0.000"),
                         # 599 intervals cannot take longer than the round.
                         ("average=59.950", "average=59.000"),
                         ("fps pass=0 frames=600 average=59.950 worst=58.500", "fps pass=0 unavailable"),
                         ("match=1", "match=0"), ("pixels=43092", "pixels=0")]:
            with self.subTest(old=old, new=new), self.assertRaises(ValueError):
                self.assertIn(old, text)
                summarize(text.replace(old, new, 1))

    def test_reject_partial_or_corrupt(self):
        text = fixture()
        for old, new in [("frame=0 op=6", "frame=1 op=6"), ("draws=64", "draws=1"),
                         ("loops=128", "loops=0"), ("verify=5", "verify=-1"),
                         ("pass=3 frame=599", "pass=3 frame=598"), ("op=7", "op=6"),
                         ("result=0", "result=-4"), ("elapsed_ms=10000", "elapsed_ms=120001"),
                         ("result=OK", "result=FAIL"), ("samples=7200", "samples=7199")]:
            with self.subTest(old=old), self.assertRaises(ValueError):
                summarize(text.replace(old, new, 1))
