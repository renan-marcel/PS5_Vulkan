# Copyright (C) 2026 Mihawk-99
# SPDX-License-Identifier: GPL-3.0-or-later
import sys
import tempfile
import socket
import threading
from unittest.mock import patch
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools"))
from radv_monitor import Recorder, TITLES, classify, parse_report, capture, report_filename


class FakeSocket:
    def __init__(self, chunks, stop):
        self.chunks = chunks
        self.stop = stop

    def __enter__(self):
        return self

    def __exit__(self, *args):
        pass

    def settimeout(self, seconds):
        pass

    def recv(self, size):
        if not self.chunks:
            self.stop.set()
            raise socket.timeout()
        chunk = self.chunks.pop(0)
        if isinstance(chunk, Exception):
            raise chunk
        return chunk


class MonitorTests(unittest.TestCase):
    def test_reconnect_and_fragmented_lines(self):
        with tempfile.TemporaryDirectory() as tmp:
            recorder = Recorder(Path(tmp))
            stop = threading.Event()
            sockets = []
            for chunks in ([socket.timeout(), b"RADV smoke test starts\n", b""],
                           [socket.timeout(), b"signal: 12 (SIG", b"SYS)\n"]):
                sock = FakeSocket(chunks, stop)
                sockets.append(sock)
            with patch("socket.create_connection", side_effect=sockets), patch.object(stop, "wait"):
                capture({"host": "localhost", "klog_port": 3232}, recorder, stop)
            self.assertEqual(recorder.state["live_starts"], 1)
            self.assertEqual(recorder.state["last_fault_line"], "signal: 12 (SIGSYS)")

    def test_rust_fill(self):
        self.assertEqual(classify("launch PPSA99030"), "context")
        with tempfile.TemporaryDirectory() as tmp:
            recorder = Recorder(Path(tmp))
            recorder.snapshot("PPSA99030", "1", b"Rust fill result=0 verified_bytes=4096\nresult=OK\n")
            self.assertEqual(recorder.state["titles"]["PPSA99030"]["fill"], "OK")

    def test_ps5vk_fill(self):
        title = "PPSA99036"
        self.assertIn(title, TITLES)
        self.assertEqual(report_filename(title), "vulkan-init.txt")
        self.assertEqual(classify("launch " + title), "context")
        with tempfile.TemporaryDirectory() as tmp:
            recorder = Recorder(Path(tmp))
            data = b"Rust fill result=0 verified_bytes=4096\n"
            recorder.snapshot(title, "1", data)
            self.assertEqual(recorder.state["titles"][title]["fill"], "unconfirmed")
            recorder.snapshot(title, "2", data + b"result=OK\n")
            self.assertEqual(recorder.state["titles"][title]["fill"], "OK")

    def test_compare(self):
        self.assertEqual(classify("launch PPSA99031"), "context")
        with tempfile.TemporaryDirectory() as tmp:
            recorder = Recorder(Path(tmp))
            for n, prefix in enumerate((b"", b"compare bytes=4 match=1\n")):
                recorder.snapshot("PPSA99031", str(n), prefix + b"compare bytes=4096 match=1\nresult=OK\n")
                self.assertEqual(recorder.state["titles"]["PPSA99031"]["compare"], "OK" if n else "unconfirmed")

    def test_rust_present(self):
        title = "PPSA99034"
        self.assertIn("PPSA99035", TITLES)
        self.assertEqual(classify("launch " + title), "context")
        with tempfile.TemporaryDirectory() as tmp:
            recorder = Recorder(Path(tmp))
            frames = "".join(f"frame={i} op=6 image={i%3} result=0\n" for i in range(600))
            tail = ("presentation verified=600 samples=1800 replacements=1 elapsed_ms=10000 rc=0\n"
                    "presentation cleanup complete\nend vkDestroyDevice\nend vkDestroyInstance\nresult=OK\n")
            for i, data in enumerate((frames, frames[30:] + tail, frames + tail.replace("10000", "50"), frames + tail)):
                recorder.snapshot(title, str(i), data.encode())
                report = recorder.state["titles"][title]
                self.assertEqual(report["presentation"], "OK" if i == 3 else "unconfirmed")

    def test_rust_present_fresh_title(self):
        for title in ("PPSA99035", "PPSA99042", "PPSA99043", "PPSA99044"):
            self.assertEqual(report_filename(title), "vulkan-init.txt")
            self.assertEqual(classify("launch " + title), "context")
            with tempfile.TemporaryDirectory() as tmp:
                recorder = Recorder(Path(tmp))
                frames = "".join(f"frame={i} op=6 image={i%3} result=0\n" for i in range(600))
                tail = ("presentation verified=600 samples=1800 replacements=1 elapsed_ms=10000 rc=0\n"
                        "presentation cleanup complete\nend vkDestroyDevice\nend vkDestroyInstance\nresult=OK\n")
                recorder.snapshot(title, "1", (frames + tail).encode())
                self.assertEqual(recorder.state["titles"][title]["presentation"], "OK")

    def test_rust_present_fps(self):
        frames = "".join(f"frame={i} op=6 image={i%3} result=0\n" for i in range(600))
        fps = "fps pass=0 frames=600 average=59.940 worst=59.871\n"
        total = "presentation verified=600 samples=1800 replacements=1 elapsed_ms=10000 rc=0\n"
        panel = 'overlay pass=0 text="60 FPS" pixels=15444 match=1\n'
        tail = "presentation cleanup complete\nend vkDestroyDevice\nend vkDestroyInstance\nresult=OK\n"
        for data, status, value in ((frames + fps + total + panel + tail, "OK", (59.94, 59.871)),
                                    (frames + fps + total + panel.replace("match=1", "match=0") + tail,
                                     "unconfirmed", (59.94, 59.871)),
                                    (frames + fps + total + tail, "unconfirmed", (59.94, 59.871)),
                                    (frames + total + tail, "OK", None)):
            with tempfile.TemporaryDirectory() as tmp:
                recorder = Recorder(Path(tmp))
                recorder.snapshot("PPSA99044", "1", data.encode())
                report = recorder.state["titles"]["PPSA99044"]
                self.assertEqual(report["presentation"], status)
                self.assertEqual((report["fps_average"], report["fps_worst"]) if value else
                                 report.get("fps_average"), value)

    def test_batch_progress(self):
        self.assertIn("PPSA99037", TITLES)
        self.assertEqual(report_filename("PPSA99037"), "vulkan-init.txt")
        self.assertEqual(classify("launch PPSA99037"), "context")
        self.assertEqual(classify("launch PPSA99033"), "context")
        self.assertEqual(classify("launch PPSA99032"), "context")
        for title in ("PPSA99032", "PPSA99033", "PPSA99037", "PPSA99040", "PPSA99041"):
            with tempfile.TemporaryDirectory() as tmp:
                recorder = Recorder(Path(tmp))
                data = b"case 1 begin buffer arg=4\ncase 1 end PASS\ncase 2 begin triangle arg=0\n"
                recorder.snapshot(title, "1", data)
                self.assertEqual(recorder.state["titles"][title]["running"], 2)
                recorder.snapshot(title, "2", data + b"case 2 end PENDING\ncase 3 end SKIP\nresult=Falha\n")
                report = recorder.state["titles"][title]
                self.assertEqual((report["passed"], report["failed"], report["skipped"]), (1, 1, 1))
                self.assertIsNone(report["running"])

    def test_steps_separate_from_smoke(self):
        with tempfile.TemporaryDirectory() as tmp:
            recorder = Recorder(Path(tmp))
            title = "PPSA99025"
            recorder.snapshot(title, "1", b"RADV smoke test ends: 154 passed, 0 failed\n")
            prefix = b"1 100 begin main 0\n"
            recorder.steps(title, "1", prefix + b"2 200 end ma")
            recorder.steps(title, "2", prefix + b"2 200 end main 0\n3 210 begin exit 0\n")
            recorder.steps(title, "2", prefix + b"2 200 end main 0\n3 210 begin exit 0\n")
            self.assertEqual(recorder.state["titles"][title]["passed"], 154)
            self.assertEqual(recorder.state["steps"][title]["last_line"], "3 210 begin exit 0")
            events = (recorder.logs / "events.log").read_text()
            self.assertEqual(events.count("1 100 begin main 0"), 1)
            self.assertEqual(events.count("3 210 begin exit 0"), 1)
            recorder.steps(title, "3", b"1 400 begin main 0\n")
            self.assertEqual(recorder.state["steps"][title]["last_line"], "1 400 begin main 0")

    def test_summary_is_not_exit(self):
        result = parse_report("FAIL display: its modes\nRADV smoke test ends: 153 passed, 1 failed\n")
        self.assertEqual(result["failed"], 1)
        self.assertEqual(result["failures"], ["FAIL display: its modes"])
        self.assertNotIn("exit", result)
        self.assertIsNone(parse_report("RADV smoke test starts\n")["failed"])

    def test_signals_and_boundaries(self):
        self.assertEqual(classify("signal: 12 (SIGSYS)"), "fault")
        self.assertEqual(classify("signal 12"), "fault")
        self.assertEqual(classify("[radv-smoke] RADV smoke test ends: 154 passed, 0 failed"), "end")
        self.assertEqual(classify("[radv-smoke] FAIL display: its modes"), "failure")
        self.assertIsNone(classify("unrelated"))

    def test_same_size_rerun_and_late_fault(self):
        with tempfile.TemporaryDirectory() as tmp:
            folder = Path(tmp)
            recorder = Recorder(folder)
            data = b"RADV smoke test ends: 154 passed, 0 failed\n"
            recorder.snapshot("PPSA99024", "1", data)
            recorder.snapshot("PPSA99024", "1", data)
            recorder.snapshot("PPSA99024", "2", data)
            recorder.snapshot("PPSA99014", "2", data)
            recorder.line("SIGSYS", replay=True)
            recorder.line("RADV smoke test ends: 154 passed, 0 failed")
            recorder.line("SIGSYS")
            self.assertEqual(len(list((folder / "logs").glob("PPSA*.txt"))), 3)
            self.assertEqual(recorder.state["live_fault_lines"], 1)
            self.assertEqual(recorder.state["live_ends"], 1)
            self.assertEqual(recorder.state["titles"]["PPSA99024"]["snapshot"], 2)


if __name__ == "__main__":
    unittest.main()
