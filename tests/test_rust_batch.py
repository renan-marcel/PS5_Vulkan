# Copyright (C) 2026 Mihawk-99
# SPDX-License-Identifier: GPL-3.0-or-later
import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "tools"))
from rust_batch import check, collect, digest, main, parse_queue, Remote, TITLE, wait_for_runner


class BatchTest(unittest.TestCase):
    @patch("rust_batch.time.sleep")
    def test_wait_for_completion(self, sleep):
        remote = Mock()
        remote.transfer.side_effect = [b"Vulkan init begin\n", b"service loop reached after initial flip\n"]
        with tempfile.TemporaryDirectory() as tmp:
            wait_for_runner(remote, Path(tmp), 30)
        sleep.assert_called_once_with(1)
        self.assertEqual(remote.transfer.call_count, 2)
        remote.transfer.assert_called_with("rust-radv.txt")

    def test_wait_keeps_failed_or_partial_log(self):
        remote = Mock()
        for error, data in [(ValueError, b"Vulkan init failed\nservice loop reached after initial flip\n"),
                            (TimeoutError, b"Vulkan init begin\n")]:
            remote.transfer.return_value = data
            with tempfile.TemporaryDirectory() as tmp, patch("rust_batch.time.monotonic", side_effect=[0, 3]):
                with self.assertRaises(error):
                    wait_for_runner(remote, Path(tmp), 2)
                self.assertEqual((Path(tmp) / "rust-radv.txt").read_bytes(), data)

    def test_queue(self):
        self.assertEqual(parse_queue(b"buffer 4\r\nclear 123456ff"), [("buffer", 4), ("clear", 0xff563412)])
        for bad in (b"", b"buffer 6", b"clear zz", b"triangle ff0000ff", b"buffer 4\n"*33):
            with self.assertRaises(ValueError):
                parse_queue(bad)

    def test_extended(self):
        data = b"compute 64\n" * 256
        self.assertEqual(len(parse_queue(data, extended=True)), 256)
        for bad in (data + b"buffer 4", b"compute 65", b"compute 0", b"indexed 000000ff"):
            with self.assertRaises(ValueError):
                parse_queue(bad, extended=True)
        self.assertEqual(parse_queue(b"indexed 04030201\ntexture 01020304", extended=True),
                         [("indexed", 0x01020304), ("texture", 0x04030201)])

    def test_ps5vk_initial_queue(self):
        remote = Mock(title="PPSA99037")
        rows = [dict(build="abc", jobs=64)]
        for i in range(1, 65):
            rows.extend([dict(id=i, case="buffer", arg=4*i, status="RUN"),
                         dict(id=i, status="PASS")])
        files = {"rust-queue.txt": "".join(f"buffer {4*i}\n" for i in range(1, 65)).encode(),
                 "rust-cases.jsonl": "\n".join(map(json.dumps, rows)).encode(),
                 "vulkan-init.txt": b"batch pass=64 fail=0 skip=0\nresult=OK\n",
                 "rust-radv.txt": b"", "rust-probe.txt": b"result=OK\n"}
        remote.transfer.side_effect = files.__getitem__
        with tempfile.TemporaryDirectory() as tmp:
            collect(remote, Path(tmp), "abc")
            self.assertEqual(remote.transfer.call_count, len(files))

    def test_incomplete(self):
        rows = [dict(build="abc", jobs=1), dict(id=1, case="buffer", arg=4, status="RUN")]
        for end in ([], [dict(id=1, status="PENDING")]):
            with self.assertRaises(ValueError):
                check("\n".join(map(json.dumps, rows + end)), [("buffer", 4)], "abc")
        rows.append(dict(id=1, status="PASS"))
        check("\n".join(map(json.dumps, rows)), [("buffer", 4)], "abc")

    @patch("rust_batch.time.sleep")
    def test_retry(self, sleep):
        remote = Remote({})
        remote.ftp = Mock()
        remote.ftp.retrbinary.side_effect = TimeoutError()
        second = Mock()
        second.retrbinary.side_effect = lambda cmd, callback, size: callback(b"abc")
        remote.connect = lambda: setattr(remote, "ftp", second)
        self.assertEqual(remote.transfer("rust-queue.txt", b"abc"), b"abc")
        sleep.assert_called_once()
        second.storbinary.assert_called_once()


    @patch("rust_batch.load_settings", return_value={})
    @patch("rust_batch.Remote")
    def test_incremental_and_queue_only(self, client, settings):
        with tempfile.TemporaryDirectory() as tmp:
            build = Path(tmp) / "build"
            root = build / "artifacts" / TITLE
            (root / "sce_sys").mkdir(parents=True)
            (build / "reports").mkdir()
            (build / "reports/manifest.txt").write_text("Vulkan=abc")
            files = {"sce_sys/param.json": json.dumps({"titleId": TITLE}).encode(),
                     "eboot.bin": b"new", "rust-queue.txt": b"buffer 4"}
            with (build / "SHA256SUMS").open("w") as sums:
                for name, content in files.items():
                    (root / name).write_bytes(content)
                    print(digest(content), f"artifacts/{TITLE}/{name}", sep="  ", file=sums)
            remote = dict(files)
            remote.update({"eboot.bin": b"old", "rust-queue.txt": b"buffer 8"})
            writes = []

            def transfer(name, content=None):
                if content is not None:
                    writes.append(name)
                    remote[name] = content
                return remote[name]

            client.return_value.transfer.side_effect = transfer
            with patch.object(sys, "argv", ["batch", str(build), "--update"]):
                main()
            self.assertEqual(writes, ["eboot.bin"])
            with patch.object(sys, "argv", ["batch", str(build), "--queue", str(root / "rust-queue.txt")]):
                main()
            self.assertEqual(writes, ["eboot.bin", "rust-queue.txt"])
            self.assertEqual(files, remote)
